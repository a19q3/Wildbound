# Wildbound implementation plan

Develop and push on `main`. Spend at least 60% of development effort on gameplay, content and art. Keep the world playable as the district grows. Use focused tests and captures when useful. Further work can proceed independently of reviews, recordings, live sessions and full regression runs. The [Orun guide](Orun.md) describes what is playable today and how to repeat a run.

## Current baseline

**Environmental memory is retired.** This supersedes the shared habits in architecture v0.37 §12.7. An Ancient responds to present contact, water, loads and damage. Do not infer routines from individual keepers or aggregate them across the population. Steps cannot anticipate arrivals, past use cannot prime an intake, and previous landings cannot score a migration route. Keep physical consequences, explicit orders and creature training. The [save upgrade](Orun.md#the-step-that-waits) also covers dormant worlds.

| Area | Working path | Boundary |
| --- | --- | --- |
| Admission | JoyID, permanent player IDs and an [operator directory](../signin/README.md#official-worlds) with automatic residency and scoped instance tickets | Publication needs a provisioned worker. Private launches remain in the development harness. Login and payment are separate. |
| Terrain | Seven authored sites and a seeded 2,048 m square district in WorldSim | Offspring relief, runoff, reservoir and migration studies run offline. |
| World storage | Operator-managed worlds, an optional [public workshop](Orun.md#public-workshop), resident wake and stay rights, PostgreSQL lease fencing, edit receipts, reconnect, limited construction delegation | The host can excavate, fill, set footings and lay timber decks on ordinary terrain. Visitors can fit a reserved tread or use a scoped footing and deck allowance. Automated peers enter after admission. |
| Companion | On-foot delivery, failed climb, repair, bonding, irrigation, sleep and surplus storage | One Wedgeknuckle carries prepaid soil to a chosen footing. Its construction claim stays with the worksite. |
| Nursery | One day parent, one night parent, a timed cross, a short daytime run, a teachable night worker and two seed varieties | One child slot per home. Hosted parents and offspring can move independently through the global stable. Local campaigns stay isolated. |
| Ecology | RTSim catchment, six capturable ledge founders and one wild Pleatwing, overflow migration, delayed return and a living seam at Spring Cut | The seam reacts to local digging, wash and support. Food and shelter use a controlled fixture. The wild group is separate from the companion. |
| Spring Cut | [The warning](Orun.md#the-warning) links the survey plate to a three-tap call, a choice of structural support or water recovery and an entry on page 002 | [Rescue the wild clutch](Orun.md#rescue-the-wild-clutch) by carrying it, building a flume or diverting the spill. The family teaches the room to reopen the sill without a shock. |
| Travel | [Mordane](Orun.md#the-mordane-whistle) caldera, shared ore or vent decision, Tempertoe capture, Global Stable transfers, fired seals for pump repair, Spring Cut tools, Pelagos contact, flooded span, deck, packet, reed screen, twin intake, Shellscript, Saltspoon and shared voyage log | One shared expedition at a time. Either destination can be first. |
| Presentation | Voxygen, Foundry voxel parts, pose studies, in-world terrain changes and bilingual guidance | Captures use the renderer offline. The first full journal and scalable art workflow still need work. |

## Arrival on Orun

The [Freeport register](Orun.md#freeport-register) links a keeper to one of six starter outfits and a first lead. New keepers can go straight to the copper ring. The witness on the desk and the ink on Nell's slip connect the opening to the south bell. A failed shot now leaves a visible firing lane.

The [public rinse bench](Orun.md#three-wax-circles) lets late arrivals practise the sidestep. A wet rubbing opens three personal bearings. The spoon rack hints at the wash bowl after the third stop. Keep the bowl accessible from the start.

Next, connect the keeper's first tool to the living seam at Spring Cut. Preserve the early route for anyone who arrives before reading the slip. Give the two pump seals a shared return scene at the same doorway. A separate art pass can extend the native face, voice and marking sets.

## Catchment decisions

The first five [Water watch](Orun.md#water-watch) observations link the living seam, passage clearance, colony migration, planting and irrigation. A gardener can bank two recovered beads for dusk while the host decides whether to release a measure in daylight. The room persists the current observation, the last recovery and a separate quiet interval per cause. The director samples measured deficits and leaves all changes to the ordinary game actions.

## Wild encounters

[Free-roaming wildlife](Orun.md#free-roaming-wildlife) uses one RTSim rule across Orun, Pelagos and Mordane. The [feeding guilds](../assets/common/orun/ranges.ron) supply the initial species, shift, appetite and boldness. The server samples real terrain and weather, projects committed individuals into native NPCs and reads their live positions and health. The first adapters cover native small quadrupeds. The named Foundry companions still use their own work, encounter and ownership rules.

Prioritize the three existing islands. Next, extend the body adapters to working companions, carry identified animals between ranges and connect player-directed pair selection to the same trait record. Keep transfer authority in Global Stable. Record a kill only from live combat. Compare herd size and available food before extending migration into unattended districts.

[The wet boot](Orun.md#the-wet-boot) connects the spawn circle to Broken Arch. Clear the jet to reverse the vanes, follow a runner to its ledge or risk a stored drop on the reed screen. [Pump House runners](Orun.md#call-a-ledge-runner) support a shared call, a defensive recoil, a timed approach, guest ownership and a one-drop relay. A captured slot stays out of the wild population after a transfer. [Wild Pleatwing](Orun.md#the-south-bell) responds to a still hand downwind. An early touch scatters it. The keeper chooses a donor and the gardener trades a wet row for a high-yield or drought crop. Its first flower, deliveries and unspent pollen travel with it. [Field notes](Orun.md#field-notes) record personal observations for all twelve species. The diary can pin a live worksite or the next survey stop. Next, link expedition returns to those observations and support sharing a survey without giving away an animal.

## The missing shift

[The missing shift](Orun.md#the-missing-shift) gives a new home a way to grow food at F before pairing the parents. Room members can split the two tracking stops. The player can cover the last stretch, keep the lamp open or reserve the parent for incubation. The spring supplies the night mint. The offspring needs food and training for the long night route. The hosted transfer check follows the parent across homes and leaves the plant, work order and harvest in their original garden.

## First light

[First light](Orun.md#first-light) connects the nursery to Beadwalker’s basin. A rested hatchling saves one bead on a single daylight row. Teaching the longer route opens an overnight shift that costs food and the next day’s short run. The keeper can leave a night to gravity feed to recover. The field book records the first dispatch and the nursery records successful rows. Hosted transfers preserve fatigue and deliveries while the garden keeps its water.

## The opening on Orun

[Nell's repair slip](Orun.md#nells-repairs) follows the runner, the broken tread, the herb beds, the pollen crossing and the two instruments. The diary can be put away. The room remembers discoveries regardless of order. The local book remembers names by individual. Each keeper's first ledge runner can ride on the pack between jobs.

[The listening head](Orun.md#the-listening-head) continues the tapping paw at Spring Cut. The wet rubbing follows the current excavation. A newcomer can practice at the bell, use a soil mould or copy the family's marks, then hear which cuts spare the living joint. A timber brace shares the ore strut's bearing and leaves the groove available for water.

The distant bell tower and its sleeping head use a nine-part Foundry figure. The roof stays fixed as the far shelf drifts through a 96 m range. The room dates the first ring sighting, first answer and most recent return crossing. Older surveys can retain their original edit without an invented date. The journal compass compares these bearings with the reconstructed coast one watch earlier. A warm pulse and a sighting or a single return wake let each keeper fit a vane and follow the tide or vent to a worksite and back to the pier. On the last page three taps underfoot precede a fourth from the southwest and the title. The camera stays free. The copper trough carries a physical wheel, spoon dial, lever and bowl. The sixth spoon answers from the trough, then the ferry replies to a newly recorded note. When a pack rider is present, it follows the first stroke onto the shelf and nudges the bowl south on the second. The ring approach plays a three-note clay call over bowed strings. The last page clears the music for the knocks and resolves the call when the title appears.

[The step that waits](Orun.md#the-step-that-waits) puts the room's support samples and the smallest resident on the same tread. A light pause can leave the door dry for one extra beat. The seven cells and any pending release survive a restart. Each new hold requires actual contact. The keeper can now fit a [return branch](Orun.md#the-return-branch). Each delayed measure can water the first row or charge a cistern. The wheel pauses under load while the second needle keeps time.

## A second heartbeat

The [opening investigation](Orun.md#a-second-heartbeat) connects the ring at G with the pulse and herb beds at A. The old sight fixes the roof but misses the moving coast. Three independent observations reveal an eye that opens on the third beat. The quiet Water watch page points toward missing observations and then the Pelagos berth. Visitors can read the same result from camp.

## Pelagos return study

The first return now records the original cutting and stamps the chart and fixed cistern. A controlled dusk replay copies the saved carrier and holds demand and inlet flow fixed. An empty lined cistern reaches one row before the screen and two afterwards. One stored unit also covers the upper row without travel.

The next contact floods one edge. The 42 m southern walk and the 24 m temporary crossing share the original posts and timer. The sailing ledger keeps the Broken Arch design, kit, fitting, salvage and return together across publisher changes. Automated solo and four-seat returns cover a missed boat, administrator loss, repeated delivery, interrupted settlement and restart during closure. The old landing remains available for a previously accepted manifest.

The field journal now pairs the original cutting with the latest shared intake observation. On a later ebb, keepers can send one measure home or open the fish run. Copperfin surface at the twin arches and move to the flowing reed channel on the next flood after a successful return. Only one portable design and one prepared worksite are available. Cross-home sales stay independent of travel.

[066 Shellscript](Orun.md#follow-shellscript) leaves an eight-second ink trail beside the flooded span. Reading both ends teaches the whole crew an eastern sluice pull. The live marker follows active room time and disappears when contact ends. The completed survey persists alongside the cutting and twin-arch record. This Pelagos observation is separate from the twelve personal Orun pages.

[061 Saltspoon](Orun.md#saltspoon-and-the-cold-inlet) offers a shared choice on the first crossing and later tides. Rinse the channel to extend one latch, or study the jaw and bring the cutting back on the same boat. The crew can split the observation and harvest. The first delivered lesson persists across later visits. A night catch leaves crystals on the fixed inlet. A keeper can see the crust before learning its use. After learning, the host can clear it to catch one daylight measure with the spring still diverted.

## Rainstep Terraces and Veilmist Vale

The next content target is ten hours across several visits to Orun. Keep the three-species pilot available for comparison. Rainstep Terraces and Veilmist Vale share water, labour and food with the underground channel at Spring Cut. Each batch should change a decision a player can make.

| Batch | Field Guide candidates | Decision to observe |
| --- | --- | --- |
| A | 001 Dewgullet, 002 Wedgeknuckle, 003 Pleatwing | Invest in a better route, reschedule water or use the labour for seed production. |
| B | 005 Spoutail, 007 Rillcomb, 008 Claypalm | Divert a channel for repairs or haul water past the works. Spring Cut now supports raking a ridge, wet or carried-water repairs, drying and priming a bypass. The ridge narrows the east entrance until a keeper shovels it away or uses the clay. |
| C | 004 Thimbleroot, 013 Dapplelid, 026 Beadwalker | Balance planting density, shade, pollinator access and the width of the loaded trail. |
| D | 022 Sighstep, 033 Moonseam, 034 Palesleeve | Locate an existing spring by tracking, returning at night or restoring the survey lens. |

The first twelve companions have native poses and field interactions. On [the seed terrace](Orun.md#the-seed-terrace), dense planting redirects the water carriers. A hood slows water loss and blocks a landing. Beadwalker can recover one wet row from two drying rows. These three helpers live at the garden. In [Veilmist Vale](Orun.md#finding-the-veilmist-spring), following tracks, waiting for night or clearing a lens lets the keeper secure a reed blind without hauling soil. These encounters use fixed sites. Personal observations persist locally. Expedition history still lives on the chart.

[Pleatwing](Orun.md#pleatwing-in-the-herb-garden) now carries one pollen colour at a time. The keeper can exchange a wet row for two higher yields or two low-water harvests. Keep manual watering and emergency food available. Compare a first water route, a night shortage, a redesign after a habitat change and a return with an inherited worker or a revised crossing. The first, third, sixth and tenth hours are observation windows. Players can solve problems earlier. Use the pilot to compare alternate solutions, changes of worker, recovered failures and voluntary returns as the roster expands.

Foundry definitions describe a visible cue, conditions, a supported action, costs and the outcome. Resolve references and translations in a versioned manifest. Verify compatible rigs, route clearance and resource balances. Use native server reservations, release on interruption and replay committed observations across reload. RTSim can surface one incident at a time from measured flow, access, seam wash, habitat pressure or flower visits. A clue cannot create stock. Share existing capabilities first. Share rules across species where they lead to distinct choices.

## Asset work alongside the district

Continue the optional Freeport market alongside gameplay development. Every port and the field journal should read one order revision, set of terms and settlement status. Keep each offer to one entitlement. Preserve the two-home sale and rollback test as the content grows. The first settled route now supports [offline recovery](spore/README.md#restore-skills-without-the-operator). The [development order book](spore/README.md#freeport-order-and-receipt) now issues without a preselected buyer, records signed listings, cancellations and short reservations, and exports the successful order for independent replay. The [JoyID profile](spore/README.md#joyid-cell-locks) now spends test cells under the pinned wallet program on the development chain. The [return sale](spore/README.md#resale-after-recovery) links two openings through a signed rest and preserves the original identity. The isolated paid channel now settles consideration and title together on cooperative and disputed exits. The development stable now reconciles both receipts and rechecks both cells on each dispatch. The public market remains unconnected.

Routine work and experience use server records. Evaluate bounded, expiring grants for batches of permanent lessons. Keep evolution, breeding rights, sale and exit under explicit approval. Measure locked pair capacity, refundable state capacity and fees separately before comparing shared custody and delayed minting. Ordinary deposits and withdrawals remain lower priority.

## Settlement progression

Follow the construction and working settlement sections of the architecture, §19.1–19.9. Teach the next operation where its prerequisite becomes useful. Ordinary building draws from in-game stores and works without a wallet balance.

| Stage | What opens it | What changes for the player |
| --- | --- | --- |
| Hand work · available | Exposed ground, soil and the orchard log | Cut a path, pack a bank, lay a footing or restore a crossing. |
| Earthworks · available | A footing and two more loads of soil | [Press bricks and split tiles](Orun.md#from-spoil-to-a-covered-opening). Build piers, bridge a gap and project eaves. Reuse a machine pad to keep timber free. |
| Joinery · available | A managed coppice, reeds and temporary hand tools | [Build a roofed landing](Orun.md#a-roofed-landing-from-six-logs), split wood faster under cover and climb supported treads to a second floor. |
| Framing · available | Two boards and a post | [Extend an upper floor or roof by one cell](Orun.md#extend-a-timber-span). A keeper can fit the beam by hand or mark the span for direct delivery and installation from a bench. Section relocation remains open. |
| In-place refits · available | An installed structural part in reach | [Replace a support, walking surface, footing or roof](Orun.md#replace-a-part-in-place). Inspect the net exchange, retain valid attachments and reuse paid materials. The same rules cover both sides of a chunk seam. Service rerouting and multi-cell replacements remain open. |
| Gravity and firing · available | Bench, pressed clay, a vented kiln and the cistern can | [Route water across a drop](Orun.md#gravity-and-fired-pipe), recover gutters and fire a sealed return line. |
| Workshop orders · available | A bench or kiln, even before supplies arrive | [Make two or keep four on the rack](Orun.md#workshop-orders). Rush the next pair or protect timber, pipe and copper supplies for hand work. Stop a repeat order and collect the paid batch. |
| Workshop deliveries · available | One work flag and a nearby station with an order | [Dispatch Wedgeknuckle](Orun.md#haul-to-the-flag) for one or two trips. Mark both directions with chalk, keep the lane open and take a stranded load by hand. |
| Copper · available | Green seams at Spring Cut, charcoal and a vented kiln | [Bend a second elbow or isolate a branch](Orun.md#copper-and-isolation-valves). Share a pouch across a raised tank and the fixed trough. |
| Building services · planned | Shelter, heat and measured flow | Add cross ventilation, weatherproofing, heat and power connections. |
| Crew production · in progress | Work flag, ordered bench and a reachable support | One reserved pair, a visible working face and an empty return walk. [Build a shared walkway](Orun.md#build-a-walkway-together) from a flag, one load at a time. Linked bins, worker shifts and delegation across sites remain open. |
| Shared plans · in progress | An existing assembly or a bank within reach | [Trace, rotate and share one drawing](Orun.md#shared-workshop-drawing) or [draft a timber span](Orun.md#fit-a-span-to-the-banks). Adjust length, rise, support spacing and the base material before pinning. Reuse matching parts and fund each new piece independently. Assign the missing structure to Wedgeknuckle and split the work with another keeper. Machines and water lines still need hand fitting. Crews can [cut a copy for one high-water site on Pelagos](Orun.md#take-a-workshop-span-to-pelagos) and recover the materials. Multi-design libraries, other destinations and transactional relocation remain open. |

## Implementation order

1. **Free construction.** The first increment covers individual cells, shared materials, host permissions, support checks and recovery across a chunk seam. Keep the orchard and gallery as optional lessons. Use the settlement progression above for the next parts and production chains.
2. **Breeding.** The first cross runs at A and F. Both live and suspended incubation produce one recorded child, with night activity inherited and irrigation learned separately. Additional families and species remain open.
3. **Companion construction and cooperation.** The crew test covers a bounded visitor grant, a cross-chunk haul and installation, removal of permission during travel, a takeover after restart and a race for the last log. Carriers now find their way over the room's collision surface. The route comparison covers the bare step and two player-built trails, including a restart during transport. The construction tests compare pickup, arrival, transaction rollback and lost publication against uninterrupted work. A full store holds the original unit for return. Capture and defensive behaviour remain open.
4. **Persistent settlements.** The portable cistern connects to the buried header directly or through player-built gutters and fired pipes. Tests compare head, bearing load, overflow and measured withdrawal at two elevations, including a night release, a disconnected outlet and salvage retries after rebuilding. The Spring Cut joint responds to the pump, lost support, clearing and restored wash. Four clients observe its recovery across unload and restart. Hosted homes now run on a leased native worker. The issuer allocates one instance per concurrent wake and the room preserves its clock and roster across replacement. Hosted captures, eggs, births and construction workers have exclusive assignments. A guest can recall an irrigation worker from a sleeping home. The four-keeper replay compares full and mixed schedules through a flooded crossing and a cold restart. Work can continue beyond the last loaded chunk. Assigned irrigation, garden water and reversible wash share one eight-hour suspension allowance. Incubation continues on absolute time. A tipped plate can interrupt irrigation. The host can reassign an idle builder, harvest a hand-watered crop or use a separate emergency meal. A 30-second cycle releases the unstarted repair order and preserves construction, cargo and committed parents.
5. **Travel and inheritance.** The first Pelagos trip joins the active crew and optional Dewgullet on one manifest. Personal survey cases, landing records and the returned reed screen survive restart. The offspring study now derives catchments, seams, exclusive forage and corridors from each birth. It follows six individuals through a blocked crossing and a return without changing the live definition or seven sites. The southern detour now links later low tides to a fish run or a clean draw. The field book maps the current crossing, records the first screen and shows the most recent intake observation.
6. **Portable creatures and characters.** Keep player IDs, JoyID sessions, home rights, personal inventory and payment authority separate from transferable character rights. The local Morph asset exercise now carries an Orun-born Dewgullet through issuance, work, handover and atomic wallet sale. The registry now verifies per-operation JoyID approvals with generated credentials in the devnet exercise, changes the caretaker and restores the learned skill in two homes. Keeper still uses a synthetic birth. A separate MORPHMX2 development chain now settles the signed beneficiary, updated skills and CKB consideration together for both classes. The Dewgullet path now binds these receipts to the stable, including buyer-only dispute resolution, old-save rejection and a later standalone RNA update. The first Freeport order now follows the same assignment through match, rollback and delivery. The private registry binds main-key JoyID inputs and payout locks to each verified account. A trained animal can now re-enter custody after a standalone rest. Both parties can recover the two orders and their intervening history offline. The [Voxygen diary](spore/README.md#voxygen-freeport-journal) reads the private order book and historical receipts. A private devnet player can list an idle animal, reserve an offer or cancel an unpinned listing through JoyID and a separate channel signature. The two-home exercise uses those HTTP routes for both sale cycles. Matched players review the pinned input groups, funding record and sale independently. Completed replies survive logout and issuer restart. The [private operator](spore/README.md#private-freeport-operator) constructs funding and cooperative exits, follows the signed transaction journal, reconciles observed exits and freezes a deposited animal on rollback. Two workers now recover a lost broadcast response and the same signed sale on both exit routes. The diary lets both participants reserve their own indexed inputs, inspect up to eight work and handover records and approve a buyer-only cooperative closing fee. Past orders and offline receipts retain each cycle's training log. A hosted delivery now supplies signed evidence for the seller's lessons before listing and for each buyer's first shift. The operator drafts the work history from fenced edits. Each desktop channel signer endorses the variable-length journal in the sale review. Both parties can independently download and verify a compact signed archive. Next carry pending work through multiple checkpoints for long careers. Keep training separate from order approval, JoyID login and operator retries.
7. **Optional settlement.** The isolated field station now tests reservations, late credits, compensation accounting and one persistent incubation per verified transition. Keep paid UI disabled. Free play and authentication stay independent of Morph.
8. **Distribution.** Expand the native asset set, journal and accessibility from working game states. Audit runtime assets, attribution, source availability and compatibility on a clean install and a saved return.

## Evidence

- Use [`./wildbound/play spore-growth-registry --dispute`](spore/README.md#paid-handover-between-two-homes) to settle a trained hatchling with the registry offline. Omit `--dispute` for cooperative close. Use `spore-growth-film` to render the disputed replay.
- Use `./wildbound/play spore-film` after a matching registry run to render the English Voxygen replay. Keep the MP4 outside source control.
- Use [`./wildbound/play spore-registry`](spore/README.md#two-home-registry-exercise) for a native hatch, two operator homes, stable reservations, approvals, rollback and post-sale caretaker rights.
- Use [`./wildbound/play spore-growth`](spore/README.md#paid-growth-channel) for in-channel payment, skill progression, disputed exits and recovery from settlement witnesses.
- Use [`./wildbound/play spore-chain`](spore/README.md#ckb-development-chain) to verify native Type IDs, cooperative and disputed settlement, exact transaction replay after reorganisations and both owners after a node restart.
- Use [`./wildbound/play spore`](spore/README.md) for both individual handovers, independent signature replay, lineage checks and paired exit derivation.
- Use [`./wildbound/play orders` and `./wildbound/play station-orders`](station/README.md) for isolated reservation races and four devnet births.
- Use [`./wildbound/play station`](station/README.md) to compare the pinned Hub and SDK with signed development-channel states and both terminal payout paths.
- Use [`./wildbound/play habitat 0`](../README.md#follow-a-juvenile-colony) for the sibling and control maps, per-bank resources and interrupted RTSim passage. Repeat the same command to check the frozen surveys.
- Use [`./wildbound/play voyage`](Orun.md#first-voyage-to-pelagos) for the crossing ledger and native peer test. Render the delta with `./wildbound/play delta`.
- Run the [home tests](Orun.md#hosted-home-recovery) for simultaneous wakes, resident continuity, old-writer rejection, sleeping transfers and native process shutdown.
- Use [`./wildbound/play away`](Orun.md#while-the-room-is-empty) for dated absences, repeated wakes, a failed checkpoint and the 1,000-garden comparison.
- Run [`./wildbound/play jobs`](Orun.md#repair-the-return-pump) to exercise a stalled pump, crew contention, manual recovery and the remaining wait after a restart.
- Use [`./wildbound/play replay`](Orun.md#four-keeper-replay) for matching receipt IDs, completion ticks, work reservations and nursery output across three copies of a hosted save.
- Use [`./wildbound/play work`](Orun.md#free-construction) for the two-peer edit, restart and salvage trace.
- Use [`./wildbound/play crew`](Orun.md#building-together) for the visitor grant, Wedgeknuckle installation and final-log race.
- Use [`./wildbound/play recovery`](Orun.md#construction-recovery) for the two-observer installation and return comparisons.
- Use [`./wildbound/play routes`](Orun.md#living-routes) for a timed replay of the crossing, spills, deliveries and both clients' terrain.
- Use [`./wildbound/play tank`](Orun.md#portable-cistern) for four water balances and the corresponding Voxygen views.
- Use [`./wildbound/play art`](../README.md#preview-the-companions) to compare twelve live rigs without a server. Add `bake` to regenerate the source-derived models.
- Use [`./wildbound/play spring`](Orun.md#finding-the-veilmist-spring) to compare the three leads and the north bank in ten native frames.
- Use [`./wildbound/play nell`](Orun.md#a-second-heartbeat) for the distant head and the wash instrument. A disposable database adds the two-peer bowl and branch recordings.
- Use [`./wildbound/play channel`](Orun.md#channel-companions-at-spring-cut) for the east landing companions, the clutch, the post and both states of the rescue bell, with or without a room recording.
- Use [`./wildbound/play wash`](Orun.md#living-seam-at-spring-cut) for ten Spring Cut views, the four-client replay and six return times.
- Use [`./wildbound/play nursery`](Orun.md#night-nursery) to check a timed hatch, a blocked route, interrupted travel and night irrigation.
- Use `./wildbound/play walk`, `inlet`, `family` and `watershed` for movement, regeneration and offline inheritance.
- Use `./wildbound/play dew` and `colony` for the two-night replay and the pump intervention. Compare delivered water, actor IDs and ownership using the [database and loopback commands](../README.md#build-and-verify).
- Use the sign-in tests separately from the room transports. Record simulated duration and observed runtime separately. Keep private specifications, credentials, local saves and large captures out of the repository.
