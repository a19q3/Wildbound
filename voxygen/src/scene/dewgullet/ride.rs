//! One ledge runner per player can ride on a pack. Both the night glow
//! and the pose come from the same seat. Its trip always wins over a ride.
use super::{Vec3, wash_bowl, wild};
use common::uuid::Uuid;
use common_net::msg::orun::pump::{self, Pulse, Stage};

#[derive(Default, Clone, Copy)]
pub(crate) struct Rides {
    seats: [Option<(Vec3<f32>, f32)>; wild::COUNT],
    press: Option<(usize, f32)>,
}

impl Rides {
    pub(crate) fn gather(
        shoal: wild::Shoal,
        keeper: impl Fn(Uuid) -> Option<(Vec3<f32>, Vec3<f32>, f32)>,
    ) -> Self {
        let seats = std::array::from_fn(|i| {
            let r = shoal.roost[i]?;
            if r.settling != 0
                || r.trip != 0
                || shoal.at_wheel(i as u8, true)
                || shoal.roost[..i]
                    .iter()
                    .flatten()
                    .any(|other| other.keeper == r.keeper)
            {
                return None;
            }
            let (feet, forward, height) = keeper(r.keeper)?;
            let perch = wild::perch(i as u8);
            // Stay on the roost throughout the interaction radius. Hop
            // onto the left strap as the keeper leaves the apron.
            let t = ((feet.distance(perch) - 1.75) / 2.25).clamp(0., 1.);
            if t <= 0. {
                return None;
            }
            let left = Vec3::new(-forward.y, forward.x, 0.);
            let strap = feet + (left * 0.193 - forward * 0.118 + Vec3::unit_z() * 0.735) * height;
            let hop = (strap - perch) * t + Vec3::unit_z() * (2.8 * t * (1. - t));
            Some((perch + hop, (-forward.x).atan2(forward.y)))
        });
        Self { seats, press: None }
    }

    pub(super) fn runner(self, i: usize, r: wild::Runner) -> super::Pose {
        use super::{Haul, Home, Pour, Return};
        let (pos, yaw) = self.pose(i, r);
        let action = match r.trip {
            0 if r.settling == 0 => Home,
            t if t > wild::POUR => Return,
            t if t >= wild::OUT && r.full => Pour,
            _ => Haul,
        };
        super::Pose {
            pos,
            yaw,
            action,
            pouch: if r.full { 2 } else { 0 },
            sleeping: false,
            size: wild::SIZE[r.origin as usize],
            moving: matches!(action, Haul | Return),
            peek: self.lean(i) < 0.,
            tuck: 0.,
        }
    }

    pub(super) fn lean(self, slot: usize) -> f32 {
        self.press
            .filter(|(i, _)| *i == slot)
            .map_or(0., |(_, lean)| lean)
    }

    pub(super) fn pose(self, i: usize, r: wild::Runner) -> (Vec3<f32>, f32) {
        self.seats[i].unwrap_or_else(|| r.pose(i as u8))
    }
}

/// Only a live observation can draw a runner off a pack. Never give a
/// replacement the rest of another individual's gesture after a transfer.
#[derive(Default)]
pub(super) struct Nudge {
    notes: Option<i32>,
    visitor: Option<(usize, Uuid, Uuid)>,
}

impl Nudge {
    pub(super) fn apply(
        &mut self,
        shoal: wild::Shoal,
        rides: &mut Rides,
        pulse: Option<Pulse>,
    ) -> f32 {
        let previous = self.notes;
        self.notes = pulse.map(|p| p.notes);
        let Some(p) = pulse.filter(|p| {
            p.stage == Stage::Running && p.notes > 0 && (0..2800).contains(&p.elapsed())
        }) else {
            self.visitor = None;
            return 0.;
        };
        let eligible = |i: usize| {
            let (seat, _) = rides.seats[i]?;
            let r = shoal.roost[i]?;
            (seat.distance(pump::trough()) <= pump::REACH).then_some((i, r.id, r.keeper))
        };
        if previous != self.notes {
            // Stable roost order breaks ties at a crowded bench.
            self.visitor = previous
                .filter(|&n| n < p.notes && p.elapsed() < 1000)
                .and_then(|_| (0..wild::COUNT).find_map(eligible));
        }
        self.visitor = self.visitor.filter(|who| eligible(who.0) == Some(*who));
        let Some((i, ..)) = self.visitor else {
            return 0.;
        };

        // The first bell draws the runner onto the shelf. On the second,
        // its nose and the ceramic carriage travel south together. The
        // return spring seats the bowl after the runner has cleared it.
        let ramp = |start: f32, span: f32| {
            let t = ((p.elapsed() as f32 - start) / span).clamp(0., 1.);
            t * t * (3. - 2. * t)
        };
        let hop = ramp(180., 640.) - ramp(1730., 660.);
        let push = ramp(1050., 410.);
        let lean = ramp(810., 300.) - ramp(1510., 230.);
        let (Some(runner), Some((pos, yaw))) = (shoal.roost[i], rides.seats[i].as_mut()) else {
            return 0.;
        };
        let size = wild::SIZE[runner.origin as usize];
        // The porcelain is 44 cm in radius and the tip of the bill
        // reaches 93 cm in the adult rig. Only the animal scales.
        let landing = wash_bowl::base() + Vec3::new(0.10, 0.44 + size * 0.93 - 0.18 * push, 0.21);
        *pos += (landing - *pos) * hop + Vec3::unit_z() * (2.12 * hop * (1. - hop));
        let turn = std::f32::consts::PI - *yaw;
        *yaw += turn.sin().atan2(turn.cos()) * hop;
        rides.press = Some((i, lean));
        0.18 * (push - ramp(2040., 740.))
    }
}

#[test]
fn work_and_the_interaction_radius_always_win() {
    let mut s = wild::Shoal::default();
    let rider = wild::Runner {
        id: Uuid::new_v4(),
        keeper: Uuid::new_v4(),
        origin: 3,
        south: false,
        drops: 1,
        full: true,
        trip: 0,
        settling: 0,
    };
    s.roost[0] = Some(rider);
    s.roost[1] = Some(wild::Runner {
        id: Uuid::new_v4(),
        origin: 4,
        ..rider
    });
    let home = wild::perch(0);
    let at = |d| move |_| Some((home + Vec3::unit_x() * d, Vec3::unit_y(), 2.));
    assert_eq!(Rides::gather(s, at(1.35)).pose(0, rider), rider.pose(0));
    let ride = Rides::gather(s, at(8.));
    assert!(ride.seats[1].is_none());
    let p = ride.pose(0, rider).0;
    assert!(p.x > home.x + 7. && p.z > home.z + 1.4);
    s.roost[0].as_mut().unwrap().trip = 5;
    assert!(Rides::gather(s, at(8.)).seats.iter().all(Option::is_none));
    s.roost[0] = None;
    assert!(Rides::gather(s, at(8.)).seats[1].is_some());
    assert!(Rides::gather(s, |_| None).seats[1].is_none());
}

/// Only a runner that watched the missing splash can try the next one.
/// Its keeper, load and route stay with the simulation.
#[derive(Default)]
pub(super) struct Sip {
    crest: Option<i64>,
    observer: Option<(usize, Uuid, Uuid)>,
}

impl Sip {
    pub(super) fn apply(
        &mut self,
        shoal: wild::Shoal,
        rides: &mut Rides,
        pulse: Option<Pulse>,
        occupied: impl FnOnce() -> bool,
    ) {
        use common::orun::step::Flow;
        let Some((p, w)) = pulse.and_then(|p| Some((p, p.joint.step.last?))) else {
            self.observer = None;
            return;
        };
        let t = p.ms - w.crest * pump::BEAT_MS;
        if t < 0 {
            return;
        }
        let lip = pump::doorway();
        let candidate = |i: usize| {
            let r = shoal.roost[i]?;
            (r.trip == 0
                && r.settling == 0
                && !shoal.at_wheel(i as u8, true)
                && rides.pose(i, r).0.distance(lip) < 2.8)
                .then_some((i, r.id, r.keeper))
        };
        if self.crest != Some(w.crest) {
            self.crest = Some(w.crest);
            self.observer = (p.door_flow() == Flow::Waiting)
                .then(|| (0..wild::COUNT).find_map(candidate))
                .flatten();
        }
        let Some((i, id, owner)) = self.observer else {
            return;
        };
        if t >= 4620
            || p.stage != Stage::Running
            || p.plate.tilted()
            || rides.press.is_some()
            || candidate(i) != Some((i, id, owner))
            || (t >= 2480 && (!w.crossed || p.joint.step.branch.driving(w.crest + 3) || occupied()))
        {
            self.observer = None;
            return;
        }
        let runner = shoal.roost[i].unwrap();
        let (pos, yaw) = rides.pose(i, runner);
        let size = wild::SIZE[runner.origin as usize];
        let ramp = |start, duration| {
            let x: f32 = (t as f32 - start) / duration;
            let x = x.clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        let watch = ramp(0., 320.) - ramp(2480., 540.);
        let hop = ramp(2480., 540.) - ramp(3930., 690.);
        let face = |a: f32| a.sin().atan2(a.cos());
        let d = lip - pos;
        // Approach the side of the pipe so the bill and the plume stay
        // visible together from the path through the door.
        let facing = -1.24_f32;
        let turn = face((-d.x).atan2(d.y) - yaw) * watch + face(facing - yaw) * hop;
        let neck = Vec3::new(-facing.sin(), facing.cos(), 0.) * (0.80 * size);
        let under = lip + Vec3::new(0., 0.27, 0.09) - neck;
        let up = 2.1 * hop * (1. - hop);
        rides.seats[i] = Some((pos + (under - pos) * hop + Vec3::unit_z() * up, yaw + turn));
        let bill = ramp(2740., 285.) - ramp(3750., 260.);
        let flinch = ramp(990., 145.) - ramp(1290., 400.);
        rides.press = Some((i, -0.57 * watch + 1.25 * flinch - 1.28 * bill));
    }
}

#[test]
fn a_witness_catches_the_next_splash_but_yields_to_work_or_a_keeper() {
    use common::orun::step::{Direction, Wait};
    let mut shoal = wash_bowl::companion();
    let runner = shoal.roost[0].unwrap();
    let lip = pump::doorway();
    let mut sip = Sip::default();
    let mut sample = |crest, offset, shoal, taken| {
        let mut p = Pulse::default();
        p.ms = crest * pump::BEAT_MS + offset;
        p.joint.step.last = Some(Wait {
            crest,
            direction: Direction::East,
            crossed: offset >= 1000,
            early: false,
        });
        let mut rides = Rides::default();
        sip.apply(shoal, &mut rides, Some(p), || taken);
        rides
    };
    let roost = runner.pose(0);
    assert_eq!(sample(2, 3200, shoal, false).pose(0, runner), roost);
    assert!(sample(8, 400, shoal, false).lean(0) < 0.);
    assert!(sample(8, 1200, shoal, false).lean(0) > 0.);
    let lifted = sample(8, 3200, shoal, false);
    assert!(lifted.lean(0) < -1.);
    assert!(lifted.pose(0, runner).0.distance(lip) < 0.41);
    assert_eq!(sample(8, 4700, shoal, false).pose(0, runner), roost);
    sample(14, 200, shoal, false);
    assert_eq!(sample(14, 2970, shoal, true).pose(0, runner), roost);
    assert_eq!(sample(14, 3120, shoal, false).pose(0, runner), roost);
    sample(20, 200, shoal, false);
    shoal.roost[0].as_mut().unwrap().trip = 1;
    assert!(sample(20, 2900, shoal, false).seats[0].is_none());
    shoal.roost[0] = Some(runner);
    sample(26, 200, shoal, false);
    shoal.roost[0].as_mut().unwrap().id = Uuid::new_v4();
    assert!(sample(26, 3100, shoal, false).seats[0].is_none());
}
