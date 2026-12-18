//! Search stays between the desktop and the configured sign-in service.
//! Only an explicit confirmation sends the resolved ID to the room.
use crate::{Client, joyid};
use common::{comp::PresenceKind, uuid::Uuid};
use common_net::msg::{ClientGeneral, OrunInvite, OrunInviteResult};
use std::time::{Duration, Instant};
use tokio::sync::oneshot::{self, error::TryRecvError};

#[derive(Clone)]
pub enum InviteAction {
    Search(String),
    Confirm(Uuid),
    AssignTread(Option<Uuid>),
    AssignCrew(Option<Uuid>),
    Reset,
}

#[derive(Default)]
pub enum Invitation {
    #[default]
    Idle,
    Searching(oneshot::Receiver<Option<(Uuid, String)>>),
    Missing,
    Review(Uuid, String),
    Sending(OrunInvite, String, Instant),
    Allowed(Uuid, String),
    Full,
    Retry,
}

impl Invitation {
    pub(super) fn poll(&mut self, now: Instant) {
        match self {
            Self::Searching(rx) => match rx.try_recv() {
                Ok(Some((id, name))) => *self = Self::Review(id, name),
                Err(TryRecvError::Empty) => {},
                _ => *self = Self::Missing,
            },
            Self::Sending(_, _, start) if now.duration_since(*start) >= Duration::from_secs(10) => {
                *self = Self::Retry;
            },
            _ => {},
        }
    }

    fn confirm(&mut self, epoch: i64, guest: Uuid) -> Option<OrunInvite> {
        let Self::Review(id, name) = self else {
            return None;
        };
        if *id != guest {
            return None;
        }
        let request = OrunInvite { epoch, guest };
        *self = Self::Sending(request, std::mem::take(name), Instant::now());
        Some(request)
    }

    pub(crate) fn receive(&mut self, request: OrunInvite, result: OrunInviteResult) {
        if let Self::Sending(expected, name, _) = self
            && *expected == request
        {
            *self = match result {
                OrunInviteResult::Allowed => Self::Allowed(request.guest, std::mem::take(name)),
                OrunInviteResult::Full => Self::Full,
                OrunInviteResult::Denied => Self::Retry,
            };
        }
    }
}

impl Client {
    pub fn orun_invitation(&self) -> Option<&Invitation> {
        (self.orun.is_some()
            && !common_net::msg::orun::is_solo(&self.server_info.admission.campaign)
            && self.orun_status == common_net::msg::OrunStatus::Active
            && self.orun_is_host
            && matches!(self.presence, Some(PresenceKind::Character(_))))
        .then_some(&self.orun_invitation)
    }

    pub fn manage_orun_invite(&mut self, action: InviteAction) {
        let Some(invitation) = self.orun_invitation() else {
            return;
        };
        let Some(actor) = self
            .uid()
            .and_then(|uid| self.player_list.get(&uid))
            .map(|p| p.uuid)
        else {
            return;
        };
        if joyid::profile().is_none_or(|p| p.player != actor) {
            return;
        }
        match action {
            InviteAction::Search(name)
                if matches!(invitation, Invitation::Idle | Invitation::Missing) =>
            {
                let (tx, rx) = oneshot::channel();
                self.orun_invitation = Invitation::Searching(rx);
                self.runtime.spawn(async move {
                    let _ = tx.send(joyid::search(actor, name).await);
                });
            },
            InviteAction::Confirm(guest) if guest != actor && !guest.is_nil() => {
                if let Some(state) = self.orun
                    && let Some(request) = self.orun_invitation.confirm(state.epoch, guest)
                    && self
                        .send_msg_err(ClientGeneral::OrunInvite(request))
                        .is_err()
                {
                    self.orun_invitation = Invitation::Retry;
                }
            },
            InviteAction::AssignCrew(builder) => {
                if builder.is_none_or(|id| matches!(invitation, Invitation::Allowed(guest, _) if *guest == id)) {
                    self.order_crew(common::orun::crew::Order::Grant(builder));
                }
            },
            InviteAction::AssignTread(builder) => {
                let Some(state) = self.orun else { return };
                let allowed = match builder {
                    Some(id) => {
                        matches!(invitation, Invitation::Allowed(guest, _) if *guest == id)
                            && self.orun_builder.is_none()
                            && !state.planked
                            && state.logs > 0
                    },
                    None => self.orun_builder.is_some(),
                };
                if allowed {
                    let _ =
                        self.send_msg_err(ClientGeneral::OrunTread(common_net::msg::OrunTread {
                            epoch: state.epoch,
                            expected: state.revision,
                            builder,
                        }));
                }
            },
            InviteAction::Reset if !matches!(invitation, Invitation::Sending(..)) => {
                self.orun_invitation = Invitation::Idle;
            },
            _ => {},
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_requires_explicit_confirmation_and_matching_server_reply() {
        let (tx, rx) = oneshot::channel();
        let mut panel = Invitation::Searching(rx);
        let id = Uuid::from_u128(17);
        assert!(panel.confirm(1, id).is_none());
        tx.send(Some((id, "Châtaignier".into()))).unwrap();
        panel.poll(Instant::now());
        assert!(panel.confirm(1, Uuid::from_u128(18)).is_none());
        let req = panel.confirm(1, id).unwrap();
        assert!(panel.confirm(1, id).is_none());
        panel.receive(OrunInvite { epoch: 2, ..req }, OrunInviteResult::Allowed);
        panel.receive(
            OrunInvite {
                guest: Uuid::from_u128(18),
                ..req
            },
            OrunInviteResult::Full,
        );
        assert!(matches!(panel, Invitation::Sending(..)));
        panel.receive(req, OrunInviteResult::Allowed);
        assert!(matches!(panel, Invitation::Allowed(guest, s) if guest == id && s == "Châtaignier"));
    }

    #[test]
    fn late_results_do_not_reopen_review_or_report_false_success() {
        let (tx, rx) = oneshot::channel();
        let mut panel = Invitation::Searching(rx);
        drop(tx);
        panel.poll(Instant::now());
        assert!(matches!(panel, Invitation::Missing));
        let id = Uuid::from_u128(17);
        panel = Invitation::Review(id, "Yarrow".into());
        let req = panel.confirm(3, id).unwrap();
        panel.poll(Instant::now() + Duration::from_secs(11));
        panel.receive(req, OrunInviteResult::Allowed);
        assert!(matches!(panel, Invitation::Retry));
    }
}
