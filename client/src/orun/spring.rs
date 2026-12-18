//! The encounter card and the Interact key use the same terrain observation.
use super::Client;
use common_net::msg::orun::{
    nursery::Family,
    spring::{Find, Glass, SWIM},
};

pub struct SpringCard {
    pub family: Family,
    pub place: Find,
    pub action: Option<Find>,
    pub hint: &'static str,
}

impl SpringCard {
    fn preview(family: Family, place: Find, keeper: bool, clear: bool) -> Self {
        let s = family.survey;
        let action =
            (keeper && clear && s.allows(place, family.night, family.pods)).then_some(place);
        use Find::*;
        let hint = match place {
            _ if !keeper => "orun-pollen-keeper",
            _ if !clear => "orun-spring-blocked",
            Listen(_) if action.is_some() => "orun-spring-step",
            Listen(i) if i > s.stops => "orun-spring-back",
            Listen(_) if s.clues() > 0 => "orun-spring-visit",
            Listen(_) => "orun-spring-west",
            Wake if s.swim > SWIM => "orun-spring-visit",
            Wake if !family.night => "orun-spring-noon",
            Wake if s.swim > 0 => "orun-spring-wait",
            Wake => "orun-spring-wake",
            Polish | Align if s.glass == Glass::Aligned => "orun-spring-visit",
            Polish if s.glass == Glass::Clear => "orun-spring-sight",
            Polish if family.pods == 0 => "orun-spring-food",
            Polish => "orun-spring-wipe",
            Align if s.glass == Glass::Fog => "orun-spring-fog",
            Align => "orun-spring-align",
            Chart if s.charted && family.shaded => "orun-spring-done",
            Chart if s.charted => "orun-spring-bind",
            Chart if action.is_none() => "orun-spring-unread",
            Chart => "orun-spring-chart",
        };
        Self {
            family,
            place,
            action,
            hint,
        }
    }
}

impl Client {
    pub fn spring_card(&self) -> Option<SpringCard> {
        let place = Find::at(self.position()?)?;
        let d = self.dewgullet()?;
        let family = d.family?;
        let actor = self
            .uid()
            .and_then(|u| self.player_list.get(&u))
            .map(|p| p.uuid);
        let keeper = actor.is_some() && actor == d.owner.or_else(|| family.child.map(|y| y.keeper));
        Some(SpringCard::preview(
            family,
            place,
            keeper,
            place.supported(|p| self.state().get_block(p)),
        ))
    }
}
