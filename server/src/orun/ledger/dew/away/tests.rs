use super::{
    super::{Action, Road},
    *,
};
use common::orun::{
    jug::Jug,
    tank::{self, Plan, Tank},
};
use vek::Vec3;

// A reproducible mix of household configurations. Compare the production
// path against the existing online rule at every step inside each minute.
// The reference never uses the idle skip, the solar boundary or the
// persisted fractional remainder.
#[test]
fn thousand_gardens_match_minute_reference() -> Result<()> {
    let road = Road::get(true).unwrap();
    let mut events = 0;
    let mut reference_steps = 0;
    let mut long = 0;
    for seed in 1..=1000_u64 {
        let mut value = seed;
        let mut draw = |limit: u64| {
            value = value
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (value >> 16) % limit
        };
        let duration = match seed % 100 {
            0 => {
                long += 1;
                86_400_000
            },
            1 => 89_000,
            2 => 91_000,
            3 => 499,
            _ => draw(480000) as i64,
        };
        let grace = if seed % 2 == 0 { 90000 } else { 0 };
        let end = duration.min(28_800_000 + grace);
        let sun = Sun::sample(TimeOfDay(draw(86400) as f64), 48.);
        let mut actual = Carrier {
            sun: Some(sun),
            night: sun.time(0).day_period().is_dark(),
            individual: Uuid::from_u128(10),
            owner: Some(Uuid::from_u128(20)),
            action: Action::Home,
            working: draw(5) != 0,
            learned_irrigation: true,
            cleared: true,
            cursor: (road.0.len() - 1) as f32,
            wet: draw(210) as f32 + 1.,
            ..Default::default()
        };
        let held = draw(3) as i16;
        let mut state = Snapshot {
            epoch: 1,
            revision: 0,
            yard: None,
            fill: 0,
            bricks: None,
            shingles: None,
            joinery: Default::default(),
            logs: 0,
            felled: true,
            arch: None,
            first_arch: None,
            arch_run: None,
            planked: draw(6) != 0,
            diverted: draw(2) == 1,
            crop_flow: 0,
            route_mm: None,
            gallery: 0,
            jug: Jug {
                carried: held,
                watered: draw((3 - held) as u64) as i16,
                spilled: 0,
            },
            tank: None,
        };
        if state.diverted {
            state.crop_flow = 2;
        }
        if seed % 3 == 0 {
            let rise = 1 + draw(2) as i32;
            let outlet = tank::header() + Vec3::new(i32::from(seed % 9 == 0), 1, rise);
            let mut t = Tank::new(Uuid::from_u128(30), Plan::new(outlet, 0), true);
            t.water = draw(5) as u8;
            t.lifted = u64::from(t.water);
            assert!(t.valid());
            state.tank = Some(t);
        } else if seed % 3 == 1 {
            actual.cistern = Some(draw(3) as u8);
        }
        let mut expected = actual.clone();
        let mut ground = state;
        let mut reference = vec![];
        let mut tick = 0;
        let mut minute = 0;
        while minute < end {
            minute = end.min(minute + 60_000);
            while tick < minute * 30 / 1000 {
                tick += 1;
                let ms = (tick * 1000 + 29) / 30;
                let night = sun.time(ms).day_period().is_dark();
                if let Some(event) = expected.step(&mut ground, 1. / 30., night) {
                    reference.push((
                        ms,
                        event.to_owned(),
                        ground.jug,
                        ground.tank,
                        expected.cistern,
                    ));
                }
            }
        }
        let mut applied = vec![];
        let mut cursor = 0;
        let mut through = 0;
        while cursor < duration {
            // Interrupted workers reload exactly the saved production state.
            let wake = duration.min(cursor + 1 + draw(1_800_000) as i64);
            let cutoff = grace + 28_800_000;
            let credited = eligible(cursor, wake, cutoff);
            actual.labour(&mut state, cursor, credited, |a, s, ms, event, _, _| {
                applied.push((cursor + ms, event.to_owned(), s.jug, s.tank, a.cistern));
                Ok(())
            })?;
            if wake < duration {
                actual = serde_json::from_str(&serde_json::to_string(&actual)?)?;
            }
            through += credited;
            cursor = wake;
        }
        assert_eq!(through, end);
        assert_eq!(actual.away_fraction as i64, end * 30 % 1000);
        assert_eq!(applied, reference, "seed {seed}");
        assert_eq!(ground, state, "seed {seed}");
        assert_eq!(actual.view(state), expected.view(ground), "seed {seed}");
        assert_eq!(actual.cursor, expected.cursor);
        assert_eq!(actual.wet, expected.wet);
        assert!(state.tank.is_none_or(|t| t.valid()));
        events += applied.len();
        reference_steps += tick;
    }
    assert!(events > 1000 && reference_steps > 10_000_000);
    if let Some(dir) = std::env::var_os("ORUN_AWAY_DIR") {
        let path = std::path::Path::new(&dir);
        std::fs::create_dir_all(path)?;
        std::fs::write(
            path.join("gardens.json"),
            serde_json::to_vec_pretty(&serde_json::json!({
                "seeds":[1,1000], "full_days":long, "reference_steps":reference_steps, "events":events
            }))?,
        )?;
    }
    println!(
        "1000 gardens, {long} full days, {reference_steps} reference steps, {events} matching \
         events"
    );
    Ok(())
}

// Rate example from the production spec, separate from the four-unit
// portable cistern. One fuel charge runs the pump for one minute.
#[test]
fn pump_throttles_at_sixty_and_stops_at_the_fuel_boundary() {
    const MINUTE: i64 = 60_000;
    let balance = |minutes: i64, arrives: i64, fuel: i64| {
        // No water at the start. Continuous flow supplies the two rows
        // before storing any surplus. After a stall draw down the tank.
        let staffed = eligible(arrives * MINUTE, minutes * MINUTE, 480 * MINUTE) / MINUTE;
        let online = staffed.min(fuel);
        let stored = online.min(60);
        let used = (2 * (staffed - online)).min(stored);
        (stored - used, 2 * online + used, 2 * online + stored)
    };
    for (arrives, fuel) in [
        (0, 480),
        (0, 20),
        (0, 0),
        (73, 47),
        (77, 84),
        (478, 40),
        (510, 300),
    ] {
        let (mut water, mut delivered, mut pumped) = (0, 0, 0);
        for minute in 0..720 {
            if minute < 480 {
                if (arrives..arrives + fuel).contains(&minute) {
                    let n = 3.min(60 + 2 - water);
                    pumped += n;
                    water += n;
                }
                let used = 2.min(water);
                delivered += used;
                water -= used;
            }
            assert_eq!(
                (water, delivered, pumped),
                balance(minute + 1, arrives, fuel)
            );
        }
    }
    assert_eq!(balance(60, 0, 60), (60, 120, 180));
    assert_eq!(balance(90, 0, 90), (60, 180, 240));
    assert_eq!(balance(90, 0, 60), (0, 180, 180));
}

#[test]
fn seed_terrace_skips_to_the_exact_shaded_deadline_without_collecting() -> Result<()> {
    let mut carrier = Carrier {
        owner: Some(Uuid::from_u128(20)),
        action: Action::Home,
        working: false,
        nest: Some(Default::default()),
        wet: 10.,
        ..Default::default()
    };
    carrier.nest.as_mut().unwrap().plot.terrace.shade = true;
    let mut s = Snapshot {
        epoch: 1,
        revision: 0,
        yard: None,
        fill: 0,
        bricks: None,
        shingles: None,
        joinery: Default::default(),
        logs: 0,
        felled: false,
        arch: None,
        first_arch: None,
        arch_run: None,
        planked: false,
        diverted: false,
        crop_flow: 0,
        route_mm: None,
        gallery: 0,
        jug: Jug {
            watered: 2,
            ..Default::default()
        },
        tank: None,
    };
    carrier.labour(&mut s, 0, 19_999, |_, _, _, _, _, _| panic!("early drying"))?;
    assert_eq!(s.jug.watered, 2);
    carrier = serde_json::from_str(&serde_json::to_string(&carrier)?)?;
    let mut events = vec![];
    carrier.labour(&mut s, 19_999, 60_001, |_, _, at, event, _, _| {
        events.push((at, event.to_owned()));
        Ok(())
    })?;
    assert_eq!(events, [(1, "dry".to_owned())]);
    let t = carrier.nest.unwrap().plot.terrace;
    assert_eq!((s.jug.watered, t.mist, t.beads, t.step), (0, 2, 0, 0));
    Ok(())
}
