//! The ledger stores each feeding range independently of terrain and pets.
//! A repeated observation can read the winning cohort but never feed it twice.
use super::{Ledger, Result, home};
use crate::orun::range::{Batch, Reading};
use common_net::msg::orun::voyage::{
    Port, Station,
    furnace::{Choice, Face},
};
use rtsim::rule::orun::range::{Guild, Herd};
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Roster {
    orun: Vec<Guild>,
    pelagos: Vec<Guild>,
    mordane: Vec<Guild>,
}

pub(in crate::orun) fn fauna(port: Port) -> &'static [Guild] {
    static ROSTER: OnceLock<Roster> = OnceLock::new();
    let roster = ROSTER.get_or_init(|| {
        ron::from_str(include_str!("../../../../assets/common/orun/ranges.ron"))
            .expect("invalid feeding guilds")
    });
    match port {
        Port::Orun => &roster.orun,
        Port::Pelagos => &roster.pelagos,
        Port::Mordane => &roster.mordane,
    }
}

impl Ledger {
    pub(in crate::orun) fn range(&mut self, epoch: i64, batch: Batch) -> Result<Vec<Reading>> {
        if !self.fleet.live(&self.chart, batch.port) || self.epoch != epoch {
            return Ok(vec![]);
        }
        let mut tx = home::write(&mut self.db, &self.id, self.home.as_ref())?;
        let row = tx.query_one(
            "SELECT COALESCE((SELECT watered FROM orun_jug WHERE campaign=$1),0)::smallint
            FROM orun_rooms WHERE campaign=$1 AND epoch=$2 AND publisher=$3
            AND state='active' FOR UPDATE",
            &[&self.id, &epoch, &self.publisher.to_string()],
        )?;
        // Bank moisture is a reading, never another withdrawal or a food item.
        let chart = self.fleet.coast(&self.chart, batch.port);
        let edge = match batch.port {
            Port::Orun => Some((common::orun::jug::bed(), row.get::<_, i16>(0) as u8)),
            Port::Pelagos if chart.flowing(self.pump.ms) => Some((Station::Nursery.pos(), 2)),
            Port::Mordane if chart.face() == Face::Cut(Choice::Vent) => {
                Some((Station::Vent.pos(), 2))
            },
            _ => None,
        };
        // One tailrace below the registered wheel. The joint keeps all
        // accounting for water. A stopped saw does not stop a flowing river.
        let bank = (batch.port == Port::Orun)
            .then(|| {
                self.pump
                    .river_saw
                    .map(|s| (s.outfall, super::wash::view(self.sill).wash().through))
            })
            .flatten();
        let mut updates = vec![];
        for (key, cursor, mut frame) in batch.frames {
            if let Some((at, water)) = edge {
                for bed in &mut frame.patches {
                    if bed.at.distance_squared(at) <= 32. * 32. {
                        bed.moisture += water;
                    }
                }
            }
            if let Some((outfall, through)) = bank {
                let lip = common::orun::crew::centre(outfall);
                for bed in &mut frame.patches {
                    let drop = lip.z - bed.at.z;
                    if bed.food > 0
                        && bed.shelter > 0
                        && (0.0..=4.0).contains(&drop)
                        && bed.at.xy().distance_squared(lip.xy()) <= 24.0 * 24.0
                    {
                        bed.moisture = bed.moisture.saturating_add(through);
                    }
                }
            }
            let name = format!("{:?}.{}.{}", batch.port, key.x, key.y);
            let record = tx.query_opt(
                "SELECT herd FROM orun_range WHERE campaign=$1 AND sector=$2 FOR UPDATE",
                &[&self.id, &name],
            )?;
            let new_sector = record.is_none();
            let mut herd: Herd = match record {
                Some(row) => serde_json::from_str(row.get(0))?,
                None => {
                    let seed = name
                        .bytes()
                        .chain(self.id.bytes())
                        .fold(0xcbf29ce484222325u64, |hash, b| {
                            (hash ^ u64::from(b)).wrapping_mul(0x100000001b3)
                        });
                    let Some(new) = Herd::settle(seed, frame.patches.clone(), fauna(batch.port))
                    else {
                        continue;
                    };
                    new
                },
            };
            if !herd.valid() {
                return Err("bad wildlife balance".into());
            }
            // The first observation after a restore only reattaches the live
            // actors. A queued observation from another generation is inert.
            let advance = !new_sector && cursor == Some(herd.beat);
            if advance {
                herd.advance(&frame);
            }
            if !herd.valid() {
                return Err("wildlife balance changed unexpectedly".into());
            }
            if new_sector || advance {
                tx.execute(
                    "INSERT INTO orun_range(campaign,sector,herd) VALUES($1,$2,$3)
                    ON CONFLICT(campaign,sector) DO UPDATE SET herd=EXCLUDED.herd",
                    &[&self.id, &name, &serde_json::to_string(&herd)?],
                )?;
            }
            updates.push((key, herd));
        }
        tx.commit()?;
        Ok(updates)
    }
}
