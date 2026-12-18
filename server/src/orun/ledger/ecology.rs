//! Derive the two habitat inlets from the same seven conserved cells that
//! the terrain generator restores. This has no connection to Reed Pool.
use super::Result;
use common::{orun, terrain::BlockKind, vol::ReadVol};
use common_net::msg::orun::pump::{BEAT_MS, Observation, Plate, bank, doorway};
use rtsim::rule::orun::{Colony, Supply};
use std::sync::OnceLock;
use vek::Vec3;
use world::{orun as district, orun_plate};

fn measure(plate: Plate) -> Option<Supply> {
    let key = orun_plate::key();
    let mut chunk = district::generate(key, district::Overlay::default())?;
    orun_plate::restore(&mut chunk, plate);
    use common::terrain::CoordinateConversions;
    let origin = key.cpos_to_wpos().with_z(0);
    let get = |p: Vec3<i32>| chunk.get(p - origin).ok().copied();
    let mut total = 0;
    let mut wet = [0u8; 2];
    for (p, expected) in plate.cells() {
        let actual = get(p)?.kind() == BlockKind::Water;
        if actual != expected {
            return None;
        }
        total += u8::from(actual);
        let local = orun::local(p.xy());
        if actual && local.y == 392 && (103..=105).contains(&local.x) {
            wet[0] += 1;
        }
        if actual && local.x == 109 && (391..=393).contains(&local.y) {
            wet[1] += 1;
        }
    }
    if total != 7 || wet[0] + wet[1] != 3 {
        return None;
    }
    // The last cell of each contiguous three-cell channel must reach its
    // bank. Check headroom and support on the exact path used for display.
    let mut route = true;
    let mut shelter = [0u8; 2];
    for i in 0..2 {
        for slot in 0..6 {
            let start = bank(slot, i == 1);
            let door = doorway() + Vec3::unit_y() * if slot % 2 == 0 { 0.22 } else { -0.22 };
            for step in 0..=16 {
                let p = (start + (door - start) * (step as f32 / 16.)).map(|v| v.floor() as i32);
                if !get(p - Vec3::unit_z())?.is_solid()
                    || get(p)?.is_solid()
                    || get(p + Vec3::unit_z())?.is_solid()
                {
                    tracing::warn!(?p, slot, i, "blocked pump route");
                    route = false;
                    break;
                }
            }
            shelter[i] += 1;
        }
    }
    let intake = [
        bank(1, false) + Vec3::unit_y() - Vec3::unit_z(),
        bank(1, true) + Vec3::unit_y(),
    ];
    for i in 0..2 {
        if (get(intake[i].map(|v| v.floor() as i32))?.kind() == BlockKind::Water) != (wet[i] == 3) {
            return None;
        }
    }
    // Six forage portions on each ledge in this controlled fixture.
    Some(Supply {
        wet,
        forage: [6; 2],
        shelter,
        route,
    })
}

pub(super) fn supply(plate: Plate) -> Result<Supply> {
    static EDGES: [OnceLock<Option<Supply>>; 4] = [const { OnceLock::new() }; 4];
    let i = usize::from(plate.full) + 2 * usize::from(plate.braced);
    EDGES[i]
        .get_or_init(|| measure(plate))
        .ok_or_else(|| "unverified pump habitat connection".into())
}

pub(super) fn read(raw: Option<&str>, ms: i64) -> Result<Colony> {
    let beat = ms / BEAT_MS;
    let colony: Colony = if let Some(data) = raw {
        serde_json::from_str(data)?
    } else {
        Colony::new(beat)
    };
    if !colony.valid() || colony.beat != beat {
        return Err("invalid pump habitat save".into());
    }
    Ok(colony)
}

pub(super) fn view(c: Colony) -> Observation {
    Observation {
        banks: c.residents,
        event: c.cursor,
        moving: c.flight.map_or(0, |t| t.slots),
        southbound: c.flight.is_some_and(|t| t.destination == 1),
        due: c.flight.map_or(0, |t| t.due),
        overflow: c.overflow,
        notes: c.notes,
        live: 0,
    }
}

impl super::Ledger {
    /// Advance to the boundary using the *previous* plate position. The
    /// first beat after the edit will see the new outlet. No native clock
    /// or stale RTSim snapshot can issue a second transfer.
    pub(super) fn colony_at(&self, ms: i64) -> Result<Colony> {
        let mut next = self.colony;
        next.advance(ms / BEAT_MS, supply(self.pump.plate)?);
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::Ledger, *};
    use common::{orun::Profile, uuid::Uuid};
    use common_net::msg::orun::pump::{Control, Operate};
    use rtsim::rule::orun::FOUNDERS;
    use std::time::{Duration, Instant};
    #[test]
    fn both_outlets_use_real_plate_water_and_walkable_banks() {
        for full in [false, true] {
            for braced in [false, true] {
                let plate = Plate { full, braced };
                let measured = measure(plate).expect("seven cells, two connected ledges");
                assert!(measured.route, "blocked route {plate:?}");
                assert_eq!(measured.wet, if full && !braced { [0, 3] } else { [3, 0] });
            }
        }
    }

    #[test]
    fn a_legacy_route_does_not_change_a_colony_or_survive_resaving() -> Result<()> {
        let colony = Colony::new(0);
        let mut old = serde_json::to_value(colony)?;
        old["routes"] = serde_json::json!([{"cue":0,"strength":3},null]);
        old["last_arrival"] = serde_json::json!(1);
        let restored = read(Some(&old.to_string()), 0)?;
        assert_eq!(restored, colony);
        let saved = serde_json::to_value(restored)?;
        assert!(saved.get("routes").is_none());
        assert!(saved.get("last_arrival").is_none());
        Ok(())
    }

    #[test]
    fn measured_colony_timeline() -> Result<()> {
        use common_net::msg::orun::pump::Pulse;
        let mut colony = Colony::new(0);
        let mut control = colony;
        let mut trace = Vec::new();
        let mut samples = Vec::new();
        let mut previous = 0;
        let mut times = Vec::new();
        let (mut peak_moving, mut peak_queue) = (0, 0);
        for beat in 0..=102 {
            let plate = Plate {
                full: true,
                braced: beat > 36,
            };
            let input = supply(plate)?;
            let start = Instant::now();
            colony.advance(beat, input);
            times.push(start.elapsed().as_nanos());
            control.advance(beat, supply(Plate::default())?);
            let mut report = view(colony);
            peak_moving = peak_moving.max(report.moving.count_ones());
            peak_queue = peak_queue.max(usize::from(colony.flight.is_some()));
            assert!(colony.valid() && control.valid());
            assert_eq!((control.cursor, control.residents), (0, [FOUNDERS, 0]));
            if beat == 36 {
                assert_eq!(colony.residents, [0, FOUNDERS]);
            }
            if beat == 53 {
                assert!(colony.flight.is_none());
            }
            if beat == 54 {
                assert!(colony.flight.is_some());
            }
            if beat == 9 {
                colony = read(Some(&serde_json::to_string(&colony)?), beat * BEAT_MS)?;
            }
            report.live = FOUNDERS;
            let pulse = Pulse {
                plate,
                ms: beat * BEAT_MS,
                colony: report,
                ..Default::default()
            };
            if [0, 36, 55, 93].contains(&beat) {
                samples.push(pulse);
            }
            let positions: Vec<_> = (0..6).map(|id| pulse.wild(id).unwrap().0).collect();
            let changed = previous != colony.cursor;
            trace.push(
                serde_json::json!({"beat":beat,"supply":input.wet,"load":plate.load(),
                "banks":colony.residents,"control":control.residents,"moving":report.moving,
                "toSouth":report.southbound,"overflow":colony.overflow,
                "event":colony.cursor,"changed":changed,"live":positions}),
            );
            previous = colony.cursor;
        }
        assert_eq!((colony.residents, colony.cursor), ([FOUNDERS, 0], 12));
        times.sort();
        println!(
            "{} samples, one district, peak moving={peak_moving}, queue={peak_queue}, rule p95={}ns p99={}ns",
            times.len(), times[97], times[101]
        );
        if let Some(path) = std::env::var_os("ORUN_ECO_DIR") {
            let dir = std::path::Path::new(&path);
            std::fs::create_dir_all(dir)?;
            std::fs::write(dir.join("pulse.json"), serde_json::to_vec(&trace)?)?;
            std::fs::write(dir.join("samples.ron"), ron::to_string(&samples)?)?;
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE"]
    fn interrupted_transfer_resumes_once_and_returns_after_bracing() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        assert!(
            dsn.parse::<postgres::Config>()?
                .get_dbname()
                .is_some_and(|name| name.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let profile = Profile::new(format!("rain-{host}"));
        let (mut db, initial) = Ledger::open(&dsn, &profile, host)?;
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let epoch = db.heartbeat_at(true, 1, t)?.0;
        db.operate(
            host,
            Operate {
                epoch,
                expected: 0,
                control: Control::Transfer,
            },
            t,
        )?
        .unwrap();
        db.heartbeat_at(true, 2, at(9))?;
        let depart = db.colony;
        assert_eq!(depart.flight.unwrap().slots.count_ones(), 2);
        assert_eq!(depart.overflow, [3; 3]);
        // A dropped publisher has only the last confirmed beat.
        drop(db);
        let start = Instant::now();
        let (mut db, recovered) = Ledger::open(&dsn, &profile, host)?;
        let recovery = start.elapsed();
        assert_eq!(recovered.jug, initial.jug);
        assert_eq!(db.colony, depart);
        db.heartbeat_at(false, 3, at(1500))?;
        let epoch = db.heartbeat_at(true, 4, at(3000))?.0;
        assert_eq!(db.colony, depart);
        db.heartbeat_at(true, 5, at(3003))?;
        assert_eq!(db.colony.residents[1].count_ones(), 2);
        db.heartbeat_at(true, 6, at(3027))?;
        assert_eq!(db.colony.residents, [0, FOUNDERS]);
        let (_, pump) = db
            .operate(
                host,
                Operate {
                    epoch,
                    expected: 1,
                    control: Control::Brace,
                },
                at(3027),
            )?
            .unwrap();
        assert_eq!(pump.colony.banks, [0, FOUNDERS]);
        db.heartbeat_at(true, 7, at(3044))?;
        assert!(db.colony.flight.is_none());
        db.heartbeat_at(true, 8, at(3093))?;
        assert_eq!(db.colony.residents, [FOUNDERS, 0]);
        assert_eq!(
            (db.colony.cursor, db.colony.notes, db.colony.overflow),
            (12, 3, [0; 3])
        );
        db.close(9)?;
        let finished = db.colony;
        drop(db);
        let (db, s) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(db.colony, finished);
        assert_eq!(s.jug, initial.jug);
        println!(
            "Orun recovery_us={} save_bytes={} events={} wild=6",
            recovery.as_micros(),
            serde_json::to_vec(&db.colony)?.len(),
            db.colony.cursor
        );
        Ok(())
    }
}
