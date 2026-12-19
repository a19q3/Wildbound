mod assembly;
mod freight;
mod landing;
mod recovery;
mod span;
mod supply;
use super::*;
use common::orun::{
    crew::{Order, Pause, Yard},
    work::{Edit, Tile},
};

fn point(x: i32, y: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + 24) }

impl Trial {
    fn yard(&self) -> Yard { self.snapshot().yard.unwrap() }

    pub(super) fn order(&mut self, host: bool, order: Order) -> Command {
        self.submit(
            host,
            Intent::Crew {
                epoch: self.snapshot().epoch,
                order,
            },
            Outcome::Ordered,
        )
    }

    fn queue_step(&mut self) {
        // Accelerate only the simulation clock. Geometry, writer, lease,
        // network and collision still use the normal two-peer path.
        for _ in 0..2 {
            self.room.advance_dew(Duration::from_millis(180), false);
        }
        self.room.publish(&self.state, 10);
    }

    pub(super) fn step(&mut self) {
        self.queue_step();
        wait_for("crew step", || {
            self.room.drain(&self.state, 10);
            (!self.room.0.as_ref()?.crew_pending).then_some(())
        });
        self.sync();
    }
}

#[test]
#[ignore = "requires ORUN_TEST_DATABASE"]
fn grant_haul_pause_rejoin_and_race_the_last_log() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let profile = common_net::msg::orun_profile(format!("yard-{host}"));
    let mut wire = Wire::listen()?;
    let start = |wire: &mut Wire| Trial::start(wire, &profile, &dsn, host, guest);
    let mut t = start(&mut wire)?;
    let source = point(121, 382);
    let dest = point(124, 385);
    let up = Vec3::unit_z();
    assert_ne!(source.xy().wpos_to_cpos(), dest.xy().wpos_to_cpos());
    t.submit(true, Intent::FellOrchardTree, Outcome::Felled);
    t.stand(true, point(122, 384));
    for y in [383, 384] {
        t.submit(
            true,
            work(point(124, y) - up, Tile::Cut),
            Outcome::Excavated,
        );
    }
    t.order(true, Order::Pitch(source));
    let mut trace = vec![t.snapshot()];
    let worker = t.yard().worker;
    t.stand(false, point(122, 385));
    t.submit(false, work(dest, Tile::Footing), Outcome::HostOnly);
    t.order(true, Order::Grant(Some(guest)));
    t.submit(false, work(dest - up, Tile::Cut), Outcome::HostOnly);
    t.submit(
        false,
        work(point(120, 392), Tile::Footing),
        Outcome::HostOnly,
    );
    // A cancelled load returns exactly once, even after pickup.
    t.order(true, Order::Brace(dest));
    t.step();
    assert!(t.yard().job.unwrap().carrying);
    // A saved construction job from before rack deliveries has no cargo field.
    let mut legacy = serde_json::to_value(t.yard())?;
    legacy["job"].as_object_mut().unwrap().remove("freight");
    legacy["job"].as_object_mut().unwrap().remove("assembly");
    assert_eq!(serde_json::from_value::<Yard>(legacy)?, t.yard());
    let cancel = t.order(true, Order::Cancel);
    t.send(true, cancel);
    replies(&mut t.room, &t.state, 10, cancel.id);
    t.sync();
    t.ack(true, cancel, Outcome::Ordered, true);
    assert_eq!(t.snapshot().fill, 2);
    let start_job = t.order(false, Order::Brace(dest));
    assert_eq!(t.snapshot().fill, 0);
    trace.push(t.snapshot());
    t.step();
    t.step();
    t.step();
    let hauling = t.yard();
    let cargo = hauling.job.unwrap();
    assert!(cargo.carrying && cargo.cursor == 2);
    trace.push(t.snapshot());
    t.order(true, Order::Grant(None));
    t.step();
    assert_eq!(t.yard().feet, hauling.feet);
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Permission));
    t.stop();
    let mut t = start(&mut wire)?;
    assert_eq!(t.yard().worker, worker);
    assert_eq!(t.yard().feet, hauling.feet);
    assert_eq!(t.yard().job.unwrap().id, cargo.id);
    t.send(false, start_job);
    replies(&mut t.room, &t.state, 10, start_job.id);
    t.sync();
    t.ack(false, start_job, Outcome::Ordered, true);
    t.order(true, Order::Grant(Some(guest)));
    t.stand(true, dest);
    t.step();
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Occupied));
    let key = dest.xy().wpos_to_cpos();
    assert!(t.state.remove_chunk(key));
    t.step();
    // A player still occupies the target after its chunk unloads.
    assert_eq!(t.yard().job.unwrap().pause, Some(Pause::Occupied));
    assert_eq!(t.yard().feet, hauling.feet);
    regenerate(&mut t.state, &t.room);
    t.order(true, Order::Adopt);
    let resumed = t.yard().job.unwrap();
    assert_eq!(
        (resumed.actor, resumed.id, resumed.cursor),
        (host, cargo.id, cargo.cursor)
    );
    assert!(resumed.carrying && !t.yard().grant.unwrap().footing);
    t.stand(true, point(120, 386));
    t.stand(false, point(122, 385));
    for _ in 0..22 {
        t.step();
        if t.yard().job.is_none() {
            break;
        }
        assert!(t.yard().job.unwrap().carrying);
        if t.yard().job.unwrap().taps == 2 {
            trace.push(t.snapshot());
        }
    }
    assert!(t.yard().job.is_none(), "{:?}", t.yard());
    assert_eq!(t.state.get_block(dest), Some(Tile::Footing.block()));
    assert_eq!(t.snapshot().fill, 0);
    trace.push(t.snapshot());
    assert_eq!(trace.len(), 5);
    t.stand(true, point(123, 386));
    let deck = Command {
        id: Uuid::new_v4(),
        expected: t.snapshot().revision,
        intent: work(dest + up, Tile::Deck),
    };
    let competing = Command {
        id: Uuid::new_v4(),
        ..deck
    };
    t.send(false, deck);
    t.send(true, competing);
    replies(&mut t.room, &t.state, 10, competing.id);
    t.sync();
    t.ack(false, deck, Outcome::Decked, false);
    t.ack(true, competing, Outcome::Stale, false);
    assert_eq!(t.snapshot().logs, 0);
    trace.push(t.snapshot());
    t.stop();
    let mut t = start(&mut wire)?;
    assert!(t.yard().grant.is_none());
    assert_eq!(t.yard().worker, worker);
    for peer in [&t.a, &t.b] {
        assert_eq!(peer.snapshot.unwrap().logs, 0);
        assert_eq!(peer.view.get(dest).unwrap(), &Tile::Footing.block());
        assert_eq!(peer.view.get(dest + up).unwrap(), &Tile::Deck.block());
    }
    t.send(false, deck);
    replies(&mut t.room, &t.state, 10, deck.id);
    t.sync();
    t.ack(false, deck, Outcome::Decked, true);
    t.send(true, competing);
    replies(&mut t.room, &t.state, 10, competing.id);
    t.sync();
    t.ack(true, competing, Outcome::Stale, true);
    let mut db = postgres::Client::connect(&dsn, postgres::NoTls)?;
    let counts = db.query_one(
        "SELECT count(*) FILTER(WHERE installed), count(*) FILTER(WHERE NOT installed),
        (SELECT count(*) FROM orun_work WHERE campaign=$1 AND log_delta=-1)
        FROM orun_braces WHERE campaign=$1 AND picked_up",
        &[&profile.campaign],
    )?;
    for i in 0..3 {
        assert_eq!(counts.get::<_, i64>(i), 1);
    }
    t.stop();
    if let Some(dir) = std::env::var_os("ORUN_CREW_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("crew.json"), serde_json::to_string_pretty(&trace)?)?;
        let edits = [
            Edit {
                pos: point(124, 383) - up,
                tile: Tile::Cut,
            },
            Edit {
                pos: point(124, 384) - up,
                tile: Tile::Cut,
            },
            Edit {
                pos: dest,
                tile: Tile::Footing,
            },
            Edit {
                pos: dest + up,
                tile: Tile::Deck,
            },
        ];
        std::fs::write(dir.join("crew.ron"), ron::to_string(&(trace, edits))?)?;
    }
    Ok(())
}
