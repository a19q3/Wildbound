//! Read contacts on the simulation thread. The worker receives the recent
//! load and direction, never the position, identity or a client gesture.
use common::orun::step::{Direction, Feet};
use common_net::msg::orun::{
    pump::{self, Pulse},
    wild::{Shoal, Signal},
};
use specs::Entity;
use std::{collections::HashMap, time::Instant};
use vek::Vec3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Walker {
    Keeper(Entity),
    Runner(u8),
}

#[derive(Clone, Copy)]
struct Track {
    when: Instant,
    at: Vec3<f32>,
    from: Option<(Direction, Instant)>,
    settled: Option<(Vec3<f32>, Instant)>,
    touched: bool,
}

impl Track {
    fn observe(&mut self, now: Instant, d: Vec3<f32>, weight: u8, read: &mut Feet) {
        let elapsed = now.duration_since(self.when).as_secs_f32();
        if elapsed > 0.25 || self.at.distance(d) > 0.28 + 12. * elapsed {
            self.from = None;
            self.settled = None;
            self.touched = false;
        }
        self.when = now;
        self.at = d;
        if d.x.abs() < 1.4 && d.y.abs() < 0.9 {
            read.clear = false;
        }
        if d.x.abs() >= 0.68 {
            let dir = if d.x < 0. {
                Direction::East
            } else {
                Direction::West
            };
            if self.touched
                && let Some((from, start)) = self.from
                && from != dir
                && now.duration_since(start).as_secs_f32() < 3.0
            {
                read.opposed |= read.crossed.is_some_and(|d| d != from);
                read.crossed = Some(from);
            }
            self.from = Some((dir, now));
            self.settled = None;
            self.touched = false;
        } else if d.y.abs() < 0.55 && d.x.abs() < 0.50 {
            read.load = read.load.saturating_add(weight);
            let Some((dir, start)) = self.from else {
                return;
            };
            if now.duration_since(start).as_secs_f32() > 2.0 {
                return;
            }
            self.touched = true;
            let (p, since) = *self.settled.get_or_insert((d, now));
            if p.distance(d) > 0.11 {
                self.settled = Some((d, now));
            } else if now.duration_since(since).as_millis() >= 160 {
                read.opposed |= read.paused.is_some_and(|d| d != dir);
                read.paused = Some(dir);
            }
        } else {
            self.settled = None;
        }
    }
}

#[derive(Default)]
pub(super) struct Watch {
    tracks: HashMap<Walker, Track>,
    sample: Feet,
    clock: Option<(i64, Instant)>,
}

impl Watch {
    pub(super) fn take(&mut self) -> Feet { std::mem::take(&mut self.sample) }

    pub(super) fn sample(
        &mut self,
        now: Instant,
        mut pulse: Pulse,
        shoal: Option<Shoal>,
        players: impl Iterator<Item = (Entity, Vec3<f32>)>,
    ) {
        let (base, at) = *self.clock.get_or_insert((pulse.ms, now));
        if base != pulse.ms {
            self.clock = Some((pulse.ms, now));
        } else {
            pulse.ms += now.duration_since(at).as_millis().min(1500) as i64;
        }
        let mut read = Feet {
            clear: true,
            crossed: self.sample.crossed,
            paused: self.sample.paused,
            opposed: self.sample.opposed,
            ..Feet::default()
        };
        let mut weigh = |key, pos: Vec3<f32>, weight, read: &mut Feet| {
            let d = pos - pump::doorway();
            if !(d.z.abs() <= 0.25 && d.y.abs() <= 1.3 && d.x.abs() < 2.4) {
                return;
            }
            self.tracks
                .entry(key)
                .or_insert(Track {
                    when: now,
                    at: d,
                    from: None,
                    settled: None,
                    touched: false,
                })
                .observe(now, d, weight, read);
        };
        for (entity, p) in players {
            read.visitors |= p.distance(pump::doorway()) <= 14.;
            weigh(Walker::Keeper(entity), p, 2, &mut read);
        }
        if let Some(shoal) = shoal {
            for slot in 0..6 {
                if shoal.at_wheel(slot, false) || shoal.signals[slot as usize] != Signal::Quiet {
                    continue;
                }
                if let Some((pos, _, moving)) = pulse.wild(slot) {
                    if slot == 1 && !moving && pulse.colony.banks[0] & 2 != 0 {
                        read.runner = true;
                    }
                    if moving {
                        weigh(Walker::Runner(slot), pos, 1, &mut read);
                    }
                }
            }
        }
        self.tracks.retain(|_, tr| tr.when == now);
        // The pause may be shorter than the heartbeat. Keep simultaneous
        // peak weight, never the sum of visits across separate frames.
        read.load = read.load.max(self.sample.load);
        read.opposed |= matches!((read.paused,read.crossed),(Some(a),Some(b)) if a != b);
        if read.opposed {
            read.paused = None;
            read.crossed = None;
        }
        self.sample = read;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun::step::{Flow, Step};
    use std::time::Duration;

    #[test]
    fn the_smallest_resident_triggers_the_same_support_trace_as_a_keeper() {
        for start in [0, 330, 900] {
            let mut p = Pulse::default();
            p.colony.banks[0] = 63;
            p.colony.live = 63;
            let mut step = Step::default();
            step.observe(1, 2, true, Feet {
                visitors: true,
                runner: true,
                ..Default::default()
            });
            assert_eq!(step.walk_crest, Some(5));
            let mut watch = Watch::default();
            let now = Instant::now();
            for frame in 0..=270 {
                let ms = start + frame * 100 / 3;
                p.ms = ms;
                p.joint.step = step;
                watch.sample(
                    now + Duration::from_millis(ms as u64),
                    p,
                    Some(Shoal::default()),
                    std::iter::empty(),
                );
                if frame % 30 == 0 {
                    let feet = watch.take();
                    step.observe(ms / 1000, 2, true, feet);
                }
            }
            assert_eq!(step.flow(5, true, false), Flow::Waiting, "offset {start}");
            assert!(step.last.unwrap().crossed, "offset {start}");
        }
    }

    #[test]
    fn a_crowd_leaves_no_keeper_records_when_the_doorway_empties() {
        use specs::{Builder, World, WorldExt};
        let mut world = World::new();
        let crowd: Vec<_> = (0..10_000).map(|_| world.create_entity().build()).collect();
        let mut watch = Watch::default();
        let start = Instant::now();
        let door = pump::doorway();
        let away = door + Vec3::unit_y() * 24.;
        for (frame, walkers) in crowd.chunks(100).enumerate() {
            watch.sample(
                start + Duration::from_millis(frame as u64 * 40),
                Pulse::default(),
                None,
                walkers.iter().enumerate().map(|(i, &entity)| {
                    (entity, if i < 2 { door } else { away })
                }),
            );
            assert_eq!(watch.tracks.len(), 2);
            assert_eq!(watch.take().load, 4);
        }
        watch.sample(
            start + Duration::from_secs(5),
            Pulse::default(),
            None,
            crowd.into_iter().map(|entity| (entity, away)),
        );
        assert!(watch.tracks.is_empty());
        let sample = watch.take();
        assert!(sample.clear && !sample.visitors);
        assert_eq!((sample.load, sample.crossed, sample.paused), (0, None, None));
    }

    #[test]
    fn opposing_groups_share_one_neutral_sample_in_both_iteration_orders() {
        use specs::{Builder, World, WorldExt};
        let mut world = World::new();
        let a = world.create_entity().build();
        let b = world.create_entity().build();
        let base = Instant::now();
        for order in [1., -1.] {
            let mut w = Watch::default();
            for (ms, x) in [(0, -1.), (100, 0.), (290, 0.), (390, 0.85)] {
                let offset = Vec3::<f32>::unit_x() * x * order;
                let lip = pump::doorway();
                w.sample(
                    base + Duration::from_millis(ms),
                    Pulse::default(),
                    None,
                    [(a, lip + offset), (b, lip - offset)].into_iter(),
                );
            }
            let f = w.take();
            assert_eq!(f.load, 4);
            assert!(f.opposed && f.paused.is_none() && f.crossed.is_none());
        }
    }

    #[test]
    fn parked_weight_teleports_and_uninterrupted_stride_do_not_buy_a_pause() {
        let now = Instant::now();
        let mut trace = Track {
            when: now,
            at: Vec3::zero(),
            from: None,
            settled: None,
            touched: false,
        };
        let mut at = |ms, x| {
            let mut f = Feet::default();
            trace.observe(
                now + Duration::from_millis(ms),
                Vec3::new(x, 0., 0.),
                2,
                &mut f,
            );
            f
        };
        for n in 1..20 {
            let sample = at(100 * n, 0.);
            assert_eq!((sample.load, sample.paused), (2, None));
        }
        at(2000, -1.3);
        at(2010, 0.);
        assert_eq!(at(2210, 0.).paused, None);
        at(2310, -1.);
        at(2410, -0.4);
        at(2510, 0.2);
        assert_eq!(at(2610, 0.9).paused, None);
        at(2710, 0.2);
        assert_eq!(at(2910, 0.21).paused, Some(Direction::West));
        assert_eq!(at(3010, -0.8).crossed, Some(Direction::West));
    }
}
