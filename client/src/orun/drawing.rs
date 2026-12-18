//! The chalk tool only proposes one ordinary placement at a time. Never
//! apply a block locally or infer completion from a sent command.
use super::{Client, Feedback};
use common::orun::{
    Intent, Outcome, REACH,
    work::{
        Bill, Edit, Tile,
        plan::{self, Request, Sheet, Site},
    },
};
use vek::Vec3;

type Cell = Vec3<i32>;

#[derive(Default, PartialEq, Eq, Copy, Clone, Debug)]
pub enum Phase {
    #[default]
    Start,
    Corner,
    Preview,
    Build,
}

#[derive(PartialEq, Eq, Copy, Clone, Debug)]
pub enum Ink {
    Source,
    Ready,
    Waiting,
    Blocked,
    Next,
}

#[derive(Default)]
pub struct View {
    pub phase: Phase,
    pub turn: u8,
    pub total: usize,
    pub done: usize,
    pub bill: Bill,
    pub marks: Vec<(Cell, Ink)>,
    pub issue: Option<Outcome>,
    pub next: Option<Edit>,
    pub manage: bool,
    pub revision: i64,
    pub saved: bool,
    command: Option<Intent>,
    start: Option<Cell>,
}

#[derive(Default)]
pub struct Tool {
    first: Option<Cell>,
    redraw: bool,
    turn: u8,
    pub view: View,
}

pub enum Press {
    Primary,
    Back,
    Rotate,
    Lift,
}

impl Tool {
    pub fn input(&mut self, client: &mut Client, press: Press) {
        let v = &self.view;
        let cmd = match press {
            Press::Back if v.phase != Phase::Build => {
                if self.first.take().is_none() {
                    self.redraw = !self.redraw;
                }
                self.turn = 0;
                return;
            },
            Press::Rotate if v.phase == Phase::Preview => {
                self.turn = (self.turn + 1) % 4;
                return;
            },
            Press::Lift if v.manage && v.phase == Phase::Build => Intent::Drawing(Request::Lift),
            Press::Primary if v.phase == Phase::Start => {
                self.first = v.start;
                return;
            },
            Press::Primary => {
                let Some(cmd) = v.command else { return };
                cmd
            },
            _ => return,
        };
        if client.orun.is_some_and(|s| s.revision == v.revision)
            && matches!(client.orun_feedback(), None | Some(Feedback::Result(_)))
        {
            client.stage_intent(cmd, v.revision);
            self.first = None;
            self.redraw = false;
        }
    }

    /// Use the block hit for tracing and its adjacent empty face for a pin.
    pub fn update(&mut self, client: &Client, aim: Option<(Cell, Cell)>) {
        let Some(room) = client.orun else {
            self.view = View::default();
            return;
        };
        let saved = room.joinery.drawing;
        let mut v = View {
            revision: room.revision,
            saved: saved.is_some(),
            manage: client.orun_is_host || client.orun_workshop.is_some(),
            ..View::default()
        };
        let near = |p: Cell| {
            client.position().is_some_and(|feet| {
                (feet + Vec3::unit_z()).distance(p.as_::<f32>() + Vec3::broadcast(0.5)) <= REACH
            })
        };
        let at = |p| client.orun_sync.tile(p);
        let permitted =
            |e: Edit| client.orun_is_host || client.orun_workshop.is_some_and(|w| w.permits(e));
        let protected =
            |p| client.orun_sync.protected(p) || room.tank.is_some_and(|t| t.plan.holds(p));
        if let Some(sheet) = saved.filter(|d| d.pin.is_some() || !self.redraw) {
            v.total = sheet.len();
            v.phase = if sheet.pin.is_some() {
                Phase::Build
            } else {
                Phase::Preview
            };
            v.turn = sheet.pin.map_or(self.turn, |p| p.turn);
            let Some(site) = sheet.pin.or_else(|| {
                aim.map(|(_, anchor)| Site {
                    anchor,
                    turn: self.turn,
                })
            }) else {
                self.view = v;
                return;
            };
            if let Err(reason) = sheet.allowed(site) {
                v.issue = Some(reason);
            } else {
                let mut edits = sheet.edits(site).collect::<Vec<_>>();
                // Aiming at a work face selects that unit first. A hidden or
                // unsupported unit never prevents a reachable one elsewhere.
                if let Some((_, face)) = aim {
                    edits.sort_by_key(|e| (e.pos - face).magnitude_squared());
                }
                v.manage &= edits.iter().all(|&e| permitted(e));
                if v.phase == Phase::Preview {
                    if !v.manage {
                        v.issue = Some(Outcome::HostOnly);
                    } else if !near(site.anchor) {
                        v.issue = Some(Outcome::OutOfReach);
                    } else if edits.iter().any(|e| protected(e.pos)) {
                        v.issue = Some(Outcome::Protected);
                    } else {
                        v.command = Some(Intent::Drawing(Request::Pin(site)));
                    }
                }
                v.project(edits, at, |e| client.work_preview(e));
            }
        } else {
            let first = self.first;
            v.phase = if first.is_some() {
                Phase::Corner
            } else {
                Phase::Start
            };
            if let Some(p) = first {
                v.marks.push((p, Ink::Source));
            }
            if !v.manage {
                v.issue = Some(Outcome::HostOnly);
            } else if let Some((last, _)) = aim {
                let start = first.unwrap_or(last);
                let sheet = Sheet::trace(client.crew_player().unwrap_or_default(), start, last, at);
                match sheet {
                    Err(reason) => v.issue = Some(reason),
                    Ok(sheet) => {
                        let site = Site {
                            anchor: start,
                            turn: 0,
                        };
                        v.total = sheet.len();
                        v.bill = plan::bill(sheet.edits(site));
                        v.marks.clear();
                        for edit in sheet.edits(site) {
                            v.marks.push((edit.pos, Ink::Source));
                            if !permitted(edit) {
                                v.issue = Some(Outcome::HostOnly);
                            }
                            if protected(edit.pos) {
                                v.issue = Some(Outcome::Protected);
                            }
                        }
                        if !near(start) || !near(last) {
                            v.issue = Some(Outcome::OutOfReach);
                        }
                        if v.issue.is_none() {
                            v.start = Some(start);
                            v.command =
                                Some(Intent::Drawing(Request::Trace { first: start, last }));
                        }
                    },
                }
            }
        }
        self.view = v;
    }
}

impl View {
    pub fn project(
        &mut self,
        edits: Vec<Edit>,
        at: impl Fn(Cell) -> Option<Tile>,
        check: impl Fn(Edit) -> Result<(), Outcome>,
    ) {
        let mut missing = Vec::new();
        let mut reason = None;
        for edit in edits {
            let tile = at(edit.pos);
            if tile == Some(edit.tile) {
                self.done += 1;
                continue;
            }
            missing.push(edit);
            let result = if tile.is_some_and(|t| t != Tile::Cut) {
                Err(Outcome::Obstructed)
            } else {
                check(edit)
            };
            let ink = match result {
                Ok(()) if self.next.is_none() => {
                    self.next = Some(edit);
                    Ink::Next
                },
                Ok(()) => Ink::Ready,
                Err(e) => {
                    reason.get_or_insert(e);
                    match e {
                        Outcome::Protected
                        | Outcome::Obstructed
                        | Outcome::WorkOccupied
                        | Outcome::NoExit
                        | Outcome::Reserved
                        | Outcome::HostOnly => Ink::Blocked,
                        _ => Ink::Waiting,
                    }
                },
            };
            self.marks.push((edit.pos, ink));
        }
        self.bill = plan::bill(missing);
        if self.phase == Phase::Build {
            self.command = self.next.map(Intent::FitPart);
        }
        if self.issue.is_none() && self.next.is_none() {
            self.issue = reason;
        }
    }
}

#[test]
fn a_shared_projection_reuses_built_parts_and_skips_a_blocked_work_face() {
    let cell = |x| Cell::new(x, 0, 0);
    let edit = |x| Edit {
        pos: cell(x),
        tile: Tile::Deck,
    };
    let mut v = View {
        phase: Phase::Build,
        ..View::default()
    };
    v.project(
        (0..4).map(edit).collect(),
        |p| match p.x {
            0 => Some(Tile::Deck),
            1 => Some(Tile::Press),
            _ => None,
        },
        |e| {
            if e.pos.x == 2 {
                Err(Outcome::Bearing)
            } else {
                Ok(())
            }
        },
    );
    assert_eq!(v.done, 1);
    assert_eq!(v.bill.logs, 3);
    assert_eq!(v.command, Some(Intent::FitPart(edit(3))));
    assert_eq!(v.marks, vec![
        (cell(1), Ink::Blocked),
        (cell(2), Ink::Waiting),
        (cell(3), Ink::Next)
    ]);
}
