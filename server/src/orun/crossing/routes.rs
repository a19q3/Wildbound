//! Measure published poses, stock, native collision and both observers.
//! The only route inputs from the test are normal, receipted chalk edits.
use super::*;
use crate::orun::worker::Job;
use common::orun::work::{Edit, Tile};
use common_net::msg::orun::dew::{Action, Dew};

fn cell(x: i32, y: i32, z: i32) -> Vec3<i32> { orun::world(Vec2::new(x, y)).with_z(orun::SEA + z) }

impl Trial {
    pub(super) fn load(&mut self, key: Vec2<i32>) {
        let mut chunk = district::generate(key, self.room.overlay()).unwrap();
        self.room.restore_plate(key, &mut chunk);
        self.state.insert_chunk(key, Arc::new(chunk));
        self.sync();
    }

    fn compare(&mut self, key: Vec2<i32>, cells: impl IntoIterator<Item = Vec3<i32>>) {
        for peer in [&mut self.a, &mut self.b] {
            let chunk = SerializedTerrainChunk::via_heuristic(
                self.state.terrain().get_key_real(key).unwrap(),
                false,
            );
            peer.transfer(&self.state, ServerGeneral::TerrainChunkUpdate {
                key,
                chunk: Ok(chunk),
            });
        }
        for p in cells {
            for peer in [&self.a, &self.b] {
                assert_eq!(
                    peer.view.get(p).copied().ok(),
                    self.state.get_block(p),
                    "{p:?}"
                );
            }
        }
    }

    fn sample(&mut self) -> Dew {
        // Only advance the simulation clock. Wait for the real room worker
        // between samples so queueing time cannot change the measured duration.
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        self.room.advance_dew(Duration::from_millis(100), false);
        self.room
            .0
            .as_ref()
            .unwrap()
            .jobs
            .send(Job::Flush(tx))
            .unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        self.room.drain(&self.state, 10);
        let d = self.room.0.as_ref().unwrap().dew.expect("live carrier");
        // A scripted observer follows the carrier to sample its live band.
        // This position never enters the collision search.
        self.stand(false, d.pos.map(|p| p.floor() as i32) + Vec3::unit_y() * 2);
        self.sync();
        d
    }

    fn witness(&mut self, d: Dew) {
        for peer in [&mut self.a, &mut self.b] {
            while peer.dew != Some(d) {
                peer.next()
            }
            assert_eq!(peer.snapshot, self.room.0.as_ref().map(|r| r.state));
        }
    }

    fn grade(&mut self, lane: i32) -> Vec<Edit> {
        let mut edits = vec![];
        let (range, bank) = if lane == 334 {
            (176..=185, 333)
        } else {
            (175..=183, 341)
        };
        for x in range {
            let feet = |y| {
                (23..=31)
                    .rev()
                    .map(|z| cell(x, y, z))
                    .find(|&p| {
                        self.state
                            .get_block(p - Vec3::unit_z())
                            .is_some_and(|b| b.kind().is_filled())
                    })
                    .unwrap()
            };
            let base = feet(lane) - Vec3::unit_z();
            // At the eastern end of the cut the north bank is a two-cell
            // cliff. Work the lower landing from the south.
            let stand = feet(if x == 185 { 335 } else { bank });
            let cut = lane == 334 && (182..=184).contains(&x);
            // The southern embankment uses a strip of soil two cells
            // away. The north cut instead leaves three loads in stock.
            let raised = lane == 340 && x >= 179;
            let source = if raised {
                feet(342) - Vec3::unit_z()
            } else {
                base
            };
            let target = if raised { base + Vec3::unit_z() } else { base };
            self.stand(true, stand);
            self.submit(true, work(source, Tile::Cut), Outcome::Excavated);
            assert_eq!(self.state.get_block(source), Some(Block::empty()));
            edits.push(Edit {
                pos: source,
                tile: Tile::Cut,
            });
            if !cut {
                self.submit(true, work(target, Tile::Fill), Outcome::Packed);
                assert_eq!(self.state.get_block(target), Some(Tile::Fill.block()));
                edits.push(Edit {
                    pos: target,
                    tile: Tile::Fill,
                });
            }
        }
        assert_eq!(self.snapshot().fill, if lane == 334 { 3 } else { 0 });
        assert!(!self.snapshot().planked);
        self.compare(district::arch::key(), edits.iter().map(|e| e.pos));
        edits
    }
}

type Frame = (Dew, Snapshot, Vec<Edit>);

fn sample(ms: i32, d: Dew) -> [i32; 5] {
    let p = d.pos - orun::NORTH_WEST.with_z(orun::SEA).as_::<f32>();
    [
        ms,
        ((p.x - 0.5) * 1000.).round() as i32,
        ((0.5 - p.y) * 1000.).round() as i32,
        (p.z * 1000.).round() as i32,
        i32::from(d.pouch),
    ]
}

fn trip(wire: &mut Wire, dsn: &str, lane: i32, frames: &mut Vec<Frame>) -> Result<Value> {
    let host = Uuid::new_v4();
    let guest = Uuid::new_v4();
    let profile = common_net::msg::orun_profile(format!("trail-{host}"));
    let start = |wire: &mut Wire| Trial::start(wire, &profile, dsn, host, guest);
    let mut t = start(wire)?;
    let arch = district::arch::key();
    let bed = district::terrace::bed_key();
    t.load(arch);
    t.load(bed);
    let mut d = t.sample();
    let id = d.individual;
    let mut elapsed = 0;
    let mut walked = 0;
    let mut edits = vec![];
    let mut poses = vec![];
    let mut restart = false;
    let mut hauling = false;
    let mut delivered = 0;
    let mut spills = 0;
    let mut crossed = false;
    let mut saw_work = false;
    let mut distance = 0.;
    for _ in 0..1900 {
        let prev = d;
        d = t.sample();
        assert_eq!(d.individual, id);
        if d.action == Action::Haul && !hauling {
            hauling = true;
            assert_eq!(d.pouch, 2);
        }
        if !hauling {
            continue;
        }
        let pos = d.pos.map(|v| v.floor() as i32);
        let q = orun::local(pos.xy());
        if prev.action == Action::Haul {
            elapsed += 100;
            assert!(
                d.pos.distance(prev.pos) < 0.45,
                "jump {:?} -> {:?}",
                prev.pos,
                d.pos
            );
            distance += d.pos.distance(prev.pos);
        }
        if prev.action == Action::Haul && d.action != Action::Haul {
            walked = elapsed;
        }
        if lane == 340 && d.action == Action::Pour && prev.action == Action::Haul {
            assert_eq!(t.snapshot().jug.watered, 0);
            frames.push((d, t.snapshot(), edits.clone()));
        }
        if prev.action == Action::Pour {
            elapsed += 100;
        }
        poses.push(sample(elapsed, d));
        if lane != 0 && !edits.is_empty() {
            if !restart && q.x <= 201 {
                t.witness(d);
                t.stop();
                t = start(wire)?;
                // Rebuild from committed work before streaming the arch.
                assert!(t.state.terrain().get_key_real(arch).is_none());
                let restored = t.sample();
                assert_eq!(
                    (restored.individual, restored.pouch, restored.spills),
                    (id, 2, 1)
                );
                assert!(d.pos.distance(restored.pos) < 0.45);
                t.witness(restored);
                restart = true;
                elapsed += 100;
                distance += d.pos.distance(restored.pos);
                d = restored;
                poses.push(sample(elapsed, d));
                t.load(arch);
                t.load(bed);
                t.compare(arch, edits.iter().map(|e: &Edit| e.pos));
            }
            if q.x == 179 {
                assert_eq!(q.y, lane, "wrong crossing");
                if !crossed {
                    assert_eq!(pos.z - orun::SEA, if lane == 334 { 29 } else { 28 });
                    frames.push((d, t.snapshot(), edits.clone()));
                }
                crossed = true;
            }
            if edits
                .iter()
                .any(|e| e.tile == Tile::Fill && e.pos == pos - Vec3::unit_z())
            {
                assert_eq!(
                    t.state.get_block(pos - Vec3::unit_z()),
                    Some(Tile::Fill.block())
                );
                saw_work = true;
            }
        }
        if d.action == Action::Sulk {
            assert!(edits.is_empty(), "carrier spilled again on {lane}");
            assert_eq!((d.spills, d.pouch, t.snapshot().jug.spilled), (1, 1, 1));
            t.witness(d);
            let wet = district::terrace::updates(arch, t.snapshot().jug);
            assert!(wet.iter().any(|(p, b)| !b.kind().is_liquid()
                && *b != Block::empty()
                && t.state.get_block(*p) == Some(*b)));
            t.compare(arch, wet.iter().map(|e| e.0));
            if lane == 0 {
                frames.push((d, t.snapshot(), vec![]));
                spills = d.spills;
                break;
            }
            // Step off the north bank before the host starts digging.
            t.stand(false, cell(180, 337, 27));
            edits = t.grade(lane);
            hauling = false;
            elapsed = 0;
            distance = 0.;
            poses.clear();
        } else if d.action == Action::Offer {
            assert!(restart && crossed && saw_work);
            assert_eq!((d.spills, d.deliveries, d.pouch), (1, 1, 0));
            let jug = t.snapshot().jug;
            assert_eq!((jug.watered, jug.spilled), (2, 0));
            t.witness(d);
            t.compare(
                bed,
                district::terrace::updates(bed, jug)
                    .into_iter()
                    .map(|e| e.0),
            );
            for peer in [&t.a, &t.b] {
                assert!(district::terrace::matches(bed, jug, |p| peer
                    .view
                    .get(p)
                    .ok()
                    .copied()));
            }
            if lane == 340 {
                frames.push((d, t.snapshot(), edits.clone()));
            }
            delivered = jug.watered;
            spills = d.spills - 1;
            break;
        }
    }
    assert_eq!((delivered, spills), if lane == 0 { (0, 1) } else { (2, 0) });
    assert!(walked > 0 && walked <= elapsed);
    // A plan view of the same loaded native cells for the replay. Keep
    // the cut/raised/packed distinction even where the final height agrees.
    let mut map = vec![];
    for y in 331..=343 {
        for x in 170..=190 {
            let height = (16..=40)
                .rev()
                .find(|&z| {
                    t.state
                        .get_block(cell(x, y, z))
                        .is_some_and(|b| b.kind().is_filled())
                })
                .unwrap()
                + 1;
            let site = cell(x, y, 0).xy();
            let mut kind = 0;
            for e in edits.iter().filter(|e| e.pos.xy() == site) {
                kind = match e.tile {
                    Tile::Cut => 1,
                    Tile::Fill if kind == 1 => 2,
                    Tile::Fill => 3,
                    _ => unreachable!(),
                };
            }
            map.push([x, y, height, kind]);
        }
    }
    let row = json!({"map":map,"walk_ms":walked,"lane":lane,"individual":id,"ms":elapsed,"mm":(distance*1000.).round() as u32,
        "spills":spills,"delivered":delivered,"restart":restart,"samples":poses,"edits":edits});
    println!(
        "route lane={lane} travel={walked} ms={elapsed} m={distance:.2} spills={spills} \
         delivered={delivered} edits={}",
        edits.len()
    );
    t.stop();
    Ok(row)
}

#[test]
#[ignore = "requires a disposable ORUN_TEST_DATABASE"]
fn compare_player_trails() -> Result<()> {
    let dsn = std::env::var("ORUN_TEST_DATABASE")?;
    assert!(
        dsn.parse::<postgres::Config>()?
            .get_dbname()
            .is_some_and(|s| s.starts_with("wildbound_test"))
    );
    let mut wire = Wire::listen()?;
    let mut rows = vec![];
    let mut frames = vec![];
    for lane in [0, 334, 340] {
        rows.push(trip(&mut wire, &dsn, lane, &mut frames)?);
    }
    if let Some(dir) = std::env::var_os("ORUN_ROUTE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("frames.ron"), ron::to_string(&frames)?)?;
        std::fs::write(dir.join("trips.json"), serde_json::to_vec(&rows)?)?;
    }
    Ok(())
}
