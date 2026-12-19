//! The chalk tool only proposes one ordinary placement at a time. Never
//! apply a block locally or infer completion from a sent command.
use super::{Client, Feedback};
use common::{
    orun::{
        Intent, Outcome, REACH,
        crew::{Assembly, Order},
        work::{
            Bill, Edit, Tile,
            plan::{self, Landing, Request, Sheet, Site, Span},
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
    Feed(Cell),
    Turn,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Length,
    Rise,
    Spacing,
    Base,
    Mirror,
    Turn,
}

#[derive(Clone, Copy)]
enum Design {
    Span(Span),
    Landing(Landing),
}

#[derive(Clone, Copy)]
struct Draft {
    design: Design,
    field: Field,
}

impl Draft {
    fn select(&mut self) {
        use Field::*;
        self.field = match (self.design, self.field) {
            (Design::Landing(_), Length) => Mirror,
            (Design::Landing(_), Mirror) => Base,
            (Design::Span(_), Length) => Rise,
            (Design::Span(_), Rise) => Spacing,
            (Design::Span(d), Spacing) if d.rise > 0 => Base,
            (_, Turn) => Length,
            _ => Turn,
        };
    }

    fn change(&mut self, turn: &mut u8) {
        use Field::*;
        match (&mut self.design, self.field) {
            (_, Turn) => *turn = (*turn + 1) % 4,
            (Design::Landing(d), Length) => d.length = (d.length + 1) % (Landing::MAX + 1),
            (Design::Landing(d), Mirror) => d.mirror = !d.mirror,
            (Design::Landing(d), Base) => d.masonry = !d.masonry,
            (Design::Span(d), Length) => {
                d.length = if d.length == Span::MAX {
                    Span::MIN
                } else {
                    d.length + 1
                };
            },
            (Design::Span(d), Rise) => {
                d.rise = (d.rise + 1) % (Span::MAX_RISE + 1);
                d.footings &= d.rise != 0;
            },
            (Design::Span(d), Spacing) => d.spacing = 1 + d.spacing % Span::MAX_SPACING,
            (Design::Span(d), Base) => d.footings = !d.footings,
            _ => unreachable!("field outside the selected design"),
        }
    }
}

#[derive(Default)]
pub struct View {
    pub span: Option<Span>,
    pub landing: Option<Landing>,
    pub blocked_lane: bool,
    pub field: Option<Field>,
    pub unsupported: bool,
    pub phase: Phase,
    pub turn: u8,
    pub total: usize,
    pub done: usize,
    pub bill: Bill,
    /// Finished boards and cord in this yard. These are separate from hand
    /// stock.
    pub racks: Option<(i32, i32)>,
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
    Supply,
    Rotate,
    Lift,
    Landing,
}

impl Tool {
    pub fn input(&mut self, client: &mut Client, press: Press) {
        let v = &mut self.view;
        let cmd = match press {
            Press::Landing if matches!(v.phase, Phase::Start | Phase::Preview) => {
                self.draft = Some(Draft {
                    design: Design::Landing(v.landing.unwrap_or_default()),
                    field: Field::Length,
                });
                v.command = None;
                return;
            },
            Press::Lift if matches!(v.phase, Phase::Start | Phase::Preview) => {
                if let Some(d) = &mut self.draft {
                    d.select();
                } else {
                    self.draft = Some(Draft {
                        design: Design::Span(v.span.unwrap_or_default()),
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
            Press::Back | Press::Supply if v.phase == Phase::Build => {
                let (Some(order), Some(s)) = (v.order, client.orun) else {
                    return;
                };
                let order = if matches!(press, Press::Supply)
                    && v.racks.is_some()
                    && order == Order::Assemble
                {
                    Order::AssembleFromRacks
                } else {
                    order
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
            manage: client.orun_is_host || !client.orun_workshops.is_empty(),
            ..View::default()
        };
        let near = |p: Cell| {
            client.position().is_some_and(|feet| {
                (feet + Vec3::unit_z()).distance(p.as_::<f32>() + Vec3::broadcast(0.5)) <= REACH
            })
        };
        let at = |p| client.orun_sync.tile(p);
        let permitted = |sheet: Sheet, site: Site| client.orun_is_host
            || client.orun_workshops.iter().any(|w| sheet.edits(site).all(|e| w.permits(e)));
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
            let actor = client.crew_player().unwrap_or_default();
            let result = match d.design {
                Design::Span(span) => span.compile(actor),
                Design::Landing(landing) => landing.compile(actor),
            };
            Some(result.expect("bounded draft"))
        } else {
            saved.filter(|_| !self.redraw)
        };
        if let Some(sheet) = preview {
            v.span = sheet.span;
            v.landing = sheet.landing;
            v.total = sheet.len();
            v.phase = if sheet.pin.is_some() {
                Phase::Build
            } else {
                Phase::Preview
            };
            v.turn = sheet.pin.map_or(self.turn, |p| p.turn);
            let Some(site) = sheet.pin.or_else(|| {
                aim.map(|(hit, face)| Site {
                    anchor: if (sheet.span.is_some() && at(hit) == Some(Tile::Post))
                        || (sheet.landing.is_some() && at(hit) == Some(Tile::Bench))
                    {
                        hit
                    } else {
                        face
                    },
                    turn: self.turn,
                })
            }) else {
                // Until a site is known, quote the complete design without
                // credit for parts that might already be in the world.
                v.bill = plan::bill(sheet.edits(Site {
                    anchor: Cell::zero(),
                    turn: v.turn,
                }));
                self.view = v;
                return;
            };
            if let Err(reason) = sheet.allowed(site) {
                v.bill = plan::bill(sheet.edits(site));
                v.issue = Some(reason);
            } else {
                let mut edits = sheet.edits(site).collect::<Vec<_>>();
                // Aiming at a work face selects that unit first. A hidden or
                // unsupported unit never prevents a reachable one elsewhere.
                if let Some((_, face)) = aim {
                    edits.sort_by_key(|e| (e.pos - face).magnitude_squared());
                }
                v.manage &= permitted(sheet, site);
                if v.phase == Phase::Build {
                    let job = room.yard.and_then(|y| y.job);
                    if let Some(j) = job.filter(|j| j.assembly.is_some()) {
                        v.manage = false;
                        v.order = client.can_dispatch(j.recall()).then(|| j.recall());
                        if let Some(a) = j.assembly.filter(|a| a.remaining != 0) {
                            v.assigned = a.load.map(|tile| Edit {
                                pos: j.target,
                                tile,
                            });
                        }
                    } else if client.can_dispatch(Order::Assemble)
                        && job.is_none()
                        && room.yard.is_some()
                        && edits
                            .iter()
                            .any(|e| Assembly::structural(e.tile) && at(e.pos) != Some(e.tile))
                    {
                        v.order = Some(Order::Assemble);
                        if let Some(y) = room.yard
                            && edits.iter().any(|e| {
                                matches!(
                                    e.tile,
                                    Tile::Post
                                        | Tile::Stair
                                        | Tile::Floor
                                        | Tile::Beam
                                        | Tile::Panel
                                ) && at(e.pos) != Some(e.tile)
                            })
                        {
                            use common::orun::work::orders::Product;
                            let mut counts = (0, 0);
                            for (p, product, n) in client.orun_sync.racks(y) {
                                if !client.can_dispatch(Order::Supply { rack: p, product })
                                    || room.tank.is_some_and(|t| t.plan.holds(p))
                                {
                                    continue;
                                }
                                match product {
                                    Product::Boards => counts.0 += i32::from(n),
                                    Product::Cord => counts.1 += i32::from(n),
                                    _ => {},
                                }
                            }
                            v.racks = Some(counts);
                        }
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
                        let op = match self.draft.map(|d| d.design) {
                            Some(Design::Span(design))
                                if saved.and_then(|s| s.span) != Some(design) =>
                            {
                                Request::Span { site, design }
                            },
                            Some(Design::Landing(design))
                                if saved.and_then(|s| s.landing) != Some(design) =>
                            {
                                Request::Landing { site, design }
                            },
                            _ => Request::Pin(site),
                        };
                        v.command = Some(Intent::Drawing(op));
                    }
                }
                if sheet.landing.is_some() {
                    let grid = client.state().terrain();
                    v.mark_lane(&edits, site.anchor, |q| {
                        common::orun::work::loft::contact(&grid, q, at(q))
                    });
                }
                v.project(edits, at, |e| {
                    if (sheet.span.is_some() || sheet.landing.is_some()) && e.pos.z == site.anchor.z
                    {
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
                        if !permitted(sheet, site) {
                            v.issue = Some(Outcome::HostOnly);
                        }
                        for edit in sheet.edits(site) {
                            v.marks.push((edit.pos, Ink::Source));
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
    /// Combine the proposed structure with real terrain and show the
    /// exact lane the clock will use, including an alternate if needed.
    pub fn mark_lane(&mut self, edits: &[Edit], bench: Cell, at: impl Fn(Cell) -> Option<Tile>) {
        let lane = common::orun::work::feed_lane(bench, |p| {
            edits
                .iter()
                .find(|e| e.pos == p)
                .map(|e| e.tile)
                .or_else(|| at(p))
        });
        self.blocked_lane = lane.is_none();
        if let Some([first, second, bay]) = lane {
            let arrow = Ink::Feed(bench - first);
            self.marks
                .extend([(first, arrow), (second, arrow), (bay, Ink::Turn)]);
        }
    }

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
                        Outcome::Bearing if self.span.is_some() || self.landing.is_some() => {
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
        design: Design::Span(Span {
            length: Span::MAX,
            rise: 2,
            spacing: 3,
            footings: true,
        }),
        field: Field::Length,
    };
    let span = |d: Draft| match d.design {
        Design::Span(v) => v,
        _ => panic!(),
    };
    let mut turn = 3;
    draft.change(&mut turn);
    assert_eq!(span(draft).length, Span::MIN);
    draft.select();
    draft.change(&mut turn);
    assert_eq!(span(draft).rise, 0);
    assert!(!span(draft).footings);
    draft.select();
    draft.change(&mut turn);
    assert_eq!(span(draft).spacing, 1);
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
    assert!(span(draft).footings);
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

#[test]
fn check_the_turn_and_feed_lane_and_skip_a_prepaid_bench() {
    let anchor = Cell::new(12, 8, 0);
    let site = Site { anchor, turn: 0 };
    let mut turn = 0;
    let mut d = Draft {
        design: Design::Landing(Landing {
            length: Landing::MAX,
            ..Landing::default()
        }),
        field: Field::Length,
    };
    let edits = |draft: Draft| {
        let Design::Landing(s) = draft.design else {
            panic!()
        };
        s.compile(common::uuid::Uuid::from_u128(1))
            .unwrap()
            .edits(site)
            .collect::<Vec<_>>()
    };
    d.change(&mut turn);
    assert_eq!(edits(d).len(), 7);
    d.change(&mut turn);
    d.change(&mut turn);
    let lane = |draft: Draft, blocked: Option<Cell>| {
        let mut v = View::default();
        v.mark_lane(&edits(draft), anchor, |p| {
            (Some(p) == blocked).then_some(Tile::Fill)
        });
        assert_eq!(v.blocked_lane, v.marks.is_empty());
        v.marks
    };
    let x = Cell::unit_x();
    let y = Cell::unit_y();
    assert!(lane(d, Some(anchor - y)).is_empty());
    d.select();
    assert_eq!(d.field, Field::Mirror);
    d.change(&mut turn);
    assert!(
        edits(d)
            .iter()
            .any(|e| e.pos == anchor - y && e.tile == Tile::Post)
    );
    assert_eq!(lane(d, None), vec![
        (anchor + x, Ink::Feed(-x)),
        (anchor + x * 2, Ink::Feed(-x)),
        (anchor + y, Ink::Turn)
    ]);
    // A distant obstacle still permits turning on the first cell
    // and feeding from the side. A near one blocks both options.
    assert_eq!(
        lane(d, Some(anchor + x * 2))[0],
        (anchor + y, Ink::Feed(-y))
    );
    assert!(lane(d, Some(anchor + x)).is_empty());
    d.select();
    d.change(&mut turn);
    let mut v = View {
        phase: Phase::Build,
        assigned: Some(Edit {
            pos: anchor - Cell::unit_x(),
            tile: Tile::Footing,
        }),
        ..View::default()
    };
    v.project(
        edits(d),
        |p| (p == anchor).then_some(Tile::Bench),
        |_| Ok(()),
    );
    assert_eq!(v.done, 1);
    assert_eq!(v.bill, Bill::new(6, 2, 2, 2));
    let q = plan::Supplies::for_parts(v.bill, Bill::new(0, 0, 3, 0));
    assert_eq!(q.gather, Bill::new(6, 2, 0, 0));
    assert_eq!(q.spare.shingles, 1);
    d.select();
    d.change(&mut turn);
    assert_eq!(turn, 1);
    d.select();
    assert_eq!(d.field, Field::Length);
}
