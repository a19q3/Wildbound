//! Private deliveries run on the existing character writer. Never put a
//! personal response in the shared pulse, including for nearby observers.
use super::*;
use crate::{client::Client, persistence::character::official::recognition::Delivery};
use common::{orun::sounding::Head, uuid::Uuid};
use common_net::msg::ServerGeneral;
use specs::{Join, World, WorldExt};
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Visit {
    entity: Entity,
    player: Uuid,
    keeper: CharacterId,
    through: i64,
    number: i64,
    fittings: (Head, bool),
}

type Reply = (Visit, Option<Delivery>, Instant);
pub(super) struct Batch(Vec<Visit>, crossbeam_channel::Sender<Reply>);

impl Batch {
    pub(super) fn run(self, db: &mut OfficialStore) {
        let keepers: Vec<_> = self.0.iter().map(|v| v.keeper.0).collect();
        let Ok(holders) = db.reed_holders(&keepers) else {
            return;
        };
        for v in self.0 {
            let started = Instant::now();
            let result = if holders.contains(&v.keeper.0) {
                match db.recognition(&v.player.to_string(), v.keeper, v.through) {
                    Ok(page) => page,
                    Err(e) => {
                        debug!(?e, "Keeper rescue receipt remains pending");
                        continue;
                    },
                }
            } else {
                None
            };
            let _ = self.1.send((v, result, started));
        }
    }
}

#[derive(Default)]
pub(super) struct Inbox {
    visits: HashMap<Entity, (CharacterId, i64, (Head, bool))>,
    reading: Option<crossbeam_channel::Receiver<Reply>>,
    next: Option<Instant>,
}

impl CharacterUpdater {
    pub(crate) fn reeds(&mut self, ecs: &World, number: i64, fittings: (Head, bool)) {
        if number == 0 {
            return;
        }
        let desk = &mut self.reeds;
        let now = Instant::now();
        if desk.reading.is_none() && desk.next.is_some_and(|at| at > now) {
            return;
        }
        let players = ecs.read_storage::<comp::Player>();
        let presence = ecs.read_storage::<comp::Presence>();
        let clients = ecs.read_storage::<Client>();
        if let Some(rx) = &desk.reading {
            let mut sets = ecs.write_storage::<comp::SkillSet>();
            loop {
                let (v, result, started) = match rx.try_recv() {
                    Ok(r) => r,
                    Err(crossbeam_channel::TryRecvError::Empty) => return,
                    Err(crossbeam_channel::TryRecvError::Disconnected) => break,
                };
                let e = v.entity;
                if players.get(e).map(|p| p.uuid()) != Some(v.player)
                    || presence.get(e).and_then(|p| p.kind.character_id()) != Some(v.keeper)
                {
                    continue;
                }
                if let Some(mut delivery) = result {
                    let (Some(mut skills), Some(client)) = (sets.get_mut(e), clients.get(e)) else {
                        continue;
                    };
                    if delivery.apply(&mut skills).is_err() {
                        continue;
                    }
                    delivery.page.remaining_ms = delivery
                        .page
                        .remaining_ms
                        .saturating_sub(started.elapsed().as_millis() as u64);
                    if client.send(ServerGeneral::OrunReed(delivery.page)).is_err() {
                        continue;
                    }
                }
                desk.visits.insert(e, (v.keeper, v.number, v.fittings));
            }
            desk.reading = None;
        }
        desk.next = Some(now + Duration::from_millis(250));
        desk.visits
            .retain(|e, _| clients.contains(*e) && presence.contains(*e));
        let sets = ecs.read_storage::<comp::SkillSet>();
        let visits = (&ecs.entities(), &players, &presence, &clients, &sets)
            .join()
            .filter_map(|(entity, p, pr, _, skills)| {
                let keeper = pr.kind.character_id()?;
                if desk.visits.get(&entity) == Some(&(keeper, number, fittings)) {
                    return None;
                }
                Some(Visit {
                    entity,
                    keeper,
                    player: p.uuid(),
                    through: skills.rescue_through,
                    number,
                    fittings,
                })
            })
            .take(32)
            .collect::<Vec<_>>();
        if visits.is_empty() {
            return;
        }
        let (tx, rx) = crossbeam_channel::bounded(32);
        if self.update_tx.as_ref().is_some_and(|q| {
            q.send(CharacterUpdaterAction::Reeds(Batch(visits, tx)))
                .is_ok()
        }) {
            desk.reading = Some(rx);
        }
    }
}
