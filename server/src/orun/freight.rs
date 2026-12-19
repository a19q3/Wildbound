//! A log or bundled board pair changes custody in a single transaction. The character
//! writer asks the simulation for a bag only after locking the quote and
//! ruling out a replay. The simulation never waits for PostgreSQL.
use super::{
    Port, Room,
    ledger::{
        Result,
        mill::{self, Visit},
    },
};
use crate::{
    client::Client,
    persistence::character_updater::{CharacterUpdateData, CharacterUpdater},
};
use common::{
    character::CharacterId,
    comp,
    orun::{crew::caravan::Waybill, work::orders},
    terrain::TerrainGrid,
    uuid::Uuid,
};
use common_net::msg::{
    ServerGeneral,
    orun::mill::{Action, Reply, Result as Status},
};
use crossbeam_channel::{Receiver, Sender, bounded, unbounded};
use parking_lot::Mutex;
use specs::{Entity, World, WorldExt};
use std::time::{Duration, Instant};

type Staged = std::result::Result<Box<CharacterUpdateData>, Status>;

#[derive(Clone, Copy)]
struct Request {
    entity: Entity,
    visit: Visit,
    character: CharacterId,
    queued: Instant,
}

enum Notice {
    Ready(Request, Option<Waybill>, Sender<Staged>),
    Done(Request, Reply),
}

pub(crate) struct Transfer {
    ticket: Request,
    notify: Sender<Notice>,
    pub(crate) staged: bool,
}

pub(super) struct Desk {
    waiting: Mutex<Vec<Request>>,
    sender: Sender<Notice>,
    receiver: Receiver<Notice>,
}

impl Default for Desk {
    fn default() -> Self {
        let (sender, receiver) = unbounded();
        Self {
            waiting: Default::default(),
            sender,
            receiver,
        }
    }
}

impl Desk {
    pub(super) fn submit(&self, entity: Entity, visit: Visit) -> bool {
        let mut waiting = self.waiting.lock();
        if waiting.len() >= 64 || waiting.iter().any(|r| r.entity == entity) {
            return false;
        }
        let Some(id) = visit.request.action.character() else {
            return false;
        };
        waiting.push(Request {
            entity,
            visit,
            character: CharacterId(id),
            queued: Instant::now(),
        });
        true
    }
}

impl Request {
    fn reply(&self, ecs: &World, reply: Reply) {
        if ecs
            .read_storage::<comp::Player>()
            .get(self.entity)
            .is_some_and(|p| p.uuid() == self.visit.actor)
            && let Some(client) = ecs.read_storage::<Client>().get(self.entity)
        {
            client.send_fallible(ServerGeneral::OrunMill(reply));
        }
    }

    fn stage(self, ecs: &World, room: &Room, seal: Option<Waybill>, tx: Sender<Staged>, current: bool) {
        let refuse = |why| {
            let _ = tx.try_send(Err(why));
        };
        if !current || self.queued.elapsed() > Duration::from_secs(2) {
            return refuse(Status::Busy);
        }
        let Some(r) = &room.0 else {
            return refuse(Status::Busy);
        };
        let vi = self.visit;
        let e = self.entity;
        let req = orders::Request {
            pos: vi.request.pos,
            product: orders::Product::Boards,
            action: orders::Action::MakeTwo,
        };
        if !r.live()
            || !room.admitted(vi.actor)
            || r.fleet.position(&r.chart, vi.actor).0 != Port::Orun
            || ecs.read_storage::<comp::Pos>().get(e).is_none_or(|p| {
                r.production_denial(req, &ecs.read_resource::<TerrainGrid>(), p.0)
                    .is_some()
            })
            || ecs
                .read_storage::<comp::Energy>()
                .get(e)
                .is_none_or(|e| e.current() < 1.)
        {
            return refuse(Status::OutOfReach);
        }
        let (pack, timber) = match vi.request.action {
            Action::Pack(_, t) => (true, t),
            Action::Stow(_, t, _) => (false, t),
            _ => return refuse(Status::Changed),
        };
        let (bag, data) =
            match crate::events::trade::stage_timber(ecs, e, vi.actor, self.character, pack, timber, seal) {
                Ok(pair) => pair,
                Err(reason) => return refuse(reason),
            };
        let mut inventories = ecs.write_storage::<comp::Inventory>();
        let mut updates = ecs.write_storage::<comp::InventoryUpdateBuffer>();
        let (Some(mut inv), Some(events)) = (inventories.get_mut(e), updates.get_mut(e)) else {
            return refuse(Status::Changed);
        };
        // A zero-capacity channel never accepts a late reply. Once the writer
        // has the snapshot, subsequent character saves see the staged bag.
        if tx.try_send(Ok(Box::new(data))).is_ok() {
            *inv = bag;
            events.push(comp::InventoryUpdateEvent::Given);
        }
    }
}

impl Room {
    pub(crate) fn handle_freight(&self, ecs: &World, writer: &mut CharacterUpdater) {
        let Some(pool) = self.0.as_ref().and_then(|r| r.mills.as_ref()) else {
            return;
        };
        let desk = &pool.freight;
        for notice in desk.receiver.try_iter() {
            match notice {
                Notice::Ready(ticket, seal, tx) => {
                    ticket.stage(ecs, self, seal, tx, writer.freight_current(ticket.character))
                },
                Notice::Done(ticket, reply) => {
                    writer.finish_freight(ticket.character);
                    ticket.reply(ecs, reply);
                },
            }
        }
        for ticket in std::mem::take(&mut *desk.waiting.lock()) {
            let transfer = Transfer {
                ticket,
                notify: desk.sender.clone(),
                staged: false,
            };
            if !writer.queue_freight(ticket.character, transfer) {
                ticket.reply(ecs, ticket.visit.request.reply(Status::Busy));
            }
        }
    }
}

impl Transfer {
    pub(crate) fn character(&self) -> CharacterId { self.ticket.character }

    pub(crate) fn actor(&self) -> Uuid { self.ticket.visit.actor }

    pub(crate) fn visit(
        &mut self,
        tx: &mut postgres::Transaction<'_>,
        world: &str,
        instance: Uuid,
        generation: i64,
    ) -> Result<(Reply, Option<Box<CharacterUpdateData>>)> {
        let ticket = self.ticket;
        let mut update = None;
        let mut stage = |seal| -> Result<Status> {
            let (send, recv) = bounded(0);
            self.notify
                .send(Notice::Ready(ticket, seal, send))
                .map_err(|_| "desk closed")?;
            match recv.recv_timeout(Duration::from_millis(750))? {
                Ok(data) => {
                    self.staged = true;
                    update = Some(data);
                    match ticket.visit.request.action {
                        Action::Pack(_, t) => Ok(Status::Packed(t)),
                        Action::Stow(_, t, _) => Ok(Status::Stowed(t)),
                        _ => Err("unexpected freight action".into()),
                    }
                },
                Err(Status::Busy) => Err("inventory changed while quoting".into()),
                Err(other) => Ok(other),
            }
        };
        let (reply, _, _) = mill::in_transaction(
            tx,
            world,
            instance,
            generation,
            ticket.visit,
            false,
            &Default::default(),
            Some(&mut stage),
        )?;
        Ok((reply, update))
    }

    pub(crate) fn finish(self, result: Option<Reply>) {
        let reply = result.unwrap_or_else(|| self.ticket.visit.request.reply(Status::Busy));
        let _ = self.notify.send(Notice::Done(self.ticket, reply));
    }
}
