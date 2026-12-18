//! One driven wheel, one independent pointer. The tray is a view of the
//! server's instrument, with no water stock or second interaction target.
use super::{Carrier, Mat4, Renderer, Vec3, pollen};
use common_net::msg::orun::pump::{self, BEAT_MS, Pulse, RESPONSE_MS, Stage};
use std::f32::consts::TAU;

#[derive(Default)]
pub(crate) struct Bowl {
    figure: Option<Carrier>,
    visible: bool,
    visitor: super::ride::Nudge,
    slide: f32,
}

pub(crate) fn base() -> Vec3<f32> { pump::trough() - Vec3::unit_z() * 0.15 }

struct Pose {
    wheel: f32,
    beat: usize,
    pointer: f32,
    lever: f32,
    wet: bool,
    water: Option<f32>,
    warm: bool,
    ring: Option<f32>,
}

fn smooth(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

impl Pose {
    fn sample(p: Pulse, motion: bool) -> Self {
        let turning = p.stage == Stage::Running;
        let phase = p.ms.rem_euclid(BEAT_MS) as f32 / BEAT_MS as f32;
        let beat = p.beat().rem_euclid(3) as usize;
        let previous = (beat + 2) % 3;
        let tick = if motion { smooth(phase / 0.17) } else { 1. };
        let angles = [0.91, 0., -0.91];
        let warm = p.warm();
        let age = p.elapsed() - RESPONSE_MS;
        let rise = if !warm {
            0.
        } else if motion {
            smooth(age as f32 / 440.)
        } else {
            1.
        };
        let filled = !matches!(p.stage, Stage::Running | Stage::Still);
        let ring = if motion && warm && age < 760 {
            Some(age as f32 / 760.)
        } else if p.ripple() {
            Some(if motion { phase } else { 0.72 })
        } else {
            None
        };
        // The wheel freezes on the stop beat. Dipping the bowl seats
        // the crank against the mechanical stop.
        let wheel = if motion && turning {
            (p.joint.step.branch.wheel_ms(p.ms).rem_euclid(2400) as f32 / 2400.) * TAU
        } else if motion && p.stage == Stage::Still {
            (p.joint.step.branch.wheel_ms(p.since).rem_euclid(2400) as f32 / 2400.) * TAU
        } else {
            0.
        };
        let lever = match p.stage {
            Stage::Open => 0.,
            Stage::Early => 0.91,
            Stage::Late => -0.91,
            _ => 1.34,
        };
        Self {
            wheel,
            beat,
            pointer: angles[previous] + (angles[beat] - angles[previous]) * tick,
            lever,
            wet: warm || p.notes > 0,
            water: filled.then_some(0.168 * rise),
            warm,
            ring,
        }
    }
}

impl Bowl {
    pub(crate) fn visible(&self) -> Option<&Carrier> {
        self.figure.as_ref().filter(|_| self.visible)
    }

    // Set the rider pose before both lighting and the family draw pass.
    pub(crate) fn respond(
        &mut self,
        shoal: super::wild::Shoal,
        rides: &mut super::Rides,
        pulse: Option<Pulse>,
    ) {
        self.slide = self.visitor.apply(shoal, rides, pulse);
    }

    pub(crate) fn update(&mut self, r: &mut Renderer, pulse: Option<Pulse>, motion: bool) {
        self.visible = pulse.is_some();
        let Some(p) = pulse else { return };
        let pose = Pose::sample(p, motion);
        let tr = Mat4::<f32>::translation_3d;
        let pivot = |at: Vec3<f32>, m| tr(at) * m * tr(-at);
        let mut bones = [pollen::hidden(); 16];
        bones[0] = Mat4::identity();
        if pose.wet {
            bones[1] = Mat4::identity();
        }
        if let Some(dz) = pose.water {
            bones[if pose.warm { 3 } else { 2 }] = tr(Vec3::unit_z() * dz);
            if let Some(t) = pose.ring {
                let size = 0.23 + 0.84 * t;
                let swell = Mat4::scaling_3d(Vec3::new(size, size, 1.));
                bones[4] = tr(Vec3::unit_z() * (dz + 0.022)) * pivot(Vec3::unit_x() * 0.10, swell);
            }
        }
        bones[5] = pivot(Vec3::new(0., -0.37, 0.987), Mat4::rotation_x(pose.wheel));
        bones[6] = pivot(Vec3::new(0., 0.37, 0.985), Mat4::rotation_x(pose.pointer));
        bones[7 + pose.beat] = tr(Vec3::unit_x() * 0.048);
        bones[10] = pivot(Vec3::new(0.65, 0., 0.19), Mat4::rotation_y(pose.lever));
        bones[11] = Mat4::identity();
        let shift = tr(-Vec3::unit_y() * self.slide);
        for i in [1, 2, 3, 4, 11] {
            bones[i] = shift * bones[i];
        }
        self.figure
            .get_or_insert_with(|| pollen::build(r, "wash_bowl", 12))
            .upload(r, base(), Mat4::identity(), bones);
    }
}

#[test]
fn the_lift_takes_three_strokes_but_the_second_pulse_still_moves() {
    use common::{orun::step::{Flow, branch::{Setting, Sink}}, uuid::Uuid};
    let mut p = Pulse::default();
    let b = &mut p.joint.step.branch;
    b.set(Setting::Lift, 0);
    b.start(6, 1, Ok(Sink::Header { unit: Uuid::from_u128(4), head: 2 }));
    p.ms = 6100;
    let a = Pose::sample(p, true);
    p.ms = 8200;
    let b = Pose::sample(p, true);
    assert_eq!(a.wheel, b.wheel);
    assert_ne!(a.pointer, b.pointer);
    assert_eq!(p.door_flow(), Flow::Low);
    p.ms = 9500;
    assert_ne!(Pose::sample(p, true).wheel, b.wheel);
}

#[test]
fn a_stopped_wheel_keeps_the_second_beat_and_a_confirmed_tide_mark() {
    let stop = Pulse {
        ms: 1350,
        since: 1250,
        stage: Stage::Still,
        ..Default::default()
    };
    let a = Pose::sample(stop, true);
    let b = Pose::sample(Pulse { ms: 2350, ..stop }, true);
    assert_eq!(a.wheel, b.wheel);
    assert_ne!(a.pointer, b.pointer);
    assert!(b.water.is_none() && b.ring.is_none());
    let dipped = Pulse {
        ms: 2350,
        stage: Stage::Dipped,
        ..stop
    };
    assert!(Pose::sample(dipped, true).ring.is_some());
    for stage in [Stage::Early, Stage::Late, Stage::Open] {
        let p = Pose::sample(
            Pulse {
                ms: 5000,
                stage,
                ..dipped
            },
            true,
        );
        assert_eq!(p.water, Some(0.));
        assert!(!p.warm && !p.wet);
    }
    let echo = Pulse {
        stage: Stage::Echo,
        since: 0,
        ms: RESPONSE_MS - 1,
        ..stop
    };
    assert!(!Pose::sample(echo, true).warm);
    let p = Pulse {
        ms: RESPONSE_MS + 500,
        ..echo
    };
    for motion in [true, false] {
        let pose = Pose::sample(p, motion);
        assert!(pose.wet && pose.warm);
        assert_eq!(pose.water, Some(0.168));
        let drained = Pose::sample(
            Pulse {
                notes: 1,
                ..Default::default()
            },
            motion,
        );
        assert!(drained.wet && !drained.warm && drained.water.is_none());
    }
}

// The valve states can come from a room recording. The keeper and runner
// are staged, with the same seating rules and figure as the live scene.
#[cfg(test)]
pub(super) fn companion() -> super::wild::Shoal {
    use common::uuid::Uuid;
    let mut shoal = super::wild::Shoal::default();
    shoal.roost[0] = Some(super::wild::Runner {
        id: Uuid::from_u128(1),
        keeper: Uuid::from_u128(2),
        origin: 0,
        south: false,
        drops: 1,
        full: true,
        trip: 0,
        settling: 0,
    });
    shoal
}

#[cfg(test)]
fn seated(shoal: super::wild::Shoal) -> super::Rides {
    super::Rides::gather(shoal, |_| {
        Some((base() + Vec3::new(1.32, 1.56, -1.), -Vec3::unit_x(), 1.75))
    })
}

#[cfg(test)]
impl Bowl {
    pub(crate) fn study(&mut self, r: &mut Renderer, p: Pulse) -> (Carrier, Vec3<f32>) {
        let shoal = companion();
        let mut rides = seated(shoal);
        self.respond(shoal, &mut rides, Some(p));
        let definition = super::species::registry()
            .unwrap()
            .get(super::species::DEWGULLET)
            .unwrap();
        let mut model = Carrier::new(r, definition);
        let pose = rides.runner(0, shoal.roost[0].unwrap());
        let pos = pose.pos;
        model.animate(
            r,
            pose,
            1.85 + p.elapsed() as f32 / 1000.,
            false,
            rides.lean(0),
        );
        (model, pos)
    }
}

#[test]
fn only_a_present_rider_follows_the_second_bell() {
    let mut shoal = companion();
    let mut bowl = Bowl::default();
    let live = |ms| {
        Some(Pulse {
            ms,
            notes: 1,
            ..Default::default()
        })
    };
    let sample = |bowl: &mut Bowl, shoal, pulse| {
        let mut rides = seated(shoal);
        bowl.respond(shoal, &mut rides, pulse);
        rides
    };
    let rider = shoal.roost[0].unwrap();
    let strap = seated(shoal).pose(0, rider);
    assert_eq!(sample(&mut bowl, shoal, live(100)).pose(0, rider), strap);
    assert_eq!(sample(&mut bowl, shoal, live(1500)).pose(0, rider), strap);
    assert_eq!(bowl.slide, 0.);
    let before = Some(Pulse {
        stage: Stage::Echo,
        ms: RESPONSE_MS,
        ..Default::default()
    });
    sample(&mut bowl, shoal, before);
    sample(&mut bowl, shoal, live(100));
    let at_rim = sample(&mut bowl, shoal, live(950)).pose(0, rider).0;
    assert_eq!(bowl.slide, 0.);
    let push = sample(&mut bowl, shoal, live(1500));
    assert_eq!(push.lean(0), 1.);
    assert_eq!(bowl.slide, 0.18);
    assert!((at_rim.y - push.pose(0, rider).0.y - bowl.slide).abs() < 0.001);
    assert_eq!(sample(&mut bowl, shoal, live(2800)).pose(0, rider), strap);
    assert_eq!(bowl.slide, 0.);

    sample(&mut bowl, shoal, before);
    sample(&mut bowl, shoal, live(100));
    shoal.roost[0].as_mut().unwrap().trip = 2;
    sample(&mut bowl, shoal, live(1280));
    assert_eq!(bowl.slide, 0.);
    shoal.roost[0] = Some(rider);
    assert_eq!(sample(&mut bowl, shoal, live(1410)).pose(0, rider), strap);
}

#[test]
fn the_shelf_has_one_place_and_never_changes_hands_mid_note() {
    use common::uuid::Uuid;
    let mut shoal = companion();
    let first = shoal.roost[0].unwrap();
    let guest = super::wild::Runner {
        id: Uuid::from_u128(3),
        keeper: Uuid::from_u128(4),
        origin: 1,
        ..first
    };
    shoal.roost[1] = Some(guest);
    let mut bowl = Bowl::default();
    let mut sample = |shoal, ms, notes| {
        let mut rides = seated(shoal);
        bowl.respond(
            shoal,
            &mut rides,
            Some(Pulse {
                ms,
                notes,
                ..Default::default()
            }),
        );
        rides
    };
    sample(shoal, 0, 0);
    sample(shoal, 180, 1);
    let pushing = sample(shoal, 1210, 1);
    assert_eq!(pushing.lean(0), 1.);
    assert_eq!(pushing.pose(1, guest), seated(shoal).pose(1, guest));
    shoal.roost[0] = Some(super::wild::Runner {
        keeper: Uuid::from_u128(5),
        ..first
    });
    let after = sample(shoal, 1380, 1);
    assert_eq!(after.lean(0), 0.);
    assert_eq!(after.lean(1), 0.);
    shoal.roost[0] = None;
    sample(shoal, 150, 2);
    assert_eq!(sample(shoal, 1250, 2).lean(1), 1.);
}
