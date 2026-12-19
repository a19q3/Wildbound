//! A bench is the pivot. The walk extends behind it, leaving both
//! cells ahead clear for timber. Mirror the frame to free the other turn.
use super::{LIMIT, Outcome, Part, Sheet, Tile, Uuid};
use serde::{Deserialize, Serialize};
use vek::Vec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Landing {
    pub length: u8,
    pub mirror: bool,
    pub masonry: bool,
}

impl Default for Landing {
    fn default() -> Self {
        Self {
            length: 2,
            mirror: false,
            masonry: false,
        }
    }
}

impl Landing {
    pub const MAX: u8 = super::SIDE as u8 - 1;

    pub fn compile(self, author: Uuid) -> Result<Sheet, Outcome> {
        use Tile::*;
        if self.length > Self::MAX {
            return Err(Outcome::PlanLimit);
        }
        let mut parts = [None; LIMIT];
        let mut slots = parts.iter_mut();
        let mut add = |x, y, z, tile| {
            *slots.next().ok_or(Outcome::PlanLimit)? = Some(Part {
                offset: Vec3::new(x, y, z),
                tile,
            });
            Ok::<_, Outcome>(())
        };
        // Install the structural parts before the hand-fitted machine.
        // Keep indices independent of facing and mirror so a carried
        // load always names the same part after a reload.
        let side = if self.mirror { -1 } else { 1 };
        for y in [side, 2 * side] {
            add(0, y, 0, if self.masonry { Footing } else { Post })?;
            add(0, y, 1, if self.masonry { Pier } else { Post })?;
        }
        for y in [side, 0] {
            add(0, y, 2, if self.masonry { Roof } else { Panel })?;
        }
        for i in 1..=self.length {
            add(-(i as i8), 0, 0, Footing)?;
            add(-(i as i8), 0, 1, Deck)?;
        }
        add(0, 0, 0, Bench)?;
        Ok(Sheet {
            format: 3,
            author,
            parts,
            pin: None,
            span: None,
            landing: Some(self),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{Request, Site, bill},
        *,
    };
    use crate::orun::{
        crew::Assembly,
        work::{Bill, sheltered},
    };
    use sha2::{Digest, Sha256};
    use std::collections::{HashMap, HashSet};

    #[test]
    fn every_landing_is_buildable_and_leaves_feed_and_turning_space() {
        let author = Uuid::from_u128(9);
        let anchor = crate::orun::world(vek::Vec2::new(124, 385)).with_z(49);
        let mut hashes = HashSet::new();
        for length in 0..=Landing::MAX {
            for masonry in [false, true] {
                for mirror in [false, true] {
                    for turn in 0..4 {
                        let site = Site { anchor, turn };
                        let design = Landing {
                            length,
                            mirror,
                            masonry,
                        };
                        let req = Request::Landing { site, design };
                        let mut hash = Sha256::new();
                        req.digest(&mut hash);
                        assert!(hashes.insert(hash.finalize()));
                        let sheet = Sheet::project(None, author, req).unwrap();
                        assert!(sheet.valid());
                        assert_eq!(sheet.len(), 7 + 2 * length as usize);
                        let crew = Assembly {
                            remaining: u32::MAX,
                            load: None,
                            supply: None,
                        };
                        assert_eq!(crew.parts(&sheet).count(), sheet.len() - 1);
                        let mut installed = HashMap::new();
                        let mut stock = bill(sheet.edits(site));
                        for e in sheet.edits(site) {
                            let (_, d) = e
                                .quote(stock, None, |p| installed.get(&p).copied())
                                .unwrap();
                            assert_eq!(d, -e.tile.cost());
                            assert!(installed.insert(e.pos, e.tile).is_none());
                            stock.fill += d.fill;
                            stock.logs += d.logs;
                            stock.boards += d.boards;
                            stock.cord += d.cord;
                            stock.bricks += d.bricks;
                            stock.shingles += d.shingles;
                        }
                        assert_eq!(stock, Bill::default());
                        assert_eq!(installed[&anchor], Tile::Bench);
                        assert!(sheltered(anchor, |p| installed.get(&p).copied()));
                    }
                }
            }
        }
        assert_eq!(hashes.len(), 96);
    }

    #[test]
    fn only_the_compiled_house_and_one_design_can_resume() {
        let author = Uuid::from_u128(7);
        let d = Landing::default();
        assert_eq!(
            (Landing { length: 255, ..d }).compile(author),
            Err(Outcome::PlanLimit)
        );
        let mut sheet = d.compile(author).unwrap();
        sheet.parts.swap(0, 1);
        assert!(!sheet.valid());
        sheet.parts.swap(0, 1);
        sheet.span = Some(super::super::Span::default());
        assert!(!sheet.valid());
        sheet.span = None;
        sheet.landing = None;
        assert!(!sheet.valid());
    }
}
