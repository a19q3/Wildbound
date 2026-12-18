//! Compare the selected route with one proposed work edit. Publication is
//! still authoritative. No water, recipe or terrain is changed by inspection.
use super::{Client, drawing::Ink};
use common::orun::{
    Snapshot,
    tank::{Cell, Line, Tank},
    work::{Edit, Tile},
};
use std::collections::{HashMap, HashSet};

fn section(t: Tile) -> bool {
    matches!(
        t,
        Tile::Sleeve | Tile::Gutter | Tile::Valve | Tile::ShutValve
    )
}

fn projection(edit: Edit, old: Option<Tile>) -> Option<Edit> {
    use Tile::*;
    let tile = match (edit.tile, old) {
        (Cut, Some(t)) if section(t) => Cut,
        (Valve, Some(Valve)) => ShutValve,
        (Valve, Some(Sleeve | ShutValve)) => Valve,
        (t, None | Some(Cut)) if section(t) => t,
        // A bench making gutters or a kiln firing pipe is not a pipe.
        _ => return None,
    };
    Some(Edit { tile, ..edit })
}

#[derive(Clone, Debug)]
pub struct Forecast {
    epoch: i64,
    revision: i64,
    edit: Edit,
    pub before: Tank,
    pub after: Tank,
    pub bypass: bool,
    pub marks: Vec<(Cell, Ink)>,
}

impl Forecast {
    pub fn compare(room: Snapshot, edit: Edit, parts: impl Iterator<Item = Edit>) -> Option<Self> {
        let before = room.tank?;
        if before.plan.connected() || !(1..=2).contains(&before.plan.head()) {
            return None;
        }
        let mut branch: HashMap<_, _> = parts
            .filter(|e| section(e.tile))
            .map(|e| (e.pos, e.tile))
            .collect();
        let from = Line::survey(before.plan, &branch);
        if from.line != before.line {
            return None;
        }
        if edit.tile == Tile::Cut {
            branch.remove(&edit.pos)?;
        } else if section(edit.tile) {
            branch.insert(edit.pos, edit.tile);
        } else {
            return None;
        }
        let to = Line::survey(before.plan, &branch);
        let after = Tank {
            line: to.line,
            ..before
        };
        let live = after.rows() > 0;
        let next: HashSet<_> = to.cells.iter().copied().collect();
        let bypass = live && from.cells.contains(&edit.pos) && !next.contains(&edit.pos);
        let mut marks = Vec::new();
        if before.rows() > 0 {
            marks.extend(
                from.cells
                    .iter()
                    .filter(|p| !next.contains(*p) && **p != edit.pos)
                    .map(|&p| (p, Ink::Waiting)),
            );
        }
        for p in to.cells {
            if p == edit.pos {
                continue;
            }
            let ink = if branch[&p] == Tile::ShutValve {
                Ink::Blocked
            } else if live {
                Ink::Source
            } else {
                Ink::Waiting
            };
            marks.push((p, ink));
        }
        Some(Self {
            epoch: room.epoch,
            revision: room.revision,
            edit,
            before,
            after,
            bypass,
            marks,
        })
    }
}

impl Client {
    pub fn forecast(
        &self,
        previous: &mut Option<Forecast>,
        hand: Option<Edit>,
        pinned: Option<Edit>,
    ) {
        let edit = pinned
            .or_else(|| {
                let raw = hand?;
                let edit = projection(raw, self.installed_work(raw.pos))?;
                self.work_preview(raw).ok()?;
                Some(edit)
            })
            .filter(|e| {
                section(e.tile)
                    || (e.tile == Tile::Cut && self.installed_work(e.pos).is_some_and(section))
            });
        let Some((room, edit)) = self
            .orun
            .zip(edit)
            .filter(|(s, _)| s.tank.is_some() && self.orun_sync.settled(s))
        else {
            *previous = None;
            return;
        };
        if previous.as_ref().is_some_and(|f| {
            (f.epoch, f.revision, f.edit, Some(f.before))
                == (room.epoch, room.revision, edit, room.tank)
        }) {
            return;
        }
        *previous = Forecast::compare(room, edit, self.orun_sync.installations());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Tile::*;
    use common::{
        orun::tank::{Plan, header},
        uuid::Uuid,
    };

    #[test]
    fn a_valve_turn_and_a_kiln_job_have_different_projections() {
        let mut edit = Edit {
            pos: header(),
            tile: Valve,
        };
        assert_eq!(projection(edit, Some(Valve)).unwrap().tile, ShutValve);
        assert_eq!(projection(edit, Some(ShutValve)), Some(edit));
        assert_eq!(projection(edit, Some(Sleeve)), Some(edit));
        assert!(projection(edit, Some(Kiln)).is_none());
        edit.tile = Sleeve;
        assert!(projection(edit, Some(Kiln)).is_none());
        edit.tile = Gutter;
        assert!(projection(edit, Some(Bench)).is_none());
        edit.tile = Cut;
        assert_eq!(projection(edit, Some(Gutter)), Some(edit));
        assert!(projection(edit, Some(Post)).is_none());
    }

    #[test]
    fn the_bypass_preserves_gravity_but_loses_the_return_path() {
        let y = Cell::unit_y();
        let x = Cell::unit_x();
        let tank = Tank::new(
            Uuid::new_v4(),
            Plan::new(header() + 4 * y + 2 * Cell::unit_z(), 0),
            true,
        );
        let a = header() + 3 * y + Cell::unit_z();
        let tiles = [
            (a, Sleeve),
            (a - y, Valve),
            (a - y * 2, Sleeve),
            (a - x, Gutter),
            (a - x - y, Gutter),
            (a - x - y * 2, Gutter),
        ];
        let parts = || tiles.into_iter().map(|(pos, tile)| Edit { pos, tile });
        let mut room = Snapshot {
            epoch: 1,
            revision: 1,
            felled: true,
            logs: 1,
            fill: 0,
            bricks: None,
            shingles: None,
            joinery: Default::default(),
            yard: None,
            tank: Some(tank),
            planked: false,
            gallery: 0,
            jug: Default::default(),
            diverted: false,
            crop_flow: 0,
            route_mm: None,
        };
        let shut = Edit {
            pos: a - y,
            tile: ShutValve,
        };
        // Mismatched patches cannot advertise an upgrade.
        assert!(Forecast::compare(room, shut, parts()).is_none());
        room.tank.as_mut().unwrap().line = Line::Joined {
            sections: 3,
            open: 0,
            rows: 2,
        };
        let f = Forecast::compare(room, shut, parts()).unwrap();
        assert!(f.bypass && f.before.pump_link() && !f.after.pump_link());
        assert_eq!((f.before.rows(), f.after.rows()), (2, 1));
        assert_eq!(f.after.line, Line::Joined {
            sections: 5,
            open: 3,
            rows: 1
        });
        assert_eq!(f.marks.iter().filter(|(_, i)| *i == Ink::Source).count(), 5);
        assert_eq!(f.after.water, 0);
        assert_eq!(f.after.fired, 0);
        assert_eq!(room.tank, Some(f.before));
        let cut = Edit { pos: a, tile: Cut };
        let lost = Forecast::compare(room, cut, parts()).unwrap();
        assert!(!lost.bypass && lost.after.rows() == 0);
        assert_eq!(lost.marks, [
            (a - y, Ink::Waiting),
            (a - y * 2, Ink::Waiting)
        ]);
    }
}
