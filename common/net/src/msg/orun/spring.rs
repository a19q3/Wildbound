//! Three ways to read one spring. A lead still needs a visit to the wet bank.
use common::{
    orun,
    terrain::{Block, BlockKind},
};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const STOPS: [u8; 5] = [0, 5, 10, 14, 18];
pub const FINISH: u8 = 4;
pub const SWIM: u8 = 120;
pub const SOURCE: Vec3<i32> = Vec3::new(198, 134, 35);

/// East approach along the firm strip north of the spring.
pub fn track(step: u8) -> Vec3<f32> {
    let x = 216 - i32::from(step.min(STOPS[FINISH as usize]));
    let z = match x {
        214.. => 39,
        207.. => 38,
        202.. => 37,
        _ => 36,
    };
    orun::feet(Vec3::new(x, 133, z))
}

pub fn source() -> Vec3<f32> { orun::feet(SOURCE) + Vec3::unit_z() }
pub fn lens() -> Vec3<f32> { orun::feet(Vec3::new(205, 136, 37)) }
pub fn shore() -> Vec3<f32> { orun::feet(Vec3::new(200, 136, 36)) }
pub fn sight() -> Vec3<f32> { orun::feet(Vec3::new(209, 137, 38)) }
pub fn bank() -> Vec3<f32> { track(STOPS[FINISH as usize]) }

/// Share the sight between the drawn brass marks and the obstruction test.
pub fn bearing(t: f32) -> Vec3<f32> {
    let eye = sight() + Vec3::unit_z() * 1.4;
    let aim = source() + Vec3::unit_z() * 0.34;
    eye + (aim - eye) * t
}

#[derive(Debug, Copy, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Glass {
    #[default]
    Fog,
    Clear,
    Aligned,
}

#[derive(Debug, Copy, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Survey {
    pub stops: u8,
    /// Zero means undisturbed. Count active night ticks from one.
    pub swim: u8,
    pub glass: Glass,
    pub charted: bool,
}

#[derive(Debug, Copy, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum Find {
    Listen(u8),
    Wake,
    Polish,
    Align,
    Chart,
}

impl Find {
    pub fn species(self) -> &'static str {
        match self {
            Self::Listen(_) => "022",
            Self::Wake => "033",
            Self::Polish | Self::Align => "034",
            Self::Chart => "001",
        }
    }

    pub fn event(self) -> &'static str {
        match self {
            Self::Listen(_) => "listen",
            Self::Wake => "wake",
            Self::Polish => "polish",
            Self::Align => "align",
            Self::Chart => "chart",
        }
    }

    pub fn point(self) -> Vec3<f32> {
        match self {
            Self::Listen(i) => track(STOPS[usize::from(i.min(FINISH))]),
            Self::Wake => shore(),
            Self::Polish => lens(),
            Self::Align => sight(),
            Self::Chart => bank(),
        }
    }

    pub fn near(self, pos: Vec3<f32>) -> bool {
        let radius = match self {
            Self::Align => 0.74,
            Self::Chart => 1.05,
            _ => 1.45,
        };
        self.point().distance(pos) <= radius
    }

    pub fn at(pos: Vec3<f32>) -> Option<Self> {
        (0..FINISH)
            .map(Self::Listen)
            .chain([Self::Wake, Self::Polish, Self::Align, Self::Chart])
            .find(|p| p.near(pos))
    }

    /// Read the loaded cells on both peers. Missing chunks give no evidence.
    pub fn supported(self, get: impl Fn(Vec3<i32>) -> Option<Block>) -> bool {
        let clear = |p| get(p).is_some_and(|b| !b.is_solid() && !b.kind().is_liquid());
        let firm = |pos: Vec3<f32>| {
            let p = pos.floor().as_::<i32>();
            get(p - Vec3::unit_z()).is_some_and(|b| b.is_solid() && !b.kind().is_liquid())
                && clear(p)
                && clear(p + Vec3::unit_z())
        };
        let wet = |pos: Vec3<f32>| {
            let p = pos.floor().as_::<i32>();
            get(p - Vec3::unit_z()).is_some_and(|b| b.kind() == BlockKind::Water) && clear(p)
        };
        if !firm(self.point()) {
            return false;
        }
        match self {
            Self::Listen(i) if i < FINISH => {
                (STOPS[i as usize]..=STOPS[i as usize + 1]).all(|s| firm(track(s)))
            },
            Self::Listen(_) => false,
            Self::Wake => {
                [
                    Vec3::new(199, 136, 36),
                    Vec3::new(199, 135, 36),
                    Vec3::new(198, 135, 36),
                ]
                .into_iter()
                .all(|p| wet(orun::feet(p)))
                    && wet(source())
            },
            Self::Polish => true,
            Self::Align => {
                firm(lens())
                    && wet(source())
                    && (0..=48).all(|i| {
                        let p = bearing(i as f32 / 48.);
                        clear(p.floor().as_::<i32>())
                    })
            },
            Self::Chart => wet(source()),
        }
    }
}

impl Survey {
    pub fn clues(self) -> u8 {
        u8::from(self.stops == FINISH)
            + u8::from(self.swim == SWIM + 1)
            + u8::from(self.glass == Glass::Aligned)
    }

    pub fn valid(self) -> bool {
        self.stops <= FINISH && self.swim <= SWIM + 1 && (!self.charted || self.clues() > 0)
    }

    pub fn tick(&mut self, night: bool) -> bool {
        if night && (1..=SWIM).contains(&self.swim) {
            self.swim += 1;
            return self.swim == SWIM + 1;
        }
        false
    }

    pub fn allows(self, job: Find, night: bool, pods: u8) -> bool {
        match job {
            Find::Listen(i) => i < FINISH && self.stops == i,
            Find::Wake => night && self.swim == 0,
            Find::Polish => self.glass == Glass::Fog && pods > 0,
            Find::Align => self.glass == Glass::Clear,
            Find::Chart => !self.charted && self.clues() > 0,
        }
    }

    pub fn apply(&mut self, job: Find, night: bool, pods: &mut u8) -> Option<()> {
        if !self.allows(job, night, *pods) {
            return None;
        }
        match job {
            Find::Listen(_) => self.stops += 1,
            Find::Wake => self.swim = 1,
            Find::Polish => {
                *pods -= 1;
                self.glass = Glass::Clear;
            },
            Find::Align => self.glass = Glass::Aligned,
            Find::Chart => self.charted = true,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::{Find::*, *};
    #[test]
    fn each_lead_reaches_the_same_bank_without_granting_stock() {
        for first in [Listen(0), Wake, Polish] {
            let mut s = Survey::default();
            let mut pods = 1;
            assert!(s.apply(Chart, true, &mut pods).is_none());
            assert!(s.apply(Wake, false, &mut pods).is_none());
            assert!(s.apply(Align, true, &mut pods).is_none());
            assert!(s.apply(Listen(1), true, &mut pods).is_none());
            s.apply(first, true, &mut pods).unwrap();
            assert!(s.apply(first, true, &mut pods).is_none());
            match first {
                Listen(_) => {
                    for i in 1..FINISH {
                        s.apply(Listen(i), true, &mut pods).unwrap();
                    }
                },
                Wake => {
                    for _ in 0..SWIM - 1 {
                        assert!(!s.tick(true));
                    }
                    for _ in 0..SWIM {
                        assert!(!s.tick(false));
                    }
                    assert_eq!(s.clues(), 0);
                    assert!(s.tick(true));
                    assert!(!s.tick(true));
                },
                Polish => s.apply(Align, true, &mut pods).unwrap(),
                _ => unreachable!(),
            }
            assert_eq!(s.clues(), 1);
            assert_eq!(pods, u8::from(first != Polish));
            s.apply(Chart, false, &mut pods).unwrap();
            assert!(s.valid() && s.charted);
            assert!(s.apply(Chart, true, &mut pods).is_none());
        }
    }

    #[test]
    fn unsafe_footing_and_a_missing_pool_leave_no_sign() {
        let air = Block::empty();
        let rock = Block::new(BlockKind::Rock, vek::Rgb::new(80, 81, 82));
        let mut cells = std::collections::HashSet::new();
        for i in 0..=18 {
            cells.insert(track(i).floor().as_::<i32>() - Vec3::unit_z());
        }
        let get = |p| Some(if cells.contains(&p) { rock } else { air });
        assert!(Listen(0).supported(get));
        assert!(!Listen(u8::MAX).supported(get));
        assert!(!Chart.supported(get));
        assert!(
            !Listen(0).supported(|p| if p.x == track(2).x.floor() as i32 {
                None
            } else {
                get(p)
            })
        );
        assert!(
            !Survey {
                charted: true,
                ..Default::default()
            }
            .valid()
        );
    }
}
