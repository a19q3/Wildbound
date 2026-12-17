//! Server interest for a single actor. Only simulation positions count.
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Band {
    #[default]
    Live,
    Nearby,
    Distant,
    Scheduled,
}

impl Band {
    fn at(distance: f32) -> Self {
        if distance < 30. {
            Self::Live
        } else if distance < 80. {
            Self::Nearby
        } else if distance < 180. {
            Self::Distant
        } else {
            Self::Scheduled
        }
    }
}

/// A closer player takes priority immediately. A player walking along a
/// boundary must leave the buffer for two seconds to reduce detail.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Interest {
    pub band: Band,
    candidate: Band,
    since: u64,
}

impl Interest {
    pub fn update(&mut self, nearest: Option<f32>, tick: u64, hz: u64) -> bool {
        let d = nearest.unwrap_or(f32::INFINITY);
        let close = Band::at(d);
        let far = Band::at(d - 5.);
        let old = self.band;
        if close < old {
            self.band = close;
        } else if far > old {
            if far != self.candidate {
                self.since = tick;
                self.candidate = far;
            }
            if tick.saturating_sub(self.since) < 2 * hz {
                return false;
            }
            self.band = far;
        }
        self.candidate = self.band;
        self.band != old
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_the_nearest_observer_across_jitter_and_absence() {
        let mut i = Interest::default();
        for t in 0..200 {
            let d = if t % 2 == 1 { [260., 34.] } else { [36., 240.] };
            assert!(!i.update(d.into_iter().min_by(f32::total_cmp), t, 30));
        }
        for t in 200..260 {
            assert!(!i.update(Some(35.), t, 30));
        }
        assert!(i.update(Some(35.), 260, 30));
        assert_eq!(i.band, Band::Nearby);
        assert!(!i.update(Some(84.), 400, 30));
        assert!(!i.update(Some(85.), 410, 30));
        assert!(i.update(Some(85.), 470, 30));
        assert_eq!(i.band, Band::Distant);
        assert!(!i.update(None, 471, 30));
        assert!(i.update(None, 531, 30));
        assert_eq!(i.band, Band::Scheduled);
        assert!(!i.update(Some(180.), 540, 30));
        assert!(i.update(Some(80.), 541, 30));
        assert!(i.update(Some(30.), 542, 30));
        assert!(i.update(Some(29.9), 543, 30));
        assert_eq!(i.band, Band::Live);
    }
}
