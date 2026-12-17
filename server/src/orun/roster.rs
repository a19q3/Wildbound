//! Configured visitors survive restarts. In-game invitations are valid only
//! for the current lease epoch and never replace ticket verification.
use common::uuid::Uuid;
use common_net::msg::{OrunInvite, OrunInviteResult};
use parking_lot::Mutex;
use std::collections::HashSet;

pub(super) struct Guests {
    configured: HashSet<Uuid>,
    invited: Mutex<HashSet<Uuid>>,
}

impl Guests {
    pub(super) fn new(configured: HashSet<Uuid>) -> Self {
        Self {
            configured,
            invited: Mutex::default(),
        }
    }

    pub(super) fn contains(&self, id: Uuid) -> bool {
        self.configured.contains(&id) || self.invited.lock().contains(&id)
    }

    pub(super) fn clear_session(&mut self) { self.invited.get_mut().clear(); }

    pub(super) fn invite(
        &self,
        host: Uuid,
        actor: Uuid,
        live: bool,
        epoch: i64,
        request: OrunInvite,
    ) -> OrunInviteResult {
        use OrunInviteResult::*;
        let guest = request.guest;
        if actor != host || !live || epoch != request.epoch || guest == host || guest.is_nil() {
            return Denied;
        }
        let mut invited = self.invited.lock();
        if self.configured.contains(&guest) || invited.contains(&guest) {
            return Allowed;
        }
        if self.configured.len() + invited.len() >= 3 {
            return Full;
        }
        invited.insert(guest);
        Allowed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use OrunInviteResult::*;

    #[test]
    fn only_the_live_host_can_add_distinct_guests_to_this_epoch() {
        let id = Uuid::from_u128;
        let mut guests = Guests::new(HashSet::from([id(2)]));
        let request = |i| OrunInvite {
            epoch: 7,
            guest: id(i),
        };
        let add = |i| guests.invite(id(1), id(1), true, 7, request(i));
        assert_eq!(guests.invite(id(1), id(2), true, 7, request(3)), Denied);
        assert_eq!(guests.invite(id(1), id(1), false, 7, request(3)), Denied);
        assert_eq!(guests.invite(id(1), id(1), true, 8, request(3)), Denied);
        assert!(!guests.contains(id(3)));
        assert_eq!(add(0), Denied);
        assert_eq!(add(1), Denied);
        for guest in [2, 3, 4, 3, 2] {
            assert_eq!(add(guest), Allowed);
            assert!(guests.contains(id(guest)));
        }
        assert_eq!(add(5), Full);
        assert!(!guests.contains(id(5)));
        guests.clear_session();
        assert!(guests.contains(id(2)));
        assert!(!guests.contains(id(3)));
        assert!(!guests.contains(id(4)));
    }
}
