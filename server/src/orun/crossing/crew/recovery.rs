//! Fork one real reservation in the disposable database so the worker,
//! unit, order receipt and initial terrain are identical in every replay.
use super::*;
use crate::orun::{Completion, Job, crew::at_face};
use common::orun::crew::TAPS;
use postgres::Client as Database;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Cut {
    None,
    Pickup,
    Arrival,
    BeforeCommit,
    BeforePublish,
}

impl Trial {
    // Disconnect the room writer without sending Stop or applying any
    // outstanding completions. The next room must use PostgreSQL alone.
    pub(super) fn lose_writer(mut self) {
        let r = self.room.0.take().unwrap();
        drop(r.jobs);
        r.worker.unwrap().join().unwrap();
        self.a.disconnect(&mut self.state);
        self.b.disconnect(&mut self.state);
    }

    pub(super) fn retry(&mut self, c: Command, outcome: Outcome, revision: i64) {
        self.send(true, c);
        replies(&mut self.room, &self.state, 10, c.id);
        self.sync();
        while self.a.receipts.is_empty() {
            self.a.next();
        }
        let ack = self.a.receipts.remove(0);
        assert_eq!(
            (ack.id, ack.replay, ack.outcome, ack.revision),
            (c.id, true, outcome, revision)
        );
    }

    fn confirm_ground(&mut self, dest: Vec3<i32>, block: Block) {
        assert_eq!(self.state.get_block(dest), Some(block));
        let snapshot = self.snapshot();
        for peer in [&mut self.a, &mut self.b] {
            peer.refresh(&self.state);
            assert_eq!(peer.snapshot, Some(snapshot));
            assert_eq!(*peer.view.get(dest).unwrap(), block);
            assert_eq!(
                peer.works.iter().find_map(|p| p.tile(dest)),
                (block == Tile::Footing.block()).then_some(Tile::Footing)
            );
            for p in &peer.works {
                assert!(p.matches(peer.view.get_key_real(p.key).unwrap()));
            }
        }
    }

    fn interrupt_tap(&mut self, cut: Cut) {
        let before = self.snapshot();
        let job = self.yard().job.unwrap();
        assert_eq!(job.taps, TAPS);
        if cut == Cut::BeforeCommit {
            self.room
                .0
                .as_ref()
                .unwrap()
                .jobs
                .send(Job::InterruptSettlement)
                .unwrap();
        }
        self.queue_step();
        let rx = self.room.0.as_mut().unwrap().done.get_mut();
        // Inspect the writer result but never pass it to the game thread.
        loop {
            match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                Completion::Unavailable => {
                    assert_eq!(cut, Cut::BeforeCommit);
                    break;
                },
                Completion::Step(Some((s, Some((e, _))))) => {
                    assert_eq!(cut, Cut::BeforePublish);
                    assert_eq!(s.revision, before.revision + 1);
                    assert_eq!(e.pos, job.target);
                    break;
                },
                Completion::Step(_) => panic!("unexpected work result"),
                _ => {},
            }
        }
        self.confirm_ground(job.target, Block::empty());
        assert_eq!(self.snapshot(), before);
    }

    fn obstruct(&mut self) {
        let before = self.yard();
        let j = before.job.unwrap();
        let key = j.target.xy().wpos_to_cpos();
        assert!(self.state.remove_chunk(key));
        self.step();
        // The first tap uses the reconstructed surface, with the very
        // same reserved load. Reloaded collision governs the next tap.
        let pending = self.yard().job.unwrap();
        assert_eq!((pending.pause, pending.taps, pending.id), (None, 1, j.id));
        regenerate(&mut self.state, &self.room);
        self.sync();

        // Leave only the work face open, with a lintel too low to climb
        // onto the proposed footing. Both players are outside this alcove.
        let p = before.feet;
        let east = Vec3::unit_x();
        let north = Vec3::unit_y();
        for d in [east, -east, north, -north] {
            for z in 0..3 {
                if p + d != j.target || z == 2 {
                    self.state
                        .set_block(p + d + Vec3::unit_z() * z, Tile::Footing.block());
                }
            }
        }
        self.state.apply_terrain_changes(|_, _| {});
        self.step();
        let y = self.yard();
        assert_eq!((y.feet, y.worker), (p, before.worker));
        let paused = y.job.unwrap();
        assert_eq!(paused.pause, Some(Pause::NoExit));
        assert_eq!(
            (paused.carrying, paused.taps, paused.id),
            (true, pending.taps, j.id)
        );
        assert_eq!(self.state.get_block(j.target), Some(Block::empty()));
        regenerate(&mut self.state, &self.room);
        self.sync();
    }
}

struct Fixture {
    dsn: String,
    host: Uuid,
    guest: Uuid,
    seed: Profile,
    order: Command,
    site: Yard,
    requests: [Uuid; 8],
}

impl Fixture {
    fn prepare(wire: &mut Wire) -> Result<Self> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|n| n.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let guest = Uuid::new_v4();
        let seed = common_net::msg::orun_profile(format!("reserve-{host}"));
        let mut t = Trial::start(wire, &seed, &dsn, host, guest)?;
        t.submit(true, Intent::FellOrchardTree, Outcome::Felled);
        t.stand(true, point(122, 384));
        for y in [383, 384] {
            t.submit(
                true,
                work(point(124, y) - Vec3::unit_z(), Tile::Cut),
                Outcome::Excavated,
            );
        }
        t.order(true, Order::Pitch(point(121, 382)));
        t.stand(true, point(122, 385));
        let order = t.order(true, Order::Brace(point(124, 385)));
        let site = t.yard();
        assert!(!site.job.unwrap().carrying);
        assert_eq!(t.snapshot().fill, 0);
        t.lose_writer();
        Ok(Self {
            dsn,
            host,
            guest,
            seed,
            order,
            site,
            requests: std::array::from_fn(|_| Uuid::new_v4()),
        })
    }

    fn fork(&self, db: &mut Database) -> Result<Profile> {
        let profile = common_net::msg::orun_profile(format!("recovery-{}", Uuid::new_v4()));
        let mut tx = db.transaction()?;
        for table in [
            "orun_rooms",
            "orun_edits",
            "orun_stock",
            "orun_receipts",
            "orun_chunks",
            "orun_work",
            "orun_braces",
        ] {
            let query = format!(
                "INSERT INTO {table} SELECT (jsonb_populate_record(NULL::{table},
                to_jsonb(r) || jsonb_build_object('campaign',$1::text))).* FROM {table} r WHERE \
                 campaign=$2"
            );
            assert!(
                tx.execute(&query, &[&profile.campaign, &self.seed.campaign])? > 0,
                "{table}"
            );
        }
        crate::orun::ledger::frontier::resolve(&mut tx, &profile.campaign, &profile.package, true)?;
        tx.commit()?;
        Ok(profile)
    }

    fn resume(&self, wire: &mut Wire, p: &Profile) -> Result<Trial> {
        let mut t = Trial::start(wire, p, &self.dsn, self.host, self.guest)?;
        assert_eq!(t.yard().worker, self.site.worker);
        if let Some(j) = t.yard().job {
            assert_eq!(j.id, self.site.job.unwrap().id);
        }
        let before = t.snapshot();
        t.retry(self.order, Outcome::Ordered, self.order.expected + 1);
        assert_eq!(t.snapshot(), before);
        Ok(t)
    }

    fn install(
        &self,
        wire: &mut Wire,
        db: &mut Database,
        cut: Cut,
        obstruct: bool,
    ) -> Result<Value> {
        let p = self.fork(db)?;
        let target = self.site.job.unwrap().target;
        let mut t = self.resume(wire, &p)?;
        assert_eq!(t.yard(), self.site);
        t.step();
        assert!(t.yard().job.unwrap().carrying);
        if cut == Cut::Pickup {
            let picked = t.yard();
            t.lose_writer();
            t = self.resume(wire, &p)?;
            assert_eq!(t.yard(), picked);
        }
        for _ in 0..24 {
            if at_face(t.yard().feet, target) {
                break;
            }
            t.step();
        }
        let arrived = t.yard();
        assert!(at_face(arrived.feet, target));
        assert_eq!(arrived.job.unwrap().taps, 0);
        if cut == Cut::Arrival {
            t.lose_writer();
            t = self.resume(wire, &p)?;
            assert_eq!(t.yard(), arrived);
        }
        if obstruct {
            t.obstruct();
        }
        for _ in t.yard().job.unwrap().taps..TAPS {
            t.step();
        }
        if matches!(cut, Cut::BeforeCommit | Cut::BeforePublish) {
            let ready = t.yard();
            t.interrupt_tap(cut);
            t.lose_writer();
            t = self.resume(wire, &p)?;
            if cut == Cut::BeforeCommit {
                assert_eq!(t.yard(), ready);
                t.confirm_ground(target, Block::empty());
            } else {
                assert!(t.yard().job.is_none());
            }
        }
        if cut != Cut::BeforePublish {
            t.step();
        }
        t.step();
        assert!(t.yard().job.is_none());
        assert_eq!((t.snapshot().logs, t.snapshot().fill), (1, 0));
        t.confirm_ground(target, Tile::Footing.block());
        let result = self.audit(&t, db, &p, true)?;
        t.stop();
        Ok(result)
    }

    fn refund(&self, wire: &mut Wire, db: &mut Database, cut: Cut, picked: bool) -> Result<Value> {
        let p = self.fork(db)?;
        // Use an ordinary two-load bin. Every subsequent change in
        // quantity goes through a player command, including making space.
        assert_eq!(
            db.execute(
                "UPDATE orun_stock SET fill_limit=2 WHERE campaign=$1 AND item='fill'",
                &[&p.campaign],
            )?,
            1
        );
        let target = self.site.job.unwrap().target;
        let mut t = self.resume(wire, &p)?;
        let cancel = Intent::Crew {
            epoch: t.snapshot().epoch,
            order: Order::Cancel,
        };
        let request = |t: &Trial, i: usize, intent| Command {
            id: self.requests[i],
            expected: t.snapshot().revision,
            intent,
        };
        let act = |t: &mut Trial, i: usize, intent, outcome| {
            let c = request(t, i, intent);
            t.send(true, c);
            replies(&mut t.room, &t.state, 10, c.id);
            t.sync();
            t.ack(true, c, outcome, false);
            c
        };
        if picked {
            t.step();
            if cut == Cut::Pickup {
                t.lose_writer();
                t = self.resume(wire, &p)?;
            }
            for _ in 0..24 {
                if at_face(t.yard().feet, target) {
                    break;
                }
                t.step();
            }
            assert!(at_face(t.yard().feet, target));
            if cut == Cut::Arrival {
                t.lose_writer();
                t = self.resume(wire, &p)?;
            }
        }
        let original = t.yard();
        let j = original.job.unwrap();
        assert_eq!(j.carrying, picked);
        let soil = |y| point(124, y) - Vec3::unit_z();
        t.stand(true, point(122, 386));
        act(&mut t, 0, work(soil(386), Tile::Cut), Outcome::Excavated);
        act(&mut t, 1, work(soil(387), Tile::Cut), Outcome::Excavated);
        assert_eq!(t.snapshot().fill, 2);
        let held = act(&mut t, 2, cancel, Outcome::Ordered);
        let rejected = act(&mut t, 3, work(soil(388), Tile::Cut), Outcome::StoreFull);
        if cut != Cut::None {
            t.lose_writer();
            t = self.resume(wire, &p)?;
        }
        for _ in 0..=TAPS {
            t.step();
        }
        let pending = t.yard().job.unwrap();
        assert_eq!(
            (pending.id, pending.carrying, pending.pause),
            (j.id, picked, Some(Pause::StoreFull))
        );
        assert_eq!(t.yard().feet, original.feet);
        t.confirm_ground(target, Block::empty());
        assert_eq!(t.snapshot().fill, 2);
        t.retry(held, Outcome::Ordered, held.expected + 1);
        t.stand(true, point(123, 386));
        act(&mut t, 4, work(soil(386), Tile::Fill), Outcome::Packed);
        let short = act(&mut t, 5, cancel, Outcome::StoreFull);
        assert_eq!(t.snapshot().fill, 1);
        assert_eq!(t.yard().job, Some(pending));
        t.stand(true, point(123, 387));
        act(&mut t, 6, work(soil(387), Tile::Fill), Outcome::Packed);
        assert_eq!(t.snapshot().fill, 0);
        t.retry(rejected, Outcome::StoreFull, rejected.expected);
        t.retry(short, Outcome::StoreFull, short.expected);
        assert_eq!(t.yard().job, Some(pending));
        let final_order = request(&t, 7, cancel);
        if matches!(cut, Cut::BeforeCommit | Cut::BeforePublish) {
            if cut == Cut::BeforeCommit {
                t.room
                    .0
                    .as_ref()
                    .unwrap()
                    .jobs
                    .send(Job::InterruptSettlement)
                    .unwrap();
            }
            t.send(true, final_order);
            let rx = t.room.0.as_mut().unwrap().done.get_mut();
            loop {
                match rx.recv_timeout(Duration::from_secs(5)).unwrap() {
                    Completion::Unavailable => {
                        assert_eq!(cut, Cut::BeforeCommit);
                        break;
                    },
                    Completion::Action(_, _, s, receipt, _, _) => {
                        assert_eq!(cut, Cut::BeforePublish);
                        assert_eq!(
                            (receipt.id, receipt.outcome, s.fill),
                            (final_order.id, Outcome::Ordered, 2)
                        );
                        break;
                    },
                    _ => {},
                }
            }
            assert_eq!(t.snapshot().fill, 0);
            t.lose_writer();
            t = self.resume(wire, &p)?;
        }
        if cut != Cut::BeforePublish {
            assert_eq!(t.yard().job, Some(pending));
            assert_eq!(t.snapshot().fill, 0);
            act(&mut t, 7, cancel, Outcome::Ordered);
        }
        t.retry(final_order, Outcome::Ordered, final_order.expected + 1);
        assert!(t.yard().job.is_none());
        assert_eq!((t.snapshot().logs, t.snapshot().fill), (1, 2));
        t.confirm_ground(target, Block::empty());
        let result = self.audit(&t, db, &p, false)?;
        assert_eq!(result["picked_up"], picked);
        t.stop();
        Ok(result)
    }

    fn audit(&self, t: &Trial, db: &mut Database, p: &Profile, installed: bool) -> Result<Value> {
        let unit = self.site.job.unwrap().id;
        let id = &p.campaign;
        let row = db.query_one(
            "SELECT worker,unit,picked_up,installed,ordered,settled FROM orun_braces WHERE \
             campaign=$1",
            &[id],
        )?;
        assert_eq!(row.get::<_, String>(0), self.site.worker.to_string());
        assert_eq!(row.get::<_, String>(1), unit.to_string());
        assert_eq!(row.get::<_, bool>(3), installed);
        assert_eq!(row.get::<_, i64>(4), self.order.expected + 1);
        assert_eq!(row.get::<_, i64>(5), t.snapshot().revision);
        let stock = db.query_one(
            "SELECT sum(quantity) FILTER (WHERE item='fill')::bigint,
            sum(quantity) FILTER (WHERE item='log')::bigint FROM orun_stock WHERE campaign=$1",
            &[id],
        )?;
        assert_eq!(
            (stock.get::<_, i64>(0), stock.get::<_, i64>(1)),
            (t.snapshot().fill, t.snapshot().logs)
        );
        let mut audit = json!({"worker": self.site.worker, "unit":unit,"picked_up":row.get::<_,bool>(2),
            "installed":installed,"fill":t.snapshot().fill,"logs":t.snapshot().logs,"feet":t.yard().feet});
        for (name, fields, table, sort) in [
            (
                "receipts",
                "revision,result,command_id,encode(digest,'hex')",
                "orun_receipts",
                "revision,command_id",
            ),
            (
                "cells",
                "revision,x,y,z,tile,fill_delta,log_delta",
                "orun_work",
                "revision",
            ),
            (
                "edits",
                "revision,resource,command_id",
                "orun_edits",
                "revision",
            ),
        ] {
            let sql = format!(
                "SELECT jsonb_agg(jsonb_build_array({fields}) ORDER BY {sort})::text FROM {table} \
                 WHERE campaign=$1"
            );
            let raw: String = db.query_one(&sql, &[id])?.get(0);
            audit[name] = serde_json::from_str(&raw)?;
        }
        let installs = audit["edits"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r[1] == "orun.002.install")
            .count();
        assert_eq!(installs, usize::from(installed));
        Ok(audit)
    }
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn grant_changes_cannot_reactivate_a_cancelled_load() -> Result<()> {
    let mut wire = Wire::listen()?;
    let f = Fixture::prepare(&mut wire)?;
    let mut db = Database::connect(&f.dsn, postgres::NoTls)?;
    let p = f.fork(&mut db)?;
    db.execute(
        "UPDATE orun_stock SET fill_limit=2 WHERE campaign=$1 AND item='fill'",
        &[&p.campaign],
    )?;
    let mut t = f.resume(&mut wire, &p)?;
    t.order(true, Order::Cancel);
    t.order(true, Order::Grant(Some(f.guest)));
    t.stand(false, point(122, 385));
    let target = f.site.job.unwrap().target;
    t.order(false, Order::Brace(target));
    t.step();
    let load = t.yard().job.unwrap();
    assert!(load.carrying);
    t.stand(true, point(122, 386));
    for y in [386, 387] {
        t.submit(
            true,
            work(point(124, y) - Vec3::unit_z(), Tile::Cut),
            Outcome::Excavated,
        );
    }
    t.order(false, Order::Cancel);
    t.order(true, Order::Grant(None));
    t.submit(
        false,
        Intent::Crew {
            epoch: t.snapshot().epoch,
            order: Order::Cancel,
        },
        Outcome::HostOnly,
    );
    t.order(true, Order::Grant(Some(f.guest)));
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::StoreFull));
    t.lose_writer();
    let mut t = Trial::start(&mut wire, &p, &f.dsn, f.host, f.guest)?;
    assert!(t.yard().grant.is_none());
    t.order(true, Order::Adopt);
    t.step();
    let pending = t.yard().job.unwrap();
    assert_eq!(
        (pending.id, pending.actor, pending.pause, pending.carrying),
        (load.id, f.host, Some(Pause::StoreFull), true)
    );
    for y in [386, 387] {
        t.stand(true, point(123, y));
        t.submit(
            true,
            work(point(124, y) - Vec3::unit_z(), Tile::Fill),
            Outcome::Packed,
        );
    }
    t.order(true, Order::Cancel);
    t.confirm_ground(target, Block::empty());
    assert_eq!(t.snapshot().fill, 2);
    assert!(t.yard().job.is_none());
    t.stop();
    Ok(())
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn interrupted_construction() -> Result<()> {
    let mut wire = Wire::listen()?;
    let f = Fixture::prepare(&mut wire)?;
    let mut db = Database::connect(&f.dsn, postgres::NoTls)?;
    let mut rows = vec![];
    for picked in [false, true] {
        let mut baseline = None;
        for cut in [
            Cut::None,
            Cut::Pickup,
            Cut::Arrival,
            Cut::BeforeCommit,
            Cut::BeforePublish,
        ] {
            if !picked && matches!(cut, Cut::Pickup | Cut::Arrival) {
                continue;
            }
            let result = f.refund(&mut wire, &mut db, cut, picked)?;
            assert_eq!(&result, baseline.get_or_insert_with(|| result.clone()));
            println!("return cut={cut:?} picked={picked} installed=0 fill=2");
            rows.push(json!({"cut":format!("{cut:?}"),"full_store":true,"audit":result}));
        }
    }
    let mut baseline = None;
    for obstruct in [false, true] {
        for cut in [
            Cut::None,
            Cut::Pickup,
            Cut::Arrival,
            Cut::BeforeCommit,
            Cut::BeforePublish,
        ] {
            let result = f.install(&mut wire, &mut db, cut, obstruct)?;
            assert_eq!(&result, baseline.get_or_insert_with(|| result.clone()));
            println!("recovery cut={cut:?} obstruct={obstruct} installed=1 fill=0");
            rows.push(
                json!({"cut":format!("{cut:?}"),"unload_and_block_exit":obstruct,"audit":result}),
            );
        }
    }
    if let Some(dir) = std::env::var_os("ORUN_RECOVERY_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(
            dir.join("trials.json"),
            serde_json::to_string_pretty(&rows)?,
        )?;
    }
    Ok(())
}
