"""Black-box Morph 4.1.0 acceptance. All funds and signing keys die with this local devnet."""

import contextlib
import hashlib
import json
import os
import secrets
import socket
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

CKB = 100_000_000
FEE = 100_000
DELAY = 24
SECP = "0x9bd7e06f3ecf4be0f2fcd2188b23f1b9fcc88e5d4b65a8637b17723bbda3cce8"
CARRIER = (8 + 33 + 32 + 33 + 40 + 318) * CKB
RESERVE = 100 * CKB
DEPOSIT = 60 * CKB
OPENING = 10 * CKB
ROLES = ("payer", "merchant")


def check(ok, msg):
    if not ok:
        raise ValueError(msg)


def raw(s):
    return bytes.fromhex(s.removeprefix("0x"))


def hx(data):
    return "0x" + data.hex()


def ckb(data):
    return hashlib.blake2b(data, digest_size=32, person=b"ckb-default-hash").digest()


def args(pub):
    return ckb(raw(pub))[:20]


def lock(pub):
    # Molecule Script with the development chain's standard secp lock.
    return struct.pack("<4I", 73, 16, 48, 49) + raw(SECP) + struct.pack("<BI", 1, 20) + args(pub)


def write(path, value):
    with path.open("x") as f:
        json.dump(value, f, indent=2)
        f.write("\n")
    return path


def port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


@contextlib.contextmanager
def running(cmd, log):
    with log.open("ab") as out, subprocess.Popen(cmd, stdout=out, stderr=subprocess.STDOUT) as proc:
        try:
            yield proc
        finally:
            proc.terminate()
            try:
                proc.wait(15)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()


def ready(proc, probe):
    for _ in range(240):
        check(proc.poll() is None, "devnet subprocess exited early")
        try:
            if probe():
                return
        except OSError:
            pass
        time.sleep(0.1)
    raise TimeoutError("devnet process did not become ready")


class Network:
    run_args = ()
    def __init__(self, root):
        self.root = root
        self.url = f"http://127.0.0.1:{port()}"
        self.client = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        self.cli = os.environ["CLI"]
        self.contracts = Path(os.environ["contracts"])
        self.common = ("--contracts-dir", self.contracts)
        self.admission = root / "admission.json"
        self.funding = ("--admission-config", self.admission, *self.common)
        self.budget = ("--max-fee", FEE)
        self.keys = {}
        self.pub = {}
        for name in (*ROLES, "fees", "wallet", "receiver"):
            path = root / (name + ".key")
            with path.open("x") as f:
                f.write(secrets.token_hex(32))
            self.keys[name] = path
            self.pub[name] = self.dev("derive-operator-pubkey", "--private-key-file", path, "--json")[
                "pubkey_sec1"
            ]
        self.owner = ("--private-key-file", self.keys["fees"])
        self.order = sorted(ROLES, key=lambda k: ckb(lock(self.pub[k])))

    @contextlib.contextmanager
    def hubs(self):
        with contextlib.ExitStack() as stack:
            self.stop_hubs = stack.close
            self.endpoints = {}
            for who in ("wallet", "receiver"):
                home = self.root / who
                home.mkdir()
                url = f"127.0.0.1:{port()}"
                token = secrets.token_hex(32)
                auth = home / "auth"
                auth.write_text(token)
                pubkey = self.pub[who].removeprefix("0x")
                cmd = [
                    os.environ["TAG_CLI"],
                    "hub",
                    "serve",
                    "--network",
                    "devnet",
                    "--listen",
                    url,
                    "--state-path",
                    home / "hub.db",
                    "--pubkey",
                    pubkey,
                    "--auth-token-file",
                    auth,
                    "--ckb-rpc-url",
                    self.url,
                ]
                if who == "receiver":
                    cmd += ["--invoice-private-key-file", self.keys[who]]
                proc = stack.enter_context(running(cmd, home / "hub.log"))
                endpoint = "http://" + url

                def healthy(endpoint=endpoint, token=token):
                    req = urllib.request.Request(
                        endpoint + "/api/health", headers={"Authorization": "Bearer " + token}
                    )
                    with self.client.open(req, timeout=2) as r:
                        return r.status == 200

                ready(proc, healthy)
                self.endpoints[who] = {"url": endpoint, "token": token, "pubkey": pubkey}
            yield

    def invoice(self, review, amount, description):
        cursor = self.root / "receiver" / "cursor.json"
        prior = json.loads(cursor.read_text()) if cursor.exists() else None
        request = dict(
            **self.endpoints,
            after=prior,
            channel=review["channel_id"],
            context=review["funding_context_id"],
            capacity=DEPOSIT - OPENING,
            opening=OPENING,
            amount=amount,
            description=description,
        )
        proc = subprocess.run(
            [os.environ["SDK"]],
            input=json.dumps(request),
            text=True,
            capture_output=True,
            timeout=40,
            check=False,
        )
        check(proc.returncode == 0, "invoice reader: " + proc.stderr[:360])
        local = json.loads(proc.stdout)
        check(
            local["status"] == "paid"
            and not local["channel_changed"]
            and local["credit_verified"] is False,
            "local event confused with verified credit",
        )
        return local

    def run(self, *cmd, reject=None, binary=None):
        p = subprocess.run(
            [binary or self.cli, *map(str, cmd)], capture_output=True, text=True, timeout=100, check=False
        )
        if reject:
            check(
                p.returncode and reject.lower() in p.stderr.lower(), "unexpected refusal: " + p.stderr[:320]
            )
            return
        if p.returncode:
            raise RuntimeError(f"{cmd[0]} {cmd[4] if cmd[0] == 'devnet' else ''}: {p.stderr[:480]}")
        return json.loads(p.stdout)

    def dev(self, *cmd, **kw):
        return self.run("devnet", "--devnet-only", "--rpc-url", self.url, *cmd, **kw)

    def rpc(self, method, *params):
        body = json.dumps({"id": 1, "jsonrpc": "2.0", "method": method, "params": params}).encode()
        req = urllib.request.Request(self.url, body, {"Content-Type": "application/json"})
        with self.client.open(req, timeout=5) as r:
            result = json.load(r)
        check(not result.get("error"), f"CKB RPC failed for {method}")
        return result["result"]

    @contextlib.contextmanager
    def start(self):
        node = self.root / "node"
        binary = os.environ["CKB_BIN"]
        rpc = self.url.rsplit(":", 1)[1]
        p2p = str(port())
        while rpc == p2p:
            p2p = str(port())
        subprocess.run(
            [
                binary,
                "init",
                "-C",
                node,
                "--chain",
                "dev",
                "--rpc-port",
                rpc,
                "--p2p-port",
                p2p,
                "--ba-code-hash",
                SECP,
                "--ba-arg",
                hx(args(self.pub["fees"])),
                "--ba-hash-type",
                "type",
                "--log-to",
                "stdout",
            ],
            check=True,
            stdout=subprocess.DEVNULL,
        )
        # Redirect one ordinary dev genesis award to our disposable fee wallet.
        spec = node / "specs/dev.toml"
        parts = spec.read_text().split("[[genesis.issued_cells]]")
        award = parts[2].splitlines()
        for n, line in enumerate(award):
            if line.startswith("lock."):
                award[n] = ""
        parts[2] = "\n".join(award) + (
            f'\nlock.code_hash = "{SECP}"\nlock.hash_type = "type"\n'
            f'lock.args = "{hx(args(self.pub["fees"]))}"\n'
        )
        spec.write_text("[[genesis.issued_cells]]".join(parts))
        config = node / "ckb.toml"
        text = config.read_text().replace("0.0.0.0", "127.0.0.1")
        rows = text.splitlines()
        for n, row in enumerate(rows):
            if row.startswith("modules = [") and "IntegrationTest" not in row:
                extra = '"Indexer", ' if "--indexer" in self.run_args and '"Indexer"' not in row else ""
                rows[n] = row.replace("[", '["IntegrationTest", ' + extra, 1)
        config.write_text("\n".join(rows) + "\n")
        with running([binary, "-C", node, "run", *self.run_args], self.root / "node.log") as proc:
            ready(proc, lambda: self.rpc("get_tip_header"))
            check("dev" in self.rpc("get_blockchain_info")["chain"].lower(), "not a dev chain")
            self.genesis = self.rpc("get_block_hash", "0x0")
            self.mine(6)
            self.deploy()
            yield

    def mine(self, n):
        target = int(self.rpc("get_tip_block_number"), 16) + n
        for _ in range(6):
            height = int(self.rpc("get_tip_block_number"), 16)
            if height >= target:
                return
            self.dev("mine", "--blocks", target - height, "--json")
            time.sleep(0.08)
        check(int(self.rpc("get_tip_block_number"), 16) >= target, "chain did not advance")

    def deploy(self):
        deployed = self.dev("deploy-contracts", *self.common, *self.owner, "--json")
        check(
            all(t["status"].lower() == "committed" for t in deployed["transactions"]),
            "deployment did not commit",
        )
        scripts = {s["name"]: s for s in deployed["scripts"]}
        manifest = json.loads(Path("release/factory-preproduction/contracts.json").read_text())
        self.codes = {s["name"]: s["ckb_data_hash"] for s in manifest["scripts"]}
        self.deps = []
        for name in ("morph-state-lock", "morph-state-type", "morph-vault-lock"):
            check(self.codes[name] == scripts[name]["data_hash"], "wrong deployment")
            self.deps.append(dict(scripts[name]["out_point"], dep_type="code"))
        genesis = self.rpc("get_block_by_number", "0x0")
        self.deps.append(
            {"tx_hash": genesis["transactions"][1]["hash"], "index": 0, "dep_type": "dep_group"}
        )
        self.deps.sort(key=lambda d: (d["tx_hash"], d["index"]))
        self.dev(
            "factory",
            "admission-config",
            "--no-real-assets",
            *self.common,
            "--ledger",
            self.root / "ledger.json",
            "--output",
            self.admission,
        )

    def fee_cell(self):
        height = int(self.rpc("get_tip_block_number"), 16)
        for n in range(height - 1, 0, -1):
            coinbase = self.rpc("get_block_by_number", hex(n))["transactions"][0]
            for i, o in enumerate(coinbase["outputs"]):
                if o["lock"]["args"] == hx(args(self.pub["fees"])) and int(o["capacity"], 16) > 900 * CKB:
                    point = {"tx_hash": coinbase["hash"], "index": hex(i)}
                    if self.rpc("get_live_cell", point, False)["status"] == "live":
                        return {"tx_hash": coinbase["hash"], "index": i}
        raise ValueError("no unspent development reward")

    def descriptor(self, paid):
        # Descriptor 7, one ordinary CKB Vault, no conditions or token amounts.
        data = struct.pack("<HBB", 7, 1, 0)
        for who in [*self.order, "fees"]:
            data += ckb(lock(self.pub[who]))
        data += bytes(33)
        for who in self.order:
            amount = DEPOSIT - OPENING - paid if who == "payer" else OPENING + paid
            data += struct.pack("<QQ16x", RESERVE, amount)
        return hx(data)

    def prepare(self, directory):
        participant_keys = sorted(self.pub[who] for who in ROLES)
        terms = {
            "schema": "morph.multi_asset_root_terms.v1",
            "participants": participant_keys,
            "participant_locks_hex": [hx(lock(self.pub[name])) for name in self.order],
            "carrier_refund_lock_hex": hx(lock(self.pub["fees"])),
            "descriptor_hex": self.descriptor(0),
            "challenge_blocks": str(DELAY),
            "type_scripts_hex": [],
            "cell_deps": self.deps,
            "funders": [
                {
                    "pubkey": self.pub["fees"],
                    "inputs": [self.fee_cell()],
                    "ckb_contribution": str(2 * RESERVE + DEPOSIT + CARRIER),
                    "fee_contribution": str(FEE),
                    "tokens": [],
                }
            ],
        }
        terms_path = write(directory / "terms.json", terms)
        draft = directory / "draft.json"
        review = self.dev(
            "multi-asset-funding-prepare",
            *self.funding,
            *self.budget,
            "--terms",
            terms_path,
            "--output",
            draft,
        )
        check(
            review["chain_id"] == self.genesis
            and review["vault_count"] == 1
            and int(review["state_carrier_capacity"]) == CARRIER,
            "wrong initial draft",
        )
        return review


class Channel:
    def __init__(self, net, name):
        self.net = net
        self.dir = net.root / name
        self.dir.mkdir()
        self.review = net.prepare(self.dir)
        self.journals = {}
        self.store = ("--store-dir", self.dir / "operator")
        self.signers = {}
        for who in ROLES:
            root = self.dir / who
            root.mkdir()
            self.journals[who] = root / "session.json"
            self.session(
                who,
                "init",
                *net.funding,
                "--draft",
                self.dir / "draft.json",
                "--local-pubkey",
                net.pub[who],
                funding=True,
            )
            deployment = {
                name.replace("-", "_"): {"code_hash": net.codes["morph-" + name], "hash_type": 2}
                for name in ("state-type", "state-lock", "vault-lock")
            }
            config = {
                "schema": "morph.participant_signer_config.v1",
                "socket": str(root / "key.sock"),
                "journal": str(self.journals[who]),
                "rpc_url": net.url,
                "expected_pubkey": net.pub[who],
                "network_genesis": net.genesis,
                "chain_id": net.genesis,
                "channel_id": self.review["channel_id"],
                "deployments": [deployment],
                "targets": ["root_exit", "root_creation", "update", "cooperative_close"],
            }
            self.signers[who] = write(root / "signer.json", config)

    def session(self, who, *cmd, funding=False):
        name = "multi-asset-funding-session" if funding else "multi-asset-session"
        return self.net.run(name, "--session", self.journals[who], *cmd)

    def exchange(self, target, intent, close=None):
        funding = target in ("exit", "creation")
        receipts = {}
        for who in ROLES:
            config = self.signers[who]
            sock = config.parent / "key.sock"
            cmd = [
                self.net.cli,
                "participant-signer-serve",
                "--once",
                "--config",
                config,
                "--private-key-file",
                self.net.keys[who],
            ]
            with running(cmd, self.dir / "signer.log") as proc:
                ready(proc, sock.is_socket)
                sign = (
                    ("cooperative-close", "sign", "--transaction-hash", close)
                    if close
                    else ("sign", "--target", target)
                )
                receipt = self.session(who, *sign, "--signer-config", config, funding=funding)
                check(proc.wait(10) == 0, "signer did not complete")
            # Retrying in a fresh CLI must reuse the durable receipt with the key service stopped.
            if not close:
                again = self.session(who, *sign, "--signer-config", config, funding=funding)
                check(again == receipt, "receipt drift after restart")
            receipts[who] = write(config.parent / (intent + ".json"), receipt)
        for who, peer in (ROLES, ROLES[::-1]):
            add = (
                ("cooperative-close", "add-signature", "--transaction-hash", close)
                if close
                else ("add-signature", "--target", target)
            )
            self.session(who, *add, "--signature", receipts[peer], funding=funding)

    def export(self, action, funding=False):
        saved = {}
        for who in ROLES:
            saved[who] = self.session(
                who, action, "--store-dir", self.dir / who / "recovery", funding=funding
            )
        package = Path(saved["merchant"]["recovery_package"])
        check(
            package.read_bytes() == Path(saved["payer"]["recovery_package"]).read_bytes(),
            "participants saved different recovery evidence",
        )
        return package, saved["payer"].get("transaction")

    def fee_point(self):
        o = self.net.fee_cell()
        return o["tx_hash"] + ":" + str(o["index"])

    def transact(self, action, package, source, **kw):
        return self.net.dev(
            "multi-asset-transact",
            "--operation",
            action,
            "--package",
            package,
            "--state-out-point",
            source,
            "--fee-out-point",
            self.fee_point(),
            "--fee",
            FEE,
            *self.net.budget,
            *self.net.common,
            *self.store,
            "--mine-blocks",
            4,
            "wallet",
            *self.net.owner,
            **kw,
        )

    def activate(self):
        n = self.net
        self.exchange("exit", "exit")
        initial, _ = self.export("export-recovery", funding=True)
        self.exchange("creation", "creation")
        package, tx = self.export("export", funding=True)
        check(package.read_bytes() == initial.read_bytes(), "exit changed before funding")
        signed = n.dev(
            "multi-asset-funding-wallet-sign",
            *n.funding,
            "--terms",
            self.dir / "terms.json",
            "--transaction",
            tx,
            "--package",
            package,
            *n.budget,
            *n.owner,
            *self.store,
        )
        funding = n.dev(
            "multi-asset-funding-submit",
            *n.funding,
            "--package",
            package,
            "--transaction",
            signed["transaction"],
            *n.budget,
            *self.store,
            "--mine-blocks",
            4,
        )
        check(funding["tx_hash"] == self.review["transaction_hash"], "unexpected funding body")
        self.funding = funding["tx_hash"]
        self.height = int(funding["block_number"])
        active = self.transact("activate", initial, self.funding + ":0")
        self.active = active["tx_hash"] + ":0"
        n.mine(4)
        for who in ROLES:
            self.session(
                who,
                "confirm",
                "--rpc-url",
                n.url,
                "--state-out-point",
                self.active,
                "--min-confirmations",
                4,
                "--archive-dir",
                self.dir / who / "archive",
                *n.common,
                funding=True,
            )
        self.initial = package
        print("funded", self.funding, "active", self.active)
        return package

    def pay(self, state, total):
        offer = self.session("payer", "propose", "--descriptor-hex", self.net.descriptor(total))
        msg = write(self.dir / f"offer-{state}.json", offer)
        self.session("merchant", "accept", "--proposal", msg)
        self.exchange("update", f"update-{state}")
        p, _ = self.export("commit")
        return p

    def verify(self, package, number, total):
        n = self.net
        cmd = ("validate-multi-asset-package", package, "--json")
        proof = n.run(*cmd)
        check(proof == n.run(*cmd, binary=os.environ["TAG_CLI"]), "release reader disagrees")
        position = n.run(package, binary=os.environ["CREDIT"])
        amounts = {"payer": DEPOSIT - OPENING - total, "merchant": OPENING + total}
        check(
            position["package_id"] == proof["package_id"]
            and position["chain_id"] == n.genesis
            and position["participant_locks"] == [hx(ckb(lock(n.pub[who]))) for who in n.order]
            and position["refund_lock"] == hx(ckb(lock(n.pub["fees"])))
            and position["reserves"] == [str(RESERVE)] * 2
            and position["business_ckb"] == [str(amounts[who]) for who in n.order],
            "wrong signed terms",
        )
        check(
            proof["channel_id"] == self.review["channel_id"]
            and proof["funding_context_id"] == self.review["funding_context_id"]
            and proof["signer_pubkeys"] == sorted(n.pub[role] for role in ROLES)
            and proof["vaults_bound"]
            and proof["vault_count"] == 1
            and int(proof["state_number"]) == number
            and int(proof["state_carrier_capacity"]) == CARRIER
            and proof["capability"] == {"kind": "ordinary"}
            and proof["assets"]
            == [
                {
                    "type_hash": None,
                    "reserve": str(2 * RESERVE),
                    "business_ckb": str(DEPOSIT),
                    "amount": "0",
                }
            ],
            "wrong recovery context",
        )
        return proof["package_id"]

    def check_live(self):
        # The original bound State and the complete one-Vault funding context
        # must both still exist before accepting the experiment's evidence.
        for tx, index in ((self.funding, 1), (self.active.split(":")[0], 0)):
            data = self.net.rpc("get_transaction", tx)["tx_status"]
            check(
                data["status"] == "committed"
                and self.net.rpc("get_block_hash", data["block_number"]) == data["block_hash"],
                "noncanonical channel",
            )
            status = self.net.rpc("get_live_cell", {"tx_hash": tx, "index": hex(index)}, False)
            check(status["status"] == "live", "closed or disputed channel")

    def cooperative(self, package):
        n = self.net
        draft = self.dir / "close.json"
        plan = ("--package", package, *n.common, *n.budget, "--min-confirmations", 4)
        review = n.dev(
            "multi-asset-close",
            "prepare",
            *plan,
            "--state-out-point",
            self.active,
            "--fee-out-point",
            self.fee_point(),
            "--fee-pubkey",
            n.pub["fees"],
            "--fee",
            FEE,
            "--output",
            draft,
        )
        tx = review["transaction_hash"]
        for who in ROLES:
            self.session(who, "cooperative-close", "prepare", "--draft", draft)
        self.exchange("close", "close", close=tx)
        authorized = self.dir / "authorized.tx"
        signed = self.dir / "signed.tx"
        self.session(
            "merchant", "cooperative-close", "export", "--transaction-hash", tx, "--output", authorized
        )
        wallet = n.dev(
            "multi-asset-close",
            "wallet-sign",
            *plan,
            "--draft",
            draft,
            "--transaction",
            authorized,
            *n.owner,
            "--output",
            signed,
        )
        check(wallet["transaction_hash"] == tx, "fee wallet changed approved transaction")
        submit = (
            "multi-asset-close",
            "submit",
            *plan,
            "--draft",
            draft,
            "--transaction",
            signed,
            "--store-dir",
            self.dir / "submitted",
            "--operation-store",
            self.dir / "operation.db",
            "--mine-blocks",
            4,
        )
        result = n.dev(*submit)
        n.mine(4)
        again = n.dev(*submit)
        check(tx == result["transaction_hash"] == again["transaction_hash"], "close replay changed")
        self.exit_evidence = {"approved": tx, "replay": again["transaction_hash"]}
        return tx

    def watch(self):
        profile = self.dir / "profile.json"
        if not profile.exists():
            write(profile, self.net.dev("publication-profile-fixture", "--json"))
        policy = json.loads(profile.read_text())
        check(policy["window"]["configured_challenge_blocks"] == DELAY, "wrong challenge period")
        return self.net.dev(
            "multi-asset-watch",
            *self.net.common,
            "--fee-out-point",
            self.fee_point(),
            "--store-dir",
            self.dir / "merchant" / "recovery",
            "--channel-id",
            self.review["channel_id"],
            "--from-block",
            self.height,
            "--cursor-file",
            self.dir / "watch.db",
            "--alert-file",
            self.dir / "alerts.jsonl",
            "--publication-profile",
            profile,
            "--attempt-log",
            self.dir / "attempts.jsonl",
            "--detection-depth",
            1,
            "--timeout-secs",
            2,
            "--poll-ms",
            100,
            "--max-fee",
            policy["fee"]["max_fee"],
            "--mine-blocks",
            4,
            "wallet",
            *self.net.owner,
        )

    def unilateral(self, stale, latest):
        # Only the receiver's recovery store and independent fee wallet remain online.
        n = self.net
        n.stop_hubs()
        idle = self.watch()
        check(idle["caught_up"] and not idle["publication"], "watch closed a healthy channel")
        old = self.transact("publish", stale, self.active)
        obsolete = old["tx_hash"] + ":0"
        observed = self.watch()
        new = observed["publication"]
        check(new and observed["selected"]["state_number"] == "3", "watch missed latest credit")
        check(
            observed["observed"]["state_number"] == "2" and observed["observed"]["out_point"] == obsolete,
            "unexpected challenge source",
        )
        point = new["tx_hash"] + ":0"
        self.transact("finalise", latest, point, reject="not matured")
        n.mine(DELAY)
        result = self.transact("finalise", latest, point)
        check(
            int(result["block_number"]) >= int(new["block_number"]) + DELAY,
            "finalised before challenge maturity",
        )
        self.exit_evidence = {
            "stale": old["tx_hash"],
            "corrected": new["tx_hash"],
            "observed": observed["observed"]["state_number"],
            "selected": observed["selected"]["state_number"],
            "last_scanned": observed["scanned_to_block"],
            "challenge": DELAY,
            "hubs_stopped": True,
            "early_finalise_rejected": True,
            "published_at": new["block_number"],
            "finalised_at": result["block_number"],
        }
        return result["tx_hash"]

    def payouts(self, tx, total):
        n = self.net
        data = n.rpc("get_transaction", tx)
        status = data["tx_status"]
        check(
            status["status"] == "committed"
            and n.rpc("get_block_hash", status["block_number"]) == status["block_hash"],
            "exit not canonical",
        )
        outputs = data["transaction"]["outputs"]
        for who, amount in (
            ("payer", RESERVE + DEPOSIT - OPENING - total),
            ("merchant", RESERVE + OPENING + total),
            ("fees", CARRIER),
        ):
            script = {"code_hash": SECP, "hash_type": "type", "args": hx(args(n.pub[who]))}
            matches = [
                i
                for i, o in enumerate(outputs)
                if o["lock"] == script and o["type"] is None and int(o["capacity"], 16) == amount
            ]
            check(len(matches) == 1, "wrong final output for " + who)
            check(
                n.rpc("get_live_cell", {"tx_hash": tx, "index": hex(matches[0])}, False)["status"]
                == "live",
                "missing payout",
            )
        for txid, i in ((self.funding, 1), (self.active.split(":")[0], 0)):
            check(
                n.rpc("get_live_cell", {"tx_hash": txid, "index": hex(i)}, False)["status"] != "live",
                "source still live",
            )
        print("confirmed exit", tx, "merchant credit", total)


def rejected(call):
    try:
        call()
    except ValueError:
        return True
    raise AssertionError("unrelated recovery proof was accepted")


def fingerprint(value):
    return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(",", ":")).encode()).hexdigest()


@contextlib.contextmanager
def ledger():
    if sys.argv[1:] != ["--ledger"]:
        check(len(sys.argv) == 1, "unexpected station argument")
        yield None
        return
    script = Path(__file__).resolve().parents[2] / "signin/station/bridge.js"
    with subprocess.Popen(["node", script], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as proc:
        def request(cmd, **fields):
            print(json.dumps(dict(cmd=cmd, **fields)), file=proc.stdin, flush=True)
            response = proc.stdout.readline()
            check(response, "station bridge stopped")
            return json.loads(response)

        try:
            yield request
        finally:
            proc.stdin.close()
            check(proc.wait(timeout=15) == 0, "station ledger did not close cleanly")


def purchase(ch, number, previous, paid, amount):
    """One strictly sequential, preassigned state transition per invoice in this fixture.

    An ordinary Morph descriptor commits allocations, not an invoice ID. The local
    binding must precede signatures. Do not turn a balance delta from another flow
    into an automatic game entitlement.
    """
    n = ch.net
    before = ch.verify(previous, number - 1, paid)
    ch.check_live()
    check(0 < amount <= DEPOSIT - OPENING - paid, "insufficient remaining business CKB")
    terms = {
        "service": "nursery-slot-devnet",
        "asset": "ckb",
        "shannons": amount,
        "network": n.genesis,
        "recipient": n.pub["merchant"],
        "issuer": n.pub["receiver"],
        "payer": n.pub["payer"],
        "wallet": n.pub["wallet"],
        "channel": ch.review["channel_id"],
        "context": ch.review["funding_context_id"],
        "state": number,
        "previous": before,
    }
    if n.ledger:
        terms.update(shannons=str(amount), state=str(number))
        terms = n.ledger("reserve", terms=terms, available=str(DEPOSIT - OPENING - paid))
    digest = fingerprint(terms)
    prefix = ch.dir / "merchant" / f"state-{number}"
    write(prefix.with_suffix(".order"), terms)
    invoice = n.invoice(ch.review, amount, "Wildbound nursery " + digest)
    # In particular, the unmodified package is still valid but cannot be
    # counted toward this invoice, regardless of its Hub status.
    rejected(lambda: ch.verify(previous, number, paid + amount))
    binding = {"terms": digest, **invoice}
    write(prefix.with_suffix(".invoice"), binding)
    if n.ledger:
        local = n.ledger("local", terms=terms, binding=binding)
    # Move the receiver cursor only after recording the bound observation.
    cursor = n.root / "receiver" / "cursor.json"
    write(cursor.with_suffix(".tmp"), invoice["cursor"]).replace(cursor)
    tip = n.rpc("get_tip_header")["hash"]
    latest = ch.pay(number, paid + amount)
    check(n.rpc("get_tip_header")["hash"] == tip, "unexpected mining during payment")
    rejected(lambda: ch.verify(latest, number, paid + amount + 1))
    package_id = ch.verify(latest, number, paid + amount)
    merchant = hx(ckb(lock(n.pub["merchant"])))
    sdk = os.environ["CREDIT"]
    n.run(previous, latest, merchant, amount + 1, binary=sdk, reject="unexpected CKB allocation")
    credit = n.run(previous, latest, merchant, amount, binary=sdk)
    check(credit["package_id"] == package_id, "signed credit mismatch")
    check(ch.verify(previous, number - 1, paid) == before, "previous state changed")
    ch.check_live()
    evidence = {
        "order": terms,
        "local_record": binding,
        "signed_recovery": package_id,
        "merchant_business": OPENING + paid + amount,
        "prior_state_rejected": True,
        "off_by_one_rejected": True,
        "tip": tip,
    }
    record = write(prefix.with_suffix(".receipt"), evidence)
    # Read in a fresh verifier. Nothing outside the development ledger consumes this result.
    restored = json.loads(record.read_text())
    check(
        restored == evidence and ch.verify(latest, number, paid + amount) == restored["signed_recovery"],
        "non-reproducible credit evidence",
    )
    if n.ledger:
        delivery = n.ledger("verified", proof=dict(restored, transition="ordinary"))
        evidence["station"] = {**local, **delivery}
    return latest, evidence


def exercise(n, mode):
    ch = Channel(n, mode)
    initial = ch.activate()
    first, one = purchase(ch, 2, initial, 0, CKB)
    latest, two = purchase(ch, 3, first, CKB, 2 * CKB)
    for field in ("invoice", "payment_hash", "event"):
        check(one["local_record"][field] != two["local_record"][field], "duplicate Hub reference")
    a, b = [r["local_record"]["cursor"] for r in (one, two)]
    check(
        a["source_id"] == b["source_id"] and int(a["revision"]) < int(b["revision"]),
        "non-monotonic receiver cursor",
    )
    if mode == "cooperative":
        tx = ch.cooperative(latest)
    else:
        tx = ch.unilateral(first, latest)
    total = 3 * CKB
    ch.payouts(tx, total)
    rejected(ch.check_live)
    return {
        "mode": mode,
        "funding": ch.funding,
        "active": ch.active,
        "orders": [one, two],
        "recovery": ch.exit_evidence,
        "exit_tx": tx,
        "state_carrier": CARRIER,
        "merchant_reserve": RESERVE,
        "merchant_opening": OPENING,
        "merchant_output": RESERVE + OPENING + total,
        "net_shannons": total,
    }


def main():
    os.umask(0o077)
    with tempfile.TemporaryDirectory(prefix=".wb-", dir=Path.home()) as tmp:
        net = Network(Path(tmp))
        with net.start(), net.hubs(), ledger() as net.ledger:
            runs = [exercise(net, mode) for mode in ("cooperative", "unilateral")]
            evidence = {
                "schema": "wildbound.station.devnet.v1",
                "hub": os.environ["HUB_REV"],
                "chain": os.environ["CHAIN_REV"],
                "credit_reader": os.environ["CREDIT_REV"],
                "genesis": net.genesis,
                "contracts": net.codes,
                "node": subprocess.check_output([os.environ["CKB_BIN"], "--version"], text=True).strip(),
                "node_sha256": hashlib.sha256(Path(os.environ["CKB_BIN"]).read_bytes()).hexdigest(),
                "paid_play": False,
                "jobs_granted": 0,
                "runs": runs,
            }
            if net.ledger:
                evidence["schema"] = "wildbound.station.orders.devnet.v1"
                evidence["test_ledger"] = net.ledger("hatch")
                evidence["jobs_granted"] = len(evidence["test_ledger"]["jobs"])
    out = Path(os.environ["STATION_REPORT"])
    out.mkdir(parents=True, exist_ok=True)
    report = out / "evidence.json"
    write(out / (secrets.token_hex(12) + ".tmp"), evidence).replace(report)
    print(report)


if __name__ == "__main__":
    main()
