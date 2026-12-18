//! The copper strip lies outside the flooded cell. The three bright
//! holes and the current splash are readable without animation.
use super::{Carrier, Mat4, Renderer, Vec3, pollen};
use common::orun::step::{
    Flow,
    branch::{Setting, Sink, State},
};
use common_net::msg::orun::pump::{self, BEAT_MS, Pulse, Stage};

#[derive(Default)]
pub(crate) struct Outlet {
    figure: Option<Carrier>,
    visible: bool,
    tee: Option<Carrier>,
    fitted: bool,
    sip: super::ride::Sip,
}

impl Outlet {
    pub(crate) fn respond(
        &mut self,
        shoal: super::wild::Shoal,
        rides: &mut super::Rides,
        pulse: Option<Pulse>,
        occupied: impl FnOnce() -> bool,
    ) {
        self.sip.apply(shoal, rides, pulse, occupied);
    }

    #[cfg(test)]
    pub(crate) fn study(&mut self, r: &mut Renderer, p: Pulse) -> (Carrier, Vec3<f32>) {
        let shoal = super::wash_bowl::companion();
        let mut rides = super::Rides::default();
        self.respond(shoal, &mut rides, Some(p), || false);
        let definition = super::species::registry()
            .unwrap()
            .get(super::species::DEWGULLET)
            .unwrap();
        let mut model = Carrier::new(r, definition);
        let pose = rides.runner(0, shoal.roost[0].unwrap());
        let pos = pose.pos;
        model.animate(r, pose, p.ms as f32 / 1000., false, rides.lean(0));
        (model, pos)
    }

    pub(crate) fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.figure
            .iter()
            .filter(|_| self.visible)
            .chain(self.tee.iter().filter(|_| self.visible && self.fitted))
    }

    pub(crate) fn update(
        &mut self,
        r: &mut Renderer,
        pulse: Option<Pulse>,
        motion: bool,
        tank: Option<common::orun::tank::Tank>,
        fixed: bool,
    ) {
        self.visible = pulse.is_some();
        let Some(p) = pulse else { return };
        self.fitted = p.joint.step.branch.setting != Setting::Bare;
        if self.fitted {
            self.tee
                .get_or_insert_with(|| pollen::build(r, "return_tee", 16))
                .upload(
                    r,
                    pump::doorway(),
                    Mat4::identity(),
                    line(p, motion, tank, fixed),
                );
        }
        let flow = p.door_flow();
        let mut bones = [pollen::hidden(); 16];
        let up = |z| Mat4::<f32>::translation_3d(Vec3::unit_z() * z);
        let t = if motion {
            (p.ms % BEAT_MS) as f32 / BEAT_MS as f32
        } else {
            0.42
        };
        bones[0] = Mat4::identity();
        if flow == Flow::Waiting || flow.wet() {
            bones[1] = up(0.055);
        }
        if p.stage == Stage::Running {
            for mark in 0..=(p.beat() % 3) {
                bones[2 + mark as usize] = Mat4::translation_3d(-Vec3::unit_y() * 0.046);
            }
        }
        if flow == Flow::Waiting || (p.stage == Stage::Running && p.beat() % 3 == 1) {
            let shake = if flow == Flow::Waiting && motion {
                (t * 32.).sin() * 0.022
            } else {
                0.
            };
            bones[5] = up(shake);
        }
        if flow.wet() {
            bones[6] = Mat4::identity();
            bones[11] = Mat4::identity();
            for i in 0..2 {
                let phase = (t * 1.5 + i as f32 * 0.5).fract();
                bones[12 + i] = Mat4::translation_3d(-Vec3::unit_y() * (phase * 0.68));
            }
            for i in 0..4 {
                let age = (t + 0.24 * i as f32).fract();
                let height = if flow == Flow::Release { 0.45 } else { 0.2 };
                let side = if i % 2 == 0 { 1. } else { -1. };
                bones[7 + i] = Mat4::translation_3d(Vec3::new(
                    side * age * 0.27,
                    -age * if i < 2 { 0.5 } else { 0.17 },
                    height * 4. * age * (1. - age),
                ));
            }
        }
        self.figure
            .get_or_insert_with(|| pollen::build(r, "waiting_step", 14))
            .upload(r, pump::doorway(), Mat4::identity(), bones);
    }
}

fn line(
    p: Pulse,
    motion: bool,
    tank: Option<common::orun::tank::Tank>,
    fixed: bool,
) -> [Mat4<f32>; 16] {
    use std::f32::consts::{FRAC_PI_2, PI};
    let b = p.joint.step.branch;
    let lift = b.setting == Setting::Lift;
    let mut bones = [pollen::hidden(); 16];
    let tr = Mat4::<f32>::translation_3d;
    let pivot = Vec3::new(0.43, 0.76, 0.67);
    bones[0] = Mat4::identity();
    bones[1] = tr(pivot) * Mat4::rotation_y(if lift { PI } else { 0. }) * tr(-pivot);
    // Keep the travelling float on the line it entered. A removed tank
    // cannot draw that parcel to the other socket.
    let sink = if let Some(run) = b.last.filter(|_| b.state == State::Moving) {
        run.sink
    } else if !lift {
        Sink::Bed
    } else if let Some(t) = tank.filter(|t| t.needs_pump() || (!fixed && t.pump_link())) {
        Sink::Header {
            unit: t.id,
            head: t.plan.head() as u8,
        }
    } else if !fixed {
        return bones;
    } else {
        Sink::Cistern
    };
    let (x, y) = sink.end();
    let east = (x - 107) as f32;
    let north = (396 - y) as f32;
    // Positive world Y points north. The long straight lengths are
    // recessed. Their three glass ports have a fixed diameter.
    let start = -Vec3::unit_y();
    let elbow = start + Vec3::unit_x() * east;
    let end = elbow + Vec3::unit_y() * north;
    let stretch = |d| Mat4::scaling_3d(Vec3::new(d, 1., 1.));
    bones[2] = tr((start + elbow) * 0.5) * stretch(east);
    bones[3] = tr((elbow + end) * 0.5) * Mat4::rotation_z(FRAC_PI_2) * stretch(north.abs());
    bones[4] = tr(start);
    bones[5] = tr(elbow);
    // The last inspection port is outside the raised bed or tank.
    let port = match sink {
        Sink::Bed => elbow - Vec3::unit_x() * 2.,
        Sink::Header { .. } => end - Vec3::unit_y(),
        Sink::Cistern => end + Vec3::unit_y(),
    };
    bones[6] = tr(port);
    for i in 0..4 {
        bones[12 + i] = tr(start + Vec3::unit_x() * (0.2 * east * (i + 1) as f32));
    }
    match b.state {
        State::Moving => {
            if let Some(run) = b.last {
                let ms = if motion { p.ms } else { p.beat() * BEAT_MS };
                let distance = run.progress(ms) * sink.metres() as f32;
                for i in 0..3 {
                    let d = (distance - 0.24 * i as f32).max(0.);
                    let point = if d < 1. {
                        start * d
                    } else if d < east + 1. {
                        start + Vec3::unit_x() * (d - 1.)
                    } else {
                        elbow + Vec3::unit_y() * north.signum() * (d - 1. - east)
                    };
                    bones[7 + i] = tr(point);
                }
            }
        },
        State::Received => bones[10] = tr(port),
        State::Overflow | State::Full | State::Stalled => bones[11] = tr(port),
        _ => {},
    }
    bones
}
