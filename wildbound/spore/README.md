# Spore v3 individuals and RNA progression

Run `./wildbound/play spore` to replay a creature and a transferable character locally. It needs Git, Cargo, the Morph Rust toolchain and the locked dependencies of [Morph 15a25ba](https://github.com/Morph-Channel-Network/Morph/commit/15a25ba78bf863feae2d71e498bb20e3a02b4dd5). Set `MORPH_DIR` if the checkout lives outside `../Morph`. The runner builds from a disposable archive. The game and authentication service take no dependency on a Morph checkout.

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

The fixture uses synthetic births, known test keys and placeholder code hashes. Its signatures cover an application transcript. No RPC, key store, production registry, on-chain mint, transaction signature or sale participates. Do not deposit any assets. The current release contracts have no paired custody path. A development deployment still needs to enforce the extended Spore content, one RNA successor, actual wallet locks and the signed disposition on both close paths. The skill records also need durable restore across subsequent channel openings.
