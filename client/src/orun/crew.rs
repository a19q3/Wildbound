use super::{CharacterState, Client, Feedback, Uuid};
use common::orun::{
    Intent,
    crew::Order,
    work::{Edit, Tile},
};

impl Client {
    pub(super) fn crew_player(&self) -> Option<Uuid> {
        self.player_list.get(&self.uid()?).map(|p| p.uuid)
    }

    pub fn can_dispatch(&self, order: Order) -> bool {
        self.orun_is_host || self.orun_workshop.zip(self.crew_player()).is_some_and(|(site, actor)|
            self.orun.as_ref().is_some_and(|s| site.permits_crew(s, actor, order)))
    }

    pub fn crew_member(&self) -> bool {
        self.orun_is_host || self.orun_workshop.is_some()
            || self
                .orun
                .and_then(|s| s.yard?.grant)
                .is_some_and(|g| Some(g.builder) == self.crew_player())
    }

    pub fn order_crew(&mut self, order: Order) {
        if let Some(s) = self.orun
            && matches!(self.orun_feedback(), None | Some(Feedback::Result(_)))
        {
            self.stage_intent(
                Intent::Crew {
                    epoch: s.epoch,
                    order,
                },
                s.revision,
            );
        }
    }

    pub fn wet_eaves(&self, near: vek::Vec3<i32>, radius: u32) -> Vec<common::orun::work::eaves::Drip> {
        let grid = self.state().terrain();
        let survey = common::orun::work::eaves::Survey {
            grid: &grid,
            tile: |p| self.installed_work(p),
        };
        let edits = self.orun_sync.installations().filter(|e| {
            e.pos.x.abs_diff(near.x) <= radius && e.pos.y.abs_diff(near.y) <= radius
        });
        survey.wet(edits, &self.state().weather_grid())
    }

    // Compare complete walks against static collision. A passing keeper can
    // pause the chosen job, but does not change which rack the chalk names.
    pub fn frame_order(&self, edit: Edit) -> Option<Order> {
        use common::orun::{Outcome, crew::Ground};
        let room = self.orun?;
        let yard = room.yard?;
        let beam = edit.pos;
        if edit.tile != Tile::Beam || !yard.contains(beam)
            || yard.job.is_some() || !matches!(self.work_preview(edit), Ok(()) | Err(Outcome::NeedBoards))
        {
            return None;
        }
        let grid = self.state().terrain();
        let drips = self.wet_eaves(yard.source, common::orun::crew::RADIUS as u32 + 1);
        let ground = Ground { drips: &drips, grid: &grid, actors: &[] };
        self.orun_sync.racks(yard)
            .filter_map(|(p, product, n)| (product == common::orun::work::orders::Product::Boards).then_some((p, n > 0)))
            .filter(|&(rack, _)| self.can_dispatch(Order::Frame {rack,beam}))
            .filter(|(p, _)| !room.tank.is_some_and(|t| t.plan.holds(*p)))
            .min_by_key(|&(rack, ready)| {
                let steps = ground.frame(yard, rack, beam, false, false)
                    .map(|t| t.approach.len() + t.loaded.len() + t.home.len());
                (steps.is_none(), !ready, steps, rack.into_array())
            })
            .map(|(rack, _)| Order::Frame { rack, beam })
    }

    /// Interact operates the pile. Primary always keeps the hand tool.
    pub fn crew_control(&self, tile: Tile, edit: Option<Edit>) -> (&'static str, Option<Order>) {
        let host = self.orun_is_host;
        let sneak = self
            .current::<CharacterState>()
            .is_some_and(|s| s.is_stealthy());
        let Some(y) = self.orun.and_then(|s| s.yard) else {
            return if (host || self.orun_workshop.is_some()) && tile == Tile::Cut {
                (
                    "orun-crew-pitch",
                    edit.and_then(|e| {
                        e.pos
                            .z
                            .checked_add(1)
                            .map(|z| Order::Pitch(e.pos.with_z(z)))
                            .filter(|&order| self.can_dispatch(order))
                    }),
                )
            } else {
                ("orun-crew-no-yard", None)
            };
        };
        if let Some(run) = self.orun.and_then(|s| s.arch_run) {
            return (run.hint(), None);
        }
        if !self.crew_member() {
            return ("orun-crew-watch", None);
        }
        if let Some(j) = y.job {
            let mine = Some(j.actor) == self.crew_player();
            if j.assembly.is_some() {
                if !self.can_dispatch(j.recall()) { return ("orun-crew-watch", None); }
                let hint = if matches!(j.recall(), Order::Receive { .. }) {
                    "orun-haul-receive"
                } else { "orun-crew-cancel" };
                return (hint, sneak.then(|| j.recall()));
            }
            if j.pause == Some(common::orun::crew::Pause::StoreFull) && (host || mine) {
                return ("orun-crew-return", Some(Order::Cancel));
            }
            if j.freight.is_some() && self.can_dispatch(j.recall()) {
                let hint = if j.carrying { "orun-haul-receive" }
                    else if j.freight.is_some_and(|f| f.trips == 0) { "orun-frame-release" }
                    else { "orun-haul-recall" };
                return (hint, sneak.then_some(j.recall()));
            }
            if sneak && (host || mine) {
                return ("orun-crew-cancel", Some(Order::Cancel));
            }
            if host && !mine {
                return ("orun-crew-adopt", Some(Order::Adopt));
            }
            if mine {
                return ("orun-crew-pause", None);
            }
            return ("orun-crew-watch", None);
        }
        if sneak && self.can_dispatch(Order::Pack) {
            return ("orun-crew-pack", Some(Order::Pack));
        }
        if !host
            && let Some(g) = y.grant
            && !g.footing
        {
            return (
                if g.deck {
                    "orun-crew-deck"
                } else {
                    "orun-crew-spent"
                },
                None,
            );
        }
        if matches!(tile, Tile::Footing | Tile::Beam) && edit.is_some_and(|e| !y.contains(e.pos)) {
            return ("orun-crew-limits", None);
        }
        if (host || self.orun_workshop.is_some()) && tile == Tile::Beam {
            let order = edit.and_then(|e| self.frame_order(e));
            return (if order.is_some() { "orun-frame-send" } else { "orun-frame-setup" }, order);
        }
        if tile == Tile::Footing {
            return (
                "orun-crew-order",
                edit.filter(|e| self.work_preview(*e).is_ok())
                    .map(|e| Order::Brace(e.pos)),
            );
        }
        if host {
            ("orun-crew-select", None)
        } else {
            ("orun-crew-select-guest", None)
        }
    }
}
