//! The chalk tool only proposes one ordinary placement at a time. Never
//! apply a block locally or infer completion from a sent command.
use super::{Client, Feedback};
use common::{
    orun::{
        Intent, Outcome, REACH,
        crew::{Assembly, Order},
        work::{
            Bill, Edit, Tile,
            plan::{self, Request, Sheet, Site, Span},
        },
    },
    terrain::CoordinateConversions,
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
    Assigned,
    Next,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Length,
    Rise,
    Spacing,
    Base,
    Turn,
}

#[derive(Clone, Copy)]
struct Draft {
    design: Span,
    field: Field,
}

impl Draft {
    fn select(&mut self) {
        use Field::*;
        self.field = match self.field {
            Length => Rise,
            Rise => Spacing,
            Spacing if self.design.rise > 0 => Base,
            Spacing | Base => Turn,
            Turn => Length,
        };
    }

    fn change(&mut self, turn: &mut u8) {
        let d = &mut self.design;
        match self.field {
            Field::Length => {
                d.length = if d.length == Span::MAX {
                    Span::MIN
                } else {
                    d.length + 1
                }
            },
            Field::Rise => {
                d.rise = (d.rise + 1) % (Span::MAX_RISE + 1);
                d.footings &= d.rise != 0;
            },
            Field::Spacing => d.spacing = 1 + d.spacing % Span::MAX_SPACING,
            Field::Base => d.footings = !d.footings,
            Field::Turn => *turn = (*turn + 1) % 4,
        }
    }
}

#[derive(Default)]
pub struct View {
    pub span: Option<Span>,
    pub field: Option<Field>,
    pub unsupported: bool,
    pub phase: Phase,
    pub turn: u8,
    pub total: usize,
    pub done: usize,
    pub bill: Bill,
    pub marks: Vec<(Cell, Ink)>,
    pub issue: Option<Outcome>,
    pub next: Option<Edit>,
    pub order: Option<Order>,
    pub assigned: Option<Edit>,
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
    draft: Option<Draft>,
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
        let v = &mut self.view;
        let cmd = match press {
            Press::Lift if matches!(v.phase, Phase::Start | Phase::Preview) => {
                if let Some(d) = &mut self.draft {
                    d.select();
                } else {
                    self.draft = Some(Draft {
                        design: v.span.unwrap_or_default(),
                        field: Field::Length,
                    });
                }
                v.command = None;
                return;
            },
            Press::Back if self.draft.is_some() => {
                self.draft = None;
                v.command = None;
                return;
            },
            Press::Back if v.phase != Phase::Build => {
                if self.first.take().is_none() && v.saved {
                    self.redraw = !self.redraw;
                }
                self.turn = 0;
                v.command = None;
                return;
            },
            Press::Rotate if v.phase == Phase::Preview => {
                if let Some(d) = &mut self.draft {
                    d.change(&mut self.turn);
                } else {
                    self.turn = (self.turn + 1) % 4;
                }
                v.command = None;
                return;
            },
            Press::Back if v.phase == Phase::Build => {
                let (Some(order), Some(s)) = (v.order, client.orun) else {
                    return;
                };
                Intent::Crew {
                    epoch: s.epoch,
                    order,
                }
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

    /// Trace the block under the cursor. A span can reuse a post as its
    /// pivot, otherwise project from the adjacent face.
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
        // A live pin from another builder always takes precedence over a
        // private draft. Cancelling locally never changes the shared slot.
        if let Some(pin) = saved.and_then(|d| d.pin) {
            self.draft = None;
            self.first = None;
            self.redraw = false;
            self.turn = pin.turn;
        }
        let preview = if let Some(d) = self.draft {
            v.field = Some(d.field);
            Some(
                d.design
                    .compile(client.crew_player().unwrap_or_default())
                    .expect("bounded draft"),
            )
        } else {
            saved.filter(|_| !self.redraw)
        };
        if let Some(sheet) = preview {
            v.span = sheet.span;
            v.total = sheet.len();
            v.phase = if sheet.pin.is_some() {
                Phase::Build
            } else {
                Phase::Preview
            };
            v.turn = sheet.pin.map_or(self.turn, |p| p.turn);
            let Some(site) = sheet.pin.or_else(|| {
                aim.map(|(hit, face)| Site {
                    anchor: if sheet.span.is_some() && at(hit) == Some(Tile::Post) {
                        hit
                    } else {
                        face
                    },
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
                if v.phase == Phase::Build {
                    let job = room.yard.and_then(|y| y.job);
                    if let Some(j) = job.filter(|j| j.assembly.is_some()) {
                        v.manage = false;
                        v.order = client.orun_is_host.then(|| j.recall());
                        if let Some(a) = j.assembly.filter(|a| a.remaining != 0) {
                            v.assigned = a.load.map(|tile| Edit {
                                pos: j.target,
                                tile,
                            });
                        }
                    } else if client.orun_is_host
                        && job.is_none()
                        && room.yard.is_some()
                        && edits
                            .iter()
                            .any(|e| Assembly::structural(e.tile) && at(e.pos) != Some(e.tile))
                    {
                        v.order = Some(Order::Assemble);
                    }
                }
                if v.phase == Phase::Preview {
                    if !v.manage {
                        v.issue = Some(Outcome::HostOnly);
                    } else if !near(site.anchor) {
                        v.issue = Some(Outcome::OutOfReach);
                    } else if edits.iter().any(|e| protected(e.pos)) {
                        v.issue = Some(Outcome::Protected);
                    } else if edits.iter().any(|e| {
                        !client
                            .state()
                            .terrain()
                            .contains_key_real(e.pos.xy().wpos_to_cpos())
                    }) {
                        v.issue = Some(Outcome::Obstructed);
                    } else {
                        let op = match self.draft {
                            Some(d) if saved.and_then(|s| s.span) != Some(d.design) => {
                                Request::Span {
                                    site,
                                    design: d.design,
                                }
                            },
                            _ => Request::Pin(site),
                        };
                        v.command = Some(Intent::Drawing(op));
                    }
                }
                let span = sheet.span.is_some();
                v.project(edits, at, |e| {
                    if span && e.pos.z == site.anchor.z {
                        let base = e.pos - Cell::unit_z();
                        e.check_ground(
                            &client.state().terrain(),
                            at(base),
                            client.orun_sync.protected(base),
                        )?;
                    }
                    client.work_preview(e)
                });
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
            if self.assigned == Some(edit) {
                self.marks.push((edit.pos, Ink::Assigned));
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
                        Outcome::Bearing if self.span.is_some() => {
                            self.unsupported = true;
                            Ink::Blocked
                        },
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
fn a_paid_kit_is_visible_but_does_not_charge_or_offer_a_second_hand_placement() {
    let part = Edit {
        pos: Cell::zero(),
        tile: Tile::Footing,
    };
    let other = Edit {
        pos: Cell::unit_x(),
        ..part
    };
    let mut v = View {
        phase: Phase::Build,
        assigned: Some(part),
        ..View::default()
    };
    v.project(
        vec![part, other],
        |_| None,
        |edit| {
            assert_eq!(edit, other);
            Ok(())
        },
    );
    assert_eq!(v.marks, vec![
        (part.pos, Ink::Assigned),
        (other.pos, Ink::Next)
    ]);
    assert_eq!(v.command, Some(Intent::FitPart(other)));
    assert_eq!(v.bill.fill, 2);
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

#[test]
fn span_fields_wrap_and_a_level_walk_skips_the_base_selector() {
    let mut draft = Draft {
        design: Span {
            length: Span::MAX,
            rise: 2,
            spacing: 3,
            footings: true,
        },
        field: Field::Length,
    };
    let mut turn = 3;
    draft.change(&mut turn);
    assert_eq!(draft.design.length, Span::MIN);
    draft.select();
    draft.change(&mut turn);
    assert_eq!(draft.design.rise, 0);
    assert!(!draft.design.footings);
    draft.select();
    draft.change(&mut turn);
    assert_eq!(draft.design.spacing, 1);
    draft.select();
    assert_eq!(draft.field, Field::Turn);
    draft.change(&mut turn);
    assert_eq!(turn, 0);
    draft.select();
    draft.select();
    draft.change(&mut turn);
    draft.select();
    draft.select();
    assert_eq!(draft.field, Field::Base);
    draft.change(&mut turn);
    assert!(draft.design.footings);
}

#[test]
fn mark_a_missing_bank_even_while_another_board_is_ready() {
    let start = Edit {
        pos: Cell::zero(),
        tile: Tile::Post,
    };
    let bank = Edit {
        pos: Cell::unit_x() * 4,
        tile: Tile::Footing,
    };
    let mut v = View {
        phase: Phase::Build,
        span: Some(Span {
            footings: true,
            ..Span::default()
        }),
        ..View::default()
    };
    v.project(
        vec![bank, start],
        |_| None,
        |e| {
            if e == bank {
                Err(Outcome::Bearing)
            } else {
                Ok(())
            }
        },
    );
    assert!(v.unsupported);
    assert_eq!(v.marks, vec![
        (bank.pos, Ink::Blocked),
        (start.pos, Ink::Next)
    ]);
    assert_eq!(v.command, Some(Intent::FitPart(start)));
    assert_eq!((v.bill.fill, v.bill.boards), (2, 1));
}
