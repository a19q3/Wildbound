//! A local, cancellable walk through a live structure. A highlighted load
//! is never a batch command. Every tap has its own journal id and price.
use super::{Client, Feedback, Intent, Outcome, Receipt, Uuid, drawing::Ink};
use common::orun::work::{Bill, Edit, Tile, salvage::Review};
use vek::Vec3;

pub struct Tool {
    pub root: Edit,
    epoch: i64,
    revision: i64,
    review: Option<Review>,
    choice: usize,
    pending: Option<Uuid>,
    pub status: Result<(), Outcome>,
}

pub fn marks(review: &Review, shore: Option<Edit>, ready: bool) -> Vec<(Vec3<i32>, Ink)> {
    let mut lines = review
        .parts
        .iter()
        .map(|e| (e.pos, Ink::Waiting))
        .collect::<Vec<_>>();
    if let Some(last) = lines.last_mut() {
        last.1 = Ink::Source;
    }
    let ink = if ready { Ink::Next } else { Ink::Blocked };
    if let Some(edit) = shore {
        lines.push((edit.pos, ink));
    } else if let Some(next) = lines.first_mut() {
        next.1 = ink;
    }
    lines
}

impl Tool {
    pub fn inspect(client: &Client, pos: Vec3<i32>) -> Option<Self> {
        let room = client.orun?;
        let tile = client.installed_work(pos).filter(|t| *t != Tile::Cut)?;
        let mut review = Review::survey(pos, |p| client.installed_work(p));
        if let Some(plan) = &mut review {
            // Show physically possible props, even if the store is empty.
            // Check the real stock and grants again on the selected option.
            plan.shores.retain(|e| {
                client.position().is_some_and(|feet| {
                    e.check(
                        &client.state().terrain(),
                        feet,
                        e.tile.cost(),
                        None,
                        |p| client.installed_work(p),
                        |p| client.orun_sync.protected(p),
                    )
                    .is_ok()
                })
            });
        }
        let mut tool = Self {
            root: Edit { pos, tile },
            epoch: room.epoch,
            revision: room.revision,
            review,
            choice: 0,
            pending: None,
            status: Err(Outcome::Busy),
        };
        tool.status = tool.check(client);
        Some(tool)
    }

    pub fn parts(&self) -> &[Edit] { self.review.as_ref().map_or(&[], |r| r.parts.as_slice()) }

    pub fn choices(&self) -> usize { self.review.as_ref().map_or(0, |r| r.shores.len()) }

    pub fn shore(&self) -> Option<Edit> {
        self.review
            .as_ref()?
            .shores
            .get(self.choice.checked_sub(1)?)
            .copied()
    }

    pub fn cycle(&mut self, client: &Client) {
        if self.pending.is_none() {
            self.choice = (self.choice + 1) % (1 + self.choices());
            self.status = self.check(client);
        }
    }

    pub fn marks(&self) -> Vec<(Vec3<i32>, Ink)> {
        match &self.review {
            Some(r) => marks(r, self.shore(), self.status.is_ok()),
            None => vec![(self.root.pos, Ink::Blocked)],
        }
    }

    pub fn proposal(&self) -> Option<(Edit, Bill)> {
        if let Some(e) = self.shore() {
            Some((e, -e.tile.cost()))
        } else {
            let part = self.parts().first()?;
            Some((part.removal(), part.tile.cost()))
        }
    }

    fn check(&self, client: &Client) -> Result<(), Outcome> {
        if self.pending.is_some() {
            return Err(Outcome::Busy);
        }
        let room = client.orun.ok_or(Outcome::Unavailable)?;
        if (room.epoch, room.revision) != (self.epoch, self.revision)
            || self
                .parts()
                .iter()
                .any(|e| client.installed_work(e.pos) != Some(e.tile))
        {
            return Err(Outcome::Stale);
        }
        let (edit, _) = self.proposal().ok_or(Outcome::Bearing)?;
        if edit.tile == Tile::Cut
            && !client.orun_is_host
            && !client
                .orun_workshops.iter()
                .any(|w| w.permits(self.parts()[0]))
        {
            return Err(Outcome::HostOnly);
        }
        client.work_preview(edit)
    }

    pub fn confirm(&mut self, client: &mut Client) {
        if self.status.is_err() {
            return;
        }
        self.status = self.check(client);
        if self.status.is_err() {
            return;
        }
        let Some((edit, _)) = self.proposal() else {
            return;
        };
        // A newly streamed dependency or an out-of-date outline must not
        // silently change the next cut, even within the same revision.
        let fresh = Review::survey(self.root.pos, |p| client.installed_work(p));
        if fresh.is_none_or(|r| {
            r.parts != self.parts() || self.shore().is_some_and(|e| !r.shores.contains(&e))
        }) {
            self.status = Err(Outcome::Stale);
            return;
        }
        let intent = if edit.tile == Tile::Cut {
            Intent::Reclaim(self.parts()[0])
        } else {
            Intent::Work(edit)
        };
        client.stage_intent(intent, self.revision);
        self.pending = client
            .orun_journal
            .as_ref()
            .and_then(|j| j.pending.as_ref())
            .map(|p| p.command.id);
        self.status = Err(Outcome::Busy);
    }

    fn advances(&self, receipt: Receipt) -> bool {
        self.pending == Some(receipt.id)
            && self.revision.checked_add(1) == Some(receipt.revision)
            && if self.shore().is_some() {
                receipt.outcome == Outcome::Built
            } else {
                receipt.outcome == Outcome::Reclaimed && self.parts().len() > 1
            }
    }

    /// Return true when the normal receipt should take over. Never advance
    /// to a new selection on another resident's edit or on a lost reply.
    pub fn update(&mut self, client: &Client) -> bool {
        if let Some(id) = self.pending {
            let Some(journal) = client.orun_journal.as_ref() else {
                return true;
            };
            if journal.pending.as_ref().is_some_and(|p| p.command.id == id) {
                return false;
            }
            let Some((_, Feedback::Result(r))) = journal.feedback else {
                return true;
            };
            if !self.advances(r)
                || client
                    .orun
                    .is_none_or(|s| (s.epoch, s.revision) != (self.epoch, r.revision))
            {
                return true;
            }
            let Some(next) = Self::inspect(client, self.root.pos) else {
                return true;
            };
            let expected = if self.shore().is_some() {
                std::slice::from_ref(&self.root)
            } else {
                &self.parts()[1..]
            };
            if next.parts() != expected {
                return true;
            }
            *self = next;
        }
        self.status = self.check(client);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Tile::*;

    fn loaded() -> Tool {
        let p = Vec3::new(124, 384, 25);
        let parts = [Post, Beam, Floor];
        let review = Review::survey(p, |q| {
            (q.x == p.x && q.z == p.z)
                .then(|| parts.get((q.y - p.y) as usize).copied())
                .flatten()
        })
        .unwrap();
        Tool {
            root: Edit { pos: p, tile: Post },
            epoch: 12,
            revision: 27,
            review: Some(review),
            choice: 0,
            pending: None,
            status: Ok(()),
        }
    }

    #[test]
    fn the_arrow_and_the_bill_name_one_part_on_each_route() {
        let mut t = loaded();
        let site = t.root.pos;
        let beam = site + Vec3::unit_y();
        let floor = beam + Vec3::unit_y();
        assert_eq!(t.marks(), [
            (floor, Ink::Next),
            (beam, Ink::Waiting),
            (site, Ink::Source)
        ]);
        assert_eq!(
            t.proposal(),
            Some((
                Edit {
                    pos: floor,
                    tile: Cut
                },
                Floor.cost()
            ))
        );
        t.choice = 1;
        let prop = Edit {
            pos: beam - Vec3::unit_z(),
            tile: Post,
        };
        assert_eq!(t.proposal(), Some((prop, -Post.cost())));
        assert_eq!(t.marks().last(), Some(&(prop.pos, Ink::Next)));
        t.status = Err(Outcome::NeedBoards);
        assert_eq!(t.marks().last(), Some(&(prop.pos, Ink::Blocked)));
        assert!(!t.marks().iter().any(|(_, ink)| *ink == Ink::Next));
    }

    #[test]
    fn advance_only_on_the_reviewed_actions_own_next_receipt() {
        let mut t = loaded();
        let ack = Receipt {
            id: Uuid::new_v4(),
            outcome: Outcome::Reclaimed,
            revision: 28,
            replay: false,
        };
        assert!(!t.advances(ack));
        t.pending = Some(ack.id);
        assert!(t.advances(ack));
        assert!(!t.advances(Receipt {
            id: Uuid::new_v4(),
            ..ack
        }));
        assert!(!t.advances(Receipt {
            revision: 29,
            ..ack
        }));
        assert!(!t.advances(Receipt {
            outcome: Outcome::Stale,
            ..ack
        }));
        t.choice = 1;
        assert!(!t.advances(ack));
        assert!(t.advances(Receipt {
            outcome: Outcome::Built,
            ..ack
        }));
        t.choice = 0;
        t.review.as_mut().unwrap().parts.drain(..2);
        assert!(!t.advances(ack));
    }
}
