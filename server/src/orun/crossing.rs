//! Post-admission exercises. Native transports talk to the same room
//! worker through the game and terrain streams. There is no login endpoint
//! in this test.
mod crew;
mod routes;
mod tank;
mod wash;
mod step;
mod home;
mod joinery;
mod pottery;
mod production;
mod drawing;
mod refit;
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
use specs::{Builder, Entity, Join, WorldExt};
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
            _other_streams: streams,
            _remote: remote,
            _net: net,
            view: TerrainGrid::new(
                MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
                Arc::new(TerrainChunk::water(0)),
            )
            .unwrap(),
            checks: vec![],
            works: vec![],
            chart: Default::default(),
            board: None,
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
    _other_streams: Vec<Stream>,
    _remote: Participant,
    _net: Network,
    view: TerrainGrid,
    checks: Vec<Check>,
    works: Vec<common_net::msg::orun::work::Patch>,
    chart: common_net::msg::orun::voyage::Chart,
    board: Option<common_net::msg::orun::SailingBoard>,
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
        let positions = ecs.read_storage::<Pos>();
        let pos = positions.get(self.entity).unwrap().0;
        let keepers: Vec<_> = (&players, &positions).join().map(|(_, p)| p.0).collect();
        self.events
            .borrow_mut()
            .push(json!({"host":self.host,"input":cmd}));
        room.submit(
            self.entity,
            players.get(self.entity).unwrap(),
            ecs.read_storage::<Presence>().get(self.entity).and_then(|p| p.kind.character_id()),
            client,
            pos,
            true,
            false,
            keepers.iter().copied().any(orun::gallery::occupied),
            &keepers,
            &state.terrain(),
            cmd,
        );
    }

    fn next(&mut self) {
        let msg = wait_for("game stream", || self.game.try_recv::<ServerGeneral>().unwrap());
        self.receive(msg);
    }

    fn receive(&mut self, msg: ServerGeneral) {
        match msg {
            ServerGeneral::OrunChecks(checks) => {
                assert!(valid_plan(&checks));
                self.checks = checks;
                self.works.clear();
            },
            ServerGeneral::OrunWork(patch) => {
                assert!(patch.valid());
                self.works.retain(|p| (p.key, p.band) != (patch.key, patch.band));
                self.works.push(patch);
            },
            ServerGeneral::OrunDewReceipt(ack) => self.events.borrow_mut().push(json!({"dew_receipt":ack})),
            ServerGeneral::OrunDew(dew) => self.dew = Some(dew),
            ServerGeneral::OrunChart(chart, board) => { self.chart = chart; self.board = board; },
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
        // A reopened campaign can already have a wet stair or fresh tracks.
        state.apply_terrain_changes(|_, _| {});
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

fn work(pos: Vec3<i32>, tile: orun::work::Tile) -> Intent {
    Intent::Work(orun::work::Edit { pos, tile })
}

struct Trial {
    state: State,
    room: Room,
    a: Peer,
    b: Peer,
}

impl Trial {
    fn start(
        wire: &mut Wire,
        profile: &Profile,
        dsn: &str,
        host: Uuid,
        guest: Uuid,
    ) -> Result<Self> {
        let (state, room, a, b) = enter(wire, profile, dsn, host, guest)?;
        Ok(Self { state, room, a, b })
    }

    fn snapshot(&self) -> Snapshot { self.room.0.as_ref().unwrap().state }

    fn stand(&mut self, host: bool, p: Vec3<i32>) {
        let actor = if host { &self.a } else { &self.b };
        self.state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(actor.entity)
            .unwrap()
            .0 = orun::crew::centre(p);
    }

    fn sync(&mut self) {
        self.state.apply_terrain_changes(|_, _| {});
        self.room.publish(&self.state, 10);
        assert!(self.room.0.as_ref().unwrap().published);
        for peer in [&mut self.a, &mut self.b] {
            peer.synced(&self.room);
        }
        assert_eq!(self.a.snapshot, self.b.snapshot);
    }

    fn send(&self, host: bool, c: Command) {
        let actor = if host { &self.a } else { &self.b };
        actor.send(c);
        actor.submit(&self.state, &self.room);
    }

    fn ack(&mut self, host: bool, c: Command, expected: Outcome, replay: bool) {
        let actor = if host { &mut self.a } else { &mut self.b };
        while actor.receipts.is_empty() {
            actor.next();
        }
        let a = actor.receipts.remove(0);
        assert_eq!(
            (a.id, a.outcome, a.replay),
            (c.id, expected, replay),
            "{c:?}"
        );
    }

    fn submit(&mut self, host: bool, intent: Intent, expected: Outcome) -> Command {
        let c = Command {
            id: Uuid::new_v4(),
            expected: self.snapshot().revision,
            intent,
        };
        self.send(host, c);
        replies(&mut self.room, &self.state, 10, c.id);
        self.sync();
        self.ack(host, c, expected, false);
        c
    }

    fn stop(mut self) {
        self.room.stop(11);
        self.a.disconnect(&mut self.state);
        self.b.disconnect(&mut self.state);
    }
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
    let mut observations = vec![a.pump.unwrap()];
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
        state.apply_terrain_changes(|_, _| {});
        room.publish(&state, 9 + index as u64);
        for peer in [&mut a, &mut b] {
            peer.synced(&room);
            assert_eq!(peer.pump.unwrap().stage, stage);
        }
        assert_eq!(a.pump, b.pump);
        observations.push(a.pump.unwrap());
    }
    assert_eq!(a.pump.unwrap().notes, 1);
    if let Some(dir) = std::env::var_os("ORUN_NELL_DIR") {
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            std::path::Path::new(&dir).join("bowl.ron"),
            ron::to_string(&observations)?,
        )?;
    }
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
            step::check(peer, pulse);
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
        care: None,
        install: None,
        id: Uuid::new_v4(),
        individual: d.individual,
        epoch,
        sequence: d.sequence,
    };
    room.talk(a.entity, host, orun::plank_rim(), &state.terrain(), talk, &[]);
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
            &[],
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
        room.talk(a.entity, host, tap, &state.terrain(), request, &[]);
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
    // The visiting keeper can feed their family with the shared crop.
    // The host sees the same debit and pantry through the regular channel.
    use common_net::msg::orun::nursery::{Care, bench};
    let pick = Talk {
        care: Some(Care::Harvest),
        id: Uuid::new_v4(),
        sequence: b.dew.unwrap().sequence,
        ..talk
    };
    b.game.send(ClientGeneral::OrunDew(pick))?;
    let mut clients = state.ecs().write_storage::<Client>();
    let client = clients.get_mut(b.entity).unwrap();
    let ClientGeneral::OrunDew(received) = wait_for("pick food", || client.recv(2).unwrap())
    else { panic!("wrong nursery action") };
    drop(clients);
    room.talk(b.entity, guest, bench() - Vec3::unit_x(), &state.terrain(), received, &[]);
    wait_for("nursery harvest", || {
        room.drain(&state, 18);
        (room.0.as_ref()?.dew?.family?.pods == 4).then_some(())
    });
    state.apply_terrain_changes(|_, _| {});
    room.publish(&state, 18);
    assert!(room.0.as_ref().unwrap().published);
    for peer in [&mut a, &mut b] {
        peer.synced(&room);
        assert_eq!(peer.snapshot.unwrap().jug.watered, 1);
        assert_eq!(peer.dew.unwrap().family.unwrap().pods, 4);
    }
    assert_eq!(a.dew, b.dew);
    // Load the actual garden, then exercise the same sight lines and
    // inventory used by a visit to F and return to A.
    use common::orun::work::{Edit, Tile};
    let key = world::orun_nursery::garden_key();
    let mut chunk = district::generate(key, room.overlay()).unwrap();
    room.restore_plate(key, &mut chunk);
    state.insert_chunk(key, Arc::new(chunk));
    let soil = Command {
        id: Uuid::new_v4(),
        expected: a.snapshot.unwrap().revision,
        intent: Intent::Work(Edit {
            pos: orun::world(Vec2::new(124, 383)).with_z(orun::SEA + 23),
            tile: Tile::Cut,
        }),
    };
    state.ecs().write_storage::<Pos>().get_mut(a.entity).unwrap().0 =
        orun::feet(Vec3::new(122, 384, 24));
    a.send(soil);
    a.submit(&state, &room);
    replies(&mut room, &state, 19, soil.id);
    state.apply_terrain_changes(|_, _| {});
    room.publish(&state, 20);
    a.synced(&room);
    b.synced(&room);
    assert_eq!(a.snapshot.unwrap().fill, 1);
    let mist = b.dew.unwrap().family.unwrap().veilmist;
    for (tick, care, individual, pods) in [
        (21, Care::Shade, mist, 4),
        (22, Care::Bond, mist, 3),
        (23, Care::Pair([d.individual, mist]), d.individual, 1),
    ] {
        if care == Care::Bond {
            wait_for("night falls", || {
                room.advance_dew(Duration::from_millis(200), true);
                room.drain(&state, tick);
                room.0.as_ref()?.dew.filter(|d| d.sleeping)
            });
            // Dusk dries the herb rows. Allow the terrain and both peers
            // to observe that revision before attempting the bond.
            state.apply_terrain_changes(|_, _| {});
            room.publish(&state, tick);
            a.synced(&room);
            b.synced(&room);
        }
        let pos = care.target() - Vec3::unit_x();
        state.ecs().write_storage::<Pos>().get_mut(b.entity).unwrap().0 = pos;
        let request = Talk {
            care: Some(care), individual, id: Uuid::new_v4(),
            sequence: room.0.as_ref().unwrap().dew.unwrap().sequence,
            ..talk
        };
        b.game.send(ClientGeneral::OrunDew(request))?;
        let mut clients = state.ecs().write_storage::<Client>();
        let client = clients.get_mut(b.entity).unwrap();
        let ClientGeneral::OrunDew(received) = wait_for("care", || client.recv(2).unwrap())
        else { panic!("wrong garden action") };
        drop(clients);
        room.talk(b.entity, guest, pos, &state.terrain(), received, &[pos]);
        wait_for(care.event(), || {
            room.drain(&state, tick);
            let family = room.0.as_ref()?.dew?.family?;
            (family.shaded && family.pods == pods).then_some(())
        });
        state.apply_terrain_changes(|_, _| {});
        room.publish(&state, tick);
        a.synced(&room);
        b.synced(&room);
        assert_eq!(a.dew, b.dew);
        assert_eq!(b.dew.unwrap().family.unwrap().pods, pods);
        assert_eq!(a.snapshot.unwrap().fill, 0);
        for (p, block) in world::orun_nursery::blind() {
            assert_eq!(state.get_block(p), Some(block));
        }
    }
    let family = b.dew.unwrap().family.unwrap();
    assert_eq!(family.keeper, Some(guest));
    assert_eq!(family.egg.unwrap().parents, [d.individual, mist]);
    room.stop(24);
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
pub(super) fn check_group_invite(server: &mut crate::Server, owner: Uuid) -> Result<()> {
    use common::{
        comp::{
            Group,
            invite::{InviteKind, InviteResponse},
        },
        event::{InitiateInviteEvent, InviteResponseEvent},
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

    let mut wire = Wire::listen()?;
    let mut peer = wire.attach(server.state_mut(), owner, true)?;
    let actor = peer.entity;
    let ecs = server.state().ecs();
    let inviter = ecs.write_resource::<IdMaps>().allocate(actor);
    ecs.write_storage::<Uid>().insert(actor, inviter)?;
    let mut guest = wire.attach(server.state_mut(), Uuid::new_v4(), false)?;
    let uid = {
        let ecs = server.state().ecs();
        let uid = ecs.write_resource::<IdMaps>().allocate(guest.entity);
        ecs.write_storage::<Uid>().insert(guest.entity, uid)?;
        uid
    };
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
    drop(groups);
    check_raw_edits(server, &mut peer)
}

// Send both legacy inputs through the real in-game system. Even a keeper
// with build rights covering these cells must go through the room ledger.
#[cfg(feature = "worldgen")]
fn check_raw_edits(server: &mut crate::Server, peer: &mut Peer) -> Result<()> {
    use common::comp::CanBuild;
    use common_state::{AreasContainer, BlockChange, BuildArea};
    use specs::RunNow;
    let floor = orun::world(Vec2::new(124, 383)).with_z(orun::SEA + 23);
    let above = floor + Vec3::unit_z();
    let key = floor.xy().wpos_to_cpos();
    server.state_mut().insert_chunk(
        key,
        Arc::new(district::generate(key, Default::default()).unwrap()),
    );
    let ecs = server.state().ecs();
    let area = ecs.write_resource::<AreasContainer<BuildArea>>().insert(
        "orun-test".into(),
        vek::Aabb {
            min: floor - Vec3::one(),
            max: above + Vec3::one(),
        },
    )?;
    ecs.write_storage::<CanBuild>()
        .insert(peer.entity, CanBuild {
            enabled: true,
            build_areas: [area].into_iter().collect(),
        })?;
    assert!(
        ecs.read_resource::<TerrainGrid>()
            .get(floor)
            .unwrap()
            .is_solid()
    );
    peer.game.send(ClientGeneral::BreakBlock(floor))?;
    peer.game.send(ClientGeneral::PlaceBlock(
        above,
        orun::work::Tile::Deck.block(),
    ))?;
    // The exit acknowledgement fences the ordered game stream.
    peer.game.send(ClientGeneral::ExitInGame)?;
    let mut job = common_ecs::Job::<crate::sys::msg::in_game::Sys>::default();
    wait_for("raw build input", || {
        job.run_now(ecs);
        matches!(
            peer.game.try_recv::<ServerGeneral>().unwrap(),
            Some(ServerGeneral::ExitInGameSuccess)
        )
        .then_some(())
    });
    let pending = ecs.read_resource::<BlockChange>();
    assert!(pending.can_set_block(floor) && pending.can_set_block(above));
    Ok(())
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
fn free_work_across_native_chunks_reopens_and_salvages_once() -> Result<()> {
    use common::orun::work::{Edit, Tile::*};
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let profile = common_net::msg::orun_profile(format!("work-{}", Uuid::new_v4()));
    let mut wire = Wire::listen()?;
    let (mut state, mut room, mut a, mut b) = enter(&mut wire, &profile, &dsn, host, guest)?;
    let cell = |y, z| orun::world(Vec2::new(124, y)).with_z(orun::SEA + z);
    let command = |expected, intent| Command {
        id: Uuid::new_v4(),
        expected,
        intent,
    };
    let work = |rev, y, z, tile| {
        command(
            rev,
            Intent::Work(Edit {
                pos: cell(y, z),
                tile,
            }),
        )
    };
    let approach = |state: &State, player: &Peer| {
        state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(player.entity)
            .unwrap()
            .0 = orun::feet(Vec3::new(122, 384, 24));
    };
    let chalk = RefCell::new(Vec::new());
    let run = |room: &mut Room,
               state: &mut State,
               a: &mut Peer,
               b: &mut Peer,
               cmd: Command,
               result,
               replay: bool| {
        a.send(cmd);
        a.submit(state, room);
        replies(room, state, 8, cmd.id);
        let actual = room
            .0
            .as_ref()
            .unwrap()
            .acknowledgements
            .iter()
            .find(|(_, _, ack)| ack.id == cmd.id)
            .unwrap()
            .2;
        assert_eq!((actual.outcome, actual.replay), (result, replay), "{cmd:?}");
        if !replay
            && matches!(
                result,
                Outcome::Excavated | Outcome::Founded | Outcome::Decked
            )
        {
            room.publish(state, 8);
            assert!(
                !room.0.as_ref().unwrap().published,
                "edit visible before collision"
            );
        }
        state.apply_terrain_changes(|_, _| {});
        room.publish(state, 10);
        a.synced(room);
        b.synced(room);
        while a.receipts.is_empty() {
            a.next();
        }
        let receipt = a.receipts.remove(0);
        assert_eq!(
            (receipt.id, receipt.outcome, receipt.replay),
            (cmd.id, result, replay),
            "{cmd:?}"
        );
        if let Intent::Work(edit) = cmd.intent
            && !receipt.replay
            && matches!(
                receipt.outcome,
                Outcome::Excavated
                    | Outcome::Packed
                    | Outcome::Founded
                    | Outcome::Decked
                    | Outcome::Reclaimed
                    | Outcome::Bearing
            )
        {
            chalk.borrow_mut().push((edit, receipt.outcome));
        }
        assert_eq!(a.snapshot, b.snapshot);
        for peer in [a, b] {
            peer.refresh(state);
            assert!(
                peer.works
                    .iter()
                    .all(|p| p.matches(peer.view.get_key_real(p.key).unwrap()))
            );
        }
    };
    run(
        &mut room,
        &mut state,
        &mut a,
        &mut b,
        command(0, Intent::FellOrchardTree),
        Outcome::Felled,
        false,
    );
    approach(&state, &a);
    let first = work(1, 383, 23, Cut);
    b.send(first);
    b.submit(&state, &room);
    replies(&mut room, &state, 8, first.id);
    room.publish(&state, 8);
    while b.receipts.is_empty() {
        b.next();
    }
    assert_eq!(b.receipts.remove(0).outcome, Outcome::HostOnly);
    let old_pos = state.ecs().read_storage::<Pos>().get(b.entity).unwrap().0;
    state.ecs().write_storage::<Pos>().get_mut(b.entity).unwrap().0 =
        orun::feet(Vec3::new(124, 383, 24));
    run(&mut room, &mut state, &mut a, &mut b, work(1, 383, 23, Cut),
        Outcome::WorkOccupied, false);
    state.ecs().write_storage::<Pos>().get_mut(b.entity).unwrap().0 = old_pos;
    let deck = work(6, 385, 25, Deck);
    for (cmd, result, replay) in [
        (work(1, 385, 24, Footing), Outcome::NeedFill, false),
        (first, Outcome::Excavated, false),
        (first, Outcome::Excavated, true),
        (Command { id: first.id, ..work(1, 384, 23, Cut) }, Outcome::IdConflict, false),
        (work(1, 384, 23, Cut), Outcome::Stale, false),
        (work(2, 382, 24, Fill), Outcome::Packed, false),
        (work(3, 382, 24, Cut), Outcome::Reclaimed, false),
        (work(4, 384, 23, Cut), Outcome::Excavated, false),
        (work(5, 385, 24, Footing), Outcome::Founded, false),
        (deck, Outcome::Decked, false),
        (work(7, 385, 24, Cut), Outcome::Bearing, false),
    ] {
        run(&mut room, &mut state, &mut a, &mut b, cmd, result, replay);
    }
    let built = a.snapshot.unwrap();
    assert_eq!((built.revision, built.fill, built.logs), (7, 0, 0));
    room.stop(11);
    a.disconnect(&mut state);
    b.disconnect(&mut state);
    drop(state);
    let (mut state, mut room, mut a, mut b) = enter(&mut wire, &profile, &dsn, host, guest)?;
    for peer in [&a, &b] {
        assert_eq!(peer.snapshot.unwrap().revision, 7);
        assert!(
            seam()
                .iter()
                .all(|key| peer.works.iter().any(|p| p.key == *key))
        );
        for (p, t) in [
            (cell(383, 23), Cut),
            (cell(384, 23), Cut),
            (cell(382, 24), Cut),
            (cell(385, 24), Footing),
            (cell(385, 25), Deck),
        ] {
            assert_eq!(peer.view.get(p).ok(), Some(&t.block()));
        }
    }
    // A journal can retry from spawn after reopening.
    run(
        &mut room,
        &mut state,
        &mut a,
        &mut b,
        deck,
        Outcome::Decked,
        true,
    );
    approach(&state, &a);
    let remove = work(7, 385, 25, Cut);
    for (cmd, replay) in [
        (remove, false),
        (remove, true),
        (work(8, 385, 24, Cut), false),
    ] {
        run(
            &mut room,
            &mut state,
            &mut a,
            &mut b,
            cmd,
            Outcome::Reclaimed,
            replay,
        );
    }
    let end = a.snapshot.unwrap();
    assert_eq!((end.revision, end.fill, end.logs), (9, 2, 1));
    room.stop(12);
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT count(*), SUM(fill_delta), SUM(log_delta)
        FROM orun_work WHERE campaign=$1",
        &[&profile.campaign],
    )?;
    let totals: (i64, i64, i64) = (row.get(0), row.get(1), row.get(2));
    assert_eq!(totals, (8, 2, 0));
    if let Some(dir) = std::env::var_os("ORUN_CROSSING_DIR") {
        let path = std::path::PathBuf::from(dir).join(format!("{}.json", profile.campaign));
        let report = json!({
            "scope":"post-admission loopback TCP with test players",
            "campaign":profile.campaign,
            "room_protocol":profile.protocol,
            "terrain_version":orun::VERSION,
            "chunks":seam(),
            "before_restart":built,
            "after_salvage":end,
            "database":{"edits":totals.0,"soil_delta":totals.1,"timber_delta":totals.2},
            "events": &*wire.events.borrow(),
        });
        serde_json::to_writer_pretty(std::fs::File::create_new(&path)?, &report)?;
        std::fs::write(
            path.with_file_name("chalk.ron"),
            ron::to_string(&*chalk.borrow())?,
        )?;
        println!("Orun work report {}", path.display());
    }
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn workshop_batches_reopen_without_duplication_and_support_a_roof() -> Result<()> {
    use common::orun::work::Tile::*;
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(dsn.parse::<postgres::Config>()?.get_dbname()
        .is_some_and(|s| s.starts_with("wildbound_test")));
    let (host, guest) = (Uuid::new_v4(), Uuid::new_v4());
    let profile = common_net::msg::orun_profile(format!("press-{host}"));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, host, guest);
    let mut t = start(&mut wire)?;
    let cell = |x, y| orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let base = cell(124, 385);
    let station = base + up;
    let bill = |t: &Trial| {
        let s = t.snapshot();
        (s.fill, s.bricks.unwrap_or_default(), s.shingles.unwrap_or_default())
    };
    assert_eq!(Press.next(&t.snapshot()), Coppice);
    for x in [124, 123] {
        for y in [382, 383, 384] {
            t.stand(true, cell(122, y));
            t.submit(true, work(cell(x, y) - up, Cut), Outcome::Excavated);
        }
    }
    t.stand(true, cell(122, 385));
    t.submit(true, work(base, Footing), Outcome::Founded);
    t.submit(true, work(station, Pier), Outcome::NeedBrick);
    t.submit(true, work(station, Press), Outcome::Built);
    t.submit(false, work(station, Press), Outcome::HostOnly);
    assert_eq!(bill(&t), (2, 0, 0));
    let batch = t.submit(true, work(station, Press), Outcome::Pressed);
    t.submit(true, work(station, Press), Outcome::NeedFill);
    assert_eq!(bill(&t), (0, 4, 0));
    assert_eq!(Press.next(&t.snapshot()), Pier);
    assert_eq!(Splitter.next(&t.snapshot()), Coppice);
    t.stop();
    let mut t = start(&mut wire)?;
    t.stand(true, cell(122, 385));
    t.send(true, batch);
    replies(&mut t.room, &t.state, 10, batch.id);
    t.sync();
    t.ack(true, batch, Outcome::Pressed, true);
    assert_eq!(bill(&t), (0, 4, 0));
    t.submit(true, work(station, Cut), Outcome::Reclaimed);
    t.submit(true, work(station, Splitter), Outcome::Built);
    t.submit(true, work(station, Splitter), Outcome::SplitTiles);
    t.submit(true, work(station, Cut), Outcome::Reclaimed);
    assert_eq!(bill(&t), (2, 3, 3));
    t.submit(true, work(station, Pier), Outcome::Built);
    let other = cell(124, 387);
    let mid = cell(124, 386) + up;
    t.stand(true, cell(122, 386));
    t.submit(true, work(mid, Lintel), Outcome::NeedSpan);
    t.submit(true, work(other, Footing), Outcome::Founded);
    t.submit(true, work(other + up, Pier), Outcome::Built);
    t.submit(true, work(mid, Lintel), Outcome::Built);
    t.submit(true, work(mid + up, Roof), Outcome::Built);
    t.submit(true, work(mid, Cut), Outcome::Bearing);
    t.submit(true, work(station, Cut), Outcome::Bearing);
    assert_eq!(bill(&t), (0, 0, 2));
    t.stop();
    let mut t = start(&mut wire)?;
    assert_eq!(bill(&t), (0, 0, 2));
    assert_eq!(t.snapshot().bricks, Some(0));
    assert_eq!(Press.next(&t.snapshot()), Pier);
    assert_eq!(Splitter.next(&t.snapshot()), Roof);
    t.stand(true, cell(122, 386));
    t.submit(true, work(mid + up, Cut), Outcome::Reclaimed);
    t.submit(true, work(mid, Cut), Outcome::Reclaimed);
    t.submit(true, work(station, Cut), Outcome::Reclaimed);
    assert_eq!(bill(&t), (0, 2, 3));
    t.stop();
    Ok(())
}
