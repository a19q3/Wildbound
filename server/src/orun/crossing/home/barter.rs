//! Native game streams after admission, including a real character batch
//! and a fresh reader. Only the initial goods are seeded by the fixture.
use super::*;
use crate::{
    events::trade::Book,
    persistence::{
        self, DatabaseSettings,
        character_loader::{
            CharacterLoader, CharacterScreenResponseKind as Reply,
            CharacterUpdaterMessage as Message,
        },
        character_updater::CharacterUpdater,
    },
};
use common::{
    character::register::Application,
    comp::{
        self, Inventory, Item,
        inventory::item::{MaterialStatManifest, tool::AbilityMap},
        slot::InvSlotId,
    },
    event::BarterEvent,
    trade::{Action, Key, Outcome as End, Request, Terms, Trade, Update},
    uid::{IdMaps, Uid},
};
use std::sync::RwLock;

const LOG: &str = "common.items.log.wood";
const FOOD: &str = "common.items.food.cheese";
const FIRST: InvSlotId = InvSlotId::new(0, 0);

pub(super) struct Store(Arc<RwLock<DatabaseSettings>>);
impl Store {
    fn new() -> Self {
        let db = DatabaseSettings {
            db_dir: std::env::temp_dir().join(format!("wildbound-barter-{}", Uuid::new_v4())),
            sql_log_mode: Default::default(),
        };
        persistence::run_migrations(&db);
        Self(Arc::new(RwLock::new(db)))
    }
}
impl Drop for Store {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0.read().unwrap().db_dir); }
}

fn setup(t: &mut Trial, updater: &mut CharacterUpdater) -> [Uid; 2] {
    let ecs = t.state.ecs_mut();
    ecs.register::<comp::InventoryUpdateBuffer>();
    ecs.register::<comp::Pet>();
    ecs.register::<comp::Waypoint>();
    ecs.register::<comp::MapMarker>();
    // The workshop fixture spawns both residents at the same point.
    ecs.write_storage::<Pos>().get_mut(t.a.entity).unwrap().0.x -= 2.0;
    ecs.insert(AbilityMap::load().cloned());
    ecs.insert(MaterialStatManifest::load().cloned());
    [t.a.entity, t.b.entity].map(|entity| {
        let player = ecs
            .read_storage::<Player>()
            .get(entity)
            .unwrap()
            .uuid()
            .to_string();
        let body =
            comp::humanoid::Body::random_with(&mut rand::rng(), &comp::humanoid::Species::Human);
        updater.create_character(entity, player, Application {
            request: Uuid::new_v4(),
            name: if entity == t.a.entity { "Ash" } else { "Fern" }.into(),
            body,
            entry: Default::default(),
        });
        let Message::CharacterScreenResponse(reply) =
            wait_for("issue", || updater.messages().next())
        else {
            panic!()
        };
        let Reply::CharacterCreation(result) = reply.response_kind else {
            panic!()
        };
        let id = result.unwrap().0;
        ecs.write_storage::<Presence>()
            .get_mut(entity)
            .unwrap()
            .kind = PresenceKind::Character(id);
        let uid = ecs.write_resource::<IdMaps>().allocate(entity);
        ecs.write_storage::<Uid>().insert(entity, uid).unwrap();
        let mut bag = Inventory::with_empty();
        let mut item = Item::new_from_asset_expect(if entity == t.a.entity { LOG } else { FOOD });
        item.set_amount(5).unwrap();
        bag.push(item).unwrap();
        ecs.write_storage::<Inventory>()
            .insert(entity, bag)
            .unwrap();
        ecs.write_storage::<comp::Energy>()
            .insert(entity, comp::Energy::new(comp::Body::Humanoid(body)))
            .unwrap();
        ecs.write_storage::<comp::Health>()
            .insert(entity, comp::Health::new(comp::Body::Humanoid(body)))
            .unwrap();
        ecs.write_storage::<comp::InventoryUpdateBuffer>()
            .insert(
                entity,
                comp::InventoryUpdateBuffer::new(comp::InventoryUpdateEvent::Init),
            )
            .unwrap();
        ecs.write_storage::<comp::ActiveAbilities>()
            .insert(entity, Default::default())
            .unwrap();
        ecs.write_storage::<comp::SkillSet>()
            .insert(entity, Default::default())
            .unwrap();
        uid
    })
}

fn receive(peer: &mut Peer) -> Update {
    wait_for("barter reply", || {
        while let Some(msg) = peer.game.try_recv::<ServerGeneral>().unwrap() {
            match msg {
                ServerGeneral::Barter(update) => return Some(update),
                other => peer.receive(other),
            }
        }
        None
    })
}
fn both(t: &mut Trial) -> Box<Trade> {
    let open = |peer: &mut Peer| match receive(peer) {
        Update::Open(t) => t,
        Update::Closed(reason) => panic!("expected an open offer, got {reason:?}"),
    };
    let (a, b) = (open(&mut t.a), open(&mut t.b));
    assert_eq!(a.key, b.key);
    assert_eq!(a.confirmed, b.confirmed);
    assert_eq!(
        a.offers.each_ref().map(|o| o.as_ref().map(|o| (o.terms, o.item.waybill()))),
        b.offers.each_ref().map(|o| o.as_ref().map(|o| (o.terms, o.item.waybill())))
    );
    a
}
fn closed(t: &mut Trial, expected: End) {
    for peer in [&mut t.a, &mut t.b] {
        let Update::Closed(outcome) = receive(peer) else {
            panic!("expected closed")
        };
        assert_eq!(outcome, expected);
    }
}
fn amounts(bag: &Inventory) -> [u32; 2] {
    [LOG, FOOD].map(|name| {
        let item = Item::new_from_asset_expect(name);
        bag.slots()
            .flatten()
            .filter(|i| i.item_definition_id() == item.item_definition_id())
            .map(Item::amount)
            .sum()
    })
}
pub(super) fn totals(t: &Trial) -> [[u32; 2]; 2] {
    let bags = t.state.ecs().read_storage::<Inventory>();
    [t.a.entity, t.b.entity].map(|e| amounts(bags.get(e).unwrap()))
}
fn quote(t: &Trial, a: bool, n: u32) -> Action {
    let bags = t.state.ecs().read_storage::<Inventory>();
    let item = bags
        .get(if a { t.a.entity } else { t.b.entity })
        .unwrap()
        .get(FIRST)
        .unwrap();
    Action::Offer(Terms::new(FIRST, item, n).unwrap())
}

pub(super) struct Driver {
    book: Book,
    now: Instant,
    other: Uid,
    pub(super) updater: CharacterUpdater,
    saves: usize,
    accept: bool,
}
impl Driver {
    fn new(t: &mut Trial, store: &Store) -> Self { Self::open(t, store, None) }

    fn open(t: &mut Trial, store: &Store, writer: Option<persistence::OfficialStore>) -> Self {
        let mut updater = CharacterUpdater::with_store(store.0.clone(), writer).unwrap();
        let [_, other] = setup(t, &mut updater);
        Self {
            book: Book::default(),
            now: Instant::now(),
            other,
            updater,
            saves: 0,
            accept: true,
        }
    }

    fn send(&mut self, t: &Trial, a: bool, request: Request) {
        let peer = if a { &t.a } else { &t.b };
        let entity = peer.entity;
        let ecs = t.state.ecs();
        peer.game.send(ClientGeneral::Barter(request)).unwrap();
        let input = {
            let mut clients = ecs.write_storage::<Client>();
            let c = clients.get_mut(entity).unwrap();
            wait_for("barter request", || c.recv(2).unwrap())
        };
        let ClientGeneral::Barter(request) = input else {
            panic!()
        };
        self.book.apply(
            ecs,
            &t.room,
            BarterEvent { entity, request },
            self.now,
            |pair| {
                if !self.accept {
                    return None;
                }
                self.saves += 1;
                self.updater.queue_exchange(pair)
            },
        )
    }

    fn ready(&mut self, t: &mut Trial) -> Key {
        self.now += Duration::from_secs(6);
        self.send(t, true, Request::Invite(self.other));
        let invite = both(t);
        assert!(!invite.joined);
        self.send(t, false, Request::Act(invite.key, Action::Join));
        let joined = both(t);
        assert!(joined.joined);
        self.send(t, true, Request::Act(joined.key, quote(t, true, 3)));
        let first = both(t);
        assert!(!first.ready());
        self.send(t, false, Request::Act(first.key, quote(t, false, 2)));
        let second = both(t);
        assert!(second.ready());
        second.key
    }

    fn sweep(&mut self, t: &Trial) { self.book.sweep(t.state.ecs(), &t.room, self.now); }
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn both_confirm_the_same_quote_and_both_bags_reopen() -> Result<()> { exchange_and_reopen(false) }

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn official_barter_reopens_both_bags_on_a_new_machine() -> Result<()> { exchange_and_reopen(true) }

fn exchange_and_reopen(official: bool) -> Result<()> {
    let (_home, _wire, mut t) = public_workshop()?;
    let store = Store::new();
    let writer = official.then(|| t.room.keeper_scope().unwrap().open().unwrap().0);
    let mut d = Driver::open(&mut t, &store, writer);
    let key = d.ready(&mut t);
    d.send(&t, true, Request::Act(key, Action::Confirm));
    assert_eq!(both(&mut t).confirmed, [true, false]);
    d.send(&t, false, Request::Act(key, quote(&t, false, 1)));
    let change = both(&mut t);
    assert_eq!(change.confirmed, [false; 2]);
    assert_ne!(change.key, key);
    d.send(&t, true, Request::Act(key, Action::Confirm));
    let Update::Open(correction) = receive(&mut t.a) else {
        panic!()
    };
    assert_eq!(correction.key, change.key);
    let approve = Request::Act(change.key, Action::Confirm);
    d.send(&t, false, approve);
    assert_eq!(both(&mut t).confirmed, [false, true]);
    assert_eq!(totals(&t), [[5, 0], [0, 5]]);
    d.send(&t, true, approve);
    // Replayed confirmations during a save cannot enqueue a second batch.
    d.send(&t, true, approve);
    d.send(&t, false, approve);
    assert_eq!(d.saves, 1);
    let expected = [[2, 1], [3, 4]];
    assert_eq!(totals(&t), expected);
    let Message::DatabaseBatchCompletion {
        batch_id,
        committed,
    } = wait_for("save pair", || d.updater.messages().next())
    else {
        panic!()
    };
    assert!(committed);
    d.book.saved(t.state.ecs(), batch_id, true);
    closed(&mut t, End::Completed);
    d.send(&t, true, approve);
    assert_eq!(d.saves, 1);
    assert!(!d.updater.disconnect_all_clients_requested());
    drop(d);
    let other = Store::new();
    let reader = if official {
        let (_, db) = t.room.keeper_scope().unwrap().open()?;
        CharacterLoader::with_store(other.0.clone(), Some(db))?
    } else {
        CharacterLoader::new(store.0.clone())?
    };
    let ecs = t.state.ecs();
    for (entity, goods) in [t.a.entity, t.b.entity].into_iter().zip(expected) {
        let account = ecs.read_storage::<Player>().get(entity).unwrap().uuid();
        let id = ecs
            .read_storage::<Presence>()
            .get(entity)
            .unwrap()
            .kind
            .character_id()
            .unwrap();
        reader.load_character_data(entity, account.to_string(), id);
        let Message::CharacterScreenResponse(reply) =
            wait_for("reopen", || reader.messages().next())
        else {
            panic!()
        };
        let Reply::CharacterData(data) = reply.response_kind else {
            panic!()
        };
        assert_eq!(amounts(&data.unwrap().0.inventory), goods);
    }
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn no_half_exchange_on_cancel_timeout_distance_disconnect_or_full_bag() -> Result<()> {
    let (_home, _wire, mut t) = public_workshop()?;
    let store = Store::new();
    let mut d = Driver::new(&mut t, &store);
    let key = d.ready(&mut t);
    d.send(&t, true, Request::Act(key, Action::Cancel));
    closed(&mut t, End::Cancelled);
    d.ready(&mut t);
    d.now += Duration::from_secs(121);
    d.sweep(&t);
    closed(&mut t, End::Expired);
    d.ready(&mut t);
    let shift = |t: &Trial, dx| {
        t.state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(t.b.entity)
            .unwrap()
            .0
            .x += dx
    };
    shift(&t, 8.0);
    d.sweep(&t);
    closed(&mut t, End::Unavailable);
    shift(&t, -8.0);
    let key = d.ready(&mut t);
    d.send(&t, true, Request::Act(key, Action::Confirm));
    both(&mut t);
    let bag = |t: &Trial, amount| {
        t.state
            .ecs()
            .write_storage::<Inventory>()
            .get_mut(t.a.entity)
            .unwrap()
            .slot_mut(FIRST)
            .unwrap()
            .as_mut()
            .unwrap()
            .set_amount(amount)
            .unwrap()
    };
    bag(&t, 4);
    d.send(&t, false, Request::Act(key, Action::Confirm));
    closed(&mut t, End::Changed);
    assert_eq!(totals(&t), [[4, 0], [0, 5]]);
    bag(&t, 5);
    let key = d.ready(&mut t);
    d.accept = false;
    d.send(&t, true, Request::Act(key, Action::Confirm));
    both(&mut t);
    d.send(&t, false, Request::Act(key, Action::Confirm));
    closed(&mut t, End::Unavailable);
    d.accept = true;
    {
        let mut bags = t.state.ecs().write_storage::<Inventory>();
        let mut bag = bags.get_mut(t.b.entity).unwrap();
        for i in 1..bag.capacity() {
            *bag.slot_mut(InvSlotId::new(0, i as u16)).unwrap() =
                Some(Item::new_from_asset_expect("common.items.food.apple"));
        }
    }
    let key = d.ready(&mut t);
    d.send(&t, true, Request::Act(key, Action::Confirm));
    both(&mut t);
    d.send(&t, false, Request::Act(key, Action::Confirm));
    closed(&mut t, End::Full);
    d.ready(&mut t);
    t.state.ecs().write_storage::<Client>().remove(t.b.entity);
    d.sweep(&t);
    assert!(matches!(
        receive(&mut t.a),
        Update::Closed(End::Unavailable)
    ));
    assert_eq!(d.saves, 0);
    assert_eq!(totals(&t), [[5, 0], [0, 5]]);
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn failed_second_character_write_rolls_back_the_first_and_never_announces_success() -> Result<()> {
    let (_home, _wire, mut t) = public_workshop()?;
    let store = Store::new();
    let mut d = Driver::new(&mut t, &store);
    let db = rusqlite::Connection::open(store.0.read().unwrap().db_dir.join("db.sqlite")).unwrap();
    let count = || {
        db.query_row(
            "SELECT count(*) FROM item WHERE item_definition_id = ?1",
            [LOG],
            |r| r.get::<_, i64>(0),
        )
        .unwrap()
    };
    let before = count();
    // The supplier saves two logs first. Reject the receiver's three.
    db.execute_batch(
        "CREATE TRIGGER reject_delivery BEFORE INSERT ON item
        WHEN NEW.item_definition_id = 'common.items.log.wood' AND NEW.stack_size = 3
        BEGIN SELECT RAISE(ABORT, 'save fixture'); END;",
    )
    .unwrap();
    let key = d.ready(&mut t);
    d.send(&t, true, Request::Act(key, Action::Confirm));
    both(&mut t);
    d.send(&t, false, Request::Act(key, Action::Confirm));
    let Message::DatabaseBatchCompletion {
        batch_id,
        committed,
    } = wait_for("failed batch", || d.updater.messages().next())
    else {
        panic!()
    };
    assert!(!committed);
    assert!(d.updater.disconnect_all_clients_requested());
    d.book.saved(t.state.ecs(), batch_id, committed);
    closed(&mut t, End::Unavailable);
    assert_eq!(count(), before);
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn a_fresh_register_ignores_local_files_and_blocks_the_old_writer() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let store = Store::new();
    // A populated local reference save has no authority on the public world.
    drop(Driver::new(&mut t, &store));
    let account = f.resident.to_string();
    let form = Application {
        request: Uuid::new_v4(),
        name: "Ash".into(),
        body: comp::humanoid::Body::random_with(&mut rand::rng(), &comp::humanoid::Species::Human),
        entry: Default::default(),
    };
    let campaign = &f.profile.campaign;
    let scope = t.room.keeper_scope().unwrap();
    let (mut writer, mut reader) = scope.clone().open()?;
    assert!(reader.list(&account)?.is_empty());
    let id = writer.create(&account, form.clone())?.0;
    assert_eq!(writer.create(&account, form.clone())?.0, id);
    assert!(reader.load(&f.guest.to_string(), id).is_err());
    let (saved, _) = reader.load(&account, id)?;
    assert_eq!(amounts(&saved.inventory), [0, 1]);
    let edited = writer
        .edit(&account, id, Some("Cedar".into()), (saved.body,), None)?
        .1;
    assert!(edited[0].keeper.as_ref().unwrap().starter);
    let (_, mut second) = scope.open()?;
    assert_eq!(second.list(&account)?[0].character.alias, "Cedar");
    let next =
        f.db.query_one(
            "UPDATE wb_home SET generation=generation+1
        WHERE campaign=$1 RETURNING generation",
            &[campaign],
        )?
        .get::<_, i64>(0);
    assert!(
        writer
            .edit(&account, id, Some("Stale".into()), (saved.body,), None)
            .is_err()
    );
    assert!(reader.load(&account, id).is_err());
    let takeover = persistence::Scope::new(
        f.dsn.clone(),
        campaign.clone(),
        t.room.instance().unwrap().0,
        next,
    );
    let (mut writer, mut reader) = takeover.clone().open()?;
    assert_eq!(reader.list(&account)?[0].character.alias, "Cedar");
    let mut other = form.clone();
    other.request = Uuid::new_v4();
    other.name = "Pine".into();
    let mut updater = CharacterUpdater::with_store(store.0.clone(), Some(writer))?;
    updater.queue_character_deletion(account.clone(), id);
    updater.batch_update(std::iter::empty());
    assert!(matches!(
        wait_for("retire", || updater.messages().next()),
        Message::DatabaseBatchCompletion {
            committed: true,
            ..
        }
    ));
    drop(updater);
    assert!(reader.list(&account)?.is_empty());
    (writer, _) = takeover.open()?;
    assert!(writer.create(&account, form).is_err());
    let (new, list) = writer.create(&account, other)?;
    assert_ne!(id, new);
    assert!(!list[0].keeper.as_ref().unwrap().starter);
    Ok(())
}

#[test]
#[ignore = "needs a disposable ORUN_TEST_DATABASE"]
fn a_retired_recipient_aborts_the_whole_official_exchange() -> Result<()> {
    let (mut f, _wire, mut t) = public_workshop()?;
    let store = Store::new();
    let (writer, mut reader) = t.room.keeper_scope().unwrap().open()?;
    let mut d = Driver::open(&mut t, &store, Some(writer));
    let key = d.ready(&mut t);
    d.send(&t, true, Request::Act(key, Action::Confirm));
    both(&mut t);
    let campaign = &f.profile.campaign;
    let original = reader.list(&f.resident.to_string())?[0]
        .character
        .id
        .unwrap();
    f.db.query_one(
        "DELETE FROM wb_keeper WHERE campaign=$1 AND player=$2::text::uuid RETURNING character_id",
        &[campaign, &f.guest.to_string()],
    )?;
    d.send(&t, false, Request::Act(key, Action::Confirm));
    let Message::DatabaseBatchCompletion {
        batch_id,
        committed,
    } = wait_for("rollback", || d.updater.messages().next())
    else {
        panic!()
    };
    assert!(!committed && d.updater.disconnect_all_clients_requested());
    d.book.saved(t.state.ecs(), batch_id, committed);
    closed(&mut t, End::Unavailable);
    let (saved, _) = reader.load(&f.resident.to_string(), original)?;
    assert_eq!(amounts(&saved.inventory), [0, 1]);
    let revision: i64 =
        f.db.query_one(
            "SELECT revision FROM wb_keeper WHERE campaign=$1 AND character_id=$2",
            &[campaign, &original.0],
        )?
        .get(0);
    assert_eq!(revision, 0);
    Ok(())
}

pub(super) fn provision(t: &mut Trial) -> Result<(Store, Driver, [i64; 2])> {
    let store = Store::new();
    let (writer, mut reader) = t.room.keeper_scope().unwrap().open()?;
    let driver = Driver::open(t, &store, Some(writer));
    // Replace the barter fixture's goods with the issued native kits.
    let ecs = t.state.ecs();
    let ids = [t.a.entity, t.b.entity].map(|e| {
        let id = ecs
            .read_storage::<Presence>()
            .get(e)
            .unwrap()
            .kind
            .character_id()
            .unwrap();
        let player = ecs
            .read_storage::<Player>()
            .get(e)
            .unwrap()
            .uuid()
            .to_string();
        let bag = reader.load(&player, id).unwrap().0.inventory;
        ecs.write_storage::<Inventory>().insert(e, bag).unwrap();
        id.0
    });
    Ok((store, driver, ids))
}

impl Driver {
    pub(super) fn sell(&mut self, t: &mut Trial, goods: &str) {
        self.send(t, true, Request::Invite(self.other));
        let key = both(t).key;
        self.send(t, false, Request::Act(key, Action::Join));
        let mut sold = None;
        for (a, e, asset) in [(true, t.a.entity, goods), (false, t.b.entity, FOOD)] {
            let key = both(t).key;
            let bags = t.state.ecs().read_storage::<Inventory>();
            let bag = bags.get(e).unwrap();
            let slot = bag
                .get_slot_of_item(&Item::new_from_asset_expect(asset))
                .unwrap();
            let item = bag.get(slot).unwrap();
            if a {
                sold = item.waybill();
            }
            let terms = Terms::new(slot, item, 1).unwrap();
            drop(bags);
            self.send(t, a, Request::Act(key, Action::Offer(terms)));
        }
        let open = both(t);
        let waybills = open.offers.iter().flatten().filter_map(|o| o.item.waybill());
        assert!(waybills.eq([sold.expect("sealed timber in the seller's bag")]));
        let key = open.key;
        self.send(t, true, Request::Act(key, Action::Confirm));
        both(t);
        self.send(t, false, Request::Act(key, Action::Confirm));
        let Message::DatabaseBatchCompletion {
            batch_id,
            committed,
        } = wait_for("commit exchange", || self.updater.messages().next())
        else {
            panic!()
        };
        assert!(committed);
        self.book.saved(t.state.ecs(), batch_id, committed);
        closed(t, End::Completed);
    }
}
