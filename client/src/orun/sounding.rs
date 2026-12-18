//! A strike is a local reading of the same room geometry the server will edit.
//! No editing grant is necessary to point out a route to another keeper.
use super::{Client, Layer, Vec3};
use common::orun::{
    gallery, sill,
    sounding::{self, Head, Rack, Reading},
    warning::Trial,
};
use common_net::msg::orun::voyage::Port;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Practice,
    Support,
    Rock(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Strike {
    pub face: Face,
    pub mask: u64,
    pub rack: Rack,
    pub reading: Reading,
    epoch: i64,
}

impl Strike {
    pub fn point(self) -> Vec3<f32> {
        let cell = match self.face {
            Face::Practice => sounding::timber(true),
            Face::Support => sounding::timber(false),
            Face::Rock(i) => gallery::cell(i).unwrap(),
        };
        cell.as_::<f32>() + Vec3::broadcast(0.5)
    }

    /// Preview a committed wall or a recorded room without sending an edit.
    pub fn new(epoch: i64, mask: u64, trial: Trial, face: Face) -> Option<Self> {
        let rack = trial.rack;
        let mut reading = match face {
            Face::Rock(_) if rack.head == Head::Bare => return None,
            Face::Rock(i) => sounding::read(mask, trial, i)?,
            Face::Practice | Face::Support => sounding::read(mask, trial, 4)?,
        };
        if face == Face::Support {
            let mut next = trial;
            next.rack.shored = !rack.shored;
            reading.after = next.load(sill::rib_load(mask));
        }
        Some(Self {
            face,
            mask,
            rack,
            reading,
            epoch,
        })
    }
}

impl Client {
    pub(super) fn at_rack(&self, hit: Vec3<i32>) -> Option<bool> {
        let high = hit == sounding::timber(true);
        if !high && hit != sounding::timber(false) {
            return None;
        }
        let point = hit.as_::<f32>() + Vec3::broadcast(0.5);
        (self.position()?.x < point.x - 0.5 && self.in_reach(point)).then_some(high)
    }

    pub fn sound_target(&self, hit: Vec3<i32>, edit: Option<gallery::Edit>) -> Option<Strike> {
        let face = match self.at_rack(hit) {
            Some(true) => Face::Practice,
            Some(false) => Face::Support,
            None => Face::Rock(edit?.index),
        };
        self.sound_face(face)
    }

    pub fn sound_face(&self, face: Face) -> Option<Strike> {
        if self.orun_chart.port != Port::Orun || self.is_dead() {
            return None;
        }
        let state = self.orun?;
        let index = match face {
            Face::Rock(i) => i,
            _ => sill::SILL,
        };
        if !self.orun_sync.ready(Layer::Gallery(index), &state) {
            return None;
        }
        let strike = Strike::new(
            state.epoch,
            state.gallery,
            self.orun_pulse()?.joint.trial,
            face,
        )?;
        self.in_reach(strike.point()).then_some(strike)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun::{sill::Task, sounding::Tone, warning::Cut};

    #[test]
    fn a_rubbing_works_before_fitting_and_a_brace_previews_both_directions() {
        let mut trial = Trial::default();
        let mask = 14;
        let hear = |t, face| Strike::new(2, mask, t, face).unwrap().reading;
        assert!(Strike::new(2, mask, trial, Face::Rock(4)).is_none());
        assert_eq!(hear(trial, Face::Practice).tone, Tone::Hollow);
        assert_eq!(hear(trial, Face::Support).after, 5);
        assert!(trial.rack.fit(Task::Shore, false));
        assert_eq!(hear(trial, Face::Support).after, 6);
        assert!(trial.rack.fit(Task::CastHead, false));
        assert_eq!(hear(trial, Face::Rock(2)).tone, Tone::Open);
        trial.cut = Cut::Strut;
        assert_eq!(hear(trial, Face::Support).after, 5);
    }
}
