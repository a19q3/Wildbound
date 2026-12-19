//! Project one committed wildlife record per sector into ordinary NPCs.
//! The projection holds entity handles, never a second population clock.
use super::{Client, Entity, Instant, Job, Room, State};
use crate::state_ext::StateExt;
use common::{
    LoadoutBuilder,
    comp::{
        self, Alignment, CharacterState, Content, Health, Player, Pos, Vel, agent::Target,
        quadruped_small,
    },
    orun::{
        crew::{self, Ground},
        work::{Tile, eaves},
    },
    resources::{Time, TimeOfDay},
    rtsim::NpcActivity,
    terrain::{BlockKind as K, TerrainGrid},
    vol::ReadVol,
    weather::WeatherGrid,
};
use common_net::msg::orun::{RangeNote, RangeSign, voyage::Port};
use rtsim::rule::orun::range::{
    Animal, Cover, Goal, Herd, Patch, Point, Sighting, Survey, Visitor,
};
use specs::{Builder, Join, WorldExt};
use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};
use vek::{Vec2, Vec3};

type Sector = Vec2<i32>;
pub(super) type Reading = (Sector, Herd);
pub(super) struct Batch {
    pub port: Port,
    pub sent: Instant,
    pub frames: Vec<(Sector, Option<u64>, Survey)>,
}

#[derive(Default)]
pub(super) struct Projection {
    elapsed: Duration,
    port: Option<(i64, Port)>,
    pending: bool,
    updates: Option<Vec<Reading>>,
    herds: HashMap<Sector, Herd>,
    actors: HashMap<(Sector, u32), Entity>,
    husks: HashMap<(Sector, u32), Entity>,
    fatal: HashMap<Entity, (Point, common::uid::Uid)>,
}

impl Room {
    pub(crate) fn range_member(&self, e: Entity) -> bool {
        self.0.as_ref().is_some_and(|r| {
            r.ranges
                .iter()
                .any(|range| range.actors.values().any(|&a| a == e))
        })
    }
}

fn attacker(h: &Health) -> Option<common::uid::Uid> {
    let hit = h.last_change;
    if hit.amount < 0. && matches!(hit.cause, Some(common::DamageSource::Attack(_))) {
        return Some(hit.damage_by()?.uid());
    }
    None
}

// A lethal blow may remove the NPC before the next one-second survey.
// Keep its final position and attacker only until that loss is committed.
pub(crate) fn last_hit(state: &State, entity: Entity) {
    let ecs = state.ecs();
    if let Some(h) = ecs.read_storage::<Health>().get(entity)
        && (h.should_die() || h.is_dead)
        && let Some(uid) = attacker(h)
        && let Some(p) = ecs.read_storage::<Pos>().get(entity)
        && let Some(mut room) = ecs.try_fetch_mut::<Room>()
        && let Some(session) = &mut room.0
        && let Some(range) = session
            .ranges
            .iter_mut()
            .find(|r| r.actors.values().any(|&e| e == entity))
    {
        range.fatal.insert(entity, (p.0, uid));
    }
}

fn sector(port: Port, p: Point) -> Sector {
    match port {
        Port::Orun => p.xy().map(|v| (v as i32).div_euclid(96)),
        Port::Mordane | Port::Pelagos => Vec2::zero(),
    }
}

fn clear(grid: &TerrainGrid, p: Vec3<i32>) -> bool {
    (0..=1).all(|z| {
        grid.get(p + Vec3::unit_z() * z)
            .is_ok_and(|b| b.kind() == K::Air && !b.is_solid())
    })
}

// Only the local pack animal's current footprint blocks a lane.
// Its waybill and planned destination do not.
pub(super) fn trace_bank(frame: &mut Survey, grid: &TerrainGrid, room: Option<&Room>, port: Port) {
    let pack = room
        .filter(|_| port == Port::Orun)
        .and_then(|r| r.0.as_ref()?.pump.river_saw?.caravan?.feet)
        .map(crew::centre);
    trace(frame, &Ground {
        grid,
        drips: &[],
        actors: pack.as_slice(),
    });
}

// The path belongs to this observation, never to the ledger. Several
// animals can share a start, especially at birth or after a handoff.
fn trace(frame: &mut Survey, ground: &Ground<'_>) {
    let feet = |at: Point| at.map(|v| v.floor() as i32);
    let mut distances = HashMap::new();
    frame.trace(|from, to| {
        let pair = (feet(from), feet(to));
        *distances
            .entry(pair)
            .or_insert_with(|| ground.walk_distance(pair.0, pair.1, 2048, 96))
    });
}

fn grass(grid: &TerrainGrid, p: Vec3<i32>) -> Option<u8> {
    if !clear(grid, p) {
        return None;
    }
    Some(match grid.get(p - Vec3::unit_z()).ok()?.kind() {
        K::Grass => 3,
        K::Earth | K::Sand => 2,
        // Thin lichen on bare rock. Hot columns cannot support a bed.
        K::Rock => 1,
        _ => return None,
    })
}

pub(super) fn measure(
    eaves: &eaves::Survey<'_, impl Fn(Vec3<i32>) -> Option<Tile>>,
    weather: &WeatherGrid,
    at: Point,
) -> Option<Patch> {
    let grid = eaves.grid;
    let p = at.map(|v| v.floor() as i32);
    let rain = weather.get_interpolated(at.xy()).rain >= 0.1;
    let mut exposure = Cover::Open;
    let mut food = 0;
    let mut shelter = 0;
    let mut moisture = 0;
    grid.get(p).ok()?;
    if let Some(cover) = grass(grid, p) {
        moisture = cover + 1;
        if eaves.covered(p) {
            exposure = Cover::Eave;
            shelter += 2;
        } else if eaves.splashed(p, weather) {
            exposure = Cover::Drip;
        }
        for d in [
            Vec3::unit_x(),
            -Vec3::unit_x(),
            Vec3::unit_y(),
            -Vec3::unit_y(),
        ] {
            let q = p + d;
            if let Some(n) = grass(grid, q) {
                food += n;
                shelter += 1;
            }
            if grid.get(p + d * 3).is_ok_and(|b| b.is_solid()) {
                shelter += 1;
            }
            if (-2..=0).any(|z| {
                grid.get(p + d * 4 + Vec3::unit_z() * z)
                    .is_ok_and(|b| b.kind() == K::Water)
            }) {
                moisture += 1;
            }
        }
    }
    Some(Patch {
        at,
        food,
        shelter,
        moisture,
        rain,
        cover: exposure,
    })
}

// Sample the loaded surface, including player edits. Keep three separated
// sites on the same shelf. No station or quest coordinate participates.
fn discover(
    eaves: &eaves::Survey<'_, impl Fn(Vec3<i32>) -> Option<Tile>>,
    weather: &WeatherGrid,
    port: Port,
    origin: Point,
) -> Vec<Patch> {
    let grid = eaves.grid;
    let mut beds = Vec::<Patch>::new();
    for radius in [14., 21., 29., 35.] {
        for step in 0..24 {
            let (y, x) = (step as f32 * 2.3999631).sin_cos();
            let col = origin + Vec3::new(x, y, 0.) * radius;
            if sector(port, col) != sector(port, origin) {
                continue;
            }
            let base = col.map(|v| v.floor() as i32);
            let Some(p) = (-5..=4)
                .rev()
                .map(|dz| base + Vec3::unit_z() * dz)
                .find(|&p| grass(grid, p).is_some())
            else {
                continue;
            };
            let at = p.as_::<f32>() + Vec3::new(0.5, 0.5, 0.);
            if beds.iter().any(|b| b.at.distance(at) < 9.) {
                continue;
            }
            if let Some(b) = measure(eaves, weather, at)
                && b.shelter >= 3
                && b.food >= 3
                && [-1, 1]
                    .into_iter()
                    .all(|s| grass(grid, p + Vec3::unit_x() * s).is_some())
            {
                beds.push(b);
                if beds.len() == 3 {
                    return beds;
                }
            }
        }
    }
    beds
}

fn observers(state: &State, port: Port) -> Vec<Visitor> {
    let ecs = state.ecs();
    let room = ecs.read_resource::<Room>();
    let mut visitors = (
        &ecs.read_storage::<Player>(),
        &ecs.read_storage::<Client>(),
        &ecs.read_storage::<Pos>(),
        &ecs.read_storage::<CharacterState>(),
        &ecs.read_storage::<Vel>(),
        &ecs.read_storage::<Health>(),
        &ecs.read_storage::<comp::Presence>(),
    )
        .join()
        .filter(|(p, _, _, _, _, h, presence)| {
            room.0
                .as_ref()
                .is_some_and(|r| r.fleet.position(&r.chart, p.uuid()).0 == port)
                && !h.is_dead
                && !h.should_die()
                && matches!(presence.kind, comp::PresenceKind::Character(_))
        })
        .map(|(p, _, pos, cs, vel, _, _)| Visitor {
            at: pos.0,
            id: p.uuid(),
            quiet: cs.is_stealthy() && vel.0.magnitude_squared() < 0.1,
        })
        .collect::<Vec<_>>();
    visitors.sort_by_key(|v| v.id);
    visitors
}

impl Projection {
    pub(super) fn receive(&mut self, epoch: i64, port: Port, readings: Vec<Reading>) {
        if self.port == Some((epoch, port)) {
            self.pending = false;
            self.updates = Some(readings);
        }
    }

    pub(super) fn disconnect(&mut self) { self.port = None; }

    fn sample(&self, state: &State, port: Port, visitors: &[Visitor]) -> Batch {
        let mut grouped = BTreeMap::new();
        let weather = state.ecs().read_resource::<WeatherGrid>();
        let night = state
            .ecs()
            .read_resource::<TimeOfDay>()
            .day_period()
            .is_dark();
        let grid = state.terrain();
        let room = state.ecs().try_fetch::<Room>();
        let eaves = eaves::Survey {
            grid: &grid,
            tile: |p| room.as_ref()?.0.as_ref()?.work_tile(p),
        };
        for v in visitors {
            let key = sector(port, v.at);
            grouped.entry((key.x, key.y)).or_insert(v.at);
        }
        for (&key, herd) in &self.herds {
            if herd
                .animals
                .iter()
                .any(|a| visitors.iter().any(|v| v.at.distance(a.at) < 55.))
            {
                grouped.entry((key.x, key.y)).or_insert(herd.beds[0].at);
            }
        }
        let positions = state.ecs().read_storage::<Pos>();
        let health = state.ecs().read_storage::<Health>();
        let players = state.ecs().read_storage::<Player>();
        let ids = state.ecs().read_resource::<common::uid::IdMaps>();
        let mut frames = vec![];
        for ((x, y), at) in grouped {
            let key = Sector::new(x, y);
            let mut frame = Survey {
                night,
                visitors: visitors.to_vec(),
                ..Default::default()
            };
            let cursor = if let Some(herd) = self.herds.get(&key) {
                frame.patches = herd
                    .beds
                    .iter()
                    .filter_map(|b| measure(&eaves, &weather, b.at))
                    .collect();
                for a in &herd.animals {
                    let Some(&e) = self.actors.get(&(key, a.id)) else {
                        continue;
                    };
                    let fatal = self.fatal.get(&e);
                    let pos = positions
                        .get(e)
                        .map(|p| p.0)
                        .or_else(|| fatal.map(|f| f.0))
                        .unwrap_or(a.at);
                    // Live actors have no chunk anchor. Only this projection
                    // unloads them, removing the handle before deletion.
                    let hp = health
                        .get(e)
                        .filter(|h| !h.is_dead)
                        .map_or(0., Health::fraction);
                    if pos.into_array().into_iter().all(f32::is_finite) {
                        for v in visitors
                            .iter()
                            .filter(|v| v.at.distance_squared(pos) <= 25.)
                        {
                            let eye = v.at + Vec3::unit_z() * 1.1;
                            let line = pos + Vec3::unit_z() * 0.4 - eye;
                            if (0..=24).any(|k| {
                                let p = (eye + line * (k as f32 / 24.)).map(|n| n.floor() as i32);
                                !grid.get(p).is_ok_and(|b| !b.is_solid())
                            }) {
                                frame.obscured.push((a.id, v.id));
                            }
                        }
                        if hp < a.health
                            && let Some(uid) = health
                                .get(e)
                                .and_then(attacker)
                                .or_else(|| fatal.map(|f| f.1))
                            && let Some(source) = ids.uid_entity(uid)
                            && let Some(player) = players.get(source)
                        {
                            frame.strikes.push((a.id, player.uuid()));
                        }
                        frame.seen.push(Sighting {
                            id: a.id,
                            at: pos,
                            health: hp,
                        });
                    }
                }
                trace_bank(&mut frame, &grid, room.as_deref(), port);
                Some(herd.beat)
            } else {
                frame.patches = discover(&eaves, &weather, port, at);
                if frame.patches.len() < 2 {
                    continue;
                }
                None
            };
            frames.push((key, cursor, frame));
        }
        Batch {
            port,
            frames,
            sent: Instant::now(),
        }
    }
}

fn field_sign(before: &Animal, now: &Animal, v: &Visitor, grid: &TerrainGrid) -> Option<RangeSign> {
    if now.keeper == Some(v.id) && before.keeper.is_none() {
        return Some(RangeSign::Bond);
    }
    if now.rescuer() == Some(v.id) && before.rescuer().is_none() {
        return Some(RangeSign::Intervention);
    }
    if now.molt_ready > before.molt_ready && now.at.distance(v.at) <= 18. {
        let eye = v.at + Vec3::unit_z() * 1.1;
        let line = now.at + Vec3::unit_z() * 0.6 - eye;
        if (0..=72).all(|k| {
            let p = (eye + line * (k as f32 / 72.)).map(|n| n.floor() as i32);
            grid.get(p).is_ok_and(|b| !b.is_solid())
        }) {
            return Some(RangeSign::Shed);
        }
    }
    None
}

fn field_id(port: Port, key: Sector, animal: u32) -> common::uuid::Uuid {
    // The local book already scopes notes to a campaign. Keep the sector
    // and birth serial separate from any account or transferable pet ID.
    let mut bytes = [0; 16];
    bytes[..3].copy_from_slice(b"MBG");
    bytes[3] = port as u8;
    bytes[4..8].copy_from_slice(&key.x.to_le_bytes());
    bytes[8..12].copy_from_slice(&key.y.to_le_bytes());
    bytes[12..].copy_from_slice(&animal.to_le_bytes());
    // The book prints the first eight hex digits, so mix all fields first.
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    common::uuid::Uuid::from_bytes(digest[..16].try_into().unwrap())
}

fn label(a: &Animal, herd: &Herd) -> Content {
    let state = if a.approach.is_some() {
        "trust"
    } else if a.keeper.is_some() {
        "friend"
    } else if a.rescuer().is_some() {
        "saved"
    } else if a.scent().is_some() {
        "scent"
    } else if a.guild.hunter && a.chase.is_some() {
        "repelled"
    } else if a.goal == Goal::CutOff {
        "cut-off"
    } else if a.young() {
        "young"
    } else {
        match a.goal {
            Goal::Stalk(id)
                if herd
                    .animals
                    .iter()
                    .any(|b| b.id == id && b.guild.body == quadruped_small::Species::Moltbag) =>
            {
                "chase"
            },
            Goal::Stalk(_) => "hunt",
            Goal::Flee(_) => "flee",
            Goal::Migrate(_) => "move",
            Goal::Graze(_) if !a.guild.hunter => "graze",
            _ if a.hunger >= 90 => "hungry",
            _ if a.guild.boldness >= 6 => "bold",
            _ => "timid",
        }
    };
    Content::localized(format!("orun-roam-{state}"))
        .with_arg(
            "animal",
            Content::localized(format!("orun-roam-{:?}", a.guild.body).to_lowercase()),
        )
        .with_arg("count", u64::from(a.approach.map_or(0, |(_, n)| n)))
        .with_arg("need", u64::from(a.trust()))
}

fn spawn(state: &mut State, a: &Animal, herd: &Herd) -> Entity {
    let body: comp::Body = quadruped_small::Body {
        species: a.guild.body,
        body_type: quadruped_small::ALL_BODY_TYPES[a.id as usize % 2],
    }
    .into();
    let mut health = Health::new(body);
    health.set_fraction(a.health);
    let agent = comp::Agent::from_body(&body)
        .with_patrol_origin(a.at)
        .with_idle_wander_factor(0.12);
    let gear = comp::Inventory::with_loadout(LoadoutBuilder::from_default(&body).build(), body);
    state
        .create_npc(
            Pos(a.at),
            comp::Ori::default(),
            comp::Stats::new(label(a, herd), body),
            comp::SkillSet::default(),
            Some(health),
            comp::Poise::new(body),
            gear,
            body,
            comp::Scale(a.scale()),
        )
        .with(Alignment::Wild)
        .with(agent)
        .build()
}

impl Projection {
    fn clear(&mut self, state: &mut State) {
        for (_, e) in self.actors.drain().chain(self.husks.drain()) {
            let _ = state.delete_entity_recorded(e);
        }
        *self = Self::default();
    }

    fn apply(&mut self, state: &mut State, updates: Vec<Reading>, visitors: &[Visitor]) {
        let mut current = HashMap::new();
        let mut husks = HashMap::new();
        for (key, herd) in &updates {
            for a in &herd.animals {
                if let Some(at) = a.scent()
                    && visitors.iter().any(|p| p.at.distance(at) <= 64.)
                {
                    // A cast skin has no collider, inventory, AI or health.
                    let id = (*key, a.id);
                    let e = self.husks.remove(&id).unwrap_or_else(|| {
                        state
                            .create_empty(Pos(at))
                            .with(comp::Body::Object(comp::object::Body::MoltHusk))
                            .build()
                    });
                    husks.insert(id, e);
                }
                if !visitors.iter().any(|p| p.at.distance(a.at) <= 64.) {
                    continue;
                }
                let id = (*key, a.id);
                if let Some(e) = self.actors.remove(&id) {
                    // Keep a tombstone through the next sample if a combat
                    // death arrived while this older snapshot was in flight.
                    current.insert(id, e);
                } else if clear(&state.terrain(), a.at.map(|n| n.floor() as i32)) {
                    current.insert(id, spawn(state, a, herd));
                }
            }
        }
        for (_, e) in self.actors.drain().chain(self.husks.drain()) {
            let _ = state.delete_entity_recorded(e);
        }
        self.fatal
            .retain(|e, _| current.values().any(|actor| actor == e));
        self.actors = current;
        self.husks = husks;
        let ecs = state.ecs();
        let now = ecs.read_resource::<Time>().0;
        let mut agents = ecs.write_storage::<comp::Agent>();
        let mut stats = ecs.write_storage::<comp::Stats>();
        let mut scales = ecs.write_storage::<comp::Scale>();
        let players = ecs.read_storage::<Player>();
        let clients = ecs.read_storage::<Client>();
        let uids = ecs.read_storage::<common::uid::Uid>();
        let mut alignments = ecs.write_storage::<Alignment>();
        let mut activities = ecs.write_storage::<comp::CharacterActivity>();
        let health = ecs.read_storage::<Health>();
        let online = (&ecs.entities(), &players, &uids)
            .join()
            .filter_map(|(e, player, uid)| {
                let v = visitors.iter().find(|v| v.id == player.uuid())?;
                let danger = health
                    .get(e)
                    .filter(|h| (0.0..=5.0).contains(&(now - h.last_change.time.0)))
                    .and_then(attacker);
                Some((v.id, (*uid, v.at, danger)))
            })
            .collect::<HashMap<_, _>>();
        for (key, herd) in updates {
            for a in &herd.animals {
                let Some(&entity) = self.actors.get(&(key, a.id)) else {
                    continue;
                };
                let Some(agent) = agents.get_mut(entity) else {
                    continue;
                };
                let old = self
                    .herds
                    .get(&key)
                    .and_then(|h| h.animals.iter().find(|b| b.id == a.id));
                if a.guild.body == quadruped_small::Species::Moltbag
                    && let Some(before) = old
                    && let Some((_, port)) = self.port
                    && (before.keeper != a.keeper
                        || before.chase != a.chase
                        || before.molt_ready != a.molt_ready)
                {
                    for (player, client) in (&players, &clients).join() {
                        if let Some(v) = visitors.iter().find(|v| v.id == player.uuid())
                            && let Some(sign) = field_sign(before, a, v, &state.terrain())
                        {
                            client.send_fallible(super::ServerGeneral::OrunRange(RangeNote {
                                individual: field_id(port, key, a.id),
                                beat: herd.beat,
                                sign,
                            }));
                        }
                    }
                }
                if old.is_some_and(|b| b.young() != a.young())
                    && let Some(mut s) = scales.get_mut(entity)
                {
                    s.0 = a.scale();
                }
                if old.is_none_or(|b| {
                    b.goal != a.goal
                        || b.chase != a.chase
                        || b.approach != a.approach
                        || b.keeper != a.keeper
                        || b.young() != a.young()
                        || (b.hunger >= 90) != (a.hunger >= 90)
                }) && let Some(mut info) = stats.get_mut(entity)
                {
                    info.name = label(a, &herd);
                }
                if let Some(keeper) = a.keeper {
                    use comp::controller::PetOrder;
                    let binding = online.get(&keeper).copied();
                    let next =
                        binding.map_or(Alignment::Passive, |(uid, _, _)| Alignment::Owned(uid));
                    if alignments.get(entity) != Some(&next) {
                        let _ = alignments.insert(entity, next);
                        agent.range_order = binding.map(|_| PetOrder::Follow);
                        agent.stay_pos = None;
                        agent.target = None;
                        agent.chaser = Default::default();
                    }
                    agent.rtsim_controller.activity = None;
                    agent.range_threat = None;
                    if let Some((_, at, danger)) = binding {
                        if agent.range_order == Some(PetOrder::Recall) && a.at.distance(at) <= 4. {
                            agent.range_order = Some(PetOrder::Follow);
                        }
                        // A client can name its own animal, never a victim.
                        agent.range_threat = herd
                            .animals
                            .iter()
                            .filter_map(|b| {
                                if !b.guild.hunter
                                    || b.keeper.is_some()
                                    || b.chase.is_some()
                                    || b.at.distance(at) > 12.
                                    || b.at.distance(a.at) > 16.
                                {
                                    return None;
                                }
                                let e = *self.actors.get(&(key, b.id))?;
                                let hurt_keeper =
                                    danger.is_some_and(|uid| uids.get(e) == Some(&uid));
                                (hurt_keeper || matches!(b.goal, Goal::Stalk(_))).then_some((
                                    !hurt_keeper,
                                    (b.at.distance_squared(at) * 100.) as u32,
                                    e,
                                ))
                            })
                            .min_by_key(|&(other, distance, _)| (other, distance))
                            .map(|(_, _, e)| e);
                    }
                    if activities
                        .get(entity)
                        .is_some_and(|act| act.range_order != agent.range_order)
                        && let Some(mut activity) = activities.get_mut(entity)
                    {
                        activity.range_order = agent.range_order;
                        activity.is_pet_staying = agent.range_order == Some(PetOrder::Hold);
                    }
                    continue;
                }
                // Keep the native attack timer while following the same prey.
                if let Some(t) = &agent.target
                    && self.actors.values().any(|&e| e == t.target)
                    && !matches!(a.goal, Goal::Stalk(id) if self.actors.get(&(key,id)) == Some(&t.target))
                {
                    agent.target = None;
                }
                let go = |to, speed| Some(NpcActivity::Goto(to, speed));
                agent.rtsim_controller.activity = match a.goal {
                    Goal::Linger | Goal::CutOff => {
                        agent.patrol_origin = Some(a.at);
                        None
                    },
                    Goal::Graze(to) => go(to, 0.53),
                    Goal::Migrate(to) => go(to, 0.83),
                    Goal::Flee(to) => go(to, 1.0),
                    Goal::Follow(id) => visitors
                        .iter()
                        .find(|v| v.id == id && a.at.distance(v.at) > 3.)
                        .and_then(|v| go(v.at, 0.94)),
                    Goal::Stalk(id) => {
                        if let Some(&prey) = self.actors.get(&(key, id))
                            && let Some(p) = herd.animals.iter().find(|b| b.id == id)
                        {
                            if agent.target.is_none_or(|t| t.target != prey || !t.hostile) {
                                agent.target = Some(Target::new(prey, true, now, true, Some(p.at)));
                            }
                            agent.awareness.set_maximally_aware();
                        }
                        None
                    },
                };
            }
            self.herds.insert(key, herd);
        }
    }

    fn run(
        &mut self,
        state: &mut State,
        dt: Duration,
        epoch: i64,
        port: Port,
        jobs: &std::sync::mpsc::SyncSender<Job>,
    ) {
        if self.port != Some((epoch, port)) {
            self.clear(state);
            self.port = Some((epoch, port));
        }
        self.elapsed += dt;
        if let Some(updates) = self.updates.take() {
            self.apply(state, updates, &observers(state, port));
        }
        if self.pending || self.elapsed < Duration::from_secs(1) {
            return;
        }
        self.elapsed = Duration::ZERO;
        let visitors = observers(state, port);
        if visitors.is_empty() {
            self.clear(state);
            return;
        }
        let batch = self.sample(state, port, &visitors);
        self.pending = jobs.try_send(Job::Range(epoch, batch)).is_ok();
    }
}

pub(crate) fn tick(state: &mut State, dt: Duration) {
    let (mut projections, live, epoch, jobs) = {
        let mut room = state.ecs().write_resource::<Room>();
        let Some(r) = &mut room.0 else { return };
        (
            std::mem::take(&mut r.ranges),
            [Port::Orun, Port::Pelagos, Port::Mordane]
                .map(|p| (p, r.live() && r.fleet.live(&r.chart, p))),
            r.state.epoch,
            r.jobs.clone(),
        )
    };
    for (projection, (port, active)) in projections.iter_mut().zip(live) {
        if active {
            projection.run(state, dt, epoch, port, &jobs);
        } else if projection.port.is_some() || !projection.actors.is_empty() {
            projection.clear(state);
        }
    }
    if let Some(r) = &mut state.ecs().write_resource::<Room>().0 {
        r.ranges = projections;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{
        resources::GameMode,
        terrain::{CoordinateConversions, MapSizeLg, TerrainChunk},
        uuid::Uuid,
    };
    use std::sync::Arc;

    #[test]
    fn field_tags_distinguish_shores_sectors_and_births_on_the_page() {
        let key = Sector::new(1, -2);
        let first = field_id(Port::Orun, key, 8);
        assert_eq!(first, field_id(Port::Orun, key, 8));
        for other in [
            field_id(Port::Pelagos, key, 8),
            field_id(Port::Orun, key + Sector::unit_y(), 8),
            field_id(Port::Orun, key, 9),
        ] {
            assert_ne!(&first.as_bytes()[..4], &other.as_bytes()[..4]);
        }
    }

    #[test]
    fn a_wall_detour_pack_and_reopened_stair_change_access_to_the_same_meal() {
        use common::{
            orun::{self, crew::centre, work::Tile::*},
            vol::WriteVol,
        };
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(orun::SEA)),
        )
        .unwrap();
        let p = orun::world(Vec2::new(127, 385)).with_z(orun::SEA + 24);
        let up = Vec3::unit_z();
        let x = Vec3::unit_x();
        let y = Vec3::unit_y();
        let door = p + x;
        let bank = p + x * 2;
        let far = bank + x * 12;
        for q in [p, door, bank, bank + x, far, far + x] {
            let key = q.xy().wpos_to_cpos();
            if !grid.contains_key_real(key) {
                grid.insert(key, Arc::new(TerrainChunk::water(orun::SEA)));
            }
            grid.set(q - up, Fill.block()).unwrap();
        }
        grid.set(door, Stair.block()).unwrap();
        grid.set(door + up, Post.block()).unwrap();
        let weather = WeatherGrid::new(Vec2::broadcast(4));
        let read = |grid: &TerrainGrid, actors: &[Point]| {
            let roof = eaves::Survey {
                grid,
                tile: |_| None,
            };
            let mut survey = Survey {
                patches: [bank, far]
                    .map(|q| measure(&roof, &weather, centre(q)).unwrap())
                    .to_vec(),
                visitors: vec![Visitor {
                    id: Uuid::from_u128(1),
                    at: centre(far),
                    quiet: true,
                }],
                seen: vec![Sighting {
                    id: 1,
                    at: centre(p),
                    health: 1.,
                }],
                ..Default::default()
            };
            trace(&mut survey, &Ground {
                grid,
                drips: &[],
                actors,
            });
            survey
        };
        let shut = read(&grid, &[]);
        assert!(shut.walks.is_empty());
        let mut herd = Herd::settle(
            8,
            shut.patches.clone(),
            &crate::orun::ledger::range::fauna(Port::Orun)[..1],
        )
        .unwrap();
        herd.advance(&shut);
        assert_eq!(herd.animals[0].goal, Goal::CutOff);
        for q in [p, door, bank] {
            grid.set(q + y - up, Floor.block()).unwrap();
        }
        let around = read(&grid, &[]);
        assert_eq!(around.walks, [(1, centre(bank), 4)]);
        herd.advance(&around);
        assert_eq!(herd.animals[0].goal, Goal::Graze(centre(bank)));
        let pack = [centre(door + y)];
        herd.advance(&read(&grid, &pack));
        assert_eq!(herd.animals[0].goal, Goal::CutOff);
        grid.set(door + up, Cut.block()).unwrap();
        grid.set(p + up * 2, Roof.block()).unwrap();
        assert!(read(&grid, &pack).walks.is_empty());
        grid.set(p + up * 2, Cut.block()).unwrap();
        let open = read(&grid, &pack);
        assert_eq!(open.walks, [(1, centre(bank), 2)]);
        assert_eq!(herd.meals, 0);
        herd.advance(&open);
        assert_eq!(herd.meals, 1);
        assert_eq!(herd.animals[0].goal, Goal::Linger);
    }

    #[test]
    fn projecting_roofs_share_one_landing_with_the_forage_survey_across_chunks() {
        use common::{
            orun::{self, crew::centre, work::Tile::*},
            vol::WriteVol,
        };
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(orun::SEA)),
        )
        .unwrap();
        let mut weather = WeatherGrid::new(Vec2::broadcast(4));
        for (_, cell) in weather.iter_mut() {
            cell.rain = 0.7;
        }
        let p = orun::world(Vec2::new(127, 385)).with_z(orun::SEA + 24);
        let up = Vec3::unit_z();
        let x = Vec3::unit_x();
        let y = Vec3::unit_y();
        let roof = p + up * 2;
        let dirs = [x, y, -x, -y];
        for q in dirs.into_iter().map(|d| p + d).chain([p]) {
            let key = q.xy().wpos_to_cpos();
            if !grid.contains_key_real(key) {
                grid.insert(key, Arc::new(TerrainChunk::water(orun::SEA)));
            }
            grid.set(q - up, Fill.block()).unwrap();
        }
        for (i, d) in dirs.into_iter().enumerate() {
            let side = dirs[(i + 1) % 4];
            for (tile, support) in [(Panel, Post), (Roof, Pier)] {
                grid.set(roof, tile.block()).unwrap();
                let mut edits = HashMap::from([(roof, tile), (roof - d - up, support)]);
                if tile == Roof {
                    edits.insert(roof - d, Roof);
                }
                let read = |parts: &HashMap<_, _>| {
                    let survey = eaves::Survey {
                        grid: &grid,
                        tile: |q| parts.get(&q).copied(),
                    };
                    let cover = |q| measure(&survey, &weather, centre(q)).unwrap().cover;
                    if !parts.contains_key(&(roof - up)) {
                        assert_eq!(cover(p), Cover::Eave);
                    }
                    (survey.outlet(roof).map(|drip| drip.feet), cover(p + d))
                };
                assert_eq!(read(&edits), (Some(p + d), Cover::Drip));
                edits.insert(roof + side - up, Gutter);
                assert_eq!(read(&edits), (None, Cover::Open));
                edits.insert(roof + side, Floor);
                assert_eq!(read(&edits), (Some(p + d), Cover::Drip));
                edits.insert(roof - up, support);
                assert_eq!(read(&edits).0, None);
            }
        }
    }

    #[test]
    fn native_names_cover_every_feeding_guild() {
        let names = common::npc::NPC_NAMES.read();
        for port in [Port::Orun, Port::Pelagos, Port::Mordane] {
            for guild in crate::orun::ledger::range::fauna(port) {
                for body_type in [
                    quadruped_small::BodyType::Male,
                    quadruped_small::BodyType::Female,
                ] {
                    let body = comp::Body::QuadrupedSmall(quadruped_small::Body {
                        species: guild.body,
                        body_type,
                    });
                    assert!(names.get_default_name(&body).is_some(), "{body:?}");
                }
            }
        }
    }

    #[test]
    fn sunvault_has_connected_forage_for_a_wild_hunt_from_either_approach() {
        use common::orun::{self, vault};
        let mut grid = TerrainGrid::new(
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
        )
        .unwrap();
        let key = orun::world(vault::CENTRE).wpos_to_cpos();
        for x in -2..=2 {
            for y in -3..=3 {
                let k = key + Vec2::new(x, y);
                grid.insert(
                    k,
                    Arc::new(world::orun::generate(k, Default::default()).unwrap()),
                );
            }
        }
        let ground = eaves::Survey {
            grid: &grid,
            tile: |_| None,
        };
        let weather = WeatherGrid::new(Vec2::broadcast(4));
        for site in [vault::GATE, vault::HOLLOW, vault::NURSERY] {
            let beds = discover(&ground, &weather, Port::Orun, orun::feet(site));
            let herd =
                Herd::settle(1234, beds, crate::orun::ledger::range::fauna(Port::Orun)).unwrap();
            let mut survey = Survey {
                patches: herd.beds.clone(),
                seen: herd
                    .animals
                    .iter()
                    .map(|a| Sighting {
                        id: a.id,
                        at: a.at,
                        health: 1.,
                    })
                    .collect(),
                ..Default::default()
            };
            trace_bank(&mut survey, &grid, None, Port::Orun);
            let fork = |id| survey.walks.iter().filter(|w| w.0 == id).count() >= 2;
            for hunter in [true, false] {
                assert!(
                    herd.animals
                        .iter()
                        .any(|a| a.guild.hunter == hunter && fork(a.id)),
                    "no reachable fork at {site:?} for hunter={hunter}"
                );
            }
        }
    }

    #[test]
    fn three_native_shores_produce_living_agents_with_one_handle_per_animal() {
        let mut state = State::server(
            State::pools(GameMode::Server),
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
            |_| {},
        );
        use common::assets::AssetExt;
        crate::events::register_event_busses(state.ecs_mut());
        state.ecs_mut().insert(Arc::new(world::World::empty().0));
        state.ecs_mut().insert(
            comp::item::tool::AbilityMap::<comp::AbilityItem>::load_expect_cloned(
                "common.abilities.ability_set_manifest",
            ),
        );
        state
            .ecs_mut()
            .insert(comp::inventory::item::MaterialStatManifest::load().cloned());
        state.ecs_mut().register::<Client>();
        state.ecs_mut().register::<comp::Presence>();
        state.ecs_mut().register::<common::rtsim::ActorId>();
        state.ecs_mut().insert(common::region::RegionMap::new());
        state
            .ecs_mut()
            .insert(crate::sys::sentinel::DeletedEntities::default());
        for port in [Port::Orun, Port::Pelagos, Port::Mordane] {
            let origin = port.landing(0);
            let centre = origin.xy().as_::<i32>().wpos_to_cpos();
            for x in -2..=2 {
                for y in -2..=2 {
                    let key = centre + Vec2::new(x, y);
                    let chunk = match port {
                        Port::Orun => world::orun::generate(key, Default::default()).unwrap(),
                        Port::Pelagos => world::pelagos::generate(key),
                        Port::Mordane => world::mordane::generate(key),
                    };
                    state.insert_chunk(key, Arc::new(chunk));
                }
            }
            let mut p = Projection::default();
            let keepers = [0, 1].map(|seat| Visitor {
                id: Uuid::new_v4(),
                at: port.landing(seat),
                quiet: false,
            });
            let sample = p.sample(&state, port, &keepers);
            assert_eq!(sample.frames.len(), 1, "{port:?}");
            let (key, _, frame) = &sample.frames[0];
            assert!(frame.patches.len() >= 2);
            let mut herd = Herd::settle(
                1234,
                frame.patches.clone(),
                crate::orun::ledger::range::fauna(port),
            )
            .unwrap();
            let n = herd.animals.len();
            eprintln!(
                "{port:?}: {} beds, {n} individuals for two observers",
                herd.beds.len()
            );
            assert!(herd.animals.iter().any(|a| a.guild.hunter));
            p.apply(&mut state, vec![(*key, herd.clone())], &keepers);
            assert_eq!(p.actors.len(), n);
            let actors = p.actors.clone();
            let second = p.sample(&state, port, &keepers);
            assert_eq!(second.frames[0].2.seen.len(), n);
            herd.advance(&second.frames[0].2);
            assert!(herd.meals > 0);
            // Put a hungry animal within reach, without selecting a target.
            let at = herd.animals[0].at;
            let hunter = herd.animals.iter_mut().find(|a| a.guild.hunter).unwrap();
            hunter.hunger = 71;
            let hunter_id = hunter.id;
            let attacker = actors[&(*key, hunter_id)];
            state
                .ecs()
                .write_storage::<Pos>()
                .insert(attacker, Pos(at - Vec3::unit_y()))
                .unwrap();
            let scene = p.sample(&state, port, &keepers);
            herd.advance(&scene.frames[0].2);
            let Goal::Stalk(id) = herd
                .animals
                .iter()
                .find(|a| a.id == hunter_id)
                .unwrap()
                .goal
            else {
                panic!("no pursuit on {port:?}")
            };
            p.apply(&mut state, vec![(*key, herd.clone())], &keepers);
            assert_eq!(actors, p.actors);
            let prey = actors[&(*key, id)];
            let target = state
                .ecs()
                .read_storage::<comp::Agent>()
                .get(attacker)
                .unwrap()
                .target
                .as_ref()
                .unwrap()
                .target;
            assert_eq!(target, prey);
            for e in [attacker, prey] {
                let physics = comp::PhysicsState {
                    on_ground: Some(common::terrain::Block::empty()),
                    ..Default::default()
                };
                state
                    .ecs()
                    .write_storage::<comp::PhysicsState>()
                    .insert(e, physics)
                    .unwrap();
            }
            let attacked = (0..30).any(|_| {
                common_ecs::run_now::<crate::sys::agent::Sys>(state.ecs());
                let controllers = state.ecs().read_storage::<comp::Controller>();
                let c = controllers.get(attacker).unwrap();
                let damage = |input| matches!(input, comp::InputKind::Primary | comp::InputKind::Secondary | comp::InputKind::Ability(_));
                c.queued_inputs.keys().any(|k| damage(*k)) ||
                    c.actions.iter().any(|action| matches!(action,comp::ControlAction::StartInput{input,..} if damage(*input)))
            });
            assert!(attacked, "no native attack from {port:?}");
            // A guard can interrupt a real pursuit, but cannot keep an
            // acquired target after a bond change or a recall.
            use comp::controller::PetOrder;
            let guard = actors[&(
                *key,
                herd.animals
                    .iter()
                    .find(|a| a.id != id && !a.guild.hunter)
                    .unwrap()
                    .id,
            )];
            let keeper = state
                .create_empty(Pos(at))
                .with(Player::new(
                    "Field".into(),
                    common::resources::BattleMode::PvE,
                    keepers[0].id,
                    None,
                ))
                .build();
            let owner_uid = state
                .read_component_copied::<common::uid::Uid>(keeper)
                .unwrap();
            let own = Alignment::Owned(owner_uid);
            state
                .ecs()
                .write_storage::<Alignment>()
                .insert(guard, own)
                .unwrap();
            state
                .ecs()
                .write_storage::<comp::PhysicsState>()
                .insert(guard, comp::PhysicsState {
                    on_ground: Some(common::terrain::Block::empty()),
                    ..Default::default()
                })
                .unwrap();
            {
                let mut agents = state.ecs().write_storage::<comp::Agent>();
                let agent = agents.get_mut(guard).unwrap();
                agent.range_order = Some(PetOrder::Guard);
                agent.range_threat = Some(attacker);
            }
            let run_guard = || {
                common_ecs::run_now::<crate::sys::agent::Sys>(state.ecs());
                state
                    .ecs()
                    .read_storage::<comp::Agent>()
                    .get(guard)
                    .unwrap()
                    .target
                    .map(|t| t.target)
            };
            assert_eq!(run_guard(), Some(attacker));
            state
                .ecs()
                .write_storage::<Alignment>()
                .insert(attacker, own)
                .unwrap();
            assert_eq!(run_guard(), None);
            state
                .ecs()
                .write_storage::<Alignment>()
                .insert(attacker, Alignment::Wild)
                .unwrap();
            assert_eq!(run_guard(), Some(attacker));
            state
                .ecs()
                .write_storage::<comp::Agent>()
                .get_mut(guard)
                .unwrap()
                .range_order = Some(PetOrder::Recall);
            assert_eq!(run_guard(), None);
            state.delete_entity_recorded(keeper).unwrap();
            state
                .ecs()
                .write_storage::<Health>()
                .get_mut(prey)
                .unwrap()
                .kill();
            let third = p.sample(&state, port, &keepers);
            herd.advance(&third.frames[0].2);
            assert_eq!((herd.losses, herd.hunts), (1, 1));
            p.apply(&mut state, vec![(*key, herd)], &keepers);
            assert_eq!(p.actors.len(), n - 1);
            p.clear(&mut state);
            assert!(actors.values().all(|&e| !state.ecs().is_alive(e)));
        }
    }
}
