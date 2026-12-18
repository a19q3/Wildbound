"""Disposable, loopback-only Spore v3 and Morph asset settlement exercise."""

import hashlib
import json
import os
import struct
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "station"))
from devnet import CKB, SECP, Network, args, check, ckb, hx, port, raw, ready, running

TYPE_ID = hx(bytes(25) + b"TYPE_ID")
PUB = [
    "0x031b84c5567b126440995d3ed5aaba0565d71e1834604819ff9c17f5e9d5dd078f",
    "0x024d4b6cd1361032ca9bd2aeb9d900aa4d45d9ead80ac9423374c451a7254d0766",
]
TARGET = "riscv64imac-unknown-none-elf"
FEE = 1_000_000
SINCE = (1 << 63) | 24


def helper(op, **fields):
    return json.loads(subprocess.check_output(
        [os.environ["REPLAY"], "--chain"], input=json.dumps(dict(op=op, **fields)),
        text=True, timeout=15,
    ))


def registry(op, **fields):
    check(not os.environ.get("WILDBOUND_PAIR_OFFLINE"), "registry contacted during unilateral settlement")
    bridge = Path(__file__).resolve().parents[2] / "signin" / "spore" / "observer.js"
    return json.loads(subprocess.check_output(
        ["node", bridge], input=json.dumps(dict(op=op, **fields)), text=True, timeout=45,
    ))


def script(code, arg, mode="type"):
    return {"hash_type": mode, "code_hash": code, "args": hx(arg)}


def script_hash(s):
    arg = raw(s["args"])
    mode = {"type": 1, "data1": 2, "data2": 4}[s["hash_type"]]
    return hx(ckb(struct.pack("<4I", len(arg) + 53, 16, 48, 49) + raw(s["code_hash"])
                  + struct.pack("<BI", mode, len(arg)) + arg))


WALLET = [script(SECP, args(pub)) for pub in PUB]
IMMUTABLE = script(hx(ckb(b"morph spore immutable deployment lock v1")), b"", "data1")


def output(amount, owner, ty=None, data="0x"):
    return {"capacity": hex(amount), "lock": owner, "type": ty}, data


def point(tx, index):
    return {"tx_hash": tx, "index": hex(index)}


def packed(p):
    return raw(p["tx_hash"]) + struct.pack("<I", int(p["index"], 16))


def type_id(first, index):
    return ckb(bytes(8) + packed(first) + struct.pack("<Q", index))


def capacity(cell):
    return int(cell["capacity"], 16)


def snapshot(birth, config, authority, history):
    return dict(version=1, birth=birth, config=config, state_outpoint=hx(packed(authority)),
                events=[u["action"]["event"] for u in history], witness=history[-1]["witness"])


def observation(genesis, spore_cell, rna_cell):
    spore, native = spore_cell
    rna, checkpoint = rna_cell
    check(spore["lock"] == rna["lock"], "split pair during recovery")
    return dict(genesis=genesis, spore_type=script_hash(spore["type"]), rna_type=script_hash(rna["type"]),
                native=native, checkpoint=checkpoint)


def recover_files(directory, journal=None, *, refuse=False):
    cmd = [os.environ["REPLAY"], "--recover", directory / "observation.json", directory / "snapshot.json"]
    if journal is not None:
        cmd.append(journal)
    p = subprocess.run(cmd, capture_output=True, text=True, timeout=15)
    if refuse:
        check(p.returncode == 1 and p.stderr.startswith("Error:"), "invalid recovery was not rejected")
        return
    check(p.returncode == 0, "recovery failed: " + p.stderr[:140])
    return json.loads(p.stdout)


def archive(directory, anchor, compact, history, expected_identity):
    directory.mkdir(parents=True)
    # Two independently readable local exports. A real deployment must
    # separate their failure domains. No server database is needed to open one.
    data = json.dumps([u["action"] for u in history], sort_keys=True, separators=(",", ":")).encode()
    digest = ckb(data).hex()
    for party in ("sender", "receiver"):
        path = directory / party / (digest + ".json")
        path.parent.mkdir()
        path.write_bytes(data)
    (directory / "observation.json").write_text(json.dumps(anchor))
    (directory / "snapshot.json").write_text(json.dumps(compact))
    result = recover_files(directory, path)
    progress = history[-1]["progress"]
    check(result["verified_journal"] == digest and result["identity"] == expected_identity
          and all(progress[k] == result[k] for k in ("skill", "mastery", "completed", "revision", "remaining")),
          "buyer could not recover the offered progression")
    return result


def verify_archive(directory, result):
    name = result["verified_journal"] + ".json"
    check(recover_files(directory, directory / "sender" / name) == result, "missing sender backup")
    check(recover_files(directory, directory / "receiver" / name) == result, "missing receiver backup")
    check(recover_files(directory) == dict(result, verified_journal=None), "snapshot needs the journal")
    # Isolate the negative probes from both exported copies.
    with tempfile.TemporaryDirectory() as tmp:
        trial = Path(tmp)
        compact = json.loads((directory / "snapshot.json").read_text())
        anchor = json.loads((directory / "observation.json").read_text())
        journal = json.loads((directory / "receiver" / name).read_text())
        journal[0]["signatures"][0] = journal[0]["signatures"][1]
        invalid = trial / name
        invalid.write_text(json.dumps(journal))
        recover_files(directory, invalid, refuse=True)
        (trial / "observation.json").write_text(json.dumps(anchor))
        for patch in (dict(version=2), dict(events=compact["events"][:-1]),
                      dict(state_outpoint=hx(bytes(36))), dict(witness="0x01"),
                      dict(birth=dict(compact["birth"], look=compact["birth"]["look"] + 1))):
            (trial / "snapshot.json").write_text(json.dumps({**compact, **patch}))
            recover_files(trial, refuse=True)
        (trial / "snapshot.json").write_text(json.dumps(compact))
        checkpoint = bytearray(raw(anchor["checkpoint"]))
        checkpoint[-1] ^= 1
        (trial / "observation.json").write_text(json.dumps(dict(anchor, checkpoint=hx(checkpoint))))
        recover_files(trial, refuse=True)


class Rejected(Exception):
    pass


class Chain(Network):
    def __init__(self, root):
        self.root = root
        self.url = f"http://127.0.0.1:{port()}"
        self.client = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        self.pub = {"fees": PUB[0]}
        self.committed = []
        self.rejected = []
        self.reorgs = []
        self.registered = None
        self.skill = None

    def registered_step(self, label):
        if self.registered and label.startswith("dewgullet_"):
            return label.removeprefix("dewgullet_")

    def observation(self, row):
        # Development finality is one canonical inclusion. Re-resolve the
        # current cells and the signed journal before each grant of play.
        info = self.rpc("get_transaction", row["tx"])
        status = info["tx_status"]
        check(status["status"] == "committed" and status["block_hash"] == row["block"]
              and self.rpc("get_block_hash", hex(row["height"])) == row["block"]
              and self.rpc("get_block_hash", "0x0") == self.genesis, "stale inclusion")
        tx = info["transaction"]
        body = json.loads((self.root / (row["tx"] + ".json")).read_text())
        check(tx["hash"] == row["tx"] and all(tx[k] == v for k, v in body.items()), "journal mismatch")
        step = self.registered_step(row["step"])
        first = 0 if step in ("mint", "purchase") else 1
        for i in [first, first + 1]:
            check(self.cell(point(row["tx"], i)) == (tx["outputs"][i], tx["outputs_data"][i]),
                  "changed pair")
        return dict(tx=row["tx"], block=row["block"], height=row["height"],
                    genesis=self.genesis, body=body, skill=self.skill)

    def deliver(self, row):
        step = self.registered_step(row["step"])
        check(registry("deliver", step=step, receipt=self.observation(row)) == "recalled",
              "home did not return the original individual")
        print("verified keeper, night shift and room restart after", step, flush=True)

    def rpc(self, method, *params):
        body = json.dumps({"id": 1, "jsonrpc": "2.0", "method": method, "params": params}).encode()
        req = urllib.request.Request(self.url, body, {"Content-Type": "application/json"})
        with self.client.open(req, timeout=15) as response:
            result = json.load(response)
        if result.get("error"):
            raise Rejected(method + ": " + str(result["error"])[:760])
        return result["result"]

    def mine(self, count):
        for _ in range(count):
            self.rpc("generate_block")

    def cell(self, p):
        data = self.rpc("get_live_cell", p, True)
        check(data["status"] == "live", "spent or missing input")
        return data["cell"]["output"], data["cell"]["data"]["content"]

    def prepare_step(self, step, txid, tx):
        inputs = tx["inputs"]
        i = -1 if step in ("retire", "purchase") else 0
        funding = self.rpc("get_transaction", inputs[i]["previous_output"]["tx_hash"])["transaction"]
        check(registry("prepare", step=step, tx=txid, body=tx, funding=funding) == txid,
              "reservation missing before submission")

    def change_lock(self, label, coins):
        return coins[-1]["lock"] if label.endswith("_purchase") else WALLET[0]

    def sign(self, label, tx, coins):
        groups = [[i for i, c in enumerate(coins) if c["lock"] == w] for w in WALLET]
        return helper("sign", tx=tx, groups=groups)

    def before_sign(self, label, tx):
        pass

    def submit(self, label, inputs, outputs, deps=(), witness="0x", since=0, reject=None,
               *, extra=None, prefix=()):
        coins = [self.cell(p)[0] for p in inputs]
        change = sum(map(capacity, coins)) - sum(capacity(o) for o, _ in outputs) - FEE
        check(change >= 61 * CKB, "fee input exhausted")
        result = outputs + [output(change, self.change_lock(label, coins))]
        tx = {
            "version": "0x0", "header_deps": [],
            "inputs": [{"previous_output": p, "since": hex(since if i == 0 else 0)}
                       for i, p in enumerate(inputs)],
            "outputs": [o for o, _ in result],
            "outputs_data": [d for _, d in result],
            "cell_deps": [self.secp] + [dict(out_point=p, dep_type="code") for p in deps],
            "witnesses": [witness] + ["0x"] * (len(inputs) - 1),
        }
        tx["cell_deps"][:0] = [dict(out_point=p, dep_type="code") for p in prefix]
        for i, value in (extra or {}).items():
            while len(tx["witnesses"]) <= i:
                tx["witnesses"].append("0x")
            tx["witnesses"][i] = value
        self.before_sign(label, tx)
        signed = self.sign(label, tx, coins)
        tx["witnesses"] = signed["witnesses"]
        try:
            cycles = self.rpc("estimate_cycles", tx)["cycles"]
            if reject == "Immature":
                self.rpc("test_tx_pool_accept", tx, "passthrough")
        except Rejected as exc:
            if not reject or reject not in str(exc):
                raise
            self.rejected.append({"step": label, "tx": signed["id"], "expected": reject, "error": str(exc)[:460]})
            print("rejected", label, flush=True)
            return
        check(not reject, "invalid candidate accepted: " + label)
        (self.root / (signed["id"] + ".json")).write_text(json.dumps(tx))
        step = self.registered_step(label)
        if step:
            self.prepare_step(step, signed["id"], tx)
        self.broadcast(label, tx, signed["id"], cycles)
        self.coin = point(signed["id"], len(outputs))
        return [point(signed["id"], i) for i in range(len(outputs))]

    operator = None

    def broadcast(self, label, tx, expected, cycles):
        step = self.registered_step(label)
        worker = self.operator if step else None
        if worker:
            check(registry("pending", step=step, tx=expected) == tx, "missing signed step")
            tid = worker.broadcast(label, expected)
        else:
            tid = self.rpc("send_transaction", tx, "passthrough")
        check(tid == expected, "transaction ID changed")
        for _ in range(28):
            self.mine(1)
            time.sleep(0.05)
            info = self.rpc("get_transaction", tid)
            if info and info["tx_status"]["status"] == "committed":
                break
        status = info["tx_status"]
        check(status["status"] == "committed" and
              self.rpc("get_block_hash", status["block_number"]) == status["block_hash"],
              "not canonical: " + label)
        check(info["transaction"]["witnesses"] == tx["witnesses"], "changed witnesses")
        for i, pair in enumerate(zip(tx["outputs"], tx["outputs_data"])):
            check(self.cell(point(tid, i)) == pair, "unexpected committed cell")
        for spent in (i['previous_output'] for i in tx['inputs']):
            check(self.rpc("get_live_cell", spent, False)["status"] != "live", "unspent input")
        self.committed.append({"step": label, "tx": tid, "block": status["block_hash"],
                               "height": int(status["block_number"], 16), "fee": FEE, "cycles": int(cycles, 16)})
        if worker:
            replay = any(r["tx"] == tid and r["status"] == "quarantined" for r in self.worker_log)
            worker.wait("reconciled" if replay else "confirmed", tid)
            check(registry("confirm", step=step, receipt=self.observation(self.committed[-1])) == "duplicate",
                  "worker did not commit exactly once")
        elif step:
            # Simulate losing the submission reply. Recover by the persisted
            # transaction identity in a new process without signing again.
            check(registry("pending", step=step, tx=tid) == tx, "missing pending body")
            outcome = registry("confirm", step=step, receipt=self.observation(self.committed[-1]))
            check(outcome in ("confirmed", "reconciled"), "receipt was not applied")
            if step == "retire":
                self.deliver(self.committed[-1])
        print("committed", label, tid, flush=True)

    def recover(self, labels):
        # IntegrationTest is enabled only on the private, disposable node.
        check(self.rpc("get_block_hash", "0x0") == self.genesis and
              self.url.startswith("http://127.0.0.1:") and
              "dev" in self.rpc("get_blockchain_info")["chain"].lower(), "private chain required")
        orphaned = self.committed[-len(labels):]
        check([r["step"] for r in orphaned] == labels, "unexpected rollback scope")
        old = {r["tx"]: self.observation(r) for r in orphaned if self.registered_step(r["step"])}
        del self.committed[-len(labels):]
        predecessor = self.committed[-1]["block"]
        self.rpc("truncate", predecessor)
        check(self.rpc("get_tip_header")["hash"] == predecessor, "rewind failed")
        for r in orphaned:
            status = self.rpc("get_transaction", r["tx"])
            check(not status or status["tx_status"]["status"] != "committed", "old confirmation survived")
            step = self.registered_step(r["step"])
            if step:
                if self.operator:
                    self.operator.wait("quarantined", r["tx"])
                check(registry("orphan", step=step, receipt=old[r["tx"]]) == "quarantined",
                      "lost confirmation still grants play")
        self.mine(1)
        for r in orphaned:
            # Replay only the persisted body and witnesses. No key access.
            tx = json.loads((self.root / (r["tx"] + ".json")).read_text())
            for entry in tx["inputs"]:
                self.cell(entry["previous_output"])
            if any(i["since"] == hex(SINCE) for i in tx["inputs"]):
                self.mine(24)
            cycles = self.rpc("estimate_cycles", tx)["cycles"]
            self.broadcast(r["step"], tx, r["tx"], cycles)
            replacement = self.committed[-1]
            check(replacement["block"] != r["block"], "missing new canonical inclusion")
            self.reorgs.append({"tx": r["tx"], "old": r["block"], "new": replacement["block"],
                                "old_height": r["height"], "new_height": replacement["height"],
                                "witnesses_reused": True})

    def deploy_native(self):
        block = self.rpc("get_block_by_number", "0x0")
        awards, group = block["transactions"][:2]
        self.secp = dict(out_point=point(group["hash"], 0), dep_type="dep_group")
        self.coin = next(point(awards["hash"], i) for i, c in enumerate(awards["outputs"])
                         if c["lock"] == WALLET[0] and capacity(c) > 10**16)
        roles = ("spore", "cluster", "mutant")
        ids = [type_id(self.coin, i) for i in range(3)]
        source = Path(os.environ["SPORE_SOURCE"])
        plan = self.root / "code.toml"
        plan.write_text('format = 1\nprofile = "wildbound-devnet"\n[type_ids]\n' + "".join(
            f'{name} = "{key.hex()}"\n' for name, key in zip(roles, ids)))
        dest = Path(os.environ["SPORE_TARGET"])
        env = dict(os.environ, CC_riscv64imac_unknown_none_elf=str(source / "scripts/clang-riscv.sh"),
                   SPORE_DEPLOYMENT_MANIFEST=str(plan), CARGO_TARGET_DIR=str(dest))
        subprocess.run(["cargo", "build", "-q", "--locked", "--release", "--target", TARGET,
                        "-p", "spore", "-p", "spore_extension_rust", "-p", "cluster"],
                       cwd=source, env=env, check=True, timeout=240)
        def code(name, ty=None):
            buf = Path(name).read_bytes()
            return output((len(buf) + 128) * CKB, IMMUTABLE, ty, hx(buf))

        native = [code(dest / TARGET / "release" / name, script(TYPE_ID, key))
                  for name, key in zip(("spore", "cluster", "spore_extension_rust"), ids)]
        self.spore, _, self.mutant = [script_hash(c["type"]) for c, _ in native]
        self.deps = self.submit("native_spore_v3", [self.coin], native)
        self.deps.pop(1)
        return native, code

    def deploy(self):
        native, code = self.deploy_native()
        directory = Path(os.environ["PAIR_CONTRACTS"])
        contracts = [code(directory / ("morph-" + name))
                     for name in ("rna-state-type", "spore-state-lock", "spore-vault-lock")]
        self.rna, self.state_lock, self.vault = [hx(ckb(raw(buf))) for _, buf in contracts]
        self.deps += self.submit("morph_pair", [self.coin], contracts)
        self.rule_id = type_id(self.coin, 0)
        rule = code(directory / "morph-spore-rna-mutant", script(self.mutant, self.rule_id))
        self.deps += self.submit("returning_mutant", [self.coin], [rule], [self.deps[1]])
        policy = (b"MORPHRP!" + raw(self.spore) + ckb(raw(native[0][1]))
                  + raw(self.mutant) + ckb(raw(native[2][1])) + self.rule_id
                  + ckb(raw(rule[1])) + raw(TYPE_ID) + raw(self.state_lock) + raw(self.vault))
        self.policy = hx(ckb(policy))
        policy_outputs = [output(400 * CKB, IMMUTABLE, data=hx(policy))]
        if os.environ.get("WILDBOUND_PAIR_SCHEMA"):
            policy_outputs.append(output(1_200 * CKB, WALLET[1]))
        deployed = self.submit("pair_policy", [self.coin], policy_outputs)
        self.deps.append(deployed[0])
        self.buyer_coin = deployed[-1] if len(deployed) > 1 else None
        executable_hashes = {
            role: hx(ckb(raw(buf))) for role, (_, buf) in zip(
                ("spore", "cluster", "lifecycle", "rna", "state", "vault", "rule"),
                [*native, *contracts, rule])
        }
        self.code = {"elf": executable_hashes, "spore": self.spore, "mutant": self.mutant, "rna": self.rna, "state": self.state_lock,
                     "vault": self.vault, "policy": self.policy, "rule": hx(self.rule_id), "dependencies": self.deps}

    def mint(self, kind):
        if kind == "dewgullet" and os.environ.get("WILDBOUND_PAIR_SCHEMA"):
            self.registered = registry("reserve", network=dict(
                genesis=self.genesis, contracts=dict(self.code, secp=self.secp), wallets=PUB))
        prepared = helper("prepare", kind=kind, rule_id=hx(self.rule_id), policy=self.policy,
                          registered=self.registered if kind == "dewgullet" else None)
        spore = script(self.spore, type_id(self.coin, 0))
        rna = script(self.rna, raw(script_hash(spore)) + raw(self.policy), "data1")
        native = output(407 * CKB, WALLET[0], spore, prepared["native"])
        checkpoint = output(350 * CKB, WALLET[0], rna, prepared["genesis"])
        self.submit(kind + "_missing_rna", [self.coin], [native], self.deps, reject="ValidationFailure")
        issued = self.submit(kind + "_mint", [self.coin], [native, checkpoint], self.deps)
        return prepared, issued, spore, rna

    def exercise(self, kind, cooperative):
        prepared, issued, spore, rna = self.mint(kind)
        origin = prepared["native"]
        anchor = type_id(self.coin, 0)
        state_type = script(TYPE_ID, anchor)
        state_id = script_hash(state_type)
        lock = script(self.state_lock, raw(state_id), "data1")
        vault_args = (b"MORPHMV!" + struct.pack("<HH", 2, 0) + anchor + struct.pack("<Q", SINCE)
                      + raw(state_id) + raw(script_hash(lock)))
        vault = script(self.vault, vault_args, "data1")
        birth = self.registered if kind == "dewgullet" else None
        opening = helper("open", kind=kind, registered=birth, network=self.genesis, native=origin, state=state_id,
                         spore=script_hash(spore), rna=script_hash(rna), vault=script_hash(vault))
        config = opening["config"]

        def state(body="0x"):
            return output(800 * CKB, lock, state_type, config + body[2:])

        def pair(owner, checkpoint):
            return [output(407 * CKB, owner, spore, origin), output(350 * CKB, owner, rna, checkpoint)]

        # Both parties retain the initial exit before signing funding.
        for i in range(2):
            (self.root / f"{kind}-{i}.json").write_text(json.dumps(opening))
        holding = pair(vault, opening["frozen"])
        self.submit(kind + "_invalid_freeze", [self.coin, *issued],
                    [state(), *pair(vault, prepared["genesis"])], self.deps, reject="ValidationFailure")
        funded = self.submit(kind + "_enter", [self.coin, *issued], [state(), *holding], self.deps)
        current = funded[0]
        tip = self.rpc("get_tip_header")["hash"]
        history = helper("updates", kind=kind, registered=birth, native=origin, config=config)
        recipient = 0 if birth else 1
        owner, other = WALLET[recipient], WALLET[1 - recipient]
        check(history[-1]["progress"]["beneficiary"] == recipient and history[-1]["progress"]["completed"] == 1,
              "handover or inherited work failed")
        for i in range(2):
            path = self.root / f"{kind}-{i}.json"
            path.write_text(json.dumps({**opening, "updates": history}))
        check(self.rpc("get_tip_header")["hash"] == tip, "unexpected mining during work")
        latest = history[-1]
        proof = {"mode": "cooperative" if cooperative else "challenge", "id": state_id}
        if not cooperative:
            # No further counterparty signatures. Use only the surviving copy.
            (self.root / f"{kind}-1.json").unlink()
            recovered = json.loads((self.root / f"{kind}-0.json").read_text())
            stale, latest = recovered["updates"][1], recovered["updates"][-1]
            current, = self.submit(kind + "_publish_old", [current, self.coin], [state(stale["body"])],
                                   self.deps, stale["witness"])
            proof["old"] = current
            self.submit(kind + "_bad_signature", [current, self.coin], [state(latest["body"])],
                        self.deps, stale["witness"], reject="ValidationFailure")
            current, = self.submit(kind + "_supersede", [current, self.coin], [state(latest["body"])],
                                   self.deps, latest["witness"])
            proof["correction"] = current
            self.submit(kind + "_regress", [current, self.coin], [state(stale["body"])],
                        self.deps, stale["witness"], reject="ValidationFailure")
        for p, expected in zip(funded[1:], holding):
            check(self.cell(p) == expected, "custody changed during updates")
        close = helper("exit", config=config, body=latest["body"], witness=latest["witness"],
                       outpoint=hx(packed(current)), cooperate=cooperative)
        check(close["beneficiary"] == recipient, "wrong recipient")
        checkpoint = close["checkpoint"]
        refund = output(800 * CKB, WALLET[0])
        paid = [refund, *pair(owner, checkpoint)]
        consumed = [current, *funded[1:], self.coin]
        since = 0 if cooperative else SINCE
        if not cooperative:
            self.submit(kind + "_early", consumed, paid, self.deps, close["witness"],
                        SINCE - 1, reject="ValidationFailure")
            self.submit(kind + "_not_mature", consumed, paid, self.deps, close["witness"],
                        SINCE, reject="Immature")
            self.mine(24)
        self.submit(kind + "_wrong_holder", consumed, [refund, *pair(other, checkpoint)],
                    self.deps, close["witness"], since, reject="ValidationFailure")
        wrong = bytearray(raw(checkpoint))
        wrong[-1] ^= 1
        self.submit(kind + "_wrong_lineage", consumed, [refund, *pair(owner, hx(wrong))],
                    self.deps, close["witness"], since, reject="ValidationFailure")
        if birth:
            journal = dict(kind=kind, birth=birth, identity=prepared["identity"], package=opening,
                           proof=proof, updates=history, exit=close)
            result = helper("audit", registered=registry("birth"), asset=journal, genesis=self.genesis,
                            spore=script_hash(spore), rna=script_hash(rna), native=origin,
                            outpoint=hx(packed(current)))
            check(result["recipient_lock"] == script_hash(owner), "unverified recipient")
            self.skill = latest["progress"]["skill"]
        out = self.submit(kind + "_retire", consumed, paid, self.deps, close["witness"], since)
        if not cooperative:
            self.recover([kind + "_supersede", kind + "_retire"])
        raw_state = raw(self.cell(out[2])[1])
        seq, revision, stamina = struct.unpack_from("<QQH", raw_state, 4)
        check(seq == 2 and revision == 3 and stamina == latest["progress"]["remaining"] and
              raw_state[2] == 0 and raw_state[64:] == raw(close["commitment"]),
              "settled progression mismatch")
        compact = snapshot(prepared["birth"], config, current, history)
        anchor = observation(self.genesis, self.cell(out[1]), self.cell(out[2]))
        recovered = archive(self.root / "offer" / kind, anchor, compact, history, prepared["identity"])
        check(recovered["sequence"] == seq, "unexpected recovery sequence before sale")
        sale = None
        if cooperative:
            # One atomic wallet transaction. The new owner supplies fresh test CKB,
            # the exiting owner signs both existing assets, and only the RNA
            # sequence advances. Price includes the capacity carried by the pair.
            price = 1_000 * CKB
            moved = bytearray(raw_state)
            struct.pack_into("<Q", moved, 4, seq + 1)
            successor = pair(other, hx(moved))
            reserve = self.coin
            transfer = [*out[1:], self.buyer_coin or reserve]
            seller = output(price, owner)
            self.submit(kind + "_skip_sequence", transfer, [*pair(other, checkpoint), seller],
                        self.deps, reject="ValidationFailure")
            self.submit(kind + "_split", transfer,
                        [successor[0], pair(owner, hx(moved))[1], seller],
                        self.deps, reject="ValidationFailure")
            buyer_capacity = capacity(self.cell(transfer[-1])[0])
            check(self.cell(transfer[-1])[0]["lock"] == other, "buyer funding mismatch")
            acquired = self.submit(kind + "_purchase", transfer, [*successor, seller], self.deps)
            self.recover([kind + "_purchase"])
            check(self.cell(acquired[2]) == seller and
                  capacity(self.cell(self.coin)[0]) == buyer_capacity - price - FEE,
                  "consideration did not settle")
            if self.buyer_coin:
                self.coin = reserve
            sale = {"pair": acquired[:2], "seller_payment": acquired[2], "buyer": other,
                    "seller": owner, "shannons": price, "fee": FEE, "checkpoint": hx(moved)}
        return {"kind": kind, "birth": prepared["birth"], "identity": prepared["identity"],
                "spore": spore, "rna": rna, "issued": issued, "funded": funded,
                "package": opening, "updates": history, "proof": proof,
                "exit": close, "returned": out[1:], "recipient": owner, "sale": sale}

    def audit(self, report):
        check(self.rpc("get_block_hash", "0x0") == report["genesis"], "wrong genesis")
        txs = {}
        for row in report["transactions"]:
            receipt = self.rpc("get_transaction", row["tx"])
            status = receipt["tx_status"]
            check(status["status"] == "committed" and status["block_hash"] == row["block"]
                  and self.rpc("get_block_hash", hex(row["height"])) == row["block"],
                  "noncanonical receipt")
            tx = receipt["transaction"]
            original = json.loads((self.root / (row["tx"] + ".json")).read_text())
            check(tx["hash"] == row["tx"] and all(tx[k] == v for k, v in original.items()),
                  "canonical transaction differs from signed journal")
            txs[row["tx"]] = tx
            if row["step"].startswith(("keeper_", "dewgullet_")):
                row["signed_transaction"] = original

        def history(p):
            tx = txs[p["tx_hash"]]
            i = int(p["index"], 16)
            return tx["outputs"][i], tx["outputs_data"][i]

        reviewed = []
        for asset in report["assets"]:
            mint, funded, returned = (asset[k] for k in ("issued", "funded", "returned"))
            spore, rna = asset["spore"], asset["rna"]
            state = history(funded[0])
            check(script_hash(state[0]["type"]) == asset["proof"]["id"]
                  and state[1] == asset["package"]["config"], "funding mismatch")
            native = history(mint[0])[1]
            asset_type = script_hash(spore)
            rna_type = script_hash(rna)
            check(raw(rna["args"]) == raw(asset_type) + raw(report["contracts"]["policy"]),
                  "changed RNA binding")
            check(history(funded[2])[1] == asset["package"]["frozen"], "unexpected frozen RNA")
            close = txs[returned[0]["tx_hash"]]
            spent = [v["previous_output"] for v in close["inputs"]]
            authority = asset["proof"].get("correction", funded[0])
            check(spent[:3] == [authority, *funded[1:]] and close["witnesses"][0] == asset["exit"]["witness"]
                  and close["outputs"][0] == output(800 * CKB, WALLET[0])[0], "incorrect retirement")
            if "correction" in asset["proof"]:
                old = asset["proof"]["old"]
                for state_cell, prior, update in ((old, funded[0], asset["updates"][1]),
                                                  (authority, old, asset["updates"][-1])):
                    tx = txs[state_cell["tx_hash"]]
                    check(tx["inputs"][0]["previous_output"] == prior
                          and tx["witnesses"][0] == update["witness"]
                          and history(state_cell) == (state[0], state[1] + update["body"][2:]),
                          "incorrect supersession")
                heights = {r["tx"]: r["height"] for r in report["transactions"]}
                check(heights[returned[0]["tx_hash"]] - heights[authority["tx_hash"]] >= 24
                      and int(close["inputs"][0]["since"], 16) == SINCE, "premature challenge exit")
            birth = registry("birth") if self.registered and asset["kind"] == "dewgullet" else None
            verified = helper("audit", asset=asset, registered=birth, genesis=report["genesis"], spore=asset_type,
                              rna=rna_type, native=native, outpoint=hx(packed(authority)))
            seller, buyer = WALLET if birth else reversed(WALLET)
            check(verified["recipient_lock"] == script_hash(seller) and asset["recipient"] == seller
                  and history(returned[1]) == output(350 * CKB, seller, rna, asset["exit"]["checkpoint"]),
                  "incorrect RNA outcome")
            live, owner = returned, seller
            sale = asset["sale"]
            if sale:
                live, owner = sale["pair"], buyer
                purchase = txs[live[0]["tx_hash"]]
                keys = [v["previous_output"] for v in purchase["inputs"]]
                check(keys[:2] == returned and sale["seller_payment"] == point(live[0]["tx_hash"], 2)
                      and sale["buyer"] == buyer and sale["seller"] == seller
                      and history(keys[2])[0]["lock"] == buyer and purchase["outputs"][3]["lock"] == buyer
                      and history(sale["seller_payment"]) == output(1_000 * CKB, seller)
                      and capacity(history(keys[2])[0]) - capacity(purchase["outputs"][3]) == 1_000 * CKB + FEE,
                      "missing consideration")
                after = raw(history(live[1])[1])
                before = raw(asset["exit"]["checkpoint"])
                check(after[:4] == before[:4] and after[12:] == before[12:]
                      and int.from_bytes(after[4:12], "little") == 3, "changed sale progression")
            for p in (mint[0], funded[1], returned[0], live[0]):
                cell, data = history(p)
                check(cell["type"] == spore and data == native and capacity(cell) == 407 * CKB,
                      "Spore identity changed")
            check(self.cell(live[0]) == output(407 * CKB, owner, spore, native)
                  and self.cell(live[1]) == output(350 * CKB, owner, rna, history(live[1])[1]),
                  "wrong live owner")
            compact = snapshot(asset["birth"], state[1], authority, asset["updates"])
            anchor = observation(report["genesis"], self.cell(live[0]), self.cell(live[1]))
            saved = archive(Path(os.environ["PAIR_REPORT"]).with_suffix("") / asset["kind"],
                            anchor, compact, asset["updates"], asset["identity"])
            check(saved["sequence"] == (3 if sale else 2), "wrong recovery checkpoint")
            locked = [capacity(history(p)[0]) for p in funded]
            retained = sum(capacity(history(p)[0]) for p in live)
            refund = capacity(close["outputs"][0])
            check(locked[0] == refund and sum(locked[1:]) == retained, "capacity not returned")
            fees = {}
            for row in report["transactions"]:
                if not row["step"].startswith(asset["kind"] + "_"):
                    continue
                tx = txs[row["tx"]]
                paid = (sum(capacity(history(i["previous_output"])[0]) for i in tx["inputs"])
                        - sum(map(capacity, tx["outputs"])))
                check(paid == row["fee"], "canonical fee mismatch")
                fees[row["step"]] = paid
            costs = dict(unit="shannons", spore=locked[1], rna=locked[2], state_refund=refund,
                         in_custody=sum(locked), after_exit=retained, fees=fees, fee_total=sum(fees.values()))
            reviewed.append(dict(verified, kind=asset["kind"], current=live, current_lock=script_hash(owner),
                                 recovery=saved, capacity=costs))
        return reviewed


def main():
    with tempfile.TemporaryDirectory(prefix=".pair-", dir=Path.home()) as tmp:
        n = Chain(Path(tmp))
        with n.start():
            assets = [n.exercise("dewgullet", True), n.exercise("keeper", False)]
            evidence = {"schema": "wildbound.spore.devnet.v1", "network": "dev", "genesis": n.genesis,
                        "contracts": n.code, "assets": assets, "transactions": n.committed,
                        "rejected": n.rejected, "reorgs": n.reorgs, "tip": n.rpc("get_tip_header")["hash"]}
            print("verified", len(n.committed), "transactions and", len(n.rejected), "rejections")
            check(len(n.committed) == 13 and len(n.rejected) == 14 and len(n.reorgs) == 3,
                  "incomplete receipt set")
            evidence.update(node_sha256=hashlib.sha256(Path(os.environ["CKB_BIN"]).read_bytes()).hexdigest(),
                            morph=os.environ["PAIR_REV"], spore_source=os.environ["SPORE_REV"],
                            node=subprocess.check_output([os.environ["CKB_BIN"], "--version"], text=True).strip())
            saved = n.root / "pending.json"
            saved.write_text(json.dumps(evidence))
        # Restart the real node and re-read from the journal, without broadcasting.
        with running([os.environ["CKB_BIN"], "-C", n.root / "node", "run"], n.root / "restart.log") as proc:
            ready(proc, lambda: n.rpc("get_tip_header"))
            restored = json.loads(saved.read_text())
            restored["after_restart"] = n.audit(restored)
            if n.registered:
                row = next(r for r in restored["transactions"] if r["step"] == "dewgullet_purchase")
                check(registry("confirm", step="purchase", receipt=n.observation(row)) == "duplicate",
                      "restart applied an extra delivery")
                n.deliver(row)
                result = registry("summary", step="purchase")
                check(result["identity"] == restored["assets"][0]["identity"] and result["orphaned"] == 1
                      and result["taught"] and result["purpose"] == "stable", "invalid final registry")
                restored["registry"] = result
                restored["schema"] = "wildbound.spore.registry.v1"
            check(n.rpc("get_tip_header")["hash"] == restored["tip"], "unexpected resubmission")
        # The node is stopped. Restore without any login, node or server request.
        report = Path(os.environ["PAIR_REPORT"])
        for review in restored["after_restart"]:
            verify_archive(report.with_suffix("") / review["kind"], review["recovery"])
        report.write_text(json.dumps(restored, indent=2) + "\n")
        print("verified both histories and compact snapshots after node shutdown")


if __name__ == "__main__":
    main()
