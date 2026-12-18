# Spore v3 individuals and RNA progression

Run `./wildbound/play spore` to replay a creature and a transferable character locally. It needs Git, Cargo, the Morph Rust toolchain and the locked dependencies of [Morph b1a1fe9](https://github.com/Morph-Channel-Network/Morph/commit/b1a1fe9e815a2ced25f59288d2854d793d602d7b). Set `MORPH_DIR` if the checkout lives outside `../Morph`. The runner builds from a disposable archive. The game and authentication service take no dependency on a Morph checkout.

Each individual starts with 80 units of stamina in this exercise. The original holder teaches two skills along a route, both participants sign the handover, and the new holder uses the learned ability. A transfer changes the beneficiary while preserving the RNA game revision and stamina. Each work action advances the revision once.

| Individual | First lesson | Second lesson | After handover | Remaining |
| --- | --- | --- | --- | --- |
| Dewgullet | Carry water, 6 | Climb with water, 8 | Irrigate uphill, 3 | 63 |
| Keeper character | Survey a crossing, 4 | Brace the bank, 9 | Place the span, 5 | 62 |

## What changes hands

The immutable unclustered Spore data carries a rule ID, a policy digest and a commitment to a portable birth record. The record covers the individual ID, type, origin, lineage, look and rules version. The RNA Type binds the original Spore Type and policy. The registered holder's JoyID, player ID, home authority, personal inventory and saves stay outside the character. A character transfer does not transfer an account.

The offline pair contains two distinct Type scripts and separate fixed capacities. The fixture tests the extended identity against both wallet destinations and a Vault. Admission freezes RNA at sequence 1. Four application updates cover two lessons, the transfer and one completed job. Each signature binds its predecessor, action, counter and full Morph candidate. Both participants must approve every update. The receiver checks the retained prefix before accepting a newer package. On simulated exit, both cells have the same beneficiary, the original Spore data is preserved, and the RNA successor is at sequence 2 and game revision 3.

The application reconstructs mastery and skills from the retained history. The bounded Morph trace tracks wear and game revision. The checkpoint alone cannot reconstruct the learned route. Keep the birth descriptor and signed application history alongside the checkpoint.

## Evidence and limits

A second process uses pinned public keys to review the saved history and recompute the claimed output before the runner publishes `target/orun-evidence/spore/evidence.json`. Tests reject former-holder work, premature skills, missing approvals, forged or reordered history, wrong lineage, stale packages, altered keys, edited beneficiaries and a split pair.

The offline exercise uses known keys and placeholder code hashes. It reviews application signatures and a derived payout without contacting a node.

## CKB development chain

```sh
./wildbound/play spore-chain
```

This command also runs the offline tests. Use a local CKB binary in `PATH` or set `CKB_BIN`. The tested version is 0.202.0 with IntegrationTest RPC. It needs Linux, Python 3.11+, Git, Clang with RISC-V support, Rust 1.92.0 for Spore and 1.95.0 for Morph, the `riscv64imac-unknown-none-elf` target for both and their locked dependencies. Set `SPORE_DIR` to the Spore contract repository or put it at `../spore-contract`. Without a checkout, the script fetches the [pinned Spore v3 candidate](https://github.com/a19q3/spore-contract/commit/1e33eed5c26056b4dfba723c2ddb58df4b72e590) into a local build cache.

The test starts a new loopback-only chain and redirects one development genesis award to a publicly known test wallet. It accepts no external endpoint or personal keys. It derives native code Type IDs from the funding input and output positions before compiling the Spore, Cluster and native Mutant lifecycle binaries. It deploys the dedicated [experimental Morph asset contracts](https://github.com/Morph-Channel-Network/Morph/blob/b1a1fe9e815a2ced25f59288d2854d793d602d7b/docs/spore-pair-review.md) independently of the ordinary release profile. Each pair reserves 407 and 350 test CKB for the immutable Spore and RNA respectively. A distinct State Cell carries 800 test CKB, refundable to participant zero. Additional wallet inputs pay fees. These are test parameters.

1. Mint an original Type-bound Spore and its RNA together for each individual. Reserve the initial exit before submitting custody. Enforce the RNA identity and original capacities at admission.
2. Sign four successive states per pair without mining. Each state binds the application journal head, beneficiary and cumulative work. Replay independently checks the lessons and inherited skills. CKB enforces physical custody, signatures, sequence and the bounded wear history.
3. Close the Dewgullet pair by mutual consent. Transfer that exact wallet pair in one additional transaction paying the seller 1,000 test CKB including the carried cell capacities. The buyer funds the fee. Only the RNA sequence advances in the sale.
4. For the Keeper, discard one copy of the journal and publish a stale state. Use the remaining signed package to correct it. Check refusal of a shorter delay and of a correctly encoded but premature transaction. Retire after 24 relative blocks from the correction. No new counterparty signature is obtained on this path.
5. Rewind the private node once across the sale and once across the correction and retirement. Check that the old confirmations disappear. Replay the same signed bodies and witnesses, applying the challenge delay from the new correction. Stop the node and restart it. Recheck canonical receipts, input links, live owners, seller output and the game journal in fresh processes.

Read `target/orun-evidence/spore/devnet.json` after a successful run. It includes the build revisions, deployment hashes, 13 canonical transactions, 14 refused candidates, three replacement confirmations, the signed asset transactions, both development journals and the post-restart observations. The node directory is removed on exit. The report does not constitute an independent chain archive.

Only disposable assets and synthetic births are supported. Both signers run in the test harness. The application journal is still required to restore learned skills. The production registry, player wallets and Voxygen have no issuance or sale entry point. The paid sale uses an ordinary atomic L1 transaction after the channel exit. No paid channel trade, public deployment or production custody is enabled.
