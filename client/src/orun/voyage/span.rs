use super::{Action, Chart, Client, Crossing, Site, Station, Uuid, VoyageCard};
use crate::orun::drawing::Ink;
use common::orun::{
    self,
    work::{Bill, Edit, plan::Span},
};
use vek::Vec3;

/// A local cut list expires with the sailing or a replacement drawing.
#[derive(Clone, Copy)]
pub(crate) struct CutList {
    voyage: Uuid,
    original: Crossing,
    selected: Option<Crossing>,
}

impl CutList {
    pub(super) fn new(voyage: Uuid, original: Crossing, last: Option<Self>) -> Self {
        last.filter(|c| c.voyage == voyage && c.original == original)
            .unwrap_or(Self {
                voyage,
                original,
                selected: Some(original),
            })
    }

    fn cycle(&mut self, arch: bool) {
        self.selected = match self.selected {
            Some(c) if c.length > Span::MIN => Some(Crossing {
                length: c.length - 1,
                ..c
            }),
            Some(_) if arch => None,
            _ => Some(self.original),
        };
    }
}

#[derive(Default)]
pub(super) struct Dock {
    pub stock: Bill,
    pub current: Option<Crossing>,
    pub cuts: Option<CutList>,
}

#[derive(Default)]
pub struct SpanCard {
    pub length: u8,
    pub rise: u8,
    pub legs: i32,
    pub boards: i64,
    pub soil: i64,
    pub available: i64,
    pub marks: Vec<(Vec3<i32>, Ink)>,
}

impl Dock {
    fn funded(&self, bill: Bill) -> bool {
        self.stock.fill > bill.fill && self.stock.boards >= bill.boards
    }

    pub(super) fn can_sail(&self, c: Crossing) -> bool {
        self.current
            .is_some_and(|source| source.author == c.author && source.source == c.source)
            && c.layout().is_some_and(|l| self.funded(l.bill))
    }

    pub(super) fn preview(&self, card: &mut VoyageCard, chart: &Chart, pos: Vec3<f32>, now: i64) {
        let Some(t) = &chart.passage else { return };
        let dock = card.station == Some(Station::Board);
        let c = if dock && !t.packed() {
            let Some(menu) = self.cuts else { return };
            let Some(c) = menu.selected else {
                card.notes = "orun-cross-arch";
                return;
            };
            c
        } else if let Some(c) = t.span {
            c
        } else {
            return;
        };
        let Some(layout) = c.layout() else { return };
        card.title = "orun-cross-title";
        card.span = SpanCard {
            length: c.length,
            rise: c.source.rise,
            legs: layout.legs as i32,
            boards: layout.bill.boards,
            soil: layout.bill.fill,
            available: self.stock.boards,
            ..Default::default()
        };
        if dock {
            card.route = "orun-cross-bill";
            card.notes = if t.packed() {
                "orun-cross-terms"
            } else if chart.plan.is_some() {
                "orun-cross-cycle"
            } else {
                "orun-cross-cut"
            };
            if t.packed() {
                card.action = Some(Action::LoadDeck(false));
                card.hint = "orun-sail-unload";
            } else if self.funded(layout.bill) {
                card.action = Some(Action::LoadSpan(c));
                card.hint = "orun-cross-pack";
            } else {
                card.action = None;
                card.hint = "orun-cross-short";
            }
            return;
        }
        if card.station != Some(Station::Pier) || chart.site == Site::Salvaged {
            return;
        }
        let install = chart.site == Site::Empty;
        let ready = chart.can_work(now, install)
            && (pos + Vec3::unit_z())
                .distance(Crossing::centre().as_::<f32>() + Vec3::broadcast(0.5))
                <= orun::REACH
            && !layout
                .parts
                .iter()
                .any(|e| orun::work::occupied(e.pos, pos));
        card.target = None;
        card.action = ready.then_some(Action::FitDeck(install));
        card.route = if install {
            "orun-cross-cargo"
        } else {
            "orun-cross-remove"
        };
        card.notes = "orun-cross-terms";
        card.hint = if !ready {
            "orun-sail-step"
        } else if install {
            "orun-cross-fit"
        } else {
            "orun-cross-lift"
        };
        card.span.marks = VoyageCard::crossing_marks(&layout.parts, install, ready);
    }
}

impl VoyageCard {
    pub fn crossing_marks(parts: &[Edit], install: bool, ready: bool) -> Vec<(Vec3<i32>, Ink)> {
        parts
            .iter()
            .map(|edit| {
                let ink = if !ready {
                    Ink::Blocked
                } else if !install {
                    Ink::Waiting
                } else if edit.pos.z < Crossing::centre().z {
                    Ink::Source
                } else {
                    Ink::Ready
                };
                (edit.pos, ink)
            })
            .collect()
    }
}

impl Client {
    pub fn cycle_voyage_span(&mut self) {
        let Some(t) = self.orun_chart.passage.as_ref() else {
            return;
        };
        if !self.crew_player().is_some_and(|actor| self.commands_boat(actor))
            || !t.flooded
            || t.packed()
            || self.position().and_then(|p| self.orun_chart.at(p)) != Some(Station::Board)
        {
            return;
        }
        let Some(c) = self
            .orun
            .and_then(|s| s.joinery.drawing)
            .and_then(Crossing::from_sheet)
        else {
            return;
        };
        let mut menu = CutList::new(t.id, c, self.orun_span);
        menu.cycle(self.orun_chart.plan.is_some());
        self.orun_span = Some(menu);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common_net::msg::orun::voyage::{self, Kit, Passage, Port, Seat, TreadPlan};

    fn crossing() -> (Chart, Crossing) {
        let author = Uuid::new_v4();
        let c = Crossing {
            author,
            source: Span {
                length: 9,
                rise: 0,
                spacing: 2,
                footings: false,
            },
            length: 9,
        };
        let chart = Chart {
            passage: Some(Passage {
                id: Uuid::new_v4(),
                encounter: 2,
                opens: 0,
                packages: [[0; 32], voyage::package()],
                flooded: true,
                span: None,
                deck: None,
                crew: vec![Seat {
                    keeper: author,
                    kit: Some(Kit::Pot),
                    cargo: Some(Uuid::new_v4()),
                }],
            }),
            first_landing: Some(1),
            plan: Some(TreadPlan {
                author,
                revision: 2,
                version: 1,
            }),
            ..Default::default()
        };
        (chart, c)
    }

    #[test]
    fn only_the_copy_is_trimmed_and_its_materials_follow_it_to_the_pier() {
        let (mut chart, original) = crossing();
        let id = chart.passage.as_ref().unwrap().id;
        let mut cuts = CutList::new(id, original, None);
        let card = |chart: &Chart, cuts: CutList, at, chalk, current| {
            let dock = Dock {
                stock: Bill {
                    boards: 8,
                    fill: 3,
                    ..Default::default()
                },
                current,
                cuts: Some(cuts),
            };
            let station = if chart.port == Port::Orun {
                Station::Board
            } else {
                Station::Pier
            };
            VoyageCard::preview(
                chart,
                at,
                original.author,
                true,
                false,
                station.pos(),
                dock,
                chalk,
                None,
                false,
                None,
            )
            .unwrap()
        };
        let board = |cuts| card(&chart, cuts, 0, true, Some(original));
        assert_eq!(board(cuts).action, None);
        assert_eq!(board(cuts).span.boards, 11);
        for _ in 0..4 {
            cuts.cycle(true);
        }
        let short = cuts.selected.unwrap();
        assert_eq!((short.length, short.source.length), (5, 9));
        let cargo = board(cuts);
        assert_eq!(
            (cargo.span.boards, cargo.span.soil, cargo.span.legs),
            (7, 2, 1)
        );
        assert_eq!(cargo.action, Some(Action::LoadSpan(short)));
        assert_eq!(
            CutList::new(Uuid::new_v4(), original, Some(cuts)).selected,
            Some(original)
        );
        for _ in 0..3 {
            cuts.cycle(true);
        }
        assert_eq!(board(cuts).notes, "orun-cross-arch");
        cuts.cycle(true);
        assert_eq!(cuts.selected, Some(original));
        chart.passage.as_mut().unwrap().span = Some(short);
        assert_eq!(card(&chart, cuts, 0, false, None).action, None);
        assert_eq!(
            card(&chart, cuts, 0, false, Some(original)).action,
            Some(Action::Depart)
        );
        chart.port = Port::Pelagos;
        let pier = |c: &Chart, at| card(c, cuts, at, true, None);
        let fit = pier(&chart, 0);
        assert_eq!(fit.action, Some(Action::FitDeck(true)));
        assert_eq!(
            fit.span.marks.iter().filter(|e| e.1 == Ink::Source).count(),
            3
        );
        assert_eq!(
            fit.span.marks.iter().filter(|e| e.1 == Ink::Ready).count(),
            5
        );
        chart.site = Site::Installed;
        let lift = pier(&chart, 0);
        assert_eq!(lift.action, Some(Action::FitDeck(false)));
        assert_eq!(
            lift.span
                .marks
                .iter()
                .filter(|e| e.1 == Ink::Waiting)
                .count(),
            8
        );
        assert_eq!(pier(&chart, voyage::CONTACT).action, None);
        chart.site = Site::Salvaged;
        assert_eq!(pier(&chart, 0).action, None);
    }

    #[test]
    fn prior_landings_keep_their_stations_but_cannot_claim_new_cargo() {
        let (mut c, span) = crossing();
        c.port = Port::Pelagos;
        c.passage.as_mut().unwrap().packages[1] = voyage::DELTA_51;
        assert!(voyage::supported(voyage::DELTA_51));
        assert_eq!(c.at(Station::Salt.pos()), Some(Station::Salt));
        assert!(c.jaw(1).is_some() && c.shore(1).is_some());
        let t = c.passage.as_mut().unwrap();
        t.span = Some(span);
        assert!(t.cargo_bill().is_none());
        t.packages[1] = voyage::package();
        t.deck = c.plan;
        assert!(t.cargo_bill().is_none());
        t.packages[1] = voyage::CALDERA_51;
        assert!(voyage::supported(t.packages[1]));
        assert_eq!(t.destination(), Port::Mordane);
    }
}
