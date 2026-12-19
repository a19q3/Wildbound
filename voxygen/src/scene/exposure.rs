//! Live exposure reacts to an opaque roof. A moving cloud or the shadow
//! of an Ancient cannot trick the camera into cancelling the loss of sun.
use vek::Vec3;

#[derive(Default)]
pub(super) struct Shelter {
    stops: f32,
}

impl Shelter {
    pub(super) fn update(
        &mut self,
        setting: f32,
        dt: f32,
        enabled: bool,
        eye: Vec3<f32>,
        opaque: impl Fn(Vec3<i32>) -> bool,
    ) -> f32 {
        if !enabled
            || !eye
                .into_array()
                .into_iter()
                .all(|v| v.is_finite() && v.abs() < 1.0e8)
            || !dt.is_finite()
        {
            self.stops = 0.;
            return setting;
        }
        let at = eye.map(|x| x.floor() as i32);
        let rays = [
            Vec3::zero(),
            Vec3::unit_x(),
            -Vec3::unit_x(),
            Vec3::unit_y(),
            -Vec3::unit_y(),
        ];
        let covered = rays
            .into_iter()
            .filter(|d| (1..=6).any(|z| opaque(at + *d + Vec3::unit_z() * z)))
            .count();
        let target = (covered as f32 - 1.).max(0.) * 0.075;
        let step = dt.clamp(0., 0.1);
        self.stops += (target - self.stops).clamp(-0.5 * step, 0.25 * step);
        // The shader keeps a one-unit offset on the exposure slider.
        (setting + 1.) * self.stops.exp2() - 1.
    }
}

#[test]
fn a_doorway_limits_both_speed_and_range_and_respects_fixed_exposure() {
    let mut state = Shelter::default();
    let eye = Vec3::new(1000.25, 1000.8, 187.5);
    let roof = |p: Vec3<i32>| p.z == 189;
    let first = state.update(1., 2., true, eye, roof);
    assert!((1.0..1.04).contains(&first));
    for _ in 0..120 {
        state.update(1., 1. / 60., true, eye, roof);
    }
    assert!((state.stops - 0.3).abs() < 0.0001);
    let exiting = state.update(1., 0.1, true, eye, |_| false);
    assert!(exiting > first && exiting < 1.47);
    assert_eq!(state.update(0.75, 1., false, eye, roof), 0.75);
    assert_eq!(state.update(1., 1., true, eye, |p| p.x == 1001), 1.);
}
