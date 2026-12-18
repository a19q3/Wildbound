//! Snapshot the active shore in the same transaction as its heartbeat.
//! Replacing the publisher preserves the observation number and timing.
use common::orun::{Snapshot, jug, sill, watch::Cause};
use common_net::msg::orun::{dew::Dew, pollen::Bloom, pump::Joint};
use rtsim::rule::orun::{
    Colony, Supply,
    director::{Director, Readings},
};

pub(super) fn observe(
    director: &mut Director,
    ms: i64,
    s: Snapshot,
    d: Dew,
    joint: Joint,
    colony: Colony,
    supply: Supply,
) {
    // Count only animals left on a bank without room. A departure frees
    // a place, and a reserved destination is not a second animal.
    let displaced = colony
        .residents
        .iter()
        .enumerate()
        .map(|(i, slots)| (slots.count_ones() as u8).saturating_sub(supply.capacity(i)))
        .sum();
    let tracking = |cause| director.watch.current.is_some_and(|n| n.cause == cause);
    let shaded_bell = d.family.is_some_and(|f| {
        let p = f.plot;
        // A recalled flight has not changed the pollen. Wait for the landing.
        p.terrace.shade
            && p.last == Some(Bloom::Sun)
            && p.seed.is_none()
            && p.donor.is_none()
            && (tracking(Cause::Hood) || (p.flight.is_none() && p.rest == 0))
    });
    // An empty plot at spawn is normal. Warn only about an unattended night
    // or a choice to spend a reserve. Keep the original notice until the
    // water physically reaches the beds, even if a keeper fills the jug.
    let need = tracking(Cause::Bed)
        || (s.jug.carried == 0
            && (d.cistern.is_some_and(|n| n > 0) || (d.owner.is_some() && d.sleeping)));
    let dry_rows = if need {
        (jug::ROWS - s.jug.watered).max(0) as u8
    } else {
        0
    };
    let missing_wash = if joint.exposed {
        sill::FEED.saturating_sub(joint.wash().through)
    } else {
        0
    };
    director.observe(ms, s.revision, Readings {
        ridge: joint.bank.ridge,
        missing_wash,
        displaced,
        dry_rows,
        shaded_bell,
    });
}
