//! A workstation has one paid slot and one four-piece output rack. Waiting
//! requests are free. Only the next batch can claim space or materials.
use super::{Bill, Cycle, Edit, Fire, Outcome, TerrainGrid, Tile};
use serde::{Deserialize, Serialize};
use vek::Vec3;

pub const CAPACITY: u8 = 4;
const BATCH: u8 = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Product {
    Boards,
    Charcoal,
    Sleeves,
    Copper,
    Cord,
}

impl Product {
    pub fn select(tool: Tile, site: Tile) -> Option<Self> {
        Some(match (tool, site) {
            (Tile::Bench, Tile::Bench) => Self::Boards,
            (Tile::DryingRack, Tile::DryingRack) => Self::Cord,
            (Tile::Kiln, Tile::Kiln) => Self::Charcoal,
            (Tile::Sleeve, Tile::Kiln) => Self::Sleeves,
            (Tile::Valve, Tile::Kiln) => Self::Copper,
            _ => return None,
        })
    }

    pub fn station(self) -> Tile {
        match self {
            Self::Boards => Tile::Bench,
            Self::Cord => Tile::DryingRack,
            _ => Tile::Kiln,
        }
    }

    fn fire(self) -> Option<Fire> {
        match self {
            Self::Boards | Self::Cord => None,
            Self::Charcoal => Some(Fire::Coal),
            Self::Sleeves => Some(Fire::Ceramic),
            Self::Copper => Some(Fire::Copper),
        }
    }

    pub fn pair(self) -> Bill { self.recipe().output }

    fn output(self, ready: u8) -> Bill {
        let n = i64::from(ready);
        match self {
            Self::Cord => Bill { cord: n, ..Bill::default() },
            Self::Boards => Bill {
                boards: n,
                ..Bill::default()
            },
            Self::Charcoal => Bill {
                coal: n,
                ..Bill::default()
            },
            Self::Sleeves => Bill {
                sleeves: n,
                ..Bill::default()
            },
            Self::Copper => Bill {
                blanks: n,
                ..Bill::default()
            },
        }
    }

    pub fn missing(self, free: Bill) -> Option<Outcome> { free.covers(-self.recipe().input).err() }
}

/// Shared minimums for automatic orders. Hand work may spend them.
/// Boards and charcoal draw from one timber reserve. Pipe and metal
/// work each need their own fuel when both minimums are enabled.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
pub struct Reserves {
    timber: bool,
    pipes: bool,
    metal: bool,
    #[serde(default)]
    reeds: bool,
}

impl Reserves {
    fn setting(&mut self, product: Product) -> &mut bool {
        match product {
            Product::Boards | Product::Charcoal => &mut self.timber,
            Product::Sleeves => &mut self.pipes,
            Product::Copper => &mut self.metal,
            Product::Cord => &mut self.reeds,
        }
    }

    pub fn protects(mut self, product: Product) -> bool { *self.setting(product) }

    pub fn toggle(&mut self, product: Product) {
        let enabled = self.setting(product);
        *enabled = !*enabled;
    }

    pub fn spendable(self, mut free: Bill) -> Bill {
        // Leave enough for one immediate hand twist on the ground.
        if self.reeds {
            let hand = Tile::Twister.recipe().unwrap().1.input.reeds;
            free.reeds = (free.reeds - hand).max(0);
        }
        for product in [Product::Boards, Product::Sleeves, Product::Copper] {
            if self.protects(product) {
                let input = product.recipe().input;
                free.logs = (free.logs - input.logs).max(0);
                free.clay = (free.clay - input.clay).max(0);
                free.can = (free.can - input.can).max(0);
                free.ore = (free.ore - input.ore).max(0);
                free.coal = (free.coal - input.coal).max(0);
            }
        }
        free
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Mode {
    Two,
    Four,
    Finish,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Order {
    /// Resident who requested future spending and the survey at issue time.
    /// Existing operator orders have no resident grant.
    #[serde(default)]
    pub requested_by: Option<(crate::uuid::Uuid, super::Workshop)>,
    pub product: Product,
    pub mode: Mode,
    pub ready: u8,
    pub running: bool,
    /// Only the next unfunded pair can jump the queue.
    #[serde(default)]
    pub rush: bool,
    /// Active world time of entry or last service, independent of the
    /// saw's shelter and the kiln's changing ventilation.
    #[serde(default)]
    pub turn: i64,
    /// The slats belong to this cord order. Legacy racks start open.
    #[serde(default)]
    pub shuttered: bool,
    /// Current rain at this rack, sampled on the server's workshop beat.
    #[serde(default)]
    pub spray: bool,
}

impl Order {
    pub fn exposed(self) -> bool { self.spray && !self.shuttered }

    pub fn shutters(self) -> Option<Action> {
        (self.product == Product::Cord && (self.running || self.mode != Mode::Finish))
            .then_some(if self.shuttered { Action::OpenShutters } else { Action::CloseShutters })
    }

    /// A keeper dispatches at most two pairs. A finishing order can
    /// promise only the items already on the rack or paid for.
    pub fn trips(self) -> u8 {
        match self.mode {
            Mode::Two => 1,
            Mode::Four => CAPACITY / BATCH,
            Mode::Finish => self.ready / BATCH + u8::from(self.running),
        }
    }

    pub fn can_rush(self) -> bool {
        self.mode == Mode::Four || (self.mode == Mode::Two && !self.running)
    }

    pub(super) fn valid(self, tile: Tile, c: Cycle) -> bool {
        self.product.station() == tile
            && self.requested_by.is_none_or(|(actor, _)| !actor.is_nil())
            && (self.product == Product::Cord || (!self.shuttered && !self.spray))
            && self.turn >= 0
            && (!self.rush || self.can_rush())
            && matches!(self.ready, 0 | 2 | 4)
            && (!self.running || self.ready <= CAPACITY - BATCH)
            && (self.mode != Mode::Two || self.ready == 0)
            && (self.mode != Mode::Finish || self.running || self.ready != 0)
            && if self.running {
                c.fire == self.product.fire()
            } else {
                match tile {
                    Tile::Bench | Tile::DryingRack => c.units == 0 && c.fire.is_none(),
                    Tile::Kiln => c.warm(),
                    _ => false,
                }
            }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[repr(u8)]
pub enum Action {
    MakeTwo,
    KeepFour,
    Stop,
    Collect,
    Rush,
    SetAside,
    CloseShutters,
    OpenShutters,
    RunSaw,
}

impl Action {
    /// These controls do not move the carrier's reserved output.
    pub fn adjusts(self) -> bool {
        matches!(self, Self::Rush | Self::SetAside | Self::OpenShutters | Self::CloseShutters | Self::RunSaw)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub pos: Vec3<i32>,
    pub product: Product,
    pub action: Action,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Change {
    pub cycle: Option<Cycle>,
    pub bill: Bill,
}

impl Request {
    pub fn permitted(self, site: super::Workshop, actor: crate::uuid::Uuid, prior: Option<Order>) -> bool {
        if !site.permits_station(self.pos, self.product) {
            return false;
        }
        match self.action {
            Action::RunSaw | Action::SetAside => false,
            Action::MakeTwo | Action::KeepFour | Action::Collect => true,
            Action::Rush | Action::Stop | Action::CloseShutters | Action::OpenShutters =>
                prior.and_then(|o| o.requested_by)
                    .is_some_and(|(keeper, origin)| keeper == actor && origin.same_plot(site)),
        }
    }

    pub fn site(self) -> Edit {
        Edit {
            pos: self.pos,
            tile: self.product.station(),
        }
    }

    pub fn check(
        self,
        terrain: &TerrainGrid,
        feet: Vec3<f32>,
        cycle: Option<Cycle>,
        installed: impl Fn(Vec3<i32>) -> Option<Tile>,
        protected: impl Fn(Vec3<i32>) -> bool,
    ) -> Result<(), Outcome> {
        if installed(self.pos) != Some(self.product.station()) {
            return Err(Outcome::Stale);
        }
        self.site()
            .inspect(terrain, feet, super::Action::Order, cycle, installed, protected)
    }

    /// Charge the bench's wheel once. No draw is implicit in a repeat order.
    /// An existing cut keeps its log, place in the queue and output claims.
    pub fn run_saw(
        self,
        prior: Option<Cycle>,
        now: i64,
        sheltered: bool,
        free: Bill,
        tank: Option<crate::orun::tank::Tank>,
    ) -> Result<(Change, crate::orun::tank::Tank), Outcome> {
        if self.product != Product::Boards || self.action != Action::RunSaw {
            return Err(Outcome::Stale);
        }
        let mut tank = tank.filter(|t| t.plan.saw() == self.pos).ok_or(Outcome::NeedSpillway)?;
        if !sheltered {
            return Err(Outcome::NeedDrySaw);
        }
        let (mut cut, bill) = match prior {
            Some(c) if !c.valid(Tile::Bench) || c.mill.is_some() => return Err(Outcome::Stale),
            Some(c) if c.order.is_some_and(|o| !o.running) => return Err(Outcome::OrderActive),
            Some(c) if c.left_ms(now) == 0 => return Err(Outcome::CollectFirst),
            Some(c) => (c.advance(now, true), Bill::default()),
            None => {
                let bill = -self.product.recipe().input;
                free.covers(bill)?;
                (Cycle::start(Tile::Bench, now, true), bill)
            },
        };
        tank.water = tank.water.checked_sub(1).ok_or(Outcome::TankEmpty)?;
        tank.milled = tank.milled.checked_add(1).ok_or(Outcome::Stale)?;
        cut.mill = Some(tank.plan.turn);
        Ok((Change { cycle: Some(cut), bill }, tank))
    }

    pub fn apply(
        self,
        prior: Option<Cycle>,
        now: i64,
        service_ready: bool,
        free: Bill,
    ) -> Result<(Outcome, Change), Outcome> {
        self.apply_in_weather(prior, now, service_ready, free, prior.and_then(|c| c.order).is_some_and(|o| o.spray))
    }

    pub fn apply_in_weather(
        self,
        prior: Option<Cycle>,
        now: i64,
        service_ready: bool,
        free: Bill,
        spray: bool,
    ) -> Result<(Outcome, Change), Outcome> {
        self.change(prior.map(|c| c.weather(now, spray)), now, service_ready, free, CAPACITY, spray)
    }

    /// Withhold the credit until the carrier reaches the flag or a keeper.
    pub fn pick(self, prior: Cycle, now: i64) -> Result<Change, Outcome> {
        if self.action != Action::Collect {
            return Err(Outcome::Stale);
        }
        let (_, change) = self.change(Some(prior), now, false, Bill::default(), BATCH, false)?;
        if change.bill != self.product.pair() {
            return Err(Outcome::Stale);
        }
        Ok(Change {
            cycle: change.cycle,
            bill: Bill::default(),
        })
    }

    fn change(
        self,
        prior: Option<Cycle>,
        now: i64,
        service_ready: bool,
        free: Bill,
        limit: u8,
        spray: bool,
    ) -> Result<(Outcome, Change), Outcome> {
        let product = self.product;
        if prior.is_some_and(|c| !c.valid(product.station())) {
            return Err(Outcome::Stale);
        }
        if matches!(self.action, Action::MakeTwo | Action::KeepFour) {
            if prior.is_some_and(|c| c.order.is_some()) {
                return Err(Outcome::OrderActive);
            }
            if prior.is_some_and(|c| !c.warm()) {
                return Err(Outcome::CollectFirst);
            }
            let repeat = self.action == Action::KeepFour;
            let mut c = prior.unwrap_or(Cycle {
                at: now,
                units: 0,
                sheltered: product == Product::Boards && service_ready,
                mill: None,
                fire: product.fire().map(|_| Fire::Warm),
                blocked: product == Product::Cord && !service_ready,
                order: None,
            });
            c.order = Some(Order {
                requested_by: None,
                product,
                mode: if repeat { Mode::Four } else { Mode::Two },
                ready: 0,
                running: false,
                rush: false,
                turn: now,
                shuttered: false,
                spray: product == Product::Cord && spray,
            });
            let change = c.produce(now, free).unwrap_or(Change {
                cycle: Some(c),
                bill: Bill::default(),
            });
            return Ok((
                if repeat {
                    Outcome::Stocking
                } else {
                    Outcome::Queued
                },
                change,
            ));
        }
        let mut c = prior.ok_or(Outcome::Stale)?;
        let mut order = c
            .order
            .filter(|o| o.product == product)
            .ok_or(Outcome::Stale)?;
        let (result, bill) = match self.action {
            action if order.shutters() == Some(action) => {
                // Settle the old rate before changing the slats. A stale
                // close cannot reopen a rack another keeper just closed.
                c = c.advance(now, false);
                order.shuttered = action == Action::CloseShutters;
                let result = if order.shuttered { Outcome::ShuttersClosed } else { Outcome::ShuttersOpen };
                (result, Bill::default())
            },
            Action::Collect if order.ready != 0 => {
                let qty = order.ready.min(limit);
                let bill = product.output(qty);
                if order.ready == CAPACITY {
                    order.turn = now;
                }
                order.ready -= qty;
                (Outcome::Collected, bill)
            },
            Action::Collect => return Err(Outcome::Working),
            Action::Rush if order.can_rush() => {
                order.rush = !order.rush;
                (Outcome::PriorityChanged, Bill::default())
            },
            Action::Stop if order.mode != Mode::Finish => {
                order.rush = false;
                order.mode = Mode::Finish;
                (Outcome::Stopped, Bill::default())
            },
            _ => return Err(Outcome::Stale),
        };
        // A stop never refunds a paid slot. Preserve a kiln's original
        // cooling clock even after the final piece leaves the rack.
        let cycle = if order.mode == Mode::Finish && !order.running && order.ready == 0 {
            c.order = None;
            c.blocked = false;
            (c.warm() && c.left_ms(now) > 0).then_some(c)
        } else {
            c.order = Some(order);
            Some(c)
        };
        Ok((result, Change { cycle, bill }))
    }
}

impl Cycle {
    pub fn weather(self, now: i64, spray: bool) -> Self {
        let Some(mut order) = self.order else { return self };
        if order.product != Product::Cord || order.spray == spray || order.shutters().is_none() {
            return self;
        }
        let mut c = self.advance(now, false);
        order.spray = spray;
        c.order = Some(order);
        c
    }

    /// A completed batch lands before a subsequent debit. No backdating
    /// production through a period where stock may have been unavailable.
    pub fn produce(mut self, now: i64, free: Bill) -> Option<Change> {
        let mut order = self.order?;
        let mut bill = Bill::default();
        let finished = order.running && self.left_ms(now) == 0;
        if finished {
            order.ready += BATCH;
            order.running = false;
            if order.mode == Mode::Two {
                order.mode = Mode::Finish;
            }
            if self.burning() {
                let blocked = self.blocked;
                self = Self::kiln(Fire::Warm, now, Some(self));
                self.blocked = blocked;
            } else {
                self = self.advance(now, self.sheltered);
            }
        }
        if !order.running
            && !self.blocked
            && !order.exposed()
            && order.ready <= CAPACITY - BATCH
            && order.mode != Mode::Finish
            && order.product.missing(free).is_none()
        {
            bill = -order.product.recipe().input;
            self = match order.product.fire() {
                Some(fire) => Self::kiln(fire, now, Some(self)),
                None => Self::start(order.product.station(), now, self.sheltered),
            };
            order.running = true;
            order.turn = now;
            order.rush = false;
        } else if !finished {
            return None;
        }
        self.order = Some(order);
        Some(Change {
            cycle: Some(self),
            bill,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;
    use Product::*;

    fn request(product: Product, action: Action) -> Request {
        Request {
            pos: Vec3::zero(),
            product,
            action,
        }
    }

    #[test]
    fn wheel_needs_the_low_socket_and_charges_one_real_measure_per_cut() {
        use crate::{orun::{tank::{Plan, Tank}, world, SEA}, uuid::Uuid};
        for turn in 0..4 {
            let plan = Plan::new(world(vek::Vec2::new(132, 385)).with_z(SEA + 25), turn);
            let p = plan.saw();
            assert_eq!(p.z + 1, plan.outlet.z);
            assert!(!plan.holds(p));
            assert_eq!((p + Vec3::unit_z() - plan.approach()).magnitude_squared(), 1);
            assert_ne!(p.xy(), (plan.outlet + plan.face()).xy());
            assert!(plan.rim().any(|q| q == p - plan.face() + Vec3::unit_z()));
            let req = Request { pos: p, ..request(Boards, RunSaw) };
            let log = Boards.recipe().input;
            let mut tank = Tank::new(Uuid::new_v4(), plan, false);
            assert_eq!(req.run_saw(None, 0, true, log, Some(tank)), Err(Outcome::TankEmpty));
            tank.lifted = 2;
            tank.store(2);
            assert!(tank.valid());
            for delta in [Vec3::unit_z(), -Vec3::unit_z(), plan.face(), -plan.face()] {
                let wrong = Request {pos: p + delta, ..req};
                assert_eq!(wrong.run_saw(None, 0, true, log, Some(tank)), Err(Outcome::NeedSpillway));
            }
            assert_eq!(req.run_saw(None, 0, false, log, Some(tank)), Err(Outcome::NeedDrySaw));
            assert_eq!(req.run_saw(None, 0, true, Bill::default(), Some(tank)), Err(Outcome::NeedTimber));
            let (paid, tank) = req.run_saw(None, 0, true, log, Some(tank)).unwrap();
            assert_eq!(paid.bill, -log);
            assert_eq!((tank.water, tank.milled), (1, 1));
            assert!(tank.valid());
            let c = paid.cycle.unwrap();
            assert!(c.valid(Tile::Bench) && !c.valid(Tile::SplitBlock));
            assert_eq!(c.left_ms(0), 15_000);
            assert_eq!(req.run_saw(Some(c), 1, true, log, Some(tank)), Err(Outcome::Stale));
            let hand = c.advance(5_000, false);
            assert_eq!(hand.left_ms(5_000), 20_000);
            let dry = hand.advance(11_000, true);
            assert_eq!(dry.left_ms(11_000), 7_000);
            assert_eq!(dry.advance(18_000, true).mill, None);
            let auto = request(Boards, KeepFour).apply(None, 0, true, log).unwrap().1;
            let (mid, tank) = req.run_saw(auto.cycle, 4_000, true, Bill::default(), Some(tank)).unwrap();
            assert_eq!(mid.bill, Bill::default());
            assert!(tank.valid() && tank.water == 0 && tank.milled == 2);
            let mid = mid.cycle.unwrap();
            assert_eq!(mid.left_ms(4_000), 12_000);
            assert!(mid.produce(15_999, log).is_none());
            let next = mid.produce(16_000, log).unwrap().cycle.unwrap();
            assert_eq!(next.order.unwrap().ready, 2);
            assert_eq!(next.mill, None);
            assert_eq!(next.left_ms(16_000), 20_000);
        }
    }

    #[test]
    fn rain_and_slats_settle_only_elapsed_work_and_never_refund_a_batch() {
        let free = Cord.recipe().input;
        let change = |action, prior, at, rain| {
            request(Cord, action).apply_in_weather(prior, at, true, free, rain)
        };
        let waiting = change(KeepFour, None, 0, true).unwrap().1;
        assert_eq!(waiting.bill, Bill::default());
        let wet = waiting.cycle.unwrap();
        assert!(wet.produce(10_000, free).is_none());
        let paid = wet.weather(10_000, false).produce(10_000, free).unwrap();
        assert_eq!(paid.bill, -free);
        let c = paid.cycle.unwrap().weather(15_000, true);
        assert_eq!(c.weather(20_000, true), c);
        assert_eq!(c.left_ms(55_000), 15_000);
        let shut = change(CloseShutters, Some(c), 55_000, true).unwrap().1;
        assert_eq!(shut.bill, Bill::default());
        let c = shut.cycle.unwrap();
        assert_eq!(c.left_ms(55_000), 30_000);
        assert_eq!(change(CloseShutters, Some(c), 56_000, true), Err(Outcome::Stale));
        let c = c.vent(60_000, true).weather(70_000, false);
        assert_eq!(c.left_ms(80_000), 25_000);
        let c = c.vent(80_000, false);
        let c = change(OpenShutters, Some(c), 81_000, false).unwrap().1.cycle.unwrap();
        assert_eq!(c.left_ms(81_000), 12_000);
        assert!(c.produce(92_999, free).is_none());
        let last = c.weather(93_000, true).produce(93_000, free).unwrap();
        assert_eq!(last.bill, Bill::default());
        assert_eq!(last.cycle.unwrap().order.unwrap().ready, 2);
        assert_eq!(change(Collect, last.cycle, 93_100, true).unwrap().1.bill, Cord.pair());
    }

    #[test]
    fn old_orders_start_open_and_other_stations_cannot_acquire_slats() {
        let old: Order = serde_json::from_str(
            r#"{"product":"Cord","mode":"Two","ready":0,"running":false}"#
        ).unwrap();
        assert!(!old.shuttered && !old.spray);
        let mut c = request(Boards, MakeTwo).apply(None, 0, false, Bill::default()).unwrap().1.cycle.unwrap();
        assert_eq!(c.weather(1, true), c);
        assert_eq!(request(Boards, CloseShutters).apply(Some(c), 1, true, Bill::default()), Err(Outcome::Stale));
        c.order.as_mut().unwrap().shuttered = true;
        assert!(!c.valid(Tile::Bench));
        c.order.as_mut().unwrap().shuttered = false;
        c.order.as_mut().unwrap().spray = true;
        assert!(!c.valid(Tile::Bench));
    }

    #[test]
    fn hand_reserves_share_timber_and_add_fuel_without_hiding_other_supplies() {
        let mut r = Reserves::default();
        let free = Bill {
            logs: 1,
            ore: 4,
            can: 2,
            clay: 4,
            coal: 2,
            ..Bill::default()
        };
        r.toggle(Boards);
        assert!(r.protects(Charcoal));
        assert_eq!(
            Charcoal.missing(r.spendable(free)),
            Some(Outcome::NeedTimber)
        );
        assert_eq!(Boards.missing(free), None);
        r.toggle(Charcoal);
        r.toggle(Sleeves);
        assert_eq!(Copper.missing(r.spendable(free)), None);
        r.toggle(Copper);
        let stock = r.spendable(free);
        assert_eq!(
            (stock.logs, stock.ore, stock.clay, stock.can, stock.coal),
            (1, 2, 2, 1, 0)
        );
        for product in [Copper, Sleeves] {
            assert_eq!(product.missing(stock), Some(Outcome::NeedCoal));
            assert_eq!(product.missing(r.spendable(Bill { coal: 3, ..free })), None);
        }
        let bare = r.spendable(Boards.recipe().input);
        assert_eq!(bare, Boards.recipe().input);
        assert!(Boards.missing(bare).is_none());
    }

    #[test]
    fn rushing_an_order_only_changes_its_next_unpaid_pair() {
        let free = Boards.recipe().input;
        let action = |action, c, at| request(Boards, action).apply(c, at, false, free);
        let paid = action(KeepFour, None, 12).unwrap().1.cycle.unwrap();
        let rushed = action(Rush, Some(paid), 350).unwrap().1;
        assert_eq!(rushed.bill, Bill::default());
        let c = rushed.cycle.unwrap();
        assert!(c.order.unwrap().rush);
        assert_eq!(c.order.unwrap().turn, 12);
        assert_eq!(c.left_ms(350), paid.left_ms(350));
        assert_eq!(action(Rush, Some(c), 351).unwrap().1.cycle, Some(paid));
        let stopped = action(Stop, Some(c), 352).unwrap().1.cycle.unwrap();
        assert!(!stopped.order.unwrap().rush);
        assert_eq!(action(Rush, Some(stopped), 353), Err(Outcome::Stale));
        let waiting = c.produce(35_000, Bill::default()).unwrap().cycle.unwrap();
        assert!(waiting.order.unwrap().rush);
        let next = waiting.produce(40_000, free).unwrap();
        assert_eq!(next.bill, -free);
        let o = next.cycle.unwrap().order.unwrap();
        assert_eq!((o.rush, o.turn, o.ready), (false, 40_000, 2));
        let once = action(MakeTwo, None, 42).unwrap().1.cycle;
        assert_eq!(action(Rush, once, 43), Err(Outcome::Stale));
    }

    #[test]
    fn every_recipe_pays_once_and_collects_the_manual_yield() {
        let none = Bill::default();
        for product in [Boards, Charcoal, Sleeves, Copper] {
            let recipe = product.recipe();
            let tile = product.station();
            let (_, waiting) = request(product, MakeTwo)
                .apply(None, 0, false, none)
                .unwrap();
            assert_eq!(waiting.bill, none);
            let idle = waiting.cycle.unwrap();
            assert!(idle.valid(tile));
            assert!(idle.produce(89_000, none).is_none());
            let cancelled = request(product, Stop)
                .apply(Some(idle), 89_000, false, none)
                .unwrap()
                .1;
            assert_eq!(cancelled, Change {
                cycle: None,
                bill: none
            });
            let paid = idle.produce(90_000, recipe.input).unwrap();
            assert_eq!(paid.bill, -recipe.input);
            let c = paid.cycle.unwrap();
            assert!(c.valid(tile));
            let end = 90_000 + c.left_ms(90_000);
            assert!(c.produce(end - 1, recipe.input).is_none());
            let finished = c.produce(end, recipe.input).unwrap();
            assert_eq!(finished.bill, none);
            let full = finished.cycle.unwrap();
            assert!(full.valid(tile));
            assert!(full.produce(end + 1, recipe.input).is_none());
            let pickup = request(product, Collect)
                .apply(Some(full), end, false, none)
                .unwrap()
                .1;
            assert_eq!(pickup.bill, recipe.output);
            assert_eq!(
                request(product, Collect).apply(pickup.cycle, end, false, none),
                Err(Outcome::Stale)
            );
        }
    }

    #[test]
    fn a_blocked_flue_neither_starts_a_cold_order_nor_recharges_a_paid_one() {
        let free = Sleeves.recipe().input;
        let (_, queued) = request(Sleeves, KeepFour)
            .apply(None, 0, false, Bill::default())
            .unwrap();
        let sealed = queued.cycle.unwrap().vent(3_000, true);
        assert!(sealed.valid(Tile::Kiln));
        assert!(sealed.produce(10_000, free).is_none());
        let paid = sealed.vent(20_000, false).produce(20_000, free).unwrap();
        assert_eq!(paid.bill.can, -1);
        let paused = paid.cycle.unwrap().vent(25_000, true);
        assert!(paused.produce(100_000, free).is_none());
        let lit = paused.vent(100_000, false);
        assert_eq!(lit.left_ms(100_000), 25_000);
        let waiting = lit.produce(125_000, Bill::default()).unwrap();
        assert_eq!(waiting.bill, Bill::default());
        let rack = waiting.cycle.unwrap().vent(126_000, true);
        assert!(rack.valid(Tile::Kiln));
        assert!(rack.produce(200_000, free).is_none());
        let collected = request(Sleeves, Collect)
            .apply(Some(rack), 200_000, false, free)
            .unwrap()
            .1;
        assert_eq!(collected.bill, Sleeves.recipe().output);
        let next = collected
            .cycle
            .unwrap()
            .vent(200_001, false)
            .produce(200_001, free)
            .unwrap();
        assert_eq!(next.cycle.unwrap().left_ms(200_001), 30_000);
        assert_eq!(next.bill, -free);
    }

    #[test]
    fn a_dry_bench_reserves_space_before_sawing_and_keeps_a_paid_slot_on_stop() {
        let log = Boards.recipe().input;
        let (_, first) = request(Boards, KeepFour).apply(None, 0, true, log).unwrap();
        assert_eq!(first.bill, -log);
        let c = first.cycle.unwrap().advance(10_000, false);
        assert_eq!(c.left_ms(10_000), 15_000);
        let second = c.produce(25_000, log).unwrap();
        assert_eq!(second.bill, -log);
        let running = second.cycle.unwrap();
        let mut impossible = running;
        impossible.order.as_mut().unwrap().ready = CAPACITY;
        assert!(!impossible.valid(Tile::Bench));
        let stopped = request(Boards, Stop)
            .apply(Some(running), 26_000, false, log)
            .unwrap()
            .1;
        let partial = request(Boards, Collect)
            .apply(stopped.cycle, 30_000, false, log)
            .unwrap()
            .1;
        assert_eq!(partial.bill.boards, 2);
        let last = partial.cycle.unwrap().produce(55_000, log).unwrap();
        assert_eq!(last.bill, Bill::default());
        let end = request(Boards, Collect)
            .apply(last.cycle, 55_000, false, log)
            .unwrap()
            .1;
        assert_eq!(end.bill.boards, 2);
        assert!(end.cycle.is_none());
    }
}

#[cfg(test)]
mod freight_tests {
    use super::*;
    #[test]
    fn a_carrier_removes_one_pair_without_crediting_shared_stock() {
        let req = Request {
            pos: Vec3::zero(),
            product: Product::Charcoal,
            action: Action::KeepFour,
        };
        let log = req.product.recipe().input;
        let (_, first) = req.apply(None, 0, false, log).unwrap();
        let second = first.cycle.unwrap().produce(25_000, log).unwrap();
        let rack = second
            .cycle
            .unwrap()
            .produce(40_000, log)
            .unwrap()
            .cycle
            .unwrap();
        assert_eq!(rack.order.unwrap().trips(), 2);
        let req = Request {
            action: Action::Collect,
            ..req
        };
        let one = req.pick(rack, 41_000).unwrap();
        assert_eq!(one.bill, Bill::default());
        let remaining = one.cycle.unwrap();
        assert_eq!(remaining.order.unwrap().ready, 2);
        let last = req.pick(remaining, 42_000).unwrap();
        assert_eq!(last.bill, Bill::default());
        assert_eq!(req.pick(last.cycle.unwrap(), 43_000), Err(Outcome::Working));
        let wrong = Request {
            product: Product::Copper,
            ..req
        };
        assert_eq!(wrong.pick(rack, 44_000), Err(Outcome::Stale));
    }
}
