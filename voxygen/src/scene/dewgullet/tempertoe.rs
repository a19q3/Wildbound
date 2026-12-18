//! 083 Tempertoe tests the vent rail with a pair of flat hammer claws.
//! The third contact uses the same room beat as the server's valve.
use super::*;
use common_net::msg::orun::voyage::{
    Chart, Port,
    furnace::{self, Choice, Face},
};
use std::f32::consts::{PI, TAU};

#[derive(Default)]
pub struct Tempertoe {
    model: Option<Carrier>,
    active: bool,
}

#[derive(Clone, Copy)]
pub struct Tapping {
    face: Face,
    home: bool,
    phase: f32,
    beat: i64,
}

impl Tapping {
    pub fn current(chart: &Chart, ms: i64) -> Option<Self> {
        let trip = chart.passage.as_ref()?;
        (chart.port == Port::Mordane && (trip.opens..trip.closes()).contains(&ms))
            .then(|| Self::at(chart.face(), ms))
    }

    pub fn resident(
        chart: &Chart,
        ms: i64,
        kiln: common_net::msg::orun::temper::Kiln,
        ridge: bool,
    ) -> Option<Self> {
        if chart.port == Port::Orun {
            return kiln
                .smith
                .filter(|s| s.aboard.is_none())
                .map(|_| Self::smith(ms, ridge, kiln.spare));
        }
        let mut cue = Self::current(chart, ms)?;
        let voyage = chart.passage.as_ref()?.id;
        if kiln.smith.is_some_and(|s| s.aboard == Some(voyage)) {
            return Some(cue);
        }
        if kiln.taken || kiln.smith.is_some() {
            return None;
        }
        if cue.face == Face::Cut(Choice::Vent) && chart.strike.is_some_and(|s| s.voyage == voyage) {
            // Repeat the double strike until a keeper answers.
            cue.face = Face::Split;
        }
        Some(cue)
    }

    pub fn smith(ms: i64, ridge: bool, spare: bool) -> Self {
        let face = if spare {
            Face::Cut(Choice::Vent)
        } else if ridge {
            Face::Split
        } else {
            Face::Crust
        };
        Self {
            home: true,
            ..Self::at(face, ms)
        }
    }

    pub fn position(self) -> Vec3<f32> {
        if self.home {
            common::orun::sill::ridge_target() + Vec3::new(2.54, 0.32, -0.5)
        } else {
            Self::rail()
        }
    }

    pub fn at(face: Face, ms: i64) -> Self {
        let period = common::orun::BEAT_MS;
        Self {
            face,
            home: false,
            beat: furnace::beat(ms),
            phase: ms.rem_euclid(period) as f32 / period as f32,
        }
    }

    pub fn rail() -> Vec3<f32> { furnace::furnace(-16, 17) }

    fn quench(self) -> bool { self.face == Face::Split && self.beat == 3 }

    pub fn lights(self) -> [crate::render::Light; 2] {
        use crate::render::Light;
        let (colour, power) = match self.face {
            Face::Cut(Choice::Mine) => (Rgb::new(1., 0.33, 0.14), 3.8),
            Face::Cut(Choice::Vent) => (Rgb::new(0.28, 0.91, 1.), 5.2),
            _ if self.quench() => (Rgb::new(0.33, 1., 0.88), 5.8 - 2.1 * self.phase),
            _ => (Rgb::new(1., 0.78, 0.55), 3.4),
        };
        [
            Light::new(
                self.position() + Vec3::new(0.97, -1.08, 1.69),
                colour,
                power,
            ),
            Light::new(
                if self.home {
                    self.position() + Vec3::new(-0.6, -0.7, 1.1)
                } else {
                    furnace::furnace(16, 17) + Vec3::new(-1., 0., 2.2)
                },
                Rgb::new(1., 0.55, 0.24),
                3.2,
            ),
        ]
    }

    fn lift(self, side: i64) -> f32 {
        match self.face {
            Face::Cut(Choice::Mine) => 0.66,
            Face::Cut(Choice::Vent) => 0.,
            _ => {
                // Strike at each whole beat. The last quarter is the
                // downstroke of the next hammer, with a faster finish.
                let next = self.beat % 3 + 1;
                if self.phase < 0.31 || (next != side && next != 3) {
                    return 0.;
                }
                if self.phase <= 0.78 {
                    let t = (self.phase - 0.31) / 0.47;
                    return t * t * (3. - 2. * t) * 0.88;
                }
                let t = (self.phase - 0.78) / 0.22;
                (1. - t * t).max(0.) * 0.88
            },
        }
    }
}

impl Tempertoe {
    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.model.iter().filter(|_| self.active)
    }

    pub fn update(&mut self, r: &mut Renderer, cue: Option<Tapping>) {
        self.active = cue.is_some();
        let Some(cue) = cue else { return };
        let model = self
            .model
            .get_or_insert_with(|| pollen::build(r, "tempertoe", 11));
        let tr = Mat4::<f32>::translation_3d;
        let pivot = |p: Vec3<f32>, m: Mat4<f32>| tr(p) * m * tr(-p);
        let yaw = if cue.home { 2.76 } else { PI + 0.52 };
        let root = Mat4::rotation_z(yaw);
        let swing = (TAU * cue.phase).sin();
        let mut bones = [pollen::hidden(); 16];
        let body = root * Mat4::scaling_3d(Vec3::new(1., 1., 1. + 0.021 * swing));
        bones[0] = body;
        let head = match cue.face {
            Face::Cut(Choice::Mine) => 0.44,
            Face::Cut(Choice::Vent) => -0.31,
            _ if cue.quench() => -0.21 + cue.phase * 0.28,
            _ => -0.06 + 0.10 * swing,
        };
        bones[1] = body
            * pivot(
                Vec3::new(0., 0., 0.62),
                Mat4::rotation_x(head) * Mat4::rotation_z(0.1 * swing),
            );
        let fan = if cue.quench() {
            0.59
        } else if cue.face == Face::Cut(Choice::Mine) {
            -0.28
        } else {
            0.09
        };
        bones[4] = body * pivot(Vec3::new(0., -0.22, 0.84), Mat4::rotation_x(0.11 * swing));
        for (i, side) in [-1., 1.].into_iter().enumerate() {
            bones[2 + i] = root
                * pivot(
                    Vec3::new(0.356 * side, -0.08, 0.51),
                    Mat4::rotation_x(cue.lift(i as i64 + 1)),
                );
            bones[5 + i] = body
                * pivot(
                    Vec3::new(0.216 * side, -0.22, 0.84),
                    Mat4::rotation_y(side * (fan + 0.08 * swing)),
                );
            if cue.quench() || cue.face == Face::Cut(Choice::Vent) {
                bones[7 + i] = bones[2 + i];
            }
        }
        if cue.quench() && cue.phase < 0.54 {
            let t = cue.phase;
            bones[9] = root * tr(Vec3::new(0., 0., 2.8 * t - 4.9 * t * t));
        }
        if cue.home && cue.face == Face::Cut(Choice::Vent) {
            bones[10] = root;
        }
        model.upload(r, cue.position(), root, bones);
    }
}

#[test]
fn both_hammers_drop_on_the_same_beat_as_the_vent() {
    use common::uuid::Uuid;
    use common_net::msg::orun::voyage::{Passage, furnace::Strike};
    let id = Uuid::new_v4();
    let mut chart = Chart {
        port: Port::Mordane,
        passage: Some(Passage {
            id,
            encounter: 1,
            opens: 0,
            packages: [[0; 32], furnace::package()],
            crew: Vec::new(),
            flooded: false,
            span: None,
            deck: None,
        }),
        strike: Some(Strike {
            voyage: id,
            encounter: 1,
            keeper: id,
            active_ms: 0,
            revision: 1,
            finish: None,
        }),
        ..Default::default()
    };
    for ms in 0..=6000 {
        let cue = Tapping::current(&chart, ms).unwrap();
        assert_eq!(cue.quench(), chart.can_strike(ms, Some(Choice::Vent)));
        if ms % 1000 == 0 {
            assert_eq!((cue.lift(1), cue.lift(2)), (0., 0.));
        }
    }
    let lead = Tapping::current(&chart, 1775).unwrap();
    assert!(lead.lift(1) > 0.86 && lead.lift(2) > 0.86);
    for choice in [Choice::Mine, Choice::Vent] {
        assert!(!Tapping::at(Face::Cut(choice), 2000).quench());
    }
    assert!(Tapping::current(&chart, chart.passage.as_ref().unwrap().closes()).is_none());
    use common_net::msg::orun::temper::{Kiln, Smith};
    let mut kiln = Kiln {
        taken: true,
        ..Default::default()
    };
    assert!(Tapping::resident(&chart, 2000, kiln, false).is_none());
    kiln.smith = Some(Smith {
        id,
        keeper: id,
        forged: 0,
        aboard: Some(id),
    });
    assert_eq!(
        Tapping::resident(&chart, 2000, kiln, false)
            .unwrap()
            .position(),
        Tapping::rail()
    );
    chart.port = Port::Orun;
    assert!(Tapping::resident(&chart, 2000, kiln, false).is_none());
    kiln.smith.as_mut().unwrap().aboard = None;
    let smith = Tapping::resident(&chart, 2000, kiln, true).unwrap();
    assert!(smith.quench());
    for ridge in [true, false] {
        let mut joint = common_net::msg::orun::pump::Joint::default();
        joint.bank.ridge = ridge;
        for p in super::ChannelFigures::positions(joint) {
            assert!(smith.position().distance(p) > 1.5);
        }
    }
    kiln.spare = true;
    assert!(
        !Tapping::resident(&chart, 2000, kiln, true)
            .unwrap()
            .quench()
    );
    chart.port = Port::Pelagos;
    assert!(Tapping::current(&chart, 2000).is_none());
}
