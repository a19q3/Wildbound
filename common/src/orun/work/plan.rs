//! A drawing carries only relative parts. A pin is a shared projection,
//! never a claim on terrain, a grant, a storage cell or paid cargo.
use super::{Bill, Edit, Outcome, Tile, in_bounds, reserved};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use vek::Vec3;

mod landing;
mod span;
mod supplies;
pub use landing::Landing;
pub use span::Span;
pub use supplies::Supplies;

type Cell = Vec3<i32>;
pub const LIMIT: usize = 32;
pub const SIDE: i32 = 6;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Site {
    pub anchor: Cell,
    pub turn: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Request {
    Trace { first: Cell, last: Cell },
    Pin(Site),
    Lift,
    Span { site: Site, design: Span },
    Landing { site: Site, design: Landing },
}

impl Request {
    pub fn digest(self, h: &mut Sha256) {
        h.update(b"orun.drawing.v1");
        let cell = |p: Cell| p.into_array().map(i32::to_le_bytes).concat();
        match self {
            Self::Trace { first, last } => {
                h.update([0]);
                h.update(cell(first));
                h.update(cell(last));
            },
            Self::Pin(site) => {
                h.update([1, site.turn]);
                h.update(cell(site.anchor));
            },
            Self::Lift => h.update([2]),
            Self::Landing { site, design } => {
                h.update([
                    4,
                    site.turn,
                    design.length,
                    u8::from(design.mirror),
                    u8::from(design.masonry),
                ]);
                h.update(cell(site.anchor));
            },
            Self::Span { site, design } => {
                h.update([
                    3,
                    site.turn,
                    design.length,
                    design.rise,
                    design.spacing,
                    u8::from(design.footings),
                ]);
                h.update(cell(site.anchor));
            },
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
struct Part {
    offset: Vec3<i8>,
    tile: Tile,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    format: u8,
    pub author: Uuid,
    parts: [Option<Part>; LIMIT],
    pub pin: Option<Site>,
    #[serde(default)]
    pub span: Option<Span>,
    #[serde(default)]
    pub landing: Option<Landing>,
}

pub fn drawable(tile: Tile) -> bool {
    use Tile::*;
    !matches!(tile, Cut | Fill | Coppice | ReedBed | Valve | ShutValve)
}

pub fn bounds(first: Cell, last: Cell) -> Result<(Cell, Cell), Outcome> {
    if !in_bounds(first) || !in_bounds(last) {
        return Err(Outcome::Protected);
    }
    let lo = first.map2(last, i32::min);
    let hi = first.map2(last, i32::max);
    if (hi - lo).reduce_max() >= SIDE {
        return Err(Outcome::PlanLimit);
    }
    Ok((lo, hi))
}

impl Sheet {
    /// Reconstruct from installed components in the selected volume.
    /// A source station contributes just its empty machine housing.
    pub fn trace(
        author: Uuid,
        first: Cell,
        last: Cell,
        at: impl Fn(Cell) -> Option<Tile>,
    ) -> Result<Self, Outcome> {
        let (lo, hi) = bounds(first, last)?;
        if ![first, last]
            .into_iter()
            .all(|p| at(p).is_some_and(drawable))
        {
            return Err(Outcome::PlanEmpty);
        }
        let mut parts = [None; LIMIT];
        let mut index = 0;
        for z in lo.z..=hi.z {
            for y in lo.y..=hi.y {
                for x in lo.x..=hi.x {
                    let p = Cell::new(x, y, z);
                    let Some(tile) = at(p).filter(|&t| drawable(t)) else {
                        continue;
                    };
                    if reserved(p) {
                        return Err(Outcome::Protected);
                    }
                    *parts.get_mut(index).ok_or(Outcome::PlanLimit)? = Some(Part {
                        offset: (p - first).as_(),
                        tile,
                    });
                    index += 1;
                }
            }
        }
        Ok(Self {
            format: 1,
            author,
            parts,
            pin: None,
            span: None,
            landing: None,
        })
    }

    /// Pin either the current sheet or a freshly compiled variant. The
    /// ledger and the live terrain check must project exactly the same cells.
    pub fn project(saved: Option<Self>, actor: Uuid, request: Request) -> Result<Self, Outcome> {
        if saved.is_some_and(|s| s.pin.is_some()) {
            return Err(Outcome::PlanActive);
        }
        let (mut sheet, site) = match request {
            Request::Span { site, design } => (design.compile(actor)?, site),
            Request::Landing { site, design } => (design.compile(actor)?, site),
            Request::Pin(site) => (saved.ok_or(Outcome::PlanEmpty)?, site),
            _ => return Err(Outcome::Stale),
        };
        sheet.allowed(site)?;
        sheet.pin = Some(site);
        Ok(sheet)
    }

    pub fn valid(&self) -> bool {
        if self.author.is_nil() || self.pin.is_some_and(|s| self.allowed(s).is_err()) {
            return false;
        }
        if let Some(landing) = self.landing {
            return landing
                .compile(self.author)
                .is_ok_and(|s| Self { pin: self.pin, ..s } == *self);
        }
        if let Some(span) = self.span {
            // Restored part indices are also the bits of any active crew
            // assignment. Require the exact compiler output, including order.
            return span
                .compile(self.author)
                .is_ok_and(|s| Self { pin: self.pin, ..s } == *self);
        }
        let mut offsets = Vec::new();
        let mut far = Vec3::<i8>::zero();
        for part in self.parts.iter().flatten() {
            if !drawable(part.tile) || offsets.contains(&part.offset) {
                return false;
            }
            // The pivot and the opposite corner must reproduce a box
            // that tracing could select, even after a save upgrade.
            for (axis, delta) in part.offset.into_array().into_iter().enumerate() {
                if delta == 0 {
                    continue;
                }
                if i32::from(delta).abs() >= SIDE
                    || (far[axis] != 0 && delta.signum() != far[axis].signum())
                {
                    return false;
                }
                if delta.abs() > far[axis].abs() {
                    far[axis] = delta;
                }
            }
            offsets.push(part.offset);
        }
        self.format == 1 && offsets.contains(&Vec3::zero()) && offsets.contains(&far)
    }

    pub fn allowed(&self, site: Site) -> Result<(), Outcome> {
        if site.turn >= 4 || !in_bounds(site.anchor) {
            return Err(Outcome::Stale);
        }
        if self.edits(site).any(|e| reserved(e.pos)) {
            return Err(Outcome::Protected);
        }
        Ok(())
    }

    pub fn edits(&self, site: Site) -> impl Iterator<Item = Edit> + '_ {
        self.parts.iter().flatten().map(move |part| {
            let mut d = part.offset.as_::<i32>();
            for _ in 0..site.turn % 4 {
                d = Vec3::new(-d.y, d.x, d.z);
            }
            Edit {
                pos: site.anchor.map2(d, i32::saturating_add),
                tile: part.tile,
            }
        })
    }

    pub fn includes(&self, edit: Edit) -> bool {
        self.pin.is_some_and(|p| self.edits(p).any(|e| e == edit))
    }

    pub fn len(&self) -> usize { self.parts.iter().flatten().count() }
}

/// All material counts come from the same recipes as ordinary hand
/// placements. A matching piece at the destination has already been paid.
pub fn bill(parts: impl IntoIterator<Item = Edit>) -> Bill {
    let mut total = Bill::default();
    for e in parts {
        let cost = e.tile.cost();
        total.fill += cost.fill;
        total.logs += cost.logs;
        total.bricks += cost.bricks;
        total.shingles += cost.shingles;
        total.boards += cost.boards;
        total.cord += cost.cord;
        total.clay += cost.clay;
        total.gutters += cost.gutters;
        total.sleeves += cost.sleeves;
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use Tile::*;

    fn anchor() -> Cell { crate::orun::world(vek::Vec2::new(124, 385)).with_z(30) }

    #[test]
    fn a_reversed_box_rotates_about_the_first_piece_and_ignores_live_contents() {
        let a = anchor();
        let b = a + Vec3::new(2, 0, 1);
        let sheet = Sheet::trace(Uuid::from_u128(1), b, a, |p| {
            if p == a {
                Some(Footing)
            } else if p == b {
                Some(Bench)
            } else if p.z == a.z {
                Some(Coppice)
            } else {
                Some(ShutValve)
            }
        })
        .unwrap();
        assert!(sheet.valid());
        assert_eq!(sheet.len(), 2);
        for (turn, d) in [(0, (-2, 0)), (1, (0, -2)), (2, (2, 0)), (3, (0, 2))] {
            let site = Site { anchor: b, turn };
            let edits = sheet.edits(site).collect::<Vec<_>>();
            assert_eq!(edits[0].pos, b + Cell::new(d.0, d.1, -1));
            assert_eq!(edits[1].pos, b);
            let cost = bill(edits);
            assert_eq!((cost.fill, cost.boards, cost.cord), (2, 2, 1));
        }
    }

    #[test]
    fn a_saved_pivot_cannot_straddle_two_boxes_or_lose_its_opposite_corner() {
        let a = anchor();
        let mut sheet = Sheet::trace(Uuid::from_u128(1), a, a + Cell::unit_x() * 2, |_| {
            Some(Post)
        })
        .unwrap();
        assert!(sheet.valid());
        sheet.parts[1].as_mut().unwrap().offset = Vec3::new(-5, 0, 0);
        assert!(!sheet.valid());
        sheet.parts[1].as_mut().unwrap().offset = Vec3::new(0, 1, 0);
        assert!(!sheet.valid());
    }

    #[test]
    fn invalid_corners_cannot_expand_the_scan_or_clip_a_drawing() {
        let a = anchor();
        let draw = |p| Sheet::trace(Uuid::from_u128(1), a, p, |_| Some(Post));
        assert_eq!(draw(Cell::broadcast(i32::MAX)), Err(Outcome::Protected));
        assert_eq!(draw(a + Cell::unit_z() * SIDE), Err(Outcome::PlanLimit));
        assert_eq!(draw(a + Cell::broadcast(3)), Err(Outcome::PlanLimit));
        let sheet = draw(a).unwrap();
        assert!(sheet.allowed(Site { anchor: a, turn: 4 }).is_err());
        assert!(
            sheet
                .allowed(Site {
                    anchor: Cell::broadcast(i32::MIN),
                    turn: 0
                })
                .is_err()
        );
    }
}
