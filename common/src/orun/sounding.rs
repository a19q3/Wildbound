//! A listening head and timber shoe share the permanent southwest jamb.
//! Derive each sounding from the current openings, including old excavations.
use super::{
    gallery,
    sill::{self, Task},
    warning::Trial,
};
use serde::{Deserialize, Serialize};
use vek::Vec3;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum Head {
    #[default]
    Bare,
    Cast,
    Traced,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rack {
    pub head: Head,
    pub shored: bool,
}

pub fn timber(high: bool) -> Vec3<i32> {
    gallery::cell(8).unwrap() - Vec3::unit_y() + Vec3::unit_z() * i32::from(high)
}

pub fn target(task: Task) -> Vec3<f32> {
    timber(matches!(task, Task::CastHead | Task::TraceHead)).as_() + Vec3::broadcast(0.5)
}

impl Rack {
    pub fn action(self, high: bool, taught: bool, sneak: bool) -> Option<Task> {
        match (high, sneak) {
            (true, false) if self.head == Head::Bare => Some(if taught {
                Task::TraceHead
            } else {
                Task::CastHead
            }),
            (false, false) if !self.shored => Some(Task::Shore),
            (false, true) if self.shored => Some(Task::Unshore),
            _ => None,
        }
    }

    pub fn fit(&mut self, task: Task, taught: bool) -> bool {
        match task {
            Task::TraceHead if self.head == Head::Bare && taught => self.head = Head::Traced,
            Task::CastHead if self.head == Head::Bare && !taught => self.head = Head::Cast,
            Task::Shore if !self.shored => self.shored = true,
            Task::Unshore if self.shored => self.shored = false,
            _ => return false,
        }
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Living,
    Pillar,
    Hollow,
    Solid,
    Open,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    pub tone: Tone,
    pub load: u8,
    pub after: u8,
    pub clearance: u8,
}

// Four positions along the buried service walk. A mark disappears only when
// both the boot and shoulder cells are clear. The third course is optional.
pub fn passage(mask: u64) -> u8 {
    (0..4).fold(0, |bits, x| {
        let clear = gallery::is_open(mask, 4 + x) && gallery::is_open(mask, 16 + x);
        bits | (u8::from(clear) << x)
    })
}

pub fn read(mask: u64, trial: Trial, index: u8) -> Option<Reading> {
    let open = gallery::is_open(mask, index);
    let next = gallery::Edit { index, dig: !open }.apply(mask)?;
    let tone = match index {
        _ if open => Tone::Open,
        sill::SILL => Tone::Living,
        4..=7 | 16..=19 => Tone::Hollow,
        _ if (1..=3).contains(&(index % 12)) => Tone::Pillar,
        _ => Tone::Solid,
    };
    Some(Reading {
        tone,
        load: trial.load(sill::rib_load(mask)),
        after: trial.load(sill::rib_load(next)),
        clearance: passage(mask),
    })
}

#[cfg(test)]
mod tests {
    use super::{super::warning::Cut, *};

    #[test]
    fn reveal_matches_the_actual_tunnel_and_both_bearing_methods() {
        let mut trial = Trial::default();
        let mut mask = 0;
        for index in [4, 5, 6, 7, 16, 17, 18, 19] {
            let r = read(mask, trial, index).unwrap();
            assert_eq!(r.tone, Tone::Hollow);
            assert_ne!(r.clearance, 15);
            mask |= 1 << index;
        }
        assert_eq!(passage(mask), 15);
        assert_eq!(passage(mask ^ (1 << 17)), 13);
        assert_eq!(read(mask, trial, 2).unwrap().tone, Tone::Living);
        assert_eq!(read(mask, trial, 14).unwrap().tone, Tone::Pillar);
        assert_eq!(read(mask, trial, 8).unwrap().tone, Tone::Solid);
        assert!(read(mask, trial, 36).is_none());
        assert!(read(mask | (1 << 45), trial, 2).is_none());
        let weak = mask | (1 << 1) | (1 << 2);
        let r = read(weak, trial, 3).unwrap();
        assert_eq!((r.load, r.after), (3, 6));
        trial.rack.shored = true;
        assert_eq!(read(weak, trial, 3).unwrap().after, 5);
        trial.cut = Cut::Strut;
        assert_eq!(read(weak, trial, 3).unwrap().after, 5);
        let r = read(weak | (1 << 3), trial, 3).unwrap();
        assert_eq!((r.tone, r.load, r.after), (Tone::Open, 5, 2));
    }
}
