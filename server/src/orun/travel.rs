//! Apply the chart boundary after movement, mounts and server-side events,
//! before computing the regions sent to clients.
use common::{
    comp::{ForceUpdate, Pos, Presence, PresenceKind, Vel},
};
use specs::{Join, World, WorldExt};

pub(crate) fn constrain_keepers(ecs: &World) {
    use common_net::msg::orun::voyage::Port;
    let room = ecs.try_fetch::<super::Room>();
    let session = room.as_ref().and_then(|r| r.0.as_ref());
    let coverage = session.map(|s| s.coverage).unwrap_or_default();
    let players = session.map(|_| ecs.read_storage::<common::comp::Player>());
    let presences = ecs.read_storage::<Presence>();
    let mut positions = ecs.write_storage::<Pos>();
    let mut velocities = ecs.write_storage::<Vel>();
    let mut updates = ecs.write_storage::<ForceUpdate>();
    for (entity, presence, pos, vel) in
        (&ecs.entities(), &presences, &mut positions, &mut velocities).join()
    {
        let (port, seat) = players.as_ref().and_then(|p| p.get(entity)).zip(session)
            .map_or((Port::Orun, 0), |(player, r)| r.fleet.position(&r.chart, player.uuid()));
        if matches!(presence.kind, PresenceKind::Character(_))
            && port.constrain_on(coverage, seat, pos, vel)
            && let Some(update) = updates.get_mut(entity)
        {
            update.update();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use common::{ViewDistances, character::CharacterId};
    use specs::Builder;
    use vek::Vec3;

    #[test]
    fn correct_four_keepers_once_without_moving_observers() {
        let mut ecs = World::new();
        ecs.register::<Presence>();
        ecs.register::<Pos>();
        ecs.register::<Vel>();
        ecs.register::<ForceUpdate>();
        let mut spawn = |kind, xy| {
            let (x, y) = xy;
            ecs.create_entity()
                .with(Presence::new(
                    ViewDistances {
                        terrain: 5,
                        entity: 5,
                    },
                    kind,
                ))
                .with(Pos(Vec3::new(x, y, 180.)))
                .with(Vel::zero())
                .with(ForceUpdate::default())
                .build()
        };
        let keepers = [(864., 1280.), (2912., 1280.), (1280., 864.), (1280., 2912.)]
            .into_iter()
            .enumerate()
            .map(|(i, xy)| spawn(PresenceKind::Character(CharacterId(i as i64)), xy))
            .collect::<Vec<_>>();
        let viewer = spawn(PresenceKind::Spectator, (100., 90.));
        let loading = spawn(PresenceKind::LoadingCharacter(CharacterId(5)), (100., 90.));
        constrain_keepers(&ecs);
        constrain_keepers(&ecs);
        let updates = ecs.read_storage::<ForceUpdate>();
        let positions = ecs.read_storage::<Pos>();
        for e in keepers {
            assert_eq!(updates.get(e).unwrap().counter(), 1);
            assert!(updates.get(e).unwrap().is_forced());
            let p = positions.get(e).unwrap().0;
            assert!((864.5..=2911.5).contains(&p.x) && (864.5..=2911.5).contains(&p.y));
        }
        for e in [viewer, loading] {
            assert_eq!(updates.get(e).unwrap().counter(), 0);
            assert_eq!(positions.get(e).unwrap().0, Vec3::new(100., 90., 180.));
        }
    }
}
