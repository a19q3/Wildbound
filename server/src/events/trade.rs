//! Face-to-face inventory exchange. Offers are observations, never escrow.
//! Serial event handling lets us check both bags and install both results
//! without an inventory event interleaving the two writes.
use crate::{
    Server,
    client::Client,
    orun::Room,
    persistence::character_updater::{CharacterUpdateData, CharacterUpdater},
};
use common::{
    character::CharacterId,
    comp::{
        self, Inventory,
        inventory::item::{MaterialStatManifest, tool::AbilityMap},
    },
    event::BarterEvent,
    terrain::TerrainGrid,
    trade::{Action, Key, Offer, Outcome, REACH, Request, Terms, Trade, Update},
    uid::{IdMaps, Uid},
    uuid::Uuid,
    vol::ReadVol,
};
use common_net::msg::ServerGeneral;
use specs::{Entity, Join, World, WorldExt};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};
use vek::Vec3;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Resident {
    entity: Entity,
    uid: Uid,
    account: Uuid,
    character: CharacterId,
}

impl Resident {
    fn at(ecs: &World, entity: Entity) -> Option<Self> {
        ecs.read_storage::<Client>().get(entity)?;
        let health = ecs.read_storage::<comp::Health>();
        if comp::is_downed_or_dead(
            Some(health.get(entity)?),
            ecs.read_storage::<comp::CharacterState>().get(entity),
        ) {
            return None;
        }
        ecs.read_storage::<Inventory>().get(entity)?;
        Some(Self {
            entity,
            uid: *ecs.read_storage::<Uid>().get(entity)?,
            account: ecs.read_storage::<comp::Player>().get(entity)?.uuid(),
            character: ecs
                .read_storage::<comp::Presence>()
                .get(entity)?
                .kind
                .character_id()?,
        })
    }
}

struct Meeting {
    pair: [Resident; 2],
    trade: Trade,
    deadline: Instant,
}

fn send(ecs: &World, entity: Entity, update: Update) {
    if let Some(client) = ecs.read_storage::<Client>().get(entity) {
        client.send_fallible(ServerGeneral::Barter(update));
    }
}

fn offered(inv: &Inventory, terms: Terms) -> Result<&comp::Item, Outcome> {
    inv.get(terms.slot)
        .filter(|item| Terms::new(terms.slot, item, terms.quantity.get()) == Some(terms))
        .ok_or(Outcome::Changed)
}

impl Meeting {
    fn valid(&self, ecs: &World, room: &Room, now: Instant) -> Result<(), Outcome> {
        if now >= self.deadline {
            return Err(Outcome::Expired);
        }
        let [a, b] = self.pair;
        if a.character == b.character
            || !room.may_barter(a.account, b.account)
            || self
                .pair
                .iter()
                .any(|r| Resident::at(ecs, r.entity) != Some(*r))
        {
            return Err(Outcome::Unavailable);
        }
        let positions = ecs.read_storage::<comp::Pos>();
        let eye = |r: Resident| {
            positions
                .get(r.entity)
                .map(|p| p.0 + Vec3::unit_z() * 1.45)
                .ok_or(Outcome::Unavailable)
        };
        let (from, to) = (eye(a)?, eye(b)?);
        let distance = from.distance(to);
        let terrain = ecs.read_resource::<TerrainGrid>();
        if !distance.is_finite() || distance > REACH {
            return Err(Outcome::Unavailable);
        }
        // A zero-length ray has no direction. Check the occupied cell
        // directly when two residents overlap, e.g. at the landing.
        let clear = if distance == 0.0 {
            terrain
                .get(from.map(|n| n.floor() as i32))
                .is_ok_and(|b| !b.is_solid())
        } else {
            matches!(
                terrain.ray(from, to).until(|b| b.is_solid()).cast().1,
                Ok(None)
            )
        };
        if !clear {
            return Err(Outcome::Unavailable);
        }
        let bags = ecs.read_storage::<Inventory>();
        for (resident, offer) in self.pair.iter().zip(&self.trade.offers) {
            if let Some(offer) = offer {
                let item = offered(
                    bags.get(resident.entity).ok_or(Outcome::Unavailable)?,
                    offer.terms,
                )?;
                if !item.can_merge(&offer.item) {
                    return Err(Outcome::Changed);
                }
            }
        }
        Ok(())
    }

    fn notify(&self, ecs: &World, outcome: Option<Outcome>) {
        for r in self.pair {
            send(ecs, r.entity, match outcome {
                None => Update::Open(Box::new(self.trade.clone())),
                Some(o) => Update::Closed(o),
            });
        }
    }

    fn act(
        &mut self,
        ecs: &World,
        who: usize,
        action: Action,
        now: Instant,
    ) -> Result<bool, Outcome> {
        let trade = &mut self.trade;
        match action {
            Action::Cancel => return Err(Outcome::Cancelled),
            Action::Join if who == 1 && !trade.joined => {
                trade.joined = true;
                self.deadline = now + Duration::from_secs(120);
            },
            Action::Offer(terms) if trade.joined => {
                let bags = ecs.read_storage::<Inventory>();
                let inv = bags
                    .get(self.pair[who].entity)
                    .ok_or(Outcome::Unavailable)?;
                let item = offered(inv, terms)?.clone();
                trade.offers[who] = Some(Offer { terms, item });
                trade.confirmed = [false; 2];
            },
            Action::Confirm if trade.ready() => {
                trade.confirmed[who] = true;
                return Ok(trade.confirmed == [true; 2]);
            },
            _ => return Ok(false),
        }
        trade.key.revision += 1;
        Ok(false)
    }
}

#[derive(Default)]
pub(crate) struct Book {
    next: u64,
    meetings: HashMap<u64, Meeting>,
    active: HashMap<Entity, u64>,
    saving: HashMap<u64, [Resident; 2]>,
    cooldown: HashMap<Entity, Instant>,
    last_check: Option<Instant>,
}

impl Book {
    fn invite(
        &mut self,
        ecs: &World,
        room: &Room,
        actor: Entity,
        target: Uid,
        now: Instant,
    ) -> Result<(), Outcome> {
        let a = Resident::at(ecs, actor).ok_or(Outcome::Unavailable)?;
        let other = ecs
            .read_resource::<IdMaps>()
            .uid_entity(target)
            .ok_or(Outcome::Unavailable)?;
        let b = Resident::at(ecs, other).ok_or(Outcome::Unavailable)?;
        if self.active.contains_key(&other)
            || self.cooldown.get(&actor).is_some_and(|until| now < *until)
        {
            return Err(Outcome::Busy);
        }
        let id = self.next;
        let meeting = Meeting {
            pair: [a, b],
            trade: Trade {
                key: Key { id, revision: 0 },
                parties: [a.uid, b.uid],
                joined: false,
                offers: [None, None],
                confirmed: [false; 2],
            },
            deadline: now + Duration::from_secs(30),
        };
        meeting.valid(ecs, room, now)?;
        self.next += 1;
        self.cooldown.insert(actor, now + Duration::from_secs(5));
        self.active.insert(actor, id);
        self.active.insert(other, id);
        meeting.notify(ecs, None);
        self.meetings.insert(id, meeting);
        Ok(())
    }

    fn close(&mut self, ecs: &World, id: u64, outcome: Outcome) {
        if let Some(m) = self.meetings.remove(&id) {
            m.notify(ecs, Some(outcome));
            for r in m.pair {
                self.active.remove(&r.entity);
            }
        }
    }

    // The batch and the exchange have distinct IDs. A periodic character
    // save cannot acknowledge a pending exchange.
    pub(crate) fn saved(&mut self, ecs: &World, batch: u64, committed: bool) {
        if let Some(pair) = self.saving.remove(&batch) {
            let result = if committed {
                Outcome::Completed
            } else {
                Outcome::Unavailable
            };
            for r in pair {
                self.active.remove(&r.entity);
                if ecs.read_storage::<Uid>().get(r.entity) == Some(&r.uid)
                    && ecs
                        .read_storage::<comp::Presence>()
                        .get(r.entity)
                        .and_then(|p| p.kind.character_id())
                        == Some(r.character)
                {
                    send(ecs, r.entity, Update::Closed(result));
                }
            }
        }
    }

    pub(crate) fn expire(&mut self, ecs: &World) {
        let now = Instant::now();
        if self.meetings.is_empty() && self.cooldown.is_empty()
            || self
                .last_check
                .is_some_and(|t| now.duration_since(t) < Duration::from_millis(500))
        {
            return;
        }
        self.last_check = Some(now);
        self.cooldown.retain(|_, until| now < *until);
        self.sweep(ecs, &ecs.read_resource::<Room>(), now);
    }

    pub(crate) fn sweep(&mut self, ecs: &World, room: &Room, now: Instant) {
        let invalid: Vec<_> = self
            .meetings
            .iter()
            .filter_map(|(&id, m)| m.valid(ecs, room, now).err().map(|o| (id, o)))
            .collect();
        for (id, outcome) in invalid {
            self.close(ecs, id, outcome);
        }
    }

    pub(crate) fn apply(
        &mut self,
        ecs: &World,
        room: &Room,
        event: BarterEvent,
        now: Instant,
        save: impl FnOnce([CharacterUpdateData; 2]) -> Option<u64>,
    ) {
        let BarterEvent { entity, request } = event;
        let (key, action) = match request {
            Request::Invite(uid) => {
                if !self.active.contains_key(&entity)
                    && let Err(error) = self.invite(ecs, room, entity, uid, now)
                {
                    send(ecs, entity, Update::Closed(error));
                }
                return;
            },
            Request::Act(key, action) => (key, action),
        };
        if self.active.get(&entity) != Some(&key.id) {
            return;
        }
        let Some(m) = self.meetings.get_mut(&key.id) else {
            return;
        };
        let who = usize::from(m.pair[1].entity == entity);
        if m.trade.key != key && !matches!(action, Action::Cancel) {
            send(ecs, entity, Update::Open(Box::new(m.trade.clone())));
            return;
        }
        let result = m
            .valid(ecs, room, now)
            .and_then(|()| m.act(ecs, who, action, now));
        let outcome = match result {
            Ok(false) => return m.notify(ecs, None),
            Ok(true) => match settle(ecs, m, save) {
                Ok(batch) => {
                    self.saving.insert(batch, m.pair);
                    self.meetings.remove(&key.id);
                    return;
                },
                Err(error) => error,
            },
            Err(error) => error,
        };
        self.close(ecs, key.id, outcome);
    }
}

pub(super) fn handle(server: &mut Server, event: BarterEvent) {
    let ecs = server.state.ecs();
    server.barter.apply(
        ecs,
        &ecs.read_resource::<Room>(),
        event,
        Instant::now(),
        |pair| {
            ecs.write_resource::<CharacterUpdater>()
                .queue_exchange(pair)
        },
    );
}

// Use the same save representation and tameable-pet rule as the periodic save.
// Both post-exchange snapshots enter one native database transaction.
fn snapshot(ecs: &World, r: Resident, inv: &Inventory) -> Option<CharacterUpdateData> {
    let pets = (
        &ecs.read_storage::<comp::Alignment>(),
        &ecs.read_storage::<comp::Body>(),
        &ecs.read_storage::<comp::Stats>(),
        &ecs.read_storage::<comp::Pet>(),
    )
        .join()
        .filter(|(alignment, body, _, _)| {
            **alignment == comp::Alignment::Owned(r.uid) && comp::pet::is_tameable(body)
        })
        .map(|(_, body, stats, pet)| (pet.clone(), *body, stats.clone()))
        .collect();
    Some((
        r.character,
        ecs.read_storage::<comp::SkillSet>().get(r.entity)?.clone(),
        inv.clone(),
        pets,
        ecs.read_storage::<comp::Waypoint>().get(r.entity).cloned(),
        ecs.read_storage::<comp::ActiveAbilities>()
            .get(r.entity)?
            .clone(),
        ecs.read_storage::<comp::MapMarker>().get(r.entity).cloned(),
    ))
}

/// Stage one unit of timber on a copy, using the same resident checks
/// and native pet, inventory and gear snapshot as a face-to-face trade.
pub(crate) fn stage_timber(
    ecs: &World,
    entity: Entity,
    actor: Uuid,
    character: CharacterId,
    pack: bool,
    timber: common_net::msg::orun::parcel::Timber,
    seal: Option<common::orun::crew::caravan::Waybill>,
) -> Result<(Inventory, CharacterUpdateData), common_net::msg::orun::mill::Result> {
    use common_net::msg::orun::mill::Result as Status;
    let resident = Resident::at(ecs, entity)
        .filter(|r| r.account == actor && r.character == character)
        .ok_or(Status::Changed)?;
    let mut bag = ecs
        .read_storage::<Inventory>()
        .get(entity)
        .cloned()
        .ok_or(Status::Changed)?;
    let mut item = comp::Item::new_from_asset_expect(timber.asset());
    if let Some(seal) = seal {
        item.seal_freight(seal);
    } else if pack {
        return Err(Status::Changed);
    }
    if pack {
        bag.push(item).map_err(|_| Status::FullBag)?;
    } else {
        let slot = bag
            .slots_with_id()
            .find_map(|(slot, it)| {
                it.as_ref()
                    .is_some_and(|i| i.can_merge(&item))
                    .then_some(slot)
            })
            .ok_or(Status::EmptyBag(timber))?;
        bag.take_amount(
            slot,
            std::num::NonZeroU32::MIN,
            &ecs.read_resource(),
            &ecs.read_resource(),
        )
        .ok_or(Status::EmptyBag(timber))?;
    }
    let data = snapshot(ecs, resident, &bag).ok_or(Status::Changed)?;
    Ok((bag, data))
}

fn swap(
    bags: &mut [Inventory; 2],
    trade: &Trade,
    abilities: &AbilityMap,
    materials: &MaterialStatManifest,
) -> Result<(), Outcome> {
    let mut take = |index: usize| {
        let offer = trade.offers[index].as_ref().ok_or(Outcome::Changed)?;
        let terms = offer.terms;
        if !offered(&bags[index], terms)?.can_merge(&offer.item) {
            return Err(Outcome::Changed);
        }
        bags[index]
            .take_amount(terms.slot, terms.quantity, abilities, materials)
            .ok_or(Outcome::Changed)
    };
    let (left, right) = (take(0)?, take(1)?);
    bags[0].push(right).map_err(|_| Outcome::Full)?;
    bags[1].push(left).map_err(|_| Outcome::Full)?;
    Ok(())
}

fn settle(
    ecs: &World,
    m: &Meeting,
    save: impl FnOnce([CharacterUpdateData; 2]) -> Option<u64>,
) -> Result<u64, Outcome> {
    let [a, b] = m.pair;
    let mut inventories = ecs.write_storage::<Inventory>();
    let bag = |r: Resident| {
        inventories
            .get(r.entity)
            .cloned()
            .ok_or(Outcome::Unavailable)
    };
    // Native push may partially merge a stack before reporting no space.
    // Never mutate a live bag until both sides fit and the save is queued.
    let mut bags = [bag(a)?, bag(b)?];
    swap(
        &mut bags,
        &m.trade,
        &ecs.read_resource(),
        &ecs.read_resource(),
    )?;
    let updates = [
        snapshot(ecs, a, &bags[0]).ok_or(Outcome::Unavailable)?,
        snapshot(ecs, b, &bags[1]).ok_or(Outcome::Unavailable)?,
    ];
    let mut buffers = ecs.write_storage::<comp::InventoryUpdateBuffer>();
    if m.pair.iter().any(|r| buffers.get(r.entity).is_none()) {
        return Err(Outcome::Unavailable);
    }
    let batch = save(updates).ok_or(Outcome::Unavailable)?;
    for (r, bag) in m.pair.iter().zip(bags) {
        *inventories
            .get_mut(r.entity)
            .expect("both inventories borrowed") = bag;
        buffers
            .get_mut(r.entity)
            .expect("both buffers borrowed")
            .push(comp::InventoryUpdateEvent::Given);
    }
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::comp::{Item, slot::InvSlotId};
    use std::num::NonZeroU32;

    #[test]
    fn only_ordinary_bag_goods_have_terms() {
        let slot = InvSlotId::new(0, 0);
        for name in [
            "common.items.armor.misc.bag.tiny_red_pouch",
            "common.items.recipes.default",
            "common.items.debug.golden_cheese",
        ] {
            let item = Item::new_from_asset_expect(name);
            assert!(Terms::new(slot, &item, 1).is_none(), "{name}");
        }
        let food = Item::new_from_asset_expect("common.items.food.cheese");
        assert!(Terms::new(slot, &food, 0).is_none());
        assert!(Terms::new(slot, &food, 2).is_none());
        let mut terms = Terms::new(slot, &food, 1).unwrap();
        let mut bag = Inventory::with_empty();
        bag.push(food).unwrap();
        terms.quantity = NonZeroU32::new(2).unwrap();
        assert!(matches!(offered(&bag, terms), Err(Outcome::Changed)));
    }

    #[test]
    fn a_damaged_tool_cannot_replace_a_reviewed_tool() {
        let mut axe = Item::new_from_asset_expect("common.items.weapons.axe.starter_axe");
        let terms = Terms::new(InvSlotId::new(0, 0), &axe, 1).unwrap();
        axe.increment_damage(
            &AbilityMap::load().read(),
            &MaterialStatManifest::load().read(),
        );
        let mut bag = Inventory::with_empty();
        bag.push(axe).unwrap();
        assert!(matches!(offered(&bag, terms), Err(Outcome::Changed)));
    }
}
