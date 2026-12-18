# Field station development channel

Run `./wildbound/play station` on Linux with a local CKB executable in `PATH` or set `CKB_BIN` to its absolute path. The tested binary was CKB 0.202.0 (d0a6c95). Set `MORPH_DIR` if the Morph Git repository is somewhere other than `../Morph`. The run needs Python 3, Git, Make, Cargo, Rust 1.95.0 with the `riscv64imac-unknown-none-elf` target and the locked dependencies of both revisions.

The command uses pinned Git archives and separate Cargo targets. It leaves both checkouts and Wildbound's dependency graph alone. All node, Hub and signer state lives in a disposable private directory. The runner generates test keys, assigns one local genesis award to a development wallet, starts a fresh chain and uses loopback RPC. There is no external node or operator key option. No game process or gameplay database participates.

| Component | Source | What it verifies |
| --- | --- | --- |
| Two Hubs, Rust SDK and recovery reader | Morph v4.1.0 at `66a2ec775b9fd24f2e0b6452388b4e0f195c1585` | Readiness, peer, asset, amount, expiry, issuance retry, wallet decode, local settlement, receiver event cursor and signed recovery summaries |
| Offline allocation and adjacent credit reader | Morph SDK `6a28b4ff6ff437b40079d7c994787efa7f25e442` | Exact participant lock hashes and balances, unchanged reserve lanes and refund lock, one adjacent ordinary signed transfer |
| Devnet CLI, signer services, watcher and deployed contracts | Morph `a8f427579b5bbe25a68f0fcb6f70cd93819c79db` | Admission, one plain CKB Vault, two-party updates, live funding, publication and terminal payouts |

The v4.1.0 tag's local admission policy expired on 4 December 2026. Its CLI refused a fresh admission. The development run uses the later revision's own contract manifest and time-limited policy, reviewed through 10 January 2027. It checks all eight deployment hashes. The two revisions differ in contract identity, including the State Type. The original tag is only tested as a Hub, SDK and reader. On expiry, require a reviewed Morph revision with matching artifacts before repeating chain admission.

## How to read the report

A successful run writes `target/orun-evidence/station/evidence.json` atomically. Check the process result before reading it. A failed run leaves any previous report intact. It records public identifiers, commitments, compatibility checks and chain outcomes. Signing material, preimages, bearer tokens and recovery package contents stay out of the report. The disposable chain disappears at teardown. This summary cannot be used to reopen it.

1. Each exercise funds and activates one direct channel. The development wallet contributes the test funds and pays fees. The two allocations start at 50 and 10 test CKB, with 100 CKB of reserve each and a distinct 464 CKB State carrier. The initial exit is saved on both sides before creation signatures.
2. The two nursery quotes cost 100,000,000 and 200,000,000 shannons. The receiver stores an order digest that pins both Hub identities, both payout identities, the funding context, previous package, price and intended next state. Only one transition is under consideration at a time. A separate wallet decodes the signed invoice. Repeating the creation request with the original mutation context must return the same invoice and revision.
3. The probe deliberately calls local invoice settlement **before** the corresponding channel update. The Hub reports `paid` and emits a local event. The balances remain unchanged. The old recovery package fails the new amount check. This is why the field station cannot fulfil a job from an SDK event.
4. Separate signing processes then approve states 2 and 3. No block is mined during either update. Both journals export identical packages. Both CLI revisions validate the signatures and bound context. The SDK reads both allocations through Core and checks the exact transfer against the preceding signed exit. A one-shannon error must fail. An ordinary descriptor contains no invoice ID. The order association depends on the experiment's exclusive local assignment.
5. One exercise checks the exact cooperative close hash and repeats submission. The other stops both Hubs and runs a watcher against the merchant's recovery directory. It first leaves a healthy channel open. After state 2 is published it selects state 3, supersedes the old claim and rejects early finalisation. Finalisation waits for the 24-block challenge delay. Each run checks the canonical transaction, live payout cells, returned carrier and spent sources. The merchant receives 113 CKB including reserve and opening balance, a net increase of 3 test CKB.

The basic probe grants zero jobs. Free play and JoyID do not depend on it.

## Optional merchant ledger

Use Node 22 or later, the sign-in dependencies (`npm ci --prefix signin`) and a local PostgreSQL database named `wildbound_test_*` with permission to create schemas. Set `PGHOST` to a local socket directory or loopback host and set `PGPORT` and `PGUSER` as needed. Each run creates its own randomly named schema, synthetic test sessions, test residents, deposited parents and a separate stock of pods. It removes that schema on exit.

```sh
export WILDBOUND_TEST_DB=wildbound_test_station
./wildbound/play orders
./wildbound/play station-orders
```

The first command tests concurrent holds, player and settlement limits, expiry under contention, stale leases, missed and repeated events, reconnect, refunds and native births. It advances test timestamps for slow cases. The second uses real development-channel transitions and a 90-second nursery clock. It reserves two pods, a trained day keeper and a mist parent for each order. One payer visits two distinct test homes per channel. Each home has one independent paid slot. The consent digest and local order ID enter the invoice description before the separate signer processes run.

Approval closes at 180 seconds. A submitted or ambiguous payment can retain its inputs through the 300-second deadline. PostgreSQL supplies the clock. A late receipt opens a liability. Releasing materials leaves the transition quarantined until reconciliation. Consumers lease durable outbox rows and listen for opaque ticket notifications with a two-second fallback scan. The receiver commits credit independently of the economy worker. A failed job requires a separate compensation record.

Read `target/orun-evidence/station-orders/evidence.json` after success. The test records the local zero-job observation, time from committed receiver evidence to scheduling and to observation by a new session, birth IDs and UTC reconciliation totals. Timestamps are database measurements and exclude wallet review. A pair of competing native workers must return the same child from each job.

No public endpoint accepts channel evidence or synthetic identities. Only the private development runner submits verified receipts through its child process. Refund tests exercise ledger entries with synthetic reverse references. They do not execute a reverse payment. The runner uses disposable identities and does not establish production custody, authorise a real wallet or issue tradable assets.
