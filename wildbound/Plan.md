# Wildbound implementation plan

Work on `main` and push each tested increment. Keep the room playable while adding the next interaction. Use automated evidence for progress. The [Orun guide](Orun.md) describes what is playable today and how to repeat a run.

## Current baseline

| Area | Working path | Boundary |
| --- | --- | --- |
| Admission | JoyID and persistent player IDs, embedded and dedicated entry points | Names are optional. Login and payment have separate lifecycles. |
| Terrain | Seven authored sites and a seeded 2,048 m square district in WorldSim | Related landforms and dam tests run offline. |
| Room | PostgreSQL room lease, edit receipts, reconnect, limited construction delegation | The host controls terrain and the planting bay. Automated peers enter after admission. |
| Companion | On-foot delivery, failed climb, repair, bonding, irrigation, sleep and surplus storage | One tracked carrier. The day-cycle test scripts player actions. |
| Ecology | RTSim catchment, six wild individuals, overflow migration and delayed return | Food and shelter use a controlled fixture. The wild group is separate from the companion. |
| Presentation | Voxygen, Foundry voxel parts, pose studies, in-world terrain changes and bilingual guidance | Captures use the renderer offline. The first full journal and scalable art workflow still need work. |

## Implementation order

1. **Preserve world identity.** Give each Ancient a versioned definition. Bind the campaign to its existing terrain digest and authored coordinates. Freeze offspring anatomy, climatic inputs, generation rules and drainage identity at birth. Reopen without evaluating the current parents. Hold seeds fixed when testing a single inherited change.
2. **Make settlement consequences persistent.** Carry the pump pulse into local wash, irritation and load. Account for each withdrawal once. Connect work and crop timers to grace and bounded suspension. Keep wild movement paused while suspended. A return should explain the change in the journal.
3. **Finish the night choice.** Add the night population, a visible work and rest trade-off, shared food, a nursery and inheritance. Track both parents and one hatch deadline. Reuse the current carrier and keep storage and manual watering viable. Extend population rules through seasonal reproduction, competition and then predator pressure.
4. **Broaden cooperation.** Extend delegated work to terrain and channels across chunk boundaries, then companion defence. Replay edits, claim races, reconnects and host changes using scripted clients. Exercise four players and report frame time, traffic and correction separately from rule timings.
5. **Connect the islands.** Use body-local coordinates, a route forecast and a distant chart. Start with another offline catchment. Introduce a visit, a return and a single durable transfer before allowing settlement on an offspring. Preserve the source on failed handoffs.
6. **Keep Morph optional.** Exercise the sibling implementation through a separate test harness with disposable balances. Bind a station job to its invoice and confirmed receiver credit. Cover holds, expiry, outbox replay, compensation and independent exit. Keep signing and recovery outside the game server. Free play must work with this service absent.
7. **Ship the playable route.** Expand the native asset set, journal and accessibility from working game states. Build the distribution asset list from runtime use and data references. Check a clean install, saved return, attribution, source availability and compatibility for both products. Retain upstream history and the original credits as product dependencies are isolated.

## Evidence

- Use `./wildbound/play walk`, `inlet`, `family` and `watershed` for movement, regeneration and offline inheritance.
- Use `./wildbound/play dew` and `colony` for the two-night replay and the pump intervention. Compare delivered water, actor IDs and ownership using the [database and loopback commands](../README.md#build-and-verify).
- Use the sign-in tests separately from the room transports. Record simulated duration and observed runtime separately. Keep private specifications, credentials, local saves and large captures out of the repository.
