//! The card and its controls share a preview. A choice of parents is local
//! until the keeper explicitly confirms the pair.
use super::{
    CharacterState, Client, Dew, DewAction, Feedback, Instant, Talk, Uuid,
    nursery::{self, Care, Family},
};
use common::orun::{Snapshot, jug};

pub struct NurseryCard {
    pub family: Family,
    pub garden: bool,
    pub trays: bool,
    pub hint: &'static str,
    pub action: Option<Care>,
    pub harvest: bool,
}

impl NurseryCard {
    fn preview(
        d: Dew,
        f: Family,
        room: Snapshot,
        garden: bool,
        actor: Option<Uuid>,
        sneak: bool,
        trays: u8,
    ) -> Self {
        let owned = actor.is_some() && actor == d.owner;
        let picking =
            !garden && owned && f.keeper == actor && f.egg.is_none() && f.child.is_none();
        let gardener = d.owner.or_else(|| f.child.map(|y| y.birth.owner));
        let harvest = !garden && actor.is_some() && actor == gardener
            && room.jug.watered == jug::ROWS && f.pods <= nursery::PANTRY - 3;
        let (hint, action) = if sneak && harvest {
            ("orun-nest-harvest", Some(Care::Harvest))
        } else if !garden && let Some(y) = f.child {
            if Some(y.birth.owner) != actor {
                ("orun-nest-guest", None)
            } else if y.assigned {
                ("orun-nest-rest", Some(Care::Rest))
            } else if y.taught {
                ("orun-nest-resume", Some(Care::Teach))
            } else {
                ("orun-nest-teach", Some(Care::Teach))
            }
        } else if d.owner.is_none() {
            ("orun-nest-first", None)
        } else if !owned {
            ("orun-nest-guest", None)
        } else if garden {
            if f.keeper.is_some() {
                ("orun-nest-back", None)
            } else if !f.shaded && room.fill == 0 {
                ("orun-nest-earth", None)
            } else if !f.shaded {
                ("orun-nest-shade", Some(Care::Shade))
            } else if f.pods == 0 {
                ("orun-nest-empty", None)
            } else if !f.night {
                ("orun-nest-wait", None)
            } else {
                ("orun-nest-bond", Some(Care::Bond))
            }
        } else if f.egg.is_some() {
            ("orun-nest-busy", None)
        } else if f.keeper.is_some() && f.keeper != actor {
            ("orun-nest-guest", None)
        } else if f.keeper.is_none() {
            ("orun-nest-find", None)
        } else if f.pods < nursery::MEAL {
            if harvest {
                ("orun-nest-harvest", Some(Care::Harvest))
            } else {
                ("orun-nest-water", None)
            }
        } else if d.action != DewAction::Home || d.pouch > 0 {
            ("orun-nest-home", None)
        } else if trays != 3 {
            ("orun-nest-choose", None)
        } else {
            (
                "orun-nest-pair",
                Some(Care::Pair([d.individual, f.veilmist])),
            )
        };
        Self {
            family: f,
            garden,
            trays: picking,
            hint,
            action,
            harvest,
        }
    }
}

impl Client {
    pub fn nursery_card(&self, trays: u8) -> Option<NurseryCard> {
        let pos = self.position()?;
        let garden = nursery::near(nursery::garden(), pos);
        if !garden && !nursery::near(nursery::bench(), pos) {
            return None;
        }
        let d = self.dewgullet()?;
        let actor = self
            .uid()
            .and_then(|uid| self.player_list.get(&uid))
            .map(|p| p.uuid);
        let sneak = self
            .current::<CharacterState>()
            .is_some_and(|s| s.is_stealthy());
        Some(NurseryCard::preview(
            d, d.family?, self.orun?, garden, actor, sneak, trays,
        ))
    }

    pub fn tend_nursery(&mut self, trays: u8) -> bool {
        let Some(card) = self.nursery_card(trays) else {
            return false;
        };
        if let Some(care) = card.action
            && matches!(self.orun_feedback(), None | Some(Feedback::Result(_)))
            && let Some(dew) = self.dewgullet()
            && let Some(room) = self.orun
        {
            let individual = match care {
                Care::Shade | Care::Bond => card.family.veilmist,
                Care::Teach | Care::Rest => card.family.child.unwrap().birth.id,
                _ => dew.individual,
            };
            let talk = Talk {
                id: Uuid::new_v4(),
                individual,
                epoch: room.epoch,
                sequence: dew.sequence,
                install: None,
                care: Some(care),
            };
            let now = Instant::now();
            if let Some(journal) = &mut self.orun_journal
                && let Err(err) = journal.stage_carrier(talk, now)
            {
                self.storage_error(err, now);
            }
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_preview_requires_a_keeper_both_parents_and_food() {
        let owner = Uuid::new_v4();
        let mut f = Family {
            veilmist: Uuid::new_v4(),
            keeper: None,
            shaded: false,
            pods: 1,
            night: false,
            egg: None,
            seconds: 0,
            child: None,
        };
        let room = Snapshot {
            yard: None,
            tank: None,
            epoch: 1,
            revision: 10,
            felled: true,
            logs: 1,
            fill: 1,
            planked: true,
            gallery: 0,
            jug: jug::Jug {
                watered: 2,
                ..Default::default()
            },
            diverted: false,
            crop_flow: 0,
            route_mm: None,
        };
        let day = Dew {
            individual: Uuid::new_v4(),
            species: common_net::msg::orun::species::DEWGULLET.parse().unwrap(),
            owner: Some(owner),
            pos: jug::bed(),
            yaw: 0.,
            action: DewAction::Home,
            pouch: 0,
            sleeping: false,
            working: false,
            deliveries: 1,
            spills: 0,
            sequence: 14,
            dry_in: 100,
            cistern: None,
            family: Some(f),
            route_blocked: false,
        };
        let preview = |f, garden, owned: bool, sneak, trays| {
            NurseryCard::preview(day, f, room, garden, owned.then_some(owner), sneak, trays).action
        };
        assert_eq!(preview(f, true, true, false, 0), Some(Care::Shade));
        assert_eq!(preview(f, false, true, true, 0), Some(Care::Harvest));
        f.shaded = true;
        assert_eq!(preview(f, true, true, false, 0), None);
        f.night = true;
        assert_eq!(preview(f, true, true, false, 0), Some(Care::Bond));
        f.keeper = Some(owner);
        assert_eq!(preview(f, false, true, false, 3), Some(Care::Harvest));
        f.pods = 3;
        for trays in 0..3 {
            assert_eq!(preview(f, false, true, false, trays), None);
        }
        assert_eq!(preview(f, false, false, false, 3), None);
        assert_eq!(
            preview(f, false, true, false, 3),
            Some(Care::Pair([day.individual, f.veilmist]))
        );
        assert!(f.valid_for(&day));
        assert!(
            !Family {
                veilmist: day.individual,
                ..f
            }
            .valid_for(&day)
        );
        assert!(
            !Family {
                pods: nursery::PANTRY + 1,
                ..f
            }
            .valid_for(&day)
        );
    }
}
