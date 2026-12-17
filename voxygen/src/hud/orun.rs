//! Command feedback is separate from the shared stock total. Displaying a
//! recovered receipt must never appear to grant the yield a second time.
use client::orun::Feedback;
use common::orun::Outcome;

pub(super) fn label(feedback: Feedback) -> &'static str {
    match feedback {
        Feedback::HostAway(_) => "orun-host-away",
        Feedback::RoomRecovering => "orun-room-recovering",
        Feedback::Syncing => "orun-syncing",
        Feedback::Refreshing => "orun-refreshing",
        Feedback::Sending => "orun-sending",
        Feedback::Recovering => "orun-recovering",
        Feedback::Spilled => "orun-spilled",
        Feedback::Storage => "orun-storage",
        Feedback::Result(r) => match r.outcome {
            Outcome::Dug | Outcome::Backfilled if r.replay => "orun-gallery-confirmed",
            Outcome::Dug => "orun-gallery-dug",
            Outcome::Backfilled => "orun-gallery-filled",
            Outcome::GalleryOccupied => "orun-gallery-occupied",
            Outcome::Filled | Outcome::Watered if r.replay => "orun-jug-confirmed",
            Outcome::Filled => "orun-filled",
            Outcome::Watered => "orun-watered",
            Outcome::Spilled => "orun-spilled",
            Outcome::Felled if r.replay => "orun-timber-confirmed",
            Outcome::Felled => "orun-timber-added",
            Outcome::Opened | Outcome::Closed if r.replay => "orun-gate-confirmed",
            Outcome::Opened => "orun-opened",
            Outcome::Closed => "orun-closed",
            Outcome::Stale => "orun-stale",
            Outcome::IdConflict => "orun-conflict",
            Outcome::HostOnly => "orun-edit-host",
            Outcome::Fitted | Outcome::Salvaged if r.replay => "orun-plank-confirmed",
            Outcome::Fitted => "orun-plank-fitted",
            Outcome::Salvaged => "orun-plank-salvaged",
            Outcome::NeedTimber => "orun-need-timber",
            Outcome::Occupied => "orun-plank-occupied",
            Outcome::OutOfReach => "orun-too-far",
            Outcome::Obstructed => "orun-obstructed",
            Outcome::Exhausted => "orun-exhausted",
            Outcome::Busy | Outcome::Unavailable => "orun-recovering",
        },
    }
}
