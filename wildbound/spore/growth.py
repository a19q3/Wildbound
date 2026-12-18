"""Exercise MORPHMX2 on a private chain and reopen a signed archive offline."""

import copy
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from chain import (
    CKB, FEE, IMMUTABLE, PUB, SINCE, WALLET, Chain, ckb, check, helper, hx, output,
    packed, raw, ready, running, script, script_hash, type_id,
)

KINDS = ("dewgullet", "keeper")
SCHEMA = "wildbound.growth.devnet.v1"
INVALID = "ValidationFailure"


def save(path, obj):
    tmp = path.with_suffix(".part")
    tmp.write_text(json.dumps(obj, indent=2) + "\n")
    tmp.replace(path)


def load(path):
    with path.open("rb") as stream:
        data = stream.read(262145)
    check(len(data) <= 262144, "archive too large")
    return json.loads(data)


def registered_birth(kind):
    source = os.environ.get("WILDBOUND_GROWTH_BIRTH_REPORT")
    if kind != "dewgullet" or not source:
        return None
    report = json.loads(Path(source).read_text())
    item = report["assets"][0]
    check(report["schema"] == "wildbound.spore.registry.v1" and report["network"] == "dev"
          and report["registry"]["identity"] == item["identity"] and report["registry"]["taught"]
          and item["kind"] == kind, "expected completed development registry exercise")
    return item


def review(anchor, records):
    check(anchor["kind"] in KINDS and anchor["keys"] == PUB, "wrong fixture")
    return helper("growth", phase="review", records=records, **anchor)


def archive(directory, anchor):
    records = helper("growth", phase="plan", **anchor)
    for party in ("alice", "bob"):
        save(directory / (party + ".json"), records)
    # Reopen in fresh processes. Acknowledgements before the sale and
    # after the buyer's work are part of each independently usable copy.
    alice, bob = [directory / (p + ".json") for p in ("alice", "bob")]
    expected = review(anchor, load(alice))
    check(review(anchor, load(bob)) == expected, "replicas disagree")
    alice.write_bytes(alice.read_bytes()[:96])
    try:
        load(alice)
    except json.JSONDecodeError:
        pass
    else:
        raise ValueError("partial write accepted")
    intact = load(bob)
    restored = review(anchor, intact)
    check(restored == expected, "failed to restore from remaining party")
    save(alice, intact)
    return restored


class Growth(Chain):
    def deploy(self):
        native, code = self.deploy_native()
        directory = Path(os.environ["PAIR_CONTRACTS"])
        names = ["morph-rna-core-type", "morph-rna-market", "wildbound-dewgullet", "wildbound-keeper"]
        contracts = [code(directory / name) for name in names]
        self.rna, self.market, *programs = [hx(ckb(raw(data))) for _, data in contracts]
        self.programs = dict(zip(KINDS, programs))
        self.deps += self.submit("growth_programs", [self.coin], contracts)
        self.rule_id = type_id(self.coin, 0)
        rule = code(directory / "morph-rna-core-mutant", script(self.mutant, self.rule_id))
        self.deps += self.submit("growth_rule", [self.coin], [rule], [self.deps[1]])
        descriptor = (b"MORPHRP!" + raw(self.spore) + ckb(raw(native[0][1]))
                      + raw(self.mutant) + ckb(raw(native[2][1])) + self.rule_id + ckb(raw(rule[1])))
        self.manifests = {k: helper("growth", phase="manifest", descriptor=hx(descriptor), program=v)
                          for k, v in self.programs.items()}
        outputs = [output(400 * CKB, IMMUTABLE, data=m) for m in self.manifests.values()]
        for _ in KINDS:
            outputs.extend([output(600 * CKB, WALLET[0]), output(1600 * CKB, WALLET[1])])
        minted = self.submit("growth_terms", [self.coin], outputs)
        self.deps += minted[:2]
        self.contributions = dict(zip(KINDS, [minted[2:4], minted[4:]]))

    def fund(self, kind):
        record = registered_birth(kind)
        manifest = self.manifests[kind]
        policy = ckb(raw(manifest))
        birth = record["birth"] if record else None
        issue = helper("prepare", kind=kind, registered=birth, rule_id=hx(self.rule_id), policy=hx(policy))
        if record:
            check(issue["identity"] == record["identity"], "birth digest mismatch")
        spore = script(self.spore, type_id(self.coin, 0))
        rna = script(self.rna, raw(script_hash(spore)) + policy, "data1")
        funds = self.contributions[kind]
        market = script(self.market, type_id(funds[0], 0), "data2")
        mid = script_hash(market)
        vault = script(self.market, b"RNAVLT01" + raw(mid), "data2")
        state = script(self.market, b"RNAMKT01" + raw(mid), "data2")
        anchor = dict(kind=kind, keys=PUB, birth=issue["birth"], manifest=manifest, program=self.programs[kind],
                      spore=script_hash(spore), rna=script_hash(rna), native=issue["native"], market=mid)
        start = helper("growth", phase="open", **anchor)
        check(start["identity"] == issue["identity"], "wrong individual")
        opening = [(407 * CKB, spore, issue["native"]), (350 * CKB, rna, start["genesis"])]

        def pair(lock):
            return [output(amount, lock, ty, data) for amount, ty, data in opening]

        self.submit(kind + "_unpaired", [self.coin], pair(WALLET[0])[:1], self.deps, reject=INVALID)
        minted = self.submit(kind + "_mint", [self.coin], pair(WALLET[0]), self.deps)
        shell = output(2200 * CKB, state, market, start["state"])
        funded = self.submit(kind + "_fund", [*funds, *minted, self.coin], [shell, *pair(vault)], self.deps)
        anchor.update(opening=start["state"], identity=issue["identity"],
                      state_point=hx(packed(funded[0])), frozen=hx(packed(funded[2])))
        return anchor, funded, bool(record)

    def exercise(self, kind, directory):
        anchor, funded, from_registry = self.fund(kind)
        save(directory / "anchor.json", anchor)
        versions = archive(directory, anchor)
        first, learned, sold, latest = versions
        check([s["progress"]["owner"] for s in versions] == [0, 0, 1, 1]
              and learned["checkpoint"] == sold["checkpoint"]
              and sold["progress"]["balances"] == [1600 * CKB, 600 * CKB]
              and latest["progress"]["jobs"] == 1, "incomplete signed history")
        state, *pair = funded
        shell = self.cell(state)[0]
        frozen = [self.cell(p) for p in pair]
        force = kind == "keeper"
        if force:
            def publish(label, version, witness=None, reject=None):
                return self.submit(kind + "_" + label, [state, self.coin], [(shell, version["state"])],
                                   self.deps, version["publish"], reject=reject, prefix=pair,
                                   extra={2: witness or version["witness"]})

            publish("missing_history", latest, "0x", INVALID)
            state, = publish("stale", first)
            publish("changed_history", latest, learned["witness"], INVALID)
            state, = publish("challenge", latest)
            publish("rollback", first, reject=INVALID)
            check([self.cell(p) for p in pair] == frozen, "challenge changed custody")
        inputs = [state, *pair, self.coin]
        control = latest["finalize" if force else "close"]
        delay = SINCE if force else 0
        outputs = settlement(frozen, latest)

        def attempt(name, cells, reject=INVALID, since=delay, witness=latest["witness"]):
            return self.submit(kind + "_" + name, inputs, cells, self.deps, control, since,
                               reject=reject, extra={2: witness})

        attempt("short_payment", [output(1600 * CKB - 1, WALLET[0]), *outputs[1:]])
        attempt("wrong_owner", [*outputs[:2], *[({**cell, "lock": WALLET[0]}, data)
                                               for cell, data in outputs[2:]]])
        forged = bytearray(raw(outputs[2][1]))
        forged[-1] ^= 1
        attempt("mismatched_lineage", [*outputs[:2], (outputs[2][0], hx(forged)), outputs[3]])
        attempt("old_skill", [*outputs[:3], (outputs[3][0], learned["checkpoint"])])
        attempt("missing_batch", outputs, witness="0x")
        if force:
            attempt("wrong_delay", outputs, since=SINCE - 1)
            attempt("immature", outputs, reject="Immature")
            self.mine(24)
        step = "final" if force else "cooperate"
        paid = attempt(step, outputs, reject=None)
        self.recover([kind + "_" + step])
        check([self.cell(p) for p in paid] == outputs, "changed settlement on replay")
        return dict(kind=kind, birth=anchor["birth"], source="registry_replay" if from_registry else "fixture",
                    identity=anchor["identity"], funded=funded, paid=paid, path=step,
                    anchor_hash=hx(ckb((directory / "anchor.json").read_bytes())),
                    progress=latest["progress"], checkpoint=latest["checkpoint"])


def settlement(frozen, latest):
    spore, rna = frozen
    return [output(1600 * CKB, WALLET[0]), output(600 * CKB, WALLET[1]),
            ({**spore[0], "lock": WALLET[1]}, spore[1]),
            ({**rna[0], "lock": WALLET[1]}, latest["checkpoint"])]


def recover(directory, party):
    check(party in ("alice", "bob"), "choose alice or bob")
    anchor = load(directory / "anchor.json")
    records = load(directory / (party + ".json"))
    versions = review(anchor, records)
    return anchor, versions


def settled(folder):
    anchor = load(folder / "anchor.json")
    proof = load(folder / "settlement.json")
    check(proof["anchor_hash"] == hx(ckb((folder / "anchor.json").read_bytes())), "wrong funding anchor")
    check(anchor["kind"] in KINDS and anchor["keys"] == PUB, "wrong fixture")
    result = helper("growth", phase="settled", proof=proof, **anchor)
    return dict(kind=anchor["kind"], identity=anchor["identity"], progress=result)


def expect_rejection(anchor, proof, error, phase="settled", **extra):
    proc = subprocess.run([os.environ["REPLAY"], "--chain"],
                          input=json.dumps(dict(op="growth", phase=phase, proof=proof, **anchor, **extra)),
                          capture_output=True, text=True, timeout=15)
    check(proc.returncode == 1 and error in proc.stderr, "wrong offline rejection")


def audit(net, report, directory):
    bodies = {}
    for row in report["transactions"]:
        saved = json.loads((net.root / (row["tx"] + ".json")).read_text())
        chain = net.rpc("get_transaction", row["tx"])
        status = chain["tx_status"]
        check(status["status"] == "committed" and status["block_hash"] == row["block"]
              and net.rpc("get_block_hash", hex(row["height"])) == row["block"]
              and all(chain["transaction"][key] == value for key, value in saved.items()),
              "canonical transaction or witness changed")
        bodies[row["step"]] = saved
    for asset in report["assets"]:
        kind = asset["kind"]
        folder = directory / kind
        check(hx(ckb((folder / "anchor.json").read_bytes())) == asset["anchor_hash"], "funding anchor")
        anchor, versions = recover(folder, "bob")
        latest = versions[-1]
        funding = bodies[kind + "_fund"]
        state, spore, rna = asset["funded"]
        original = list(zip(funding["outputs"], funding["outputs_data"]))
        check(anchor["state_point"] == hx(packed(state)) and anchor["frozen"] == hx(packed(rna))
              and anchor["opening"] == original[0][1] and anchor["market"] == script_hash(original[0][0]["type"])
              and anchor["spore"] == script_hash(original[1][0]["type"])
              and anchor["rna"] == script_hash(original[2][0]["type"]) and anchor["native"] == original[1][1]
              and all(net.rpc("get_live_cell", p, False)["status"] != "live" for p in (state, spore, rna)),
              "funding mismatch or reused custody")
        tx = bodies[kind + "_" + asset["path"]]
        forced = asset["path"] == "final"
        if forced:
            for label, version in [("stale", versions[0]), ("challenge", latest)]:
                proof = bodies[kind + "_" + label]
                check(proof["outputs_data"][0] == version["state"]
                      and proof["witnesses"][0] == version["publish"]
                      and proof["witnesses"][2] == version["witness"], "bad publication")
        check(tx["witnesses"][0] == latest["finalize" if forced else "close"]
              and tx["witnesses"][2] == latest["witness"] and asset["progress"] == latest["progress"]
              and tx["inputs"][0]["since"] == hex(SINCE if forced else 0)
              and [net.cell(p) for p in asset["paid"]] == settlement(original[1:3], latest),
              "signed delivery differs from live payout")
        proof = dict(anchor_hash=asset["anchor_hash"], checkpoint=tx["outputs_data"][3],
                     witness=tx["witnesses"][2], authorization=tx["witnesses"][0])
        if forced:
            claim = bodies[kind + "_challenge"]
            proof.update(authorization=claim["witnesses"][0], publication=claim["outputs_data"][0],
                         finalize=tx["witnesses"][0])
        save(folder / "settlement.json", proof)
        fee_coin = tx["inputs"][-1]["previous_output"]
        prev = net.rpc("get_transaction", fee_coin["tx_hash"])["transaction"]
        change = int(prev["outputs"][int(fee_coin["index"], 16)]["capacity"], 16)
        check(change - int(tx["outputs"][-1]["capacity"], 16) == FEE, "fee taken from trade")


def rest(net, asset, folder):
    kind = asset["kind"]
    spore, rna = asset["paid"][2:]
    current, checkpoint = net.cell(rna)
    original = net.cell(spore)
    anchor = load(folder / "anchor.json")
    proof = load(folder / "settlement.json")
    check(current["lock"] == WALLET[1] and proof["checkpoint"] == checkpoint, "unrecognized buyer")
    point = hx(packed(rna))

    def spend(label, update, live=True, reject=None):
        deps = [*net.deps, spore] if live else net.deps
        return net.submit(kind + "_" + label, [rna, net.coin], [(current, update["checkpoint"])],
                          deps, update["witness"], reject=reject)

    bad = helper("growth", phase="rest", proof=proof, point=point, excess=True, **anchor)
    spend("excess_rest", bad, reject="ValidationFailure: see error code 76 ")
    valid = helper("growth", phase="rest", proof=proof, point=point, **anchor)
    spend("missing_spore", valid, live=False, reject="ValidationFailure: see error code 75 ")
    successor, = spend("rest", valid)
    check(net.cell(spore) == original and net.cell(successor) == (current, valid["checkpoint"]),
          "standalone update changed asset identity or ownership")
    return successor


def audit_rest(net, asset, folder):
    spore, old = asset["paid"][2:]
    new = asset["rested"]
    row = net.rpc("get_transaction", new["tx_hash"])
    status, tx = row["tx_status"], row["transaction"]
    check(status["status"] == "committed" and net.rpc("get_block_hash", status["block_number"]) == status["block_hash"]
          and tx["inputs"][0]["previous_output"] == old
          and tx["cell_deps"][-1] == dict(out_point=spore, dep_type="code")
          and net.rpc("get_live_cell", old, False)["status"] != "live", "rest lineage changed")
    anchor = load(folder / "anchor.json")
    cell, checkpoint = net.cell(new)
    pair, data = net.cell(spore)
    check(data == anchor["native"] and script_hash(pair["type"]) == anchor["spore"]
          and script_hash(cell["type"]) == anchor["rna"] and cell["lock"] == pair["lock"] == WALLET[1]
          and cell["capacity"] == hex(350 * CKB) and pair["capacity"] == hex(407 * CKB), "changed pair")
    record = dict(point=hx(packed(old)), checkpoint=checkpoint, witness=tx["witnesses"][0])
    save(folder / "rest.json", record)
    progress = rested(folder)
    check(progress["revision"] == 4 and progress["stamina"] == asset["progress"]["stamina"] + 10
          and progress["skill"] == asset["progress"]["skill"] and progress["jobs"] == 1,
          "rest lost skill or changed completed work")
    return progress


def rested(folder):
    return helper("growth", phase="verify_rest", proof=load(folder / "settlement.json"),
                  **load(folder / "anchor.json"), **load(folder / "rest.json"))


def main():
    if sys.argv[1:2] == ["recover"]:
        check(len(sys.argv) == 4, "usage: spore-growth-recover DIRECTORY alice|bob|settlement|rest")
        if sys.argv[3] == "rest":
            print(json.dumps(rested(Path(sys.argv[2])), indent=2))
            return
        if sys.argv[3] == "settlement":
            print(json.dumps(settled(Path(sys.argv[2])), indent=2))
            return
        anchor, versions = recover(Path(sys.argv[2]), sys.argv[3])
        print(json.dumps(dict(kind=anchor["kind"], identity=anchor["identity"],
                              channel_history=[v["progress"] for v in versions]), indent=2))
        return
    report = Path(os.environ["PAIR_REPORT"])
    directory = report.with_suffix("")
    for kind in KINDS:
        (directory / kind).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix=".growth-", dir=Path.home()) as tmp:
        net = Growth(Path(tmp))
        with net.start():
            assets = [net.exercise(k, directory / k) for k in KINDS]
            evidence = dict(schema=SCHEMA, genesis=net.genesis, network="dev", assets=assets,
                            transactions=net.committed, rejected=net.rejected, reorgs=net.reorgs,
                            tip=net.rpc("get_tip_header")["hash"], morph=os.environ["PAIR_REV"],
                            spore_source=os.environ["SPORE_REV"], programs=net.programs, core=net.rna,
                            market=net.market, node_sha256=hashlib.sha256(Path(os.environ["CKB_BIN"]).read_bytes()).hexdigest())
            save(report, evidence)
        with running([os.environ["CKB_BIN"], "-C", net.root / "node", "run"], net.root / "restart.log") as proc:
            ready(proc, lambda: net.rpc("get_tip_header"))
            restored = load(report)
            audit(net, restored, directory)
            check(net.rpc("get_tip_header")["hash"] == restored["tip"], "unexpected resubmission")
            for asset in restored["assets"]:
                asset["rested"] = rest(net, asset, directory / asset["kind"])
            restored.update(transactions=net.committed, rejected=net.rejected, tip=net.rpc("get_tip_header")["hash"])
        with running([os.environ["CKB_BIN"], "-C", net.root / "node", "run"], net.root / "rest.log") as proc:
            ready(proc, lambda: net.rpc("get_tip_header"))
            check(net.rpc("get_tip_header")["hash"] == restored["tip"], "rest changed after restart")
            for asset in restored["assets"]:
                asset["after_rest"] = audit_rest(net, asset, directory / asset["kind"])
    for asset in restored["assets"]:
        folder = directory / asset["kind"]
        proof = load(folder / "settlement.json")
        anchor = load(folder / "anchor.json")
        changed = copy.deepcopy(anchor)
        changed["birth"]["lineage"][0] ^= 1
        expect_rejection(changed, proof, "birth or policy differs")
        expect_rejection(anchor, dict(proof, checkpoint="0x"), "wrong delivered checkpoint")
        expect_rejection(anchor, dict(proof, authorization="0x"), "unexpected signed delivery")
        record = load(folder / "rest.json")
        record["point"] = anchor["frozen"]
        expect_rejection(anchor, proof, "invalid Spore/RNA evidence", "verify_rest", **record)
        check(rested(folder) == asset["after_rest"], "standalone recovery mismatch")
        check(settled(folder)["progress"] == asset["progress"], "settled recovery mismatch")
        for party in ("alice", "bob"):
            _, versions = recover(directory / asset["kind"], party)
            check(versions[-1]["progress"] == asset["progress"], "offline recovery mismatch")
    restored.update(restart_checked=True, offline_replicas_checked=4, settlement_proofs_checked=2, offline_rejections=8)
    save(report, restored)
    print("verified", len(restored["transactions"]), "canonical transactions,",
          len(restored["rejected"]), "rejections, two reorgs and four offline copies")


if __name__ == "__main__":
    main()
