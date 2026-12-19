//! A short projecting eave sheds water one cell beyond the last tile.
//! A gutter takes that column first, including a gutter feeding a cistern.
//! Runoff changes footing and forage, never the terrain or a player's stock.
use super::{Edit, Tile};
use crate::{
    terrain::{CoordinateConversions, TerrainGrid},
    vol::ReadVol,
    weather::WeatherGrid,
};
use vek::Vec3;

type Cell = Vec3<i32>;
pub const FALL: i32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Drip {
    pub roof: Cell,
    pub feet: Cell,
}

pub fn roof(tile: Tile) -> bool { matches!(tile, Tile::Roof | Tile::Panel) }

fn sides() -> [Cell; 4] {
    [
        Cell::unit_x(),
        Cell::unit_y(),
        -Cell::unit_x(),
        -Cell::unit_y(),
    ]
}

/// The same probe is used for proposed chalk edits and committed work.
/// A part in the overlay wins over a terrain block queued for publication.
pub struct Survey<'a, F> {
    pub grid: &'a TerrainGrid,
    pub tile: F,
}

impl<F: Fn(Cell) -> Option<Tile>> Survey<'_, F> {
    fn open(&self, p: Cell) -> bool {
        if !self.grid.contains_key_real(p.xy().wpos_to_cpos()) {
            return false;
        }
        if let Some(t) = (self.tile)(p) {
            return t == Tile::Cut;
        }
        self.grid
            .get(p)
            .is_ok_and(|b| !b.is_solid() && !b.kind().is_liquid())
    }

    fn exposed(&self, p: Cell) -> bool {
        self.grid
            .get_key_real(p.xy().wpos_to_cpos())
            .is_some_and(|c| (p.z + 1..c.get_max_z()).all(|z| self.open(p.with_z(z))))
    }

    /// A seated tile stays on the ridge. A projecting tile drains away
    /// from its seat. At a corner, choose just one open edge in fixed order.
    pub fn outlet(&self, p: Cell) -> Option<Drip> {
        use Tile::*;
        let material = (self.tile)(p)?;
        let up = Cell::unit_z();
        let seat = |q| match material {
            Roof => matches!((self.tile)(q - up), Some(Pier | Lintel)),
            Panel => matches!((self.tile)(q - up), Some(Post | Pier | Beam)),
            _ => false,
        };
        if !roof(material)
            || seat(p)
            || !self.exposed(p)
            || sides()
                .into_iter()
                .any(|d| (self.tile)(p + d - up) == Some(Gutter) && self.open(p + d))
        {
            return None;
        }
        let d = sides().into_iter().find(|&d| {
            let anchor = p - d;
            seat(anchor)
                && (material == Panel || (self.tile)(anchor) == Some(Roof))
                && self.open(p + d)
        })?;
        let edge = p + d;
        for n in 1..=FALL + 1 {
            let hit = edge - up * n;
            if !self.open(hit) {
                return (n >= 3
                    && self.grid.contains_key_real(hit.xy().wpos_to_cpos())
                    && self.grid.get(hit).is_ok_and(|b| b.is_solid()))
                .then_some(Drip {
                    roof: p,
                    feet: hit + up,
                });
            }
        }
        None
    }

    pub fn wet(&self, edits: impl Iterator<Item = Edit>, weather: &WeatherGrid) -> Vec<Drip> {
        edits
            .filter(|e| {
                roof(e.tile) && weather.get_interpolated(e.pos.xy().as_::<f32>() + 0.5).rain >= 0.1
            })
            .filter_map(|e| self.outlet(e.pos))
            .collect()
    }

    /// Only a real shelter above two cells of clear headroom counts.
    pub fn covered(&self, p: Cell) -> bool {
        for n in 2..=FALL {
            let q = p + Cell::unit_z() * n;
            if (self.tile)(q).is_some_and(roof) {
                return true;
            }
            if !self.open(q) {
                return false;
            }
        }
        false
    }

    pub fn splashed(&self, p: Cell, weather: &WeatherGrid) -> bool {
        sides().into_iter().any(|d| {
            (2..=FALL).any(|n| {
                let q = p + d + Cell::unit_z() * n;
                (self.tile)(q).is_some_and(roof)
                    && weather.get_interpolated(q.xy().as_::<f32>() + 0.5).rain >= 0.1
                    && self.outlet(q).is_some_and(|drip| drip.feet == p)
            })
        })
    }
}
