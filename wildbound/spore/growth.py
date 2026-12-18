"""Exercise MORPHMX2 on a private chain and reopen a signed archive offline."""

from contextlib import nullcontext
import copy
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

from chain import (
    CKB, FEE, IMMUTABLE, PUB, SINCE, WALLET, Chain, Rejected, ckb, check, helper, hx, output,
    packed, raw, ready, registry, running, script, script_hash, type_id,
)

KINDS = ("dewgullet", "keeper")
SCHEMA = "wildbound.growth.devnet.v1"
INVALID = "ValidationFailure"
RESALE_SHIFTS = int(os.environ.get("WILDBOUND_RESALE_SHIFTS", "2"))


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
    check(anchor["kind"] in KINDS and sorted(anchor["keys"]) == sorted(PUB), "wrong fixture")
    return helper("growth", phase="review", records=records, **anchor)


def endorse(anchor, draft):
    # Each isolated fixture process independently validates the entire
    # issuer-attested prefix before signing with its own participant key.
    replies = []
    for public in anchor["keys"]:
        request = dict(anchor, op="growth", phase="endorse", records=draft)
        env = {"WILDBOUND_FREEPORT_PARTICIPANT": str(PUB.index(public))}
        bad = dict(request, work=["0x" + "ab" * 32, *anchor["work"][1:]])
        refused = subprocess.run([os.environ["REPLAY"], "--chain"], input=json.dumps(bad),
                                 text=True, capture_output=True, timeout=15, env=env)
        check(refused.returncode and "wrong beneficiary or lesson" in refused.stderr, "signer accepted different receipts")
        reply = json.loads(subprocess.check_output(
            [os.environ["REPLAY"], "--chain"], input=json.dumps(request), text=True, timeout=15,
            env=env))
        check(reply["key"] == public, "unexpected channel signer")
        replies.append(reply["records"])
    records = []
    for proposal, left, right in zip(draft, *replies, strict=True):
        check(left["journal"] == right["journal"] == proposal["journal"], "changed proposal")
        def joined(key):
            if left[key] is None and right[key] is None:
                return None
            return hx(raw(left[key]) + raw(right[key]))
        records.append(dict(journal=proposal["journal"], publish=joined("publish"), close=joined("close")))
    return records


def open_replica(package, digest, reject=False):
    script_path = Path(__file__).resolve().parents[2] / "signin" / "spore" / "replica.js"
    result = subprocess.run(["node", script_path, digest], input=json.dumps(package),
                            capture_output=True, text=True, timeout=15)
    if reject:
        check(result.returncode == 1 and "Invalid signed channel archive" in result.stderr,
              "accepted corrupt channel archive")
        return
    result.check_returncode()
    return json.loads(result.stdout)


def archive(directory, anchor, approval=None):
    parties = ("alice", "bob")
    if approval:
        # Both players fetch the countersigned package through separate
        # sessions. Each keeps the receipt from their own channel approval.
        copies = registry("replicas", step="sale", body=approval)
        for party, package in zip(parties, copies, strict=True):
            path = directory / (party + ".sale.json")
            save(path, package)
            replica = open_replica(load(path), approval["digest"])
            check(replica["anchor"] == anchor, "wrong opening in personal archive")
            save(directory / (party + ".json"), replica["records"])
        open_replica(copies[0], "0x" + "00" * 32, reject=True)
        bad = copy.deepcopy(copies[1])
        bad["replies"][1]["endorsements"].reverse()
        open_replica(bad, approval["digest"], reject=True)
        bad = copy.deepcopy(copies[0])
        bad["replies"][0]["signature"] = bad["replies"][1]["signature"]
        open_replica(bad, approval["digest"], reject=True)
    else:
        records = helper("growth", phase="plan", **anchor)
        if "work" in anchor:
            records = endorse(anchor, records)
        for party in parties:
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
    wallets = WALLET
    resale = False
    passkeys = os.environ.get("WILDBOUND_PAIR_JOYID") == "1"
    run_args = ("--indexer",) if passkeys else ()

    def operate(self):
        if self.passkeys and os.environ.get("WILDBOUND_PAIR_SCHEMA"):
            from operator_fixture import Operator
            if not hasattr(self, "worker_log"):
                self.worker_log = []
            return Operator(self)
        return nullcontext()

    def sign(self, label, tx, coins):
        if not self.passkeys or self.wallets is WALLET or label == "growth_terms":
            return super().sign(label, tx, coins)
        import joyid
        groups = [[i for i, c in enumerate(coins) if c["lock"] == w] for w in self.wallets]
        check(any(groups), "missing JoyID fee group")
        step = self.registered_step(label)
        if step in ("mint", "fund", "rest"):
            signed = registry("wallet", step=step, body=tx, funding=self.sources(tx))
        elif self.operator and step == "sale":
            fee = tx["inputs"][3]["previous_output"]
            plan = self.operator.command("close", fee=fee)
            check(plan["witnessIndexes"] == [3] and plan["body"] == tx, "closing terms changed")
            signed = registry("wallet", step=step, body=tx, funding=self.sources(tx))
            check(signed["id"] == plan["txid"], "closing outpoint changed")
        else:
            # Fee-only exits, recovery and unregistered assets must work
            # without an active registry or a session with the other party.
            signed = joyid.driver("sign", tx=tx, groups=groups[::-1] if self.resale else groups)
        if label in ("dewgullet_mint", "dewgullet_fund", "dewgullet_rest"):
            for actor, group in enumerate(groups):
                if not group:
                    continue
                bad = signed["witnesses"].copy()
                data = bytearray(raw(bad[group[0]]))
                data[85] ^= 1  # First signature byte after the main key.
                bad[group[0]] = hx(data)
                try:
                    self.rpc("estimate_cycles", dict(tx, witnesses=bad))
                except Rejected as error:
                    check("error code 11 " in str(error) and f"Inputs[{group[0]}].Lock" in str(error),
                          "expected JoyID to reject the modified signature")
                    self.rejected.append(dict(step=label + "_signature_" + str(actor), tx=signed["id"],
                                              expected="JoyID 11", error=str(error)[:460]))
                else:
                    raise ValueError("invalid JoyID signature accepted")
        return signed

    def registered_step(self, label):
        if self.registered and not os.environ.get("WILDBOUND_PAIR_OFFLINE"):
            return {"dewgullet_mint": "mint", "dewgullet_fund": "fund",
                    "dewgullet_cooperate": "sale", "dewgullet_final": "sale",
                    "dewgullet_rest": "rest"}.get(label)

    def change_lock(self, label, coins):
        if label == "growth_terms":
            return self.wallets[0]
        if os.environ.get("WILDBOUND_PAIR_OFFLINE"):
            check(coins[-1]["lock"] == self.wallets[1] and all(c["lock"] != self.wallets[0] for c in coins),
                  "seller required to sign during dispute")
        return coins[-1]["lock"]

    def sources(self, tx):
        funding = []
        for item in tx["inputs"]:
            row = self.rpc("get_transaction", item["previous_output"]["tx_hash"])
            status = row["tx_status"]
            check(status["status"] == "committed" and self.rpc("get_block_hash", status["block_number"])
                  == status["block_hash"], "funding is not canonical")
            funding.append(row["transaction"])
        return funding

    def before_sign(self, label, tx):
        if self.registered_step(label) == "fund":
            args = dict(step="fund", receipt=self.observation(self.source),
                        match=self.match, body=tx, funding=self.sources(tx))
            if self.operator:
                args["tx"] = registry("beforePin", **args)
                seller, buyer, _, _, fee = [i["previous_output"] for i in tx["inputs"]]
                self.operator.command("fund", seller=buyer, buyer=seller, fee=fee, reject=True)
                self.operator.command("fund", seller=seller, buyer=buyer, fee=fee, body=tx, reject=True)
                check(args["tx"] == self.operator.command("fund", seller=seller, buyer=buyer, fee=fee),
                      "different proposal after lost funding reply")
                self.operator.command("fund", seller=seller, buyer=buyer, fee=buyer, reject=True)
            result = registry("pin", **args)
            check(result.startswith("0x"), "funding is not reserved")
            self.pinned = result

    def prepare_step(self, step, txid, tx):
        funding = self.sources(tx)
        if step == "fund":
            check(txid == self.pinned, "different funding transaction after signing")
            if self.operator:
                self.operator.drop = True
        if self.operator and step == "sale" and os.environ["WILDBOUND_PAIR_SALE"] != "final":
            fee = tx["inputs"][3]["previous_output"]
            self.operator.command("seal", fee=fee, txid=txid, witness="0x01", reject=True)
            for _ in range(2):
                check(self.operator.command("seal", fee=fee, txid=txid, witness=tx["witnesses"][3]) == txid,
                      "wrong closing fee witness")
            self.operator.command("seal", fee=fee, txid=txid, witness="0x01", reject=True)
            self.operator.command("close", fee=fee, reject=True)
        op = "settle" if step == "sale" else "prepare"
        check(registry(op, step=step, tx=txid, body=tx, funding=funding) == txid,
              "missing signed growth reservation")

    def observation(self, row):
        step = self.registered_step(row["step"])
        if step not in ("sale", "rest"):
            return super().observation(row)
        # Rest consumes only the RNA. Confirm the two live outpoints even
        # when the Spore and its companion now come from distinct blocks.
        sale = next(r for r in reversed(self.committed) if self.registered_step(r["step"]) == "sale")
        index = 3 if step == "sale" else 0
        check(self.rpc("get_block_hash", "0x0") == self.genesis, "wrong network")
        for receipt, slot in [(sale, 2), (row, index)]:
            info = self.rpc("get_transaction", receipt["tx"])
            status = info["tx_status"]
            body = json.loads((self.root / (receipt["tx"] + ".json")).read_text())
            check(status["status"] == "committed" and status["block_hash"] == receipt["block"]
                  and self.rpc("get_block_hash", hex(receipt["height"])) == receipt["block"]
                  and all(info["transaction"][k] == v for k, v in body.items())
                  and self.cell(dict(tx_hash=receipt["tx"], index=hex(slot))) ==
                  (body["outputs"][slot], body["outputs_data"][slot]), "stale delivery")
        return dict(tx=row["tx"], block=row["block"], height=row["height"], genesis=self.genesis,
                    body=body, spore=sale["tx"], rna=row["tx"], checkpoint=body["outputs_data"][index])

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
        if self.passkeys:
            import joyid
            self.deps += self.submit("joyid_programs", [self.coin], list(joyid.programs()))
            self.wallets = joyid.wallets()
        outputs = [output(400 * CKB, IMMUTABLE, data=m) for m in self.manifests.values()]
        for _ in KINDS:
            outputs.extend([output(600 * CKB, self.wallets[0]), output(1600 * CKB, self.wallets[1])])
        if os.environ.get("WILDBOUND_PAIR_SCHEMA"):
            outputs.append(output(200 * CKB, self.wallets[1]))
        minted = self.submit("growth_terms", [self.coin], outputs)
        self.deps += minted[:2]
        self.contributions = dict(zip(KINDS, [minted[2:4], minted[4:6]]))
        if len(minted) == 7:
            self.buyer_fee = minted[6]

    def fund(self, kind):
        registered = kind == "dewgullet" and bool(os.environ.get("WILDBOUND_PAIR_SCHEMA"))
        record = None if registered else registered_birth(kind)
        manifest = self.manifests[kind]
        policy = ckb(raw(manifest))
        birth = record["birth"] if record else None
        disputed = registered and os.environ["WILDBOUND_PAIR_SALE"] == "final"
        if registered:
            contracts = dict(profile="MORPHMX2", program=self.programs[kind], rule=hx(self.rule_id),
                             manifest=manifest, policy=hx(policy), spore=self.spore, rna=self.rna,
                             dependencies=self.deps, secp=self.secp, market=self.market, disputed=disputed)
            if self.passkeys:
                contracts["joyid"] = self.wallets[:1]
            self.registered = birth = registry("reserve", network=dict(
                genesis=self.genesis, contracts=contracts, wallets=PUB[:1]))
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
        anchor = dict(kind=kind, keys=PUB, disputed=disputed, birth=issue["birth"], manifest=manifest, program=self.programs[kind],
                      spore=script_hash(spore), rna=script_hash(rna), native=issue["native"], market=mid)
        if self.passkeys:
            anchor["owners"] = [script_hash(w) for w in self.wallets]
        start = helper("growth", phase="open", **anchor)
        check(start["identity"] == issue["identity"], "wrong individual")
        opening = [(407 * CKB, spore, issue["native"]), (350 * CKB, rna, start["genesis"])]

        def pair(lock):
            return [output(amount, lock, ty, data) for amount, ty, data in opening]

        self.submit(kind + "_unpaired", [self.coin], pair(self.wallets[0])[:1], self.deps, reject=INVALID)
        minted = self.submit(kind + "_mint", [self.coin], pair(self.wallets[0]), self.deps)
        if registered:
            self.source = self.committed[-1]
            if self.passkeys:
                os.environ["WILDBOUND_FREEPORT_RPC"] = self.url
            self.match = registry("freeport", step="mint", receipt=self.observation(self.source),
                                  buyer=PUB[1])
        shell = output(2200 * CKB, state, market, start["state"])
        funded = self.submit(kind + "_fund", [*funds, *minted, self.coin], [shell, *pair(vault)], self.deps)
        anchor.update(opening=start["state"], identity=issue["identity"],
                      state_point=hx(packed(funded[0])), frozen=hx(packed(funded[2])))
        return anchor, funded, bool(record)

    def reopen(self, previous, folder):
        # The two CKB outputs of the prior sale exactly fund the next
        # channel in reverse order. Each party retains its own fee change.
        self.resale = True
        os.environ["WILDBOUND_PAIR_CYCLE"] = "1"
        self.wallets = self.wallets[::-1]
        self.coin, self.buyer_fee = self.buyer_fee, self.coin
        payout, refund, spore, _ = previous["paid"]
        rna = previous["rested"]
        self.source = next(r for r in self.committed if r["tx"] == rna["tx_hash"])
        receipt = self.observation(self.source)
        prior = load(folder / "anchor.json")
        resume = dict(spore=spore["tx_hash"], rna=rna["tx_hash"], checkpoint=receipt["checkpoint"],
                      snapshot=rested(folder)["snapshot"])
        market = script(self.market, type_id(refund, 0), "data2")
        mid = script_hash(market)
        check(mid != prior["market"], "reused market")
        vault = script(self.market, b"RNAVLT01" + raw(mid), "data2")
        state = script(self.market, b"RNAMKT01" + raw(mid), "data2")
        anchor = dict(prior, keys=prior["keys"][::-1], resume=resume, market=mid)
        if self.passkeys:
            anchor["owners"] = [script_hash(w) for w in self.wallets]
        start = helper("growth", phase="open", **anchor)
        check(start["checkpoint"] == receipt["checkpoint"] != start["genesis"]
              and start["identity"] == previous["identity"], "reset on reopening")
        pair = [({**cell, "lock": vault}, data) for cell, data in map(self.cell, (spore, rna))]
        shell = output(2200 * CKB, state, market, start["state"])
        inputs = [refund, payout, spore, rna, self.coin]
        self.submit("dewgullet_reset", inputs, [shell, pair[0], (pair[1][0], start["genesis"])],
                    self.deps, reject=INVALID)
        self.match = registry("freeport", step="rest", receipt=receipt, buyer=anchor["keys"][1])
        funded = self.submit("dewgullet_fund", inputs, [shell, *pair], self.deps)
        anchor.update(opening=start["state"], state_point=hx(packed(funded[0])), frozen=hx(packed(funded[2])))
        return anchor, funded, True

    def exercise(self, kind, directory, previous=None):
        anchor, funded, from_registry = (self.reopen(previous, directory.parent) if previous
                                         else self.fund(kind))
        registered = self.registered_step(kind + "_fund")
        if registered:
            anchor["work"] = registry("work")
        save(directory / "anchor.json", anchor)
        approval = None
        if registered and self.operator:
            self.operator.command("draft", work=anchor["work"], reject=True)
            source = self.operator.command("draft")
            check(source["anchor"] == anchor, "operator changed funding or home evidence")
            draft = source["records"]
            self.operator.receive(lambda e: e.get("status") == "history_prepared")
            self.operator.command("stage", records=draft[:-1], reject=True)
            reference = self.operator.command("stage", records=draft)
            check(reference == self.operator.command("stage", records=draft), "history changed on retry")
            reply = registry("prepare", step="sale", body=draft)
            check(reply["commitment"] == reference, "unapproved signed trade")
            approval = reply["approval"]
        versions = archive(directory, anchor, approval)
        first, latest = versions[0], versions[-1]
        check([s["progress"]["owner"] for s in versions] == ([0] * (len(versions)-1) + [1] if registered else [0, 0, 1, 1])
              and versions[-1 if registered else 1]["checkpoint"] == versions[-2]["checkpoint"]
              and latest["progress"]["balances"] == [1600 * CKB, 600 * CKB]
              and latest["progress"]["jobs"] == (previous["after_rest"]["jobs"] + RESALE_SHIFTS if previous else 1),
              "incomplete signed history")
        state, *pair = funded
        shell = self.cell(state)[0]
        frozen = [self.cell(p) for p in pair]
        if registered:
            buyer = "alice" if self.resale else "bob"
            records = load(directory / (buyer + ".json"))
            if not self.operator:
                commitment = registry("prepare", step="sale", body=records)
                check(commitment.startswith("0x"), "unapproved signed trade")
            # The dispute and subsequent updates require only buyer fee cells.
            self.coin, self.buyer_fee = self.buyer_fee, self.coin
        force = kind == "keeper" or anchor["disputed"]
        if registered and force:
            # Use only the buyer's retained signatures and fee wallet from
            # this point. No operator RPC or issuer approval until inclusion.
            if self.operator:
                self.operator.stop()
            os.environ["WILDBOUND_PAIR_OFFLINE"] = "1"
            if approval:
                # The buyer needs only their own download and pinned approval
                # digest. Rebuild signatures and witnesses with no live service.
                replica = open_replica(load(directory / (buyer + ".sale.json")), approval["digest"])
                check(replica["anchor"] == anchor, "changed dispute funding")
                versions = replica["versions"]
            else:
                anchor, versions = recover(directory, buyer)
            first, latest = versions[0], versions[-1]
        # A single resale shift has only a work head and its handover.
        # Use a genuine older head from the first cycle in that case.
        learned = versions[-3] if len(versions) > 2 else recover(directory.parent, "bob")[1][-1]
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
        outputs = settlement(frozen, latest, self.wallets)

        def attempt(name, cells, reject=INVALID, since=delay, witness=latest["witness"]):
            return self.submit(kind + "_" + name, inputs, cells, self.deps, control, since,
                               reject=reject, extra={2: witness})

        attempt("short_payment", [output(1600 * CKB - 1, self.wallets[0]), *outputs[1:]])
        attempt("wrong_owner", [*outputs[:2], *[({**cell, "lock": self.wallets[0]}, data)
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
        if registered and force:
            del os.environ["WILDBOUND_PAIR_OFFLINE"]
            row = self.committed[-1]
            receipt = self.observation(row)
            if self.operator:
                self.operator.start()
                self.operator.command("observe", txid=self.committed[-2]["tx"], reject=True)
                check(self.operator.command("observe", txid=row["tx"]) == row["tx"], "missing observed exit")
                self.operator.wait("confirmed", row["tx"])
                check(self.operator.command("observe", txid=row["tx"]) == row["tx"], "lost exit receipt")
                check(row["tx"] not in self.operator.sent, "operator rebroadcast independent settlement")
            self.prepare_step("sale", row["tx"], receipt["body"])
            check(registry("confirm", step="sale", receipt=receipt) == ("duplicate" if self.operator else "confirmed"),
                  "operator did not reconcile the buyer's independent exit")
        self.recover([kind + "_" + step])
        check([self.cell(p) for p in paid] == outputs, "changed settlement on replay")
        if registered:
            self.deliver(self.committed[-1])
            self.coin, self.buyer_fee = self.buyer_fee, self.coin
        source = "stable" if registered else "registry_replay" if from_registry else "fixture"
        return dict(kind=kind, birth=anchor["birth"], source=source,
                    identity=anchor["identity"], funded=funded, paid=paid, path=step,
                    offline_settlement=bool(registered and force),
                    anchor_hash=hx(ckb((directory / "anchor.json").read_bytes())),
                    progress=latest["progress"], checkpoint=latest["checkpoint"])


def settlement(frozen, latest, wallets):
    spore, rna = frozen
    return [output(1600 * CKB, wallets[0]), output(600 * CKB, wallets[1]),
            ({**spore[0], "lock": wallets[1]}, spore[1]),
            ({**rna[0], "lock": wallets[1]}, latest["checkpoint"])]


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
    check(anchor["kind"] in KINDS and sorted(anchor["keys"]) == sorted(PUB), "wrong fixture")
    result = helper("growth", phase="settled", proof=proof, **anchor)
    return dict(kind=anchor["kind"], identity=anchor["identity"], progress=result)


def expect_rejection(anchor, proof, error, phase="settled", **extra):
    proc = subprocess.run([os.environ["REPLAY"], "--chain"],
                          input=json.dumps(dict(op="growth", phase=phase, proof=proof, **anchor, **extra)),
                          capture_output=True, text=True, timeout=15)
    check(proc.returncode == 1 and error in proc.stderr, "wrong offline rejection")


def audit(net, report, directory):
    bodies = {}
    if net.passkeys:
        import joyid
        evidence = report["wallet"]
        check(evidence["program"] == joyid.CODE and evidence["locks"] == (net.wallets[::-1] if net.resale else net.wallets),
              "wrong wallet program or accounts")
        deployed = next(row["tx"] for row in report["transactions"] if row["step"] == "joyid_programs")
        for index, expected in enumerate(joyid.programs()):
            dep = dict(tx_hash=deployed, index=hex(index))
            check(dep in net.deps and net.cell(dep) == expected, "changed JoyID dependency")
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
        folder = directory if net.resale else directory / kind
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
                if asset["offline_settlement"]:
                    coin = proof["inputs"][-1]["previous_output"]
                    funding_tx = net.rpc("get_transaction", coin["tx_hash"])["transaction"]
                    check(funding_tx["outputs"][int(coin["index"], 16)]["lock"] == net.wallets[1],
                          "seller funded buyer challenge")
                check(proof["outputs_data"][0] == version["state"]
                      and proof["witnesses"][0] == version["publish"]
                      and proof["witnesses"][2] == version["witness"], "bad publication")
        check(tx["witnesses"][0] == latest["finalize" if forced else "close"]
              and tx["witnesses"][2] == latest["witness"] and asset["progress"] == latest["progress"]
              and tx["inputs"][0]["since"] == hex(SINCE if forced else 0)
              and [net.cell(p) for p in asset["paid"]] == settlement(original[1:3], latest, net.wallets),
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
    check(current["lock"] == net.wallets[1] and proof["checkpoint"] == checkpoint, "unrecognized buyer")
    point = hx(packed(rna))

    def spend(label, update, live=True, reject=None):
        deps = [*net.deps, spore] if live else net.deps
        return net.submit(kind + "_" + label, [rna, net.coin], [(current, update["checkpoint"])],
                          deps, update["witness"], reject=reject)

    registered = net.registered_step(kind + "_rest")
    if registered:
        net.coin, net.buyer_fee = net.buyer_fee, net.coin
        anchor["shift"] = registry("shift")
    bad = helper("growth", phase="rest", proof=proof, point=point, excess=True, **anchor)
    spend("excess_rest", bad, reject="ValidationFailure: see error code 76 ")
    valid = helper("growth", phase="rest", proof=proof, point=point, **anchor)
    spend("missing_spore", valid, live=False, reject="ValidationFailure: see error code 75 ")
    successor, = spend("rest", valid)
    check(net.cell(spore) == original and net.cell(successor) == (current, valid["checkpoint"]),
          "standalone update changed asset identity or ownership")
    if registered:
        net.coin, net.buyer_fee = net.buyer_fee, net.coin
        asset["shift"] = anchor["shift"]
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
          and script_hash(cell["type"]) == anchor["rna"] and cell["lock"] == pair["lock"] == net.wallets[1]
          and cell["capacity"] == hex(350 * CKB) and pair["capacity"] == hex(407 * CKB), "changed pair")
    record = dict(point=hx(packed(old)), checkpoint=checkpoint, witness=tx["witnesses"][0])
    if "shift" in asset:
        record["shift"] = asset["shift"]
    save(folder / "rest.json", record)
    progress = rested(folder)
    check(progress["revision"] == asset["progress"]["revision"] + 1
          and progress["stamina"] == min(80, asset["progress"]["stamina"] + (7 if "shift" in asset else 10))
          and progress["skill"] == asset["progress"]["skill"] and progress["jobs"] == asset["progress"]["jobs"] + int("shift" in asset),
          "rest lost skill or changed completed work")
    return progress


def rested(folder):
    return helper("growth", phase="verify_rest", proof=load(folder / "settlement.json"),
                  **load(folder / "anchor.json"), **load(folder / "rest.json"))


def freeport(folder, party, *, lineage=False, reject=False):
    script = Path(__file__).resolve().parents[2] / "signin" / "spore" / "receipt.js"
    args = ["node", script, folder, party] + (["lineage"] if lineage else [])
    return json.loads(subprocess.check_output(args, text=True, timeout=20,
                                              stderr=subprocess.PIPE if reject else None))


def audit_freeport(folder, registry_record, progress):
    order = registry_record["freeport"]
    for party in ("alice", "bob"):
        checked = freeport(folder, party)
        if registry_record["joyid"].get("settlement") == "joyid-data2":
            check(checked["passkey_groups_verified"] == 4, "missing wallet signatures")
        check(all(checked[k] == order[k] for k in
                  ("id", "match", "funding", "settlement", "price", "currency", "market_fee"))
              and checked["progress"] == progress and checked["agreement"] == registry_record["agreement"],
              "receipt disagrees with signed history")
    # Exercise the portable verifier with a changed listing, a different
    # reservation, an altered signature and a redirected payout.
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        for name in ("bob.json", "anchor.json", "settlement.json"):
            (root / name).write_bytes((folder / name).read_bytes())
        original = load(folder / "freeport.json")
        cases = ["price", "hold", "signature", "payout", "partial_pour", "keeper", "revision"]
        check(len(original["work"]) >= 1, "missing hosted lesson")
        if registry_record["joyid"].get("settlement") == "joyid-data2":
            cases.append("fee_witness")
        for case in cases:
            bad = copy.deepcopy(original)
            if case == "partial_pour":
                bad["work"][0][2]["watered"] = 1
            if case == "keeper":
                bad["work"][0][1]["keeper"] = bad["shift"][0]["keeper"]
            if case == "revision":
                bad["work"][0][2]["revision"] = bad["work"][0][1]["revision"]
            if case == "price":
                message = bad["actions"][0]["message"]
                bad["actions"][0]["message"] = message.replace('"price":"100000000000"', '"price":"99999999999"')
            if case == "hold":
                bad["actions"][1] = bad["actions"][0]
            if case == "signature":
                bad["steps"][1]["signatures"].reverse()
            if case == "payout":
                outputs = bad["steps"][2]["body"]["outputs"]
                outputs[0]["lock"] = outputs[1]["lock"]
            if case == "fee_witness":
                # Neither the transaction hash nor the signed agreement
                # covers the fee witness. Verify the actual passkey here.
                witnesses = bad["steps"][2]["body"]["witnesses"]
                fee = bytearray(raw(witnesses[3]))
                fee[85] ^= 1
                witnesses[3] = hx(fee)
            check(original != bad, "invalid receipt test")
            save(root / "freeport.json", bad)
            try:
                freeport(root, "bob", reject=True)
            except subprocess.CalledProcessError as error:
                check(error.returncode == 1 and "Request rejected" in error.stderr, "unexpected receipt error")
            else:
                raise RuntimeError("accepted invalid " + case)
        return len(cases)


def audit_lineage(folder, report):
    # Each party can independently connect both sales through the signed
    # standalone rest. Never trust a new seller's unverified snapshot.
    for party in ("alice", "bob"):
        result = freeport(folder, party, lineage=True)
        check(result["identity"] == report["assets"][0]["identity"], "wrong birth")
        for i, (trade, asset, registry_record) in enumerate(zip(
                result["orders"], [report["assets"][0], report["resale"]["asset"]],
                [report["registry"], report["resale"]["registry"]], strict=True)):
            check(trade["id"] == registry_record["freeport"]["id"] and
                  trade["agreement"] == registry_record["agreement"] and
                  trade["work"] == registry_record["work"] and trade["shift"] == registry_record["shift"] and
                  trade["settlement"] == asset["paid"][2]["tx_hash"] and
                  trade["rest"] == asset["rested"]["tx_hash"] and
                  trade["progress"] == asset["progress"] and trade["after_rest"] == asset["after_rest"],
                  "resale recovery mismatch")
            if "wallet" in report:
                check(trade["passkey_groups_verified"] == 5 - i, "missing passkey proof")
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "resale").mkdir()
        original = load(folder / "freeport.json")
        for fault in ("previous_rest", "changed_history", "previous_signatures", "wrong_successor", "shift", "reuse"):
            for part in (Path("."), Path("resale")):
                for name in ("anchor", "settlement", "rest", "bob", "freeport"):
                    file = part / (name + ".json")
                    (root / file).write_bytes((folder / file).read_bytes())
            if fault == "previous_rest":
                save(root / "freeport.json", dict(original, rest=load(root / "resale/freeport.json")["rest"]))
            elif fault == "changed_history":
                save(root / "resale/bob.json", load(root / "bob.json"))
            elif fault in ("shift", "reuse"):
                second = load(root / "resale/freeport.json")
                if fault == "shift":
                    second["shift"] = original["shift"]
                else:
                    second["work"][-1] = original["work"][0]
                save(root / "resale/freeport.json", second)
            elif fault == "previous_signatures":
                second = load(root / "resale/freeport.json")
                second["steps"][0]["signatures"] = original["steps"][1]["signatures"]
                save(root / "resale/freeport.json", second)
            else:
                save(root / "resale/rest.json", load(root / "rest.json"))
            try:
                freeport(root, "bob", lineage=True, reject=True)
            except subprocess.CalledProcessError as error:
                check(error.returncode == 1 and "Request rejected" in error.stderr, "unexpected lineage failure")
            else:
                raise RuntimeError("accepted " + fault)


def resale(net, restored, directory):
    first = restored["assets"][0]
    folder = directory / "dewgullet" / "resale"
    folder.mkdir()
    second = net.exercise("dewgullet", folder, previous=first)
    check(first["identity"] == second["identity"] and first["birth"] == second["birth"],
          "different animal on resale")
    audit(net, dict(restored, assets=[second], transactions=net.committed), folder)
    second["rested"] = rest(net, second, folder)
    restored.update(transactions=net.committed, rejected=net.rejected, reorgs=net.reorgs,
                    tip=net.rpc("get_tip_header")["hash"], resale=dict(asset=second))


def verify_resale(net, restored, directory):
    folder = directory / "dewgullet" / "resale"
    check(net.rpc("get_tip_header")["hash"] == restored["tip"], "resale changed after restart")
    asset = restored["resale"]["asset"]
    asset["after_rest"] = audit_rest(net, asset, folder)
    row = net.committed[-1]
    check(row["tx"] == asset["rested"]["tx_hash"] and
          registry("confirm", step="rest", receipt=net.observation(row)) == "duplicate", "rest applied twice")
    net.deliver(row)
    result = registry("summary", step="rest")
    save(folder / "freeport.json", result.pop("archive"))
    check(result["identity"] == asset["identity"] and result["orphaned"] == 2
          and result["progress"] == asset["after_rest"] and result["purpose"] == "stable"
          and result["previously_taught"] and result["night_deliveries"] == 3 + RESALE_SHIFTS, "incorrect resale assignment")
    restored["resale"]["registry"] = result


def main():
    if sys.argv[1:2] == ["recover"]:
        if len(sys.argv) == 5 and sys.argv[3] == "signed":
            print(json.dumps(open_replica(load(Path(sys.argv[2])), sys.argv[4]), indent=2))
            return
        check(len(sys.argv) == 4, "usage: spore-growth-recover DIRECTORY alice|bob|settlement|rest|freeport|lineage")
        if sys.argv[3] in ("freeport", "lineage"):
            folder = Path(sys.argv[2])
            party = "bob" if (folder / "bob.json").exists() else "alice"
            print(json.dumps(freeport(folder, party, lineage=sys.argv[3] == "lineage"), indent=2))
            return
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
        with net.start(), net.operate():
            assets = [net.exercise(k, directory / k) for k in KINDS]
            evidence = dict(schema=SCHEMA, genesis=net.genesis, network="dev", assets=assets,
                            transactions=net.committed, rejected=net.rejected, reorgs=net.reorgs,
                            tip=net.rpc("get_tip_header")["hash"], morph=os.environ["PAIR_REV"],
                            spore_source=os.environ["SPORE_REV"], programs=net.programs, core=net.rna,
                            market=net.market, node_sha256=hashlib.sha256(Path(os.environ["CKB_BIN"]).read_bytes()).hexdigest())
            if net.passkeys:
                import joyid
                evidence["wallet"] = dict(program=joyid.CODE, testnet_source=joyid.GROUP,
                                          locks=net.wallets, credentials="public-p256-fixtures")
            save(report, evidence)
        with running([os.environ["CKB_BIN"], "-C", net.root / "node", "run", *net.run_args], net.root / "restart.log") as proc, net.operate():
            ready(proc, lambda: net.rpc("get_tip_header"))
            restored = load(report)
            audit(net, restored, directory)
            check(net.rpc("get_tip_header")["hash"] == restored["tip"], "unexpected resubmission")
            for asset in restored["assets"]:
                asset["rested"] = rest(net, asset, directory / asset["kind"])
            restored.update(transactions=net.committed, rejected=net.rejected, tip=net.rpc("get_tip_header")["hash"])
        with running([os.environ["CKB_BIN"], "-C", net.root / "node", "run", *net.run_args], net.root / "rest.log") as proc, net.operate():
            ready(proc, lambda: net.rpc("get_tip_header"))
            check(net.rpc("get_tip_header")["hash"] == restored["tip"], "rest changed after restart")
            for asset in restored["assets"]:
                asset["after_rest"] = audit_rest(net, asset, directory / asset["kind"])
            if net.registered:
                row = next(r for r in net.committed if r["step"] == "dewgullet_rest")
                check(registry("confirm", step="rest", receipt=net.observation(row)) == "duplicate",
                      "rest applied twice")
                net.deliver(row)
                result = registry("summary", step="rest")
                save(directory / "dewgullet" / "freeport.json", result.pop("archive"))
                check(result["identity"] == restored["assets"][0]["identity"] and result["orphaned"] == 1
                      and result["progress"] == restored["assets"][0]["after_rest"]
                      and result["purpose"] == "stable", "incorrect growth assignment")
                restored.update(schema="wildbound.growth.registry.v1", registry=result)
                if os.environ.get("WILDBOUND_PAIR_RESALE"):
                    resale(net, restored, directory)
        if net.resale:
            with running([os.environ["CKB_BIN"], "-C", net.root / "node", "run", *net.run_args], net.root / "resale.log") as proc:
                ready(proc, lambda: net.rpc("get_tip_header"))
                verify_resale(net, restored, directory)
    if hasattr(net, "worker_log"):
        for event in ("recovered_lost_reply", "quarantined", "reconciled"):
            check(sum(r["status"] == event for r in net.worker_log) == 1 + int(net.resale),
                  "missing worker recovery " + event)
        restored["operator"] = net.worker_log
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
    if net.registered:
        if net.passkeys:
            rejected = [r["step"] for r in restored["rejected"] if r["expected"] == "JoyID 11"]
            group = ["dewgullet_fund_signature_0", "dewgullet_fund_signature_1", "dewgullet_rest_signature_1"]
            check(rejected == ["dewgullet_mint_signature_0"] + group * (2 if net.resale else 1),
                  "missing JoyID refusal")
        rejected_count = audit_freeport(directory / "dewgullet", restored["registry"], restored["assets"][0]["progress"])
        restored.update(freeport_copies_checked=2, freeport_rejections=rejected_count)
    restored.update(restart_checked=True, offline_replicas_checked=4, settlement_proofs_checked=2, offline_rejections=8)
    if net.resale:
        audit_lineage(directory / "dewgullet", restored)
        restored.update(lineage_copies_checked=2, lineage_rejections=6, offline_replicas_checked=6,
                        settlement_proofs_checked=3)
    save(report, restored)
    print("verified", len(restored["transactions"]), "canonical transactions,",
          len(restored["rejected"]), "rejections,", len(restored["reorgs"]), "reorgs")


if __name__ == "__main__":
    main()
