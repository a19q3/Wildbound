use super::{
    Client, Talk, Uuid,
    nursery::{self, Care},
};
use common::{orun::sill, terrain::BlockKind, vol::ReadVol};
use common_net::msg::orun::{
    temper::{self, Kiln},
    voyage::{Port, Station},
};
use std::time::Instant;
use vek::Vec3;

impl Client {
    // Away from home dewgullet() only presents a passenger. The kiln
    // still travels in the authoritative family snapshot.
    pub fn kiln(&self) -> Option<Kiln> { Some(self.orun_dew.as_ref()?.current.family?.kiln) }

    pub fn kiln_hint(&self) -> Option<&'static str> {
        let kiln = self.kiln()?;
        let joint = self.orun_pulse()?.joint;
        let actor = self.player_list.get(&self.uid()?)?.uuid;
        if self.position()?.distance(sill::ridge_target()) > 5.
            || joint.load > sill::LIMIT
        {
            return None;
        }
        if kiln.spare {
            return Some("orun-temper-stock");
        }
        if kiln.smith?.keeper != actor {
            return None;
        }
        if joint.bank.ridge {
            Some("orun-temper-ridge")
        } else if joint.exposed && !joint.rinsed && joint.bank.seal == sill::Seal::Bare {
            Some("orun-temper-rake")
        } else {
            None
        }
    }

    pub fn can_fire(&self) -> bool {
        let Some(actor) = self.uid().and_then(|id| self.player_list.get(&id)) else {
            return false;
        };
        self.orun_chart.port == Port::Orun
            && self
                .position()
                .is_some_and(|pos| nursery::near(sill::ridge_target(), pos))
            && self
                .orun_pulse()
                .and_then(|p| self.kiln()?.fire(actor.uuid, p.joint))
                .is_some()
    }

    pub(super) fn tend_kiln(&mut self, sneak: bool, hit: Option<Vec3<i32>>) -> bool {
        let Some(kiln) = self.kiln() else {
            return false;
        };
        let Some(pos) = self.position() else {
            return false;
        };
        let Some(actor) = self
            .uid()
            .and_then(|id| self.player_list.get(&id))
            .map(|p| p.uuid)
        else {
            return false;
        };
        let Some(pulse) = self.orun_pulse() else {
            return false;
        };
        let (task, individual) = match self.orun_chart.port {
            Port::Mordane if self.orun_chart.at(pos) == Some(Station::Vent) => {
                let Some(task) = kiln.bond(&self.orun_chart, pulse.ms, actor) else {
                    return false;
                };
                let Some(profile) = self.server_info.orun.as_ref() else {
                    return true;
                };
                (task, temper::identity(&profile.campaign))
            },
            Port::Orun if sneak && hit == Some(sill::ridge()) => {
                // Never turn a stale firing gesture into destructive shovelling.
                let Some(task) = kiln.fire(actor, pulse.joint) else {
                    return true;
                };
                if !self.can_fire()
                    || !self
                        .state()
                        .terrain()
                        .get(sill::ridge())
                        .is_ok_and(|b| b.kind() == BlockKind::Earth)
                {
                    return true;
                }
                (task, kiln.smith.unwrap().id)
            },
            _ => return false,
        };
        let (Some(s), Some(d)) = (self.orun, self.orun_dew.as_ref()) else {
            return true;
        };
        let talk = Talk {
            id: Uuid::new_v4(),
            individual,
            epoch: s.epoch,
            sequence: d.current.sequence,
            install: None,
            care: Some(Care::Temper(task)),
        };
        let now = Instant::now();
        if let Some(journal) = &mut self.orun_journal
            && let Err(err) = journal.stage_carrier(talk, now)
        {
            self.storage_error(err, now);
        }
        true
    }
}
