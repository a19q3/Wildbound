# Orun terrain checks

Run `./wildbound/play probe` from the checkout. The probe reads native terrain chunks in both request orders and prints the seed and SHA-256 terrain digest. It verifies the seven-site return route for two and three blocks of clearance in each stair and water state. The orchard detour and direct crossing have separate lengths.

The spring outlet at D has a head of 42 metres. Its lined channel descends to the lower herb beds at 24 metres. The pool at C reaches 21 metres and requires a lift. Opening the branch diverts one third of integer spring inflow, rounded down. The natural wash retains the remainder. Surplus after crop demand is spill. This fraction is a tuning value for the prototype. The service cut drains in the open state and fills in the closed state. Only the low planting rows change colour.

A publication check samples the inside of each channel cell and the faces on either side of it. At a drop the upper and lower water cells must touch. The gauge reports the number of wet voxels, which measures covered volume separately from discharge per round. The probe compares an in-place switch in each direction with regeneration from the same overlay.

## Interactive report

A successful run writes `target/orun-evidence/orun/terrain.html`. Open it locally to compare stairs, spring diversion and two clearance profiles. Set `ORUN_REPORT_PATH` to save another run separately. The map shows two-metre relief samples, the exact search paths at one-block resolution and the first solid voxel hit by each camera ray. Route lengths are checked against the recorded steps. The diverter and the report use the same prototype rate function. Each open round splits nine units into six for wash, two for crops and one for spill. Gate changes update rates only. Elapsed crop growth is a separate milestone.

## Controller replay

Run `./wildbound/play walk` for a fresh pair of physics tests followed by the terrain probe. Open `target/orun-evidence/orun/walk.html` offline. The three runs share the same seed. Select a run and click a leg to seek. The elevation chart follows the character's feet. Pale yellow shows the recording across all gate states. Orange marks the current leg. The other two tabs return to independent clearance and sightline inspection.

The fixture uses the server's 30 Hz cadence, a human with height scale 128 and Voxygen's default 0.35 walking input. A steering controller follows the computed waypoints through the native character and terrain collision systems. Only the initial spawn sets position. There is no jumping, forced movement, login or connection. Intermediate sites must be reached within half a metre without braking. Timing uses simulation ticks and excludes the initial attempt to walk into the tree, the return to the start and the pause between circuits.

The first circuit leaves the orchard intact and both shortcuts shut. The reverse circuit removes the tree through the normal block update queue. The separate shortcut fixture starts with open stairs, changes the stop board at D, walks the drained cut in both directions, then refloods it and returns via C. These local edits exercise collision. Permission and save recovery are covered by separate server tests.

The files under `target/orun-evidence/orun/walk/` contain command inputs and positions for each tick, including setup. Each sample stores east, south and height in millimetres followed by the east and north controller axes in millionths. Each leg has an inclusive start index and exclusive end index. The route distance is measured along the voxel path. Actual motion can round corners. Only traces with a matching seed and package are embedded.

Run `python3 wildbound/test_walk.py` on Linux after `./wildbound/play walk` to verify that malformed or mismatched tracks leave the previous report intact. The test mutates only temporary copies.

## Reading failures

The probe reports world-space voxel coordinates. For horizontal coordinates use east = x − 1024 and south = 1535 − y. Height above the shore is z − 140. The view samples use an eye height of 1.5 blocks. The ring is viewed six metres east of the spawn to clear the orchard crown. A visible sample must hit the intended surface first. The garden sample is hidden from the pump, pool and near side of the bend.

Four controlled changes must fail in every configuration. A wall cuts the B–C fallback, a raised bed reverses a level channel reach, timber blocks the arch view, and the night carrier loses its intake. The probe restores the original blocks and reruns the affected checks. Voxygen playtests with JoyID are still needed to review landmark recognition, dusk visibility and two-player recovery.
