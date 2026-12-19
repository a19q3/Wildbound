//! The low bank is the pivot. Every rise takes one tread, then the
//! landing crosses open ground on spaced supports. The far end always bears.
use super::{LIMIT, Outcome, Part, Sheet, Tile, Uuid};
use serde::{Deserialize, Serialize};
use vek::Vec3;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Span {
    pub length: u8,
    pub rise: u8,
    pub spacing: u8,
    /// Substitute a two-soil footing for the bottom board of each raised
    /// support.
    pub footings: bool,
}

impl Default for Span {
    fn default() -> Self {
        Self {
            length: 5,
            rise: 1,
            spacing: 3,
            footings: false,
        }
    }
}

impl Span {
    pub const MAX: u8 = 9;
    pub const MAX_RISE: u8 = 2;
    // A floor needs a neighbour at its own height. A wider gap would
    // leave a floating middle board that no build order could install.
    pub const MAX_SPACING: u8 = 3;
    pub const MIN: u8 = 3;

    pub fn compile(self, author: Uuid) -> Result<Sheet, Outcome> {
        use Tile::*;
        if !(Self::MIN..=Self::MAX).contains(&self.length)
            || self.rise > Self::MAX_RISE
            || !(1..=Self::MAX_SPACING).contains(&self.spacing)
            || (self.footings && self.rise == 0)
        {
            return Err(Outcome::PlanLimit);
        }
        let mut parts = [None; LIMIT];
        let mut slots = parts.iter_mut();
        let mut add = |x: u8, z: u8, tile| {
            *slots.next().ok_or(Outcome::PlanLimit)? = Some(Part {
                offset: Vec3::new(x as i8, 0, z as i8),
                tile,
            });
            Ok::<_, Outcome>(())
        };
        let bearing =
            |x: u8| x <= self.rise || x == self.length - 1 || (x - self.rise) % self.spacing == 0;
        // No wire field can request another type of part. Install all
        // supports first so either end can carry a board over a two-cell gap.
        for x in (0..self.length).filter(|&x| bearing(x)) {
            let height = x.min(self.rise);
            for z in 0..height {
                add(
                    x,
                    z,
                    if self.footings && z == 0 {
                        Footing
                    } else {
                        Post
                    },
                )?;
            }
            add(x, height, if height == 0 { Post } else { Stair })?;
        }
        for x in (0..self.length).filter(|&x| !bearing(x)) {
            add(x, self.rise, Floor)?;
        }
        Ok(Sheet {
            format: 2,
            author,
            parts,
            pin: None,
            span: Some(self),
            landing: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{
        super::{Request, Site, bill},
        *,
    };
    use crate::orun::work::Bill;
    use sha2::{Digest, Sha256};
    use std::collections::{HashMap, HashSet};

    fn site(turn: u8) -> Site {
        Site {
            anchor: crate::orun::world(vek::Vec2::new(160, 323)).with_z(49),
            turn,
        }
    }

    #[test]
    fn every_variant_can_be_fitted_in_order_on_level_ground() {
        let author = Uuid::from_u128(1);
        let mut hashes = HashSet::new();
        for length in Span::MIN..=Span::MAX {
            for rise in 0..=Span::MAX_RISE {
                for spacing in 1..=Span::MAX_SPACING {
                    for footings in [false, true] {
                        if footings && rise == 0 {
                            continue;
                        }
                        let design = Span {
                            length,
                            rise,
                            spacing,
                            footings,
                        };
                        for turn in 0..4 {
                            let site = site(turn);
                            let sheet =
                                Sheet::project(None, author, Request::Span { site, design })
                                    .unwrap();
                            assert!(sheet.valid());
                            let mut h = Sha256::new();
                            Request::Span { site, design }.digest(&mut h);
                            assert!(hashes.insert(h.finalize()));
                            let mut installed = HashMap::new();
                            let cost = bill(sheet.edits(site));
                            let mut stock = cost;
                            for e in sheet.edits(site) {
                                let (_, d) = e
                                    .quote(stock, None, |p| installed.get(&p).copied())
                                    .unwrap();
                                assert!(installed.insert(e.pos, e.tile).is_none());
                                stock.boards += d.boards;
                                stock.fill += d.fill;
                            }
                            assert_eq!(stock, Bill::default());
                            assert_eq!(cost.boards + cost.fill / 2, sheet.len() as i64);
                            let dir = [
                                Vec3::unit_x(),
                                Vec3::unit_y(),
                                -Vec3::unit_x(),
                                -Vec3::unit_y(),
                            ][turn as usize];
                            for x in 0..length {
                                let p = site.anchor
                                    + dir * i32::from(x)
                                    + Vec3::unit_z() * i32::from(x.min(rise));
                                assert!(matches!(
                                    installed[&p],
                                    Tile::Post | Tile::Stair | Tile::Floor
                                ));
                                assert!(!installed.contains_key(&(p + Vec3::unit_z())));
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(hashes.len(), 420);
    }

    #[test]
    fn only_canonical_drawings_can_resume() {
        let author = Uuid::from_u128(1);
        let spec = Span::default();
        let site = site(0);
        for bad in [
            Span { length: 2, ..spec },
            Span {
                length: u8::MAX,
                ..spec
            },
            Span { rise: 3, ..spec },
            Span { spacing: 0, ..spec },
            Span { spacing: 4, ..spec },
            Span {
                rise: 0,
                footings: true,
                ..spec
            },
        ] {
            assert_eq!(bad.compile(author), Err(Outcome::PlanLimit));
        }
        let mut sheet = Sheet::project(None, author, Request::Span { site, design: spec }).unwrap();
        assert_eq!(
            Sheet::project(Some(sheet), author, Request::Span { site, design: spec }),
            Err(Outcome::PlanActive)
        );
        sheet.parts.swap(0, 1);
        assert!(!sheet.valid());
        sheet.parts.swap(0, 1);
        sheet.parts[0].as_mut().unwrap().tile = Tile::Bench;
        assert!(!sheet.valid());
        let old = Sheet::trace(author, site.anchor, site.anchor, |_| Some(Tile::Post)).unwrap();
        let mut wire = serde_json::to_value(old).unwrap();
        wire.as_object_mut().unwrap().remove("span");
        let restored: Sheet = serde_json::from_value(wire).unwrap();
        assert_eq!(restored, old);
        assert!(restored.valid());
    }
}
