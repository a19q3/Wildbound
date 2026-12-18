//! Expedition copies contain only the signed-off drawing and a local cut
//! length. Never carry the home pin, work orders, inventory or permissions.
use super::{CENTRE, Chart, Passage, Site, TreadPlan, Walk};
use common::{
    orun::{
        SEA,
        work::{
            Bill, Edit, Tile,
            plan::{self, Sheet, Span},
        },
    },
    uuid::Uuid,
};
use serde::{Deserialize, Serialize};
use vek::{Vec2, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crossing {
    pub author: Uuid,
    pub source: Span,
    pub length: u8,
}

pub struct Layout {
    pub parts: Vec<Edit>,
    pub legs: usize,
    pub bill: Bill,
}

impl Crossing {
    pub fn from_sheet(sheet: Sheet) -> Option<Self> {
        let source = sheet.span?;
        Some(Self {
            author: sheet.author,
            source,
            length: source.length,
        })
    }

    pub fn current(self, drawing: Option<Sheet>) -> bool {
        drawing.is_some_and(|s| s.author == self.author && s.span == Some(self.source))
    }

    /// The lifting tackle at the western bollard reaches the centre of
    /// the north lane. Keep the ink trail and both operating posts clear.
    pub fn centre() -> Vec3<i32> { (CENTRE + Vec2::new(15, 19)).with_z(SEA + 2) }

    pub fn layout(self) -> Option<Layout> {
        if self.author.is_nil()
            || self.length > self.source.length
            || self.source.length > Span::MAX
        {
            return None;
        }
        let design = Span {
            length: self.length,
            ..self.source
        };
        let sheet = design.compile(self.author).ok()?;
        let anchor = Self::centre() - Vec3::unit_x() * i32::from(self.length / 2);
        let mut parts = Vec::new();
        let mut legs = 0;
        let up = Vec3::unit_z();
        for e in sheet.edits(plan::Site { anchor, turn: 0 }) {
            // Water replaces the old deck at +1 and reaches the sand at
            // -2. Only a bearing column needs an underwater extension.
            if e.pos.z == anchor.z
                && matches!(e.tile, Tile::Footing | Tile::Post)
                && (e.pos.x - Self::centre().x).abs() <= 1
            {
                legs += 1;
                parts.push(Edit {
                    pos: e.pos - up * 3,
                    tile: Tile::Footing,
                });
                for depth in [2, 1] {
                    parts.push(Edit {
                        pos: e.pos - up * depth,
                        tile: e.tile,
                    });
                }
            }
            parts.push(e);
        }
        // Both banks are level. Step down on the far side instead of
        // stranding a keeper on the high end of a ramp from home.
        for i in 0..design.rise {
            let base = anchor + Vec3::unit_x() * i32::from(self.length + i);
            let high = i + 1 < design.rise;
            parts.push(Edit {
                pos: base,
                tile: if high && design.footings {
                    Tile::Footing
                } else {
                    Tile::Post
                },
            });
            if high {
                parts.push(Edit {
                    pos: base + up,
                    tile: Tile::Stair,
                });
            }
        }
        Some(Layout {
            legs,
            bill: plan::bill(parts.iter().copied()),
            parts,
        })
    }
}

impl Passage {
    pub fn packed(&self) -> bool { self.deck.is_some() || self.span.is_some() }

    /// Invalid manifests must never fall back to the cheaper Arch kit.
    pub fn cargo_bill(&self) -> Option<Bill> {
        match (self.deck, self.span) {
            (Some(_), None) => {
                let (soil, logs) = TreadPlan::bill();
                Some(Bill::new(soil, logs, 0, 0))
            },
            (None, Some(crossing)) if self.packages[1] == super::package() => {
                Some(crossing.layout()?.bill)
            },
            (None, None) => Some(Bill::default()),
            _ => None,
        }
    }
}

impl Chart {
    pub fn installed_span(&self) -> Option<Crossing> {
        if self.site != Site::Installed || self.walk() != Walk::Bridged {
            return None;
        }
        self.passage.as_ref()?.span
    }
}
