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
        self.orun_is_host || self.crew_player().zip(self.orun.as_ref()).is_some_and(|(actor, s)|
            self.orun_workshops.iter().any(|site| site.permits_crew(s, actor, order)))
    }

    pub fn crew_member(&self) -> bool {
        self.orun_is_host || !self.orun_workshops.is_empty()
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

    /// Compare an active board order on the present floor and after one
    /// proposed edit. Ignore passing actors and temporary rain preferences.
    pub fn board_turn_preview(&self, edit: Edit) -> Option<bool> {
        let room = self.orun?;
        let yard = room.yard?;
        let job = yard.job?;
        let f = job.freight?;
        if f.product != common::orun::work::orders::Product::Boards || f.trips == 0
            || !self.orun_sync.settled(&room) || !yard.contains(edit.pos)
        {
            return None;
        }
        compare_turn(&self.state().terrain(), yard, job.target, f, job.carrying, edit)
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
                let f = common::orun::crew::Freight::pair(
                    common::orun::work::orders::Product::Boards, Some(beam),
                );
                let steps = ground.freight(yard, rack, f, false).ok()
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
            return if (host || !self.orun_workshops.is_empty()) && tile == Tile::Cut {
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
        if (host || !self.orun_workshops.is_empty()) && tile == Tile::Beam {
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

// Only the edited chunk is copied. No cached terrain, job or stock is mutated.
fn compare_turn(
    grid: &common::terrain::TerrainGrid, yard: common::orun::crew::Yard,
    rack: vek::Vec3<i32>, f: common::orun::crew::Freight, carrying: bool, edit: Edit,
) -> Option<bool> {
    use common::{
        orun::crew::{Ground, Pause, RADIUS},
        terrain::CoordinateConversions,
        vol::{ReadVol, SampleVol, WriteVol},
    };
    // Operating an existing station does not change the route.
    if grid.get(edit.pos).ok()?.is_solid() == edit.tile.block().is_solid() {
        return None;
    }
    let min = yard.source.xy() - RADIUS;
    let max = yard.source.xy() + RADIUS;
    let lo = min.wpos_to_cpos();
    let hi = max.wpos_to_cpos();
    for x in lo.x..=hi.x {
        for y in lo.y..=hi.y {
            if !grid.contains_key_real(vek::Vec2::new(x, y)) {
                return None;
            }
        }
    }
    let probe = |grid| Ground { grid, actors: &[], drips: &[] }
        .freight(yard, rack, f, carrying);
    let before = probe(grid);
    let mut after = grid.sample(vek::Aabr { min, max }).ok()?;
    after.set(edit.pos, edit.tile.block()).ok()?;
    match (before, probe(&after)) {
        (Ok(_), Err(Pause::Turn(_))) => Some(false),
        (Err(Pause::Turn(_)), Ok(_)) => Some(true),
        _ => None,
    }
}

#[test]
fn chalk_compares_real_clearance_without_touching_the_pending_load_or_floor() {
    use common::{
        orun::{self, crew::{Freight, LoadAxis, Yard}, work::orders::Product},
        terrain::{CoordinateConversions, MapSizeLg, TerrainChunk, TerrainGrid},
        vol::{ReadVol, WriteVol},
    };
    use std::sync::Arc;
    use vek::{Vec2, Vec3};
    let p = orun::world(Vec2::new(112, 400)).with_z(orun::SEA + 24);
    let up = Vec3::unit_z();
    let rack = p + Vec3::unit_x();
    let yard = Yard {
        source: p + Vec3::unit_y(), feet: p, worker: Uuid::new_v4(), grant: None, job: None,
    };
    let mut grid = TerrainGrid::new(
        MapSizeLg::new(Vec2::new(7, 7)).unwrap(),
        Arc::new(TerrainChunk::water(orun::SEA)),
    ).unwrap();
    let mut f = Freight::pair(Product::Boards, None);
    f.axis = LoadAxis::X;
    let edit = Edit { pos: p + up * 2, tile: Tile::Panel };
    assert_eq!(compare_turn(&grid, yard, rack, f, true, edit), None);
    grid.insert(p.xy().wpos_to_cpos(), Arc::new(TerrainChunk::water(orun::SEA)));
    for foot in [p, yard.source] {
        grid.set(foot - up, Tile::Footing.block()).unwrap();
    }
    let before = *grid.get(edit.pos).unwrap();
    assert_eq!(compare_turn(&grid, yard, rack, f, true, edit), Some(false));
    assert_eq!(*grid.get(edit.pos).unwrap(), before);
    grid.set(edit.pos, edit.tile.block()).unwrap();
    let cut = Edit { tile: Tile::Cut, ..edit };
    assert_eq!(compare_turn(&grid, yard, rack, f, true, cut), Some(true));
    assert_eq!(*grid.get(edit.pos).unwrap(), edit.tile.block());
    f.axis = LoadAxis::Y;
    assert_eq!(compare_turn(&grid, yard, rack, f, true, cut), None);
}
