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

The application reconstructs mastery and skills from the retained history. The bounded Morph trace tracks wear and game revision. The checkpoint alone cannot reconstruct the learned route. Save the compact snapshot with the cell observation. Keep the signed application journal to verify every intermediate approval.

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

The standalone chain command uses disposable assets and synthetic births. Both signers run in the test harness. The portable recovery exercise below covers skills acquired during one channel opening. The production registry, player wallets and Voxygen have no issuance or sale entry point. The paid sale uses an ordinary atomic L1 transaction after the channel exit. Use the separate growth command below for in-channel consideration. Public deployment and production custody are disabled.

## Fixed-beneficiary training

Run `./wildbound/spore/run --training` to build the read-only replay binary and run the local signer exercises. This uses the same pinned Morph revision as the growth market. No network deposit is made. A dedicated channel key at index 1 is distinct from both the player and the policy issuer. The exercises sign eight separate heads, reload after each lesson, reject a changed opening and a valid alternative prefix, refuse a hidden round trip and verify a separate terminal close.

The [training adapter](growth/training.rs) accepts three phases of the existing `growth` command on the replay binary's `--chain` interface. Configure `WILDBOUND_TRAINING_PUBLIC_KEY` with the compressed operator public key, `WILDBOUND_TRAINING_RETURN` with the operator payout lock hash and `WILDBOUND_TRAINING_POLICY` with the attested policy ID. All three values are public, 0x-prefixed hex. Supply the observed one-pair funding anchor, both settlement lock hashes and the ordered keys. Keep the Freeport sale template and its work list out of these requests.

- `bind_training` derives the initial archive binding. State, Spore and RNA occupy outputs 0, 1 and 2 of the same funding transaction.
- `prepare_training` takes the saved archive and the ordered observation digests. For purpose `lesson`, include one new observation and the complete proposed journal. For `close`, provide the current observations and omit the journal. A second pass with the player's 64-byte approval validates it against the recomputed digest before operator review.
- `verify_training` checks the retained archive including both signatures on every publishable prefix and any terminal close. It returns the checkpoint, snapshot, sequence, allocation and whether the archive contains a close. The chain still determines delivery.

The adapter verifies the supplied history. Only the isolated exercise signs as the operator. Live funding observation, the exclusive play grant, durable per-opening serialization before the second signature and exit reconciliation remain service work. The service must source observations from its own ledger. A submitted archive cannot authorize play. A generic MORPHMX2 opening still permits transfers under its own rules. The training signer rejects them even if final balances and owner match.

## Paid growth channel

```sh
CKB_BIN=/path/to/ckb ./wildbound/play spore-growth
```

The runner uses a temporary loopback development chain, the same Spore source as `spore-chain` and [Morph e8dbea1](https://github.com/Morph-Channel-Network/Morph/blob/e8dbea1a28e17f36ef13a5887d6d41d90ed2958f/docs/rna-growth.md). It builds the RNA Core, rule and MORPHMX2 market before building the [Wildbound policy crate](growth/Cargo.toml) alongside that archive. The crate imports the pinned contract interface. Both classes share identical infrastructure and each pins its own application executable. No change to a Morph checkout, production service, player wallet or registry is involved.

By default both birth records are synthetic. To replay the Dewgullet birth from an earlier development registry run, use the following command. The runner compares the individual commitment to the previous report. It issues a fresh pair on a disposable chain. It neither migrates title nor updates the two homes. The lessons here reproduce the demonstration route.

```sh
WILDBOUND_GROWTH_BIRTH_REPORT=target/orun-evidence/spore/registry.json \
  CKB_BIN=/path/to/ckb ./wildbound/play spore-growth
```

Alice contributes 600 CKB and Bob contributes 1600 CKB per channel. The individual keeps 407 CKB in its Spore and 350 CKB in its RNA throughout. The 2200 CKB State includes the 408 CKB occupied by its shell. Each step below has a separate joint signature. Only publication or retirement exposes the events to the chain.

| Turn | Action | RNA revision | CKB payable to Alice and Bob |
| --- | --- | --- | --- |
| 1 | Alice teaches the first lesson | 1 | 600 and 1600 |
| 2 | Alice teaches the second lesson | 2 | 600 and 1600 |
| 3 | Bob buys the pair for 1000 CKB | 2 | 1600 and 600 |
| 4 | Bob uses the learned ability | 3 | 1600 and 600 |

The Dewgullet closes cooperatively. For the Keeper, the first signed turn is published, then challenged with the fourth. The buyer can finalize after 24 blocks using the stored record. No new issuer receipt or channel signature is required. An external fee input covers 0.01 CKB per transaction. The harness signs with publicly known test keys. The issuer attests to the actions. The RISC-V programs check the receipts, skill order, arithmetic, exact successor and payment. The application replay checks who acted on each turn. Neither a gameplay simulation nor JoyID wallet consent runs in these scripts.

The [application state](growth/policy.rs) is eight bytes. It carries format version 1, class, proficiency, stamina and a little-endian 32-bit completed job count. The original three-byte action carries version 1, actor index and one byte for the operation. Values 1 and 2 teach the two class-specific skills. Value 3 performs the job and 4 restores up to ten stamina without erasing experience.

### Independent RNA updates

After the first restart Bob spends each delivered RNA while referencing the corresponding Spore as a live dependency. His wallet signs the transaction with the event inside its witness. The issuer signs against the new RNA outpoint. Both individuals reach revision four. Stamina rises from 63 to 73 and from 62 to 72 with the same skills and job counts. The runner checks that the RNA Type refuses a signed eleven-unit increase and refuses a missing Spore. It restarts the node again to check the untouched identities and the two live successors.

### Offline recovery

Use the directory printed by the growth command. Replace `RUN` below with its actual directory name.

```sh
asset=target/orun-evidence/spore/recovery/RUN/dewgullet
./wildbound/play spore-growth-recover "$asset" alice
./wildbound/play spore-growth-recover "$asset" bob
./wildbound/play spore-growth-recover "$asset" settlement
./wildbound/play spore-growth-recover "$asset" rest
```

Each option needs the trusted `anchor.json` from funding, the pinned source archives and cached Rust dependencies. The participant options read only the named replica and check all four agreed versions. The settlement option reads only `settlement.json` alongside the anchor. It recovers the skill from the RNA batch in the actual closing witness, the final checkpoint and the signed close or disputed publication. It cannot recover private intermediate approvals. The `rest` option also checks `rest.json` against the delivered checkpoint and verifies the subsequent issuer receipt. Preserve both participant copies before signing. They are separate files on the test host, with no independent remote storage.

The runner checks canonical inclusion, recipient, capacity and fees against the node after restart. `target/orun-evidence/spore/growth.json` records 14 canonical transactions, 21 refused candidates, two replacement inclusions, build identities and post-shutdown recovery checks. Keep the original funding and observation files from a trusted source. Offline replay verifies commitments and signatures. It cannot establish current chain ownership or finality. This exercise leaves production listings disabled.

## Paid handover between two homes

Use the prerequisites for the two-home exercise below. Both variants start with a fresh birth and an uphill irrigation shift in the seller's running home. The second command takes the disputed path. Keep its matching report and frames together for the optional English Voxygen replay.

```sh
export PGHOST=/var/run/postgresql PGPORT=5432 WILDBOUND_TEST_DB=wildbound_test_orun
export CKB_BIN=/path/to/ckb
./wildbound/play spore-growth-registry
./wildbound/play spore-growth-registry --dispute
./wildbound/play spore-growth-film
```

Alice teaches the nocturnal hatchling, watches it water both rows and takes it off duty before recalling it from Orun. The stable reserves its assignment and checks the birth against the official nursery, parents and egg. The registry reconstructs the Type scripts and opening state from the resolved cells. It verifies both contributions, the 1000 test CKB price and the 24-block dispute delay. In addition to order actions, six separate test JoyID approvals cover minting, funding by both parties, the two sides of the signed sale and the buyer's later rest. Consent to the sale commits to the four signed turns, frozen outpoint, identity, policy, payout, checkpoint and exit route. The approval transaction stores the agreement without handing over the animal.

For a dispute the runner disables registry calls from the first publication through confirmation of the final transaction. Only Bob's saved package and fee wallet are needed. The operator subsequently resolves the winning State, final outputs and witnesses against the stored agreement. Alice receives 1600 test CKB including her deposit. Bob receives 600 test CKB and the intact pair. A successful canonical receipt advances the assignment exactly once. The test also removes that inclusion while the animal is deposited, checks that dispatch is suspended and reconciles the original signed transaction in another block.

The buyer's first dispatch checks the live Spore and RNA. The server rejects Alice's earlier save even with a matching room checksum. After a room restart Bob's trained hatchling completes one night delivery and waters two rows. Bob recalls it, signs a standalone RNA update and can summon it again. The second dispatch checks the Spore from the sale and the RNA from the later transaction. Superseded evidence, old generations and unauthorised transfers cannot start a new dispatch. The second visit preserves both deliveries. A resale run then plays two more shifts before Bob lists the animal.

Use `target/orun-evidence/spore/growth-cooperate.json` and `growth-final.json` to inspect the two runs. The dispute report contains 16 canonical transactions and 26 refused candidates across the registered Dewgullet and a synthetic Keeper. The cooperative report contains 14 and 21 respectively. Both include two reorg exercises. Use `spore-growth-recover` with the corresponding archive from each run.

`spore-growth-film` uses X11, Vulkan and FFmpeg with libass. It reads `growth-final-frames`, verifies the birth UUID and registry receipts against `growth-final.json`, and writes `growth-film/night-delivery.mp4`. The replay uses recorded nursery states and a survey camera. Captions identify the reservation race, cancellation, final order, agreement and settlement while the animal is deposited. The field work plays at 4.8 times simulation speed. No wallet UI or player input is recorded.

### JoyID cell locks

Use the same local PostgreSQL, CKB and Rust environment as the paid handover. Install the pinned `signin` dependencies and curl. The registry and node use disposable local state.

```sh
./wildbound/play spore-growth-registry --joyid
./wildbound/play spore-growth-registry --joyid --dispute
./wildbound/play spore-growth-film --joyid
```

The [loader](joyid.py) reads public program deployments from CKB testnet. It pins the JoyID code and five library data hashes from [the testnet dependency group](https://pudge.explorer.nervos.org/transaction/0x952c690b8547dea50bfc5dbbf291120fd3a5e1b74af80f0dbaa2db2eb6a01888). The standard genesis dependency supplies the secp table. The first run caches verified bytes under `target/spore/joyid`. Later runs recheck each digest and can use that cache offline. No third-party executable is committed. Only fixed deployment transaction IDs are sent to the public read endpoints.

A deployed [JoyID Type script](https://docs.joyid.dev/guide/ckb/smart-contract) identifies the testnet account. A fresh development chain has a different Type ID namespace. The worker binds the canonical account arguments to the same program bytes with a local Data2 lock. Each contribution, issued pair, delivered pair, payout, fee input and wallet change in the paid lifecycle uses that lock. The bootstrap code deployment uses the dev genesis wallet. Channel updates still use the separate secp256k1 participant keys. The opening binds both selected settlement lock hashes. Existing secp256k1 archives retain their original encoding.

The [approval page](../../signin/spore/approve.js) distinguishes a game message from a [raw transaction signature](https://docs.joyid.dev/guide/ckb/sign-raw-transaction). The registry exercises four signing groups across issuance, joint funding and the later RNA update. Each buyer and seller uses a separate public P-256 fixture key. The driver exercises the same private request, review, witness and assembly functions with the SDK's signing challenge and witness builder. The local node runs the pinned JoyID code on every spend. Fee-only closing and dispute signatures work without the operator. The buyer's standalone update preserves the RNA event in `WitnessArgs.input_type`.

The node rejects a changed signature in each of the four groups. The independent receipt verifier checks the mint, both funding groups and the closing fee signature. A fifth negative receipt case changes only that fee witness. The later rest is checked separately against the delivered RNA. A private test registry and fixture credentials cannot demonstrate a live device, a production issuer or testnet acceptance. This profile handles main keys only. It does not resolve recovery or subkey proofs.

Inspect `growth-joyid-cooperate.json` and `growth-joyid-final.json` under `target/orun-evidence/spore`. The cooperative run confirms 15 transactions and rejects 25 candidates. The disputed run confirms 17 and rejects 30. The English replay uses its own `growth-joyid-film` directory. Use `spore-growth-recover` on the corresponding printed directory as described below.

### Freeport order and receipt

Both paid registry commands run a private [Freeport order book](../../signin/spore/freeport.js). The first sale uses one home-trained Dewgullet, a fixed price of 1000 test CKB including pair capacity, no market fee and separate funding and exit fees of 0.01 test CKB each. Dispute publications also need fee inputs. The seller alone authorises issuance. The first buyer is selected after minting.

| State | What can change |
| --- | --- |
| Open | The seller signs the order ID, network, policy, mint, Spore, RNA checkpoint, assignment generation and revision, payout, fee terms and expiry. The stable reserves the idle animal. An order lasts up to 24 hours. |
| Held | One distinct buyer signs for the advertised revision and a wallet for at most 90 seconds. A timed-out hold reopens the listing at a new revision. An expired listing or signed cancellation frees the assignment before funding. Each read sweeps due orders. An operator can also call `sweep` directly. |
| Settling | Before the first CKB signature the operator verifies the live mint and both contributions, then saves one unsigned funding body and binds the winner. A restart can recover it with `resume`. The signed journal takes over before broadcast. Timeouts and cancellations cannot free an executable sale. An abandoned funding attempt stays reserved pending proof of invalidation. |
| Sold | Canonical payment and delivery change the caretaker and order together while both homes sleep. The buyer requests a separate dispatch. A removed inclusion quarantines the asset. Reconciliation requires the original signed transaction in a new canonical block. |

Two independent readers see the same order revision. Two generated buyers race for the first reservation and Alice cancels that order. The exercise then expires a listing and a hold using the database clock. Bob reserves the reopened offer. Seven signed order actions across these cases are counted separately from the six transaction and agreement approvals. Only the successful order and match enter the portable trade receipt.

After the command prints its recovery directory, set `asset` to its `dewgullet` subdirectory.

```sh
./wildbound/play spore-growth-recover "$asset" freeport
```

Keep the trusted `anchor.json`, `freeport.json`, `settlement.json` and either participant's signed history (`bob.json` or `alice.json`). The [verifier](../../signin/spore/receipt.js) uses the cached Rust replay binary and installed sign-in dependencies. It verifies the development wallet signatures, match digest, funding inputs, price, payout, fees, original identity, application history and delivered checkpoint. It reports the settlement transaction ID. The runner repeats verification from each replica after node shutdown and rejects a changed price, replaced reservation, swapped signatures, redirected payout, partial pour, substituted keeper and repeated edit revision.

Keep this archive private. It includes test player IDs, public keys and transaction bodies. Login sessions and signing credentials stay outside it. The archive cannot prove account membership, database time, CKB script execution, canonical inclusion or present ownership. Recheck the live chain before granting use. Public listings and service-independent order discovery remain open.

### Voxygen Freeport journal

Set `WILDBOUND_FREEPORT_JOURNAL=1` on a private testnet issuer with the operator tables and on its Voxygen client. In the diary, open the bag tab. Market lists available offers. My orders includes your own reserved, pending and past orders. Select a row for the order version, skill, policy job count, stamina, listed or delivered RNA revision, price, fees, settlement route and receipt. Refresh reloads the page. Hold and listing deadlines are shown in UTC. A removed confirmation hides the settlement until reconciliation. The client fetches snapshots directly from its configured [JoyID issuer](../../signin/README.md#testnet-asset-approval). Without the private operator and a configured wallet, the journal stays read-only.

With the operator enabled, Stable lists idle JoyID pairs after mint or a confirmed rest. Select a Dewgullet to review a ten-minute listing at 1000 test CKB. An open offer in Market allows a different player to reserve it for up to 90 seconds, including review time. The seller can cancel an open or reserved order before funding is pinned. The browser shows the individual, order, terms, locks and fees. Returning to the diary shows the exact order in My orders. Stop waiting ends local polling. An action already submitted can still commit. Refresh My orders if confirmation was lost.

In My orders, both players open **Choose cells** for their reservation. The seller selects one 600 test CKB cell and a separate fee input. The buyer selects one 1600 test CKB cell. The diary shows exact outpoints and change. It searches the latest 64 plain cells for that JoyID lock and shows up to 12 candidates. Exact deposits and one fee cell leaving at least 63 test CKB of change are required in this profile. The issuer checks the live sources against its own development node. Selecting cells creates a database reservation only. Other wallets can still spend those inputs. The selection stays fixed for this hold. Cancelling or timing out before pinning releases it. Both players can refresh to see the pinned proposal when all three choices are present.

After the operator pins funding, both players open My orders and review three separate proposals. Refresh after the other player responds. The first completed reply survives logout and issuer restart. A pending prompt expires with its session.

| Review | What the player approves |
| --- | --- |
| Deposit | JoyID signs a spend of test cells for the player's own input group. The seller supplies the pair and 600 test CKB plus the 0.01 funding fee. The buyer supplies 1600 test CKB. A signed spend can remain valid after the browser closes. |
| Funding record | Once both witnesses verify, each player approves the assembled funding record with JoyID and the channel key. The operator can submit the transaction once both replies are stored. |
| Sale | After funding confirms, the operator automatically prepares the issuer-attested history for review. Open Work log to see each policy event and the beneficiary change. A second page shows turns five to eight when present. Check the projected skill, jobs, stamina, RNA revision and exit route before approving the agreement with JoyID and the channel key. The price of 1000 test CKB includes the pair's capacity. The seller receives 1600 and the buyer receives the pair and 600 before the buyer's 0.01 closing fee. Dispute publication fees are separate. Only confirmed delivery changes the stable assignment. |

For a cooperative exit the buyer selects a fee input, checks the change and refreshes to sign input 3 in JoyID. The seller can stay offline. The issuer rebuilds the agreed transaction and stores the verified witness and signed step together. A disputed exit uses the buyer's independent recovery package and fee wallet. Neither path grants custody until canonical settlement.

Work log remains available on each sold receipt. The verifier checks both channel signatures on each record and the issuer evidence for the policy events. The client replays the expected changes to stamina, job count and revision. The handover consumes no stamina. The diary shows shortened receipt hashes alongside the signed actions. The client compares all full commitments with the listing, hold, funding and sale messages. The offline verifier reconstructs the same `training` array from the signed records even for earlier archives without the display fields.

The local test wallet runs as a separate process with `--order-wallet` for listing, reservation and cancellation or `--channel-wallet` for funding records and sales. Set `WILDBOUND_FREEPORT_SIGNER` to its absolute path on the desktop. It reads one JSON value on stdin. An empty object returns a compressed public key in `wallet`. An object with `message` returns that key and a hex P1363 `signature` over the canonical order message using secp256k1 and SHA-256. The desktop checks the phase, participant, terms and digest before asking for a channel signature. Neither helper receives a desktop bearer or raw transaction. Only the optional fixture selector is passed through the environment. The replay binary below uses publicly known keys. Select the original seller with `WILDBOUND_FREEPORT_PARTICIPANT=0` or the original buyer with `1`. These keys are for disposable local cells only. The signer has no CKB transaction command on this interface.

For a sale the wallet also returns `endorsements`. Derive all journal prefixes from the final journal and the funding anchor in `history`. Check the issuer evidence, work digests, funding outpoints, opening, order, payout and every displayed change before signing. Sign each Morph publication digest directly as a compact 64-byte secp256k1 signature. For a cooperative sale append the closing signature bound to the opening State outpoint. The separate application signature commits to the entire review. The issuer checks each response before saving it, assembles both in channel key order and verifies the complete history. Earlier archives that bound the fully signed records retain their original verifier.

The JoyID resale exercise builds the browser bundles and uses a temporary Unix socket and a private node. Each cycle exercises cancellation, listing and reservation through the issuer routes, including duplicate delivery, a declined review, competing buyers and a stale order version. The harness supplies the approval through the consent service with fixture credentials. The winning reservation feeds the funding and settlement tests. The driver restarts the issuer between participants, revokes the first session after each completed reply and reverses the signing order on resale. The harness saves order samples and signed messages beside the nursery frames and removes the disposable schema. To check the English and Simplified Chinese diary sheets after a disputed JoyID resale, run the following from the repository root.

```sh
export WILDBOUND_JOURNAL_SAMPLE="$PWD/target/orun-evidence/spore/growth-joyid-final-resale-frames/journal-1.json"
export WILDBOUND_TEST_ORDER_WALLET="$PWD/target/spore/e8dbea1a28e17f36ef13a5887d6d41d90ed2958f/debug/examples/replay"
cargo test --locked -p wildbound-client --lib joyid:: -- --include-ignored
cargo test --locked -p wildbound-voxygen --no-default-features \
  --features simd,singleplayer,shaderc-from-source --lib hud::diary::freeport -- --include-ignored
```

The test lays out the real Conrod widgets with the game fonts and a portrait assembled from the carrier's voxel parts and birth palette. It rasterises the content area to `journal-1.en.png` and `journal-1.zh-Hans.png` beside the input. It also renders the Stable, Market and My orders pages for both cycles. It clicks each row, tab, review button and Refresh, then checks that expired offers lose their action. For both cycles it renders each matched phase from both sides, checks the action and verifies font coverage. It also exercises funding selection, fee-only approval on cooperative exits and work logs for both pending and sold orders. The client test reconstructs choices from the indexed outpoints, checks the recorded order and channel requests, rejects modified intermediate history and reproduces the message signatures with the corresponding fixture adapter. To repeat with a cooperative exit, use the sample under `growth-joyid-cooperate-resale-frames` after that run. These tests replay captured data. They do not drive a live browser or a running game.

### Personal channel archive

Keep the Freeport order UUID and the **Terms** digest from the sale approval separately from the download. Add the `0x` prefix to that digest. The agreement ID and the funding transaction ID serve different purposes. After both signatures are recorded, each participant can download their own copy through the private issuer.

```sh
umask 077
./wildbound/play home archive "$order" > my.sale.json
./wildbound/play spore-growth-recover my.sale.json signed "$digest" > recovered.json
```

Only the first command needs sign-in. The second uses installed sign-in dependencies, the pinned Morph source and the offline Rust build cache. It checks the approval digest and both signatures, reconstructs every prefix and verifies the signed publication and exit data. The output contains the funding anchor, signed records and reconstructed versions. Keep these files private. This proves an agreed state. Verifying inclusion still requires a chain observer. Keep the complete Freeport receipts separately to audit the underlying home edits.

### Private Freeport operator

The [operator](../../signin/spore/run-operator.js) shares the private issuer's PostgreSQL schema. It handles the JoyID MORPHMX2 development profile only. The two resale commands below run the full exercise with two competing worker processes. For a separate operator, point the standard PostgreSQL environment and search path at a private registry initialized with the current pair, consent, Freeport and wallet tables. Enable the local CKB Indexer RPC and run the development node with `--indexer`. Use the same issuer origin, local development RPC and absolute `REPLAY` path as the [desktop service](../../signin/README.md#testnet-asset-approval). Set `JOYID_NETWORK=testnet` and pin `WILDBOUND_FREEPORT_GENESIS` to the trusted development genesis hash.

```sh
node signin/spore/run-operator.js
node signin/spore/run-operator.js --request < command.json
```

The first command follows the database continuously and accepts one JSON object per line on stdin. Closing stdin leaves the watcher active. Send SIGTERM to stop it. The second command submits one local request while a watcher runs. Only the local operator may supply commands. Each has an `op` and the winning signed hold digest in `match`. Use CKB JSON outpoints with `tx_hash` and hexadecimal `index`. A response with `result` acknowledges the request. State changes arrive separately with a `status` and transaction hash.

| Operation | Other fields | Result |
| --- | --- | --- |
| `fund` | `seller`, `buyer` and `fee` outpoints | Resolve the 600 and 1600 test CKB contributions, seller fee cell and current pair. Derive the market Type ID and opening from the order. Pin the unsigned body for both wallets. Retrying with different coins fails. |
| `draft` | None | Verify the confirmed opening and pinned home receipts. Return the funding anchor and unsigned journal prefixes with issuer evidence. |
| `stage` | `records` | Check the confirmed opening and exact unsigned draft. Retry staging the sale in My orders. |
| `close` | `fee` outpoint | After both sale reviews, return the cooperative transaction, transaction ID and the buyer's fee group at input 3. Review and sign in the fee wallet. |
| `seal` | `fee`, `txid`, `witness` | Rebuild the same cooperative exit, check the returned fee witness and persist the signed transaction. |
| `observe` | `txid` | After an independent disputed exit, resolve its canonical transaction and inputs from the node. Verify the winning publication, payment and pair against the agreement. |

The [watcher](../../signin/spore/worker.js) prepares funding and cooperative closing reviews from the selected cells. It also stages the sale after funding confirms. Diary orders require no manual operator commands. The local commands remain available for private construction and recovery checks. The watcher follows the signed mint, funding, sale and rest steps. A PostgreSQL advisory lock serializes workers per animal. An unknown transaction can be submitted only with the original witnesses and matching live sources. Pending or proposed transactions wait. Rejections leave the reservation intact. One canonical inclusion suffices for this development exercise. The watcher checks the transaction body, witnesses, block hash and live assets before advancing the stable. It monitors the latest receipt while the animal is deposited. On a rollback it quarantines the assignment and resumes the saved spend after the predecessor and inputs are available. A disputed finalization also waits for the 24-block delay.

The [test relay](operator_fixture.py) drops the opening response after the node accepts the transaction. It kills both workers, restarts them and checks that the pending transaction was submitted once. For a disputed exit both workers stop before publication and remain offline through finalization. The `operator` array in the report records the recovery events. The exercise selects indexed cells over the desktop routes, collects independent wallet endorsements and downloads each signed archive through a fresh session and signs the closing fee through the buyer's approval route. It compares the resulting transactions with an independent builder. Continuous checking of working animals and reconstruction across multiple missing predecessors remain open.

### Hosted work and verification

The server writes a [work observation](../../server/src/orun/ledger/dew/nursery.rs) in the same PostgreSQL transaction as each relevant room edit. The [issuer](../../signin/spore/work.js) checks the official campaign, individual, keeper, epoch, revision, delivery number and the sequence of assignment, feeding, full uphill pour and release. A rollback removes both the edit and observation. Assignment reservations keep a listed animal out of the garden.

* **Attested facts.** The issuer vouches for the hosted events. Each version 2 action adds a 32-byte SHA-256 commitment to a canonical, domain-separated lesson and its source rows. The private receipt contains those rows for offline verification. Only the digest goes into the action. The chain cannot observe the garden.
* **Deterministic rules.** The application policy checks skill order, stamina, recovery and job counters. A first sale uses the departure for carrying, the full pour for lifting and the completed shift for irrigation. Each further shift adds a rest followed by irrigation. Resale begins with irrigation using the inherited skill. The last turn transfers the pair and payment. After delivery, operation 5 charges three stamina for a new job and restores ten up to the cap of 80 in the same RNA update.
* **Scope.** This development profile accepts one to three shifts before first sale, a standalone shift after delivery and one to four more shifts before resale. An odd number of policy events fits the eight-event Morph limit. The issuer rejects an incomplete trip, missing record or longer pending history as a unit. Longer histories still need intermediate checkpoints. No training occurs while listed. The independent signer processes use public fixture keys and reject changed evidence before signing. The same Morph binaries also settle the separate Keeper example.

### Resale after recovery

Use the same private PostgreSQL and CKB setup as the registry exercise. Choose one of the following routes.

```sh
./wildbound/play spore-growth-registry --joyid --resale
./wildbound/play spore-growth-registry --joyid --resale --dispute
./wildbound/play spore-growth-recover "$asset" lineage
```

For the last command set `asset` to the new run's `dewgullet` directory. Retain both the top level and its `resale` subdirectory. Each needs its own anchor, settlement, rest, Freeport archive and one party's signed journal. The verifier checks both orders, the rest in between and the final successor. It compares the first buyer's player ID, channel key and settlement lock to the second seller's. It can run after the node and database stop. The original `freeport` command still reads older first-sale receipts.

Use `--resale=1` through `--resale=4` to vary the number of additional shifts. The following example uses the default of two. Bob records a full shift and rest in a standalone RNA update. He then completes two more shifts before listing the animal. The listing binds the original Spore at settlement output 2 and the later RNA at rest output 0. Before accepting funding, the observer resolves both outputs, verifies the signed rest and checks the snapshot against its state root. Cancellation or expiry leaves Bob in control. Pinning a new funding transaction starts a fresh cycle. The registry retains the signed steps and agreement of the previous cycle.

| Event | RNA revision | Stamina | Policy jobs |
| --- | ---: | ---: | ---: |
| First delivery to Bob | 3 | 63 | 1 |
| Bob works and rests | 4 | 70 | 2 |
| Second delivery to Alice | 7 | 74 | 4 |
| Alice works and rests | 8 | 80 | 5 |

The two original payout cells fund the second market in reverse order. Alice buys the same animal back for 1000 test CKB. This exercises a return sale between two test accounts. It provides no evidence of market demand. Across both sales the default exercise counts five full night deliveries and rejects both sellers' old room images. Each buyer also keeps the original birth and skill through a room restart.

Reports use the `-resale` suffix. The JoyID cooperative route confirms 18 transactions and rejects 36 candidates. The disputed route confirms 22 and rejects 46. Both include three chain reorganisations across the Dewgullet and Keeper exercises. The two-order verifier checks nine JoyID input groups, including both standalone rests and both closing fees. It rejects a substituted rest, an old history, reused funding signatures, a mismatched final successor, a substituted buyer shift and a repeated seller job.

The observer trusts its isolated CKB node for script execution, canonical inclusion and current unspent cells. A single inclusion is sufficient in this disposable network. Reconciliation covers the deposited assignment and dispatch boundaries. There is no continuous production watcher while the animal works. The test uses generated credentials, public development keys and private database schemas. It enables no public exchange.

## Two-home registry exercise

Use the chain prerequisites above, the Wildbound server toolchain, Node 22+, the locked dependencies from `npm ci --prefix signin` and a local PostgreSQL database named `wildbound_test_*`. Its role needs permission to create temporary schemas. For example, with an existing database and a local socket, run

```sh
PGHOST=/var/run/postgresql PGPORT=5432 WILDBOUND_TEST_DB=wildbound_test_orun \
  CKB_BIN=/path/to/ckb ./wildbound/play spore-registry
```

The runner creates a random schema and drops it on exit. The private chain uses two test identities, generated ES256 credentials and a local membership fixture. Both accounts go through the issuer’s sign-in and PKCE exchange. They have no production authority. The normal game and issuer require neither Morph nor a chain connection.

1. Alice bonds with both parents in her hosted garden. The room sleeps through the 90-second incubation. The worker restores the nursery. Alice teaches night irrigation and recalls the hatchling before requesting a mint. The registry checks the recorded egg, birth, issuer, rules and lineage against the unbound stable assignment. One of two simultaneous reservations succeeds.
2. Bind the birth commitment to the native Spore and a single RNA successor. Sign the exact terms separately from game admission. The issuer verifies a fresh [JoyID game approval](../../signin/README.md#testnet-asset-approval) for the mint and both participants’ approvals for entry, settlement and sale. No ordinary movement or night work needs a signature. Development wallet keys sign the CKB inputs. Keep both the outgoing transaction and its witnesses in PostgreSQL before broadcast. A fresh process recovers each missing submission reply from this journal.
3. Both channel participants sign the uphill irrigation exercises. Alice retains title through settlement. She assigns the night shift, closes the room, verifies the assignment on return and recalls the child. The immutable breeder and the current caretaker are separate fields. A room restart must preserve both and the assignment.
4. While both homes sleep, Bob uses his separately funded input to buy the child from Alice. The atomic CKB transaction pays her 1,000 test CKB. His change covers the remaining balance after a 0.01 test CKB fee. Rewind the sale, quarantine access, reject the stale block and reconcile the original signed transaction in a new block. After the node restarts, check both live outpoints and dispatch the same child to Bob’s home. Restore Alice’s old family together with its valid checksum and require a revoked assignment error. Bob’s child must remember the training, draw two units of water and irrigate both rows at night. The old tickets keep their original principals.

Inspect `target/orun-evidence/spore/registry.json`. The registry section records canonical transaction and block IDs, distinct homes and caretakers, the final assignment generation and the number of orphaned registry receipts. It records the count of consumed JoyID approvals and labels the generated credentials. It omits player sessions, seeds and home credentials.

With that report and its matching `frames/*.ron`, use `./wildbound/play spore-film` on an X11 Vulkan display. FFmpeg with libass and libx264, DejaVu Sans Mono and DejaVu Sans are required. The output is `target/orun-evidence/spore/night-delivery.mp4`. Voxygen replays the actual recorded poses through its terrain and figure renderer. The camera moves around selected nursery states. The delivery samples play at 4.8 times simulation speed. Captions use the matching individual and transaction receipts. This is an automated replay with test wallets. It contains no live desktop or wallet footage.

The trusted observer reads the local node before dispatch. One canonical inclusion is sufficient only for this exercise. It covers a rollback while the child is deposited. Continuous monitoring of a working animal, external wallet changes, arbitrary species, production issuance and a public market remain outside this runner. The registry projects the verified skill into the nursery's taught flag and grants no crops or stock.

## Restore skills without the operator

The original chain and registry exercises print a new directory under `target/orun-evidence/spore/recovery/`. Each contains `dewgullet` and `keeper` exports. Use the printed path in place of `RUN`. The recovery command requires the pinned Morph source and cached Rust dependencies. It builds offline and has no database, wallet or node requirement.

```sh
asset=target/orun-evidence/spore/recovery/RUN/dewgullet
./wildbound/play spore-recover "$asset/observation.json" "$asset/snapshot.json"
./wildbound/play spore-recover "$asset/observation.json" "$asset/snapshot.json" "$asset"/receiver/*.json
```

The first command derives a `wildbound.spore.skills.v1` result from the birth descriptor, channel configuration, spent State outpoint, ordered actions and final bilateral publication signatures. It rebuilds each action commitment and the final Morph candidate. Recomputing settlement must reproduce the observed RNA, including the settlement digest. This profile accepts the first retirement or one subsequent wallet sale. It cannot infer earlier openings, a full genome or current ownership from the files.

An observation records the genesis hash, both Type hashes, immutable Spore data and RNA bytes. During the exercise the buyer reads both live cells and verifies the complete journal before the purchase. After restart the runner captures the final pair again, then stops CKB and verifies the exports. Outside that exercise, obtain an independent observation to check a particular chain state. A bundled observation is historical evidence only. These public test keys provide no production authority.

The second command verifies every application signature and returns the CKB BLAKE2b digest of the exact journal bytes. Compare it with `after_restart[].recovery.verified_journal` and the filename. Without a journal this field is null. A corrupt journal fails the command. Sender and receiver copies are separate files on one machine. Losing both leaves the compact action history recoverable from the snapshot, without the original intermediate signatures. Losing both journals and the snapshot leaves only the bounded on-chain state.

`after_restart[].capacity` records integer shannons. Custody totals the three observed Cells. Exit retains the Spore and RNA and returns the State capacity. Per-step fees use canonical inputs minus outputs and exclude contract deployment, replaced blocks and the sale price.
