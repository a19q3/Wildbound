# Wildbound

Wildbound is a cooperative voxel adventure on Orun. Development takes place on `main` and uses the native Voxygen renderer, shared Rust simulation, transport, chunk streaming and character persistence. See the [implementation plan](wildbound/Plan.md) and the [native baseline](wildbound/README.md).

## Start development

Use the pinned Rust toolchain, LLD, CMake, a C++ compiler, Python 3 and the Linux graphics, audio and input development libraries. The game uses PostgreSQL for room state. The sign-in service uses Node.js 22 or later and npm.

```sh
./wildbound/play build
```

### Preview the companions

Use X11 and Vulkan. Most preview commands can generate local poses. The wild encounter and nursery replays use a saved trace or a disposable database to record one. They use the same voxel parts and animation code as the game.

| Command | Output |
| --- | --- |
| `./wildbound/play art` | Compare thirteen companions from the front, side, back and at work in `target/orun-evidence/orun/foundry/index.html`. |
| `./wildbound/play art bake` | Regenerate the thirteen species from their Foundry sources, then render the same views. This overwrites generated models and the channel manifest. |
| `./wildbound/play spring` | Compare the three routes to the [Veilmist spring](wildbound/Orun.md#finding-the-veilmist-spring) at `target/orun-evidence/orun/spring/index.html`. |
| `./wildbound/play firstlight` | Follow [a hatchling’s first day](wildbound/Orun.md#first-light) at `target/orun-evidence/orun/firstlight/index.html`. Set `ORUN_TEST_DATABASE` for the first run. |
| `./wildbound/play terrace` | Compare spacing, planting, shade and dew recovery on the [seed terrace](wildbound/Orun.md#the-seed-terrace) in `target/orun-evidence/orun/terrace/index.html`. |
| `./wildbound/play range` | Exercise [free-roaming wildlife](wildbound/Orun.md#free-roaming-wildlife) on three generated islands. Set `ORUN_TEST_DATABASE` for the two-connection and restart runs. |
| `./wildbound/play nell` | Follow the ring sighting, the wash bowl and [the step that waits](wildbound/Orun.md#the-step-that-waits) through twenty views in `target/orun-evidence/orun/nell`. A recorded [return branch](wildbound/Orun.md#the-return-branch) adds six more. |
| `./wildbound/play register` | Render six keeper outfits from both sides and the Pleatwing signature scene through Voxygen. |
| `./wildbound/play wing` | Replay [the wild south bell encounter](wildbound/Orun.md#the-south-bell) in `target/orun-evidence/orun/wing/index.html`. Set a disposable `ORUN_TEST_DATABASE` to record the two keepers first. |
| `./wildbound/play pollen` | Follow [Pleatwing in the herb garden](wildbound/Orun.md#pleatwing-in-the-herb-garden) at `target/orun-evidence/orun/pollen/index.html`. Uses saved observations when present. |
| `./wildbound/play channel` | Inspect [the wild clutch](wildbound/Orun.md#rescue-the-wild-clutch), [the listening head](wildbound/Orun.md#the-listening-head), [the west post](wildbound/Orun.md#the-warning) and [Spring Cut repair](wildbound/Orun.md#channel-companions-at-spring-cut) at `target/orun-evidence/orun/wash/channel.html`. Uses local room observations when available. |

<details>
<summary>Optional checks for individual systems</summary>

Pick the checks relevant to the change. Standalone comparisons leave the generated assets untouched.

```sh
python3 -B wildbound/features.py
./wildbound/play probe
./wildbound/play walk
./wildbound/play ecology
python3 -B wildbound/foundry/dewgullet.py --check
python3 -B wildbound/foundry/wedgeknuckle.py --check
python3 -B wildbound/foundry/pleatwing.py --check
python3 -B wildbound/foundry/seed_terrace.py --check
python3 -B wildbound/foundry/veilmist.py --check
python3 -B wildbound/foundry/channel.py --check
python3 wildbound/foundry/arch.py --check
python3 -B wildbound/foundry/terrace.py --check
cargo test --locked -p wildbound-client --lib
cargo test --locked -p wildbound-world --lib
createdb wildbound_test_orun
ORUN_TEST_DATABASE='host=/var/run/postgresql dbname=wildbound_test_orun' \
  cargo test --locked -p wildbound-server --lib -- orun:: rtsim::tick:: --include-ignored --nocapture
cd signin
npm ci
npm run build
createdb wildbound_test_signin
WILDBOUND_TEST_DB=wildbound_test_signin npm test
```

The district probe measures three-dimensional steps against native terrain, including the northeast pool exit in both directions. The ledger test uses a new campaign in a disposable database. It exercises competing commands, a lost reply, replay, worker restart and grace expiry without opening a game session. Run [the orchard crossing test](wildbound/Orun.md#two-players-at-the-orchard) to archive a two-peer loopback run with a lost visitor reply.

The [walking test](wildbound/Orun.md) drives a humanoid through the native character and physics systems. Open `target/orun-evidence/orun/walk.html` for a self-contained replay of the first circuit, the reverse journey after harvest, the stairs, the sluice and six crossings at Broken Arch.

</details>

### Try the workshop in rain

[Keep a freight lane dry](wildbound/Orun.md#keep-a-freight-lane-dry) by fitting a gutter while Wedgeknuckle carries boards. Run `./wildbound/play eaves` with a disposable test database and Vulkan to compare the three stages from one viewpoint. [Open a turn by the saw](wildbound/Orun.md#open-a-turn-by-the-saw) to see how a low roof can change the pickup side. Replay the loaded turn with `./wildbound/play turn`.

### Follow Dewgullet on Orun

Try [The wet boot](wildbound/Orun.md#the-wet-boot) at the copper ring one step south of spawn. Press **Interact** and dodge onto a blue tile. Hit the little wheel and an arrow points to Broken Arch. You have seven seconds to befriend the runner once it returns to the ledge. Later you can use a runner's evening drop to water the herbs through the reed screen.

Watch Dewgullet attempt the bare step at B. Fit a timber tread or [grade a trail around the step](wildbound/Orun.md#living-routes). When the water reaches A, accept the bowl and ask Dewgullet to irrigate. At the copper fitting south of the beds, install a cistern for the second night. Try the spring diversion at D to stretch the stored water. The pump-house ledges have a separate wild population. Fill the unsupported tank, watch the east door and brace the tank to bring the group back. See [Orun](wildbound/Orun.md) for controls and repeatable checks.

Press **P** in Orun to open [Field notes](wildbound/Orun.md#field-notes). Pick one of thirteen species and choose **Track this species**. Close the diary to see its bearing and distance. Follow the next clue as the worksite changes. The diary keeps personal records on this device. Pin [055 Moltbag](wildbound/Orun.md#a-false-trail) to find wild animals on all three shores. Intervene during a hunt or earn trust quietly. Once bonded, [hold V and tap 1–4](wildbound/Orun.md#companion-orders) to follow, hold, guard or recall.

South of spawn, [call a wild Pleatwing](wildbound/Orun.md#the-south-bell) from the sun cup or violet. Let its wings open before offering a hand. Send it for Honey when water is plentiful or Marsh during a shortage. Its keeper and the gardener can be different players.

You can also [befriend a wild Dewgullet](wildbound/Orun.md#call-a-ledge-runner) as a guest or on your own. At the east door, stand one pace from the wet ledge and press **Interact**. When the animal calls back, step close and press **Interact** again. Find its roost just outside. At dusk you can send it to water one row. Run `./wildbound/play wild` with a disposable `ORUN_TEST_DATABASE`, X11 and Vulkan for eight views of a two-keeper encounter in `target/orun-evidence/orun/wild/index.html`.

Run `./wildbound/play routes` with a disposable test database, X11 and Vulkan. Open `target/orun-evidence/orun/routes/index.html` to replay the bare step, a cut into the north bank and a raised trail on the south bank.

For a night shift, bring one load of soil to F or [find the spring](wildbound/Orun.md#finding-the-veilmist-spring) and tie the blind with a pod. Feed the Veilmist after dusk, then choose both parents at A. [The nursery guide](wildbound/Orun.md#night-nursery) covers food, hatching, and teaching the young carrier. At [First light](wildbound/Orun.md#first-light), a rested hatchling can irrigate one row with a single bead before learning the night route. Use `./wildbound/play nursery` with a disposable test database, X11 and Vulkan to replay this route.

Run `./wildbound/play ecology` for the interactive pulse record. With X11 and Vulkan, `./wildbound/play colony` adds four Voxygen views to that record, and `./wildbound/play dew` captures the first delivery and both nights. Both reports are under `target/orun-evidence/orun/`.

### Check product features

`wildbound/features.py` records the resolved default and publish graphs in `target/orun-evidence/features/`. It checks for the desktop and dedicated binaries, the embedded server, WorldSim and RTSim. Both graphs exclude the public server query protocol, Discord and the Wasmtime plugin runtime.

The developer build also produces `keeper_account`. Use `--features bin_img_export` for the Voxygen image exporter and `bin_cmd_doc_gen` for command documentation. Hot reload and egui require their explicit development features. The regular developer build retains F3 diagnostics. The release profile hides debug and hitbox controls.

### Verify the asset set

Run `python3 -B wildbound/assets.py` from a materialized Git LFS checkout for a file inventory. The clean installation test also needs a local disposable database, Xvfb, xauth, xdotool, ImageMagick and an X11-compatible Vulkan driver such as Mesa lavapipe.

```sh
./wildbound/play build
cargo build --locked -p wildbound-world --example world_generate_time
ORUN_TEST_DATABASE='host=/var/run/postgresql dbname=wildbound_test_orun' \
  xvfb-run -a -s '-screen 0 1280x720x24' python3 -B wildbound/assets.py --smoke
```

The test runs the menu, native map and economic history, then a fresh Orun server in a temporary directory. It records SHA-256 hashes, literal references, locale manifests, Linux file opens, chunk coverage and the menu capture under `target/orun-evidence/assets/`. An unobserved file may still be selected by equipment, weather, a locale fallback or a saved character. Keep those assets until their selectors have been checked. The test does not exercise an authenticated play session.

The [reference revision](wildbound/README.md) preserves the original asset tree and [upstream credits](docs/upstream/credits.ron). The development set retains the credited Vroom glider, ingots and wood log with noncommercial terms. Resolve these before commercial distribution. The development inventory is not a release clearance.

### Compare native relief

Run `./wildbound/play relief` for a small offline terrain study. It passes three combinations of body shape and terrain seed through WorldSim, including two related samples. Each square contains 64 × 64 native simulation cells at reduced erosion quality. The unlabeled plate at `target/orun-evidence/relief/relief.png` uses a shared elevation scale. The check compares land masks and hashes for surface, basement, drainage, climate and tree density. It also exercises cache rejection and repeat generation.

Run `cargo run --locked -p wildbound-world --example world_generate_time` for the full native reference. Orun terrain version 6 uses a seeded Ancient in the native 1,024 × 1,024 simulation grid. The seven-site district meets its first rib at the inlet. The native reference and the small offline studies remain separate. Run [the perimeter test](wildbound/Orun.md#the-orun-inlet) to compare a new campaign with its relief cache.

### Compare Orun, Iria and their hypothetical offspring

Run `./wildbound/play family` on Linux with an X11 display and Vulkan. Open `target/orun-evidence/family/index.html` to switch all three panels between Voxygen, elevation, drainage and habitats. Select a panel to enlarge it. The directory also contains the individual images, metrics, native cell CSVs and north-up 16-bit heightmaps. Decode a height sample as `(value - 32768) / 10` metres above sea level.

The studies hold the terrain, climate and ecology seeds fixed. Each uses 256 × 256 cells at 32 m, 15 erosion steps and a shared deformation field. The juvenile takes the spine and first rib from Orun and the shell, plate spacing and thermal potential from Iria. The generator applies shell stiffness to uplift after native height ranking. Joint heat influences temperature and humidity before biome selection. The study adds local folds and omits the district stamp. The live campaign retains its approved surface. The family profiles have no playable breeding or room entry point.

The offline camera draws the native LOD mesh with the simulation's colour, altitude and horizon textures. All views use the same lens, position, time of day and Voxygen postprocessing. The distant voxel effect is off. The capture does not load local chunks, characters or sites. For a CPU-only check, run `cargo test --locked -p wildbound-world --lib sim::ancient::family:: -- --nocapture`. It compares 115 ridge cross sections after erosion, tests slope and moisture, and checks all three cache round trips and cross-profile rejection.

For independently seeded offspring, `Specimen::cross` takes the spine donor, shell donor and a birth number. Replay that ordered triple to reproduce the same identity. Each offspring receives independent terrain, climate, ecology and settlement seeds. The settlement seed is reserved for later use. The juvenile study places no inherited buildings. The linked trait weights are prototype tuning values. The original matched-seed survey remains available as a control.

New watershed records freeze the child's anatomy and moisture at birth. The record binds those values to the ordered parents, four seeds, generator and drainage versions and relief checksum. Opening a study verifies the expected family and birth number before using the saved traits. Old records still require an exact match to the earlier writer. Neither path imports dam state from a parent or changes the live Orun terrain version.

Run `cargo test --locked -p wildbound-world --lib saved_child_outlives_a_parent_template_change -- --nocapture` for a controlled change to the shell donor’s rib count. It compares district (6, 8) outlets, biomes and water or cliff flags. It also regenerates and reloads all 65,536 cells of the original offspring. The same test compares spring supplies and walks opposite edges of that district between endpoints that stay dry in both versions. These paths use 32 m samples. The player movement exercise still runs on the live Orun profile.

### Trace a watershed

Run `./wildbound/play watershed 0` and open `target/orun-evidence/watershed/v1-0/index.html`. Change the number to generate a different group. Each offline page compares two independent births from Orun and Iria with an unrelated control. Trace ridges, mark prospective springs and record a guess before revealing the identities. The page can export observations as JSON. Nothing is uploaded. The stored answer is hidden in the interface only.

Each map uses the same elevation scale and 256 × 256 native simulation cells. The spring shortlist ranks humid, permeable seams with downhill flow. These sites are hypotheses. A separate integer runoff model routes one humidity-based rain pulse along the native drainage graph. A single source cell owns each crossing of a 16 × 16 chunk district boundary. Select a body and compare retention, overflow, release and normal flow at its selected gate.

The example saves each dam after the first pulse. It reopens the relief and compares the remaining pulses with uninterrupted operation. Running the same seed again checks the stored body, relief, outlet records, dam and page. To keep old studies while changing the generator or page template, choose another directory with `ORUN_WATERSHED_DIR`. This experiment does not change the playable Orun water supply or any progression saves.

### Follow a juvenile colony

Run `./wildbound/play habitat 0` and open `target/orun-evidence/habitat/v1-0/index.html`. The atlas compares siblings A and B with unrelated C. The same seed group as the blind watershed study has the same births. Finish guessing before opening this atlas. Use group 21 to include birth 42. Choose a body, switch between the whole island and the banks, then select a time to follow the numbered individuals. The basin overlay identifies each catchment by its final land cell before the sea.

* A joint follows the warped rib field. The survey picks at most one spring per eight-by-eight tile with downhill flow and a dry bank. Each withdrawal removes water before the next downstream spring. Closing a joint lets that water continue downstream. A dam can hold the remaining water across pulses.
* Each reachable parcel within ten steps supplies food and cover to one bank. Ties favour the lower spring ID. Meeting territories define a corridor by its ordered spring pair. A blocked crossing admits a detour within 21 cardinal steps, avoiding cliffs, open water and height changes over 12 m per step. This measures regional connectivity. It does not predict an individual voxel climb.
* The study chooses two connected banks on separate joints that can each feed and shelter six. When no pair qualifies, the page shows the survey alone. A dry home bank triggers a move after nine active beats. The opposite bank needs eighteen beats of shortage for a return. The example closes the destination at beat 12, reloads the pending group and compares each interval with single-beat RTSim updates through beat 102.

Each body directory holds `body.json`, `relief.bin`, integer survey inputs in `habitat.bin` and a separate `passage.json` checkpoint. Repeating the command verifies them before refreshing the page. Set `ORUN_HABITAT_DIR` for a separate series. No campaign workers, injuries, structures or inventory pass to the offspring. These are offline population experiments. The seven live sites and saves are unchanged.

### Dig through Spring Cut

Follow the tapping paw on Nell’s wet rubbing or go straight to the bronze bell on the southwest post. Press **H** to hear the practice echo. The host can fit a [listening head](wildbound/Orun.md#the-listening-head) with one fill or copy the rescued family's marks for free. Everyone can then sound the wall with **H** to see how a cut would change the load. The lower socket takes one timber.

At D, face the ochre rock west of the sluice and press Interact on individual blocks. Sneak to backfill. The [gallery notes](wildbound/Orun.md#spring-cut-gallery) describe the two levels, the wash pocket and the native walking test. Run `./wildbound/play gallery` for a Voxygen before-and-after comparison.

Keep to the centre aisle for a safe crossing. The ring on the north wall marks [Orun’s living seam](wildbound/Orun.md#living-seam-at-spring-cut). Cutting it exposes the joint. Restore the spring, brush off deposits and support the roof to let it relax. Run `./wildbound/play wash` with the disposable test database and a Vulkan display to compare the live and restarted room.

Circle west to hear [the warning](wildbound/Orun.md#the-warning). Aim at the brass cups beside the wild Wedgeknuckle. Press **Interact** three times a second apart. Leave the fourth beat silent. Once Orun answers, **Interact** fits a roof support and **Sneak + Interact** carves a bypass. You can repeat the rhythm to change the fitting.

Check the [two wild eggs](wildbound/Orun.md#rescue-the-wild-clutch) below the cups. Even a visitor can carry them up the north stair. As host you can spend one timber on a flume or guide a small spill away with the glazed groove. Save the clutch and the young show everyone where to open the east sill without hurting Orun.

At the exposed lip, use **Sneak + Interact** to call [the three Spring Cut helpers](wildbound/Orun.md#channel-companions-at-spring-cut). Rillcomb rakes loose silt into a ridge. Claypalm uses it to seal a leak with spring or carried water. Spoutail can redirect a second leaking unit. Aim at the ridge itself to shovel it out of the way.

### Build away from the repair sites

As the host, press **Z** to take out the chalk. Aim at the ground and left-click to dig, right-click to cycle tools, or middle-click to sample a material. The chalk marks the working face and shows the shared supply. Press **Z** again to put it away. See [free construction](wildbound/Orun.md#free-construction) for a short route, controls and a restart test.

With the chalk out, the host can press **E** on open ground in dig mode to call Wedgeknuckle. Switch to footing and press **E** at the destination to send it with two loads of soil. Left-click still builds by hand. The host can share a small work site with one invited visitor. See [Building together](wildbound/Orun.md#building-together) for permissions, cancellation and the two-client replay.

Run [the construction recovery test](wildbound/Orun.md#construction-recovery) with `./wildbound/play recovery` and a disposable test database. It compares repeated deliveries and cancellations with an uninterrupted run of the same order.

Cycle past deck to build the [portable cistern](wildbound/Orun.md#portable-cistern). Raise the outlet by one metre to irrigate the upper row and place a footing beneath the inlet to keep all four units. Run `./wildbound/play tank` with a disposable test database and Vulkan to compare both elevations, the brace and a disconnected outlet.

### Two departures from Orun

At the brass rail, **Sneak + Interact** calls a crew for [Mordane](wildbound/Orun.md#the-mordane-whistle). Follow the copper rails into Whisperstone Caves. Mine a heatproof collar or let the vein cool and learn the third beat. Bring either discovery to Spring Cut. Both destinations are available on your first trip.

For a different repair route, pack a specimen pot. Open the west vent on beat three and **Interact** again on a later third beat to invite **Tempertoe**. Back at D, have Rillcomb rake a clay ridge. Aim at the ridge and use **Sneak + Interact** to fire a pump seal. Order a repair at A and Wedgeknuckle will use the seal, saving a pod for the night shift.

### Sail to Pelagos

Bring one shared soil to the brass rail just south of Pump House at east 110, south 405. Put the chalk away and use **Interact** to call the crew. Each keeper can confirm a specimen pot or bring their idle Dewgullet. On a listed world, any resident can start or join a crew. The captain can depart after the first minute. A second crew can head to Mordane with **Sneak + Interact** while neighbours keep building at home. Follow the orange and yellow lamps to rescue the nursery and bring a reed screen back to the fixed cistern.

Find [Saltspoon](wildbound/Orun.md#saltspoon-and-the-cold-inlet) by the reeds while the sluice runs. Give the nursery more time or study the jaw and take a cutting home to learn how to skim the inlet at A.

See [the crossing guide](wildbound/Orun.md#first-voyage-to-pelagos) for the guest locker, timed sluice, fallback boat and recovery tests. Use `./wildbound/play voyage` for the automated round trip and `./wildbound/play delta` for the native terrain views.

### Room compatibility

Build both ends for room protocol 96. [Survey separate public workshops](signin/README.md#public-workshop) along the river. [Open a three-town river route](wildbound/Orun.md#open-a-three-town-river-route) from resident-built timber plots. [Follow a loaded animal](wildbound/Orun.md#follow-a-loaded-animal) across the district. [Fit the delivery at Broken Arch](wildbound/Orun.md#replace-the-farm-boards-at-broken-arch) and sell the farm another pair. [Finish a stalled wheel cut by hand](wildbound/Orun.md#finish-a-stalled-cut-by-hand) or send a carrier upstream. [Pay a neighbour to finish a public roof](wildbound/Orun.md#pay-for-cord-at-a-public-flag) with a log from your holding. [Catch rain from a roof](wildbound/Orun.md#catch-rain-from-a-roof) to supply the beds and workshop. On Pelagos, [send your Dewgullet across the delta](wildbound/Orun.md#send-dewgullet-across-the-delta) and keep water flowing until the cutting is safe. If the river wheel stalls, [sell boards to the farm or dispatch its Wedgeknuckle](wildbound/Orun.md#send-a-pack-animal-upstream). All three saws show the price. Water watch tracks the shipment. On a listed world, use **O** to [barter face to face](wildbound/Orun.md#barter-face-to-face) in the Social panel. Residents can [copy a bridge](wildbound/Orun.md#build-a-neighbours-bridge), change its supports and authorise a neighbour to install parts from a separate supply. On a listed world, [survey a home parcel](wildbound/Orun.md#survey-a-home-parcel) with Dig and **Sneak + Roll** on bare ground. Grow timber, [edit each plot independently](wildbound/Orun.md#independent-parcel-terrain), build from local stock and invite residents to help. [Queue cuts at a private workshop](wildbound/Orun.md#run-a-parcel-workshop), carry logs to a neighbour, let one donor take a shift and [request timber from another holding](wildbound/Orun.md#request-timber-from-another-holding). Use **Sneak + Secondary** on a pinned frame to [draw boards and cord from yard racks](wildbound/Orun.md#supply-a-drawing-from-workshop-racks). [Draft a joiner’s shed](wildbound/Orun.md#draft-a-joiners-shed) with **Shift + Z**, then **Shift + E**. Compare timber and masonry, reuse an existing bench and see what to gather. [Power a saw from the raised cistern](wildbound/Orun.md#power-one-cut-from-a-raised-cistern) and save the next measure for irrigation. [Build a reed loft](wildbound/Orun.md#build-a-reed-loft) to dry two cords in a crosswind. Close the shutters with **Sneak + Primary** to work through rain at half speed. [Check the cistern footprint](wildbound/Orun.md#check-a-cistern-against-a-workshop) before blocking a vent or a feed lane. [Order a batch or keep four pieces ready](wildbound/Orun.md#workshop-orders) at a workbench or kiln. Rush one pair or save supplies for hand work. [Refit a loaded column without removing its beam](wildbound/Orun.md#replace-a-part-in-place). [Inspect a load and shore it before dismantling](wildbound/Orun.md#shore-a-beam-or-take-it-down). [Check the bypass before closing a valve](wildbound/Orun.md#keep-one-row-watered-during-repairs). [Share a drawing](wildbound/Orun.md#shared-workshop-drawing), [adjust a timber span to the banks](wildbound/Orun.md#fit-a-span-to-the-banks) and [have Wedgeknuckle build it with you](wildbound/Orun.md#build-a-walkway-together). [Trim a copy for high water on Pelagos](wildbound/Orun.md#take-a-workshop-span-to-pelagos) and bring its materials home. [Send Wedgeknuckle to bring the output back](wildbound/Orun.md#haul-to-the-flag) or [put two boards straight into a beam](wildbound/Orun.md#extend-a-timber-span). Follow [The missing shift](wildbound/Orun.md#the-missing-shift) from Reed Pool to Mist Saddle and shade the lamp at the Night Garden. A Veilmist Dewgullet can grow a food pod before you breed the first night carrier. Any two residents can split the tracking.

The [broken ring and pump bowl](wildbound/Orun.md#a-second-heartbeat) share a survey plate. Listen for the sixth teaspoon north of the rinse bench. Stop the wheel and follow the spoon for one beat to work the valve. A warm return leaves a line in the bowl and a double strike from the ferry rail. Complete three observations in any order to see the coast answer the pump. Open **Field notes** with **P** and choose **Compass** to compare the moving coastline. Fit a sighting vane after a ring reading and a warm pulse or after returning by ferry. Pin the bearing for directions to the next worksite and back to the pier. The voyage log follows [Shellscript across the flooded span](wildbound/Orun.md#follow-shellscript) and records the shared east pull. The pump pulse includes [Water watch](wildbound/Orun.md#water-watch), and the new garden actions move water between beads, the fixed cistern and dry rows. Hosted operators should apply the updated `signin/schema.sql` before starting the new rooms so the registry accepts ledge runners and Pleatwing couriers. The chart uses separate landing packages and the existing version 6 home terrain. The carrier readout shows which part of irrigation is waiting, the remaining time on a cycle and how to recover. On a listed world, residents can [clear deposits at Spring Cut](wildbound/Orun.md#spring-cut-and-three-settlements) and [restore the living joint](wildbound/Orun.md#restore-the-living-joint) that drives the settlement wheel. Clients verify the cistern footprint, water level and cleared cells alongside the existing construction and route checks. Residents can move [logs and bundled boards between saws and native bags](wildbound/Orun.md#settlement-saws) and barter it at a different town. Group invitations, equipment, crafting, NPC conversations and the campaign ledger remain available. The server CLI accepts a permanent player UUID for admin changes.

The world profile is chosen before generation. Orun retains the native site index, routes and resource inputs. It skips the economic history that creates orders and deliveries, and loads ordinary NPC equipment without a trader stock generator. Existing background actors and their routes remain in RTSim. The native reference example checks that its own economic simulation still advances.

The resource pass checks the nearest site at each end of a row and subdivides only where ownership changes. Run `cargo test --locked -p wildbound-world --lib civ::resources:: -- --nocapture` to compare the owner, squared distance and iteration order of every chunk against a full scan. The test also covers ties, coincident sites and very narrow maps.

### Replay a busy settlement

With a disposable `ORUN_TEST_DATABASE`, run `./wildbound/play replay` to compare full and distance-based simulation through a flood and a cold restart. The [four-keeper trial](wildbound/Orun.md#four-keeper-replay) checks the ledger and records timings.

Run [`./wildbound/play saw`](wildbound/Orun.md#settlement-saws) with the disposable database to exercise two town stores, a personal locker, competing cuts and a metered wheel. [Pair a coppice and bench with chalk](wildbound/Orun.md#survey-a-timber-plot) in a public timber workshop to harvest directly into the settlement store or a personal locker. Operators can also [register a built saw](signin/README.md#settlement-saws).

Run [`./wildbound/play crowd`](wildbound/Orun.md#concurrent-workshop-edits) with the same database to race 32, 64 and 128 native TCP clients after admission. The test reports retries and time to convergence. A [pinned official worker](signin/README.md#home-worker) now starts and keeps simulating a listed world at zero residents. The default connection limit for a listed world is 32.

Use [`./wildbound/play away`](wildbound/Orun.md#while-the-room-is-empty) with the same database to check production through grace, an eight-hour allowance, absolute incubation deadlines and interrupted wakes.

Run [`./wildbound/play jobs`](wildbound/Orun.md#repair-the-return-pump) to exercise a tipped tank, an idle or busy builder, emergency feeding, hand watering and a stalled order across suspension.

### Measure Orun startup

```sh
ORUN_TEST_DATABASE='host=/var/run/postgresql dbname=wildbound_test_orun' \
  ./wildbound/play startup
```

The developer sampler runs five pairs of processes per mode. Each pair creates an isolated campaign and native save, then opens them again. The PostgreSQL schema and operating system caches stay warm. The JSON in `target/orun-evidence/startup/` records individual samples and the median and range in microseconds. Each run must stream the same 81 district chunks and 40 surrounding Ancient chunks at the Pump House with view distance five. It records the verified exterior coordinates and fails on any generic fallback, missing key or duplicate exterior request. The embedded fixture starts inside the Rust test harness and the dedicated sample uses the server CLI. Neither signs in a player.

For a desktop run, set `WILDBOUND_STARTUP_TRACE=1` on the game and server and retain stderr lines beginning with `wildbound-startup `. Use one launch per process. Elapsed times start at main entry. Phase durations can overlap. JoyID includes the browser wait and HTTPS requests. World generation includes relief, drainage, climate, civilisation and spot placement. The six `civ_*` phases break down civilisation time. The sampler requires an explicit `economy_disabled` event and fails if the native economy runs. Map export and RTSim are separate. The sampler requires a fresh relief file on each first launch and a verified read on each reopen. The relief_io_us field measures verification and publication on creation, or read, verification and decoding on reopen. The PostgreSQL ledger and local database maintenance have separate timers. A live session also emits `character_list` and `character_restore` for the loader's database reads. The server-only sampler does not include character selection. The first control frame requires an unpaused character, captured controls and a resident mesh at the player's position. It measures frame submission, before display scanout. Discard incomplete runs and record aborted attempts separately.

## Try the water journal

From the title screen choose **Water practice**, press **F6**, or use the controller’s north face button. Draw water, cross Broken Arch and water the two herb beds. Try the same trip with the step repaired. The journal uses three sample vials in a temporary inventory. Closing the book discards the exercise. It opens no world and uses no account or campaign supplies.

Use the arrow keys or D-pad to select, Enter, Space or the south button to activate, and Esc or the east button to close. Button motion can be switched off on the left page. See the [journal checks](wildbound/Orun.md#water-journal) for controls and assets.

## Sign in and play

Build the desktop with `cargo build --locked -p wildbound-voxygen --bin wildbound` and run `./wildbound/play official`. Select **Sign in with JoyID**, complete the browser prompt and choose an official server. The issuer returns only the worlds it publishes. Joining registers the player as a resident and waits for the shared worker to become ready. An empty list means the operator has yet to [publish a server](signin/README.md#official-worlds) or has taken it out of service.

The development launcher `./wildbound/play` uses [Wildbound on JoyID testnet](https://wildbound.utxoplay.io/) by default. Start sign-in from the desktop so the browser can return to your game. Every player, including a solo player and every visitor, signs in with JoyID. Ordinary play requires no deposit, balance, channel or payment. UTXOPlay can launch the game but cannot identify a player. No Morph service is contacted during admission.

For direct binary launches, export `WILDBOUND_SIGNIN_ORIGIN=https://wildbound.utxoplay.io`. For a [self-hosted issuer](signin/README.md), set this variable to the same trusted HTTPS origin on the service, the game server and every client. You can skip naming at sign-in and set your public name once in Settings → Networking. The optional name never grants access. The desktop keeps a session in memory. Use a separate PostgreSQL database for Orun, with local socket access. Keep any database credentials outside the checkout.

Run [`./wildbound/play spore`](wildbound/spore/README.md) for two offline Spore v3 and RNA handovers. A Dewgullet keeps uphill irrigation and a Keeper character keeps bridge building. The replay checks both signatures and derives the paired exit without submitting a transaction. Run [`./wildbound/play spore-chain`](wildbound/spore/README.md#ckb-development-chain) for real minting, custody, progression, dispute recovery and one atomic wallet sale on a disposable CKB network. Use [`./wildbound/play spore-registry`](wildbound/spore/README.md#two-home-registry-exercise) to start with an Orun hatch and test both keepers in their own homes.

Run [`./wildbound/play spore-growth`](wildbound/spore/README.md#paid-growth-channel) to settle a paid handover and a learned skill in one Morph channel on an isolated development chain. Either participant can recover the signed history offline. The settled skill can also be reconstructed from the funding record and settlement witnesses. Run [`./wildbound/play spore-growth-registry --dispute`](wildbound/spore/README.md#paid-handover-between-two-homes) to list a newly hatched Dewgullet on a private Freeport order book, race two buyers for a reservation and challenge a stale claim while the registry is offline. Use [the portable receipt](wildbound/spore/README.md#freeport-order-and-receipt) to verify the signed trade without the database. Watch the buyer put the animal to work with `./wildbound/play spore-growth-film`.

Use [the JoyID lock exercise](wildbound/spore/README.md#joyid-cell-locks) with `./wildbound/play spore-growth-registry --joyid --dispute`. It spends locally issued cells under the pinned testnet program using public P-256 fixture keys. The operator verifies individual signing groups and keeps game approvals separate from spending.

For the isolated [field station development channel](wildbound/station/README.md), use `./wildbound/play station`. This runs two local Morph Hubs, a wallet simulation, participant signers and a fresh CKB devnet. It compares local invoice records with recoverable channel updates and actual exit payouts. It grants no paid jobs and requires no gameplay save. The separate `./wildbound/play orders` and `./wildbound/play station-orders` exercises use a disposable PostgreSQL schema for reservation races and native births.

New players arrive at the [Freeport register](wildbound/Orun.md#freeport-register). Choose a name, an origin and one keepsake. The choice pins a lead in Nell's book. All six introductions stay open. Character registration is included in ordinary play.

### Orun solo

This and the local host and visitor commands below are development harnesses. Build them with `./wildbound/play build`. Use a separate test issuer and database with no official worlds. The launchers opt into the development UI explicitly.

Create the gameplay database once and point the desktop at it. The example uses the local PostgreSQL socket.

```sh
createdb wildbound_orun
export ORUN_DATABASE='host=/var/run/postgresql dbname=wildbound_orun'
./wildbound/play solo
```

Choose **Orun · Solo** and **Continue with JoyID**. Complete sign-in in the browser. The embedded server starts at the pump with one private campaign per permanent player ID. Only the in-process client can join. The solo launcher ignores dedicated host, guest and campaign settings. Run the solo launcher with the same database and user directory to resume.

Keep both the local user directory and the Orun database when resuming. The local `orun/<campaign>/` directory contains the characters and simulation data. PostgreSQL holds shared terrain edits, stock, water and command receipts. A second device can recover the account through JoyID. Local character files do not sync between machines.

Wildbound opens Orun saves only. Earlier custom worlds stay in their original directories. Use a compatible earlier build with a copy of the save to revisit one.

### Wake a hosted home

The private membership exercises below use an isolated development issuer. Publishing an official world on an issuer and network disables its private home controls.

An operator can run a [home worker](signin/README.md#home-worker) alongside the JoyID service. Use the same HTTPS issuer on the desktop. The account command uses browser sign-in and prints the permanent player ID. The home command creates or retrieves your home and shows its roster. Supply permanent IDs when assigning the other three seats.

```sh
./wildbound/play account
./wildbound/play home
export ORUN_CAMPAIGN='<campaign returned by home>'
./wildbound/play home resident "$ORUN_CAMPAIGN" '<player UUID>'
./wildbound/play home visitor "$ORUN_CAMPAIGN" '<player UUID>'
./wildbound/play home wake "$ORUN_CAMPAIGN"
```

An administrator or resident can wake the home. Concurrent requests share one instance. Repeating the wake command reports the current phase. When the worker is ready, use Multiplayer and Continue with JoyID at the worker’s address. For a worker on this machine, run `./wildbound/play host` with the selected campaign. A visitor needs an active room. Only the administrator may assign seats or remove one with `./wildbound/play home remove "$ORUN_CAMPAIGN" '<player UUID>'`. Changes apply to live sessions, including the loss of access after removal. See the [lifecycle tests](wildbound/Orun.md#hosted-home-recovery).

### Move a companion between hosted homes

Use the desktop command with the same JoyID account that bonded with the animal. List companions to get the `asset` and `generation`. Pass the returned `next` UUID after `stable` to see another page. Each transfer gets a ticket. For retries you can supply your own UUID as the last argument and reuse the exact request.

```sh
./wildbound/play home stable
./wildbound/play home move '<asset>' '<generation>' '<destination campaign>'
./wildbound/play home move '<asset>' '<generation>' stable
./wildbound/play home cancel '<ticket>'
```

Choose a destination **or** deposit in the stable. Run `home stable` again to see the latest outcome and current generation. You may recall your animal after losing your seat at the source. The receiving home needs a free slot and must still admit you. A Veilmist needs shade. A Pleatwing needs an idle south bell with no resident courier. Incubation reserves both parents and the egg. The construction worker stays with its worksite. Local campaigns have separate inventories.

A queued cancellation leaves the animal at home. Cancelling in transit deposits it in the stable. A completed journey stays delivered. Training and parentage travel with the animal. Start its next job at the destination. [See recovery and ownership checks](wildbound/Orun.md#hosted-home-recovery).

### Host a local game

For a dedicated room, use `./wildbound/play account` to retrieve your permanent player ID. Use a fresh campaign name and an Orun database as above.

```sh
export ORUN_CAMPAIGN=gallery06
export ORUN_HOST_ID='<permanent player UUID>'
unset ORUN_GUEST_IDS
./wildbound/play server
```

Use `./wildbound/play host` and `./wildbound/play visitor` in separate terminals with the same campaign name. These commands select separate settings directories. Neither command confers permissions. Join the host first. Choose **Multiplayer** and **Continue with JoyID**. The server consumes a fresh ticket before it loads a character. Sign-in is unavailable when the issuer is unavailable.

In the local room, open **Settings → Networking → Invite a visitor** as the host. Search for the visitor’s full public account name. Check the returned spelling and eight-digit ID against the visitor’s Networking screen, then choose **Allow to join**. This reserves access without sending an external message. The visitor can now join through JoyID. The server accepts up to three visitors. Access granted here lasts through a short host reconnect and ends when the room suspends or the server stops.

To include an unnamed player or preconfigure access across restarts, set `ORUN_GUEST_IDS` to a comma-separated list of permanent player IDs before starting the server. These players count toward the same three slots.

### Play on Orun

The exploration prototype extends 160 m beyond the west and south sides of the district. Follow the rising land northeast for the longer excursion. The protected inlet covers 4.19 km² including water. New worlds publish [East Ribs](wildbound/Orun.md#east-ribs) on the same grid, covering 67.11 km² including water. Run `./wildbound/play frontier` to exercise the expansion and nine coast studies. The original seven sites and their save coordinates stay fixed. Run `./wildbound/play inlet` for a [map and coverage check](wildbound/Orun.md#the-orun-inlet). The public exploration milestone still requires live streaming, route, habitat and save checks.

Follow the path north from the pump. At the orchard crossing, use Interact (default E) to fell the tree. The shared timber display is separate from the native bag. Either player can harvest the tree.

Follow the path northeast to Broken Arch. On the east side of the arch, look for wet tracks and three copper sockets. Stand clear of the step. On a listed world, any resident can use Interact to spend one common log or [dispatch a pair of town boards](wildbound/Orun.md#broken-arch) from a nearby saw. Use Sneak + Interact beside a clear step to return the materials to their source. Nell shows the first builder and the current repair separately.

**Hand-water the upper beds.** Stand on the north bank of Reed Pool and use Interact near the water. The host carries the room's jug. Return through Broken Arch and the orchard to the two raised beds just east of the pump house. Use Interact facing the central clay lip to water the herbs. Each unit darkens one row and opens its flowers. Both players see the changes.

A full jug holds two units. An uphill crossing of the bare step spills one. Fit the tread first or go around its north end to finish in a single trip. After a spill, pour what remains and return to the pool for the last unit. The shallows share three units with the jug, spills and the two rows. Once you bond with Dewgullet, the rows dry between rounds and release that water. Visit the [flowers north of the nursery](wildbound/Orun.md#pleatwing-in-the-herb-garden) to turn one wet row into seed for the next two harvests. Follow [Thimbleroot](wildbound/Orun.md#the-seed-terrace) west from (115, 394) to plant a denser crop, or leave space for the loaded carrier.

Continue past the pool to the split ridge at Spring Cut. Use Interact by the copper board two metres east of the ridge centre. The board turns teal when the lower beds receive water. The old cut drains, opening a shorter walk back to the arch. Activate it again to reverse the diversion.

Use a fresh database, campaign and local data directory for this pre-release build. Client, server and issuer must use the current schema and room protocol 96. The official character writer stores native bags in PostgreSQL. There is no import of old saves, SQLite characters or pending commands. Keep any previous data separate. A current world can restart and move between writers without resetting its players or orders.

If the host disconnects, visitors see the remaining time in the 90-second grace period. Manual watering, harvests, repairs, gate changes and invitations pause. Assigned irrigation continues through grace and up to eight hours after suspension. A database interruption also pauses changes. The server reconnects and checks the committed terrain and shared stock before accepting input. A server restart cannot extend the original grace deadline.

Keep the same player directory when reconnecting. The client saves an outstanding action before sending it. If the reply is lost it checks the same command ID automatically after the new JoyID ticket and room state arrive. A confirmed harvest shows the original credit once. Repeating Interact while waiting cannot replace that action.

The [Orun terrain checks](wildbound/Orun.md) use the same water and clearance rules. The server refuses to load a mismatched package and leaves older saves intact. Use normal server shutdown to save the room. Set `ORUN_TRACE=1` and `RUST_LOG=warn,wildbound_server=info` on the test server for timing and position traces. On both clients use `ORUN_TRACE=1` and `RUST_LOG=warn,wildbound_client=info` to record [local orchard verification](wildbound/Orun.md#terrain-recovery). Keep traces, keys and local saves outside Git.

## Source and attribution

Wildbound modifies the [pinned Veloren source](https://github.com/veloren/veloren/commit/ce3c52083a26a566dd252e30536ed70b21930aee) under [GPL-3.0-or-later](LICENSE). See the [upstream README](docs/upstream/README.md), [change history](docs/upstream/CHANGELOG.md), [asset credits](assets/credits.ron) and [third-party notices](vendor/README.md). Cargo uses local copies of the retained Git dependencies and locked registry packages.

This branch contains development source. The browser test checks the destination and stops before loading JoyID. Device approval, third-party redistribution review and binary release remain unverified.
