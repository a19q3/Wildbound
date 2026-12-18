//! Use the same station and gesture for the visible cue and the queued order.
use super::{Client, Instant, Uuid, Vec3};
use common_net::msg::orun::{
    pollen::{Bloom, STATIONS, Seed},
    wing::{self, Grove, Phase, TRUST, Task, UNFOLD},
};

pub struct WingCard {
    pub hint: &'static str,
    pub detail: &'static str,
    pub station: Bloom,
    pub seed: Option<Seed>,
    pub trips: u32,
    pub opening: f32,
    pub seconds: u16,
    pub action: Option<Task>,
    pub(super) individual: Uuid,
}

const HINT_RADIUS: f32 = 1.95;

impl WingCard {
    fn preview(
        campaign: &str,
        actor: Uuid,
        pos: Vec3<f32>,
        grove: Grove,
        gardener: bool,
        rows: i16,
        shelf: bool,
        opening: f32,
    ) -> Option<Self> {
        let here = wing::at(pos);
        let b = here.or_else(|| {
            STATIONS
                .into_iter()
                .find(|b| wing::root(*b).distance(pos) < HINT_RADIUS)
        })?;
        let cargo = grove.courier.and_then(|c| c.pollen);
        let seed = match b {
            Bloom::Sun => Some(Seed::Honey),
            Bloom::Wild => Some(Seed::Marsh),
            Bloom::Bell => cargo,
        };
        let mut card = Self {
            individual: grove.individual(campaign),
            station: b,
            seed,
            trips: grove.courier.map_or(0, |c| c.trips),
            seconds: 0,
            action: None,
            opening: 0.,
            hint: "orun-wing-away",
            detail: match seed {
                Some(Seed::Honey) => "orun-wing-honey",
                Some(Seed::Marsh) => "orun-wing-marsh",
                None => "orun-wing-route",
            },
        };
        if !grove.visible() {
            return Some(card);
        }
        card.hint = match grove.phase {
            Phase::Out(k, _) | Phase::Return(k, _) => {
                card.seed = Some(k);
                card.detail = "orun-wing-route";
                if matches!(grove.phase, Phase::Out(..)) {
                    "orun-wing-out"
                } else if grove.courier.is_some() {
                    "orun-wing-back"
                } else {
                    "orun-wing-fled"
                }
            },
            Phase::Visit(k, t) if wing::donor(k) == b => {
                card.opening =
                    (1. - f32::from(t.saturating_sub(TRUST)) / f32::from(UNFOLD)).min(opening);
                if here.is_none() {
                    "orun-wing-foot"
                } else if t > TRUST {
                    card.action = Some(Task::Reach(k));
                    "orun-wing-wait"
                } else if opening < 1. {
                    "orun-wing-hold"
                } else {
                    card.seconds = t.div_ceil(30);
                    card.action = Some(Task::Bond(k));
                    "orun-wing-hand"
                }
            },
            Phase::Visit(k, _) => {
                card.seed = Some(k);
                card.detail = "orun-wing-route";
                "orun-wing-other"
            },
            Phase::Perched if here.is_none() => "orun-wing-foot",
            Phase::Perched if b == Bloom::Bell => {
                if let Some(k) = cargo {
                    if !gardener {
                        "orun-wing-gardener"
                    } else if shelf {
                        "orun-wing-shelf"
                    } else if rows < k.rows() {
                        "orun-wing-dry"
                    } else {
                        card.action = Some(Task::Collect(k));
                        "orun-wing-save"
                    }
                } else {
                    "orun-wing-choose"
                }
            },
            Phase::Perched => {
                if let Some(c) = grove.courier {
                    if c.keeper == actor {
                        card.action = Some(Task::Send(seed?));
                        if cargo.is_some() {
                            "orun-wing-replace"
                        } else {
                            "orun-wing-send"
                        }
                    } else {
                        "orun-wing-keeper"
                    }
                } else {
                    card.opening = opening;
                    if opening < 1. {
                        "orun-wing-hold"
                    } else {
                        card.action = Some(Task::Invite(seed?));
                        "orun-wing-invite"
                    }
                }
            },
        };
        Some(card)
    }
}

impl Client {
    pub fn wing_card(&self) -> Option<WingCard> {
        let pos = self.position()?;
        let actor = self.player_list.get(&self.uid()?)?.uuid;
        let d = self.dewgullet()?;
        let f = d.family?;
        let gardener = d.owner.or_else(|| f.child.map(|y| y.keeper)) == Some(actor);
        let opening = self
            .flower_visit
            .map_or(0., |a| a.opening(pos, Instant::now()));
        WingCard::preview(
            &self.server_info.orun.as_ref()?.campaign,
            actor,
            pos,
            f.grove,
            gardener,
            self.orun?.jug.watered,
            f.plot.seed.is_some(),
            opening,
        )
    }
}

#[test]
fn no_flower_cue_can_claim_the_chart_rail_or_locker() {
    use common_net::msg::orun::voyage::{Chart, Station};
    for flower in STATIONS {
        let root = wing::root(flower);
        let petal = wing::downwind(flower);
        for station in [Station::Board, Station::Locker] {
            let toward = (station.pos() - root).normalized();
            assert_eq!(Chart::default().at(root + toward * HINT_RADIUS), None);
            let toward = (station.pos() - petal).normalized();
            assert_eq!(Chart::default().at(petal + toward * 0.87), None);
        }
        for other in STATIONS.into_iter().filter(|b| *b != flower) {
            assert!(root.distance(wing::root(other)) > HINT_RADIUS * 2.);
        }
    }
}

#[test]
fn only_show_the_action_for_this_hand_this_flower_and_this_phase() {
    use Seed::*;
    use wing::{Courier, Phase::*, Task::*};
    let actor = Uuid::new_v4();
    let id = wing::identity("home");
    let view = |phase, courier, b, opening| {
        WingCard::preview(
            "host",
            actor,
            wing::downwind(b),
            Grove {
                phase,
                courier,
                taken: false,
            },
            true,
            1,
            false,
            opening,
        )
        .unwrap()
    };
    let honey = Bloom::Sun;
    assert_eq!(view(Perched, None, honey, 0.9).action, None);
    assert_eq!(view(Perched, None, honey, 1.).action, Some(Invite(Honey)));
    assert_eq!(
        view(Visit(Honey, TRUST + 1), None, honey, 1.).action,
        Some(Reach(Honey))
    );
    assert_eq!(
        view(Visit(Honey, TRUST), None, honey, 1.).action,
        Some(Bond(Honey))
    );
    assert_eq!(
        view(Visit(Honey, TRUST), None, Bloom::Wild, 1.).action,
        None
    );
    let mut c = Courier {
        id,
        keeper: actor,
        first: Honey,
        trips: 1,
        pollen: Some(Honey),
    };
    assert_eq!(view(Perched, Some(c), Bloom::Bell, 0.).action, None);
    assert_eq!(
        view(Perched, Some(c), Bloom::Wild, 0.).action,
        Some(Send(Marsh))
    );
    c.keeper = Uuid::new_v4();
    c.pollen = Some(Marsh);
    let bell = view(Perched, Some(c), Bloom::Bell, 0.);
    assert_eq!(bell.individual, id);
    assert_eq!(bell.action, Some(Collect(Marsh)));
    assert_eq!(view(Perched, Some(c), Bloom::Wild, 0.).action, None);
}
