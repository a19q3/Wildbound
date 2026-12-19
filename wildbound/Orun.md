# Orun terrain checks

Run `./wildbound/play probe` from the checkout. The probe reads native terrain chunks in both request orders and prints the seed and SHA-256 terrain digest. It verifies the seven-site return route for two and three blocks of clearance in each stair and water state. The orchard detour and direct crossing have separate lengths.

The spring outlet at D has a head of 42 metres. Its lined channel descends to the lower herb beds at 24 metres. The pool at C reaches 21 metres and requires a lift. Opening the branch diverts one third of integer spring inflow, rounded down. The natural wash retains the remainder. Surplus after crop demand is spill. This fraction is a tuning value for the prototype. The service cut drains in the open state and fills in the closed state. Only the low planting rows change colour.

A publication check samples the inside of each channel cell and the faces on either side of it. At a drop the upper and lower water cells must touch. The gauge reports the number of wet voxels, which measures covered volume separately from discharge per round. The probe compares an in-place switch in each direction with regeneration from the same overlay.

## Freeport register

After JoyID sign-in, an empty roster opens at the harbour desk. Existing characters stay on the roster. Choose **Freeport Register** to add another keeper. Accept the suggested face and name or adjust them. Drag the view to rotate the mirror. **Back view in daylight** shows the coat at walking distance.

The six origins share the human rig, movement rules, equipment stats and economic rights. Pick a coat and a keepsake independently. The clerk suggests Orun and a field book. The first lead is a bearing on Nell's slip. Press **P** and choose **Change first lead** to cycle through all six or return to Nell's suggestions. Each keeper remembers a separate pin. A change of pin leaves the issued equipment alone.

| Keepsake | Where to look |
| --- | --- |
| Copper hammer | Look at the high lip at Broken Arch. The slip remembers the visit when you walk back for wood. |
| Field book | Follow the marks on the pump apron and try [the wet boot](#the-wet-boot). |
| Salted compass | Sight the moving coast from the [survey ring](#a-second-heartbeat). Only the host can take the reading. |
| Worn whistle | Approach the nearest [runner that can answer](#call-a-ledge-runner) on the wet bank. |
| Guard's blade | Walk with the water carrier and watch where it spills. |
| Loose seeds | Visit the [south bell](#the-south-bell) when a wild pollinator is present. |

The hammer and short sword start in hand. The other four keepsakes go in a pocket. The whistle, field book, compass and seed packet serve as mementos. Their leads use the same existing interactions available to any keeper. The blade points to the carrier and its unsafe climb. There is no separate escort combat mission. A live jet, invitation, full jug or bowl experiment can take precedence over the initial lead.

Choose **Sign register**. The server writes the character, inventory and receipt in a single transaction. On confirmation a Pleatwing crosses the page. Its violet tracks reappear on Nell's filter brush entry. Enter the world to start by the copper ring. You can leave the desk while the witness is still moving.

The character name is separate from the optional JoyID account handle. The register performs no payment, mint or custody operation. The official PostgreSQL register scopes a receipt to a world, player and request. A second submission of the same application returns the original keeper while a conflicting request fails. Deleting a keeper retires its receipt. Only the first keeper for a player in that store gets cheese and a minor potion. A cosmetic edit preserves the registered origin, body type, height and inventory.

The desktop keeps an unanswered application next to the private campaign journal as `.keeper.pending`. After reconnect, it selects an already committed keeper from the roster or offers the pending form again. This local retry aid cannot restore a missing character database. Back up the PostgreSQL register with the town ledger. The local development harness uses its own SQLite character store.

Run `./wildbound/play register` to check the Foundry assets and draw six front and rear views plus two signature frames under `target/orun-evidence/orun/register`. These are offline Voxygen renders of the live desk and model code. They omit the menu overlay and login.

## Barter face to face

On a listed world, stand within four metres of another resident on the same coast with a clear line between you. Open **Social** (**O** by default), select their name, then press **Barter**. The other player opens Social and joins within 30 seconds. Being in the same group is optional. Closing the window leaves the offer open. Reopen it with the same key or press **Cancel** to end the meeting.

Use **<** and **>** to browse eligible bag slots. Pick a quantity with the minus and plus buttons or **Full stack**, then press **Offer**. Each side offers one slot. Check the two rows above the picker, including remaining durability for gear. Only the published rows count. Both residents must confirm the same revision within two minutes of joining. Editing either offer clears both confirmations. The second confirmation exchanges the items.

This uses ordinary inventory ingredients, consumables and equipment. Unequip a tool before offering it. Containers, quest items, recipes and debug gear are excluded. Timber reserved at the saw, plot rights, creatures, character ownership and CKB never enter the bag exchange. At a [settlement saw](#settlement-saws), pack an unreserved private log to trade it, or unload an ordinary wood log from a bag.

The server rechecks identity, coast, range, line of sight, item kind, components, quantity and wear. Leaving, disconnecting, changing an offered stack or running out of space ends the attempt without exchanging goods. Nothing sits in escrow. The server stages both bags and queues both character snapshots in one PostgreSQL transaction on official worlds or one SQLite transaction on local worlds before publishing the live swap. Only a successful database commit releases the completion notice. A crash before commit can roll the pair back. Pending invitations and offers end on restart.

Room protocol 96 requires matching builds, a fresh database and a new campaign. Use a separate local data directory. No previous save or pending command is imported. Run `./wildbound/play barter` with a disposable `ORUN_TEST_DATABASE` for the post-admission TCP and save tests.

## Nell's repairs

At the pump house, open **P** (Diary) to read the slip from Nell. The six prints under Pump No. 1 belong to the ledge family. Her note suggests a route and gives live bearings to all six stops. The smaller slip follows your current lead. You can put it away, use a species pin instead, or open **Nell** at the foot of Field notes to bring it back. A water alert takes priority during ordinary work.

1. Stand on the copper ring just south of spawn. Call with **Interact** and step onto blue when the ears fold. Follow a successful shot back to the ledge. Offer a hand or let the animal stay wild.
2. In the book, replace Pump No. 1 with up to 14 characters and select **Write**. Use **Next paw** to turn to another runner. The same name appears at its roost. Clearing the field and writing again restores the label. Names belong to this local keeper and campaign, keyed by individual. They have no effect on the Stable, ownership or trade.
3. Try the orchard and Broken Arch or bring water up another way. With water in the jug, the slip points to the beds. Both rows must be wet together once. You can spend the water on seeds afterwards.
4. Watch the flowers south of the pump. Wait on a petal, invite Pleatwing and give it time to open its wings. Send it for pollen and watch the middle bell.
5. Stop the wheel at the bowl, try the one-beat valve and visit the broken ring. The three [shared readings](#a-second-heartbeat) work in any order. A visitor can read the same evidence. The arch, names, catches and pollen are optional.
6. Open Nell's last page and select **Close the book and listen**. Face southwest if you like. Listen for three taps underfoot and a fourth from the sea. Movement and camera control stay live. The title fades, the slip retires and the book keeps a replay button.

Listen for *Three Marks* on the first approach within 34 m of the broken ring while exploring. The clay rim plays three notes and leaves a beat empty. The 24-second phrase plays once per character session. Starting the last page takes precedence over the climb. Music fades out before the taps. *The Fourth* starts with the title and rings out for ten seconds, including after the letters fade. Replaying the last page repeats the answer. The music slider controls the score and the effects slider controls the knocks. Rebuild both original stereo cues with `python3 wildbound/foundry/overlook.py` using NumPy and FFmpeg with libvorbis.

The [tapping paw](#the-listening-head) on the wet rubbing leads to the west landing at Spring Cut. The paw stays optional. A keeper who finds the bell first can work from the old rescue marks.

The first occupied roost for each keeper also has a travelling pose. Walk away after the runner settles. It hops onto the left pack strap, taking its light with it at night. It hops back before you enter the send radius. A wheel call, a water trip or a missing keeper pose takes priority. The seat is a visual attachment to a streamed keeper on Orun. Its work position, water supply, custody and transfer rules still come from the room.

Local annotations, the fitted vane, keeper pins, first inspections, slip visibility and the completed playback flag live in the adjacent `.nell.json` file. Losing that file leaves the shared observations intact.

## Field notes

Open the diary with **P**. In Orun it opens your field notes. Choose one of thirteen species. **Track this species** adds a compass bearing and horizontal distance to the HUD when you close the diary. Open it again to change targets or stop tracking. Skill shortcuts still open their own trees.

- Select **Voyage log** below the species to see the crew's shared route, high-water gap, fitted deck and old intake. On the delta the white square follows you within the chart. The lower half links the first reed screen to its case and the latest valve setting to its keeper and outcome. The contact number and time use the active campaign clock. Select any species to return to your personal notes.
- For a first outing, track Pleatwing. The bearing picks the sun cup when both rows are wet and the violet when water is scarce. Choose either flower freely. Once a courier carries pollen, the marker returns to the south bell.
- At the Night Garden, Sighstep advances one stop per hollow note. Palesleeve leads from the lens to the sighting ring and then to the bank. Moonseam starts on the shore. Follow its ridge at night.
- Once you align the ring at G, pin Wedgeknuckle to find the west post at D. An active work pile takes priority outside the west landing. Thimbleroot follows the next planting hole. The Spring Cut helpers share the work face. Bring a keeper with permission for the action you want to try.

The bearing is a straight line. Check the terrain and the local prompt for safe footing and available actions. Orun worksite bearings pause on expeditions. The Moltbag pin follows the closest loaded animal within 64 metres on the current shore. A pin lasts for the current play session.

A green row records a confirmed action from this player on this continent. For individual encounters, **Next record** cycles through the animals you met. A site record covers a shared helper without its own ID in the action receipt. The notebook records the first and last local observation times in UTC, action count and latest observation. A frightened animal can teach you something even if you never bring it home. Orders record the request once accepted. A worker can still be interrupted later.

The client keeps notes in `orun-<campaign>-<player>.field.json` under the user data directory. They begin with the first observed receipt on this installation. The book stays separate from pending commands, the room save and the Global Stable. Sharing and cross-device sync are future work.

## Water watch

Press **P** when the amber bearing appears, or choose **Water watch** below the species list. A pinned species keeps its bearing. The observation belongs to the whole home. It stays open while you work elsewhere and survives a restart. Closing the book or opening a different page has no effect on the simulation.

**Plan for dusk.** The number at the top right predicts how many of the two rows would get water in one automatic refill after both dry. It uses the current sluice and flow, any returned reed screen, stored water, pipe height and the space reserved by the jug. It excludes future deliveries and rainfall. At the copper fitting the second line shows the result of spending one measure now. At the ring, the book can also show the result of storing two beads instead.

For example, with the sluice closed, an empty jug, one measure in the fixed bay, one dry row and two collected beads, leaving the bay alone waters one row at night. Using the tap now leaves zero for the night. Banking the beads brings the night forecast to two. Change the diversion at Spring Cut to see how much of the trip you can avoid.

Try it at A. Fill the plate tank, then follow the water to the southern bank. Wait for pairs to move or brace the plate to restore the old current. The number counts animals still without a wet place. Once a pair leaves, its members no longer count against the old bank.

| Sign | What clears it | A choice to make |
| --- | --- | --- |
| Clay ridge | The landing block disappears | Shovel the ridge away or spend water pressing it into a seal. |
| Missing flow | The exposed joint receives three measures again or is covered | Restore wash at D, relieve the load, or redirect a vented measure with Spoutail. |
| Short of shelter | Every resident fits on its bank | Move water with the plate or let the colony move. |
| Dry rows | Both rows are wet | Release a reserve now, carry water, or save dew for the night. A new garden without a keeper or reserve raises no alarm. |
| Covered bell | The hood folds or Pleatwing carries the pollen elsewhere | Fold the hood for a honey cross or fly to the violet under shade. A recalled flight leaves the sign open. |

RTSim reads the active home on each heartbeat. One sign is visible at a time. A cleared cause rests for one minute of room time while other causes remain eligible. The book records the last recovery, its observation number and elapsed time. Pelagos hides home bearings. A watch notice never issues stock or orders. [Spring Cut recovery](#restore-the-living-joint) has a separate record of what worked.

## East Ribs

Walk north or east past the inlet on a new world. The new limit applies to everyone. The pump remains at (1136, 1137) and the seven landmarks retain their addresses. The simulation spans 32,768 m per side. East Ribs covers chunks 27 through 282 on each axis, or 8,192 m per side including water. An existing character can reach it on foot once the region opens. The two expedition landings stay on their original charts.

Native block decorators use repeatable random streams per chunk. Live wildlife uses a separate stream.

Run `./wildbound/play frontier` to compare all 65,536 regional simulation cells and 4,096 pairs of boundary block columns across two load orders. Open `target/orun-evidence/frontier/index.html` for the matching offline study of nine founders and a Mordane × Pelagos child. Switch between relief, runoff and canopy, then change the settlement seed, close an intake or block a crossing. The map and inset read measured cells and computed routes from the same run. Each candidate pair needs two supplied banks on separate joints, a freight route and an alternate route around a closed crossing. The survey ranks proposals for new sites. It does not place towns in a running world.

## The Orun inlet

Run `./wildbound/play inlet` and open `target/orun-evidence/orun/inlet.svg`. The chart shows the original centred trial, the inland exploration area, the seven locations and the pump's initial view. The test generates each of the 4,096 chunks on the new chart and drops each one after sampling. This compares all 1,048,576 native cells, the exported map and site positions on generation and reopen. It checks both sides of 2,048 edge crossings in opposite request orders, follows connected land above sea level to the spine, and rejects an altered cache without replacing it. These are column and water-level checks. The movement tests and live multiplayer checks below exercise different conditions.

The body starts from terrain seed 3582734543 and five native erosion steps. The inlet is graded before drainage. Local collision height blends across the outer 80 metres of the district. The file `orun-relief-v6/relief.bin` under the server data directory stores the eroded surface and basement. Its SHA-256 covers the relief settings and file bytes. New files must match the pinned digest before publication. Climate, vegetation, settlements and the player ledger are reconstructed separately. Individual voxel chunks still stream on demand.

The original inlet covers chunk indices 27 through 90 on both axes, 2,048 m per side. It includes sea, lakes, rivers and uplands. The 512 m settlement starts at (32, 32). The client predicts the edge, and the server checks the keeper after movement and events. A normal crossing stops the outward component of motion while preserving vertical and tangential motion. An invalid or distant off-chart position returns to the pump. Spectators and loading characters are excluded. Rendering can sample beyond the chart.

The pump remains at local (112, 398), world (1136, 1137), chunk (35, 35). At view distance five, chunk coordinates run from 30 to 40 inclusive on both axes. The exterior consists of 18 west, 18 south and four southwest chunks. The dedicated and embedded startup samples check the complete set.

## Free construction

Start at the pump and walk northeast to the orchard. The host can work on open ground east of the tree at local east 124, south 383–385. The ground crosses a chunk seam here. The in-game coordinates show east, south and height above sea level.

| Default input | Chalk action |
| --- | --- |
| Z or right shoulder + north face button | Take out or put away the chalk |
| Hold Sneak and press Chalk (Shift + Z) | Open the [shared workshop drawing](#shared-workshop-drawing) |
| At the drawing prompt or saved preview | **Sneak + E** drafts a [joiner’s shed](#draft-a-joiners-shed). **E** alone drafts a [timber span](#fit-a-span-to-the-banks). |
| Right mouse or left trigger | Cycle through dig, fill, footing, deck, cistern and clay press, then coppice, reed bed and chopping block. Bricks open masonry, reeds open rope making, boards open framing and cord plus boards open sheltered joinery and gutters. Kiln follows the woodworking tools. Making charcoal adds sealed pipes. Mining a green seam at Spring Cut adds the copper tool. |
| Middle mouse or the roll binding | Sample a material, rotate the cistern or [rush the next pair](#workshop-orders). Sneak at a station to set a hand reserve. Hold Sneak and use Roll on a structural part or water line to [refit it](#replace-a-part-in-place). |
| Left mouse or right trigger | Work by hand. With the digging tool on an installed part, [inspect its load and salvage](#shore-a-beam-or-take-it-down) before confirming. |
| Interact (E) | Operate the work site or issue a crew order |

Dig two exposed earth, sand or rock cells. Aim at the upper face of intact ground and cycle to footing. Setting it costs two loads of soil. Fell the orchard tree for timber and fit a deck on the footing for one unreserved log. Alternatively, pack a load of soil into a supported empty cell at another location. Use dig on the deck before removing the footing. Dismantling credits each original bill once.

A turquoise outline marks a locally valid working face. Orange indicates a failed check. The room also checks other keepers, the carrier, the current lease and nearby walking exits. The exit check compares two-block headroom and one-block steps within twelve cells of the work. The host can work across the district within reach of loaded terrain. Spawn, the orchard approach, the shared tread, gallery and instruments retain their own rules. The shared tread and a chalk work site have separate visitor permissions.

With `ORUN_TEST_DATABASE` pointing at a disposable local database named `wildbound_test...`, run `./wildbound/play work`. Two post-admission TCP peers inspect the same native terrain, reopen the campaign and retry prior commands. The report in `target/orun-evidence/orun/work/` includes operations, receipts, the two chunks and the material balances. The test places the actors directly at the work site and exercises the room independently of login and mouse input.

Run `./wildbound/play chalk` on an X11 Vulkan display to repeat the work test and render ten fixed-camera views from its receipts. Open `target/orun-evidence/orun/work/index.html` to compare each pair. Frame 07 shows the rejected attempt to dig out a loaded footing. Frame 08 should still contain both blocks. These offline views use the native Voxygen mesher and terrain shader. They omit the keeper and HUD.

### Public workshop

On an [official server with a surveyed workshop](../signin/README.md#public-workshop), press **Z** to read the centre and height limits of the survey nearest your chalk mark. Aim between workshops to see the sign change. Each site has its own timber permission. A drawing, a cistern or a crew assignment must fit one survey, even when two workshops touch. Work within five cells of the centre on each horizontal axis, from three cells below the survey level to eight above it. Residents can work the soil, masonry, planted beds and rope pegs. They can build from finished boards and cord. Decks, cutting stations and the [portable cistern](#portable-cistern) require the operator’s timber grant. The whole cistern, its supports and service approach must fit inside the survey. Residents can then share the kit, including drawing the service can at Reed Pool, irrigating, draining and returning the empty kit. The workshop does not grant a saw access to water. A resident can finish another resident’s paid batch. Collect the boards before removing a loaded station. Protected sites and the log reserved for a bridge repair stay protected.

Within the survey, residents can use station orders that do not draw water. The resident who places an order can stop it, change priority and adjust its shutters. Other permitted residents can collect finished goods. A withdrawn grant stops new charges. Already paid work can finish. Moving the survey keeps old work tied to its original location.

Use **E** on the ground with Dig selected to place a public flag. The flag, rack and each part must fit inside the survey, even when a longer walk fits inside the flag radius. Any resident with the required material rights can dispatch an idle worker, including on a drawing pinned by another resident. Only the dispatcher or operator can recall the job or accept a handoff. A withdrawn grant pauses the carrier with its cargo. Restoring access at the same survey allows the trip to finish. The world retains the worker.

### Survey a home parcel

On a listed Orun world, press **Z** for chalk. With Dig selected, aim at bare ground within reach and press **Sneak + Roll**. The outline shows the edge and the upper corners. The register gives the centre, height, district space left and the nearest public workshop address if one exists. Press **E** on an available site. This is free, once per resident per world. No administrator, public workshop or wallet payment is required.

The starting area is 5 × 5 × 8 blocks. It includes the surface, one layer below and six above. Leave the surrounding lane clear. Claims reserve whole columns against stacked plots. The survey checks loaded terrain, water, paths including the shortcut, protected sites, other work and the public workshop. Each 64 × 64 district has 4,000 buildable blocks of quota. The district containing the centre pays for the whole volume, starting at 200 blocks.

* Use **Primary** to dig two loads of soil. **Secondary** cycles the local tools. Plant a coppice and build a chopping block on two solid, open spots. Use the matching tool on the coppice after 45 seconds to harvest two logs. Start a cut at the block and use it again after 30 seconds for two boards. Soil, logs, boards, reeds and cord remain here. Reclaim a loose part with Dig to return its material.
* Aim inside your boundary and press **Roll** to cycle sharing, widening and raising. **E** applies the displayed option. Widening takes the footprint to 7 × 7. Raising adds three levels. Each costs two local boards and must fit the district quota. The proposed edge appears before payment.
* Sharing lets residents fit four structural pieces in total from this stock. They may install footings, decks, posts, beams, floors, stairs and reed panels. They cannot dig, dismantle, use your machines, expand or change grants. Press **E** on the sharing option again to withdraw unused placements. An old request cannot spend a reopened grant.
* To help a neighbour, enter survey mode on nearby bare ground, then aim inside the marked plot. Press **Z** to return to ordinary play. The public tools cannot spend shared supplies inside a private plot or its lane.

The server records the resident, operation, material delta and plot revision together. A changed offer calls for a fresh survey. Retrying the same command returns its original outcome. Run `./wildbound/play land` against a disposable `ORUN_TEST_DATABASE` for native TCP claim races, grant withdrawal, timber processing, expansion and recovery. These tests join after admission.

### Build a neighbour’s bridge

Enter [survey mode](#survey-a-home-parcel), then press **Sneak + Roll** again to switch between plot tools and bridge drawings. Aim at the ground at the low end. The nearest post is also the pickup point.

1. On your own plot, use **Roll** for length (3 to 7 blocks), **Secondary** to rotate and **Primary** to substitute packed earth for the lowest raised posts. A straight three-block crossing takes five boards, or three boards and four soil. A seven-block crossing needs a widened plot. Keep the entire drawing inside the boundary. Check the highlighted supports before committing.
2. Press **E** to reserve the displayed materials from this holding. An existing matching part already counts. Aim directly at a standing first post to resume there. The reservation protects the marked sockets from hand tools and leaves the public workshop drawing untouched.
3. At any pinned bridge, including a neighbour's, press **Secondary** to copy its shape and orientation. Carry the drawing home, choose new supports and pin it against your own stock. Closing chalk keeps the copy for this session. Copying gives no authority over the original.
4. To help, use **E** to volunteer at the bridge. The holder uses **Roll** to select the applicant and **E** to approve. This lets that resident fit only the next reserved part. It grants no saw operation, general construction or access to the rest of the stock. A holder can also build alone.
5. At the first post choose **Take** with **E**. Walk to the highlighted socket, face the work and press **Primary** within reach. Return to the post for the next part. A resident can carry one part or one workshop log at a time. Check the card for the pickup coordinates and remaining material.
6. **Roll** cycles the available orders. **E** confirms the displayed one. A dismissed builder can still return their load at the post. The holder can recall a load even if its carrier disconnects. Either operation puts the same part back into staging. Once there is no load in transit, unpin to refund only the uninstalled parts. The bridge remains standing and can now be altered with plot tools.

Run `./wildbound/play land` with a disposable `ORUN_TEST_DATABASE`. The two-plot test starts with measured local balances, uses the native game stream for each order and checks one crew's work while the other loses permission. A second test reopens the ledger under a new lease with a part in transit. One crew also installs all five parts while the room row and the other holding remain locked. The public terrain revision stays fixed.

The [two-bridge TCP case](../server/src/orun/crossing/home/mill/parcel/bridge.rs) runs on seed `130626853`. Each resident volunteers on one of two holdings. Each holder assigns one applicant. Everyone attempts pickup on the same holding where they applied. Both holders then dismiss the builder and recall the part. Repeat without clearing the drawings. The trace below is one local run after admission. Times cover the whole command batch including queue retries.

| Connections | Offer revision per plot | Lift revision per plot | Accepted offers / pickups | Offer / pickup retries | Offer / pickup time (ms) |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 3 | 5 | 2 / 2 | 0 / 0 | 25 / 23 |
| 64 | 8 | 10 | 2 / 2 | 0 / 0 | 37 / 40 |
| 128 | 13 | 15 | 2 / 2 | 60 / 62 | 75 / 87 |

The ledger records 470 non-read commands from 128 identities, six pickups and six returns to staging across two projects. Each project retains all five reserved parts and no loose stock. The terrain revision stays fixed. This measures contention for assignments and materials. It excludes authentication, rendering, movement and simultaneous terrain installation.

### Independent parcel terrain

Dig, place, harvest or fit a bridge part on a surveyed plot. Each holding commits its changed cells, growing or sawing clocks, materials and receipt in one transaction. A retry returns the original receipt and publishes the current surface. A removed block stays absent across restart. Removing a growing coppice also cancels its clock.

The server applies the committed surface to collision before acknowledging the command. Nearby residents receive the changed four-block-high band of a terrain chunk. Walking back into range brings the latest band into view even when no public work has happened. Band sequences keep a delayed update from undoing a later edit. Two workers can edit separate holdings under one world lease. Shared water and public terrain still use the world writer.

Run `./wildbound/play land` with a disposable `ORUN_TEST_DATABASE` to repeat the [terrain cases](../server/src/orun/crossing/home/mill/parcel/surface.rs). On seed `130626853` the test locks one plot, waits for PostgreSQL to report the blocked dig and keeps the lock until a resident in another district receives a successful dig reply. One local two-resident run took 16 ms for the independent dig and 34 ms for the deliberately delayed one. This checks ordering after admission. The delay depends on the test driver. Other cases cover a beam spanning a chunk seam, loss of the first reply, visibility after travel and recovery and removal of a planted coppice.

The [district test](../server/src/orun/crossing/home/mill/parcel/district.rs) uses the same seed. New residents survey and claim separate plots over TCP. Every connected resident then digs a fresh cell on their own land. Each batch checks the owner's terrain patch, server collision, one additional unit of soil and the link from every saved cell to its owner's receipt. The public terrain revision stayed at zero throughout this local run.

| Connected residents | Districts | Successful digs | Busy retries | Batch time (ms) | Total cells saved |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 5 | 32 | 0 | 44 | 32 |
| 64 | 7 | 64 | 0 | 70 | 96 |
| 128 | 15 | 128 | 43 | 158 | 224 |

Times cover the whole dig batch, including retries with the same request IDs. The driver submits all messages before processing replies. It positions the residents on generated ground and uses loopback sockets and local PostgreSQL. Login, initial surveys, claim allocation, movement, rendering and continuous simulation are outside these timings. This run does not establish a sustained player limit.

### Run a parcel workshop

Open [survey mode](#survey-a-home-parcel). Choose the chopping block or joiner’s bench with **Secondary** and aim at the matching installation. **Roll** cycles that station’s options. **E** confirms the displayed action. **Primary** still makes a single hand cut when no order occupies the station. Aim Dig at plain ground to return to plot options.

| Option | What happens |
| --- | --- |
| Order two | Request one pair, even when there are no logs. The oldest waiting request gets the next available log. |
| Keep four | Refill this station’s rack up to four boards. One log pays for the next pair when it starts. Each rack holds at most one running cut. |
| Protect one log | Leave the final log in this plot for hand work or carrying. Release it to start a waiting order. |
| Stop | Cancel unfunded work. A pair already cutting finishes. Collect the rack before removing the station. |
| Collect | Move all finished boards into the same plot’s stock. Keeping four can start another batch immediately. |

A cut takes 30 seconds in the open. A bench with cover, a feed lane and turning space takes 20 seconds. Changing the shelter changes the rate of the remaining work. You can leave while the saw runs. The clock checks due parcels even when the world has no residents online. A full rack stops further charges.

#### Carry a log and take a shift

1. At your own saw, choose **Carry one log**. The holding spends the log immediately. You can carry one at a time. Disconnecting keeps it with your permanent player ID in this world.
2. Walk to a neighbour’s chopping block or bench and aim the matching tool at it. Choose **Donate**. The receiving plot can spend the log immediately on a waiting cut. You can instead return the log to your own workshop.
3. At an idle station the holder can authorise the last donor for one cut. Check the displayed keeper label. This grant covers this station and this enrollment only. It grants no withdrawal, demolition, new grants, reserve changes or repeating orders. Donations alone grant no rights.
4. The operator can order a pair and collect it into the holder’s stock. Collection ends the shift. Withdrawal of the grant cancels unfunded work. Only the holder can collect a paid pair after revocation.

The station card shows the rack, countdown, missing material, requester and grant. Only the holder sees full stock. An open construction allowance shows helpers at most the components for a single placement. Each delivery links to its original pickup. Each automatic debit links to its order and batch number. Ordinary orders and deliveries leave the campaign terrain revision unchanged. Private hand cuts and their timers use the plot revision.

Run `./wildbound/play land` to include two independently funded plots, revocation before and after payment, stale delivery tokens, a new lease and one real 30-second cut with both keepers disconnected.

#### Pay for cord at a public flag

A public crew has enough boards to fit a reed panel but no cord. You can salvage a panel, twist cord in the public workshop, or pay another resident one log to supply it. The worker takes the board from the public stockroom. The log comes from the resident who posts the order.

1. In a [public workshop](../signin/README.md#public-workshop), put up a flag. [Copy and pin](#shared-workshop-drawing) a reed panel over a supported spot and assign Wedgeknuckle with **Secondary**. Leave a clear walk from the flag and room to fit the panel. When the worker stops for supplies, [survey](#survey-a-home-parcel) the ground under the flag. The marks show the flag and the missing panel.
2. To fund the work, carry one log from your own saw. In survey mode, aim at the foot of the flag and press **E** to pledge the log. Your hands are now free. Another resident can see the price and flag coordinates at their own rope peg.
3. To supply it, aim the rope peg tool at your own peg. Use **Roll** to choose a stored cord or twist two bundles of reeds. Press **E** to pack it. This uses the same carrying slot as a log or bridge kit. The first valid delivery takes the log. Packing alone leaves the order open.
4. Walk to the marked flag, stand clear of the worker and aim at the ground underneath. Confirm the exchange with **E**. Wedgeknuckle takes the complete kit and walks it to the socket. Carry the log home and put it into stock at your own peg or saw.

Before payment, the sponsor can withdraw the log at a home saw or peg. A carrier can unpack there, even after another delivery, a cancellation or a restart. A fresh twist returns one finished cord. If the route is obstructed, clear it and try again. If the crew recovers loose cord, the sale stops while that stock can cover the job. A replacement order needs a new pickup.

The [native tests](../server/src/orun/crossing/home/mill/parcel/shop/roof.rs) run with `./wildbound/play land` on a disposable database. They use local TCP peers and place the players at the work sites. The worker walks the route in the simulation. A blocked approach leaves both loads intact. Once clear, the same bench goes from a 30-second cut in the open to a 20-second cut under the panel, with a clear feed lane and turning bay. Each cut costs one log.

#### Finish a bench with a neighbour's cord

A joiner's bench needs two boards and one cord. Keep the boards from your first cut. If your plot lacks reeds, take a walk to a neighbour's rope peg. You can receive the finished cord at your chopping block before building a peg of your own.

1. In survey mode, use **Secondary** to select the rope peg. Aim at the neighbour's installed peg and press **Roll** to choose one cord or two reed bundles. Confirm with **E**.
2. The supplier can survey their own plot to see the oldest outstanding request and its station marked in chalk. At the peg, check the receiving holding and keeper. For a cord order, **Roll** offers stored cord when available or a fresh twist costing two reeds. Press **E** to set the load aside. **Primary** still twists a cord into your own stock.
3. As the requester, return to the same peg. Choose **Carry** and walk home. Unload at your chopping block, joiner's bench or rope peg. If you chose raw reeds, use **Primary** on your own peg to twist them. Aim the bench tool at a clear site and build with the boards and cord.
4. If a fresh twist is cancelled or recalled, the supplier gets one finished cord back. The two reeds have already been used. Repeating the pickup or delivery does not create another load.

Each peg has four slots. The saw and peg share the same limit of one incoming request per resident. Only the supplier sees the work list. A notice disappears once its materials have been set aside, the request is cancelled or the requester's enrollment expires.

#### Request timber from another holding

1. Claim a plot and build a chopping block or bench. If your saw has no log, queue **Order two**. Walk to a neighbour's saw. In survey mode, aim the matching tool at it and use **Roll** to choose one log or two boards. Confirm with **E**. The game identifies your receiving plot. A request costs nothing.
2. The supplier uses **Roll** at that same saw, checks the requested load, keeper label and destination, then confirms **Set aside**. The materials leave local stock once. Protecting the last log also protects it from dispatch. Each saw lists up to four requests. Each resident can have one inbound request at a time.
3. At the source, choose **Carry**. The shipment uses the same carrying slot as a donated log or a bridge part. The survey shows the route to the receiving plot. Walk home and **Unload** at a chopping block, bench or rope peg. The waiting cut can now start. A pair of boards can instead pay for an extension or building parts. No warehouse or machine permission transfers.
4. Cancel an uncollected order at the source. After pickup, the carrier can bring it back or the supplier can recall it there. If delivery and recall race, only the first committed operation credits a store. A replacement server restores the ticket. Renewing residency cannot revive a previous pickup grant. An unpaid request never blocks dismantling. Finish or refund a funded order first.

Run `./wildbound/play land` with a disposable `ORUN_TEST_DATABASE`. The [delivery cases](../server/src/orun/crossing/home/mill/parcel/shop/depot.rs) exercise two ways to supply a cord, a bench built after restart, five simultaneous applicants for four places, a dormant saw receiving a log after restart, replayed commands, changed enrolment, and concurrent recall and unloading of the same boards. Supply is voluntary. No currency changes hands.

### Survey a timber plot

On a listed world, build both a coppice and a joiner's bench within a [public workshop with timber rights](../signin/README.md#public-workshop). They must share a horizontal edge on the same level. Finish previous orders at the bench. A timber plot covers just the two installed cells and keeps both in place. The ground around them stays public.

1. With **Z** chalk out, aim the coppice tool at the tree and hold **Sneak**. The survey highlights the proposed bench and shows its east and south coordinates. Only the original builder of both installations can register them. Release **Sneak** to keep using the ordinary workshop.
2. Keep holding **Sneak** and press **E** to register the pair for free. This starts a new settlement store with no water or shared log allowance. The tree keeps the time left on its first harvest.
3. Release **Sneak**. Once the tree is ready, press **E** to prune two logs into the settlement store. Aim the bench tool at the marked saw to [cut them](#settlement-saws) one at a time. Harvesting never passes through the world's building stock.
4. At the tree, the registering resident can use **Roll** in the public view to allow or withdraw one private harvest. Any resident can then hold **Sneak** and press **E** to send both logs to their locker. A shared harvest also ends the offer. Look at the saw while holding **Sneak** to work with those logs. Each log makes one pair of boards. Contribute a pair if the shared building crew needs it.

A competing survey or a changed grant invalidates the displayed offer. Refresh the view before confirming. Removing the workshop's timber permission pauses harvesting and cancels any unused private offer. Stored logs, paid cuts and finished boards survive. The plot remains registered across restarts.

### Open a three-town river route

A listed world has one Spring Cut water right. Start with three [registered timber plots](#survey-a-timber-plot). Each needs timber rights at its own workshop. One resident can build several plots. The farm bench must be within 96 cells of both suppliers on each horizontal axis and within 16 levels of both. Leave a walkable route between them. Give each saw and tree an open side to work from and leave room for the loaded animal to turn. A line of alternating trees and benches with a clear lane on each side works in the starter workshop.

1. At a registered coppice, select its tool with the chalk. The last row shows the three towns. A dash marks an opening. The resident who registered that plot can hold **Sneak**, cycle with **Roll** and press **Primary** to offer one role. Release **Sneak** to cancel a preview. **E** still harvests the tree. **Roll** without **Sneak** still controls a private harvest.
2. Choose **upstream supply** to sell emergency boards, **watermill** to use measured flow, or **farm** to receive the outfall and buy boards. Each offer lasts ten minutes. Use the same controls to withdraw yours. If another town signs, cycle to review the new lineup. The third signature opens the route. It spends no materials.
   The board lists the east, south and level of the other signed benches. Use those marks to find the next town. A withdrawn timber grant clears that workshop's pending signatures. Other workshops keep theirs. Restoring the grant requires the affected stewards to sign again. Once the route opens, losing harvest rights leaves paid freight in transit.
3. Release **Sneak** at each tree. Harvest for the town. At the upstream bench make a dry pair for emergencies. At the middle bench select **River cut** and confirm. At the farm save both logs for the first purchase. A routine delivery pays one log and leaves one in reserve. [Follow the animal](#bring-watermill-boards-to-the-farms) or [respond to a stoppage](#finish-a-stalled-cut-by-hand).
4. Any signing steward can close the shared route from their own tree with **Sneak**, **Roll**, then **Primary**. First collect the river cut and let any shipment finish or return. Closing clears all three roles. Each settlement keeps its remaining stock and its history. Reopening requires fresh signatures.

The roles describe the supply chain. Signing does not excavate a channel or move a station. The outfall uses the [live farm bank](#follow-the-farm-bank). Ordinary cuts, personal lockers and harvesting work independently. An operator-managed route uses the same water right and cannot be replaced at a tree.

### Settlement saws

On a listed world, find a [registered joiner's bench](../signin/README.md#settlement-saws). Take out the chalk with **Z**, select the bench with **Secondary**, aim at the installed bench and wait for the town number. Unregistered benches keep the original workshop controls.

1. Choose the settlement store or hold **Sneak** for your own locker. Keep holding it while using the locker. The counter shows available logs, boards, remaining import allowance and the wheel's water budget.
2. **Roll** cycles through stocking a log, an available [farm shipment](#send-a-pack-animal-upstream) or local shortage order, cistern power, an available [river drive](#spring-cut-and-three-settlements), giving boards to builders, unloading logs or board bundles, packing timber from your locker and an available [public repair](#broken-arch). **Primary** confirms the displayed action. Stocking moves one unreserved log out of the shared stock and uses one allowance. A grant by itself adds no wood.
3. **E** starts a dry cut for one log. An exposed bench takes 30 seconds. Cover and a clear lane reduce the time to 20 seconds. For a 15-second cut, select wheel power and confirm with **Primary**. This also spends one measure from the connected tank. A changed offer or protected water supply leaves the log untouched. Review the next offer before pressing **E** for dry work.
4. Leave the bench if you like. Dry and cistern cuts keep their paid deadlines after roof changes or a restart. River work keeps its meter target through a restart. Return to the same bench with the same store selected and press **E** to put both boards there. Another resident can finish a shared job. A private pair stays reserved for its owner. At a site accepting contributions, select the board transfer and confirm to make a pair available for common construction.

**Carry timber to another town.** Hold **Sneak** at the saw. Use **Roll** to choose **Pack 2 locker boards** or **Carry 1 locker log**, then press **Primary**. Two boards travel together as one Sawn Board Bundle. You can offer bundles or logs in [face-to-face barter](#barter-face-to-face). A bundle cannot substitute for raw wood in a recipe.

Each packed lot occupies one slot. Check the short lot number beside the item name when offering or accepting a trade. Its bag description shows the first town to stock it, the town that sawed it when known, the last shipping town and completed deliveries. Each time a sealed lot reaches a locker or a public bin, the count increases by one, even in the same town. The pack animal delivers the logs when it picks up the boards. The boards count when they reach the farm. A recall adds no trip. A board pair includes the deliveries of its source log. Trading the item directly to a neighbour leaves the count unchanged.

At a saw, use **Roll** to choose an individual lot or loose stock. Confirm the number and destination before pressing **Primary**. A new journey keeps the lot number but replaces the previous waybill. Loose timber stacks separately. A native recipe can consume a carried log. Its product does not inherit the shipping record.

At another saw, hold **Sneak** to unload into your own locker. You can sell those boards against a shortage or pack them again. For a donation, release **Sneak**, check that the destination is town stock and confirm the donation. You can contribute the pair to common construction from that bin. Public stock cannot be packed into a bag. Neither private delivery nor donation uses the log allowance. A missing item, full bag or changed quote leaves both balances intact.

**Supply a shortage.** At a saw that permits commissioning, collection and contributions, hold **Sneak** to view your locker. An ordinary town order offers two logs for two boards when it has at least three logs and no boards. A [wheel delivery](#bring-watermill-boards-to-the-farms) or a [stoppage](#send-a-pack-animal-upstream) can change the farm offer. If it has at least four boards and no logs, give one log for two boards. Cut boards yourself or arrange a private harvest. Use **Roll** until the counter displays the exact offer and press **Primary**. Both sides exchange existing lots immediately. No delivery draws from the common building stock. An order disappears once supplied, even at another saw in the same town. If the stock changes, cycle to review a fresh quote. A competing delivery cannot spend your goods.

Run `./wildbound/play saw` with a disposable local PostgreSQL database named `wildbound_test...` in `ORUN_TEST_DATABASE`. One case registers two player-built cells through the chalk command. A second connection can accept a private harvest, cut both logs separately and recover the four boards after restart. A second test races simultaneous survey transactions over a shared bench. The remaining tests also cover operator sites. Two native peers build three benches, import real logs, hold one town and the room row locked during a cut in the other town, compete for a final log and recover a funded cut after restart. A second case restores a filled tank, revokes a draw, checks the reserve and tries to collect another resident's boards. The tests advance the rack deadline in PostgreSQL for collection. The TCP burst uses the same post-admission stream. Groups of 32 and 64 race a funded cut in each settlement. Then 128 peers split between the two racks to claim both pairs. Only busy requests retry, using their original ID. Check the printed counts against two spent logs, two delivered pairs and 226 durable receipts including the two imports. This measures contention after admission on loopback.

### From spoil to a covered opening

Keep the orchard log for the bridge. The following build uses six loads of excavated soil and the ordinary chalk. The worksite owner can start as soon as they find suitable ground. The existing footing and deck allowance does not give another keeper permission to spend the workshop stock.

1. **Lay a foundation.** Choose a site with a flat three-cell frontage. Dig six loads elsewhere. Spend two on a footing and put a clay press on top for two more.
2. **Make the first batch.** Aim the press tool at the press itself. The chalk switches from the installation price to the batch recipe. Apply once to turn the remaining two loads into four clay bricks. Middle-click a finished machine to select its tool again.
3. **Reuse the pad.** Dig the press to get its two soil back. On the same footing, place a tile splitter for three bricks. Aim the splitter tool at the installed block. Split the fourth brick into three roof tiles. Dismantle the splitter to reclaim its three bricks. Processing is final. Dismantling never refunds a spent batch.
4. **Span the gap.** Spend the returned soil on another footing two cells from the first. Place one brick pier on each footing and a one-brick lintel between their tops. Lay one tile over each of the three supports. This makes a low covered opening. For a walk-through doorway add a matching course to both piers before placing the lintel. Each extra course needs two more bricks.
5. **Extend or move.** A tile can project one cell from a tile seated directly on a pier or lintel. A projecting tile cannot carry another projection. Remove the unsupported edge first, then the ridge, lintel, piers and footings. An alternate support counts when checking removal.

A material stays in the shared palette when its bin reaches zero. The placement preview and the PostgreSQL transaction use the same recipes and support rules. Every press or splitter operation is a new work revision. Retry a lost receipt with its original command ID. A duplicate cannot mint another batch. The two-peer workshop exercise in `./wildbound/play work` retries a batch after restart and dismantles a roof after another restart.

### A roofed landing from six logs

Keep the orchard tree standing. Start with four loads of soil and an open patch of ground. **Z** opens the chalk. Middle-click a station to select its tool. Aim the matching tool at its face and left-click to work. The card shows the price before starting and the time remaining while busy. Each station runs independently on active world time.

1. **Grow timber and fibre.** Spend one soil each on a coppice, reed bed and chopping block. A coppice yields two logs after 45 seconds. A reed bed yields three bundles after 30 seconds. Harvest three crops of wood and two of reeds. Leaving the roots restarts growth. Harvesting late gives one crop.
2. **Split and twist.** Once reeds enter stock, spend the fourth soil on a rope peg. Twist two reeds at a time for three cords. Split four logs, one at a time, for eight boards. Starting a batch spends one unreserved log. Collect two boards after 30 seconds. A paid batch stays put when its keeper leaves.
3. **Move the yard.** Dig up all four temporary sites to recover four soil. Spend it on two adjacent footings. Top them with two decks at one log each. To keep the beds growing instead, leave them in place and excavate replacement soil.
4. **Build the shed.** Put the bench at the open end of the landing. Stack two posts at each of the next two cells along one side. Place one roof panel on the nearer stack and extend the other over the bench, two cells above its base. The posts cost four boards, the panels two boards and two cords, and the bench two boards and one cord. Every bin should now be empty.
5. **Check the lane.** Leave two cells in a straight line and an open cell to turn on one side, all with two cells of headroom. A sheltered bench cuts the next log in 20 seconds. Removing the roof or blocking the lane during cutting changes the remaining rate to hand speed. A batch halfway through still owes 15 seconds by hand. Collect the boards with the same tool.

**Reach a second floor.** Aim the stair tool at the side of a footing or deck. Each side click on a tread extends the staircase one cell outward and one up. Place a floor beside the top step or a post, or directly above a post. Each tread and floor costs one board. Extend the landing with more posts. Dismantle from the free end to keep the load supported.

The [recipes](../common/src/orun/work/recipes.ron) set the rates and yields. The ledger exposes signed quantities in `orun_work_line` and retains the original four delta columns. `./wildbound/play work` exercises the full bill, a mid-cut roof removal, a restart, replay and a two-resident handoff on native network streams. `./wildbound/play walk` includes a walk up and back across a chunk boundary with ordinary movement input.

### Power one cut from a raised cistern

Fit a bench below the spillway to turn a measured fall into a faster cut. The wheel and its small metering box are part of the bench. They appear at the outside corner beside the orange inlet. The inlet approach doubles as turning space, leaving the other outlet free for a gutter.

| Cut | One log yields | Full time | Water from the tank |
| --- | --- | --- | --- |
| Chopping block or exposed bench | 2 boards | 30 s | 0 |
| Dry bench with a clear feed lane | 2 boards | 20 s | 0 |
| Dry bench with a charged wheel | 2 boards | 15 s | 1 measure |

**Try the shared supply.** Once you can make boards and cord, prepare eight boards, three cords, two logs and eighteen loads of soil on undisturbed ground. Refill any old excavation under the site first. The following coordinates use east, south and height above sea level.

1. Raise a flat pad one metre with sixteen soil at E120–123, S382–385, level +24. Aim the cistern at E121 S385, level +25, facing south. Rotate before placement to see the wheel seat move. Keep the standing space at E122 S386 clear. The tank kit costs two soil, one log and the reusable fitting.
2. Place a bench at E123 S386, level +24. Use the gutter tool on the bench to bind a pair of gutters. Connect E121 S386 and E121 S387 at +24 for one row of gravity irrigation.
3. Stack two posts at E124 S386. From the inlet side, put a reed panel above the bench at +26. Leave the south lane and the turn at the inlet open. Select the bench tool to see the spillway and wheel seat.
4. Fetch two measures at Reed Pool and pour both into the orange inlet. Water in the service can stays available for the kiln until poured. Use **Sneak + Primary** on the bench to start the powered cut. The host spends one free log and one measure. Use Primary at the cistern to water one row with the remaining measure. After 15 seconds, collect both boards with Primary at the bench.
5. On a running cut, **Sneak + Primary** charges only the remaining work. After four seconds at a dry bench, twelve powered seconds remain. Repeat orders start each new log without drawing water. Finished pairs and carrier claims stay in place.

The tank records each wheel withdrawal separately from irrigation, firing, drainage and overflow. The metering box cannot return water to the source. Packing an empty tank leaves the paid charge on the current cut. A missing roof or a blocked lane stops the water feed and leaves the blade at hand speed. Restoring the work space resumes the charge. Any unused charge drains at the end of the cut.

Run `./wildbound/play mill` with a disposable `ORUN_TEST_DATABASE` and a Vulkan display. Two post-admission peers exercise the cistern and river drives. Open `target/orun-evidence/orun/mill/index.html` to compare five fixed-camera views of the interrupted cistern cut and repeat order, then three views of a [stalled river cut](#finish-a-stalled-cut-by-hand) through collection.

### Build a reed loft

A rope peg makes one cord immediately from two reeds. Once you have twisted your first cord, a drying rack appears after the bench in the chalk palette. In fair weather an open rack under cover yields two cords from three reeds in 20 seconds. Four cords save two reeds over hand work.

1. Follow steps 1 and 2 above. Harvest two more crops of reeds before moving the yard. Start with eight boards, three cords and six loose bundles.
2. Stand west of the site. Stack three posts at east 124, south 386, starting at height +24. Lay a board floor beside the lowest post at east 124, south 385. Fit a rack on the floor at +25 for one board and one cord. Keep the cell above the rack empty.
3. Aim the drying rack tool at the rack and press **Sneak + E** to keep four ready. While the amber roof outline is empty, the order waits without spending reeds. Fit a panel at +27 beside the top post. A tile roof works too. Cyan marks show a clear pair of opposite sides. Each needs space at rack height and one cell higher.
4. Close the east opening with two posts at east 125, south 385, heights +24 and +25. With the south face already closed the timer stops. Remove the upper post to resume the paid batch. The same pause applies if you remove the shade. A restart preserves time left and the materials already on the rack.
5. Collect the coils with Primary or [send Wedgeknuckle](#haul-to-the-flag) from a flag at east 121, south 385. Two trips move all four cords. End the repeat order with **E** before taking the rack down. Recover the floor last.

The server checks the openings when you place an order, change a workshop block or [install or pack a cistern](#check-a-cistern-against-a-workshop). A free north–south lane keeps the rack running even if the rim closes the west face. Voxygen adds moving reeds, a pennant, shutters and coils to the nearest twelve racks within 48 metres. More distant stations keep their terrain blocks and production clocks.

**Work through a shower.** Each new cord order starts with the shutters open. On each workshop beat the server samples the native weather grid at the centre of the rack. Rain of 0.1 or more pauses exposed reeds, even under a roof. A waiting order takes no supplies. The pennant shows the draft and blue drops show rain. Nearby plumbing does not produce spray yet.

Aim the drying rack tool at the active order and use **Sneak + Primary** to lower the teal shutters. They keep rain off the reeds and halve the draft. A full pair takes 40 seconds this way. Lowering the shutters eight seconds into an open-air batch leaves 24 seconds of work. Use the same control after the shower to lift them. Shade and two clear opposite faces are still required. The shutters stay set through repeat batches, carrier trips and restarts. Release Sneak to collect with Primary. A delivery already claimed by Wedgeknuckle stays reserved.

With a disposable `ORUN_TEST_DATABASE`, run `./wildbound/play loft`. Open `target/orun-evidence/orun/loft/index.html` to compare fifteen Vulkan views from two-peer runs. Open `index.html#loft-14` for the same batch before and after closing the shutters. The tests cover the two-reed reserve, interrupted drying, replayed receipts, delivery, salvage and the effect of a cistern on a rack and a working saw.

### Replace a part in place

With chalk open, point at the installed part and hold **Sneak** while pressing **Roll** (middle mouse). The outline stays on the selected cell as you look around. **Roll** cycles through the other parts in that group. A positive quantity goes back into shared stock. A negative quantity comes out of stock. Parentheses show what is available now.

| Group | Options | Try it |
| --- | --- | --- |
| Ground | Packed earth, footing | Strengthen a packed block for one extra soil. A press still needs a full footing. |
| Frame | Timber post, brick pier, timber beam, brick lintel | Replace a post on a footing with a brick pier. Spend one brick and recover a board while the adjacent beam continues to carry the floor. |
| Walking surface | Log deck, board floor, stair tread | Put a footing below the far end of a supported floor. Turn that floor into a tread using its own board, even with no boards left in store. |
| Irrigation | Open gutter, fired pipe, open or closed valve | [Isolate a branch](#keep-one-row-watered-during-repairs) for one copper blank. Replace the valve with plain pipe to recover the blank. Use Copper to turn an installed valve. |
| Cover | Reed panel, tile roof | At a brick pier exchange a board and cord for a roof tile or reverse the change. Replace projecting eaves first if the change would leave one unsupported. |

**Primary** confirms the displayed exchange. **Secondary** goes back without changing anything. If another edit commits while you are comparing options, select the part again. A red outline means the proposed exchange cannot go through. Amber marks the first neighbouring part that would lose support. Check the supports, available materials and reserved work. Keep people and companions clear of the part.

Each exchange occupies the original solid cell for the entire operation. The room checks the working face, connected parts, exits, active jobs, stock and both material permissions. A one-use crew placement grant does not permit refitting. Machines keep their separate controls. A gutter needs open space above it, including when it replaces a buried pipe. An installed part on a pinned plan can be changed without rewriting the saved drawing. A part committed to a live assembly remains reserved.

Run `./wildbound/play refit` with a disposable `ORUN_TEST_DATABASE` and a Vulkan display. Open `target/orun-evidence/orun/refit/index.html` to compare the two-client crossing before and after both exchanges. The test restarts the server between the two changes and resends the original command. A duplicate returns the original receipt. The work ledger stores the new part and signed difference under `refit.v1`, including an empty bill for a reused board.

### Shore a beam or take it down

Open chalk with **Z** and leave it on the digging tool. Aim at an installed part and press **Primary** to inspect it. Ordinary terrain still takes one tap to dig. Move around to reach an indicated face. **Secondary** closes the inspection. A sketch spends nothing, and closing it leaves all completed work in place.

Try this on a brick pier with a timber beam reaching sideways and a board floor on the far end. Keep the space under the beam clear, with solid earth at the same height as the bottom of the pier's footing. Have one spare board.

1. Select the pier. Blue marks the original choice, amber the parts that must wait and a green arrow the next action. Red means that action is blocked. The card lists the number of pieces, the first three in order and the exact return for the first one. Parentheses show current stock.
2. To keep the crossing, use **Roll** (middle mouse) to compare supports with the removal order. A green outline in the empty space under the beam offers a timber post. **Primary** installs it for one board. The pier stays in place. Press **Primary** again to recover the pier for one brick. A beam with a valid second support can stay overhead.
3. To recover the prop, rebuild or replace the original support. Inspect the post first. If the beam still needs it, the card includes the beam in the removal order.
4. To take down the span instead, follow the arrows without selecting a prop. Confirm the floor for one board, the beam for two boards and the pier for one brick. Both footings remain. Each confirmation sends one action. Only the keeper's own matching receipt advances the selection.

The chalk offers a post or pier only where one extra component can hold the whole load. Stand where you can see and reach its working face when you open the inspection. Additional supports can be placed by hand. For a structure with more than 32 dependent parts including the selection, start from the outer edge. The simulation covers structural contacts. Flow through a pipe may change after removal. Stop running orders and collect paid batches before reclaiming a station. An edit elsewhere that changes the revision requires another inspection.

Run `./wildbound/play refit` to include both routes in the [workshop comparison](#replace-a-part-in-place). Images 06–12 replay a cross-chunk span from the two-client test. They show the chalk marks and physical blocks. The test reloads the held span and resends the successful command before restoring the pier and taking the structure down.

## Shared workshop drawing

Open the drawing with **Shift + Z** on Orun. Each home has one saved design and one optional shared projection. Try a clay press with two footings at the orchard.

1. Place two footings side by side. Put the press on the second. This takes six soil.
2. Aim at the first footing and press Primary. Aim at the press diagonally opposite and press Primary again. The first part is the pivot. Keep both corners within reach. Blue outlines show what will be saved.
3. Aim at an open face, use Roll (middle mouse) to turn the copy in quarter turns, then press Primary to pin it. At the orchard, try turning the press twice and placing the first footing at east 124, south 384. The second base lands across the chunk seam.
4. Anyone opening the drawing sees the same destination. Each builder sees an arrow over their next reachable part. Aim near a different face to favour it. Press Primary once per part. The card shows free stock and what remains to build. An amber outline means waiting. A red cross marks an obstruction or a restricted face. The projection has no collision.
5. Supply more soil or close the drawing with **Z** and salvage the original press before lifting its supports. Reopen the drawing to continue. Building by hand also counts. Reselect a finished station in ordinary chalk mode to use it.
6. Press **E** to lift the projection. Completed work stays in place. You can pin the drawing again or use Secondary to start a replacement. Secondary during selection backs up a step. Saving a new drawing replaces the previous one.

The server records the author and up to 32 installed parts in a six-cell box on each axis. Each end of the diagonal must be a copyable part. The drawing skips excavation, loose fill, planted beds and valves. Empty station bodies, timber, masonry, gutters and sealed pipe can be copied. Contents, orders and work grants stay at the original site.

A home administrator or a resident with a current public workshop grant can trace, pin or lift a drawing. The grant must cover every selected piece. Each installation checks the builder's current rights, available materials, local support, occupancy and escape routes. Existing matching parts reduce the bill. A different part in the way must be removed separately. Pinning spends nothing and reserves no stock. The plan and paid parts survive restart.

Run `./wildbound/play drawing` with a disposable `ORUN_TEST_DATABASE` and a Vulkan display. Two native clients trace, rotate and rebuild the press, including a restart and repeated commands. Open `target/orun-evidence/orun/drawing/index.html` for five fixed-camera views. The official workshop test in `./wildbound/play work` also changes a resident's grant between two placements.

### Read the material estimate

Look below the remaining parts on the drawing card. **Gather** lists what is missing after using stock. **Batches** counts runs, so four board batches mean four logs for eight boards. **Left over** lists only the extra pieces those runs would make. A short parts bin can still have enough raw supplies to finish the work.

The estimate combines all uses of each material before rounding up. A kiln body and a fired pipe can share a clay batch. Gutter pairs join other demand for boards and cord. A fire consumes charcoal, and the estimate includes any logs needed to make it. Only water already in the service can counts toward firing. The estimate uses hand twisting at two reeds per cord. Collect finished cord from a loft to reduce the remaining bill.

These are hand-work prices. They include supplies set aside for hand use. The carrier still respects reserves. An installed match and a part in the worker's straps have already been paid. An open drawing reserves nothing. The quote assumes access to the necessary tools and excludes new tool installation, work in progress, travel and excavation to level the site.

## Draft a joiner’s shed

Try the [six-log landing](#a-roofed-landing-from-six-logs) without first building a source to copy. Open the drawing with **Shift + Z** and use **Sneak + E** at the first corner prompt or in the preview of a saved drawing. If a projection is already pinned, finish or recall its worker and lift the projection first.

1. Aim at flat ground or an existing bench. The bench stays at the pivot. Release Sneak. **E** moves between deck count, post side, material and turn. **Roll** changes the selected value. **Secondary** cancels the draft.
2. Choose zero to five deck sections. Each adds a footing and a deck for two soil and one log. At zero degrees the walk extends west, with the left posts to the north or the right posts to the south. Rotate in quarter turns. Blue arrows mark two free cells for feeding timber. Keep the blue circle clear for turning. Try moving a post or flipping the frame near a bank.
3. **Primary** pins the plan. Fit one part with each press or use **Secondary** to assign the frame at a work flag. A high panel may need a raised work face or a hand fitting. When the centre of the roof space is hidden by a pier, a clear view of a facing side is enough. A wall across the full view still blocks placement. The keeper always installs the bench. A pin can be placed before funding. The server checks the whole footprint against the workshop grant, including the bench even with zero decks.

| Two-cell walk on level ground | Soil | Logs | Reeds | Spare after processing |
| --- | --- | --- | --- | --- |
| Timber posts and reed panels | 4 | 6 | 6 | None |
| Brick piers and tile roof | 10 | 3 | 2 | One brick and one tile |

**Use a footing twice.** Aim at E124 S385, level +24. Select right posts and keep the two decks to the west. From a flag at E121 S385 the worker can stand on the near footing before covering it with the deck. That gives it the height to install the roof panel above the bench. Fit the other panel from the side and approach the bench from the north. Both roofs give the same 20-second dry cut when the lane is clear.

**Change materials in place.** Lift the timber plan. Remove the panels and four posts. Keep the bench and walk. Aim at the bench with the brick version to reuse five parts. Gather six soil. Set one new footing and use it for a press. Press four bricks and reclaim the press. Use three bricks to set a splitter, split the fourth into three tiles and recover the splitter. Lay the second footing, fit both piers and put down the seated tile before extending the roof over the bench. The rebuilt site frees six boards and two cords and leaves one brick and one tile.

Run `./wildbound/play landing` with a disposable `ORUN_TEST_DATABASE` and Vulkan. Open `target/orun-evidence/orun/landing/index.html` for seven fixed-camera renders of the two-peer exercise. The room restarts during the first delivery and after the change of materials. Both peers check the final blocks and retrying the pin preserves the stock.

## Fit a span to the banks

Open the drawing with **Shift + Z**. Press **E** at the first corner prompt or while previewing a saved drawing to start a timber span. If a drawing is already pinned, finish or recall its worker and lift it first.

- **E** selects the next field in brackets. **Roll** (middle mouse) cycles the value. Choose a length of 3–9 cells, a rise of 0–2 cells, a support spacing of 1–3 cells, the base material on raised spans and a quarter turn.
- Aim at the near bank or at an existing post to reuse it. **Secondary** cancels the draft. **Primary** pins it and replaces the one shared drawing. A plain re-pin keeps the original author. The builder who saves a changed design signs the new version.
- The first post is one step above the bank. Each metre of rise adds a supported tread before the level crossing. Both ends bear on the ground. Each floor board can reach one support beside it. Raised supports use timber by default. A footing saves one board per raised support and costs two soil.
- A red cross on a leg can mean it has no ground beneath it. Shift the spacing, shorten the crossing or close the drawing and prepare the ground. You can leave an unfunded drawing pinned while you gather materials. Fit parts by hand or [assign a worker](#build-a-walkway-together). At the high end, leave a raised landing or add steps down.

Try five cells starting at east 124, south 386, turned 90° towards north. Cut one cell of soil at east 124, south 383. Set the rise to one and select footings. At spacing two the third footing lands in the hole. Spacing three crosses the gap with two footings and two floor boards. The bill drops from six soil and five boards to four soil and five boards. If the first post is already in place, only four boards remain to fit.

The server compiles the same four part types for each site. Saved version 2 spans must reproduce the exact ordered parts before the crew can resume. Version 1 tracings keep their original size and layout. Changing the drawing leaves all installed pieces in place. Clear conflicting pieces separately.

Run `./wildbound/play span` with a disposable `ORUN_TEST_DATABASE` and Vulkan. Open `target/orun-evidence/orun/span/index.html` to compare the two support patterns and the completed walk. The two-client test also covers a server restart, a rotated copy, unloaded and protected cells and a nine-cell assignment with a paid far end.

## Build a walkway together

1. Pitch a [supply flag](#haul-to-the-flag) at east 121, south 382. A resident can dispatch Wedgeknuckle inside the public survey. The home administrator dispatches in a private room. A workshop grant lets another keeper install parts by hand. It does not confer control of the worker.
2. Build two footings at east 124, south 385 and 386. Put a deck on the second one. You need four soil and one log. Open the drawing with **Shift + Z**, trace from the first footing to the deck and rotate twice. Pin at east 124, south 384.
3. While the drawing is pinned, stay within reach of the pivot and press Secondary (right mouse or left trigger) to send Wedgeknuckle. The flag covers eight cells on each horizontal axis and three vertically. Leave the flag column free. Other flag jobs must finish first.
4. Start with an empty store. Close the drawing and salvage the old deck and its two footings. Open the drawing to follow the work. A keeper can stand on one proposed footing while the worker picks a different one, then step away and fit the skipped one by hand. An installation by hand immediately crosses that part off this job. Dismantling a finished part does not order a replacement.
5. A purple outline with two straps shows the one load already paid for. It leaves the remaining bill at pickup. Amber arrows lead to the work face and green arrows lead home. The worker tests both walks before withdrawing anything, checks support and clearance at every stroke, then returns to the flag. For high work, add a stair to a dry work face beside the target at its height or one cell lower.
6. Press Secondary again to recall the worker. This releases the site immediately. Supplies return to stock on arrival at the flag. To collect a returning load early, stand alongside the worker and press Secondary again. If the soil bin filled up, spend soil and collect the held load. A worker returning empty can be released in place. Lift the drawing with **E** after the assignment ends.

Wedgeknuckle can fit footings, decks, posts, beams, stairs, panels, floors, piers, lintels and roofs. Fit machines, gutters and pipes by hand. Automatic trips respect the [manual timber reserve](#workshop-orders). A missing material or blocked approach can delay a part without stopping other reachable, funded work. If a route closes after pickup, clear the route or recall the load. The worker does not take another load while carrying one.

Run `./wildbound/play assembly` with a disposable `ORUN_TEST_DATABASE` and Vulkan. Open `target/orun-evidence/orun/assembly/index.html` to compare six views from the two-client test. It interrupts the last deck strike before commit, restores the order and exercises a second restart during recall. A separate run fills the soil bin before return and retries collection. A five-part masonry test removes one pier after the worker picks up the lintel brick. The worker waits through a restart, fits the lintel after the repair and returns with the stock balance intact. `./wildbound/play work` checks the last reserved log against both the kiln and the worker.

## Workshop orders

Take out the chalk (**Z**) and aim at a station you have installed. Select **Drying rack** for cord, **Bench** for boards, **Kiln** for charcoal, **Pipe** for sealed pipe or **Copper** for copper blanks. The last three all use the same kiln. A chopping block still works by hand.

| At the station | Action |
| --- | --- |
| Primary, no order | Queue one pair at a drying rack. At a bench or kiln start or collect one manual batch before ordering. |
| **E**, no order | Order two pieces, even if the ingredients are missing. |
| Sneak and **E**, no order | Keep four finished pieces on this station's rack. |
| Primary, order active | Move all finished pieces from the rack to shared stock. This frees space for the next batch. |
| **E**, order active | Stop ordering. A paid batch finishes and any pieces already made stay on the rack. |
| Middle click, order with another batch to fund | Rush the next pair. Click again to cancel the rush. |
| Sneak and middle click | Set aside ingredients for hand work across all stations. Repeat to release them. The selected chalk tool chooses the reserve. |

The order requester manages public orders within the [survey](#public-workshop). In a private test room the owner manages orders. The card shows rack contents, time remaining or the first missing supply. A kiln can only run one recipe at a time. Stop it and collect its output before changing recipes or removing the kiln.

Each station takes only the next batch from free shared stock. A reserved bridge log stays with the builder. Pipe firing uses water from the cistern can and leaves the hand jug alone. Finished pieces wait on the rack until collected. A full rack consumes nothing.

**Which station gets the last log?** A lone order can start immediately. When orders compete, the next workshop tick serves rushed pairs first. Within each group it favours the oldest order since entry or last funding. Clearing a full rack puts it back in line. World coordinates break ties. A blocked kiln, an unventilated or uncovered drying rack and an order short of another ingredient all pass the turn. Funding clears the rush. A rush never interrupts a paid batch. You can still change priority and reserves while Wedgeknuckle waits for a pickup.

**Keep supplies for hand work.** Use the same middle mouse binding as chalk sampling. The card shows what you can set aside or release. At a busy kiln, choose the reserve by cycling the chalk tool. The rush control always targets the actual order.

| Selected tool | Shared minimum for manual use |
| --- | --- |
| Drying rack | Two reeds for one twist at the rope peg |
| Bench or Kiln | One log shared by both tools |
| Pipe | Two clay, one water in the cistern can and one charcoal |
| Copper | Two ore and one charcoal |

Keeping both kiln recipes in reserve protects two charcoal. These settings survive dismantling and restart. They limit automatic orders, including rushed ones, even when a delivery is waiting. You can spend the stock directly on a manual batch or a building. The next harvest replenishes the minimum before orders draw again.

Try ordering four boards with an empty timber bin. Prune a coppice, then watch the bench use one log at a time. Clear the feed lane and cover the bench to speed up the remaining work. A blocked kiln stops its clock until both cells above it are clear. Orders run on the active workshop clock while the room is on Orun and survive restarts. Time spent with nobody present does not produce new batches.

The two-peer run in `./wildbound/play work` gives two empty kilns one salvaged log. The keeper builds a deck with the protected log, dismantles it and reopens the world. Replayed commands preserve the reserve and priority. Releasing the log funds the rushed kiln. A second contest gives the older order the log. The run also collects from both racks, retries a lost collection receipt and restores the same paid order after restart.

### Supply a drawing from workshop racks

Pin a drawing that needs a post, beam, stair, floor or panel. The card counts finished boards and cord within the flag separately from shared stock. These counts describe the racks before a route check. **Secondary** still assigns stock alone. **Sneak + Secondary** lets Wedgeknuckle fetch missing pairs from [existing orders](#workshop-orders) during this assignment. It never starts a saw or spends reeds to make a pair.

The worker fits reachable parts from stock first. When a part has a usable seat and lacks boards or cord, it compares the outward and loaded walks to each ready station. The shortest round trip wins, with world coordinates breaking ties. Watch the blue path to the station and the amber return to the flag. One reserved pair reduces the gathering estimate. Loose stock increases only on delivery.

Before pickup, fitting the last part by hand or returning enough material frees the rack. Secondary cancels an empty trip. Once loaded, stand beside the carrier and press Secondary to accept the pair and end the assignment. A normal return keeps the original drawing job and checks the remaining parts again.

Run `./wildbound/play supply` with a disposable `ORUN_TEST_DATABASE` and Vulkan. In `target/orun-evidence/orun/supply/index.html`, compare six views of a nine-board crossing. Six loose boards and two pairs from a bench leave one spare across a server restart. The loft test reclaims a panel before pickup and spends the cord again during the return walk.

### Haul to the flag

1. Take out the chalk with **Z**. In Dig mode, aim at firm ground and press **E** to pitch the supply pile. Try east 121, south 382. Wedgeknuckle works within eight cells of the flag on each horizontal axis and three vertically.
2. Use the station tool to order cord, boards, charcoal, sealed pipes or copper blanks. Aim at the station again and press **Sneak + E** while the order is active. An authorised dispatcher can send the worker even before the ingredients arrive. An existing footing job must finish or be cancelled first.
3. Look down with chalk out. Blue arrows lead to the rack. Amber arrows lead home. Give the worker two clear cells of height and steps no higher than one cell. Leave a third clear cell where a [board pair has to turn](#open-a-turn-by-the-saw). A red cross marks a blockage or the worker when no route can be identified. Clear both the rack and the flag.
4. Wedgeknuckle checks the round trip before lifting a pair. The rack loses two pieces at pickup. Shared stock increases only when the worker reaches the flag or hands the load to you. A two-piece order sends the worker once. A four-piece order sends it twice, then the station keeps restocking. A stopped order can send only its remaining finished and paid pairs.

The rack is reserved during the job. To end a delivery, aim at the ground in Dig mode and press **Sneak + E**. Before pickup this releases the rack and leaves production alone. After pickup stand alongside Wedgeknuckle on solid ground, at most one step above or below it, to take the pair into shared stock. A handoff ends the remaining trips. The original station order can still be stopped separately.

Run `./wildbound/play freight` with a disposable `ORUN_TEST_DATABASE` to exercise the cross-chunk kiln route with two peers. The test seals the way home, blocks the flag, restarts in transit, interrupts a delivery before commit and retries a handoff. Voxygen replays five snapshots through Vulkan in `target/orun-evidence/orun/freight`.

### Open a turn by the saw

Two boards ride crosswise on Wedgeknuckle. It can reverse through a two-metre opening. At a right angle it tips the pair up and needs three metres. A bench can load from either axis. The worker looks for another accessible side before it takes a pair. These rules cover deliveries to the flag, orders from a pinned drawing, direct beam deliveries, public repairs at Broken Arch and [pack animals on the river](#restore-a-pack-trail). Cord, charcoal, sealed pipes and blanks fit the ordinary opening.

Try it in the starter clearing with eight boards, two cord, three soil and one log. Use a fresh layout at **24 m**.

1. Pitch the flag at **120 east, 385 south**. Set a bench at **124 east, 385 south**. Queue two boards.
2. Put two posts one above the other at **122 east, 385 south**. Project a reed panel toward the bench at **123 east, 385 south, 26 m**.
3. Pack one soil block against each of the north, east and south faces of the bench. Leave the west side open. After the bench finishes, stand on the south block so you can see the bench. Aim at it and press **Sneak + E**. There is room to stand at the west face but no room to swing a pair. The boards stay on the rack.
4. Move to **126 east, 384 south** and reclaim the north block at **124 east, 384 south**. Watch the blue approach change. The worker can now take the same order from the north. Keep clear until it delivers.

If someone closes the last turn **after pickup**, Wedgeknuckle sets down the pair, tries a backward step and waits. The red outline identifies the low block. With the chalk out, try lifting the panel to **27 m** on a third post, or clear a straight lane. The preview checks the proposed edit against the current order. The worker keeps custody throughout, even after a restart. Stand beside it and take the pair by hand if you prefer.

Run `./wildbound/play turn` with a disposable `ORUN_TEST_DATABASE` and Vulkan. The two-peer trials rebuild a workshop bay, a farm lane and the approach to Broken Arch during delivery. They check that the same cargo resumes after a restart. Inspect the seven workshop poses and the two public stops in `target/orun-evidence/orun/turn/`.

## Extend a timber span

A timber post or brick pier carries a floor one cell to the side. A beam between the two lets you reach one cell farther. Use the chalk after splitting your first boards. Select **Beam** after **Post** and aim at the side or top of either column. Primary fits the beam for two boards. A second beam needs a column of its own. Floors can sit on a beam or alongside it. A roof panel can sit above the beam or project one cell beyond it.

For a direct delivery, try this small bay near the orchard.

1. Pitch a [supply pile](#haul-to-the-flag) at east 121, south 382. Build a bench at 124/385 and use **E** on it to [order two boards](#workshop-orders). The order can wait for its log.
2. Stack two posts at 124/382. Aim at the west face of the upper post with **Beam** selected. The outlined cell at 123/382 is the proposed span. Press **E** to dispatch Wedgeknuckle. Only the owner dispatches the worker. Leave a dry approach to the side of the span, level with the beam or one step lower. For a taller bay build a raised working platform first.
3. Follow the blue arrows to the bench, amber arrows to the work face and green arrows back to the pile. The preview prefers reachable benches, then ready boards, a shorter complete walk and finally world coordinates. If the route is blocked, clear the marked lane. Replace a missing support before the next tap.
4. Wedgeknuckle lifts one pair even from a full rack. The two boards stay on the animal until the third tap settles. No spare boards are needed. The bench is available again during the return walk. Before installation, use the same recall and handoff controls as a [delivery to the flag](#haul-to-the-flag). Stopping the empty return leaves the beam intact.
5. Fit a floor at 122/382 at beam height for one more board. To move the bay, remove the floor first, then the beam, then the column. Salvaging an intact beam returns two boards. A supported floor prevents removing its last bearing.

Run `./wildbound/play frame` with a disposable `ORUN_TEST_DATABASE`. Two peers start with an unfunded bench and empty board stock at dispatch. They lose a support in transit, interrupt the installation before commit, resume after a second restart and retry salvage. Open `target/orun-evidence/orun/frame/index.html` to compare the fitting with the saved beam from the same viewpoint. Five Vulkan views use the recorded terrain and worker snapshots. Four separate Foundry studies show the boards, charcoal, fired pipe and copper loads.

## Portable cistern

Build one lined cistern before bonding with Dewgullet. On a listed world, use a [public workshop](#public-workshop) with timber rights. The coordinates below describe one placement on the starter terrace. The survey must include the service approach and avoid protected ground. The starter elbow fits either the tank or the fixed trough at A. If it is in use, empty and pack that trough or [make a second elbow](#copper-and-isolation-valves). The wild colony's plate tank has a separate water supply.

1. Keep one unreserved orchard log and dig two loads of soil for the lining. The level site east 120–123, south 384–387 near the pump fits the 4 × 4 pattern. Leave the work space at east 122, south 388 clear.
2. Press **Z** and cycle four times from dig to cistern. Aim at the ground at east 121, south 387 with the default south-facing outlet. The blue outlet sits next to the copper socket. The orange inlet is one cell east. The white outline marks the service side. Middle-click to rotate. Move the aim to shift the pattern, put away the chalk to cancel or left-click to build.
3. With the cistern tool selected, press **E** at C by the reed pool to fill the kit's two-unit can from the running spring. Return to the service side and press **E** to pour. Repeat for the second load. The room saves the can separately from the emergency jug. The inlet turns red at the bearing limit. Excess water leaves the system as measured spill.
4. Left-click at the inlet to irrigate reachable dry rows. Each wet row costs one unit. Water already carried in the emergency jug has priority. At night the spring branch serves the lower row first, then the connected tank supplies any reachable shortfall. During the day a working Dewgullet can pump surplus at A. Lifting costs an extra second per unit per metre.
5. Pause a working carrier so it will leave the tank empty. Pour any water left in the can, then use **Sneak + E** once per unit to drain. **Sneak + left-click** on the empty tank returns the log and two loads of soil and frees the elbow. The platform remains in place.

For the raised version, pack a layer of soil across all 16 cells from north to south before building. Replace the ordinary fill at east 122, south 387 with a two-soil footing to split the load across two seats. Empty mass is two units and each unit of water adds one. Each seat can safely take five. The raised platform costs 16 soil, or 17 with the footing, in addition to the lining.

| Placement | Head at the beds | Peak per seat | Stored from 4 | Rows watered | Drained | Spill |
| --- | --- | --- | --- | --- | --- | --- |
| 24 m | 1 m | 5 | 3 | 1 | 2 | 1 |
| 25 m | 2 m | 5 | 3 | 2 | 1 | 1 |
| 25 m with footing | 2 m | 3 | 4 | 2 | 2 | 0 |
| 24 m facing north | Disconnected | 5 | 3 | 0 | 3 | 1 |

The buried line has one socket at east 121, south 388. Place the outlet beside it or [build a run](#gravity-and-fired-pipe) from another site. An unconnected tank still stores water. To test the same footprint facing north, rotate twice and aim at east 122, south 384.

Run `./wildbound/play tank` with a disposable `ORUN_TEST_DATABASE` named `wildbound_test...` and an X11 Vulkan display. Open `target/orun-evidence/orun/tank/index.html` for four hauled-water layouts and a fifth fed by [roof runoff](#catch-rain-from-a-roof). Two automated peers use real room commands after admission. Their positions are scripted. The trial checks native blocks, unloading, restart, command replay and a second installation. The braced rebuild also releases water at dusk and reopens with the same balance. The roof trial restarts halfway to the first measure, waters one row and then removes the gutter during a storm. A separate listed-world trial shares the kit across two residents and withdraws the grant. The report renders saved states with the Voxygen terrain pipeline, without the HUD.

### Check a cistern against a workshop

With the cistern tool out, move the proposed kit beside an existing station. Red outlines mark each rack that would lose its crosswind and each bench that would lose its dry cutting rate. The card counts each affected station once. A second open lane can save the layout. Move or rotate the kit to compare. You can still build if you prefer the water connection.

Empty the tank and can to see the reverse preview. Green outlines show which stations would regain service if you packed the kit. A rejected placement leaves the stations unchanged.

Try the [reed loft](#build-a-reed-loft) at east 124, south 385. Before ordering, raise the 4 × 4 site to its west with 16 soil. Start drying and build the cistern at east 121, south 387 on the raised platform. Its rim closes the west opening. After eight seconds of drying, the rack still owes twelve seconds however long the rim stays there. Pack the kit to finish the same pair. A restart preserves the paid reeds and remaining time.

The bench has a different tradeoff. Losing either its turning space or its feed lane changes only the remaining work. After eight seconds under cover, the twelve seconds left at the dry rate become eighteen at hand speed. Six seconds at that speed leave eight seconds when the lane opens again.

The station keeps its original workshop entry. A separate `service_revision` points to the cistern edit that last changed the clock. The next production entry supersedes that reference. No extra workshop bill or terrain block is written for a rate change.

### Catch rain from a roof

A downpour can fill the cistern while it stops an open drying rack. Use the same gutter sections that carry water downhill. Try this at the **24 m** placement above.

1. At an idle bench, use Gutter to bind two boards and one cord into two sections. Keep one for another eave.
2. Pack soil at **124 east, 385 south** and set the gutter on it at **25 m**. It should sit just outside the middle of the east rim. Leave the drop into the basin clear.
3. At **125 east, 385 south**, stack two posts. Aim a reed panel at **26 m**, one step above and beside the open gutter. Read the light-rain estimate on the chalk card before placing it. For a tiled eave, give the tile a masonry seat.
4. Select the cistern to check the exposed area and time to the next measure. A reed panel gives one measure per minute in light rain, a tile gives two. Heavy rain doubles both. Each exposed column feeds at most one gutter. A ceiling shades the lower roof. Removing a gutter stops its stream.
5. Left-click at the inlet to water the beds. A higher roof fills the tank without increasing the outlet head. An unbraced tank still stores three measures. A footing under the inlet raises that limit to four. The service can keeps its share of the four spaces. Excess rain runs out through the wash and counts as spill. Take down the gutter before draining a tank in a storm.

Each side accepts a gutter just outside either middle rim cell, one to three steps above it. The roof must be exactly one step higher and share an edge in plan view. Only the common build feeds this kit. A private roof can cast shade. A saved partial measure resumes on the active workshop clock.

### Keep a freight lane dry

Try a second layout in the starter clearing, away from the cistern. Bring boards, cord, soil and two uncut logs. Set the crew flag at **120 east, 385 south** and put a bench at **124 east, 385 south**, both at **24 m**.

1. Bind two gutter sections at the bench. Stack two wooden posts at **122 east, 387 south**. Project one reed panel north from the top post at **122 east, 386 south, 26 m**. Read the landing on the work card before building.
2. In rain, queue two boards and send Wedgeknuckle to collect them. The empty animal can walk through the blue diamond at **122 east, 385 south**. The loaded animal prefers a dry side lane. If the only way through is wet, it hesitates one beat and carries on with the same load.
3. Order a second pair. While the animal is carrying them, pack soil at **121 east, 386 south** and place a gutter on it at **25 m**. The falling stream disappears. The return trail now crosses the short lane. Reclaim the gutter to bring the drip back.

Only an exposed projecting panel or a projecting roof tile sheds a stream. It lands one cell beyond the lip on a solid tread two to five steps below. A clear gutter one step down beside the panel takes the water. To store it, position the gutter over a valid cistern inlet as above. A roadside gutter alone adds nothing to stock.

Look for a wild grazing patch under the ledge. Young grazers prefer nearby cover in rain until hunger takes priority. The sheltered patch loses its rain growth bonus. A drip makes an exposed patch less attractive even to adults. Building a roof does not spawn a family.

Run `./wildbound/play eaves` with a disposable `ORUN_TEST_DATABASE` and Vulkan to compare the same pickup after a restart, with the new support, and with the gutter. Find the three views under `target/orun-evidence/orun/eaves/`.

## Gravity and fired pipe

For a two-section run, move the raised footprint two cells north to east 120–123, south 382–385. Face south at east 121, south 385, height 25. Brace under the inlet at east 122, south 385. Keep the service side at east 122, south 386 free. Lay sections at east 121, south 386 and 387, both at height 24. The same tank can now supply one row or two depending on how you cross that drop.

| Chalk tool | Aim at | Batch |
| --- | --- | --- |
| Gutter | Idle bench | 2 boards and 1 cord make 2 open sections |
| Kiln | Press | 2 soil make 2 clay |
| Kiln | Top of a footing | 2 clay and 1 log install a kiln |
| Kiln | Idle kiln | 1 log yields 2 charcoal in 15 seconds |
| Pipe | Idle kiln | 2 clay, 1 charcoal and 1 water from the cistern can yield 2 sealed sections in 20 seconds |

Use the primary action for each recipe. A cold kiln needs 10 extra seconds. Leave two clear cells above the fire. Building over that opening pauses the paid batch. Clear it to resume. Use either kiln tool to collect the result before dismantling. Heat lasts for 60 seconds after the batch finishes, including time spent waiting for collection. The kiln only advances with the workshop clock. Keep the spare charcoal for the next firing.

Start directly in front of the outlet. Sections can turn at right angles and change height by one cell per step. End beside the copper socket. Keep an open gutter uncovered and level or descending. Every drop in an open section costs head. A sealed pipe can dip and climb back to the remaining head. A fully sealed run also carries pumped water back to the cistern. Where runs branch, the tank prefers more reachable rows, then a pump connection, then fewer sections.

Check the connected rows on the cistern tool. Pour water at the inlet and irrigate. With gutters on the lower ground, only the first row gets wet. Dig out a section to cut service and recover that section intact. Replace both gutters with fired pipe and use the inlet again to reach the second row. Packing the cistern leaves the run in place.

`./wildbound/play work` includes a two-peer trial of this route. Four lifted units pay for one firing and two irrigated rows with one unit left in storage. The trial obstructs the vent, restarts, retries the payment, resumes the job and reopens the finished pipe.

## Copper and isolation valves

1. Look for the vertical green veins on the outside faces of Spring Cut, east 342 and 345, south 246, heights 42–44. With chalk away, use **Interact** on a green block. Each of the six cells contains one piece of ore. Backfill returns the host rock. The prompt distinguishes spent rock from fresh ore even after reopening the world.
2. With **Z** out, cycle to Copper. Aim it at the vented kiln and use the primary action. Two ore and one charcoal make two blanks in 25 seconds, plus 10 seconds if cold. Collect the batch with Copper or Kiln. The spare charcoal from firing the first two pipes can pay for this smelt.
3. Use Copper on an idle bench to bend one blank with one cord into an elbow. One extra elbow allows the fixed trough and the portable tank to coexist. The cistern preview counts free elbows. Packing either installation frees its fitting. Keep the other blank for the line.
4. Aim Copper at a sealed section and fit the blank. The valve starts open. You can also place a new valve with one blank and one pipe. Turn a green valve to stop flow or a red one to resume. The tank checks for a working bypass. A closed valve costs no water and uses no fuel. Digging it out returns the pipe and blank once. Sample either colour to select Copper again.

A carrier first waters available rows, then lifts surplus into the connected tank, then puts any remainder in the trough. The service can reserves its share of tank capacity. At night gravity covers the rows it can reach and the trough can finish the rest. Both respect the hand jug. Try a low run with one unit in each store, then close the valve and compare the night forecast at the trough.

### Keep one row watered during repairs

With **Z** out, aim Copper at a valve, try a new section or point the digging tool at an installed line. For an exchange, hold **Sneak** and press **Roll**, then use **Roll** to cycle through fittings. Compare the reachable rows and pump link before pressing **Primary**. Use **Secondary** to leave the exchange. The chalk shows one proposed edit on the current line. Wait for shared edits to arrive if the route is missing.

Cyan traces the proposed working route. Amber marks disconnected sections and red marks a closed valve blocking the route. A branch can lose its pump connection and still supply water by gravity. The row count shows reach. The next pour also accounts for tank level, rows already watered and water set aside in the jug. Editing a pipe never releases the water.

1. Face the raised cistern south with the outlet at east 121, south 384, height 25. Brace below the inlet at east 122, south 384 and keep east 122, south 385 clear. Fire two pairs of pipes and smelt two blanks. Four lifted measures cover the two firings and both rows.
2. Lay three sealed sections at east 121, south 385–387, height 24. Preview a closed valve in the middle. Both rows would lose service. Fit an open valve instead. It uses the pipe in place and one blank.
3. Lay three uncovered gutters alongside at east 120, south 385–387, height 24. Aim Copper at the open valve. Closing it takes the water around the shut section through five sections in all. The drop in the first gutter costs one row of reach.
4. Close the valve. Check the middle gutter with the digging tool. Removing it stops all flow until you return it. Release one measure at the inlet with the bypass intact. The second row stays dry.
5. Exchange the closed valve for fired pipe to recover a blank. The pump reconnects. The last measure now reaches the second row. You can recover the three gutters or leave the bypass ready.

Run `./wildbound/play service` with a disposable `ORUN_TEST_DATABASE` and a Vulkan display. Open `target/orun-evidence/orun/service/index.html` to compare the four steps. Two clients check the same terrain after repair. The trial also checks a lost acknowledgement across restart, a covered pipe, stale work and a refused exchange. Voxygen compares forecasts against committed tank states before rendering the views.

## Building together

One work site and one Wedgeknuckle are available per room. The worker keeps its ID when the host packs and moves the site. This helper is available without a capture encounter.

1. Fell the orchard tree. Stand at east 122, south 384 and dig out the top soil at 124/383 and 124/384. Leave 124/385 intact.
2. With **Z** chalk in dig mode, aim at the top of firm ground near 121/382. Press **E** to pitch the flag. The host can continue alone or grant one invited player access in **Settings → Networking → Invite a visitor**. Check the short player ID and pile coordinates before granting. This permits one footing and one deck within eight cells on each horizontal axis and three vertically. Digging, packing earth, dismantling and moving the site stay with the host.
3. Switch to footing, stand near 122/385 and aim at the top of the ground at 124/385. Press **E** to spend the two soil loads on an order. A visitor spends the footing allowance on placement or order. Wedgeknuckle fetches the sacks from the flag and carries them across the seam. It needs a dry path with two cells of headroom, steps no higher than one cell and a level space beside the work. Move out of the way and watch for three blows. Only the finished footing bears weight. Switch to deck and left-click on top to spend one available log.
4. Revoke the grant in Networking to pause a visitor's order. Losing the host connection ends the grant. Reopening keeps the worker, cargo and progress. Grant the same visitor access again to resume, or press **E** as host to take over. The chalk shows a blockage, a terrain check or a permission pause. Wedgeknuckle can finish an authorised order while everyone explores elsewhere. Work resumes when the route is usable and permission is in place.
5. The host or the authorised issuer can **Sneak + E** to cancel unfinished work and refund the two loads once. The visitor's spent allowance stays spent. With no pending job the host can **Sneak + E** near the flag to pack up. The footing and deck remain until dismantled by hand.

With the disposable test database above and an X11 Vulkan display, run `./wildbound/play crew`. Open `target/orun-evidence/orun/crew/index.html` for six offline Voxygen frames. The test uses two TCP peers after admission, positions them at the site and advances the worker clock. It checks withdrawal, refund and retry, revocation during transport, restart, occupied and unloaded terrain, host takeover, a race for the last log and recovery of both clients' collision grids. The gallery reads the saved poses and edits from that run. It omits players and HUD.

## Construction recovery

Wedgeknuckle needs a way out after placing a footing. If the new block would close the last exit for a player, carrier or builder, clear another path. The worker keeps its cargo and waits. The next tap checks the site again.

A cancelled order cannot resume construction. The ordinary shared store has no gameplay limit. A room with a finite soil store uses the optional `fill_limit` on its `orun_stock` soil row. If fewer than two spaces remain, the flag keeps one pending return with the original worker and unit ID. Soil stays reserved before pickup or on the worker after pickup. The target is released. Use the hand tool to spend soil, then press **E** with the chalk out to retry the return as host or authorised issuer. Replaying an earlier request returns the original decision.

Run `./wildbound/play recovery` with the disposable database. Two local peers enter after admission. The test copies one reservation to independent campaigns so the original order, worker, job and stock are identical. It drops the room writer without a shutdown checkpoint after pickup or arrival. For the final action it rolls back after SQL writes or discards the committed result before the game thread can publish it. The original clients disconnect and two new connections check the recovered room.

The installation runs include a second series with an unloaded chunk and a temporary low doorway around the worker. Cancellation runs fill a two-load store by digging, retry with one free space, then make room for both loads. Compare the decisions, command hashes, cell edits, inventory and worker IDs in `target/orun-evidence/orun/recovery/trials.json`. The test runs the game writer and PostgreSQL locally. It simulates the failure boundaries without restarting the database.

## Four-keeper replay

Run `./wildbound/play replay` with a disposable PostgreSQL database in `ORUN_TEST_DATABASE`. Use a database named `wildbound_test...` with the default public schema and permission to create test schemas. The replay uses the hosted room ledger, four scripted loopback clients after admission, and three isolated copies of one save. They share the same 90-second incubation deadline.

The work flag is at east 257, south 293. Wedgeknuckle carries two prepaid loads to the opposite bank. The host closes the sluice at the midpoint. Check that the worker waits in the flooded cut with the same cargo through shutdown, hatching and restart. The guest teaches the child and the host drains the cut. The builder can now finish while the child takes the night shift.

The first two runs keep the crossing loaded. The first resolves every carrier tick and the second follows the nearest of four keepers as they separate and regroup. The third repeats the mixed schedule, unloads the crossing after pickup and only reloads it to check the installed footing. Compare stock, worker position, reservations, owner IDs, the birth, the completed footing, receipt order and the ticks of each change in `target/orun-evidence/orun/replay/comparison.json`. The simulation runs at 30 steps per game second. Timing includes the queue round trip, clock handoffs, periodic database checkpoints and game-thread publication. It excludes rendering, room startup, the suspension wait and the scripted commands between timed steps.

## Terrain recovery

The Spring Cut silt ridge loads from the room joint. Peers compare the exact package and protocol on login. A restart must match the current publication and landing packages.

The server sends the terrain verification plan on entry and after ledger recovery. For the version 6 map it covers 59 sets of cells in 19 chunks and takes 9,082 bytes before transport compression. Each settlement snapshot selects the expected SHA-256 digest for each set. These chunks use lossless terrain encoding so the client can check paint as well as collision. All changes still arrive through native block or chunk messages.

A free edit adds a separate record for a four-cell-high band of its chunk. The latest material at each changed coordinate, including empty air, is checked against the native terrain. The room restores these cells after generation and terrain persistence, and advances visible revisions after loaded collision agrees. The campaign ledger stores signed soil and timber changes with each operation.

For a portable cistern, each client derives an additional digest per affected chunk from the installed recipe, water and revision. A retired footprint expects empty cells until the next edit. Excavated air beneath a tank stays in the work history and becomes visible again when the tank is packed.

A mismatch pauses new settlement edits. Normal block updates have 400 ms to catch up. If a nearby loaded chunk is still wrong, the client requests it again. One repair can use one of the two request slots per tick, subject to the usual limit of twelve pending chunks. A failed request can retry after three seconds. Unloaded chunks use normal streaming. At the orchard both sides of the crossing and the route must be available. Operating the spring requires its handle and all nearby loaded reaches to match.

Enable `ORUN_TRACE=1` with `RUST_LOG=warn,wildbound_client=info` on each Voxygen client. The `orun client orchard` entry records the local tick, role, campaign epoch, revision, tree state, shared timber and server route. The `visible=true` transition means both native chunks match the snapshot and the server has measured the route. It checks local terrain data before rendering. Use the two client windows to confirm the rendered scene. The `visible=false` transition also occurs when the crossing leaves the verification radius. Check the server unload trace separately. The `orun terrain refresh` entry identifies a requested replacement.

## While the room is empty

A listed [official world](../signin/README.md#official-worlds) with a pinned worker starts before its first resident. Its live simulation continues through an empty night. The saw can finish a prepaid order and Wedgeknuckle can carry the boards to the flag. The workshop test advances the clock past nine hours, checks that the same instance is still active and reconnects to collect the new stock count. The eight-hour catch-up limit still applies to suspended work after actual downtime.

In private rooms the last eligible member leaving starts 90 seconds of grace. If the process dies without saving that deadline, the last committed heartbeat starts it. A clean shutdown can end grace early. The first eight hours after suspension count toward assigned irrigation, bed drying, cistern releases and reversible wash at Spring Cut. A visitor, a failed join or a background transfer cannot restart the allowance. New damage, wild departures, player movement and construction stay paused while the room is empty. Work with everyone elsewhere in a live room continues as usual.

The server records its time of day and day length. It advances the sky through the full absence, including time beyond the work limit. Day and night carriers keep their own cargo. They follow the saved terrain and respect blocked routes, unspent water in the hand jug, feeding costs, lifted head and tank capacity. A change of shift, drying bed or completed delivery can wake an idle task. The first tick of an old save without a solar sample uses its saved light phase until the server supplies a time.

Each absence has a persistent ID, cutoff and cursor. PostgreSQL commits the water balance, event receipts, worker state, wash and cursor together. A worker that wakes just to transfer a companion settles work up to that point and leaves the original window open. A returning resident sees the settled room. Incubation uses its own absolute deadline even beyond eight hours. The child needs teaching before joining a shift.

Run `./wildbound/play away` with the disposable `ORUN_TEST_DATABASE` described below. Inspect `target/orun-evidence/orun/away/shift.json` for every event in a twelve-hour absence and `gardens.json` for the comparison across 1,000 seeded gardens. The reference steps through each minute at 30 Hz. The suite also checks recovery at 89 and 91 seconds, a failed ownership checkpoint, a resident crossing dusk and a day-long incubation. Long absences use dated test records. The playable clutch still lasts 90 seconds. The 60-unit pump with finite fuel is a rate calculation in the tests. The playable portable tank holds four units.

## Concurrent workshop edits

Run `./wildbound/play crowd` with a disposable local PostgreSQL database named `wildbound_test...` in `ORUN_TEST_DATABASE`. Keep enough file descriptors available for both ends of 128 loopback TCP connections.

Each wave sends every request before handling the first one. Groups of 32, 64 and 128 residents dig the same cell within their survey at one revision. Each wave uses a fresh cell. The ledger must grant one unit of soil, reject stale edits and replay the winning receipt without a second credit. A busy sender retries with its original ID. Every client must see the same revision, stock and changed terrain. The test counts 224 durable results across 128 distinct actors. It prints retries and time from the first send to convergence, excluding the duplicate submission and shutdown.

This fixture opens native game streams and runs the room, terrain publication and PostgreSQL writer after admission. It supplies resident identities and drives the server loop in the test. It excludes JoyID, character loading, full world simulation, rendering and WAN delay. These timings measure one contested edit, not a sustainable population.

A local run on 2026-12-19 used a Ryzen 9 7950X3D, PostgreSQL 18.7 and Node 26.15.0. The [service test](#hosted-home-recovery) enrolled new accounts in batches against one listener. Its timer starts after generating login proofs and ends after ticket consumption. The independent game test sends one edit from every connected peer at each size.

| Residents | New tickets | Enrollment through consumption (ms) | TCP peers | Edits applied | Stale | Busy retries | Convergence (ms) |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 32 | 32 | 1,110 | 32 | 1 | 31 | 0 | 133 |
| 64 | 32 | 981 | 64 | 1 | 63 | 0 | 549 |
| 128 | 64 | 1,051 | 128 | 1 | 127 | 31 | 2,349 |

These are individual runs on a shared development machine. The issuer poll interval, serialized test driver and database queue all contribute to elapsed time. The two columns of timings cannot be added to estimate a player's latency.

## Hosted home recovery

The hosted room reserves `wb-home-` for issuer-managed campaigns. In the private harness the administrator can invite a resident or visitor through the [home commands](../README.md#wake-a-hosted-home). Residence carries wake and stay rights. The existing area and material grants still govern construction. The administrator leaving ends temporary construction grants even if a resident stays. A visitor alone cannot keep the room active. A member returning during grace keeps the current generation.

Build the game, install the sign-in dependencies, and use disposable databases on a local PostgreSQL socket. Leave the sample listener and metrics ports available. From the checkout root run

```sh
export PGHOST=/var/run/postgresql
export ORUN_TEST_DATABASE="host=$PGHOST dbname=wildbound_test_orun"
cargo test --locked -p wildbound-server --lib -- orun::crossing::home:: --include-ignored --nocapture
WILDBOUND_TEST_DB=wildbound_test_signin WILDBOUND_TEST_NATIVE=1 node --test signin/identity.test.js
```

The first command exercises real PostgreSQL writers and post-admission loopback connections. It keeps the old socket connected during takeover, replays a receipt, checks the grace deadline through repeated recovery and verifies that the saved tick advances across generations. The three-player run revokes the administrator’s tread grant, restores a resident during grace, removes a live visitor and drains the home.

The hosted family tests take a guest from an orchard repair through bonding, a 90-second incubation, relocation and a night delivery away from the parents. A separate run recalls the working day animal after the guest loses their seat. Two units travel back to the renewable source. The hand jug, crops and installed cistern stay with the room. A saved image from before departure fails the home checkpoint check.

The second command uses generated account proofs and a test credential registry. It races two residents, changes membership between issuance and consumption, starts the actual server through the dispatcher and checks admission against its reserved instance. It starts an empty listed world and checks two successive ticks without registering a resident. It then enrolls 128 generated accounts in three waves, waits for the same native listener to confirm each wave and issues and consumes a ticket per account. This service test and the [TCP edit test](#concurrent-workshop-edits) run separately. For a private home it advances the empty listener deadline in the test database and waits for process exit. It also starts short-lived native workers to check a transfer across sleeping homes, an occupied slot, cancellation after delivery, recall and preservation of the original production cutoff. The service fixture seeds a deposited animal. The Rust tests start with native captures. This run calls the service directly. It does not contact a public sign-in endpoint or connect a graphical client.

## Two players at the orchard

The crossing occupies chunks (35, 35) and (35, 36). Both peers verify the trunk, crown, support blocks, headroom and diagonal corners along the original detour and the shortcut. The room also checks the loaded blocks when a chunk is replaced without an intervening unload. While either half is missing, the room clears the distance. When both halves are loaded but inconsistent, it pauses settlement actions until the correct terrain is present.

Run the following from the checkout with a disposable PostgreSQL database. Use a local connection string for your own installation.

```sh
ORUN_TEST_DATABASE='host=/var/run/postgresql dbname=wildbound_test_orun' \
  ./wildbound/play crossing
```

This test starts at the room boundary after admission. Two test players use separate loopback TCP connections, game streams, terrain streams and local terrain grids. Both submit a final cut at revision zero. The fixture processes the visitor first and includes an in-flight retry. It drops the visitor before acknowledgement, then checks the host's stale result, the visitor's replay, a full unload, regeneration, a damaged replacement and a second room epoch. It queries PostgreSQL for a single edit, one timber, two receipts and two chunk revisions.

Each successful run writes a new JSON file in `target/orun-evidence/orun/crossing/`. The report identifies the build, seed, package, commands in server receive order, peer observations and database totals. `publish_us` measures the room publication that opens the route. Full tick timings come from the dedicated server.

An optional live reproduction uses a fresh campaign and two separate JoyID accounts. Start the debug server with `ORUN_TEST_DROP_GUEST=1` and tracing enabled. Both players should see 31.796 m before cutting. Have both players use Interact at the standing tree. The fault fires only if a visitor wins. Look for `orun fault: disconnect visitor before ack`. Keep the host online and reconnect the visitor with the original player directory. Compare the original command ID with the replayed `orun receipt` on the visitor. A server `orun receipt queued` event only confirms that the send was queued.

Walk both characters through the opening. Move far enough away for `orun chunk unloaded` to appear for both keys on the server. Return and check for both `orun chunk restored` events. Shut down normally, reopen the same campaign and repeat the crossing. Both players should see one timber and a 26 m route after each return. Save both clients' traces and the server's `orun tick` and `orun route` records with the screenshots. The loopback exercise does not cover sign-in, walking, streaming distance or rendering.

## A second heartbeat

Open **Field notes** and choose **Water watch**. When the banks are quiet the page lists three observations, with directions and distances for the ones still missing. During a call, the live problem takes priority. All three observations belong to the home. Any resident on a listed world can take a reading. The survey records who first lined up the ring.

**The wrong bearing.** Walk north of the pump house to the broken ring at G, east 110, south 222. Walk sideways until the roof peak sits under the left notch. Stand on the ground in the middle of the arch and press **Interact**. The roof is where the keeper marked it. At the beginning of the first watch the coast sits three marks east of the engraving. Its position varies between one and five marks east over four watches. A mark measures 24 m along the shelf. A watch lasts 30 minutes of active room time. It stops during suspension and does not follow changes to the light. The plate beside the bowl now repeats the sighting. You can also climb after doing the other two observations.

**The sighting vane.** Open **Field notes** (default **P**) and choose **Compass**. Sight the roof and record a warm pulse at the bowl, in either order. Alternatively, sail first and bring back a wake from Pelagos or Mordane. Either route lets each keeper choose **Fit the sighting vane** in their local journal. The survey and the latest completed return are shared. Fitting the vane is personal. Sailing never requires it and a return does not complete a missing observation.

Choose **Compare next trace** to cycle through Nell's engraving, the first dated ring sighting, the last return wake and the reconstructed coast one watch ago. Copper dashes mark the old coast. The roof stays fixed. The dial reports how far the dark ridge has moved since the selected reading. The watch stamp counts active watches and shows elapsed minutes and seconds within the watch. The previous watch appears after 30 active minutes. The ring viewer keeps the first dated mark on its rim.

Choose **Follow the bearing** and close the book. From home the pin leads to the brass rail. The chart shows the next crossing, the tide at Pelagos and the vent beat on Mordane. Reading the chart leaves the sailing list untouched. On arrival the pin follows the work at the latch, flats and reed beds or the whistling seam and cooling vent. It turns back to the pier for the final five minutes of direct contact. A water alert at home takes priority. While the bearing is visible, open the book again to put the compass away.

**The wet beds.** Water both rows at A in the same round. The jug, pipes, gravity flow and animal deliveries share the bed state. The first time both rows are wet counts even if they dry before you reach the ring. A dry garden with no recorded round needs a fresh watering.

**The disconnected pump.** At A, stand beside the copper channel at east 109, south 391. The shelf on the east side is in reach. Press Interact to stop the wheel, then again to dip the bowl. Watch the two faces above the bowl. The left wheel stops. The sixth teaspoon on the right keeps moving once a second. On every third beat a ring travels across the bowl. At D, the upper east cell of the lower passage sounds hollow on the same beat when open. Backfill it to hear the muted tap again.

Open the old wash valve with Interact. Wait one beat and press Interact to close it. This prototype accepts 650–1,350 milliseconds between the two inputs at the room. Early or late closes let you reopen immediately. After a good close wait 1.5 seconds for warm water, then press Interact to record the observation and start the wheel again. Sneak and interact to reset an unfinished run. You can repeat the experiment without a timber harvest, a gallery edit or any jug water.

Residents on a listed world can take turns at the bowl. Visitors in the private harness can watch. The room saves elapsed active time, valve position and notes. The client interpolates the instruments between room samples. Turn off flashing lights in Accessibility for the still display. It keeps the pressure reading, beat markers and return colour. The wheel, spoon, wash lever and bowl are visible from the bank. The HUD repeats their readings alongside the survey plate. With all three observations, the coast on the plate lifts and opens an eye on every third beat. The still display holds the eye open. Watch at A or G, then follow the new bearing in Water watch to the [brass rail](#first-voyage-to-pelagos). The boat runs independently of the survey. Look southwest from the ring for the matching island beyond the inlet. The dark neck rises and the eyelid opens as the room answers. The first rise follows the room clock. Water falls vertically from the jaw and a wake spreads below it. Rejoining the world shows the current pose. Reading Nell's page again cues a local nod to the fourth tap. Turning off flashing lights keeps the head in its resting or raised pose. This distant figure has no collision, travel destination or independent island simulation.

On a warm return, watch the surface rise to the glazed rim. Record the reading. The water drains, exposing a turquoise tide line and a brass arrow. Listen for two strokes one second apart at the ferry rail south of the pump. A visitor who arrives later can still see the mark. The bell only plays for keepers at the pump when the room records the note. The instrument has no separate collision, water supply or interaction command.

Bring a ledge runner on your strap and watch the little wooden shelf. The first stroke draws the runner down. On the second it folds its ears and noses the bowl south. The spring pulls the bowl home as the runner jumps back. You can walk away at any time. A delivery or wheel call takes priority. One nearby rider in roost order gets the shelf on each client, using the keeper poses in view. This gesture moves no inventory and grants no progress. It stays off with the still display.

Run `./wildbound/play nell` on a Vulkan display. In `target/orun-evidence/orun/nell`, frames 01–03 use staged readings to show the rise from G over the campaign's seeded terrain. Frames 04–09 show the physical instrument at A. Frames 10–12 stage a pack rider landing, pushing the bowl and leaving the shelf. The keeper is outside the shot. With a disposable `ORUN_TEST_DATABASE`, two peers record the same valve sequence in `bowl.ron`. The renderer uses those stages and samples the return with the valve held shut just before the response and 510 ms into the rise. Without a database it uses the last local recording or built-in poses. Frames 13–14 use the same camera at the east and west ends of the course. The diary, audio and player controls are outside these captures.

## Pump house load trial

Enter the east door of the pump house and stand beside the copper rim at east 103, south 395. Interact transfers four water units between the north header and the recessed tank. Sneak and interact to engage or release the second support. Visitors see the plumb bob, gauges and water changes. On a listed world any resident can operate this installation. The branch at the door uses separate material permissions.

The empty assembly weighs two units. A full tank loads a single rib to six, above its local limit of five. The plate tips and the three units in the indoor buffer move to the south groove. A second rib brings the load down to three per rib, so the buffer refills even with the tank full. Draining also restores the plate. All four configurations keep seven units in the circuit. The apparatus is a closed hydraulic test with prototype weights. It has no connection to the spring, crop flow or portable jug.

The room saves tank and support positions with the chunk revision. On recovery or streaming it reconstructs the same cells. Run `./wildbound/play plate` with X11 and Vulkan for six fixed views at `target/orun-evidence/orun/plate/index.html`.

## A false trail

Open **P**, select **055 Moltbag** and pin it. Look for the curled skins above a green pouch. Search open feeding grounds away from the landing on Orun, Pelagos or Mordane. If the pin goes quiet, move to another bank. The bearing follows a live body and does not reveal an unloaded herd.

* **Watch.** A fox or hyena may stalk a Moltbag. At a fork with two reachable feeding grounds, an adult within 13 metres of the hunter can drop a scented skin. Its pursuer leaves the animal and heads for that spot for eight observed seconds. Watch within 18 metres with a clear view to record the cast. A new skin takes 32 observed seconds to grow.
* **Intervene.** Hit the pursuing animal from within 16 metres while it is stalking the Moltbag or following its skin. A direct blow can stop the chase, including a finishing blow. Spare the Moltbag. The rescuer gets 12 observed seconds to sneak up and hold still for two readings. Someone else cannot take that opportunity. An intervening wound cancels it.
* **Approach quietly.** You can also find a healthy adult outside a hunt. Sneak within five metres and stand still in sight of the one you want. The nearest eligible animal gets your attention. A rescue takes priority over closer animals. Trust requires more than half health and an open line of sight. Each keeper can bond with one animal per range.
* **Protect the herd.** Stay within 12 metres of your bonded companion. When an animal within nine metres comes under pursuit, the Moltbag can cast for it at a connected fork. The hunter can return once the scent fades. The companion follows inside its home range. It cannot travel in Global Stable.

The book keeps a count, the latest sign and all three discovery marks per individual on this device. Rescue and bond notes are private. A skin is a temporary visual cue and has no inventory value. Rebuild the six shared voxel assets with `python3 -B wildbound/foundry/moltbag.py` or check them with `--check`.

## Sunvault

Take the ochre track northeast from the north foot of Broken Arch, or walk south from the Night Garden. Look for the red posts with amber lamps. The cave marker points to the south gate. The five exposed ribs span a feeding ground. Foxes and grazers use the same terrain survey as the rest of the island. Watch for a shed skin before charging across the clearing.

* **Low road.** Pass between the lights at east 211, south 285. Follow the track beneath the suspended ring at east 211, south 250. Look down for three-toed tracks and follow them to the cracked shells at east 211, south 217. The path continues to the garden.
* **High road.** Just inside the south gate, turn east or west at the cross path. Climb either shoulder and walk to the middle of the high rib. The sight line is 42 metres above the abandoned hammer. Descend the other stair to return to the fork.
* **Nell's change of plans.** Pause near each mark for a moment. The order is yours. The fourth rubbing reveals the change she made to the work order. Open **P → Nell → Sunvault** on Orun to read your rubbings or find the missing ones. Each keeper's field notes are local to their journal. They grant no item or power, and an unread note never locks a route.

Run `./wildbound/play sunvault` on a Vulkan display for seven fixed views of the generated terrain. Set `ORUN_SURVEY_HOUR=21` for night and `ORUN_VAULT_DIR` for a separate output folder. These terrain views omit actors and HUD. Use `./wildbound/play range` for the wildlife tests and `cargo test --locked -p wildbound-world --lib -- orun::sunvault` for footing and headroom across chunk boundaries.

## Companion orders

Hold **V** near a bonded range animal and tap one of the first four hotbar bindings. The strip uses your current bindings. Hold the key while your intended companion is nearest. Crossing paths will not change the selected animal mid-command. Release **V** to go back to the hotbar.

| Default input | Order | Effect |
| --- | --- | --- |
| V + 1 | Follow | Stay close and avoid starting a fight. |
| V + 2 | Hold | Keep the current position. If pushed aside, walk back to that spot. |
| V + 3 | Guard | Intercept a local predator hunting within 12 m of you and 16 m of your companion. A predator that just hit you takes priority for five seconds. |
| V + 4 | Recall | Cancel pursuit and come back. On arrival within four metres the companion returns to Follow. |

Try Hold at a fork and wait until a fox starts stalking. Give Guard before it reaches its prey. Watch for the attack, then Recall before your companion overextends. A switch during wind-up interrupts the incoming swing. It cannot undo a released strike or skip recovery. The native attack controller handles actual movement and hits. A Moltbag's cast can end the pursuit before a blow lands.

Only the present keeper can give these orders, within 48 metres. Guard cannot nominate players, their pets or another range's herd as targets. The server rechecks alignment and pursuit distance while engaging. The bond persists. Orders belong to the current encounter and reset on reattachment.

## Free-roaming wildlife

Watch the open ground beyond the landing. A fox may follow hares between the Pelagos banks. At Mordane a hyena can follow a goat away from the vent. These animals use the native small quadruped bodies. They share the same combat, health, movement and collision systems as other NPCs.

* Watch from a distance before approaching. Bold individuals tolerate a closer approach. Running up to a timid animal may scatter it towards shelter.
* Sneak, move within five metres of a healthy adult and stop in clear sight. Keep still while its name shows trust rising. The boldest adults take two observations and the shyest take six. A hungry hunter may break off to chase prey. If a predator arrives, follow the herd to safety and try again.
* One local animal per keeper in each group can bond. A guest can earn its trust. It follows its keeper nearby and remembers them across restarts. A hunter that bonds stops hunting the group. The bond stays in its home range. It grants no transferable pet, item, sale or Stable entry.
* **Heading to grass** means a short walk. **Migrating** marks a longer trip. When you see **Cut off**, check the animal's footing, the headroom over the lower step and the far side of a gap. Leave two clear blocks above a level floor and three above the lower step. A pack animal can occupy the only opening. Wait for it to pass or build a second way around.
* Watch three grazers approach a small bank. Travellers claim space before setting out. A hungry grazer holds one portion until it gets within two walking steps. If you close the route it releases the claim. Even a nearby animal must walk around a wall. A full refuge can split a fleeing group.
* Grazers share a limited supply. If a group exhausts it, look for the next feeding ground. Rain restores one portion every five observed seconds. Moist ground restores one every eight seconds and dry ground every sixteen. Water the herb rows, open the Pelagos nursery channel or preserve the Mordane vent to raise moisture within 32 metres. This reading consumes no extra water.
* Each observed minute gives one well-fed pair a chance to reproduce. Day and night species breed on different shifts. The local food supply, moisture and shelter limit births. A calf or kit needs two portions to be born and grows to adult size in 90 observed seconds. It inherits appetite and boldness from its parents.

On Orun the room samples 96 metre sectors. The two smaller landings each share one range. The first survey selects up to three sites around a keeper using actual loaded ground and headroom. Later surveys revisit the same sites and react to block changes. When two keepers arrive together, the server loads each group once. The room stores individual numbers, parents, health, goals, forage, bonds and a simulation counter in PostgreSQL. Only a live, observed animal can feed, hunt or grow. No offline kills or births accrue.

Run `./wildbound/play range` to sample all three native shores and run the combat controller. The combat test places a hungry predator in reach of prey and checks that it selects a target and attempts an attack. A separate health change tests the death and feeding record. With a disposable `ORUN_TEST_DATABASE` named `wildbound_test_*`, the command also runs a two-connection guest encounter, a restart with repeated observations, a sluice comparison and a public road repair. The last trial holds a test sighting beside the cut and checks when the actual pack leaves the repaired surface.

## A colony follows the pump overflow

RTSim remains part of both the embedded and dedicated servers. The Orun rule uses the pump’s active clock. PostgreSQL checkpoints its event cursor, last three overflow readings, six wild slots, current transfer and journal discoveries alongside the plate. A reconnect can rebuild nearby figures from that record. Unrelated native actors keep their own saves. The six animals on the pump ledges form a controlled population. They are separate from the tracked carrier at C and never draw from the three hand-watering cells.

Fill the unbraced tank at A. Four units enter the tank. The remaining three move from the inner ledge to the south groove. Watch the pump readout and the east door. A dry bank sends up to two animals after nine consecutive beats of shortage. Travel takes three beats. The destination holds the places until arrival. Add the second support or drain the tank. Sustained recovery takes eighteen beats before the first return. Decisions fall on every third beat. A blocked door delays movement. Two observers see the same slots. The wild figures are visible inside the 80 m band. Tracks mark the side of the door the group is moving towards and vanish on arrival.

Run `./wildbound/play ecology` to open the same experiment offline in `target/orun-evidence/orun/ecology/index.html`. The command generates a time series from the measured seven cells, traversable ledges and the RTSim rule. The page reads those records. The fixture allocates two animals per water unit, six forage portions and six sheltered places per ledge. The independent control keeps its original supply. These are trial values. No seasonal births, predation or competing species enter this experiment.

The server test `interrupted_transfer_resumes_once_and_returns_after_bracing` uses a disposable database, drops the publisher during the first transfer and verifies the distribution and unchanged jug after recovery. The automated rule timings cover the catchment alone. They do not measure four-player server frame time.

### The step that waits

Stand just south of the pump door at east 107, south 395. Watch the brass crescent. The small pipe fills on the second beat and the bottom step floods on the third. The smallest wild ledge runner may come out, put a foot on the crescent and shake an ear. Listen for two close knocks where the splash used to be. Watch the water come through a beat late.

Try walking across from either bank. On beat two stop briefly on the crescent, then finish crossing. There is no button. The room looks for an approach and at least 160 ms of still contact with the lip. Let the step and its approach clear and give it a complete cycle to recover. Stopping the wheel stops new spills. With a full unbraced tank, the step stays wet for two beats. Brace it or drain the tank. A contracted seam or irritation of three or more at Spring Cut also prevents a new hold.

A keeper weighs two units and a small runner weighs one in this experiment. They share the plate's five units of bearing capacity. A stationary load counts against it. One of the three circulating parcels moves from the active ledge to the tread and back. The other six stay in place. The roof, solid footing and escape route never move. Without a fitting, the entire splash returns to the ledge. The ferry and the rest of the room keep their own time.

Only a pause with weight on the lip can delay a splash. Opposing directions in the same sample contribute weight but cannot trigger a hold. The original wild resident can repeat its outing after 180 active beats with a nearby observer. A captured animal stays with its keeper.

Open **P** by the lip after a pause to see the mark in the journal. With the sighting vane, **Compare next trace** also reconstructs the shoreline at the last pause. The runner cannot teach the instrument a survey or change a sailing time. The room saves the latest physical hold alongside the seam for the journal and any outstanding release. Past crossings and journal discoveries leave no marks on the terrain. The brass indicator rises only while the step holds water or the tread is wet. Partial foot movements expire on disconnect.

No keeper history controls the next release. The pump responds to its actual intake, stored water and current orders.

If an idle companion sees the stair wait, stand clear for one more cycle. It watches the bead, flinches when the water breaks and hops under the next ordinary splash with its bill open. The first nearby resident in roost order gets the spot, whether on a strap or a perch. A trip, wheel call, change of keeper or occupied landing cancels the hop. This gesture never fills a pouch. Turning off flashing lights keeps the marks and captions and skips the hop.

Frames 15–20 in `./wildbound/play nell` stage the ordinary crest, pause, delayed release, return and the next splash. The two-peer server exercise uses the same foot sampler and checks the conserved water and the restored tread across a room restart.

### The return branch

Open the board at Spring Cut (D) and bring one load of excavated soil to the brass crescent at A. Put the chalk away. At the pipe, the host can use **Sneak + Interact** to line the branch. Use **Interact** to turn its lever and **Sneak + Interact** again to reclaim the soil. Leave the lip clear for a cycle, then pause on beat two as you cross. A small runner can trigger the same release.

- **Low bed** sends the late splash to the first dry row in three seconds. A full hand jug reserves both rows. If the first row is already wet, the branch waits.
- **Lift** charges the garden cistern in six seconds. A portable tank with spare capacity takes priority through a direct socket or an open, fully sealed run. Otherwise a fitted trough with space can receive the next parcel. A one-metre lift takes seven seconds and a two-metre lift takes eight. Open the tank later or leave the water for night work.

Watch the float move along the copper strip. The spindle rises on delivery. Open the stair trace in Nell's journal to read total deliveries, lost measures and wheel strokes. The tally survives packing the valve. The wheel gives up one stroke to prime the pipe and one more for each metre of lift. The second needle keeps ticking. Diverting the spring replaces a single late splash with the spare measure at D. The seven habitat cells keep their water. Only a drying cycle at the beds renews that allowance. Packing and refitting the branch cannot renew it.

Once the float leaves, closing D cannot pull it back. Turning or packing the valve, stopping the drive during its strokes, filling the destination or replacing the receiving tank can waste the measure. A restart preserves the current trip. The two lines follow fixed sockets near A.

With a disposable `ORUN_TEST_DATABASE`, `./wildbound/play nell` records both trips across a restart in `return.ron` using two game connections and scripted foot samples. Frames 21–26 replay departure, travel and arrival for each setting. Without a database the six views require a previous recording.

### The wet boot

Look one pace south of the starting point for a copper ring between reeds and a ceramic wheel. This encounter is open to guests. You can still whistle at the ledge or go straight to the bridge.

1. Stand at east 112, south 399 and press **Interact**. A wild Dewgullet leaves the wet ledge. Watch it settle behind the reeds and fold its ears. The call reserves this animal until it returns. Other runners can still answer a whistle.
2. Move north or south onto either blue tile. Hold there until the shot, 4.5 seconds after the call. Keep the line clear of other players. A jump or running back to the doorway will miss the catch. Wet boots cost no cargo. Let a startled runner settle or try another one.
3. On a clean shot the little wheel turns backwards. Follow the arrow northeast to Broken Arch or follow the caller's runner home. On arrival it welcomes a hand for seven seconds. Step close and use **Interact**. Any keeper can take the offer. Pin Dewgullet on page 001 to follow it. After the offer, the bearing can point up the ridge to the broken step. The night tracks still take priority when you are comparing them.
4. The reversed wheel reveals a reed screen for the whole room. Once your own runner has gathered a drop at dusk, **Sneak + Interact** on the ring aims it at the herbs. Sidestep again. A miss spends that runner's drop. A hit waters one row. If a jug or another worker has claimed the last row by impact, a clean shot keeps the water in the pouch. You can always use the regular delivery from the roost instead.

When the shot hits boots or misses the wheel, the runner looks down and crosses its forefeet. Wet marks show the firing lane until the next call. The marks have no collision and consume no water. The two recovery views in the ledge gallery advance the pose of the recorded obstructed shot.

The wild spray spins the wheel without adding water to the farm. If no wild runners remain, a keeper can spend one owned drop to uncover the screen. Only its keeper can call a roost animal. A runner on this trip cannot take a second order or refill at dusk.

Run `./wildbound/play walk` for the two foot traces `boot-north.json` and `boot-south.json`. The route test also checks every ledge and roost path against the protected pump floor.

### Three wax circles

The old inventory is folded into **P → Nell → Three wax circles**. Wet a page by calling a runner and making it reverse the wheel. Another keeper's shot can reveal the shared screen while your copy stays dry. A keeper joining an established home can follow the brass key west of the ring or unpin the suggestion and go exploring.

- Stand on the south side of the workbench near (109, 400). Press **Interact** to depress the key. Watch the sight glass fill, move east and wait on either blue tile. The nozzle fires after 4.5 seconds. Change the next wind-up to 8 seconds in the inventory. Moving across the line too late leaves wet socks.
- A personal rinse samples the keeper's feet with the same lane rules as the public shot. It turns a local image of the wheel. No stock, trust, irrigation, rescue time, permanent ability or shared puzzle state changes. The live encounter takes priority. Leaving the apron, switching characters or changing rooms drops an unfinished rinse.
- Open **Wet rubbing**. Compare **Dry copy** with **Wet copy**. Follow the hub to a runner, the violet petal to the garden bell or the tapping paw to the west post at Spring Cut. Unpin a mark to return to Nell's regular suggestions. A manual species pin takes precedence until you select a rubbing trail again.
- Listen after the rotor comes to rest. On the third successful stop, five teaspoons jump on their hooks. Follow the sixth spoon’s reply eight metres north to the [wash bowl](#a-second-heartbeat). The rubbing gains a bearing to the bowl. You can investigate it from the start. Visitors share the reading and the host operates the valve.

The device is visible to everyone. Each keeper sees their own practice shot. The settings, rubbing source, three-stop count and pin stay in local journal annotations for this campaign and keeper. These notes carry no server permissions.

`./wildbound/play walk` records `rinse-north.json` and `rinse-south.json` from spawn with native walking input. The four bench frames in `./wildbound/play wild` pose the rig over the idle ledge recording. The recorded room has no practice action.

### Call a ledge runner

Walk northwest from spawn to the east door at (107, 395). Put the chalk away. On a level plate, the inner ledge is wet. With an unbraced full tank, look outside at the south groove. A migrating animal finishes its crossing before it can answer. Closer to the plate or bowl, **Interact** still controls the instrument.

1. Stand one pace away (over 0.96 m and up to 1.9 m). The small six-dot diagram marks the selected animal. Press **Interact** once. Wait two seconds for it to lower its head, fold its ears and call back.
2. Move within 0.96 m and press **Interact** during the seven-second reply. Reaching too early makes it recoil for four seconds. Stay back and whistle again. Anyone can whistle for a friend. The first keeper to complete the approach gets the animal.
3. Follow your new companion to the six roosts at east 108–110, south 396–397. Each runner can hold one drop. A night catch arrives full. Idle runners collect dew at dusk and keep it until needed.
4. When a row is dry, stand at your runner's roost and press **Interact**. The runner carries one drop across the apron to the herbs and returns. The jug and other workers keep their reservations. If both rows are covered by the time it arrives, the runner brings its drop home. A runner in transit cannot collect a second drop at dusk.

This is a manual reserve for one row. A trained night worker can cover repeated dry rounds. The apron route stays inside the protected pump yard. Empty rooms pause the short trip, with no extra dispatches. The six wild founders have persistent identities. Each capture removes one from circulation. Breeding and release into this population are still future work.

Guests own their captures. Hosted keepers can [recall a runner or send it to a different home](../README.md#move-a-companion-between-hosted-homes) with a free roost. A runner carries its origin, deliveries and unspent drop. A transfer ends its current trip. Local worlds save runners with the family. These animals have no paid order or minting path.

Run `./wildbound/play wild` with a disposable `ORUN_TEST_DATABASE`, X11 and Vulkan. Open `target/orun-evidence/orun/wild/index.html` for twenty Voxygen views. Eight show the ledge, eight follow the wet boot and four study the brass key and spoon rack. The wet boot views use the `boot.ron` replay of a blocked shot, a reverse turn and a screened drop with restarts on both sides of impact. The replay uses two post-admission game streams and the hosted PostgreSQL ledger with a materialized ledge. It records the shared response, contention, receipt recovery, a restart mid-delivery and transfer. The final check restores stale population data in the test home. The permanent registry prevents that home from loading a second copy. Use `./wildbound/play ecology` for the separate migration experiment.

## Spring Cut gallery

At D, turn west from the stop board. The ochre face between the timbers at east 342–345, south 245–247 can be excavated one block at a time. Aim at the face and press Interact. Work along south 246 from both sides, or advance as the rock clears. Two rows of four blocks open the seven-metre walk between the landings. Clear the third row for three metres of headroom. The high stair runs north–south over the same passage.

Dig out the northern edge to see the wash pocket. The stop board drains it together with the old service cut. Returning the spring raises the water to the sill. The roof path stays dry, and the pocket never adds irrigation stock. To undo a cut, step clear of the chamber, sneak, aim at a solid face adjacent to the opening and press Interact. Each block returns to its original cell. The host owns this edit. The game checks reach and line of sight at submission and refuses backfill when a keeper occupies the lower passage.

Run `./wildbound/play walk` to drive the native humanoid over both levels. The extra foot traces are `target/orun-evidence/orun/walk/gallery.json` and `roof.json`. The clearance check uses two heights. A loaded creature has yet to walk this route. The server tests cover reloaded chunks, lost acknowledgements, restored collision and the saved backfill.

Run `./wildbound/play gallery` on Linux with X11 and Vulkan to generate a fixed-camera study at `target/orun-evidence/orun/gallery/index.html`. The command writes the comparison page and six PNGs. Voxygen meshes the central nine chunks with their neighbours, then draws the terrain, water and sky passes. The camera records the wall, the narrow passage, the upper stair, the flooded and drained pocket, and the restored wall. It applies successive terrain overlays offline. There is no character, HUD, distant terrain or interactive room in this study.

## Living seam at Spring Cut

The middle path at south 246 clears the passage without touching the joint. To find it, enter from the east landing and turn north at east 344. Aim low at the ring on the ochre wall at south 245, height 42 above sea level. Residents see a warning before pressing Interact. Removing that block adds five points of irritation once. The two blocks above it can be cleared for a better view of the pocket.

The board at east 352, south 246 diverts the spring to the crops. While the exposed joint is dry, crust and irritation grow every third pump beat. Two cycles at six or more irritation contract the joint. Aim at the chalk on the floor under the opening and press Interact to brush it off. Close the board to restore the rinse. A narrow stream and a wider side jet show how much of the three-unit branch passes through and how much escapes. Both draw from the existing spring. Brushing yields no material.

Leave the two adjacent north columns intact. Removing both while the joint is open puts six units on the fixed support, above its limit of five. The [west post](#the-warning) offers an alternative to rebuilding. Step outside, make sure everyone has left the lower passage and use Sneak + Interact to backfill a column. With support and clean water the joint relaxes after three cycles at two or less irritation. The ring keeps a green trace of recovery, including after backfill. There is no permanent injury.

The room saves the readings with the gallery and pump. A pre-existing excavation starts at rest. While the host is away, wet rock can recover through the grace period and up to eight hours of suspension. Dry rock takes no further damage. The room records each credited interval once, leaving the active pump clock unchanged.

Run `./wildbound/play wash` with the disposable `ORUN_TEST_DATABASE` and an X11 Vulkan display. Open `target/orun-evidence/orun/wash/index.html`. Four automated clients observe A through D on a scripted room clock. One run keeps the room loaded. The other unloads both banks and restarts after 18 seconds of dry exposure. Compare the ten checkpoints and fixed Voxygen views. With the crust brushed away, relaxation takes 27 seconds of renewed flow. The next three seconds confirm the public recovery and unlock an early pressure warning. The separate six-schedule simulation includes the same dry interval without brushing, which takes 33 seconds of renewed flow.

## The warning

Stand on the west landing at east 340, south 245. Look northeast at the three brass cups on the upper timber at east 342, south 244. The wild Wedgeknuckle strikes three times, drops its chisel and listens. Pale dust follows each impact. An aligned survey plate at G gives you a clue about the pause. You can play this encounter before opening the passage.

As host, aim at the cups and tap **Interact** three times, one second apart. Start on any beat. Each cup lights up in turn. Leave the fourth beat empty. Two seconds after the third tap the shell answers with a deeper note. Look for the test trickle over the eggs. If the shelf stays dry, close the stop board to return the spring. You can choose a cut even when the spring is dry.

| After the reply | Fitting | Effect |
| --- | --- | --- |
| **Interact** along the grain | Ore strut | Use the ore in place. The rib carries one less unit. A load of six drops to five and the joint can relax with clean water. |
| **Sneak + Interact** across the grain | Glazed groove | The rib bears the full load. Each rinse returns up to one unit of spill left after the clay seal and siphon. No leak means no extra water. |

The post has one socket. Repeat the rhythm to replace its fitting. A rushed tap, a missed beat or a fourth tap costs no material. The current fitting stays in service. A cut changes the next wash and leaves the excavation, jug and crops alone. Watch the waterline below the cups. A real spill threatens the wild clutch. The drummer stays at the post while the construction worker continues its orders.

The active room clock allows 575–1,425 ms between knocks. A delayed fourth knock can never select a cut. The room saves the last knock and fitting with the seam, including through a restart. Fitting a cut, placing the wild eggs on the roof or installing the timber flume adds a personal observation to page 002.

Run `./wildbound/play wash` then `./wildbound/play channel` to inspect the four west views in `target/orun-evidence/orun/wash/channel.html`. The four-client run overloads the rib, rescues it with the strut, swaps to the groove and reloads the same excavation. The recorder saves the tap, reply and both cuts in `post.ron`. Without that trace the page labels these views as pose studies.

## The listening head

Stand on the west landing at east 340, south 248, facing east. The bronze bell is four metres south of the three cups. Before digging through, follow the north stair to east 343, south 237. Go west to east 339, turn south to the shoulder at south 245 and step onto the landing. The two pale strokes below the bell show where a keeper once cut a way out with a clutch.

- Aim high and press **Greet** (default **H**) to hear a practice echo. The same key greets as usual away from the sounding surfaces. The room host can press **Interact** to copy the family's cuts after a [rescue](#rescue-the-wild-clutch). Earlier visitors can try the old marks and the host can cast the head using one fill from a chalk excavation. The blue enamel centre appears for everyone.
- Aim low and sound the socket to preview the load with or without the brace. **Interact** fits one unreserved timber. **Sneak + Interact** takes it back. Timber and the drummer's ore strut bear the same unit. Try the timber with a glazed groove to support the rib and recover vent water at once. The support changes the load immediately. Water and several quiet cycles still have to relax the joint.
- Once the head is fitted, anyone can aim at an ochre block and press **H**. A tap followed by an echo marks the maintenance walk. One dry tap means solid rock, three sharp ones mean a bearing column and a double heartbeat marks the living joint. Sneak and sound an opening against a solid face to preview backfill. Only the host can edit. **Interact** still works without the hammer.

The rubbing shows north at the top and west on the left. Each column has one stroke for boots and one for shoulders. Short green marks are open. A red underline identifies the target. The figures compare current and projected load against a limit of five. Clear both levels in the four middle positions to walk through without touching the joint. Changing the wall or its supports invalidates the reading. Listening spends nothing and leaves the drummer's rhythm intact.

Nell's paw follows the nearest remaining gap, even after a later backfill. Flooded eggs and overload take priority. Page 002 records confirmed fittings. The head and timber belong to the shared gallery. They stay there across restarts.

Run `./wildbound/play wash` with a disposable test database and then `./wildbound/play channel`. The listening head views in `target/orun-evidence/orun/wash/channel.html` use the saved four-peer frames when available. Without the recording, the same two cameras use labelled poses. These captures omit the HUD.

## Rescue the wild clutch

Two speckled eggs sit under the brass cups at east 342, south 244. Open the east sill and follow the spill. With the stop board open, the farm takes two units and one reaches the shelf. With the board closed, only the residual vent flow can reach it. Neither path creates water for a jug or another crop.

Read the rising line on the spring card. A wet shelf gains one mark every three seconds of active play. A dry shelf loses two. The parents take their eggs away at twelve marks, roughly 36 seconds from dry. Stop the spill and they return when the line reaches zero. The wild eggs are separate from the camp nursery. Time away does not run down the rescue clock.

* **Carry both eggs.** From the west landing, aim at the wood below the cups and press **Interact**. Visitors can help. Step west to east 339, south 245. Walk north to south 237, turn east to east 343, then climb south to south 244. Aim down at the gold pennant and press **Interact**. Pin Wedgeknuckle to follow the turns. Only the carrier can put the eggs down. You can return them to the low shelf before it floods. The room remembers the carrier across restarts. After forty active cycles the basket returns to the shelf or the parents take it if it flooded.
* **Build a flume.** As host, use **Sneak + Interact** on the lower timber to fit or recover one common log. Timber reserved for the broken tread stays reserved. The flume routes all spill past the eggs. You can build it before digging and leave the load-bearing strut in place.
* **Use the groove.** Cut across the grain at the upper post. This takes care of one unit of spill. If the vent sends more, treat the leak or move the clutch.

The high nest needs three cycles to hatch. On the low shelf the family waits for three consecutive cycles with a real spill safely diverted and the waterline at zero. Two young Wedgeknuckles then demonstrate a shallow cut. Look for three marks on the east sill at east 344, south 245. The whole room now knows how to open it without the initial shock. Existing irritation, excess load and mineral crust still need attention. Removing the flume keeps the lesson.

For a solo rescue, dig a two-block-high passage along south 246 first. You can run west from the stop board to the basket before heading up the north stair. If you leave the wall intact, move the eggs before you divert the spring.

Run `./wildbound/play walk` for the two native foot traces `clutch.json` and `clutch-diverted.json` under `target/orun-evidence/orun/walk`. Run `./wildbound/play wash` with a disposable database, then `./wildbound/play channel` for six views from `clutch.ron` including the repaired sill. The four clients share one basket, survive a restart and reopen the sill after both a carry and a timber rescue. Without the recording the gallery uses labelled poses.

## Channel companions at Spring Cut

Three wild helpers live on the east landing at D. Expose the joint as above. Stand in the passage at east 344, south 246 and aim at the chalk floor just inside the opening to the north. **Interact** brushes by hand. **Sneak + Interact** calls the helper shown in the prompt. The host directs the three wild helpers. A keeper who brought [Tempertoe](#the-mordane-whistle) home can also use a raked ridge to fire a pump seal.

1. Divert the spring at the board. Wait for two dry cycles. Call Rillcomb to rake two layers of crust into a single ridge. Brushing instead discards the loose material. The ridge occupies a full block at east 346, south 246 on the threshold. Keep the landing clear while raking. Walk around it, press the mud into the lip or point directly at the ridge and use **Interact** to shovel it away. Shovelling reopens the entrance but loses the clay.
2. Choose a water source for Claypalm. Restore the spring, return to the lip, press the wet ridge and divert again before the fourth wet cycle ends. Alternatively bring an unspilled jug from Reed Pool and press while dry. That spends one measure from the same reserve as emergency watering. No trip to the board is needed to wet the clay.
3. Keep the joint dry for two active cycles. The display counts down. Flooding the drying patch or leaving fresh clay under running water for four cycles washes it away. The ridge and water stay spent. A dry repair waits while the room sleeps. Wet flow continues during credited absence.
4. Restore the spring. Set clay redirects one leaking unit. If the joint is still venting, call Spoutail. Its tail primes for one cycle and redirects one more unit until the intake dries or the opening is filled. Each recovered unit clears an extra layer and helps the clean, supported joint relax sooner. The branch still receives three units. Call Spoutail again to restart a dry siphon after restoring flow. The repair cannot create irrigation water or support an overloaded roof.

The crew works at fixed stations. Rillcomb perches on the ridge. A glossy palm print on the lip dries to ochre. The mud has terrain collision and survives reload. The helpers do not yet roam or enter the stable.

Run `./wildbound/play channel` with X11 and Vulkan to write a study to `target/orun-evidence/orun/wash/channel.html`. The four fixed views, two close-ups of the lip and three portraits use a local room trace from `./wildbound/play wash` if present. Otherwise Voxygen renders an independent pose study without a database. Regenerate the three models and their shared manifest with `python3 -B wildbound/foundry/channel.py` or use `--check` to compare the files in place.

## Spring Cut and three settlements

On listed worlds, residents can use the stop board, work the editable gallery and clear mineral from the exposed lip. A [resident route](#open-a-three-town-river-route) or [operator registration](../signin/README.md#settlement-saws) links three existing town bins to a single river wheel. Bench cards identify the intake, wheel and farms, the three-unit wash and the mineral load. The three gauges read the same committed watercourse.

At the middle saw, cycle to **River cut**. One real log buys a cut that needs 12 units through the joint. Full flow takes four three-second cycles. With less flow, the feed trough shallows and the falling stream narrows. A diversion or a flexed, obstructed joint can stop the blade. The log stays between the guides. Restore the wash or [finish the same cut by hand](#finish-a-stalled-cut-by-hand). A dry cut and the paid cistern drive remain separate choices. The wheel uses the existing through-flow and leaves the irrigation budget intact. Collect the two boards at the paying bin.

When scale restricts the opening during an unfinished cut, check the farm offer at any of the three benches. Brush the lip at D. Removing a real restriction can earn one available farm log in your private locker there, even if the wash is still dry. The first successful claim takes the original log. The same cutting order never pays twice. Close the diversion promptly. A dry exposed joint builds up new scale.

An ordinary timber order spends two of at least three logs. With an idle repair crew in range and no boards for Broken Arch, the town can offer its last two logs for one pair. Packing the flag or fitting the step removes that need.

### Restore the living joint

Open **P → Water watch**. The first dangerous pulse at an exposed, dry or overloaded joint opens a numbered rescue. Act before the joint flexes to prevent an injury. If it buckles, stay on the same job. An active pack trip keeps its directions in the footer until it ends.

1. Check the pressure at D. Above five units of load, restore a continuous north pillar or brace the post. Leave it bearing weight through recovery.
2. Brush a clogged lip before the next rinse. Close the diversion while the lip is clear. A farm payment for clearing can still be valid if the deposit grows back before any water gets through.
3. If water escapes through the vent, prime the siphon. It takes one pulse to fill. Look for extra water reaching the wheel.
4. Keep the rinse steady. A moving wheel alone does not prove recovery. The joint must relax and pass three units over a full pulse with no deposit and at most two points of irritation.

A relapse before that pulse continues the same rescue. The record lists the measures that helped. Orun learns each method once at this joint. The first lesson unlocks an early warning at D and in Water watch on the next dry or overloaded exposure. A teal trace confirms recovery. An amber ripple and an extra hollow call warn of a new hazard. The alarm leaves the valve and siphon in your hands.

### Keep a pressed reed

On an official world, help another resident at Spring Cut. Restore a load path, clear a choke that would have cost a unit of flow, or prime a siphon that actually sends water back. Prevention counts. You can leave before the rinse finishes. Check **P → Water watch** for the stamp, work, keeper number and UTC date. The public report can credit several methods. Your account earns one package for the earliest effective edit in this rescue. Causing the damage disqualifies the account for this one, even after switching characters.

The keeper who helped gets **25 General XP** and one portion of clay. Choose where to use it.

- Aim at the upper timber on the west rack and interact to cast a listening head if the socket is bare. A resident uses their own clay. The trained clutch can teach a free tracing instead.
- If the siphon is running and the bare lip still spills, crouch at the lip and interact to press the clay. A loose ridge of ordinary silt takes precedence. Count the four fingertips of the wet print. Each rinse removes one. Divert the spring before the last disappears, let the patch dry for two cycles, then restore flow. You can do this after someone has already fitted the head.

For seven real days from recovery the key answers within 14 m of the seam on Orun. Watch the gold key and caption on the second beat. With the timing lesson or a trained clutch you can expose the seam on the third beat without the initial shock. A separate warning on beat three anticipates a change in side flow at the next pulse. New work can still change the forecast. The public warnings continue for everyone.

Logging out, travelling, renaming the keeper or helping again during the week never resets the clock. After expiry the reed stays on the page, the key falls silent, and any unused clay and earned XP remain. A new rescue can start a fresh week. No wallet action is involved.

Run `./wildbound/play wash` with a disposable database and a Vulkan display. The final slider in `target/orun-evidence/orun/wash/index.html` follows six views of a second leak. The two keepers divert with one impression left. The first ten views on the same page follow a separate four-client run.

The [two-resident tests](../server/src/orun/crossing/home/mill/river.rs) use disposable PostgreSQL and native game messages after admission. With `ORUN_TEST_DATABASE` set to a disposable local test database, run `cargo test --locked -p wildbound-server --lib -- --ignored orun::crossing::home::mill::river::`. The repeat-rescue test ages the response row to simulate time away.

### Board from the loft refuge

Find the tiled roof west of the blue locker, east 99, south 406. The north and south stairs are always there. The public survey appears on the town map, in **Water watch** and in **Voyage log** after three different kinds of useful help at Spring Cut. Support a loaded rib, dredge a restriction and prime a working siphon. Several residents can contribute over several recoveries. Check the three marks after the rinse. Repeating the same job earns no additional mark.

- **Teal lamps.** Stand on the brass inlay under the roof. Interact to open or join a Pelagos trip. Sneak and interact for Mordane. A neighbour can join the same crew at the ordinary brass rail. The crew limit, fares, cargo and departure window are unchanged.
- **Amber lamps.** Use the lower rail. Voyage log points there. Water watch still gives the bearing to the shelter. Check the [plate](#pump-house-load-trial) and restore full flow through Spring Cut. The upper rail returns after the joint relaxes and the incident closes. Nobody loses a seat, and the shelter stays open.

On a listed world try filling the unbraced tank while a neighbour is on the loft. They can come down to drain the tank or brace it to keep the four units. Each operation records its own keeper. A stale request at the upper rail cannot reserve a seat after the tilt.

#### Ride the tide steps

From the brass rail, head south to the strip of timber between the two posts. Walk west along its copper edges towards the loft. The first sailing to either port starts the shared clock. **P → Voyage log** shows the tide. In the final five seconds before contact, watch foam run along the narrow basin beside the boards. At full flow three level treads rise together to form a staircase. The west end meets the second stair two metres above the yard. Cross on foot or leave a load on the boards while they rise.

The basin still fills if the lift loses pressure. Brace or empty the tank, clear Spring Cut and let the joint settle. The steps catch up with the current tide. They settle over five seconds at the end of the twenty-minute contact. Follow the dry path one pace south of the timber at any tide. Both fixed stairways stay open. There is no extra boarding requirement.

Run `./wildbound/play refuge` with a disposable `ORUN_TEST_DATABASE` and an X11 Vulkan display. Two automated residents recover the spring, restart, fill the tank, brace it and share one manifest. The first three views record the lamp changes. The last two, `04-sill` and `05-crest`, use a second fixed camera to compare the actual deck volumes and basin before and after contact. Find the records and images in `target/orun-evidence/orun/refuge`. Set `ORUN_SURVEY_HOUR` to change the default 19:00 light.

### Follow the farm bank

Open **P → Water watch** between trips to find the receiving farm bench. The reading is measured flow through Spring Cut, from zero to three. The bank stays wet when the saw finishes its batch. Diverting the sluice can send water to crops while leaving this terrace dry. Check the exposed joint for mineral and load if restoring the sluice alone does little.

Look for damp ground on the low side of the bench. Within 24 m and up to four metres below the outlet, the flow adds moisture to existing feeding grounds. With enough moisture, forage replenishes every eight observed wildlife beats instead of sixteen. Rain shortens that interval to five. Animals can move on when food runs out. Higher ground and distant patches still depend on their own conditions. The flow reading adds no water to a jug, tank or work order.

At a narrow bank, watch what happens when the sluice shifts. Three grazers can feed together while the ground is wet. If only two places remain after diversion, the third animal looks for another reachable bank. Nursery pairs need room for a young animal and two portions left after incoming meals. Sheltering a bank from rain can change both the available space and the time it takes for grass to grow back.

### Finish a stalled cut by hand

Return to the middle saw when the wheel stops. Select the bin that paid for the log. Hold **Sneak** for your locker or release it for the public bin. Use **Roll** to find the hand saw. Read the time before pressing **Primary**. You need permission to start and collect work. If the flow returns or the terms change first, check the bench again.

The hand saw takes over for this log only. It keeps every unit of progress. For example, after three of twelve units pass, the remaining nine take 22.5 seconds in the open or 15 seconds under cover. The counter rounds up. You can leave the bench. Restoring flow helps the joint but cannot drive this log a second time. The wheel holds its position while the blade moves. Collect both boards with **E**.

A roof and a clear feed lane speed up work already in progress. A full bench cut takes 30 seconds in the open or 20 under cover. A sheltered cistern drive takes 15 seconds. If the roof comes off, the drive slows to the open rate and keeps its paid water charge. Repairing the roof restores the faster rate. The river wheel itself always measures water until you detach it.

The switch closes the outstanding descaling reward and emergency bid for this cut. An animal already on the road keeps its order. **P → Water watch** shows public hand work and collection when no rescue or delivery takes priority.

### Bring watermill boards to the farms

A stopped public cut gives you a choice. Pay for an [emergency shipment](#send-a-pack-animal-upstream), restore the water or [finish by hand](#finish-a-stalled-cut-by-hand). The farm buys once against that cut. If an emergency order already arrived, the recovered boards stay available to the middle town for other work.

1. Start a **public River cut**. If it stalls, close the diversion and clear scale at Spring Cut, or detach the wheel at the middle bench. Check **P → Water watch** for the bearing to the watermill when the pair is ready. Active rescue instructions take priority.
2. At the wheel, release **Sneak** and press **E** to collect. When the farm lacks boards, the oldest eligible bundle appears by lot number on the three counters. Personal work, dry cuts and tank-powered cuts stay outside this route.
3. Follow **Water watch** to the farm. The farm offers one log for two boards, or two logs after recent use of a purchased pair. It keeps one extra log in reserve. If the journal reports a shortfall, donate the missing logs at the farm bench.
4. Release **Sneak** at the farm bench and use **Roll** to select freight. Check the price and lot, then press **Primary**. Alternatively, sell a pair from your own locker at the posted price. A local sale leaves the mill's bundle there and closes the same order.
5. Follow the pack animal in **Water watch**. It brings the payment to the wheel, picks up the exact bundle and returns it to the farm. The middle town can spend the received log on its next cut as soon as the animal turns for home. At the farm, contribute the delivered pair to construction to raise the next bid for ten minutes.

Before exchange, recall at the dispatch bench to recover the same loads. A new donation, another saw or a change in price cannot replace goods already in transit. If a quote changed before confirmation, cycle to read it again.

### Replace the farm boards at Broken Arch

1. Bring a pair [from the watermill](#bring-watermill-boards-to-the-farms) or [upstream](#send-a-pack-animal-upstream). At a farm saw near Broken Arch, leave the latest pair in the public bin. Pitch the crew flag nearby. The crossing must still need a tread.
2. Release **Sneak**, cycle to the [public repair](#broken-arch) with **Roll** and confirm with **Primary**. When the crew takes the last pair, watch the message on the saw. The farm waits while the boards are on the road. Recall before the final stroke to put them back.
3. When the new step holds, compare the lot on **Nell's repairs** with **Water watch**. If no mill order takes priority, the empty farm asks for two spare boards. A fresh installation raises the bid by one log for ten minutes. The farm needs the quoted payment and **one extra log**. For example, with two boards upstream, a bid of three needs four logs in the farm bin.
4. Hold **Sneak** to sell two boards from your farm locker, or release it to charter a carrier for an upstream pair. Cycle and confirm at the farm saw. Either delivery fills the same order. The purchased spare stays in the public bin for the next job.

Dismantling the step returns the fitted lot and withdraws an open bid. Refitting it preserves the original price window. A charter already accepted keeps its cargo and price. A later purchase on the route replaces the earlier one as the source of demand.

### Send a pack animal upstream

When the middle wheel stops with an unfinished **public river cut** and the farm has no boards, inspect any of the three [settlement saws](#settlement-saws). The bottom line shows available upstream boards, unreserved farm logs, the last price paid and the current bid. Each price is the number of logs the farm will pay for **two boards**. The farm must have those logs before it can buy. Donate missing logs at the farm saw or restore flow to get the mill moving again.

| Upstream boards available | Ordinary bid | Recent use of purchased boards |
| --- | ---: | ---: |
| 0 or 2 | 2 logs | 3 logs |
| 4 or more | 1 log | 2 logs |

The higher bid applies for ten minutes after a farm purchase goes into common construction through **Contribute** or the latest pair is [fitted at Broken Arch](#replace-the-farm-boards-at-broken-arch). Only that exact pair counts. Waiting at the saw, dispatching a carrier and moving unrelated boards do not raise the price. A dredger can still claim an unreserved log before the order is taken.

**Deliver locally.** At the farm saw hold **Sneak** to use your private locker. Cycle with **Roll** and confirm with **Primary**. Your pair goes to the farm and its logs go straight to your locker. You can supply boards even when the upstream town is empty. If the price changes, select the order again. A local delivery and a caravan compete for the same purchase.

**Use the upstream saw.** An upstream pair and a registered route are required for this option.

1. Release **Sneak** at the farm bench. From stocking, press **Roll** to see the upstream town and the price. Press **Primary** to charter the farm's Wedgeknuckle. The agreed logs and boards leave available stock together. A new upstream harvest or an expiring premium cannot change the price in transit.
2. Open **P → Water watch** to get separate bearings to Wedgeknuckle and its destination. [Raise the chalk](#follow-a-loaded-animal) to see the chosen path. During the trip these replace the last recovery at the foot of the page. Check any participating bench for progress. If the trail closes, use the reported east and south coordinates to clear the way. The animal can detour around a resident or wait with its load. An order still waiting to load after 60 seconds releases both reservations.
3. Before exchange, the dispatcher can cycle to recall at the same farm bench and confirm with **Primary**. A loaded animal must get home before either town can reuse the goods. Restoring the water alone keeps the order intact.
4. At the intake, the agreed logs enter public stock and the animal turns back with the boards. Payment is final. On arrival at the farm, use **Roll** and **Primary** to contribute the pair to common construction.

Only one trip can run on this reach at a time. A cut can fund one completed purchase across both routes. The wheel's own log and unfinished work remain in place. The last price changes only when the farm receives the boards.

### Follow a loaded animal

On Orun, take out the chalk with **Z** during a farm shipment. Look at the road near the carrier. Ordinary chalk shows the current leg, even when you look up from a work surface. Put it away to clear the arrows. A local workshop preview takes priority.

* **Single gold chevrons** follow the logs to the supplier. **Double green chevrons** follow the boards back to the farm. **Blue arrows with a stem** show a recalled payment going home. A diamond marks the unloading face beside the bench.
* **P → Water watch** shows steps left on the current leg. This counts actual terrain steps. A new route around rain or a bystander can change the distance. The marks show up to 256 steps ahead on loaded ground within 42 metres of you.
* When the carrier stops, the arrows clear. Give it room or look for the red box at a missing tread or a low turn. A handoff or writer restart also clears the line until the animal walks again.

Run `./wildbound/play pack-road` with a disposable `ORUN_TEST_DATABASE` and a Vulkan display. It records a mid-route recall and both legs of a new order in the two-peer river trial. Voxygen renders all three sets of marks with the terrain and carrier meshes. The captures and trace are under `target/orun-evidence/orun/pack/`.

### Restore a pack trail

When a carrier stops, open **P → Water watch**. Step aside if the animal needs room. If the trail is broken, check headroom and support all the way to the receiving bench. The animal keeps its cargo and tries other routes.

**Low turn.** The farm packs the logs crosswise. The return trip carries two boards the same way. Look for the red outline above the bend. Water watch gives its bearing and height, and the saw card gives all three coordinates. Leave **three clear blocks** where the animal changes axis, including the last turn toward a rack. A straight lane needs only two. Raise the low part or open another approach. A recall can reverse along the same line.

If the floor is back but the load still cannot turn, the reserved repair log returns to the wheel. Raising the roof earns no road payment. The original trade stays sealed until handoff.

A single missing public tread can get a paid repair. The journal points to the gap and the saw card shows its east, south and height coordinates. The middle mill sets aside **one real log** if available. A donation can fund an unpaid gap while the trip is waiting. Check the offer before working.

A resident other than the one who dug the hole can use normal chalk tools to fill it or place a footing, deck, floor or stair. The first change at that cell must restore a complete route. The log goes directly into the repairer's private locker at the middle mill, even if someone still stands in the way. Only one repair earns pay per interrupted order, even after recall and reissue. Self-repair, a bypass or recall releases the reservation. Unpaid work can still get the animal moving.

## Broken Arch

A pair sawn at a settlement receives its own lot number and keeps a link to the source log. Once the pair is fitted, Nell's repair slip shows the lot, the town of first entry, the town that supplied the job and the number of completed deliveries. Taking down the step returns that exact pair to its public bin. The first repair keeps its original credit.

For a public delivery, check Nell's repair slip if the worker stops. A low turn points to the ceiling block. Leave enough space to swing the boards toward the sockets. A resident standing on a socket only needs to step aside. The same pair stays on the order while you work.

**On a listed world**, bring a common log to the broken step. Any current resident can fell the orchard tree and a different resident can fit the tread. Stand beside the sockets and press **Interact**. The crossing lies on public land outside the workshop plot. It needs no workshop assignment. Check **P → Nell’s repairs → Broken Arch** to see who fitted the current step and the revision on the receipt. The name comes from the public directory even when that keeper is away. An unnamed keeper appears under the same short label as at sign-in.

Any current resident can maintain the public crossing. Wait for everyone to step off, then use **Sneak + Interact**. A hand-fitted log returns to common stock. A mill shipment returns the original pair of boards to its town. The person dismantling the step receives neither. Nell keeps the first builder on the page even when the step is missing, and credits the current installation separately. The permanent edit history records every change.

**Send a repair crew.** Place a crew flag within reach of a registered public saw in a timber workshop near the crossing. Cut a public log and collect the pair, or buy the boards through the town order. Cycle through saw actions to the repair and confirm. The named Wedgeknuckle picks up that pair, walks to the sockets, fits the step and returns to its flag. Follow the marker on Nell's page. Clear blocked landings or stand aside if work stops. The worker keeps its cargo through a server handover. Before the last stroke, the dispatcher can recall it at that saw. Withdrawing the grant or reassigning the worker also releases the boards. A dispatched pair cannot be sold or sent to another job.

Run `./wildbound/play crossing` with a disposable `ORUN_TEST_DATABASE` for two native connections after admission. The public test races the same log, reloads the crossing, checks both names, withdraws membership while the worker still holds the old roster, and retries old receipts against a replacement. Dewgullet leaves the pool with two units before the tread is removed. The same individual completes the trip after the replacement, delivering both units to the beds without a spill.

**In a legacy private save**, after a harvest, the host can use Network → Invite a visitor to find and admit a builder. Select **Assign step at B** beside the invitation after confirming the player. Repeating the search for an admitted visitor uses the same slot. The name identifies the search result. The room binds the job to that player’s permanent ID. The host can revoke it from the same panel, including after starting another search.

The store shows total timber. One reserved log remains in the store until the designated visitor presses Interact beside the three sockets. The reservation covers just this installation. Salvage, hand watering, excavation and the stop board stay with the host. Losing the host connection, recovering the ledger or ending the session releases unused timber. A completed step stays in the save. Retrying an acknowledged job returns the original receipt even after the reservation ends.

The server tests `visitor_fits_reserved_tread_over_two_native_streams` and `one_tread_grant_expires_without_duplicating_the_reserve` exercise the room and ledger with a disposable PostgreSQL campaign. The recovery test also fits the step and excavates the lower passage in one save.

On the pool side of B, the trail rises from 27 to 28 metres. The three seats at east 179, south 336–338 share one room edit. The fitted tread is six voxels high at eleven voxels per metre. It splits a one-metre climb into rises of 545 and 455 millimetres. The probe checks both directions with two and three blocks of clearance. It compares each installation and removal against fresh chunk generation. The walk test samples actual foot heights on six passes. It does not simulate a companion or water loss.

To edit the slices, change `wildbound/foundry/arch.py`, regenerate with `python3 wildbound/foundry/arch.py` and run the same command with `--check`. The three VOX files are part of the terrain package hash. Run the native sprite checks with `cargo test --locked -p wildbound-voxygen --no-default-features --features simd,singleplayer,shaderc-from-source --lib scene::terrain::sprite::test::`.

## Living routes

The carrier searches from the intake at C to the beds at A. The search reads published collision blocks in the 512 m core. It reconstructs unloaded chunks from the version 6 terrain and the room's latest edits. A step needs a dry surface, two cells of clearance and at most a metre of rise or drop. Both sides of a diagonal must be passable. Packed ground costs less to cross than soft turf when choosing a route. The exposed lip at B still spills water.

Try either trail in a fresh room. Leave the timber socket empty. As host, use **Z** for chalk, right mouse to cycle and left mouse to work. To pack a cell, dig the top block and fill the same space. Coordinates below are local east and south.

| Trail | Where to stand | Work along the row | Soil left over |
| --- | --- | --- | --- |
| North cut | South 333, except use 335 at east 185 | At south 334 dig the top block from east 176 through 185. Refill each space except 182 through 184. | 3 |
| South bank | South 341 | At south 340 pack east 175 through 178. For each east coordinate from 179 through 183 take one block from south 342 and fill one level above the ground at south 340. | 0 |

The next full trip can now reach both beds without using timber. The two trails are examples. The search has no intermediate destinations. Edits can change the next trip and redirect a carrier in mid-stride. If it loses its footing or cannot reach the destination, it keeps its water and waits for another edit. The day and night carriers save their progress separately.

With a disposable `ORUN_TEST_DATABASE`, X11 and Vulkan, run `./wildbound/play routes`. Open `target/orun-evidence/orun/routes/index.html` to scrub the crossing and inspect five Voxygen views. Each of three independent rooms first encounters the bare step. In the two edited rooms the test measures the next trip, restarting the room mid-haul before streaming B again. Two automated TCP peers join after admission and check the same animal, pouch and wet terrain within each run. Player positions are scripted. The clock samples the carrier every 100 simulated milliseconds. Walking ends at the spill or arrival. Total delivery time includes pouring. The map shows only the crossing. The adjacent `trips.json` includes the full measurements.

## Dewgullet at Reed Pool

Start in daylight. From the pump house at A, follow the carrier readout to the low side of B. Dewgullet takes two mouthfuls at C, tries the direct climb, spills one unit on the bare step and folds its ears. The wet mark at the lip survives a reload. Watch it run back to refill. A full jug in the keeper’s hands keeps priority for the shared splash cell.

Fell the orchard tree at A and fit the timber at B, or [build a bypass](#living-routes). A visitor assigned the log can fit it too. Follow Dewgullet to the upper beds at east 116, south 398. It waits if every row is already wet or reserved by the hand jug. Once it waters a row, approach the empty bowl and press **Interact** to bond. The first eligible player to accept becomes its keeper. Press **Interact** again to assign irrigation. **Sneak + Interact** pauses a working carrier. Resume with **Interact**.

After bonding, the beds need water again after 210 seconds of credited time. At dusk Dewgullet sleeps in place with its current load. Unfed rows dry out. Carrying a jug reserves room for the water in your hands. Diverting the spring at D feeds only the low row at night. The high row still needs lifted water. The carrier walks again at dawn. The spring supplies the carrier at the permanent intake. The three marked cells track the current garden round, including manual reservations, wet rows and the splash. A fresh draw replaces an unclaimed carrier splash. A completed round renews the reserve without discarding water held by the keeper. A young night carrier can share these beds. [Empty rooms](#while-the-room-is-empty) credit up to eight hours of suspended work.

The room saves individual identity, owner, progress and the route cursor in PostgreSQL. A heartbeat checkpoints movement. Each spill, pour, bond and work order commits along with its room edit. A reconnect retries the exact player request from its separate local journal. Replaying a successful order returns the original receipt. The client checks the species and model digest before sign-in. An unsupported saved carrier or content digest aborts the room transaction. Terrain version 6 and the character database stay unchanged.

**Keep a reserve for the night.** After bonding, the host can stand at the copper fitting at east 117, south 402 and press **Interact**. One local timber liner and copper elbow convert the spare herb bay into a four-unit cistern. The liner stays at the site and the elbow stays allocated until packing. This leaves the shared orchard log available for B. On duty, Dewgullet waters the beds first and makes extra trips for the tank. Storing surplus leaves the soil timer running. A full tank can cover two dry rounds, or four with the lower row supplied by D. The plate tank inside the pump house has a separate water supply. Tipping it can trip the [return pump](#repair-the-return-pump).

**Water a row now.** With an empty hand jug in daylight, press **Interact** at the copper fitting to spend one stored measure on a dry row. A ready pump repair takes precedence. Leave the tap alone to hold the water for automatic irrigation at night.

Each withdrawal subtracts from the saved reserve in the same transaction as the watered rows. When the cistern is empty, the host can use **Sneak + Interact** at the fitting to pack it and restore the planting bay. The extra bay has no harvest economy yet. The other player can own and direct the animal without receiving permission to build. Both players see the same wet cells.

Active rooms resolve every carrier tick. In the hosted comparison the mixed schedule published fewer poses, but its handoffs cost enough to erase the overall saving. The four-keeper replay keeps that schedule available for comparison. In the trial, the shortest distance between an admitted player and either carrier sets the shared schedule. Below 30 m it resolves at the room’s 30 Hz rate. At 30–80 m it samples at 5 Hz, at 80–180 m at 1 Hz, and beyond that it schedules the next phase or water change. Moving closer promotes immediately. Moving away requires a further five metres for two seconds. The camera has no vote. The room worker previews only a bounded interval on a copy and replays the elapsed steps when needed. It still receives the active clock. This trades fewer pose updates for extra work when predicting the next event.

The room saves the actor, action, pouch, path cursor, water balance, clock fraction, last resolved inputs, next wake tick, next autonomous event number and authority epoch. On a change it first finishes the elapsed steps against the old inputs, then checks the edited route. Only the committed room balance can be spent. A blocked trip waits with its current cargo. Neither a handover nor a clock sample spends an edit revision.

Run `cargo test --locked -p wildbound-server --lib -- orun::ledger::dew::schedule --nocapture` to compare 21,600 steps per schedule. The cases cover near, absent, alternating and reloaded observers. The timing samples measure the carrier rule alone. With a disposable test database the recovery case drops the publisher on an unloaded trip, reconnects, rejects the stale position and counts committed pours. The separate native two-stream exercise checks competing keepers and guest reconnection.

Run `./wildbound/play dew` under X11 and Vulkan for the nine simulation snapshots and seven fixed-pose Voxygen views in `target/orun-evidence/orun/dew/index.html`. The nine journey images use recorded room positions, daylight and mutable terrain from the accelerated test. The pose studies share a pump-house backdrop. The 32-cell comparison is a data-only fixture. Gameplay uses 48 cells and the native small quadruped gait. Edit `wildbound/foundry/dewgullet.py` for the rigid parts and `assets/common/orun/carriers.ron` for the carrier definition. Run the generator with `--check` to verify both models.

Run `cargo test --locked -p wildbound-server --lib -- orun::ledger::dew` for the accelerated day cycle and full-jug test. With a disposable `ORUN_TEST_DATABASE` named `wildbound_test_*`, add `--include-ignored` and use the broader filter `orun::` for persistence and two loopback game streams. The simulation advances the clock and scripts the repair, bond, work order, second-day installation and second-night diversion. It measures the watering cycle. Human play duration remains unmeasured.

## The south bell

Walk south from spawn with chalk put away. A wild Pleatwing rests at (117, 409). To the west the sun cup at (113, 409) offers Honey. To the east the violet at (121, 409) offers Marsh. This second flight path stays clear of the nursery hood and the [north garden](#pleatwing-in-the-herb-garden).

1. Stand on the petal south of either outer flower. Hold still for one second and press **Interact**. Follow the visitor's wings. Touching it in the first 1.5 seconds after landing sends it home.
2. When the wings open, press **Interact** within seven seconds. Any keeper who stood still at this flower can offer a hand. The room accepts the first successful offer. The new companion immediately brings that flower's pollen to the middle bell.
3. At either outer flower, the keeper can order another round trip with **Interact**. This discards the previous load. The colour at the bell changes on delivery. Pollen on the courier can wait through dry weather or a full seed shelf.
4. At the middle bell the gardener can press **Interact** to save one seed. Honey needs two wet rows and Marsh needs one. Both cost one wet row. This leaves the northern pollinator and any growing crop alone. Sow the seed with **Sneak + Interact** at the northern violet. With two wet rows and an empty shelf you can save Marsh, sow it and harvest two pods straight away.

One courier can work here at a time. A hosted transfer cancels a flight and carries the first flower, trip count and any completed load. A visiting courier occupies the bell until it leaves. A local founder that has already bonded stays out of the wild population after departure. Transfers use the Global Stable. The courier has no market listing or minting path.

Run `./wildbound/play wing` with a disposable `ORUN_TEST_DATABASE`, X11 and Vulkan. The eight Voxygen views in `target/orun-evidence/orun/wing/index.html` use the two-connection test's saved room states. Omit the database to render a recorded `bell.ron` again.

## Pleatwing in the herb garden

After bonding with Dewgullet, put away the chalk. Look north of the nursery tiles for the sun cup at (113, 391), the tidebell at (119, 391) and a wild violet at (116, 388). Coordinates give metres east and south. The keeper of the day carrier tends the garden. If that carrier has left, the young worker's keeper can tend it.

Stand still on the leaf south of a flower. After a second the wings spread and the two flowers in the journal open. Press **Interact** to call Pleatwing. It keeps one colour of pollen, visible along its wings. Call from another flower to cross them. **Sneak + Interact** on the destination leaf recalls a flight before landing. Landing replaces the pollen and leaves the previous colour on the receiving flower. After a cross, the wings fold for two seconds.

| Route | Wet rows to save | Seed | Yield per pick |
| --- | --- | --- | --- |
| Sun cup to tidebell or the reverse | 2 | Honey | Up to 5 pods with both rows wet |
| Violet to either bed | 1 | Marsh | 2 pods with one wet row, 3 with both |
| Ordinary harvest | No seed | None | 3 pods with both rows wet |

Use **Sneak + Interact** at the receiving bed to save one seed. This consumes one wet row. A later landing, a harvest or the beds drying out clears an unsaved cross. At the wild violet, **Sneak + Interact** sows the saved seed. One plant can grow while another seed waits. Each shoot by the violet represents one pick left.

Pick at the [nursery tiles](#night-nursery) with **Sneak + Interact**. Each pick costs one wet row. The pantry holds six pods. Leave at least three spaces for a full-water pick and five for the complete Honey yield. Spend pods on feeding or breeding to make room. The garden shares the room clock, wet rows and pantry. An empty room pauses flight.

### The wrong pollen

Look for the reed screen between the beds at (116, 391). When exactly one row is wet, a flight between sun cup and tidebell takes a detour. Pleatwing lands on the violet, drinks for 0.8 seconds and delivers Marsh pollen to the original destination. The gardener can recall at the requested leaf. Recall before the violet to keep the original pollen. Recall after touchdown to keep violet pollen. Press **Interact** at the screen between flights to turn the slats. Closing them keeps the direct route open, but saving Honey still takes two wet rows.

With both rows wet, fly from sun cup to tidebell. Save Honey there and sow it at the violet. Now call back from the sun cup with one wet row and the slats open. Save the unexpected Marsh seed. The two ceramic flowers on the screen record the last seed saved at each bed. Different prints lock together into one woven seal. Matching prints can be replaced. The next [pump repair](#repair-the-return-pump) uses the weave before fired clay or food, clearing both prints. The saved seed, growing crop and slat angle survive the repair.

Run `./wildbound/play pollen` to view seven room states and two local wing poses in `target/orun-evidence/orun/pollen/index.html`. It simulates the route locally when no recorded flight exists. To replay the hosted run, set `ORUN_TEST_DATABASE` to a disposable `wildbound_test_*` database, run the following command, then reopen the preview with `./wildbound/play pollen`.

```sh
ORUN_POLLEN_DIR="$PWD/target/orun-evidence/orun/pollen" \
  cargo test --locked -p wildbound-server --lib -- orun::crossing::home::pollen:: --ignored
```

## The seed terrace

The three helpers appear beside [Pleatwing](#pleatwing-in-the-herb-garden) after bonding. They share the garden with the nursery. The gardener gives orders with the chalk put away. Guests see the same holes, shade and water. Existing version 6 gardens start with a clear path and empty anklets.

**Thimbleroot (004)** waits at (115, 394). Press **Interact** beside it to spend a pod on a planting hole. Follow west for up to three holes at one metre intervals. The first leaves the usual approach open. A dense row makes loaded carriers find another route. Wait for the carrier to pass if a footprint would block it. Use **Sneak + Interact** at the westernmost empty hole to reopen the trail. The pod is spent.

Bring a saved seed to the easternmost empty hole and press **Interact**. Before the first pick you can plant more of the same cross. Each additional plant adds one pod to both picks, up to the six-pod pantry limit. Harvest at the nursery tiles. The second pick clears the plants and leaves the holes for reuse. Sowing at the violet still works if you want a clear trail.

**Dapplelid (013)** stands at (121, 391). Press **Interact** to extend its hood over the tidebell. The rows lose moisture at half speed during daylight. Dusk still dries them. Fold the hood to call Pleatwing to the bell. You can still cross the violet with the sun cup under shade. Wait for an incoming flight to land before extending the hood.

**Beadwalker (026)** works from the turquoise ring at (119, 394). Each wet row that dries leaves one drop. Picking or saving seed spends water without leaving drops. Every two seconds in an active room the walker moves one drop into an empty anklet, up to four. Uncollected drops disappear at the next drying. At the ring press **Interact** to spend two beads on one dry row. Use **Sneak + Interact** at the ring to store two beads as one measure in the fixed cistern instead. The gardener can do this even while the host has reserved a row with the jug. A missing or full cistern leaves the beads untouched. During offline production the rows can dry, but the walker waits for a player to return.

Open `target/orun-evidence/orun/terrace/index.html` after running `./wildbound/play terrace` under X11 and Vulkan. The study uses local garden rules unless you record the hosted sequence first. To record it, set `ORUN_TEST_DATABASE` to a disposable `wildbound_test_*` database and run the following commands.

```sh
ORUN_TERRACE_DIR="$PWD/target/orun-evidence/orun/terrace" \
  cargo test --locked -p wildbound-server --lib -- orun::crossing::home::pollen:: --ignored
./wildbound/play terrace
```

## Finding the Veilmist spring

After bonding with Dewgullet, go to F with the chalk put away. Pick pods before leaving A if you want to polish the lens, tie a reed blind or feed the night parent. The gardener can follow **any one** of three leads. Other residents see the same clues and the completed survey. Coordinates give metres east and south.

| Guide | Start | What to do |
| --- | --- | --- |
| 022 Sighstep | (216, 133) | Use **Interact** at the bellows. Follow the hollow notes west through (211, 133), (206, 133) and (202, 133). Each stop checks the supporting ground and headroom along the next stretch. Repair a gap or change routes. |
| 033 Moonseam | (200, 136) | After dusk, **Interact** on the southeast bank. Follow the silver ridge to the spring. The swim takes four active night seconds. Daylight and room suspension pause the swim. |
| 034 Palesleeve | (205, 136) | **Interact** to spend one pod on a meal. When the sleeve clears the lens, stand in the turquoise ring at (209, 137). **Interact** to take a bearing. A wall between the ring and the water blocks the sight. |

Use **Interact** on the north bank at (198, 133) to check the water. A pennant marks the confirmed spring. The survey records the observation without adding water to the jug or beds. You can still complete the other leads. Following the first route costs no food and works in daylight.

At the violet post at (199, 130), use **Sneak + Interact** to lash the reed blind to the posts with fibre from one pod. Plain **Interact** still spends one load of soil. Either method leaves the same blind. Keep a separate pod for the night parent. The survey and blind belong to the garden and stay there when a worker travels.

Run `./wildbound/play spring` with X11 and Vulkan and open `target/orun-evidence/orun/spring/index.html`. The study uses the local encounter rules when no hosted observations exist. To replay a recorded room, set `ORUN_TEST_DATABASE` to a disposable `wildbound_test_*` database and run the following commands.

```sh
ORUN_SPRING_DIR="$PWD/target/orun-evidence/orun/spring" \
  cargo test --locked -p wildbound-server --lib -- orun::crossing::home::spring:: --ignored
./wildbound/play spring
```

## The missing shift

The tracks lead to an extra source of food for the [night nursery](#night-nursery). Start from the nursery tiles at A or go straight to either trail with your chalk put away. Follow page 001 in the field notebook after the first rubbing. Everyone in the home shares the two observations. Your own notes record the work you did.

| Stop | What to try |
| --- | --- |
| C · Reed Pool, east 258, south 326 | Use **Interact** on the broad golden prints four metres north of the jug pool. |
| E · Mist Saddle, east 306, south 152 | Trace the narrow toes with dew between them. Both prints remain visible by day. Visit in either order or send a friend to the other stop. |
| F · Night Garden, east 201, south 130 | Stand by the east lamp. Use **Interact** to weave the blind and shade the last stretch. This uses the two observations and costs no soil or pods. An existing blind works too. |
| F · Trough | Keep the lamp covered for ten active night seconds. Watch the carrier drink, return with a full pouch and water the mint. Use **Interact** at the lamp to pick one pod. |

A full pantry holds six pods. The ripe pod waits on the stem through sunrise, a restart or a transfer. Spend a pod before picking if the pantry is full. **Sneak + Interact** at the post raises the lamp and interrupts an unfinished trip. Closing it again restarts the walk. A finished round cannot pay twice in the same night. Dawn clears unfinished progress. An empty home cannot start another round.

Before bonding, any resident can tend the lamp. The shy animal folds its fins under the light and peeks when you turn away at night. The day keeper can still feed it at the original post two metres west. Bonding stops the trip and reserves the lamp for its keeper. With the starter pod and two nights of mint you can feed the Veilmist parent once and pay the two-pod nursery meal without harvesting the beds at A. Close the lamp again after bonding. Pairing rests the parents until the egg hatches. A transfer stops work at both ends. The receiving home still needs its own blind. This garden uses spring water, so the jug, cistern and distant herb rows stay independent.

Run `./wildbound/play mist` on X11 with Vulkan and `ORUN_TEST_DATABASE` set to a disposable `wildbound_test…` database. The two-client test splits the rubbings. The ledger run closes the room with a full pouch and resumes before watering. A separate transfer test checks that picking a pod in the old home cannot claim one in the new home. Open `target/orun-evidence/orun/mist/index.html` to compare the lamp, shade and night round. Later runs can reuse the recorded `lane.ron` without a database. Rebuild the five voxel assets with `python3 -B wildbound/foundry/mist.py`.

## Night nursery

The first nursery supports one free cross per campaign. The keeper of the day carrier can be the host or a visitor. That player must bond with both parents. Other players see the family, the new shade and the shared harvest. All actions use the local room ledger.

1. After accepting the bowl at A, go to the three coloured tiles at east 119, south 396. Put away the chalk. Start with one pod. When both herb rows are wet, use **Sneak + Interact** at the tiles. Picking the upper row leaves the lower row wet and adds three pods, up to a pantry limit of six. Exit sneak before using the regular controls.
2. At F, east 199, south 130, the keeper can use **Interact** beside the flower to spend one load of soil on a reed blind. The host can dig soil outside a protected site. Alternatively, [survey the spring](#finding-the-veilmist-spring) and tie the blind with a pod. Return between 19:00 and 06:00 and offer the Veilmist one pod with **Interact**. The animal stays at the garden.
3. At A, allow the day carrier to finish its trip. While beside the tiles, **Primary** and **Secondary** toggle the day and night parent trays. Leaving the station clears the selection. Review the cost, possible coats and inherited night activity. **Interact** commits the pair. Two pods are spent once. Both parents rest for 90 real seconds. The day worker can be reassigned after hatching.
4. At the nursery press **Interact** to teach the young carrier to irrigate. Use it again to pause or resume. One pod pays for each departure. It keeps its own water at dawn, during a pause and across a restart. Harvest again before the next night. A gap in the road blocks departure until repaired. The spring and cistern get the first chance to cover demand.

For a quick comparison, leave the spring closed and the tank packed. A day worker alone sleeps through the dry round. A full cistern supplies two rounds without travel. The trained young carrier makes a trip when a row is dry and food remains. Its round trip takes game time and can be interrupted. Reopening an absent room advances the egg deadline only.

The nursery stores both parent revisions, the chosen rules and a private seed in PostgreSQL. A single transaction spends food and reserves both parents in ID order. Heartbeats and room recovery use the database clock. A birth writes the inherited rhythm, markings, resolved appearance and owner and releases both parents together. Replaying the original command returns its recorded outcome. This first population pair always passes a night allele. Its offspring has one of two coats on the existing rig. Training starts empty. The cross is free. [Hosted transfers](../README.md#move-a-companion-between-hosted-homes) preserve the recorded birth, including its original issuer. The child’s own keeper controls teaching and rest after arrival.

With `ORUN_TEST_DATABASE` set to a disposable PostgreSQL database named `wildbound_test…`, run `./wildbound/play nursery` on X11 with Vulkan. The two incubation tests each take 90 seconds. The first leaves the room running. The second reopens before and after the deadline, cuts and repairs the path, then restarts with a full pouch. The test controls keeper actions and advances travel in simulation steps. It writes public poses to `target/orun-evidence/orun/nursery/family.json`. Open `index.html` in that directory for five fixed-camera Voxygen renders at the same pre-dawn light. These omit players, HUD and plant sprites. The separate `visitor_fits_reserved_tread_over_two_native_streams` test uses two TCP peers after admission. It exercises a guest harvest, host excavation, the new blind at F, the night bond and the same pair appearing on both clients.

## First light

A Veilmist hatchling can help before its first lesson. Let a wet herb row dry naturally and watch Beadwalker carry dew to the turquoise ring on the [seed terrace](#the-seed-terrace). The keeper needs two beads to water a row by hand. A rested hatchling can carry one intact and water the same row without spending a pod.

1. Come to the nursery tiles at A (119, 396) in daylight with the chalk put away. Look for raised fins. If the youngster is still assigned to the night route, let it come home and press **Interact** to pause it.
2. Leave a dry row free of jug reservations. Use **Sneak + Interact** to send the youngster. A ready harvest takes priority, so pick it first. Follow the youngster around the west bed, past the basin and back to the north edge of the herbs. The dial tracks the roughly ten-second trip. The keeper’s field book records the dispatch on page 001.
3. Once it returns, choose whether to teach or resume the long route with **Interact**. A night haul costs one pod per departure and uses the following day’s short run. Leave the night work to the cistern or gravity feed for a night to recover. The nursery tracks daylight rows and taught night deliveries separately.

Setting out uses the day's one short run. The bead stays reserved until the pour. If another worker or the jug takes the last dry row, the bead remains in the basin. You can still store a spare pair. The room can reopen mid-trip. Dusk or a hosted transfer cancels an unfinished trip and leaves any unspent bead in the original garden. Fatigue, successful rows and the night lesson travel with the animal. Existing young start with a fresh day and zero short deliveries.

Run `./wildbound/play firstlight` with X11, Vulkan and a disposable PostgreSQL database named `wildbound_test…` in `ORUN_TEST_DATABASE`. The run waits for a real 90-second hatch, reopens with a bead in transit and checks the next morning after a night haul. Open `target/orun-evidence/orun/firstlight/index.html` for seven Voxygen views. Unset the database variable to reuse the recorded `relay.ron`.

## Repair the return pump

After bonding, filling the indoor tank without a brace or removing the brace under load trips the return pump. The amber carrier readout shows the current obstacle and an action. A carrier with water can finish its trip. The fault stops new lifts. Hand watering, the gravity channel and stored water still work.

1. At A (103, 395), use **Sneak + Interact** to brace the plate or **Interact** to drain the tank. Leave the plate level.
2. [Pitch a pile](#building-together) for Wedgeknuckle. Finish or cancel any footing in progress. A pending repair never takes soil, interrupts construction or sends the worker across the map.
3. Put away the chalk. As host, use **Interact** at the copper tap (117, 402) to request a new seal. An idle Wedgeknuckle uses a [woven seal](#the-wrong-pollen) first, then a fired seal. With no seal in stock, it makes one at the pile for one pod. The worker, failed pump and supply are checked together. Regular service at the tap resumes after the repair.
4. If the pantry is empty, [hand-water](#emergency-watering) both rows from C. Use **Sneak + Interact** at the nursery (119, 396) to harvest three pods. During a fault with an empty pantry the host can do this even if a visitor owns the carrier. A pending repair takes one pod and irrigation resumes on the next eligible shift.
5. For immediate recovery with an empty pantry and no fired seal, use **Sneak + Interact** at the tap with the builder idle. This uses the settlement’s single spare meal. Feeding, breeding and automatic work cannot spend it.

To see the cycle, use the starter pod to bond with Veilmist, leave the beds dry and assign daytime irrigation. Tip the plate, restore support and order a repair. The pump needs a seal, the builder needs food and the crop needs irrigation. After 30 seconds without progress the room drops the unstarted repair request. Queue it again at the tap or use the spare. A blocked path calls for a dry two-cell-high route. Clearing it restarts the wait. Water carried by a keeper, an occupied builder and committed parents cannot be released by the timer.

Run `./wildbound/play jobs` with a disposable `ORUN_TEST_DATABASE`. The tests cover the 899th and 900th ticks, priority ties, path changes, a failed assignment write, a replayed meal, an interrupted wait, a construction order and the two parents of a real clutch. Two automated TCP peers also check the host and distance rules at the copper tap. They compare the confirmed repair and room revision after a restart.

## Emergency watering

The north bank at C stays usable when its three marked shallows run dry. The host can draw up to the unmet demand of the two raised rows at A. One water unit covers one row. The pool reserve, jug, spilled water and irrigated rows always total three units. The spring ledger is independent. The room records the jug against the campaign and host. Only the host can operate it. No character inventory item or currency is created.

At the bare arch the server checks consecutive host positions against the uphill face of the three seats. The crossing has to pass through the step at walking height. A detour, a downhill crossing, a half-full jug and a fitted tread all preserve the load. The room retries a pending spill before it accepts a pour. A confirmed draw, spill or pour survives a restart. An abrupt shutdown before a crossing is committed can still lose the last movement sample.

The `hand_water_from_reed_pool_through_the_open_orchard` physics test starts each run at A with the orchard already clear and the same reserve. It walks the complete route until both rows are irrigated. In the detour case only the path planner avoids the three sockets. The physical step remains in place. Compare the three `hand_water` lines printed by `./wildbound/play walk`. They give round trips, planned path length, simulation ticks and the final water balance. These measurements cover a player carrying water. Companion fatigue and offline growth remain separate work.

Edit the dry and flowering slices in `wildbound/foundry/terrace.py`, then regenerate with `python3 -B wildbound/foundry/terrace.py`. Add `--check` to check the packaged files.

## Water journal

The journal moves sample vials between the pool, jug, beds and spill slots with native inventory swaps. Each step follows the campaign jug rules. In a real room the HUD reads the replicated jug. The journal cannot change that value.

From the checkout run the following test with the client build features.

```sh
cargo test --locked -p wildbound-voxygen --no-default-features \
  --features simd,singleplayer,shaderc-from-source --lib field_kit
```

Test the title screen at 100% and 150% UI scale. Open the journal with F6, the menu button or the default north face button. Repeat the primary action 50 times without changing the route. The broken step takes five actions per round including the reset. The tenth reset should leave three samples at the pool, none elsewhere. The repaired step takes three actions per round. Turn off button motion and repeat. To inspect each move, set `ORUN_TRACE=1` and `RUST_LOG=warn,wildbound_voxygen::menu::main::ui::field_kit=info` before starting the client. The sequence restarts each time the book opens.

The SVG sources live in `wildbound/foundry/field_kit/`. Run `wildbound/foundry/field_kit/bake` with librsvg after editing them. Only the PNGs in `assets/voxygen/element/ui/orun/` are loaded at runtime. The button tiles are 128 pixels square with a 32-pixel rim. The book uses a 1080 × 600 layout with a 2× texture. Labels, focus marks and the water level are drawn by Voxygen.

## Interactive report

A successful run writes `target/orun-evidence/orun/terrain.html`. Open it locally to compare stairs, spring diversion and two clearance profiles. Set `ORUN_REPORT_PATH` to save another run separately. The map shows two-metre relief samples, the exact search paths at one-block resolution and the first solid voxel hit by each camera ray. Route lengths are checked against the recorded steps. The diverter and the report use the same prototype rate function. Each open round splits nine units into six for wash, two for crops and one for spill. Gate changes update rates only. Elapsed crop growth is a separate milestone.

## Controller replay

Run `./wildbound/play walk` for the Orun physics tests followed by the terrain probe. Open `target/orun-evidence/orun/walk.html` offline. All four tests use the same seed. The report replays the first three fixtures. The fourth prints the three watering trials. Choose **Arch step** or append `#arch` to the URL for the six pool-to-arch passes. Each row seeks to the step. The dashed line shows the original foot heights in the same direction. The solid line shows the selected pass. Select a run and click a leg to seek. The elevation chart follows the character's feet. Pale yellow shows the recording across all gate states. Orange marks the current leg. The other two tabs return to independent clearance and sightline inspection.

The fixture uses the server's 30 Hz cadence, a human with height scale 128 and Voxygen's default 0.35 walking input. A steering controller follows the computed waypoints through the native character and terrain collision systems. Only the initial spawn sets position. There is no jumping, forced movement, login or connection. Intermediate sites must be reached within half a metre without braking. Timing uses simulation ticks and excludes the initial attempt to walk into the tree, the return to the start and the pause between circuits.

The first circuit leaves the orchard intact and both shortcuts shut. The reverse circuit removes the tree through the normal block update queue. The separate shortcut fixture starts with open stairs, changes the stop board at D, walks the drained cut in both directions, then refloods it and returns via C. These local edits exercise collision. Permission and save recovery are covered by separate server tests.

The files under `target/orun-evidence/orun/walk/` contain command inputs and positions for each tick, including setup. Each sample stores east, south and height in millimetres followed by the east and north controller axes in millionths. Each leg has an inclusive start index and exclusive end index. The route distance is measured along the voxel path. Actual motion can round corners. Only traces with a matching seed and package are embedded.

Run `python3 wildbound/test_walk.py` on Linux after `./wildbound/play walk` to verify that malformed or mismatched tracks leave the previous report intact. The test mutates only temporary copies.

## Reading failures

The probe reports world-space voxel coordinates. For horizontal coordinates use east = x − 1024 and south = 1535 − y. Height above the shore is z − 140. The view samples use an eye height of 1.5 blocks. The ring is viewed six metres east of the spawn to clear the orchard crown. A visible sample must hit the intended surface first. The garden sample is hidden from the pump, pool and near side of the bend.

Four controlled changes must fail in every configuration. A wall cuts the B–C fallback, a raised bed reverses a level channel reach, timber blocks the arch view, and the night carrier loses its intake. The probe restores the original blocks and reruns the affected checks. Landmark recognition and dusk visibility still need visual review in Voxygen.

## The Mordane whistle

At the brass rail just south of the Pump House (110, 405), put the chalk away. Use **Sneak + Interact** to call or join a crew for **Mordane**. Plain **Interact** calls a crew for **Pelagos**. Release Sneak before confirming the pot. The same packing rules, one-soil round trip, active contact and late packet apply to both routes. Visiting Mordane first leaves the first Pelagos landing dry.

1. From Kilnfield Caldera follow the copper tracks 16 m north under the three bells. Open **Voyage log** for a live position and beat. At the central whistle, use **Interact** to chip away the dry crust. The vein glows through the break.
2. Choose a branch. Any passenger can make the choice for the crew. A second sailing during this contact finds the same worked face. If the crew returns before choosing, the next party can start again.
3. Take the rails south. At the jetty use **Interact** to return with a discovery, or **Sneak + Interact** to leave an unfinished survey. The deciding keeper's numbered case carries the result even if another keeper takes the crew home.

| Inside Whisperstone Caves | On the next visit to the living sill at D |
| --- | --- |
| Go 16 m east. **Interact** at the amber vein to take ore. The west vent turns red. | A heatproof collar reduces the initial shock from 5 to 2 on every new exposure. The east end of the brass rail glows amber. |
| Leave the ore in place. Go 16 m west and **Interact** at the blue vent on the hollow third beat. Water cools the rock. | Follow the same sound and the local beat display. Uncovering the sill on beat 3 adds zero irritation. The west end of the rail glows turquoise. |

At the blue vent, watch **083 Tempertoe**. It taps the copper rail with alternating claws. Both rise together just before the third beat. Press **Interact** when the two pale rings flash at ground contact. The vent stays available for that entire beat. The animal draws its feet up when a keeper cuts the hot vein. Cooling the vent lets it tap again.

**A second double strike.** A passenger with a covered specimen pot can stay by the open vent. On a later third beat during this voyage, press **Interact** to invite Tempertoe. The first accepted invitation wins, even if another keeper opened the vent. A sling passenger can still open the vent. The original case and tool return with the crew. Ignore the invitation to sail home with just the reading.

**One ridge, two repairs.** At D, uncover the sill, divert the spring and have the host call Rillcomb to rake two layers of dry mineral. Claypalm can press the ridge into a patch here. Alternatively, the keeper of Tempertoe can aim at the ridge at (346, 246) and use **Sneak + Interact** to fire one ceramic pump seal. Plain **Interact** by the host still discards the ridge. Firing clears the entrance immediately. A turquoise ring between the claws means the pump has a spare. The voyage log tracks the smith's lifetime output.

**Send the smith onward.** Each home has one place for a smith and one seal in stock. Wait until the crew has landed to transfer the animal through Global Stable. Its production count travels with it. A finished seal stays at the old pump, and an exported native never reappears at the vent. A visiting smith occupies the same place while resident.

At Spring Cut the living sill is the low north cell at east 344, south 245. The beat follows the active room clock. Missing a beat at the vent leaves both choices open. Missing it on an actual cut applies the ordinary shock, or 2 with a collar. Both discoveries persist for the home and can be combined across contacts. Neither removes existing irritation or prevents strain from a dry or overloaded joint.

Use `./wildbound/play voyage` with a disposable test database for crew, return and recovery tests. Use `./wildbound/play delta` for Voxygen comparisons of both shores in `target/orun-evidence/orun/voyage/index.html`.

## Resident expeditions

On a listed world, approach the brass rail at (110, 405) with chalk put away. Use **Interact** for Pelagos or **Sneak + Interact** for Mordane. Check the prompt before pressing. An idle boat needs a captain. A recruiting boat lets you join. Each boat has four seats, including the captain. Confirm your own kit at the rail. Before departure a passenger can leave at the blue locker, even after packing. This releases their gear immediately.

Each coast has one boat. The Pelagos crew can flood the nursery while the Mordane crew cuts the seam and residents on Orun build or work. Joining the world leaves both crews unchanged. A full or absent boat leaves the other route available. Each departure spends one shared soil. With one soil left, only one boat can depart. Returning to Orun always uses the fare you already paid.

A crew that loses a member before departure must assemble again. Once at sea, you keep your seat across disconnects. If the captain disconnects, another passenger can return the crew. The boat stays at the destination until someone brings it back. Both crews use the same contact clock. The shore, mine face, tide marks and discoveries belong to the world.

The dedicated server stores active manifests in `orun_sailings`. Each keeper's ticket determines their shore and landing position. A sailing records the current package, case serials, passengers and fare. Unsailed reservations expire on restart. Update server and client together. Private and local sessions keep their original single crew, with the host as captain.

## First voyage to Pelagos

1. Dig one ordinary soil outside the protected forecourt and put the chalk away. Walk south from the Pump House to the brass rail at east 110, south 405. Approaching it shows the chart for free. Choose either destination on the first contact.
2. The captain presses **Interact** to open the manifest. The first call starts a one-minute forecast. The direct crossing lasts 20 minutes with a warning during the final five. Contacts repeat every 25 minutes of active campaign time. Opening, packing and cancelling cost nothing.
3. Every crew member, including the captain, presses **Interact** at the rail to pack a covered specimen pot. An owner can use **Sneak + Interact** to take their empty, idle day Dewgullet in a sling. Finish incubation and any irrigation order first. In private sessions a guest can instead confirm at the blue locker seven metres west before packing. That character leaves the session on departure and keeps their gear at home. Return to the room after the expedition comes back.
4. After packing, the captain can cancel with **Sneak + Interact**. With all seats confirmed during contact, **Interact** takes the whole expedition across for one shared soil. Each traveller has one numbered survey case. Carried equipment stays on the same character. No payment account is involved.
5. At Pelagos follow the timber path 18 m north to the orange post. Use **Interact** to latch the channel. Cross 24 m east to the yellow post within 45 seconds and use **Interact** again. A second player can wait at the nursery. If the flow stops, reopen the gate and try again. Green lamps and new reeds mark the rescue. The cutting travels in the case of the keeper who flooded the bed.
6. Return to the teal post by the coral sail. The captain uses **Interact** to bring the party back, or **Sneak + Interact** to leave without a sample. A remaining passenger can call the boat when the captain is absent and the home remains active. The regular packet becomes available 30 active seconds after contact ends. The fare already includes the return.
7. The first successful return fits a reed screen to the fixed cistern. Install that cistern at the copper tap and divert Spring Cut. At night, when the lower row receives gravity flow and two units reach the inlet, the screen catches the second unit. An empty cistern can now water the upper row too. A row reserved for the hand jug stays reserved.

An unconfirmed departure is released on crew loss, expiry or writer replacement. An accepted voyage survives loss of the connection, including a restart after direct contact ends. The home clock keeps running while the party is away. Existing jobs use the unloaded schedule. In private sessions, grace pauses the contact clock and never grants a second absence allowance. A travelling Dewgullet retains its identity and cannot be recalled through the stable until return.

## Send Dewgullet across the delta

Pack your day Dewgullet in a sling at the brass rail. On Pelagos, use **Sneak + Interact** at the orange sluice. Only the keeper who packed the sling can send the animal. The gate opens if dry. Sending during an existing flow uses the time left on that opening. Plain **Interact** still operates the sluice.

Watch the blue dot in the expedition log. The readout counts down to the end of the pour. A direct run takes 27.5 seconds. At high water the south loop takes 47.5 seconds, longer than a normal 45-second opening. There are several ways to help.

- Fit the Arch tread in time for a 30-second run, or use a workshop span. Dewgullet finishes its current step before turning. Wait for both feet to clear a board before lifting it.
- Extend the flow at Saltspoon or the fish intake where available. If the water stops, any crew member can reopen the sluice. A carrier already at the yellow light waits with its load and needs 2.5 seconds of flow to pour.
- Take the cutting by hand while the channel flows. The first successful delivery fills one case. Dewgullet puts it in the sling keeper's case if it completes the pour first.

A closed contact cannot award a late cutting. The next connection resumes the saved route on the passage clock. Return at the teal post to take the sample home.

## Saltspoon and the cold inlet

Look for **061 Saltspoon** on the timber rim seven metres east of the orange sluice, just north of the walkway. The tide skimmer has a wide red sieve under its bill. White salt cakes sit between the teeth. You can still rescue the nursery without stopping here.

Open the sluice. While the channel runs, approach the jaw before anyone takes the cutting. The first keeper to scrape it makes one choice for the crew this tide.

| Control | What changes |
| --- | --- |
| **Interact** | Rinse the nursery. The current latch gains up to 30 seconds, capped by the end of contact. This can buy time on the southern detour. Reopening the sluice uses its usual duration. |
| **Sneak + Interact** | Study the layers. Take a cutting from the yellow post on this voyage and return by either boat. The whole home learns to clear the screen. A different keeper may collect the cutting. |

The voyage log records the tide, time and observer. A clean jaw means a crew has already scraped it on this tide. Returning empty leaves the observation in the log. A second sailing cannot supply a missing cutting. Try on a later tide. Once the lesson is home, subsequent tides still offer a rinse.

At A, fit the fixed cistern at (117, 402) and divert Spring Cut. When the screen catches the second measure at night, a white crust builds on the copper inlet. It stays there even if both rows drink the water. During the day, leave the spring diverted and check that the pump is working. When the cistern is empty, the host can press **Interact** to scrape the screen. The fresh flow supplies one measure. Leave it for dusk or use **Interact** to water a row now. **Sneak + Interact** still packs an empty liner. Crust does not stack. Another night catch can restore it. The jug stays untouched.

The skimmer uses the landing pinned to the current voyage.

## Return at high water

The first crossing is dry even if you miss the first forecast. The next contact floods the three-metre span between the latch and nursery. Contacts alternate from that first landing. The orange and yellow posts stay put. Follow the southern blue posts for a 42 m dry route, split up before opening the gate or restore the 24 m crossing with a temporary deck.

1. Fit the step at Broken Arch once. Its receipt keeps the design even if you dismantle the original step to reuse the timber. Have three soil and one unreserved log in the store.
2. Call the crew during the forecast or high tide. At the brass chart rail the captain opens **Chalk** and uses **Primary** to pack or unpack the kit. Close chalk to confirm seats and sail. The boat spends one soil for the fare and takes two soil for the new pier and one log for three boards. The kit leaves room in the store for its return.
3. Any travelling keeper can stand at the blue post on the west bank, clear the span and use **Chalk** then **Primary** to fit the pier and tread. Keep both banks in view. Use the same controls there to lift the whole kit once before contact ends. Close chalk to operate the sluice or call the boat.
4. Unused or recovered cargo returns with the party, including on the packet. Leaving an installed deck requires **Sneak + Interact** at the ferry. Its materials stay spent. The installation disappears on settlement. Each voyage permits one fitting and one recovery.
5. Compare the chart and fixed cistern after returning. The screen label gives the first successful encounter, active second of landing and case prefix. Later cuttings cannot replace the original record. With the same two-unit inlet and an empty fixed cistern at dusk, one bed receives water before the screen and both afterwards. A local reserve of one unit can still serve both without sailing.

### Take a workshop span to Pelagos

A high-water crew can use the Broken Arch kit above or take a copy of the [shared timber span](#fit-a-span-to-the-banks). One kit fits on the boat. Without either kit the south loop stays open.

1. Keep a timber span in the workshop drawing slot. You can lift the chalk at home. The boat takes only the design, its author and a cut length. The original site, stock, permissions and work orders stay on Orun.
2. Call the high-water crew. At the brass rail, open **Chalk**. Use **Roll** (middle mouse by default) to shorten the copy one metre at a time down to three. The next press selects the Arch kit if you have its receipt, then the full drawing comes around again. The quote includes the supports down to the sand and any steps needed to descend on the far side. Check each length as moving a support into the water can increase the bill.
3. Use **Primary** to pack or unpack. A flat nine-metre span with supports every two metres needs eleven boards and two soil. At five metres it takes seven boards and two soil. Both pay one more soil for the fare. The boat checks the drawing and supplies again at departure. If either changed, unpack and choose again.
4. Stand at the west blue post. The chalk shows the deck in green and submerged supports in blue, one metre north of the original lane. Clear the span and use **Primary** to install. Follow the gold line on the chart for a 26 m route. The ink trail remains clear. Any keeper on the voyage can lift the amber pieces from the same post before contact ends. An unused or recovered kit goes back into shared stock on return. Leaving it installed spends the materials.

Run `./wildbound/play voyage` with the disposable database, then `./wildbound/play delta`. **Cut to fit** and **Recover** in the local gallery at `target/orun-evidence/orun/voyage/index.html` replay three saved states from the four-keeper test.

### Follow Shellscript

On a new high-water voyage, look for **066 Shellscript** beside the west blue post, 12 m east and 18 m north of the ferry. Its ink and the purple line on the voyage log mark a second way to operate the sluice. This is a wild guide. You can leave it alone and still use the orange post.

1. Put away the chalk and **Interact** at the west post. The snail takes eight seconds of active room time to mark three metres across the water. Its brush feet leave one curl per metre. Four short marks on each bank show the metre down to the water.
2. Take the southern loop, cross the temporary tread or ask another keeper to wait at the east blue post, 18 m east and 18 m north of the ferry. **Interact** there when the line arrives. You have until direct contact ends. A restart preserves the crossing, but returning with an unfinished line means starting again.
3. Once the line is recorded, **Interact** again at the east post to open the sluice. The yellow bed is only 6 m away. Both pulls share one 45-second window, extended to 90 seconds after a successful fish run. Neither pull resets a running timer.
4. The voyage log keeps the first complete survey for the home, including the tide, active time, both observers and the dimensions. The pull works again on later floods after the local water and both banks are checked. The low-tide intake stays independent.

## The twin arches

Two contacts after the first actual landing, the receding tide exposes a salt-banded intake on the blue southern loop. It appears on every later low tide. A missed high tide still counts. You can always take the direct walk to the nursery and leave the intake alone.

1. Open the orange sluice. Before taking the cutting, go 7 m east, turn south at the blue posts, then follow the boards east to the arches at east 14, north 8 relative to the ferry. A second keeper can wait there while you work the sluice.
2. **Interact** opens the coral fish run. A school of Copperfin begins leaping through the gate. The latch gains 45 seconds. Bring a cutting home and each latch at the immediately following high tide will last 90 seconds, even if the crew changes. Look for their copper sails in the flowing reed channel on that flood. The school follows the room chart. It has no capture or inventory entry.
3. Alternatively **Sneak + Interact** opens the blue intake if the fixed cistern has space. Bring a cutting home with the water. The cistern receives one unit on arrival if it still has space. A failed rescue or a full cistern wastes the draw.
4. Follow the loop east and north to the nursery. If time runs out, open the sluice again. Once someone turns the valve the whole room shares that choice for this contact, even after the packet, a restart or a second sailing. Only the voyage that set the valve can bring back the benefit.

Run `./wildbound/play voyage` with a disposable `ORUN_TEST_DATABASE` for solo runs and two, three and four concurrent connections. The three-seat crew divides the sluice, intake and nursery between keepers and compares the projected gate across both chunks. These tests include interrupted writes, repeated requests, a missed boat, a competing stable transfer, unloaded home chunks and night water accounting. On X11 with Vulkan, `./wildbound/play delta` writes 19 Pelagos views and 10 Mordane views under `target/orun-evidence/orun/voyage/`. Open `index.html` there to compare Tempertoe’s two hammer positions, the cooling vent, the ore, the channel, rescued bed, flooded gap, temporary deck, southern loop, both sides of the intake, the Copperfin run, the ink crossing and Saltspoon’s jaw. With `relay.ron` from the two-resident crossing, the gallery adds two views of the same passenger on the walk and at the bed. When the voyage test has written `inlet.ron`, the gallery also renders the same fixed inlet before and after scraping from two reopened room states. Check Saltspoon and the salt crust with `python3 -B wildbound/foundry/saltspoon.py --check`. Check Tempertoe with `python3 -B wildbound/foundry/tempertoe.py --check`. Check the other figures with `python3 -B wildbound/foundry/copperfin.py --check` and `python3 -B wildbound/foundry/shellscript.py --check`. The studies use the Voxygen mesher and water pass without a live client or HUD.
