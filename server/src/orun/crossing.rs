//! A post-admission exercise. Two native transports talk to the same room
//! worker through the game and terrain streams. There is no login endpoint
//! in this test.
use super::{Client, Room, district, ledger::Result};
use common::{
    ViewDistances,
    character::CharacterId,
    comp::{Player, Pos, Presence, PresenceKind},
    event::{ClientDisconnectEvent, EventBus},
    orun::{self, Command, Intent, Outcome, Profile, Receipt, Snapshot},
    resources::{BattleMode, GameMode},
    terrain::{Block, CoordinateConversions, MapSizeLg, TerrainChunk, TerrainGrid},
    uuid::Uuid,
    vol::{ReadVol, WriteVol},
};
use common_net::msg::{
    ClientGeneral, ClientType, CompressedData, OrunStatus, SerializedTerrainChunk, ServerGeneral,
    orun::{Check, Layer, valid_plan},
};
use common_state::State;
use network::{ConnectAddr, ListenAddr, Network, Participant, Pid, Promises, Stream};
use serde_json::{Value, json};
use specs::{Builder, Entity, WorldExt};
use std::{
    cell::RefCell,
    net::{SocketAddr, TcpListener},
    rc::Rc,
    sync::Arc,
    thread,
    time::{Duration, Instant},
};
use tokio::runtime::Runtime;
use vek::{Vec2, Vec3};

fn seam() -> [Vec2<i32>; 2] {
    let tree = orun::world(orun::TREE);
    [tree, tree + Vec2::unit_y()].map(|p| p.wpos_to_cpos())
}

fn regenerate(state: &mut State, room: &Room) {
    for key in seam() {
        let mut chunk = district::generate(key, Default::default()).unwrap();
        district::restore(key, &mut chunk, room.overlay());
        room.restore_plate(key, &mut chunk);
        state.insert_chunk(key, Arc::new(chunk));
    }
}

fn wait_for<T>(label: &str, mut poll: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(value) = poll() {
            return value;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "timeout: {label}");
        thread::sleep(Duration::from_millis(2));
    }
}

// The two readers and the driver run on one test thread. Keep the order
// at the receiving end, including duplicates and the command with no reply.
type Trace = Rc<RefCell<Vec<Value>>>;

struct Wire {
    events: Trace,
    network: Network,
    addr: SocketAddr,
    runtime: Runtime,
}

impl Wire {
    fn listen() -> Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let network = Network::new(Pid::new(), &runtime);
        let addr = TcpListener::bind("127.0.0.1:0")?.local_addr()?;
        runtime.block_on(network.listen(ListenAddr::Tcp(addr)))?;
        Ok(Self {
            events: Trace::default(),
            network,
            addr,
            runtime,
        })
    }

    fn join(&mut self, state: &mut State, room: &Room, id: Uuid, host: bool) -> Result<Peer> {
        assert!(room.admitted(id));
        self.attach(state, id, host)
    }

    fn attach(&mut self, state: &mut State, id: Uuid, host: bool) -> Result<Peer> {
        let net = Network::new(Pid::new(), &self.runtime);
        let addr = ConnectAddr::Tcp(self.addr);
        let connect = async {
            let mut remote = net.connect(addr.clone()).await.unwrap();
            let participant = self.network.connected().await.unwrap();
            let ordered = Promises::ORDERED | Promises::CONSISTENCY;
            let packed = ordered | Promises::COMPRESSED;
            let general = participant.open(3, packed, 500).await.unwrap();
            let ping = participant.open(2, ordered, 500).await.unwrap();
            let register = participant.open(3, packed, 500).await.unwrap();
            let character = participant.open(3, packed, 500).await.unwrap();
            let game = participant.open(3, packed, 100_000).await.unwrap();
            let terrain = participant.open(4, ordered, 20_000).await.unwrap();
            let mut streams = Vec::with_capacity(6);
            for _ in 0..6 {
                streams.push(remote.opened().await.unwrap());
            }
            (
                Client::new(
                    ClientType::Game,
                    participant,
                    addr,
                    0.,
                    None,
                    general,
                    ping,
                    register,
                    character,
                    game,
                    terrain,
                ),
                remote,
                streams,
            )
        };
        let (client, remote, mut streams) = self
            .runtime
            .block_on(async { tokio::time::timeout(Duration::from_secs(10), connect).await })?;
        let terrain = streams.pop().unwrap();
        let game = streams.pop().unwrap();
        let player = Player::new(
            if host { "Host" } else { "Visitor" }.into(),
            BattleMode::PvE,
            id,
            None,
        );
        let kind = PresenceKind::Character(CharacterId(if host { 1 } else { 2 }));
        let offset = if host { -0.65 } else { 0.65 };
        let pos = Pos(orun::trunk() + Vec3::new(offset, -3., -1.));
        let entity = state
            .ecs_mut()
            .create_entity()
            .with(client)
            .with(player)
            .with(pos)
            .with(Presence::new(
                ViewDistances {
                    terrain: 5,
                    entity: 5,
                },
                kind,
            ))
            .build();
        Ok(Peer {
            events: self.events.clone(),
            entity,
            host,
            game,
            terrain,
            other_streams: streams,
            _remote: remote,
            _net: net,
            view: TerrainGrid::new(
                MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
                Arc::new(TerrainChunk::water(0)),
            )
            .unwrap(),
            checks: vec![],
            snapshot: None,
            status: OrunStatus::Recovering,
            dew: None,
            pump: None,
            builder: None,
            receipts: vec![],
        })
    }
}

struct Peer {
    events: Trace,
    entity: Entity,
    host: bool,
    game: Stream,
    terrain: Stream,
    other_streams: Vec<Stream>,
    _remote: Participant,
    _net: Network,
    view: TerrainGrid,
    checks: Vec<Check>,
    snapshot: Option<Snapshot>,
    status: OrunStatus,
    dew: Option<common_net::msg::orun::dew::Dew>,
    pump: Option<common_net::msg::orun::pump::Pulse>,
    builder: Option<Uuid>,
    receipts: Vec<Receipt>,
}

impl Peer {
    fn disconnect(self, state: &mut State) {
        state.ecs_mut().delete_entity(self.entity).unwrap();
        state.ecs_mut().maintain();
    }

    fn send(&self, command: Command) { self.game.send(ClientGeneral::Orun(command)).unwrap(); }

    fn submit(&self, state: &State, room: &Room) {
        let ecs = state.ecs();
        let mut clients = ecs.write_storage::<Client>();
        let client = clients.get_mut(self.entity).unwrap();
        let ClientGeneral::Orun(cmd) = wait_for("command", || client.recv(2).unwrap()) else {
            panic!("unexpected player input");
        };
        let players = ecs.read_storage::<Player>();
        let pos = ecs.read_storage::<Pos>().get(self.entity).unwrap().0;
        self.events
            .borrow_mut()
            .push(json!({"host":self.host,"input":cmd}));
        room.submit(
            self.entity,
            players.get(self.entity).unwrap(),
            client,
            pos,
            true,
            false,
            false,
            &state.terrain(),
            cmd,
        );
    }

    fn next(&mut self) {
        match wait_for("game stream", || {
            self.game.try_recv::<ServerGeneral>().unwrap()
        }) {
            ServerGeneral::OrunChecks(checks) => {
                assert!(valid_plan(&checks));
                self.checks = checks;
            },
            ServerGeneral::OrunDewReceipt(ack) => self.events.borrow_mut().push(json!({"dew_receipt":ack})),
            ServerGeneral::OrunDew(dew) => self.dew = Some(dew),
            ServerGeneral::OrunPulse(pump) => self.pump = Some(pump),
            ServerGeneral::OrunBuilder(builder) => self.builder = builder,
            ServerGeneral::OrunStatus(status) => {
                self.events
                    .borrow_mut()
                    .push(json!({"host":self.host,"status":status}));
                self.status = status;
            },
            ServerGeneral::Orun(update) => {
                assert_eq!(update.is_host, self.host);
                self.events.borrow_mut().push(json!({"update":update}));
                self.snapshot = Some(update.state);
                self.receipts.extend(update.receipt);
            },
            _ => panic!("unexpected game message"),
        }
    }

    fn synced(&mut self, room: &Room) {
        let expected = room.0.as_ref().unwrap().state;
        while self.snapshot != Some(expected) || self.status != OrunStatus::Active {
            self.next();
        }
        assert!(!self.checks.is_empty());
    }

    fn expect_receipt(&mut self, cmd: Command, result: Outcome, replay: bool) {
        while self.receipts.is_empty() {
            self.next();
        }
        let r = self.receipts.remove(0);
        assert_eq!(
            (r.id, r.revision, r.outcome, r.replay),
            (cmd.id, cmd.expected + 1, result, replay)
        );
    }

    fn transfer(&mut self, state: &State, msg: ServerGeneral) {
        state
            .ecs()
            .read_storage::<Client>()
            .get(self.entity)
            .unwrap()
            .send(msg)
            .unwrap();
        match wait_for("terrain stream", || {
            self.terrain.try_recv::<ServerGeneral>().unwrap()
        }) {
            ServerGeneral::TerrainChunkUpdate {
                key,
                chunk: Ok(bytes),
            } => {
                self.view.insert(key, Arc::new(bytes.to_chunk().unwrap()));
            },
            ServerGeneral::TerrainBlockUpdates(bytes) => {
                for (p, b) in bytes.decompress().unwrap() {
                    self.view.set(p, b).unwrap();
                }
            },
            _ => panic!("unexpected terrain message"),
        };
    }

    fn refresh(&mut self, state: &State) {
        for key in seam() {
            let chunk = SerializedTerrainChunk::via_heuristic(
                state.terrain().get_key_real(key).unwrap(),
                false,
            );
            self.transfer(state, ServerGeneral::TerrainChunkUpdate {
                key,
                chunk: Ok(chunk),
            });
        }
    }

    fn consistent(&self) -> bool {
        let snapshot = self.snapshot.unwrap();
        let mut count = 0;
        for c in self.checks.iter().filter(|c| c.layer == Layer::Orchard) {
            count += 1;
            if !self
                .view
                .get_key_real(c.key)
                .is_some_and(|chunk| c.matches(chunk, c.layer.index(&snapshot)))
            {
                return false;
            }
        }
        count == 2
    }

    fn check(&self, felled: bool) {
        let s = self.snapshot.unwrap();
        let length = if felled { 26_000 } else { 31_796 };
        assert_eq!(
            (s.felled, s.logs, s.revision, s.route_mm),
            (felled, i64::from(felled), i64::from(felled), Some(length))
        );
        assert!(self.consistent());
        let local = district::crossing(felled, |p| self.view.get(p).ok().copied());
        assert_eq!(local, Some(length));
        self.events.borrow_mut().push(json!({"host":self.host,"local_route_mm":local,"epoch":s.epoch,"revision":s.revision,"logs":s.logs}));
    }
}

fn enter(
    wire: &mut Wire,
    profile: &Profile,
    dsn: &str,
    host: Uuid,
    visitor: Uuid,
) -> Result<(State, Room, Peer, Peer)> {
    let mut state = State::server(
        State::pools(GameMode::Server),
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(0)),
        |_| {},
        #[cfg(feature = "plugins")]
        Default::default(),
    );
    state.ecs_mut().register::<Client>();
    state.ecs_mut().register::<Presence>();
    crate::events::register_event_busses(state.ecs_mut());
    let mut room = Room::launch(
        profile.clone(),
        host,
        [visitor].into_iter().collect(),
        dsn.into(),
    )
    .unwrap();
    regenerate(&mut state, &room);
    assert!(!room.admitted(visitor));
    let mut a = wire.join(&mut state, &room, host, true)?;
    wait_for("host lease", || {
        room.drain(&state, 5);
        room.publish(&state, 5);
        room.admitted(visitor).then_some(())
    });
    let mut b = wire.join(&mut state, &room, visitor, false)?;
    room.publish(&state, 6);
    for player in [&mut a, &mut b] {
        player.synced(&room);
        player.refresh(&state);
    }
    Ok((state, room, a, b))
}

fn replies(room: &mut Room, state: &State, tick: u64, id: Uuid) {
    wait_for("ledger response", || {
        room.drain(state, tick);
        room.0
            .as_ref()
            .unwrap()
            .acknowledgements
            .iter()
            .any(|(_, _, ack)| ack.id == id)
            .then_some(())
    });
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
fn copper_trough_requires_a_nearby_host_and_agrees_on_both_peers() -> Result<()> {
    use common_net::msg::orun::pump::{self, Operate, Stage};
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let profile = common_net::msg::orun_profile(format!("bowl-{host}"));
    let mut wire = Wire::listen()?;
    let (state, mut room, mut a, mut b) = enter(&mut wire, &profile, &dsn, host, guest)?;
    let epoch = a.snapshot.unwrap().epoch;
    let beside = orun::feet(Vec3::new(111, 391, 24));
    let first = Operate {
        expected: 0,
        epoch,
        control: common_net::msg::orun::pump::Control::Bowl,
    };
    room.operate_pump(guest, beside, &state.terrain(), first);
    room.operate_pump(host, orun::feet(orun::SITES[0].1), &state.terrain(), first);
    let wall = orun::world(Vec2::new(110, 391)).with_z(orun::SEA + 25);
    state.set_block(
        wall,
        Block::new(common::terrain::BlockKind::Rock, vek::Rgb::broadcast(90)),
    );
    state.apply_terrain_changes(|_, _| {});
    room.operate_pump(host, beside, &state.terrain(), first);
    state.set_block(wall, Block::empty());
    state.apply_terrain_changes(|_, _| {});
    // A FIFO barrier distinguishes rejected inputs from delayed commits.
    let marker = Command {
        id: Uuid::new_v4(),
        expected: 0,
        intent: Intent::FellOrchardTree,
    };
    b.send(marker);
    b.submit(&state, &room);
    replies(&mut room, &state, 7, marker.id);
    state.apply_terrain_changes(|_, _| {});
    room.publish(&state, 8);
    b.expect_receipt(marker, Outcome::Felled, false);
    a.synced(&room);
    assert_eq!(a.pump.unwrap().stage, Stage::Running);
    state
        .ecs()
        .write_storage::<Pos>()
        .get_mut(a.entity)
        .unwrap()
        .0 = beside;
    for (index, stage) in [
        Stage::Still,
        Stage::Dipped,
        Stage::Open,
        Stage::Echo,
        Stage::Running,
    ]
    .into_iter()
    .enumerate()
    {
        if stage == Stage::Echo {
            thread::sleep(Duration::from_millis(1000));
        }
        if stage == Stage::Running {
            thread::sleep(Duration::from_millis(1550));
        }
        let expected = index as i64 + 1;
        let request = Operate { expected, ..first };
        a.game.send(ClientGeneral::OrunPump(request))?;
        {
            let mut clients = state.ecs().write_storage::<Client>();
            let client = clients.get_mut(a.entity).unwrap();
            let ClientGeneral::OrunPump(received) = wait_for("valve", || client.recv(2).unwrap())
            else {
                panic!("unexpected request")
            };
            room.operate_pump(host, beside, &state.terrain(), received);
        }
        wait_for("pump", || {
            room.drain(&state, 9 + index as u64);
            (room.0.as_ref()?.state.revision == expected + 1).then_some(())
        });
        room.publish(&state, 9 + index as u64);
        for peer in [&mut a, &mut b] {
            peer.synced(&room);
            assert_eq!(peer.pump.unwrap().stage, stage);
        }
    }
    assert_eq!(a.pump.unwrap().notes, 1);
    assert_eq!(a.pump, b.pump);
    assert_eq!(b.snapshot.unwrap().logs, 1);
    use pump::Control::{Brace, Transfer};
    let inside = orun::feet(Vec3::new(105, 395, 24));
    for peer in [&mut a, &mut b] {
        peer.refresh(&state);
    }
    // Moving water must reach both terrain streams. A brace relieves the
    // plate without emptying the tank. Draining alone works as well.
    for (i, (control, load, spill)) in [
        (Transfer, 6, true), (Brace, 3, false), (Transfer, 1, false),
        (Brace, 2, false), (Transfer, 6, true), (Transfer, 2, false),
    ].into_iter().enumerate() {
        let tick = 14 + i as u64;
        let expected = 6 + i as i64;
        let request = Operate { epoch, expected, control };
        room.operate_pump(host, inside, &state.terrain(), request);
        wait_for("tank", || {
            room.drain(&state, tick);
            (room.0.as_ref()?.state.revision == expected + 1).then_some(())
        });
        state.apply_terrain_changes(|_, _| {});
        room.publish(&state, tick);
        for peer in [&mut a, &mut b] {
            peer.synced(&room);
            let pulse = peer.pump.unwrap();
            assert_eq!((pulse.plate.load(), pulse.plate.tilted()), (load, spill));
            assert_eq!(pulse.notes, 1);
            peer.transfer(&state, ServerGeneral::TerrainBlockUpdates(CompressedData::compress(
                &state.terrain_changes().modified_blocks, 1,
            )));
            assert!(world::orun_plate::updates(pulse.plate)
                .all(|(p, block)| peer.view.get(p).ok() == Some(&block)));
            let mut wet = 0;
            for (pos, water) in pulse.plate.cells() {
                let actual = peer.view.get(pos).unwrap().kind() == common::terrain::BlockKind::Water;
                assert_eq!(actual, water);
                wet += i32::from(actual);
            }
            assert_eq!(wet, 7);
            assert!(peer.consistent());
        }
    }
    room.stop(20);
    Ok(())
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
fn visitor_fits_reserved_tread_over_two_native_streams() -> Result<()> {
    use common_net::msg::OrunTread;
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let profile = common_net::msg::orun_profile(format!("tread-{host}"));
    let mut wire = Wire::listen()?;
    let (mut state, mut room, mut a, mut b) = enter(&mut wire, &profile, &dsn, host, guest)?;
    let epoch = a.snapshot.unwrap().epoch;
    let cut = Command {
        id: Uuid::new_v4(),
        expected: 0,
        intent: Intent::FellOrchardTree,
    };
    b.send(cut);
    b.submit(&state, &room);
    replies(&mut room, &state, 7, cut.id);
    state.apply_terrain_changes(|_, _| {});
    room.publish(&state, 8);
    b.expect_receipt(cut, Outcome::Felled, false);
    a.synced(&room);
    let request = OrunTread {
        epoch,
        expected: 1,
        builder: Some(guest),
    };
    room.assign_tread(guest, request);
    room.assign_tread(host, OrunTread {
        builder: Some(Uuid::new_v4()),
        ..request
    });
    a.game.send(ClientGeneral::OrunTread(request))?;
    {
        let mut clients = state.ecs().write_storage::<Client>();
        let client = clients.get_mut(a.entity).unwrap();
        let ClientGeneral::OrunTread(received) = wait_for("assignment", || client.recv(2).unwrap())
        else {
            panic!("unexpected host input")
        };
        room.assign_tread(host, received);
    }
    wait_for("reserve", || {
        room.drain(&state, 9);
        (room.0.as_ref()?.builder == Some(guest)).then_some(())
    });
    room.publish(&state, 9);
    for peer in [&mut a, &mut b] {
        peer.synced(&room);
        peer.next();
        assert_eq!(peer.builder, Some(guest));
        assert_eq!(peer.snapshot.unwrap().logs, 1);
    }
    let arch = district::arch::key();
    state.insert_chunk(
        arch,
        Arc::new(district::generate(arch, room.overlay()).unwrap()),
    );
    state
        .ecs()
        .write_storage::<Pos>()
        .get_mut(b.entity)
        .unwrap()
        .0 = orun::feet(orun::PLANK) + Vec3::unit_x() * 2.;
    let fit = Command {
        id: Uuid::new_v4(),
        expected: 2,
        intent: Intent::SetPlank { fitted: true },
    };
    b.send(fit);
    b.submit(&state, &room);
    replies(&mut room, &state, 10, fit.id);
    state.apply_terrain_changes(|_, _| {});
    room.publish(&state, 11);
    b.expect_receipt(fit, Outcome::Fitted, false);
    assert!(b.builder.is_none());
    assert!(district::arch::matches(true, |p| state.get_block(p)));
    assert_eq!(b.snapshot.unwrap().logs, 0);
    b.send(fit);
    b.submit(&state, &room);
    replies(&mut room, &state, 12, fit.id);
    room.publish(&state, 12);
    b.expect_receipt(fit, Outcome::Fitted, true);
    use common_net::msg::orun::dew::{Action, Talk};
    // Fast-forward only the room's simulation clock, never the lease.
    let carried = wait_for("full pouch leaves Reed Pool", || {
        room.advance_dew(Duration::from_millis(200), false);
        room.drain(&state, 13);
        room.0.as_ref()?.dew.filter(|d| d.action == Action::Haul)
    });
    room.publish(&state, 13);
    for peer in [&mut a, &mut b] {
        while peer.dew != Some(carried) {
            peer.next();
        }
        assert_eq!(peer.dew.unwrap().pouch, 2);
    }
    b.disconnect(&mut state);
    let mut b = wire.join(&mut state, &room, guest, false)?;
    room.publish(&state, 13);
    b.synced(&room);
    assert_eq!(a.dew, b.dew);
    assert_eq!(b.dew.unwrap().individual, carried.individual);
    wait_for("animal brings the empty bowl", || {
        room.advance_dew(Duration::from_millis(200), false);
        room.drain(&state, 13);
        room.0.as_ref()?.dew.filter(|d| d.action == Action::Offer)
    });
    state.apply_terrain_changes(|_, _| {});
    room.publish(&state, 14);
    for peer in [&mut a, &mut b] {
        peer.synced(&room);
        assert_eq!(peer.dew.unwrap().action, Action::Offer);
        assert_eq!(peer.snapshot.unwrap().jug.watered, 2);
        assert_eq!(peer.dew.unwrap().individual, carried.individual);
    }
    let d = b.dew.unwrap();
    let talk = Talk {
        install: None,
        id: Uuid::new_v4(),
        individual: d.individual,
        epoch,
        sequence: d.sequence,
    };
    room.talk(a.entity, host, orun::plank_rim(), &state.terrain(), talk);
    let keeper = d.pos + Vec3::unit_y();
    for peer in [&b, &a] {
        peer.game.send(ClientGeneral::OrunDew(talk))?;
        let mut clients = state.ecs().write_storage::<Client>();
        let client = clients.get_mut(peer.entity).unwrap();
        let ClientGeneral::OrunDew(request) = wait_for("accept bowl", || client.recv(2).unwrap())
        else {
            panic!("wrong interaction")
        };
        room.talk(
            peer.entity,
            if peer.host { host } else { guest },
            keeper,
            &state.terrain(),
            request,
        );
    }
    wait_for("one owner", || {
        room.drain(&state, 15);
        room.0.as_ref()?.dew?.owner
    });
    room.publish(&state, 15);
    for peer in [&mut a, &mut b] {
        peer.synced(&room);
        assert_eq!(peer.dew.unwrap().owner, Some(guest));
    }
    // The guest has bonded. The host alone can convert the planting bay.
    let tap = common_net::msg::orun::dew::tap() + Vec3::unit_y();
    let mut desired = Some(0);
    for tick in 16..=17 {
        let kit = Talk {
            install: Some(desired.is_some()),
            id: Uuid::new_v4(),
            sequence: a.dew.unwrap().sequence,
            ..talk
        };
        a.game.send(ClientGeneral::OrunDew(kit))?;
        let request = {
            let mut clients = state.ecs().write_storage::<Client>();
            let client = clients.get_mut(a.entity).unwrap();
            let ClientGeneral::OrunDew(request) = wait_for("bay", || client.recv(2).unwrap())
            else { panic!("wrong kit action") };
            request
        };
        room.talk(a.entity, host, tap, &state.terrain(), request);
        wait_for("change planting bay", || {
            room.drain(&state, tick);
            (room.0.as_ref()?.dew?.cistern == desired).then_some(())
        });
        state.apply_terrain_changes(|_, _| {});
        for (p, block) in world::orun_cistern::cells(desired) {
            assert_eq!(state.get_block(p), Some(block));
        }
        room.publish(&state, tick);
        for peer in [&mut a, &mut b] {
            peer.synced(&room);
            assert_eq!(peer.dew.unwrap().cistern, desired);
        }
        desired = None;
    }
    room.stop(18);
    Ok(())
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
fn two_peers_one_tree_after_lost_ack_unload_and_restart() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let host = Uuid::new_v4();
    let visitor = Uuid::new_v4();
    let profile = common_net::msg::orun_profile(format!("crossing-{}", Uuid::new_v4()));
    let mut wire = Wire::listen()?;
    let (mut state, mut room, mut a, b) = enter(&mut wire, &profile, &dsn, host, visitor)?;
    let epoch = a.snapshot.unwrap().epoch;
    a.check(false);
    b.check(false);
    room.0.as_mut().unwrap().drop_guest = super::VisitorDrop::Armed;

    // Send both inputs before the game thread drains either. Queue a retry
    // from the visitor on the old connection before disconnect processing.
    let cut = Command {
        id: Uuid::new_v4(),
        expected: 0,
        intent: Intent::FellOrchardTree,
    };
    let competing = Command {
        id: Uuid::new_v4(),
        ..cut
    };
    b.send(cut);
    a.send(competing);
    b.send(cut);
    b.submit(&state, &room);
    b.submit(&state, &room);
    a.submit(&state, &room);
    replies(&mut room, &state, 7, competing.id);
    let disconnected = state
        .ecs()
        .read_resource::<EventBus<ClientDisconnectEvent>>()
        .recv_all()
        .map(|ev| ev.0)
        .collect::<Vec<_>>();
    assert_eq!(disconnected, [b.entity]);
    assert!(
        !room
            .0
            .as_ref()
            .unwrap()
            .acknowledgements
            .iter()
            .any(|(e, _, _)| *e == b.entity),
        "retry leaked an acknowledgement to the disconnected visitor"
    );

    // Until the native update reaches collision the host cannot be told
    // to walk through the opening, even though the row is already durable.
    room.publish(&state, 7);
    assert!(!room.0.as_ref().unwrap().published);
    assert!(!room.admitted(visitor));
    state.apply_terrain_changes(|_, _| {});
    let projection = Instant::now();
    room.publish(&state, 8);
    let elapsed = projection.elapsed();
    wire.events
        .borrow_mut()
        .push(json!({"visitor_lost_reply":cut.id,"publish_us":elapsed.as_micros()}));
    b.disconnect(&mut state);
    a.synced(&room);
    a.expect_receipt(competing, Outcome::Stale, false);
    assert!(!a.consistent());
    a.transfer(
        &state,
        ServerGeneral::TerrainBlockUpdates(CompressedData::compress(
            &state.terrain_changes().modified_blocks,
            1,
        )),
    );
    a.check(true);

    // The host stays online. A new entity for the same player can recover
    // the command but cannot receive the previous connection's queued reply.
    let mut b = wire.join(&mut state, &room, visitor, false)?;
    room.publish(&state, 9);
    b.synced(&room);
    b.refresh(&state);
    b.check(true);
    assert_eq!(b.snapshot.unwrap().epoch, epoch);
    b.send(cut);
    b.submit(&state, &room);
    replies(&mut room, &state, 10, cut.id);
    room.publish(&state, 10);
    b.expect_receipt(cut, Outcome::Felled, true);
    for key in seam() {
        assert!(state.remove_chunk(key));
        assert!(a.view.remove(key).is_some());
        assert!(b.view.remove(key).is_some());
    }
    wire.events
        .borrow_mut()
        .push(json!({"unloaded":seam().map(|k|[k.x,k.y])}));
    room.publish(&state, 11);
    for p in [&mut a, &mut b] {
        p.synced(&room);
        assert_eq!(p.snapshot.unwrap().route_mm, None);
        assert!(!p.consistent());
    }
    regenerate(&mut state, &room);
    room.publish(&state, 15);
    for p in [&mut a, &mut b] {
        p.synced(&room);
        p.refresh(&state);
        p.check(true);
    }
    // A same-tick replacement never exposes an unloaded frame. Both clients
    // must be paused even if only the approach (not a tree cell) is stale.
    let path = orun::world(orun::TREE + Vec2::unit_y() * 14).with_z(orun::TRUNK_HEIGHT);
    let key = path.xy().wpos_to_cpos();
    let mut bad = district::generate(key, room.overlay()).unwrap();
    bad.set(
        path - key.cpos_to_wpos().with_z(0) - Vec3::unit_z(),
        Block::empty(),
    )
    .unwrap();
    state.insert_chunk(key, Arc::new(bad));
    room.publish(&state, 16);
    assert!(
        !room.admitted(visitor),
        "same-frame chunk replacement kept a stale route"
    );
    for peer in [&mut a, &mut b] {
        peer.next();
        assert_eq!(peer.status, OrunStatus::Recovering);
    }
    regenerate(&mut state, &room);
    room.publish(&state, 17);
    for peer in [&mut a, &mut b] {
        peer.synced(&room);
        peer.check(true);
    }
    room.stop(18);
    a.disconnect(&mut state);
    b.disconnect(&mut state);
    drop(state);

    let (mut state, mut room, mut a, mut b) = enter(&mut wire, &profile, &dsn, host, visitor)?;
    assert_eq!(a.snapshot.unwrap().epoch, epoch + 1);
    assert_eq!(a.snapshot, b.snapshot);
    for (p, cmd, result) in [
        (&mut a, competing, Outcome::Stale),
        (&mut b, cut, Outcome::Felled),
    ] {
        p.check(true);
        p.send(cmd);
        p.submit(&state, &room);
        replies(&mut room, &state, 20, cmd.id);
        room.publish(&state, 20);
        p.expect_receipt(cmd, result, true);
        p.check(true);
    }
    a.disconnect(&mut state);
    b.disconnect(&mut state);
    room.stop(21);
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT (SELECT count(*) FROM orun_edits WHERE campaign=$1),
         (SELECT count(*) FROM orun_receipts WHERE campaign=$1),
         (SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='log'),
         (SELECT count(*) FROM orun_chunks WHERE campaign=$1 AND revision=1)",
        &[&profile.campaign],
    )?;
    let (edits, receipts, timber, chunks): (i64, i64, i64, i64) =
        (row.get(0), row.get(1), row.get(2), row.get(3));
    assert_eq!((edits, receipts, timber, chunks), (1, 2, 1, 2));
    println!(
        "orun crossing post-admission TCP campaign={} edits={edits} timber={timber} publish_us={}",
        profile.campaign,
        elapsed.as_micros()
    );
    if let Some(dir) = std::env::var_os("ORUN_CROSSING_DIR") {
        let path = std::path::PathBuf::from(dir).join(format!("{}.json", profile.campaign));
        let report = json!({
            "scope":"post-admission loopback TCP with test players",
            "build":format!("{:08x}", *common::util::GIT_HASH),
            "seed":orun::SEED,
            "terrain_version":orun::VERSION,
            "room_protocol":profile.protocol,
            "campaign":profile.campaign,
            "package":profile.package.iter().map(|b|format!("{b:02x}")).collect::<String>(),
            "events": &*wire.events.borrow(),
            "database":{"edits":edits,"receipts":receipts,"timber":timber,"chunks":chunks},
        });
        serde_json::to_writer_pretty(std::fs::File::create_new(&path)?, &report)?;
        println!("Orun report {}", path.display());
    }
    Ok(())
}

#[cfg(feature = "worldgen")]
pub(super) fn check_exchange(server: &mut crate::Server, owner: Uuid) -> Result<()> {
    use common::{
        comp::{
            Content, Group, Inventory, Item,
            agent::Agent,
            humanoid,
            invite::{Invite, InviteKind, InviteResponse, PendingInvites},
        },
        event::{
            InitiateInviteEvent, InviteResponseEvent, ProcessTradeActionEvent, RequestSiteInfoEvent,
        },
        trade::{TradeAction, TradePhase, TradeResult, Trades},
        uid::{IdMaps, Uid},
    };

    assert_eq!(server.world().profile(), world::WorldProfile::Orun);
    assert_eq!(server.index.time, 0.0, "unexpected economic history");
    assert!(
        server
            .index
            .sites
            .values()
            .any(|site| site.economy.is_some())
    );

    // Inject post-admission actors directly into the server event dispatcher.
    // Check the wire replies, including a client with an old review panel open.
    let mut wire = Wire::listen()?;
    let mut peer = wire.attach(server.state_mut(), owner, true)?;
    let actor = peer.entity;
    let other = server
        .state_mut()
        .ecs_mut()
        .create_entity()
        .with(Pos(orun::trunk() + Vec3::new(0.65, -3., -1.)))
        .with(Agent::from_body(&humanoid::Body::random().into()))
        .build();
    let [a, b] = [actor, other].map(|entity| {
        let ecs = server.state().ecs();
        let uid = ecs.write_resource::<IdMaps>().allocate(entity);
        ecs.write_storage::<Uid>().insert(entity, uid).unwrap();
        ecs.write_storage::<Inventory>()
            .insert(entity, Inventory::with_empty())
            .unwrap();
        uid
    });
    server
        .state()
        .ecs()
        .read_resource::<EventBus<RequestSiteInfoEvent>>()
        .emit_now(RequestSiteInfoEvent {
            entity: actor,
            id: 0,
        });
    server.handle_events();
    let msg = wait_for("market status", || {
        peer.other_streams[0].try_recv::<ServerGeneral>().unwrap()
    });
    assert!(matches!(msg, ServerGeneral::ChatMsg(chat)
        if chat.content() == &Content::Plain("Markets are unavailable in Orun.".into())));
    let mut refused = || {
        let msg = wait_for("trade reason", || {
            peer.other_streams[0].try_recv::<ServerGeneral>().unwrap()
        });
        assert!(matches!(msg, ServerGeneral::ChatMsg(chat)
            if chat.content() == &Content::Plain("Trading is unavailable in Orun.".into())));
        assert!(matches!(
            wait_for("trade closed", || peer
                .game
                .try_recv::<ServerGeneral>()
                .unwrap()),
            ServerGeneral::FinishedTrade(TradeResult::Declined)
        ));
    };
    server
        .state()
        .ecs()
        .read_resource::<EventBus<InitiateInviteEvent>>()
        .emit_now(InitiateInviteEvent(actor, b, InviteKind::Trade));
    server.handle_events();
    refused();
    {
        let ecs = server.state().ecs();
        assert!(
            ecs.read_storage::<Agent>()
                .get(other)
                .unwrap()
                .inbox
                .is_empty()
        );
        assert!(!ecs.read_storage::<Invite>().contains(other));
        assert!(!ecs.read_storage::<PendingInvites>().contains(actor));
        ecs.write_storage::<Invite>().insert(actor, Invite {
            inviter: other,
            kind: InviteKind::Trade,
        })?;
        ecs.write_storage::<PendingInvites>().insert(
            other,
            PendingInvites(vec![(
                actor,
                InviteKind::Trade,
                Instant::now() + Duration::from_secs(30),
            )]),
        )?;
        ecs.read_resource::<EventBus<InviteResponseEvent>>()
            .emit_now(InviteResponseEvent(actor, InviteResponse::Accept));
    }
    server.handle_events();
    refused();
    {
        let ecs = server.state().ecs();
        assert!(!ecs.read_storage::<Invite>().contains(actor));
        assert!(!ecs.read_storage::<PendingInvites>().contains(other));
        let mut trades = ecs.write_resource::<Trades>();
        assert!(trades.trades.is_empty());
        let mut inventories = ecs.write_storage::<Inventory>();
        let mut bag = inventories.get_mut(actor).unwrap();
        bag.push(Item::new_from_asset_expect(
            "common.items.armor.cloth_purple.foot",
        ))
        .unwrap();
        let slot = bag.slots_with_id().next().unwrap().0;
        let id = trades.begin_trade(a, b);
        let pending = trades.trades.get_mut(&id).unwrap();
        pending.offers[0].insert(slot, 1);
        pending.phase = TradePhase::Review;
        pending.accept_flags = [false, true];
        ecs.read_resource::<EventBus<ProcessTradeActionEvent>>()
            .emit_now(ProcessTradeActionEvent(
                actor,
                id,
                TradeAction::Accept(TradePhase::Review),
            ));
    }
    server.handle_events();
    refused();
    {
        let ecs = server.state().ecs();
        let trades = ecs.read_resource::<Trades>();
        assert!(trades.trades.is_empty() && trades.entity_trades.is_empty());
        let bags = ecs.read_storage::<Inventory>();
        assert_eq!(bags.get(actor).unwrap().populated_slots(), 1);
        assert_eq!(bags.get(other).unwrap().populated_slots(), 0);
    }
    // A player group invite uses the same inputs and must still work.
    let mut guest = wire.attach(server.state_mut(), Uuid::new_v4(), false)?;
    let uid = {
        let ecs = server.state().ecs();
        let uid = ecs.write_resource::<IdMaps>().allocate(guest.entity);
        ecs.write_storage::<Uid>().insert(guest.entity, uid)?;
        ecs.read_resource::<EventBus<InitiateInviteEvent>>()
            .emit_now(InitiateInviteEvent(actor, uid, InviteKind::Trade));
        uid
    };
    server.handle_events();
    refused();
    server
        .state()
        .ecs()
        .read_resource::<EventBus<InitiateInviteEvent>>()
        .emit_now(InitiateInviteEvent(actor, uid, InviteKind::Group));
    server.handle_events();
    assert!(matches!(
        wait_for("group invite", || guest
            .game
            .try_recv::<ServerGeneral>()
            .unwrap()),
        ServerGeneral::Invite {
            kind: InviteKind::Group,
            ..
        }
    ));
    server
        .state()
        .ecs()
        .read_resource::<EventBus<InviteResponseEvent>>()
        .emit_now(InviteResponseEvent(guest.entity, InviteResponse::Accept));
    server.handle_events();
    let groups = server.state().ecs().read_storage::<Group>();
    assert!(groups.contains(actor));
    assert_eq!(groups.get(actor), groups.get(guest.entity));
    Ok(())
}
