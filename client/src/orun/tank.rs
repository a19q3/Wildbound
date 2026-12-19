use super::{Client, Feedback, Intent, Outcome};
use common::{
    comp::CharacterState,
    orun::{
        crew,
        tank::{self, Op, Plan},
        work,
    },
};
use vek::Vec3;

impl Client {
    pub fn tank_braced(&self, p: Plan) -> bool {
        self.orun_sync.tile(p.inlet() - Vec3::unit_z()) == Some(work::Tile::Footing)
    }

    pub fn tank_preview(&self, p: Plan) -> Result<(), Outcome> {
        use Outcome::*;
        let s = self.orun.ok_or(Unavailable)?;
        if !self.orun_is_host && !self.orun_workshops.iter().copied().any(|w| p.permitted(w)) {
            return Err(HostOnly);
        }
        if s.tank.is_some() {
            return Err(Reserved);
        }
        if s.joinery.free_elbows(false, self.dewgullet().is_some_and(|d| d.cistern.is_some())) <= 0 {
            return Err(NeedElbow);
        }
        if !matches!(self.orun_feedback(), None | Some(Feedback::Result(_))) {
            return Err(Busy);
        }
        if s.logs - i64::from(self.orun_builder.is_some()) < tank::TIMBER {
            return Err(NeedTimber);
        }
        if s.fill < tank::SOIL {
            return Err(NeedFill);
        }
        let grid = self.state().terrain();
        let feet = self.position().ok_or(Unavailable)?;
        let animals = self
            .dewgullet()
            .map(|d| d.pos)
            .into_iter()
            .chain(
                self.dewgullet()
                    .and_then(|d| d.family?.child.map(|y| y.pos)),
            )
            .chain(s.yard.map(|y| crew::centre(y.feet)));
        p.check(
            &grid,
            feet,
            true,
            |q| self.orun_sync.protected(q) || s.yard.is_some_and(|y| y.held(q)),
            |q| animals.clone().any(|a| work::occupied(q, a)),
        )?;
        if animals.chain([feet]).any(|a| p.blocks_exit(&grid, a, true)) {
            return Err(NoExit);
        }
        Ok(())
    }

    pub fn tank_action(&mut self, plan: Option<Plan>, interact: bool) {
        let Some(s) = self.orun else {
            return;
        };
        if !self.orun_is_host && !s.tank.map(|t| t.plan).or(plan)
            .is_some_and(|p| self.orun_workshops.iter().any(|&site| p.permitted(site)))
        {
            return;
        }
        if !matches!(self.orun_feedback(), None | Some(Feedback::Result(_))) {
            return;
        }
        let sneak = self
            .current::<CharacterState>()
            .is_some_and(|s| s.is_stealthy());
        let op = match s.tank {
            None if !interact => {
                let Some(p) = plan else {
                    return;
                };
                if self.tank_preview(p).is_err() {
                    return;
                }
                Op::Place(p)
            },
            None => return,
            Some(t) if interact && self.at_pool() => Op::Fetch(t.id),
            Some(t) if interact && sneak => Op::Drain(t.id),
            Some(t) if interact => Op::Fill(t.id),
            Some(t) if sneak => Op::Pack(t.id),
            Some(t) => Op::Water(t.id),
        };
        self.stage_intent(Intent::Tank { epoch: s.epoch, op }, s.revision);
    }
}
