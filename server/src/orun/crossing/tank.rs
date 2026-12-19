//! Both peers observe the same working tank. Only the operators' positions
//! are scripted. Water, soil, timber and all terrain edits use room commands.
use super::*;
use crate::orun::worker::Job;
use Outcome::*;
use common::orun::{
    tank::{Op, Plan, Tank},
    work::Tile,
};

fn cell(x: i32, y: i32, z: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + z) }

impl Trial {
    pub(super) fn tank_op(&mut self, op: Op, expected: Outcome) -> Command {
        self.submit(
            true,
            Intent::Tank {
                epoch: self.snapshot().epoch,
                op,
            },
            expected,
        )
    }

    pub(super) fn tank_retry(&mut self, cmd: Command, expected: Outcome) {
        let before = self.snapshot();
        self.send(true, cmd);
        replies(&mut self.room, &self.state, 10, cmd.id);
        self.sync();
        self.ack(true, cmd, expected, true);
        assert_eq!(self.snapshot(), before);
    }

    pub(super) fn inspect_tank(&mut self) -> Tank {
        let s = self.snapshot();
        let t = s.tank.unwrap();
        assert!(t.valid());
        for peer in [&mut self.a, &mut self.b] {
            assert_eq!(peer.snapshot, Some(s));
            peer.refresh(&self.state);
            for (p, b) in t.blocks() {
                assert_eq!(self.state.get_block(p), Some(b));
                assert_eq!(peer.view.get(p).ok(), Some(&b));
            }
        }
        t
    }

    pub(super) fn material(&mut self, loads: usize) {
        self.submit(true, Intent::FellOrchardTree, Felled);
        self.gather_soil(loads);
        assert_eq!(self.snapshot().logs, 1);
    }

    pub(super) fn gather_soil(&mut self, loads: usize) {
        let top = |t: &Trial, x, y| {
            (14..=32)
                .rev()
                .map(|z| cell(x, y, z))
                .find(|&p| {
                    t.state
                        .get_block(p - Vec3::unit_z())
                        .is_some_and(|b| b.kind().is_filled())
                })
                .unwrap()
        };
        for (x, y) in (0..4).flat_map(|i| (362..=382).map(move |y| (118 + 2 * i, y))) {
            if self.snapshot().fill == loads as i64 {
                break;
            }
            let stand = top(self, x + 1, y);
            let p = top(self, x, y) - Vec3::unit_z();
            let e = orun::work::Edit {
                pos: p,
                tile: Tile::Cut,
            };
            if self
                .room
                .0
                .as_ref()
                .unwrap()
                .work_denial(e, &self.state.terrain(), orun::crew::centre(stand), &[])
                .is_some()
            {
                continue;
            }
            self.stand(true, stand);
            self.submit(true, Intent::Work(e), Excavated);
        }
        assert_eq!(self.snapshot().fill, loads as i64);
    }
}

type Frame = (Snapshot, Vec<orun::work::Edit>, Option<Plan>);

pub(super) fn frame(t: &Trial, preview: Option<Plan>) -> Frame {
    let mut edits =
        t.a.works
            .iter()
            .flat_map(|patch| patch.edits())
            .collect::<Vec<_>>();
    edits.sort_by_key(|e| e.pos.into_array());
    (t.snapshot(), edits, preview)
}

fn compare(
    wire: &mut Wire,
    dsn: &str,
    height: i32,
    turn: u8,
    braced: bool,
    frames: &mut Vec<Frame>,
) -> Result<Value> {
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let profile = common_net::msg::orun_profile(format!("cistern-{host}"));
    let start = |wire: &mut Wire| Trial::start(wire, &profile, dsn, host, guest);
    let mut t = start(wire)?;
    let outlet = if turn == 0 {
        cell(121, 387, height)
    } else {
        cell(122, 384, height)
    };
    let plan = Plan::new(outlet, turn);
    let raised = height == 25;
    let face = plan.approach().with_z(orun::SEA + 24);
    t.material(if raised { 18 + usize::from(braced) } else { 2 });
    if raised {
        for y in 384..=387 {
            for x in 120..=123 {
                let p = cell(x, y, 24);
                t.stand(true, cell(x, y + 1, 24));
                let brace = braced && p == plan.inlet() - Vec3::unit_z();
                t.submit(
                    true,
                    work(p, if brace { Tile::Footing } else { Tile::Fill }),
                    if brace { Founded } else { Packed },
                );
            }
        }
    }
    t.stand(true, face);
    t.stand(false, plan.inlet());
    t.tank_op(Op::Place(plan), WorkOccupied);
    t.stand(false, cell(124, 385, 24));
    t.submit(
        false,
        Intent::Tank {
            epoch: t.snapshot().epoch,
            op: Op::Place(plan),
        },
        HostOnly,
    );
    if !raised && turn == 0 {
        frames.push(frame(&t, Some(plan)));
    }
    let built = t.tank_op(Op::Place(plan), TankBuilt);
    let id = built.id;
    t.tank_retry(built, TankBuilt);
    let initial = t.inspect_tank();
    assert_eq!(
        (initial.braced, initial.id, initial.load()),
        (braced, id, if braced { 1 } else { 2 })
    );
    assert_eq!((t.snapshot().logs, t.snapshot().fill), (0, 0));
    t.submit(
        true,
        work(plan.outlet - Vec3::unit_z(), Tile::Cut),
        Reserved,
    );
    t.load(district::terrace::pool_key());
    for _ in 0..2 {
        t.stand(true, cell(258, 329, 21));
        let fetch = t.tank_op(Op::Fetch(id), TankLifted);
        t.tank_retry(fetch, TankLifted);
        t.stand(true, face);
        t.tank_op(Op::Pack(id), TankNotEmpty);
        let fill = t.tank_op(Op::Fill(id), TankFilled);
        t.tank_retry(fill, TankFilled);
    }
    let full = t.inspect_tank();
    frames.push(frame(&t, None));
    assert_eq!(
        (full.lifted, full.water, full.spill),
        (4, if braced { 4 } else { 3 }, if braced { 0 } else { 1 })
    );
    t.tank_op(Op::Pack(id), TankNotEmpty);
    let key = plan.outlet.xy().wpos_to_cpos();
    assert!(t.state.remove_chunk(key));
    regenerate(&mut t.state, &t.room);
    t.sync();
    assert_eq!(t.inspect_tank(), full);
    t.stop();
    let mut t = start(wire)?;
    assert_eq!(t.inspect_tank(), full);
    t.stand(true, face);
    if turn == 0 {
        let open = t.tank_op(Op::Water(id), TankWatered);
        t.tank_retry(open, TankWatered);
        t.tank_op(Op::Water(id), NoHead);
    } else {
        t.tank_op(Op::Water(id), TankOffline);
    }
    let after = t.inspect_tank();
    let wet = t.snapshot().jug;
    frames.push(frame(&t, None));
    assert_eq!(
        wet.watered,
        if turn != 0 {
            0
        } else if raised {
            2
        } else {
            1
        }
    );
    assert_eq!(after.used, wet.watered as u64);
    for peer in [&t.a, &t.b] {
        assert!(district::terrace::matches(
            district::terrace::bed_key(),
            wet,
            |p| peer.view.get(p).ok().copied()
        ));
    }
    for _ in 0..after.water {
        let drain = t.tank_op(Op::Drain(id), TankDrained);
        t.tank_retry(drain, TankDrained);
    }
    let empty = t.inspect_tank();
    assert_eq!(empty.water, 0);
    t.tank_op(Op::Drain(id), TankEmpty);
    let salvage = t.tank_op(Op::Pack(id), TankPacked);
    t.tank_retry(salvage, TankPacked);
    t.stop();
    let mut t = start(wire)?;
    t.tank_retry(salvage, TankPacked);
    assert_eq!(
        (t.snapshot().logs, t.snapshot().fill, t.snapshot().tank),
        (1, 2, None)
    );
    for peer in [&t.a, &t.b] {
        for (p, _, _) in plan.cells() {
            assert_eq!(peer.view.get(p).ok(), Some(&Block::empty()));
        }
    }
    t.stand(true, face);
    let next = t.tank_op(Op::Place(plan), TankBuilt);
    t.tank_retry(salvage, TankPacked);
    t.tank_op(Op::Pack(id), Stale);
    assert_eq!(t.inspect_tank().id, next.id);
    assert_eq!((t.snapshot().logs, t.snapshot().fill), (0, 0));
    if raised && braced {
        // Exercise the second install through an actual scheduled dusk.
        // No second watering command is sent. Reopening must retain the
        // same two wet rows and an empty, balanced reservoir.
        t.load(district::terrace::pool_key());
        t.stand(true, cell(258, 329, 21));
        t.tank_op(Op::Fetch(next.id), TankLifted);
        t.stand(true, face);
        t.tank_op(Op::Fill(next.id), TankFilled);
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        t.room.advance_dew(Duration::from_millis(100), true);
        t.room
            .0
            .as_ref()
            .unwrap()
            .jobs
            .send(Job::Flush(tx))
            .unwrap();
        rx.recv_timeout(Duration::from_secs(5))?;
        t.room.drain(&t.state, 10);
        t.sync();
        let night = t.inspect_tank();
        assert_eq!(
            (night.water, night.used, t.snapshot().jug.watered),
            (0, 2, 2)
        );
        t.stop();
        t = start(wire)?;
        assert_eq!(t.inspect_tank(), night);
        assert_eq!(t.snapshot().jug.watered, 2);
        t.stand(true, face);
    }
    t.tank_op(Op::Pack(next.id), TankPacked);
    let mut db = postgres::Client::connect(dsn, postgres::NoTls)?;
    let row = db.query_one(
        "SELECT count(*),count(*) FILTER(WHERE packed) FROM orun_tanks WHERE campaign=$1",
        &[&profile.campaign],
    )?;
    assert_eq!((row.get::<_, i64>(0), row.get::<_, i64>(1)), (2, 2));
    assert_eq!((t.snapshot().logs, t.snapshot().fill), (1, 2));
    println!(
        "tank elevation={height} turn={turn} head={} load={} water={} irrigated={} dumped={} \
         overflow={}",
        plan.head(),
        full.load(),
        full.water,
        empty.used,
        empty.drained,
        empty.spill
    );
    let result = json!({
        "elevation": height, "connected": plan.connected(), "head": plan.head(),
        "peak_load": full.load(), "safe_fill": full.limit(),
        "full": full, "after": after, "empty": empty, "rows": wet.watered,
        "returned_soil": t.snapshot().fill, "returned_logs": t.snapshot().logs,
    });
    t.stop();
    Ok(result)
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn two_heights_and_an_unconnected_port() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|v| v.starts_with("wildbound_test"))
    );
    let mut wire = Wire::listen()?;
    let mut trials = vec![];
    let mut frames = vec![];
    for (height, turn, braced) in [
        (24, 0, false),
        (25, 0, false),
        (25, 0, true),
        (24, 2, false),
    ] {
        trials.push(compare(&mut wire, &dsn, height, turn, braced, &mut frames)?);
    }
    if let Some(dir) = std::env::var_os("ORUN_TANK_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("frames.ron"), ron::to_string(&frames)?)?;
        std::fs::write(
            dir.join("balance.json"),
            serde_json::to_string_pretty(&trials)?,
        )?;
    }
    Ok(())
}
