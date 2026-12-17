# Orun terrain checks

Run `./wildbound/play probe` from the checkout. The probe reads native terrain chunks in both request orders and prints the seed and SHA-256 terrain digest. It verifies the seven-site return route for two and three blocks of clearance in each stair and water state. The orchard detour and direct crossing have separate lengths.

The spring outlet at D has a head of 42 metres. Its lined channel descends to the lower herb beds at 24 metres. The pool at C reaches 21 metres and requires a lift. Opening the branch diverts one third of integer spring inflow, rounded down. The natural wash retains the remainder. Surplus after crop demand is spill. This fraction is a tuning value for the prototype. The service cut drains in the open state and fills in the closed state. Only the low planting rows change colour.

A publication check samples the inside of each channel cell and the faces on either side of it. At a drop the upper and lower water cells must touch. The gauge reports the number of wet voxels, which measures covered volume separately from discharge per round. The probe compares an in-place switch in each direction with regeneration from the same overlay.

## Interactive report

A successful run writes `target/orun-evidence/orun/terrain.html`. Open it locally to compare stairs, spring diversion and two clearance profiles. Set `ORUN_REPORT_PATH` to save another run separately. The map shows two-metre relief samples, the exact search paths at one-block resolution and the first solid voxel hit by each camera ray. Route lengths are checked against the recorded steps. The diverter and the report use the same prototype rate function. Each open round splits nine units into six for wash, two for crops and one for spill. Gate changes update rates only. Elapsed crop growth is a separate milestone.

## Reading failures

The probe reports world-space voxel coordinates. For horizontal coordinates use east = x − 1024 and south = 1535 − y. Height above the shore is z − 140. The view samples use an eye height of 1.5 blocks. The ring is viewed six metres east of the spawn to clear the orchard crown. A visible sample must hit the intended surface first. The garden sample is hidden from the pump, pool and near side of the bend.

Four controlled changes must fail in every configuration. A wall cuts the B–C fallback, a raised bed reverses a level channel reach, timber blocks the arch view, and the night carrier loses its intake. The probe restores the original blocks and reruns the affected checks. Geometry checks leave the native walking, landmark recognition and dusk review to the playtest.
