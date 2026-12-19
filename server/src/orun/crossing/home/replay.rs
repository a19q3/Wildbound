//! Compare three independent copies of the same official save. Keep the
//! original ids, parent locks, construction unit and private incubation seed.
use super::*;
use crate::orun::{
    Job,
    crew::footprint,
    worker::{LEASE, Sample},
};
use common::orun::{
    crew::{Order, Pause},
    work::Tile,
};
use common_net::msg::orun::{
    dew::{Action, Dew, Talk},
    nursery::Care,
};
use std::sync::mpsc;

fn point(x: i32, y: i32, z: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + z) }
fn source() -> Vec3<i32> { point(257, 293, 35) }
fn bank() -> Vec3<i32> { point(263, 293, 35) }

struct CopyOfHome {
    f: Home,
    observer: Uuid,
    schema: String,
}
impl Drop for CopyOfHome {
    fn drop(&mut self) {
        // Only our randomly named, private test schema.
        let _ = self
            .f
            .db
            .batch_execute(&format!("DROP SCHEMA {} CASCADE", self.schema));
    }
}
impl CopyOfHome {
    fn fork(seed: &Home, observer: Uuid) -> Result<Self> {
        let schema = format!("replay_{}", Uuid::new_v4().simple());
        let mut dsn = seed.dsn.clone();
        if dsn.starts_with("postgresql://") || dsn.starts_with("postgres://") {
            dsn.push(if dsn.contains('?') { '&' } else { '?' });
            dsn.push_str(&format!("options=-csearch_path%3D{schema}"));
        } else {
            dsn.push_str(&format!(" options=-csearch_path={schema}"));
        }
        let mut db = Pg::connect(&dsn, NoTls)?;
        let mut tx = db.transaction()?;
        tx.batch_execute(&format!("CREATE SCHEMA {schema}"))?;
        assert_eq!(
            tx.query_one("SELECT current_schema()::text", &[])?
                .get::<_, &str>(0),
            schema
        );
        tx.batch_execute(include_str!("../../../../../signin/schema.sql"))?;
        tx.batch_execute(include_str!("../../schema.sql"))?;
        let id = &seed.profile.campaign;
        tx.execute(
            "INSERT INTO wb_player SELECT * FROM public.wb_player WHERE id IN
           (SELECT administrator FROM public.wb_home WHERE campaign=$1 UNION
            SELECT player FROM public.wb_member WHERE campaign=$1)",
            &[id],
        )?;
        for table in [
            "wb_home",
            "wb_member",
            "orun_rooms",
            "orun_publication",
            "orun_edits",
            "orun_stock",
            "orun_chunks",
            "orun_receipts",
            "orun_water",
            "orun_plank",
            "orun_jug",
            "orun_work",
            "orun_braces",
            "orun_incubations",
            "orun_nursery_parents",
            "wb_origin",
            "wb_assignment",
        ] {
            let field = match table {
                "wb_origin" => "issuer",
                "wb_assignment" => "world",
                _ => "campaign",
            };
            let count = tx.execute(
                &format!(
                    "INSERT INTO {table} SELECT \
                     (jsonb_populate_record(NULL::{table},to_jsonb(r))).*
                FROM public.{table} r WHERE {field}=$1"
                ),
                &[id],
            )?;
            assert!(count > 0, "empty {table}");
        }
        // Preserve the seed window as well as its saved room. The cutoff
        // is a generated column calculated from the original suspension.
        tx.execute("INSERT INTO orun_absences(campaign,absence,start_ms,suspended_ms,cursor_ms,returned)
           SELECT campaign,absence,start_ms,suspended_ms,cursor_ms,returned FROM public.orun_absences
           WHERE campaign=$1", &[id])?;
        tx.execute("INSERT INTO orun_absence_events SELECT * FROM public.orun_absence_events
           WHERE campaign=$1", &[id])?;
        tx.commit()?;
        Ok(Self {
            schema,
            observer,
            f: Home {
                db,
                dsn,
                admin: seed.admin,
                resident: seed.resident,
                guest: seed.guest,
                profile: seed.profile.clone(),
            },
        })
    }
}

fn stage() -> Result<(Home, Uuid, i64)> {
    let mut f = Home::new()?;
    let observer = Uuid::new_v4();
    f.db.execute(
        "INSERT INTO wb_player(id,network,account_lock) VALUES \
         ($1::text::uuid,'testnet',uuid_send($1::text::uuid))",
        &[&observer.to_string()],
    )?;
    f.db.execute(
        "INSERT INTO wb_member VALUES($1,$2::text::uuid,3,'resident')",
        &[&f.profile.campaign, &observer.to_string()],
    )?;
    let (mut db, mut s, mut d) = stable::founder(&mut f)?;
    let day = d.individual;
    let mist = d.family.unwrap().veilmist;
    (s, d) = stable::issue(&mut db, s, d, f.guest, day, Some(Care::Harvest))?;
    (s, _) = stable::issue(&mut db, s, d, f.guest, mist, Some(Care::Shade))?;
    (s, d) = db.dew_tick(s, 0.1, true, None)?.unwrap();
    (s, d) = stable::issue(&mut db, s, d, f.guest, mist, Some(Care::Bond))?;
    (s, d) = stable::issue(&mut db, s, d, f.guest, day, Some(Care::Pair([day, mist])))?;
    let finish = d.family.unwrap().egg.unwrap().finish_ms;
    for intent in [
        work(point(124, 384, 23), Tile::Cut),
        work(point(125, 384, 23), Tile::Cut),
        Intent::SetSluice { diverted: true },
        Intent::Crew {
            epoch: s.epoch,
            order: Order::Pitch(source()),
        },
        Intent::Crew {
            epoch: s.epoch,
            order: Order::Brace(bank()),
        },
    ] {
        let (after, receipt) = db.execute(
            f.admin,
            s.epoch,
            Command {
                id: Uuid::new_v4(),
                expected: s.revision,
                intent,
            },
            None,
        )?;
        assert!(
            matches!(
                receipt.outcome,
                Outcome::Ordered | Outcome::Opened | Outcome::Excavated
            ),
            "{receipt:?}"
        );
        s = after;
    }
    assert_eq!(s.fill, 0);
    db.close(2)?;
    Ok((f, observer, finish))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Mode {
    Full,
    Mixed,
    Unloaded,
}
const MODES: [Mode; 3] = [Mode::Full, Mode::Mixed, Mode::Unloaded];

struct Run {
    t: Trial,
    others: [Peer; 2],
    mode: Mode,
    sample: mpsc::SyncSender<Sample>,
    received: mpsc::Receiver<Sample>,
}

impl Run {
    fn start(wire: &mut Wire, copy: &mut CopyOfHome, mode: Mode, resume: bool) -> Result<Self> {
        let f = &mut copy.f;
        let instance = f.reserve()?;
        let mut state = State::server(
            State::pools(GameMode::Server),
            MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
            Arc::new(TerrainChunk::water(0)),
            |_| {},
        );
        state.ecs_mut().register::<Client>();
        state.ecs_mut().register::<Presence>();
        crate::events::register_event_busses(state.ecs_mut());
        let mut room = Room::hosted(f.profile.clone(), instance, f.dsn.clone()).unwrap();
        regenerate(&mut state, &room);
        let a = wire.join(&mut state, &room, f.admin, true)?;
        sync(&mut room, &state, "active");
        let b = wire.join(&mut state, &room, f.guest, false)?;
        let others = [
            wire.join(&mut state, &room, f.resident, false)?,
            wire.join(&mut state, &room, copy.observer, false)?,
        ];
        sync(&mut room, &state, "active");
        room.0.as_mut().unwrap().scripted_pulse = true;
        let mut t = Trial { state, room, a, b };
        t.load(orun::gallery::key());
        t.load(district::water::native(orun::BOARD).xy().wpos_to_cpos());
        if mode != Mode::Unloaded || !resume {
            let yard = t.snapshot().yard.unwrap();
            for k in footprint(yard, yard.job.unwrap()) {
                t.load(k);
            }
        }
        let (sample, received) = mpsc::sync_channel(1);
        let mut run = Self {
            t,
            others,
            mode,
            sample,
            received,
        };
        run.place(0);
        run.t.room.publish(&run.t.state, 0);
        run.inspect()?;
        Ok(run)
    }

    fn inspect(&mut self) -> Result<Sample> {
        self.t
            .room
            .0
            .as_ref()
            .unwrap()
            .jobs
            .send(Job::Inspect(self.sample.clone()))
            .unwrap();
        let stats = self.received.recv_timeout(LEASE)?;
        self.t.room.drain(&self.t.state, stats.0);
        Ok(stats)
    }

    fn place(&mut self, tick: u64) {
        // Four fixed position traces. Different keepers approach the beds
        // on opposite sides of the trip. The other three cannot hide one.
        let mut poses = [4, 5, 4, 5].map(|i| orun::feet(orun::SITES[i].1));
        poses[2].x += 2.;
        poses[3].x += 2.;
        let beds = orun::jug::bed();
        match tick % 3600 {
            0..=149 => {
                poses = [beds + Vec3::unit_x() * 5.; 4];
                if tick < 33 {
                    poses[2] = source().as_() + Vec3::new(0., -3., 0.);
                }
            },
            150..=359 => poses[2] = beds + Vec3::unit_y() * 52.,
            360..=599 => poses[3] = beds - Vec3::unit_y() * 118.,
            2300..=2549 => poses[1] = orun::jug::pool(),
            3100..=3599 => poses = [beds + Vec3::unit_x() * 5.; 4],
            _ => {},
        }
        let mut positions = self.t.state.ecs().write_storage::<Pos>();
        for (p, pos) in [&self.t.a, &self.t.b, &self.others[0], &self.others[1]]
            .into_iter()
            .zip(poses)
        {
            positions.get_mut(p.entity).unwrap().0 = pos;
        }
    }

    fn tick(&mut self, tick: u64, night: bool) -> Result<Sample> {
        self.place(tick);
        let r = self.t.room.0.as_mut().unwrap();
        if tick % 30 == 0 {
            r.pulse += Duration::from_secs(1);
            r.jobs
                .send(Job::Heartbeat {
                    caravan: None,
                    weather: None,
                    feet: Default::default(),
                    crew: r.present.clone(),
                    connection: r.connection,
                    present: r.present.clone(),
                    tick: tick as i64,
                    sent: r.pulse,
                })
                .unwrap();
        }
        let dt = Duration::from_nanos(33_333_334);
        if self.mode == Mode::Full {
            self.t.room.advance_dew(dt, night);
        } else {
            let ecs = self.t.state.ecs();
            let clients = ecs.read_storage::<Client>();
            let presences = ecs.read_storage::<Presence>();
            let positions = ecs.read_storage::<Pos>();
            let players = ecs.read_storage::<Player>();
            let nearest = r.dew.and_then(|dew| {
                (&clients, &presences, &positions, &players)
                    .join()
                    .filter(|(_, _, _, p)| p.uuid() == r.host || r.guests.contains(p.uuid()))
                    .map(|(_, _, pos, _)| {
                        let distance = pos.0.distance(dew.pos);
                        dew.family
                            .and_then(|f| f.child)
                            .map_or(distance, |child| distance.min(pos.0.distance(child.pos)))
                    })
                    .min_by(f32::total_cmp)
            });
            self.t.room.advance_carriers(dt, night, nearest);
        }
        self.t.room.publish(&self.t.state, tick);
        let sample = self.inspect()?;
        self.t.state.apply_terrain_changes(|_, _| {});
        self.t.room.publish(&self.t.state, tick);
        assert!(self.t.room.0.as_ref().unwrap().live());
        Ok(sample)
    }

    fn gate(&mut self, open: bool, id: Uuid) -> Result<()> {
        self.t
            .stand(true, district::water::native(orun::SITES[3].1));
        let cmd = Command {
            id,
            expected: self.t.snapshot().revision,
            intent: Intent::SetSluice { diverted: open },
        };
        self.t.send(true, cmd);
        replies(&mut self.t.room, &self.t.state, 10, id);
        self.t.sync();
        self.t.ack(
            true,
            cmd,
            if open {
                Outcome::Opened
            } else {
                Outcome::Closed
            },
            false,
        );
        self.inspect()?;
        assert_eq!(self.t.snapshot().diverted, open);
        Ok(())
    }

    fn finish(mut self, tick: u64) {
        for p in [&mut self.t.a, &mut self.t.b]
            .into_iter()
            .chain(&mut self.others)
        {
            p.synced(&self.t.room);
        }
        self.t.room.stop(tick);
        for p in self.others {
            p.disconnect(&mut self.t.state);
        }
        self.t.a.disconnect(&mut self.t.state);
        self.t.b.disconnect(&mut self.t.state);
    }
}

// Store only observable changes. Reduced pose sampling is permitted, a
// different completion tick or a second spend is not.
#[derive(Default)]
struct Report {
    bands: [usize; 4],
    elapsed: Vec<u64>,
    changes: Vec<(u64, Snapshot, u64)>,
    transfers: Vec<(u64, usize, u64)>,
    resolved: u64,
    authority: u64,
}
impl Report {
    fn tick(&mut self, r: &mut Run, tick: u64) -> Result<()> {
        let started = Instant::now();
        let (clock, resolved, band, authority, events) = r.tick(tick, true)?;
        let ns = started.elapsed().as_nanos() as u64;
        assert_eq!(clock, tick, "skipped or duplicated tick");
        self.elapsed.push(ns);
        self.bands[band] += 1;
        self.resolved += u64::from(clock == resolved);
        if authority != self.authority {
            self.transfers.push((tick, band, ns));
            self.authority = authority;
        }
        let s = r.t.snapshot();
        if self
            .changes
            .last()
            .is_none_or(|(_, prev, n)| *prev != s || *n != events)
        {
            self.changes.push((tick, s, events));
        }
        Ok(())
    }

    fn summary(&self) -> Value {
        let mut ns = self.elapsed.clone();
        ns.sort_unstable();
        let n = ns.len();
        json!({"ticks":n,"resolved":self.resolved,"bands":self.bands,"transfers":self.transfers,
            "mean_ns":ns.iter().sum::<u64>()/n as u64,"p50_ns":ns[n/2],"p95_ns":ns[n*95/100],
            "p99_ns":ns[n*99/100],"max_ns":ns[n-1]})
    }
}

fn audit(f: &mut Home) -> Result<Value> {
    let id = &f.profile.campaign;
    let mut items = serde_json::Map::new();
    for (name, query) in [
        (
            "events",
            "SELECT revision,actor,resource,command_id,epoch FROM orun_edits WHERE campaign=$1 \
             ORDER BY revision",
        ),
        (
            "stock",
            "SELECT item,quantity FROM orun_stock WHERE campaign=$1 ORDER BY item",
        ),
        (
            "work",
            "SELECT * FROM orun_work WHERE campaign=$1 ORDER BY revision",
        ),
        (
            "reservations",
            "SELECT * FROM orun_braces WHERE campaign=$1 ORDER BY ordered",
        ),
        (
            "assignments",
            "SELECT * FROM wb_assignment WHERE world=$1 OR purpose='hatched' ORDER BY asset",
        ),
        (
            "nursery",
            "SELECT * FROM orun_births WHERE campaign=$1 ORDER BY revision",
        ),
        (
            "locks",
            "SELECT * FROM orun_nursery_parents WHERE campaign=$1 ORDER BY individual",
        ),
        ("water", "SELECT * FROM orun_jug WHERE campaign=$1"),
        ("flow", "SELECT * FROM orun_water WHERE campaign=$1"),
    ] {
        let sql = format!("SELECT COALESCE(json_agg(r),'[]')::text FROM ({query}) r");
        let row = f.db.query_one(&sql, &[id])?;
        items.insert(name.to_owned(), serde_json::from_str(row.get(0))?);
    }
    Ok(Value::Object(items))
}

impl Run {
    fn teach(&mut self, actor: Uuid, id: Uuid) -> Result<()> {
        let pos = common_net::msg::orun::nursery::bench() - Vec3::unit_x();
        self.t
            .load(pos.xy().map(|v| v.floor() as i32).wpos_to_cpos());
        let dew = self.dew();
        let birth = dew.family.unwrap().child.unwrap().birth;
        assert_eq!(birth.owner, actor);
        let t = &mut self.t;
        let request = Talk {
            id,
            individual: birth.id,
            sequence: dew.sequence,
            epoch: t.snapshot().epoch,
            care: Some(Care::Teach),
            install: None,
        };
        t.state
            .ecs()
            .write_storage::<Pos>()
            .get_mut(t.b.entity)
            .unwrap()
            .0 = pos;
        t.b.game.send(ClientGeneral::OrunDew(request))?;
        let mut clients = t.state.ecs().write_storage::<Client>();
        let client = clients.get_mut(t.b.entity).unwrap();
        let ClientGeneral::OrunDew(received) =
            wait_for("night assignment", || client.recv(2).unwrap())
        else {
            panic!("wrong message")
        };
        drop(clients);
        t.room
            .talk(t.b.entity, actor, pos, &t.state.terrain(), received, &[]);
        self.inspect()?;
        self.t.sync();
        assert!(self.dew().family.unwrap().child.unwrap().assigned);
        Ok(())
    }

    fn dew(&self) -> Dew { self.t.room.0.as_ref().unwrap().dew.unwrap() }
}

#[test]
#[ignore = "needs disposable ORUN_TEST_DATABASE and the 90 second incubation"]
fn four_keepers_identical_replay() -> Result<()> {
    let (mut seed, observer, finish) = stage()?;
    let mut wire = Wire::listen()?;
    let mut copies = MODES
        .iter()
        .map(|_| CopyOfHome::fork(&seed, observer))
        .collect::<Result<Vec<_>>>()?;
    let [close, open, teach] = [(); 3].map(|_| Uuid::new_v4());
    let mut reports = MODES.map(|_| Report::default());
    let mut paused = Vec::new();
    for (i, c) in copies.iter_mut().enumerate() {
        let mut run = Run::start(&mut wire, c, MODES[i], false)?;
        let report = &mut reports[i];
        for t in 1..=32 {
            report.tick(&mut run, t)?;
        }
        if run.mode == Mode::Unloaded {
            let yard = run.t.snapshot().yard.unwrap();
            let job = yard.job.unwrap();
            assert!(job.carrying);
            for k in footprint(yard, job) {
                assert!(run.t.state.remove_chunk(k));
            }
        }
        for t in 33..=44 {
            report.tick(&mut run, t)?;
        }
        let y = run.t.snapshot().yard.unwrap();
        assert!(y.job.unwrap().carrying);
        assert_eq!(y.feet, point(260, 293, 34));
        run.gate(false, close)?;
        for t in 45..=120 {
            report.tick(&mut run, t)?;
        }
        let waiting = run.t.snapshot().yard.unwrap();
        assert_eq!(y.feet, waiting.feet);
        assert_eq!(waiting.job.unwrap().pause, Some(Pause::Obstacle));
        assert_eq!(waiting.job.unwrap().id, y.job.unwrap().id);
        assert!(waiting.job.unwrap().carrying);
        run.finish(120);
        let data = audit(&mut c.f)?;
        assert_eq!(data["locks"].as_array().unwrap().len(), 2);
        assert!(data["reservations"][0]["settled"].is_null());
        paused.push((waiting, data));
    }
    assert_eq!(paused[0], paused[1]);
    assert_eq!(paused[0], paused[2]);
    let delay: i64 = seed
        .db
        .query_one(
            "SELECT $1::bigint-floor(extract(epoch FROM clock_timestamp())*1000)::bigint",
            &[&finish],
        )?
        .get(0);
    println!(
        "all deliveries blocked at tick 44, two parents locked, waiting {delay} ms for the real \
         hatch"
    );
    std::thread::sleep(Duration::from_millis(delay.max(0) as u64 + 10));
    let mut results = Vec::new();
    for (i, c) in copies.iter_mut().enumerate() {
        let mut run = Run::start(&mut wire, c, MODES[i], true)?;
        let report = &mut reports[i];
        assert_eq!(run.t.snapshot().yard, Some(paused[i].0));
        for tick in 121..=180 {
            report.tick(&mut run, tick)?;
        }
        let j = run.t.snapshot().yard.unwrap().job.unwrap();
        assert_eq!(j.id, paused[i].0.job.unwrap().id);
        assert!(j.carrying && j.pause == Some(Pause::Obstacle));
        run.teach(c.f.guest, teach)?;
        run.gate(true, open)?;
        for tick in 181..=6900 {
            report.tick(&mut run, tick)?;
        }
        let s = run.t.snapshot();
        assert!(s.yard.unwrap().job.is_none());
        assert_eq!(s.fill, 0);
        let d = run.dew();
        let child = d.family.unwrap().child.unwrap();
        assert!(child.assigned && child.taught);
        assert_eq!(
            (child.deliveries, child.pouch, child.action),
            (1, 0, Action::Home)
        );
        let key = bank().xy().wpos_to_cpos();
        if run.mode == Mode::Unloaded {
            assert!(!run.t.state.terrain().contains_key_real(key));
            run.t.load(key);
        }
        assert_eq!(run.t.state.get_block(bank()), Some(Tile::Footing.block()));
        run.finish(6900);
        let data = audit(&mut c.f)?;
        assert_eq!(data["nursery"].as_array().unwrap().len(), 1);
        assert_eq!(data["locks"], json!([]));
        assert_eq!(data["reservations"].as_array().unwrap().len(), 1);
        assert_eq!(data["reservations"][0]["installed"], true);
        let events = data["events"].as_array().unwrap();
        for resource in ["orun.002.install", "orun.001.birth", "orun.001.feed"] {
            assert_eq!(
                events.iter().filter(|e| e["resource"] == resource).count(),
                1
            );
        }
        let mut cursor = 0;
        for e in events {
            if let Some(id) = e["command_id"]
                .as_str()
                .and_then(|s| s.strip_prefix("carrier:"))
            {
                assert_eq!(id, cursor.to_string());
                cursor += 1;
            }
        }
        assert_eq!(report.changes.last().unwrap().2, cursor);
        let pours: Vec<_> = events
            .iter()
            .filter(|e| e["resource"] == "orun.001.pour")
            .collect();
        assert_eq!(pours.len(), 2);
        assert_eq!(pours[1]["actor"], c.f.guest.to_string());
        results.push((data, child.birth));
        println!("{:?} {}", MODES[i], report.summary());
    }
    assert_eq!(reports[0].bands, [6900, 0, 0, 0]);
    for i in 1..reports.len() {
        assert_eq!(results[0], results[i]);
        assert_eq!(reports[0].changes, reports[i].changes);
        assert!(reports[i].bands.iter().all(|n| *n > 0));
        assert!(reports[i].resolved < reports[0].resolved);
    }
    let evidence = json!({"full":reports[0].summary(),"mixed":reports[1].summary(),
        "unloaded":reports[2].summary(),"paused":paused[0],"changes":reports[0].changes,
        "ledger":results[0].0,"all_equal":true});
    if let Some(dir) = std::env::var_os("ORUN_REPLAY_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("comparison.json"),
            serde_json::to_vec_pretty(&evidence)?,
        )?;
    }
    Ok(())
}
