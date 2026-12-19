//! Parcel work runs on absolute database time. Each rack has at most two
//! pairs, one of which can still be in flight. There is no offline loop
//! proportional to the duration of an absence.
use super::{Bill, Result, S, StationSurvey, Transaction, Uuid, Vec3, View, Visit, works};
use common::orun::work::{
    Cycle, Tile,
    orders::{CAPACITY, Product},
};
use common_net::msg::orun::parcel::{Command, Desk, SupplyItem};
use serde::{Deserialize, Serialize};

type Cell = Vec3<i32>;

#[derive(Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(super) struct Shop {
    pub(super) bridge: Option<super::bridge::Project>,
    reserve: bool,
    stations: Vec<Station>,
}

// A label can change and a resident can leave and rejoin. Only the
// granting enrollment and the original permanent identity count.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Permit {
    pub(super) actor: Uuid,
    pub(super) enrollment: i64,
}

pub(super) fn resident(tx: &mut Transaction<'_>, id: &str, actor: Uuid) -> Result<Option<Permit>> {
    Ok(tx
        .query_opt(
            "SELECT enrollment FROM wb_world_resident
         WHERE campaign=$1 AND player=$2::text::uuid FOR SHARE",
            &[&id, &actor.to_string()],
        )?
        .map(|r| Permit {
            actor,
            enrollment: r.get(0),
        }))
}

#[derive(Serialize, Deserialize)]
struct Station {
    p: Cell,
    tile: Tile,
    sheltered: bool,
    donor: Option<Uuid>,
    grant: Option<Permit>,
    job: Option<Job>,
}

#[derive(Serialize, Deserialize)]
struct Job {
    requester: Permit,
    ticket: Uuid,
    count: i64,
    turn: i64,
    repeat: bool,
    finished: bool,
    paid: Option<Cycle>,
    ready: u8,
}

impl Job {
    fn due(&self) -> Option<i64> { self.paid.map(|c| c.at + c.left_ms(c.at)) }

    fn wants_log(&self) -> bool { !self.finished && self.paid.is_none() && self.ready < CAPACITY }
}

impl Station {
    // Stopping further spending cannot destroy a paid pair.
    fn stop(&mut self) {
        if let Some(j) = &mut self.job {
            j.repeat = false;
            j.finished = true;
            if j.ready == 0 && j.paid.is_none() {
                self.job = None;
            }
        }
    }
}

struct Payment {
    ticket: Uuid,
    batch: i64,
    at: i64,
}

pub(super) fn label(actor: Uuid) -> u32 { (actor.as_u128() >> 96) as u32 }

impl Shop {
    fn due(&self) -> Option<i64> {
        self.stations
            .iter()
            .filter_map(|s| s.job.as_ref()?.due())
            .min()
    }

    // The oldest runnable request wins the next log. A repeat goes to
    // the back after each start. Never reserve more than the running cut.
    fn dispatch(&mut self, stock: &mut Bill, now: i64, paid: &mut Vec<Payment>) {
        let recipe = Product::Boards.recipe();
        while stock.logs - i64::from(self.reserve) >= recipe.input.logs {
            let Some(station) = self
                .stations
                .iter_mut()
                .filter(|s| s.job.as_ref().is_some_and(Job::wants_log))
                .min_by_key(|s| {
                    let j = s.job.as_ref().unwrap();
                    (j.turn, j.ticket)
                })
            else {
                break;
            };
            let job = station.job.as_mut().unwrap();
            let start = now.max(job.turn);
            job.paid = Some(Cycle::start(station.tile, start, station.sheltered));
            job.count += 1;
            job.turn = start;
            job.finished = !job.repeat;
            stock.logs -= recipe.input.logs;
            paid.push(Payment {
                ticket: job.ticket,
                batch: job.count,
                at: start,
            });
        }
    }

    fn advance(&mut self, stock: &mut Bill, now: i64, paid: &mut Vec<Payment>) {
        while let Some(at) = self.due().filter(|&at| at <= now) {
            for job in self.stations.iter_mut().filter_map(|s| s.job.as_mut()) {
                if job.due() == Some(at) {
                    job.paid = None;
                    job.ready += Product::Boards.recipe().output.boards as u8;
                }
            }
            self.dispatch(stock, at, paid);
        }
    }

    pub(super) fn occupied(&self, p: Cell) -> bool {
        self.stations.iter().any(|s| s.p == p && s.job.is_some())
    }

    pub(super) fn edit(&mut self, p: Cell, tile: Tile, survey: &StationSurvey, now: i64) {
        if tile == Tile::Cut {
            self.stations.retain(|s| s.p != p);
        }
        for station in &mut self.stations {
            if let Some(&dry) = survey.get(&station.p)
                && dry != station.sheltered
            {
                if let Some(j) = &mut station.job {
                    j.paid = j.paid.map(|c| c.advance(now, dry));
                }
                station.sheltered = dry;
            }
        }
    }

    pub(super) fn describe(
        &self,
        tx: &mut Transaction<'_>,
        id: &str,
        v: Visit,
        q: &mut View,
        now: i64,
    ) -> Result<()> {
        let p = v.request.pos;
        q.cargo = tx
            .query_opt(
                "SELECT pickup::text FROM orun_parcel_load
              WHERE campaign=$1 AND carrier=$2::text::uuid AND project IS NULL AND delivery IS NULL",
                &[&id, &v.actor.to_string()],
            )?
            .map(|r| r.get::<_, &str>(0).parse())
            .transpose()?;
        q.route = super::depot::route(tx, id, v.actor)?;
        if q.town == 0
            || !q.area.covers(p)
            || SupplyItem::offered_at(v.tile).is_empty()
            || works::installed(tx, id, p)? != Some(v.tile)
        {
            return Ok(());
        }
        if v.tile == Tile::Twister {
            q.desk = Some(Desk::default());
            return super::depot::describe(tx, id, v, q);
        }
        let station = self.stations.iter().find(|s| s.p == p);
        let job = station.and_then(|s| s.job.as_ref());
        let grant = station.and_then(|s| s.grant);
        let authorised = if let Some(permit) = grant
            && permit.actor == v.actor
        {
            resident(tx, id, v.actor)? == Some(permit)
        } else {
            false
        };
        let manual = super::surface::cycle(tx, id, p)?.is_some();
        q.desk = Some(Desk {
            orders: Default::default(),
            may_ask: false,
            manual,
            donor: station.and_then(|s| s.donor).map(label),
            operator: grant.map(|g| label(g.actor)),
            requester: job.map(|j| label(j.requester.actor)),
            may_order: q.owner || authorised,
            may_collect: q.owner || authorised && job.is_some_and(|j| Some(j.requester) == grant),
            ready: job.map_or(0, |j| j.ready),
            left_ms: job.and_then(Job::due).map(|due| (due - now).max(0)),
            repeating: job.is_some_and(|j| j.repeat),
            waiting: job.is_some_and(Job::wants_log),
            reserve: self.reserve,
            sheltered: station.map_or(v.sheltered, |s| s.sheltered),
        });
        super::depot::describe(tx, id, v, q)
    }

    pub(super) fn command(
        &mut self,
        tx: &mut Transaction<'_>,
        id: &str,
        v: Visit,
        q: &View,
        cmd: Command,
        op: &str,
        delta: &mut Bill,
        now: i64,
    ) -> Result<S> {
        use Command::*;
        let Some(desk) = q.desk else {
            return Ok(S::Station);
        };
        if let Supply(action) = cmd {
            return super::depot::act(tx, id, v, q, action, op, delta);
        }
        if !v.tile.saw() || !q.owner && !matches!(cmd, Deliver(_) | MakeTwo | Collect) {
            return Ok(S::Closed);
        }
        let actor = v.actor.to_string();
        match cmd {
            Take => {
                if q.cargo.is_some() {
                    return Ok(S::Busy);
                }
                if q.stock.logs < 1 {
                    return Ok(S::NoLog);
                }
                if tx.execute(
                    "INSERT INTO orun_parcel_load(campaign,carrier,pickup)
                   VALUES($1,$2::text::uuid,$3::text::uuid) ON CONFLICT DO NOTHING",
                    &[&id, &actor, &op],
                )? != 1
                {
                    return Ok(S::Busy);
                }
                delta.logs = -1;
                return Ok(S::Carrying);
            },
            Deliver(load) => {
                if q.cargo != Some(load)
                    || tx.execute(
                        "UPDATE orun_parcel_load SET delivery=$4::text::uuid
                  WHERE campaign=$1 AND carrier=$2::text::uuid AND pickup=$3::text::uuid AND \
                         project IS NULL AND delivery IS NULL",
                        &[&id, &actor, &load.to_string(), &op],
                    )? != 1
                {
                    return Ok(S::Changed);
                }
                delta.logs = 1;
                if q.owner {
                    return Ok(S::Returned);
                }
            },
            Reserve => {
                self.reserve = !self.reserve;
                return Ok(if self.reserve {
                    S::HeldBack
                } else {
                    S::Released
                });
            },
            _ => {},
        }
        let p = v.request.pos;
        let station = match self.stations.iter().position(|s| s.p == p) {
            Some(i) => &mut self.stations[i],
            None => {
                self.stations.push(Station {
                    p,
                    tile: v.tile,
                    sheltered: v.sheltered,
                    donor: None,
                    grant: None,
                    job: None,
                });
                self.stations.last_mut().unwrap()
            },
        };
        Ok(match cmd {
            Deliver(_) => {
                station.donor = Some(v.actor);
                S::Donated
            },
            Grant => {
                if station.job.is_some() {
                    return Ok(S::Busy);
                }
                if station.donor.is_none() || station.grant.is_some() {
                    return Ok(S::Closed);
                }
                station.grant = resident(tx, id, station.donor.unwrap())?;
                if station.grant.is_none() {
                    return Ok(S::Closed);
                }
                S::Granted
            },
            Revoke => {
                let Some(permit) = station.grant.take() else {
                    return Ok(S::Closed);
                };
                if station.job.as_ref().is_some_and(|j| j.requester == permit) {
                    station.stop()
                }
                S::Revoked
            },
            KeepFour | MakeTwo => {
                if !desk.may_order {
                    return Ok(S::Closed);
                }
                if station.job.is_some() || desk.manual {
                    return Ok(S::Busy);
                }
                station.sheltered = v.sheltered;
                station.job = Some(Job {
                    requester: resident(tx, id, v.actor)?.ok_or("resident missing at order")?,
                    ticket: op.parse()?,
                    count: 0,
                    turn: now,
                    repeat: cmd == KeepFour,
                    finished: false,
                    paid: None,
                    ready: 0,
                });
                if cmd == KeepFour {
                    S::Stocking
                } else {
                    S::Requested
                }
            },
            Stop => {
                if station.job.is_none() {
                    return Ok(S::Closed);
                }
                station.stop();
                S::Stopped
            },
            Collect => {
                if !desk.may_collect {
                    return Ok(S::Closed);
                }
                let Some(job) = station.job.as_mut() else {
                    return Ok(S::Waiting);
                };
                if job.ready == 0 {
                    return Ok(S::Waiting);
                }
                delta.boards = job.ready.into();
                job.ready = 0;
                if job.finished && job.paid.is_none() {
                    if station.grant == Some(job.requester) {
                        station.grant = None;
                    }
                    station.job = None;
                }
                S::Collected
            },
            Take | Reserve | Supply(_) => unreachable!(),
        })
    }
}

pub(super) fn now(tx: &mut Transaction<'_>) -> Result<i64> {
    Ok(tx
        .query_one(
            "SELECT floor(extract(epoch FROM clock_timestamp())*1000)::bigint",
            &[],
        )?
        .get(0))
}

impl Shop {
    pub(super) fn due_at(&self, now: i64) -> bool { self.due().is_some_and(|at| at <= now) }

    pub(super) fn save(
        &mut self,
        tx: &mut Transaction<'_>,
        id: &str,
        parcel: Uuid,
        stock: &mut Bill,
        now: i64,
    ) -> Result<i64> {
        // Missing membership stops future debits without confiscating
        // finished output or interrupting an already funded cut.
        for station in &mut self.stations {
            if let Some(job) = &station.job
                && !job.finished
                && resident(tx, id, job.requester.actor)? != Some(job.requester)
            {
                if station.grant == Some(job.requester) {
                    station.grant = None;
                }
                station.stop();
            }
        }
        let mut paid = vec![];
        self.advance(stock, now, &mut paid);
        self.dispatch(stock, now, &mut paid);
        let key = parcel.to_string();
        for p in paid {
            tx.execute(
                "INSERT INTO orun_parcel_batch(campaign,parcel,ticket,batch,started_ms)
               VALUES($1,$2::text::uuid,$3::text::uuid,$4,$5)",
                &[&id, &key, &p.ticket.to_string(), &p.batch, &p.at],
            )?;
        }
        let revision = tx.query_one(
            "UPDATE orun_parcel SET revision=revision+1,stock=$3::text::jsonb,
            shop=$4::text::jsonb,next_cut=$5 WHERE campaign=$1 AND parcel=$2::text::uuid
            RETURNING revision",
            &[
                &id,
                &key,
                &serde_json::to_string(stock)?,
                &serde_json::to_string(self)?,
                &self.due(),
            ],
        )?;
        Ok(revision.get(0))
    }
}

// No room write, no simulated residents. A locked plot waits for the next
// pass. The next inspection also catches up after a lease handoff.
pub(in crate::orun) fn pulse(
    db: &mut postgres::Client,
    id: &str,
    instance: Uuid,
    epoch: i64,
) -> Result<()> {
    let mut tx = db.transaction()?;
    tx.batch_execute("SET LOCAL lock_timeout='650ms'")?;
    let key = instance.to_string();
    let guard: &[&(dyn postgres::types::ToSql + Sync)] = &[&id, &key, &epoch];
    let lease = "SELECT 1 FROM wb_home h JOIN wb_world w USING(campaign)
        WHERE campaign=$1 AND h.instance=$2::text::uuid AND h.generation=$3
        AND h.lease_until>clock_timestamp() AND h.phase='active' AND NOT h.settling
        AND w.listed FOR SHARE OF h,w";
    if tx.query_opt(lease, guard)?.is_none() {
        return Ok(());
    }
    let now = now(&mut tx)?;
    for row in tx.query(
        "SELECT parcel::text,stock::text,shop::text FROM orun_parcel
        WHERE campaign=$1 AND next_cut<=$2 ORDER BY next_cut LIMIT 16
        FOR UPDATE SKIP LOCKED",
        &[&id, &now],
    )? {
        let mut stock = serde_json::from_str(row.get(1))?;
        let mut shop: Shop = serde_json::from_str(row.get(2))?;
        shop.save(&mut tx, id, row.get::<_, &str>(0).parse()?, &mut stock, now)?;
    }
    tx.query_one(lease, guard)?;
    tx.commit()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(p: Cell, turn: i64) -> Station {
        let actor = Uuid::new_v4();
        Station {
            p,
            tile: Tile::Bench,
            sheltered: false,
            donor: None,
            grant: None,
            job: Some(Job {
                requester: Permit {
                    actor,
                    enrollment: 1,
                },
                ticket: Uuid::new_v4(),
                count: 0,
                turn,
                repeat: true,
                finished: false,
                paid: None,
                ready: 0,
            }),
        }
    }

    #[test]
    fn cover_changes_only_remaining_work_and_a_long_absence_stops_at_four() {
        let p = Cell::new(2, 0, 1);
        let mut shop = Shop {
            stations: vec![order(p, 0)],
            ..Default::default()
        };
        let mut stock = Bill {
            logs: 20,
            ..Default::default()
        };
        let mut paid = vec![];
        shop.dispatch(&mut stock, 0, &mut paid);
        assert_eq!(shop.due(), Some(30000));
        shop.edit(
            p + Cell::unit_z() * 2,
            Tile::Panel,
            &StationSurvey::from([(p, true)]),
            9000,
        );
        // 9 seconds open and 14 sheltered finish the first 30-second pair.
        assert_eq!(shop.due(), Some(23000));
        shop.advance(&mut stock, 23000, &mut paid);
        assert_eq!(shop.due(), Some(43000));
        shop.advance(&mut stock, 604800000, &mut paid);
        assert_eq!(shop.due(), None);
        assert_eq!(shop.stations[0].job.as_ref().unwrap().ready, 4);
        assert_eq!((stock.logs, paid.len(), paid[1].at), (18, 2, 23000));
    }

    #[test]
    fn waiting_cut_has_priority_over_another_stations_refill() {
        let mut shop = Shop {
            bridge: None,
            stations: vec![order(Cell::unit_x(), 31), order(Cell::unit_y(), 20)],
            reserve: true,
        };
        let mut stock = Bill {
            logs: 2,
            ..Default::default()
        };
        let mut paid = vec![];
        shop.dispatch(&mut stock, 100, &mut paid);
        let first = shop.stations[1].job.as_ref().unwrap();
        assert_eq!(paid[0].ticket, first.ticket);
        assert_eq!(stock.logs, 1);
        shop.advance(&mut stock, 30100, &mut paid);
        assert_eq!(paid.len(), 1);
        stock.logs += 1;
        shop.dispatch(&mut stock, 40000, &mut paid);
        assert_eq!(
            paid[1].ticket,
            shop.stations[0].job.as_ref().unwrap().ticket
        );
        assert_eq!(stock.logs, 1);
    }
}
