//! Observe a still keeper at the downwind edge of a bloom. Never accept
//! a duration from the client. A fresh entity must earn a fresh approach.
use common_net::msg::orun::pollen::{Approach, Bloom, Task};
use specs::Entity;
#[cfg(test)] use std::time::Duration;
use std::{collections::HashMap, time::Instant};
use vek::Vec3;

#[derive(Default)]
pub(super) struct Watch(HashMap<Entity, Approach>);

impl Watch {
    pub(super) fn sample(
        &mut self,
        now: Instant,
        players: impl Iterator<Item = (Entity, Vec3<f32>)>,
    ) {
        for (entity, pos) in players {
            if let Some(next) = Approach::sample(self.0.get(&entity).copied(), pos, now) {
                self.0.insert(entity, next);
            }
        }
        self.0.retain(|_, a| a.observed_at(now));
    }

    pub(super) fn wing(&self, entity: Entity, pos: Vec3<f32>,
        task: common_net::msg::orun::wing::Task, now: Instant) -> bool {
        use common_net::msg::orun::wing::{self, Task::*};
        wing::at(pos) == Some(task.station()) && (!matches!(task, Invite(_) | Bond(_))
            || self.0.get(&entity).is_some_and(|a| a.ready(pos, now)))
    }

    pub(super) fn allows(&self, entity: Entity, pos: Vec3<f32>, task: Task, now: Instant) -> bool {
        Bloom::at(pos) == Some(task.flower())
            && (!matches!(task, Task::Lead(_))
                || self.0.get(&entity).is_some_and(|a| a.ready(pos, now)))
    }
}

#[test]
fn the_downwind_wait_resets_after_motion_or_an_interruption() {
    use specs::{Builder, World, WorldExt};
    let mut world = World::new();
    let keeper = world.create_entity().build();
    let mut watch = Watch::default();
    let origin = Bloom::Sun.downwind();
    let start = Instant::now();
    let task = Task::Lead(Bloom::Sun);
    let t = |n| start + Duration::from_millis(n);
    for n in 0..=4 {
        watch.sample(t(n * 250), [(keeper, origin)].into_iter());
        assert_eq!(watch.allows(keeper, origin, task, t(n * 250)), n == 4);
    }
    assert!(!watch.allows(keeper, origin, Task::Lead(Bloom::Bell), t(1000)));
    let step = origin + Vec3::unit_x() * 0.2;
    watch.sample(t(1100), [(keeper, step)].into_iter());
    assert!(!watch.allows(keeper, step, task, t(1100)));
    watch.sample(t(2300), [(keeper, step)].into_iter());
    assert!(!watch.allows(keeper, step, task, t(2300)));
    watch.sample(t(2400), std::iter::empty());
    assert!(watch.0.is_empty());
}
