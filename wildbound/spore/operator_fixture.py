"""Drive the private worker against the real node and a disposable schema."""

import json
import os
import queue
import subprocess
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from chain import check


class Relay(BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        data = self.rfile.read(int(self.headers["Content-Length"]))
        worker = self.server.worker
        request = urllib.request.Request(worker.net.url, data, {"Content-Type": "application/json"})
        try:
            with worker.net.client.open(request, timeout=10) as response:
                reply = response.read()
        except OSError:
            # The daemon can start before a restarting CKB node is ready.
            self.send_error(503)
            return
        if json.loads(data)["method"] == "send_transaction":
            worker.attempts += 1
            tx = json.loads(reply).get("result")
            if tx:
                worker.sent.append(tx)
                # Drop the response only after the real node accepted the
                # transaction. The worker must find it without a new spend.
                if worker.drop:
                    worker.drop = False
                    worker.lost.set()
                    self.close_connection = True
                    return
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(reply)))
        self.end_headers()
        self.wfile.write(reply)


class Operator:
    def __init__(self, net):
        self.net = net
        self.sent = []
        self.attempts = 0
        self.drop = False
        self.lost = threading.Event()
        self.relay = ThreadingHTTPServer(("127.0.0.1", 0), Relay)
        self.relay.worker = self
        self.workers = []

    def __enter__(self):
        threading.Thread(target=self.relay.serve_forever, daemon=True).start()
        self.net.operator = self
        try:
            self.start()
        except BaseException:
            self.__exit__()
            raise
        return self

    def __exit__(self, *exc):
        self.stop()
        self.relay.shutdown()
        self.relay.server_close()
        self.net.operator = None

    def start(self):
        check(not self.workers, "worker already running")
        env = dict(os.environ, PGDATABASE=os.environ["WILDBOUND_TEST_DB"],
                   PGOPTIONS="-c search_path=" + os.environ["WILDBOUND_PAIR_SCHEMA"],
                   WILDBOUND_FREEPORT_RPC=f"http://127.0.0.1:{self.relay.server_port}",
                   WILDBOUND_FREEPORT_GENESIS=self.net.genesis,
                   WILDBOUND_SIGNIN_ORIGIN="https://pair.invalid", JOYID_NETWORK="testnet")
        self.events = queue.Queue()
        self.buffer = []
        exe = Path(__file__).resolve().parents[2] / "signin/spore/run-operator.js"
        # Two competing processes use separate DB connections. Only the
        # first receives commands. Either can claim a signed step.
        for _ in range(2):
            proc = subprocess.Popen(["node", exe], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                    text=True, bufsize=1)
            self.workers.append(proc)
            threading.Thread(target=self.read, args=(proc.stdout, self.events), daemon=True).start()
        for _ in self.workers:
            self.wait("ready")

    @staticmethod
    def read(stream, events):
        with stream:
            for line in stream:
                events.put(json.loads(line))
        events.put(None)

    def stop(self, crash=False):
        workers, self.workers = self.workers, []
        for proc in workers:
            if crash:
                proc.kill()
            else:
                proc.terminate()
            proc.stdin.close()
        for proc in workers:
            try:
                proc.wait(10)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        check(crash or all(p.returncode == 0 for p in workers), "operator did not stop cleanly")
        check(self.attempts == len(self.sent), "unexpected or duplicate worker submission")

    def receive(self, expected):
        deadline = time.monotonic() + 20
        while True:
            for i, event in enumerate(self.buffer):
                if expected(event):
                    return self.buffer.pop(i)
            try:
                event = self.events.get(timeout=max(0, deadline - time.monotonic()))
            except queue.Empty:
                raise TimeoutError("operator timed out " + str(self.buffer)[-700:]) from None
            check(event is not None, "operator stopped unexpectedly")
            if "status" in event and "tx" in event:
                self.net.worker_log.append({k: event[k] for k in ("tx", "status")})
            self.buffer.append(event)

    def wait(self, status, tx=None):
        return self.receive(lambda e: e.get("status") == status and e.get("tx") == tx)

    def command(self, op, reject=False, **fields):
        msg = dict(op=op, match=self.net.match, **fields)
        self.workers[0].stdin.write(json.dumps(msg) + "\n")
        self.workers[0].stdin.flush()
        response = self.receive(lambda e: "result" in e or "error" in e)
        check(("error" in response) == reject, "unexpected operator result for " + op)
        return response.get("result")

    def broadcast(self, label, tx):
        if self.drop or self.lost.is_set():
            check(self.lost.wait(10), "expected lost send response")
            self.stop(crash=True)
            self.lost.clear()
            self.start()
            self.wait("pending", tx)
            check(self.sent.count(tx) == 1, "duplicate broadcast after worker crash")
            self.net.worker_log.append(dict(status="recovered_lost_reply", tx=tx))
        else:
            self.wait("submitted", tx)
        check(tx in self.sent, "no operator submission for " + label)
        return tx
