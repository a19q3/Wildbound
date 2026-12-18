//! The drummer and the relief share one impact clock with positional sound.
use super::*;
use common::orun::{
    BEAT_MS,
    warning::{self, Cue, Cut, Knock, PATTERN, RETURN},
};
use common_net::msg::orun::pump::Pulse;

// The fourth beat is silent even if the player tries to strike through it.
pub(crate) fn impact(p: Pulse) -> Option<(i64, bool)> {
    let trial = p.joint.trial;
    let (at, echo) = match trial.cue(p.ms) {
        Cue::Listen if trial.cut != Cut::Uncut => return None,
        Cue::Listen | Cue::Slow => {
            let phase = p.ms.rem_euclid(PATTERN);
            let at = p.ms - phase % BEAT_MS;
            if phase >= BEAT_MS * 3 || (trial.last_ms != 0 && at <= trial.last_ms + BEAT_MS) {
                return None;
            }
            (at, false)
        },
        Cue::Wait | Cue::Tap | Cue::Quiet => (trial.last_ms, false),
        Cue::Answer => (trial.last_ms + RETURN, true),
        Cue::Fast | Cue::Fourth => return None,
    };
    (0..400).contains(&(p.ms - at)).then_some((at, echo))
}

#[derive(Default)]
pub struct Drummer {
    animal: Option<Carrier>,
    panel: Option<Carrier>,
    active: bool,
}

impl Drummer {
    // Give the keeper a clear view of the clutch and the selected fitting.
    // The short hop starts on the rebound of the third strike.
    pub fn feet(p: Pulse) -> Vec3<f32> {
        let trial = p.joint.trial;
        let age = p.ms.saturating_sub(trial.last_ms) as f32;
        let back = match trial.knock {
            Knock::Three => ((age - 230.) / 440.).clamp(0., 1.),
            Knock::Two => 0.,
            Knock::One if trial.cut != Cut::Uncut => 1. - (age / 440.).clamp(0., 1.),
            Knock::Fourth if trial.cut == Cut::Uncut => ((1100. - age) / 440.).clamp(0., 1.),
            _ => (trial.cut != Cut::Uncut) as u8 as f32,
        };
        warning::post().as_::<f32>()
            + Vec3::new(-0.96 - 0.53 * back, 0.735, -1. + 0.66 * back * (1. - back))
    }

    pub fn light(p: Pulse) -> crate::render::Light {
        let echo = p.joint.trial.cue(p.ms) == Cue::Answer;
        let colour = if echo {
            Rgb::new(0.37, 0.92, 1.)
        } else {
            Rgb::new(1., 0.73, 0.49)
        };
        let flash = impact(p).map_or(0., |(at, _)| 1. - (p.ms - at) as f32 / 400.);
        crate::render::Light::new(
            warning::post().as_::<f32>() + Vec3::new(-1.73, -0.475, 0.88),
            colour,
            2.45 + 1.58 * flash,
        )
    }

    pub fn visible(&self) -> impl Iterator<Item = &Carrier> {
        self.animal
            .iter()
            .chain(&self.panel)
            .filter(|_| self.active)
    }

    pub fn update(&mut self, r: &mut Renderer, pulse: Option<Pulse>) {
        self.active = pulse.is_some();
        let Some(p) = pulse else { return };
        let trial = p.joint.trial;
        let cue = trial.cue(p.ms);
        let tick = impact(p);
        let time = (p.ms % 120_000) as f32 * 0.001;
        let breath = (3.2 * time).sin();
        let echo = cue == Cue::Answer;
        let phase = tick.map(|(at, _)| (p.ms - at) as f32 / 400.);
        let hit = if echo { 0. } else { 1. - phase.unwrap_or(1.) };
        let listen = matches!(cue, Cue::Quiet | Cue::Answer) as u8 as f32;
        let tr = Mat4::<f32>::translation_3d;
        let pivot = |at: Vec3<f32>, m: Mat4<f32>| tr(at) * m * tr(-at);
        let root = Mat4::<f32>::rotation_z(-2.94);
        let mut bones = [pollen::hidden(); 16];
        let body = tr(Vec3::new(0., 0., 0.016 * breath - 0.062 * hit))
            * pivot(Vec3::new(0., 0., 0.42), Mat4::rotation_x(-0.18 * hit));
        bones[0] = body;
        bones[1] = body
            * pivot(
                Vec3::new(0., 0.10, 0.83),
                Mat4::rotation_y(0.26 * listen)
                    * Mat4::rotation_z(0.36 * listen)
                    * Mat4::rotation_x(0.035 * breath - 0.10 * hit),
            );
        if time.rem_euclid(3.85) > 0.11 {
            bones[7] = bones[1];
        }
        bones[2] = Mat4::identity();
        bones[3] = Mat4::identity();
        bones[4] = body
            * tr(Vec3::new(-0.092 * hit, -0.045 * hit, 0.18 * hit))
            * pivot(
                Vec3::new(-0.42, 0., 0.65),
                Mat4::rotation_x(0.22 + 2.04 * hit),
            );
        bones[5] = body * pivot(Vec3::new(0.42, 0., 0.65), Mat4::rotation_x(0.11 * breath));
        self.animal
            .get_or_insert_with(|| pollen::build(r, "wedgeknuckle", 10))
            .upload(
                r,
                Self::feet(p),
                root,
                bones.map(|b| root * Mat4::scaling_3d(Vec3::broadcast(0.932)) * b),
            );

        let mut parts = [pollen::hidden(); 16];
        let still = Mat4::identity();
        parts[0] = still;
        let lit = match trial.knock {
            Knock::One if cue != Cue::Slow => 1,
            Knock::Two if cue != Cue::Slow => 2,
            Knock::Three => 3,
            _ if hit > 0. => (p.ms.rem_euclid(PATTERN) / BEAT_MS + 1).min(3) as usize,
            _ => 0,
        };
        parts[1..1 + lit].fill(still);
        if let Some(f) = phase {
            parts[4] = tr(Vec3::new(-0.21 * f, 0., -0.83 * f * f));
        }
        if echo && p.joint.rinsed {
            parts[9] = still;
            parts[5] = tr(Vec3::new(-0.05, 0., -0.16 * (time * 4.).fract()));
        }
        match trial.cut {
            Cut::Strut => parts[6] = still,
            Cut::Groove => {
                parts[7] = still;
                if p.joint.before_groove().vent > 0 {
                    parts[8] = tr(Vec3::new(0., 0.06 * breath, -0.024 * breath));
                }
            },
            Cut::Uncut => {},
        }
        let pos = warning::post().as_::<f32>() + Vec3::new(-0.98, 0.5, -1.);
        self.panel
            .get_or_insert_with(|| pollen::build(r, "warning", 10))
            .upload(r, pos, still, parts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_drummer_and_the_shell_never_play_on_beat_four() {
        let mut p = Pulse::default();
        for n in 0..8 {
            p.ms = n * BEAT_MS;
            assert_eq!(impact(p), (n % 4 < 3).then_some((p.ms, false)));
        }
        p.joint.trial.knock = Knock::Three;
        p.joint.trial.last_ms = 2235;
        for (ms, wanted) in [
            (2300, Some((2235, false))),
            (3235, None),
            (4234, None),
            (4235, Some((4235, true))),
            (4635, None),
        ] {
            p.ms = ms;
            assert_eq!(impact(p), wanted);
        }
    }
}
