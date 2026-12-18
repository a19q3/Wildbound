use super::*;
use common_net::msg::orun::mist::{BANK, DRINK, ROOT, Site, Task};

pub struct MistCard {
    pub family: nursery::Family,
    pub site: Site,
    pub hint: &'static str,
    pub lead: &'static str,
    pub action: Option<Task>,
}

impl MistCard {
    pub(super) fn preview(
        f: nursery::Family,
        site: Site,
        keeper: bool,
        clear: bool,
        sneak: bool,
    ) -> Self {
        let l = f.lane;
        let blocked = site == Site::Lamp && !keeper;
        let action = l
            .task(site, f.shaded, f.egg.is_some(), f.pods, sneak)
            .filter(|t| !blocked && (clear || *t == Task::Light));
        let hint = match action {
            Some(Task::Print) => "orun-mist-print",
            Some(Task::Dew) => "orun-mist-dew",
            Some(Task::Weave) => "orun-mist-weave",
            Some(Task::Screen) => "orun-mist-screen",
            Some(Task::Light) => "orun-mist-light",
            Some(Task::Pick) => "orun-mist-pick",
            _ if blocked => "orun-mist-owner",
            _ if !clear => "orun-mist-blocked",
            _ if site != Site::Lamp => "orun-mist-marked",
            _ if !l.matched() => "orun-mist-compare",
            _ if sneak => "orun-mist-stand",
            _ if l.ripe => "orun-mist-full",
            _ if f.egg.is_some() => "orun-mist-rest",
            _ if l.spent => "orun-mist-spent",
            _ if !f.night => "orun-mist-dusk",
            _ if l.leg < BANK => "orun-mist-out",
            _ if l.leg < DRINK => "orun-mist-drink",
            _ if l.leg < ROOT => "orun-mist-back",
            _ => "orun-mist-pour",
        };
        let lead = if !l.pool {
            "orun-mist-reed"
        } else if !l.saddle {
            "orun-mist-pass"
        } else if site != Site::Lamp {
            "orun-mist-garden"
        } else if l.covered {
            "orun-mist-stop"
        } else {
            "orun-mist-cycle"
        };
        Self {
            family: f,
            site,
            hint,
            lead,
            action,
        }
    }
}

impl Client {
    pub fn mist_card(&self) -> Option<MistCard> {
        let site = Site::at(self.position()?)?;
        let f = self.dewgullet()?.family?;
        let actor = self.player_list.get(&self.uid()?)?.uuid;
        let sneak = self
            .current::<CharacterState>()
            .is_some_and(|s| s.is_stealthy());
        Some(MistCard::preview(
            f,
            site,
            f.keeper.is_none_or(|k| k == actor),
            site.supported(|p| self.state().get_block(p)),
            sneak,
        ))
    }
}
