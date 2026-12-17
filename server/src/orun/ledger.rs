//! Exclusively owned by the room's blocking worker. Each command holds one
//! campaign row lock until both the settlement credit and receipt are durable.
use common::{
    orun::{self, Command, Outcome, Profile, Receipt, Snapshot, TREE_ID},
    terrain::CoordinateConversions,
    uuid::Uuid,
};
use postgres::{Client, GenericClient, NoTls};
use std::time::Duration;
use vek::Vec2;

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub struct Ledger {
    db: Client,
    id: String,
    epoch: i64,
}

fn snapshot(db: &mut impl GenericClient, id: &str) -> Result<Snapshot> {
    let row = db.query_one(
        "SELECT epoch,revision,
      EXISTS(SELECT FROM orun_edits WHERE campaign=$1 AND resource=$2),
      COALESCE((SELECT quantity FROM orun_stock WHERE campaign=$1 AND item='log'),0)
      FROM orun_rooms WHERE campaign=$1",
        &[&id, &TREE_ID],
    )?;
    Ok(Snapshot {
        epoch: row.get(0),
        revision: row.get(1),
        felled: row.get(2),
        logs: row.get(3),
        route_mm: None,
    })
}

impl Ledger {
    pub fn open(dsn: &str, profile: &Profile, host: Uuid) -> Result<(Self, Snapshot)> {
        let mut db = dsn
            .parse::<postgres::Config>()?
            .connect_timeout(Duration::from_secs(3))
            .connect(NoTls)?;
        db.batch_execute("SET statement_timeout='3s'; SET lock_timeout='2s'")?;
        let id = profile.campaign.clone();
        // The session lock prevents overlapping publishers. The epoch also
        // fences delayed commands, including after a connection loss.
        if !db
            .query_one("SELECT pg_try_advisory_lock(hashtextextended($1, 0))", &[
                &id,
            ])?
            .get::<_, bool>(0)
        {
            return Err("campaign is already served".into());
        }
        let mut tx = db.transaction()?;
        tx.batch_execute(include_str!("schema.sql"))?;
        let host = host.to_string();
        let package = profile.package.as_slice();
        tx.execute(
            "INSERT INTO orun_rooms(campaign,district,package,host)
            VALUES($1,$2,$3,$4) ON CONFLICT DO NOTHING",
            &[&id, &orun::DISTRICT, &package, &host],
        )?;
        let row = tx.query_one(
            "SELECT district,package,host FROM orun_rooms WHERE campaign=$1 FOR UPDATE",
            &[&id],
        )?;
        if row.get::<_, String>(0) != orun::DISTRICT
            || row.get::<_, Vec<u8>>(1) != package
            || row.get::<_, String>(2) != host
        {
            return Err("saved package or host mismatch, migration required".into());
        }
        // Crashing without a persisted disconnect never extends the cutoff.
        tx.execute(
            "UPDATE orun_rooms SET state='grace',grace_end=heartbeat+interval '90 s'
            WHERE campaign=$1 AND state='active'",
            &[&id],
        )?;
        tx.execute(
            "UPDATE orun_rooms SET state='suspended',suspended_at=grace_end
            WHERE campaign=$1 AND state='grace' AND grace_end<=clock_timestamp()",
            &[&id],
        )?;
        let state = snapshot(&mut tx, &id)?;
        tx.commit()?;
        Ok((
            Self {
                db,
                id,
                epoch: state.epoch,
            },
            state,
        ))
    }

    pub fn heartbeat(&mut self, host_online: bool, tick: i64) -> Result<(i64, bool)> {
        let row = self.db.query_one(
            "UPDATE orun_rooms SET
          epoch=epoch+CASE WHEN $2 AND (state='suspended' OR
             (state='grace' AND grace_end<=now())) THEN 1 ELSE 0 END,
          state=CASE WHEN $2 THEN 'active' WHEN state='active' THEN 'grace'
             WHEN state='grace' AND grace_end<=now() THEN 'suspended' ELSE state END,
          grace_end=CASE WHEN $2 THEN NULL WHEN state='active' THEN now()+interval '90 s' ELSE \
             grace_end END,
          suspended_at=CASE WHEN $2 THEN NULL WHEN state='grace' AND grace_end<=now() THEN \
             grace_end ELSE suspended_at END,
          heartbeat=now(),last_tick=$3
          WHERE campaign=$1 AND epoch=$4 RETURNING epoch,state='suspended'",
            &[&self.id, &host_online, &tick, &self.epoch],
        )?;
        self.epoch = row.get(0);
        Ok((self.epoch, row.get(1)))
    }

    pub fn close(&mut self, tick: i64) -> Result<()> {
        if self.db.execute(
            "UPDATE orun_rooms SET state='suspended', suspended_at=LEAST(grace_end,now()),
            grace_end=NULL,last_tick=$3 WHERE campaign=$1 AND epoch=$2 AND state<>'suspended'",
            &[&self.id, &self.epoch, &tick],
        )? == 1
        {
            tracing::info!(epoch = self.epoch, tick, "orun suspended");
        }
        Ok(())
    }

    pub fn execute(
        &mut self,
        actor: Uuid,
        epoch: i64,
        request: Command,
        denial: Option<Outcome>,
    ) -> Result<(Snapshot, Receipt)> {
        let id = &self.id;
        let mut tx = self.db.transaction()?;
        let row = tx.query_one(
            "SELECT revision FROM orun_rooms WHERE campaign=$1 AND epoch=$2
            AND state='active' AND heartbeat>now()-interval '8 s' FOR UPDATE",
            &[id, &epoch],
        )?;
        let current: i64 = row.get(0);
        let actor = actor.to_string();
        let key = request.id.to_string();
        let digest = request.digest();
        let mut ack = Receipt {
            id: request.id,
            revision: current,
            outcome: Outcome::Stale,
            replay: false,
        };
        if let Some(row) = tx.query_opt(
            "SELECT digest,revision,result FROM orun_receipts
            WHERE campaign=$1 AND actor=$2 AND command_id=$3",
            &[id, &actor, &key],
        )? {
            if row.get::<_, Vec<u8>>(0) != digest {
                ack.outcome = Outcome::IdConflict;
            } else {
                ack.replay = true;
                ack.revision = row.get(1);
                ack.outcome = match row.get::<_, &str>(2) {
                    "felled" => Outcome::Felled,
                    "stale" => Outcome::Stale,
                    _ => return Err("invalid saved receipt".into()),
                };
            }
        } else if let Some(reason) = denial {
            ack.outcome = reason;
        } else {
            let previous = snapshot(&mut tx, id)?;
            if request.expected == current && !previous.felled {
                ack.revision = current.checked_add(1).ok_or("revision exhausted")?;
                ack.outcome = Outcome::Felled;
                tx.query_one(
                    "UPDATE orun_rooms SET revision=$2 WHERE campaign=$1 AND epoch=$3 RETURNING \
                     revision",
                    &[id, &ack.revision, &epoch],
                )?;
                tx.execute(
                    "INSERT INTO orun_edits(campaign,revision,resource,actor,command_id,epoch)
                    VALUES($1,$2,$3,$4,$5,$6)",
                    &[id, &ack.revision, &TREE_ID, &actor, &key, &epoch],
                )?;
                let tree = orun::world(orun::TREE);
                for chunk in [tree.wpos_to_cpos(), (tree + Vec2::unit_y()).wpos_to_cpos()] {
                    tx.execute(
                        "INSERT INTO orun_chunks(campaign,x,y,revision) VALUES($1,$2,$3,$4)
                        ON CONFLICT(campaign,x,y) DO UPDATE SET revision=excluded.revision",
                        &[id, &chunk.x, &chunk.y, &ack.revision],
                    )?;
                }
                tx.execute(
                    "INSERT INTO orun_stock(campaign,item,quantity) VALUES($1,'log',1)
                    ON CONFLICT(campaign,item) DO UPDATE SET quantity=orun_stock.quantity+1",
                    &[id],
                )?;
            }
            let result = if ack.outcome == Outcome::Felled {
                "felled"
            } else {
                "stale"
            };
            tx.execute(
                "INSERT INTO orun_receipts(campaign,actor,command_id,digest,revision,result)
                VALUES($1,$2,$3,$4,$5,$6)",
                &[id, &actor, &key, &digest.as_slice(), &ack.revision, &result],
            )?;
        }
        let state = snapshot(&mut tx, id)?;
        tx.commit()?;
        Ok((state, ack))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::orun::Intent;

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn competing_cuts_and_lost_ack_survive_reopen() -> Result<()> {
        let dsn = std::env::var("ORUN_TEST_DATABASE")?;
        let config = dsn.parse::<postgres::Config>()?;
        assert!(
            config
                .get_dbname()
                .is_some_and(|name| name.starts_with("wildbound_test"))
        );
        let host = Uuid::new_v4();
        let visitor = Uuid::new_v4();
        let profile = Profile::new(format!("test-{host}"));
        let id = &profile.campaign;
        let (mut ledger, start) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!((start.revision, start.logs, start.felled), (0, 0, false));
        assert!(Ledger::open(&dsn, &profile, host).is_err());
        let (epoch, suspended) = ledger.heartbeat(true, 1)?;
        assert!(!suspended);
        let cut = Command {
            id: Uuid::new_v4(),
            expected: start.revision,
            intent: Intent::FellOrchardTree,
        };
        let competing = Command {
            id: Uuid::new_v4(),
            ..cut
        };
        let (before, rejected) =
            ledger.execute(host, epoch, competing, Some(Outcome::OutOfReach))?;
        assert_eq!((before.logs, rejected.outcome), (0, Outcome::OutOfReach));

        // The room serializes both submissions. Lose the visitor's first reply.
        let (committed, receipt) = ledger.execute(visitor, epoch, cut, None)?;
        assert_eq!(
            (committed.revision, committed.logs, committed.felled),
            (1, 1, true)
        );
        assert_eq!((receipt.outcome, receipt.replay), (Outcome::Felled, false));
        let (unchanged, stale) = ledger.execute(host, epoch, competing, None)?;
        assert_eq!(unchanged, committed);
        assert_eq!((stale.outcome, stale.replay), (Outcome::Stale, false));
        let (unchanged, replay) = ledger.execute(visitor, epoch, cut, Some(Outcome::OutOfReach))?;
        assert_eq!(unchanged, committed);
        assert_eq!((replay.outcome, replay.replay), (Outcome::Felled, true));
        let (_, conflict) = ledger.execute(visitor, epoch, Command { expected: 1, ..cut }, None)?;
        assert_eq!(conflict.outcome, Outcome::IdConflict);
        assert!(ledger.execute(host, epoch - 1, competing, None).is_err());

        // A crash before a clean shutdown must retain the original grace cutoff.
        drop(ledger);
        assert!(Ledger::open(&dsn, &profile, visitor).is_err());
        let (mut ledger, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(restored, committed);
        assert!(ledger.execute(host, epoch, competing, None).is_err());
        assert_eq!(ledger.heartbeat(true, 2)?, (epoch, false));
        assert_eq!(ledger.heartbeat(false, 3)?, (epoch, false));
        ledger.db.execute(
            "UPDATE orun_rooms SET grace_end=now()-interval '1 second' WHERE campaign=$1",
            &[id],
        )?;
        let (resumed, suspended) = ledger.heartbeat(true, 4)?;
        assert_eq!((resumed, suspended), (epoch + 1, false));
        assert!(ledger.execute(host, epoch, competing, None).is_err());
        ledger.close(5)?;
        drop(ledger);

        let (mut ledger, restored) = Ledger::open(&dsn, &profile, host)?;
        assert_eq!(restored, Snapshot {
            epoch: resumed,
            ..committed
        });
        let (fresh, _) = ledger.heartbeat(true, 6)?;
        assert_eq!(fresh, resumed + 1);
        for (actor, command, outcome) in [
            (visitor, cut, Outcome::Felled),
            (host, competing, Outcome::Stale),
        ] {
            let (state, receipt) = ledger.execute(actor, fresh, command, None)?;
            assert_eq!(state, Snapshot {
                epoch: fresh,
                ..committed
            });
            assert_eq!(
                (receipt.outcome, receipt.replay, receipt.revision),
                (outcome, true, 1)
            );
        }
        let rows = ledger.db.query_one(
            "SELECT (SELECT count(*) FROM orun_edits WHERE campaign=$1),
             (SELECT count(*) FROM orun_chunks WHERE campaign=$1 AND revision=1),
             (SELECT count(*) FROM orun_receipts WHERE campaign=$1)",
            &[id],
        )?;
        assert_eq!(
            (
                rows.get::<_, i64>(0),
                rows.get::<_, i64>(1),
                rows.get::<_, i64>(2)
            ),
            (1, 2, 2)
        );
        println!(
            "campaign={id} visitor_command={} host_command={} revision=1 logs=1 chunks=2 \
             epochs={epoch},{resumed},{fresh}",
            cut.id, competing.id
        );
        ledger.close(7)?;
        Ok(())
    }
}
