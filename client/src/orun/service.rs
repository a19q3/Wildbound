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

/// The same proposal drives the chalk outlines and the cistern card.
/// Include idle work surfaces so keepers can plan before funding an order.
#[derive(Default)]
pub struct Clearance {
    pub racks: usize,
    pub benches: usize,
    pub marks: Vec<(Cell, Ink)>,
}

impl Clearance {
    pub fn compare(
        plan: common::orun::tank::Plan,
        placing: bool,
        installed: impl Fn(Cell) -> Option<Tile>,
        at: impl Fn(Cell) -> Option<Tile>,
    ) -> Self {
        use common::orun::work::clearance;
        let mut result = Self::default();
        for (p, after) in clearance::cistern(plan, placing, &installed, &at) {
            let Some(tile) = installed(p) else { continue };
            if clearance::ready(tile, p, &at) == after {
                continue;
            }
            // The rim can hide the rack's base. Outline the hanging
            // reeds above the work surface, where the vent is visible.
            let mark = match tile {
                Tile::DryingRack => {
                    result.racks += 1;
                    p + Cell::unit_z()
                },
                Tile::Bench => {
                    result.benches += 1;
                    p
                },
                _ => continue,
            };
            result
                .marks
                .push((mark, if after { Ink::Ready } else { Ink::Blocked }));
        }
        result.marks.sort_unstable_by_key(|(p, _)| p.into_array());
        result
    }
}

impl Client {
    /// Compare the landing under a proposed eave, including the reverse
    /// change when the keeper removes a gutter. No rain needs to be falling.
    pub fn drip_preview(&self, edit: Edit) -> Option<(Cell, bool)> {
        use common::orun::work::eaves::Survey;
        let p = edit.pos;
        let old = self.installed_work(p);
        if !self.orun_sync.settled(&self.orun?)
            || !matches!(edit.tile, Tile::Cut | Tile::Roof | Tile::Panel | Tile::Gutter)
            || (edit.tile != Tile::Cut && old.is_some_and(|t| t != Tile::Cut))
        {
            return None;
        }
        let grid = self.state().terrain();
        let before = Survey { grid: &grid, tile: |q| self.installed_work(q) };
        let after = Survey {
            grid: &grid,
            tile: |q| if q == p { Some(edit.tile) } else { self.installed_work(q) },
        };
        let up = Cell::unit_z();
        let x = Cell::unit_x();
        let y = Cell::unit_y();
        [p, p + up + x, p + up - x, p + up + y, p + up - y]
            .into_iter()
            .find_map(|q| {
                let old = before.outlet(q);
                let new = after.outlet(q);
                if old == new { return None; }
                Some((new.or(old)?.feet, new.is_some()))
            })
    }

    /// Show the change in measures per minute in light rain. Decline a
    /// speculative route if the current installation and gauge disagree.
    pub fn eave_preview(&self, edit: Edit) -> Option<(u8, u8)> {
        let room = self.orun?;
        let tank = room.tank?;
        let p = edit.pos;
        if p.x.abs_diff(tank.plan.outlet.x) > 5 || p.y.abs_diff(tank.plan.outlet.y) > 5
            || p.z <= tank.plan.outlet.z || !self.orun_sync.settled(&room)
            || !matches!(edit.tile, Tile::Cut | Tile::Roof | Tile::Panel | Tile::Gutter)
            || (edit.tile != Tile::Cut && self.installed_work(p).is_some_and(|t| t != Tile::Cut))
        {
            return None;
        }
        let grid = self.state().terrain();
        let measure = |project: bool| tank.plan.survey_eaves(
            |key| grid.get_key_real(key),
            |q| if project && p == q { Some(edit.tile) } else { self.installed_work(q) },
            |_| true,
            |_| 0.2,
        );
        let before = measure(false);
        let seen = tank.rain.surface;
        if (before.tiles, before.panels) != (seen.tiles, seen.panels) {
            return None;
        }
        let after = measure(true);
        (before.rate != after.rate).then_some((before.rate, after.rate))
    }

    pub fn tank_clearance(&self, turn: u8, target: Option<Edit>) -> Option<Clearance> {
        use common::orun::{tank::Plan, work::loft};
        let room = self.orun?;
        if !self.orun_sync.settled(&room) {
            return None;
        }
        let plan = if let Some(tank) = room.tank {
            if tank.water != 0 || tank.can != 0
                || (!self.orun_is_host && !self.orun_workshops.iter().copied().any(|w| tank.plan.permitted(w)))
            {
                return None;
            }
            tank.plan
        } else {
            let plan = Plan::new(target?.pos, turn);
            self.tank_preview(plan).ok()?;
            plan
        };
        let grid = self.state().terrain();
        let installed = |q| self.installed_work(q);
        let impact = Clearance::compare(plan, room.tank.is_none(), installed, |q| {
            loft::contact(&grid, q, installed(q))
        });
        (!impact.marks.is_empty()).then_some(impact)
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
    fn the_chalk_marks_only_a_lost_or_recovered_service() {
        let outlet = header() + Cell::unit_z();
        let plan = Plan::new(outlet, 0);
        let x = Cell::unit_x();
        let y = Cell::unit_y();
        let z = Cell::unit_z();
        let bench = outlet - 2 * y;
        let rack = outlet - 2 * x + y;
        let parts = HashMap::from([
            (bench, Bench),
            (bench + z * 2, Panel),
            (bench - y, Post),
            (bench + x, Post),
            (bench - 2 * x, Post),
            (rack, DryingRack),
            (rack + z * 2, Roof),
            (rack + y, Post),
        ]);
        let at = |p| parts.get(&p).copied();
        let before = Clearance::compare(plan, true, at, at);
        assert_eq!((before.racks, before.benches), (1, 1));
        assert_eq!(before.marks, vec![
            (rack + z, Ink::Blocked),
            (bench, Ink::Blocked)
        ]);
        let tank = Tank::new(Uuid::new_v4(), plan, false);
        let occupied = |p| {
            if tank.blocks().any(|(q, b)| q == p && b.is_solid()) {
                Some(Fill)
            } else {
                at(p)
            }
        };
        let recover = Clearance::compare(plan, false, at, occupied);
        assert_eq!(recover.marks, vec![
            (rack + z, Ink::Ready),
            (bench, Ink::Ready)
        ]);
        assert!(
            Clearance::compare(plan, true, at, occupied)
                .marks
                .is_empty()
        );
    }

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
            arch: None,
            first_arch: None,
            arch_run: None,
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
