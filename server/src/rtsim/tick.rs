use super::*;
use crate::{ServerConstants, sys::terrain::SpawnEntityData};
use common::{
    calendar::Calendar,
    comp::{self, Body},
    event::{CreateNpcEvent, CreateShipEvent, DeleteEvent, EventBus, NpcBuilder},
    generation::{BodyBuilder, EntityConfig, EntityInfo},
    resources::{DeltaTime, Time, TimeOfDay},
    rtsim::ActorId,
    slowjob::SlowJobPool,
    terrain::CoordinateConversions,
    uid::IdMaps,
    util::Dir,
    weather::WeatherGrid,
};
use common_ecs::{Job, Origin, Phase, System};
use rtsim::{
    ai::ActorSystemData,
    data::actor::{Actor, Presence, Profession, SimulationMode},
};
use specs::{Entities, Join, LendJoin, Read, ReadExpect, ReadStorage, WriteExpect, WriteStorage};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};
use tracing::error;

fn humanoid_config(profession: &Profession) -> &'static str {
    match profession {
        Profession::Farmer => "common.entity.village.farmer",
        Profession::Hunter => "common.entity.village.hunter",
        Profession::Herbalist => "common.entity.village.herbalist",
        Profession::Captain => "common.entity.village.captain",
        Profession::Merchant => "common.entity.village.merchant",
        Profession::Guard => "common.entity.village.guard",
        Profession::Adventurer(rank) => match rank {
            0 => "common.entity.world.traveler0",
            1 => "common.entity.world.traveler1",
            2 => "common.entity.world.traveler2",
            3 => "common.entity.world.traveler3",
            _ => {
                error!(
                    "Tried to get configuration for invalid adventurer rank {}",
                    rank
                );
                "common.entity.world.traveler3"
            },
        },
        Profession::Blacksmith => "common.entity.village.blacksmith",
        Profession::Chef => "common.entity.village.chef",
        Profession::Alchemist => "common.entity.village.alchemist",
        Profession::Pirate(leader) => match leader {
            false => "common.entity.spot.pirate",
            true => "common.entity.spot.buccaneer",
        },
        Profession::Cultist => "common.entity.dungeon.cultist.cultist",
    }
}

fn profession_agent_mark(profession: Option<&Profession>) -> Option<comp::agent::Mark> {
    match profession {
        Some(Profession::Guard) => Some(comp::agent::Mark::Guard),
        _ => None,
    }
}

fn get_actor_entity_info(actor: &Actor, time: Option<&(TimeOfDay, Calendar)>) -> EntityInfo {
    let pos = comp::Pos(actor.wpos);

    let mut rng = actor.rng(Actor::PERM_ENTITY_CONFIG);
    if let Some(profession) = actor.profession() {
        let config_asset = humanoid_config(&profession);

        let entity_config = EntityConfig::from_asset_expect_owned(config_asset)
            .with_body(BodyBuilder::Exact(actor.body));
        let info = EntityInfo::at(pos.0)
            .with_entity_config(entity_config, Some(config_asset), &mut rng, time)
            .with_alignment(
                if matches!(profession, Profession::Cultist | Profession::Pirate(_)) {
                    comp::Alignment::Enemy
                } else {
                    comp::Alignment::Npc
                },
            )
            .with_alias(actor.get_name());
        let mark = profession_agent_mark(Some(&profession));
        info.with_agent_mark(mark)
    } else {
        let config_asset = match actor.body {
            Body::BirdLarge(body) => match body.species {
                comp::bird_large::Species::Phoenix => "common.entity.wild.aggressive.phoenix",
                comp::bird_large::Species::Cockatrice => "common.entity.wild.aggressive.cockatrice",
                comp::bird_large::Species::Roc => "common.entity.wild.aggressive.roc",
                comp::bird_large::Species::CloudWyvern => {
                    "common.entity.wild.aggressive.cloudwyvern"
                },
                comp::bird_large::Species::FlameWyvern => {
                    "common.entity.wild.aggressive.flamewyvern"
                },
                comp::bird_large::Species::FrostWyvern => {
                    "common.entity.wild.aggressive.frostwyvern"
                },
                comp::bird_large::Species::SeaWyvern => "common.entity.wild.aggressive.seawyvern",
                comp::bird_large::Species::WealdWyvern => {
                    "common.entity.wild.aggressive.wealdwyvern"
                },
            },
            Body::BipedLarge(body) => match body.species {
                comp::biped_large::Species::Ogre => "common.entity.wild.aggressive.ogre",
                comp::biped_large::Species::Cyclops => "common.entity.wild.aggressive.cyclops",
                comp::biped_large::Species::Wendigo => "common.entity.wild.aggressive.wendigo",
                comp::biped_large::Species::Werewolf => "common.entity.wild.aggressive.werewolf",
                comp::biped_large::Species::Cavetroll => "common.entity.wild.aggressive.cave_troll",
                comp::biped_large::Species::Mountaintroll => {
                    "common.entity.wild.aggressive.mountain_troll"
                },
                comp::biped_large::Species::Swamptroll => {
                    "common.entity.wild.aggressive.swamp_troll"
                },
                comp::biped_large::Species::Blueoni => "common.entity.wild.aggressive.blue_oni",
                comp::biped_large::Species::Redoni => "common.entity.wild.aggressive.red_oni",
                comp::biped_large::Species::Tursus => "common.entity.wild.aggressive.tursus",
                comp::biped_large::Species::Gigasfrost => {
                    "common.entity.world.world_bosses.gigas_frost"
                },
                comp::biped_large::Species::Gigasfire => {
                    "common.entity.world.world_bosses.gigas_fire"
                },
                species => unimplemented!("rtsim spawning for {:?}", species),
            },
            body => unimplemented!("rtsim spawning for {:?}", body),
        };
        let entity_config = EntityConfig::from_asset_expect_owned(config_asset)
            .with_body(BodyBuilder::Exact(actor.body));

        EntityInfo::at(pos.0).with_entity_config(entity_config, Some(config_asset), &mut rng, time)
    }
}

#[derive(Default)]
pub struct Sys;
impl<'a> System<'a> for Sys {
    type SystemData = (
        Entities<'a>,
        Read<'a, DeltaTime>,
        Read<'a, Time>,
        Read<'a, TimeOfDay>,
        Read<'a, EventBus<CreateShipEvent>>,
        Read<'a, EventBus<CreateNpcEvent>>,
        Read<'a, EventBus<DeleteEvent>>,
        WriteExpect<'a, RtSim>,
        ReadExpect<'a, Arc<world::World>>,
        ReadExpect<'a, world::IndexOwned>,
        ReadExpect<'a, SlowJobPool>,
        ReadStorage<'a, comp::Pos>,
        ReadStorage<'a, ActorId>,
        WriteStorage<'a, comp::Agent>,
        ReadStorage<'a, Body>,
        ReadExpect<'a, Calendar>,
        ReadExpect<'a, IdMaps>,
        ReadExpect<'a, ServerConstants>,
        ReadExpect<'a, WeatherGrid>,
        WriteStorage<'a, comp::Inventory>,
        WriteExpect<'a, comp::gizmos::RtsimGizmos>,
        ReadExpect<'a, comp::tool::AbilityMap>,
        ReadExpect<'a, comp::item::MaterialStatManifest>,
    );

    const NAME: &'static str = "rtsim::tick";
    const ORIGIN: Origin = Origin::Server;
    const PHASE: Phase = Phase::Create;

    fn run(
        _job: &mut Job<Self>,
        (
            entities,
            dt,
            time,
            time_of_day,
            create_ship_events,
            create_npc_events,
            delete_events,
            mut rtsim,
            world,
            index,
            slow_jobs,
            positions,
            rtsim_actors,
            mut agents,
            bodies,
            calendar,
            id_maps,
            server_constants,
            weather_grid,
            inventories,
            rtsim_gizmos,
            ability_map,
            msm,
        ): Self::SystemData,
    ) {
        let mut create_ship_emitter = create_ship_events.emitter();
        let mut create_npc_emitter = create_npc_events.emitter();
        let mut delete_emitter = delete_events.emitter();
        let rtsim = &mut *rtsim;
        let calendar_data = (*time_of_day, (*calendar).clone());

        // Set up rtsim inputs
        {
            let mut data = rtsim.state.data_mut();

            // Update time of day
            data.time_of_day = *time_of_day;
        }

        // Tick rtsim
        rtsim.state.tick(
            &mut ActorSystemData {
                positions: positions.clone(),
                id_maps,
                server_constants,
                weather_grid,
                inventories: Mutex::new(inventories),
                rtsim_gizmos,
                ability_map,
                msm,
            },
            &world,
            index.as_index_ref(),
            *time_of_day,
            *time,
            dt.0,
        );

        // Perform a save if required
        if rtsim
            .last_saved
            .is_none_or(|ls| ls.elapsed() > Duration::from_secs(60))
        {
            // TODO: Use slow jobs
            let _ = slow_jobs;
            rtsim.save(/* &slow_jobs, */ false);
        }

        let chunk_states = rtsim.state.resource::<ChunkStates>();
        let data = &mut *rtsim.state.data_mut();

        let mut create_event =
            |actor_id: ActorId, actor: &Actor, steering: Option<NpcBuilder>| match actor.body {
                Body::Ship(body) => {
                    create_ship_emitter.emit(CreateShipEvent {
                        pos: comp::Pos(actor.wpos),
                        ori: comp::Ori::from(Dir::new(actor.dir.with_z(0.0))),
                        ship: body,
                        rtsim_actor: Some(actor_id),
                        driver: steering,
                    });
                },
                _ => {
                    let entity_info = get_actor_entity_info(actor, Some(&calendar_data));

                    let (mut npc_builder, pos) = SpawnEntityData::from_entity_info(entity_info)
                        .into_npc_data_inner()
                        .expect("Entity loaded from assets cannot be special")
                        .to_npc_builder();

                    if let Some(agent) = &mut npc_builder.agent {
                        agent.rtsim_outbox = Some(Default::default());
                    }

                    if let Some(health) = &mut npc_builder.health
                        && let Some(presence) = &actor.presence
                    {
                        health.set_fraction(presence.health_fraction);
                    }

                    create_npc_emitter.emit(CreateNpcEvent {
                        pos,
                        ori: comp::Ori::from(Dir::new(actor.dir.with_z(0.0))),
                        npc: npc_builder.with_rtsim(actor_id).with_rider(steering),
                    });
                },
            };

        // Load in mounted npcs and their riders
        // Note that players *should* never be loaded because they are never
        // `SimulationMode::Simulated`.
        for mount in data.actors.mounts.iter_mounts() {
            let mount_actor = data
                .actors
                .actors
                .get_mut(mount)
                .expect("This should exist");
            let chunk = mount_actor.wpos.xy().as_::<i32>().wpos_to_cpos();

            if matches!(mount_actor.mode, SimulationMode::Simulated)
                && chunk_states.0.get(chunk).is_some_and(|c| c.is_some())
            {
                mount_actor.mode = SimulationMode::Loaded;

                let mut actor_info = |actor_id: ActorId| {
                    let actor = data.actors.actors.get_mut(actor_id)?;
                    if matches!(actor.mode, SimulationMode::Simulated) {
                        actor.mode = SimulationMode::Loaded;
                        let entity_info = get_actor_entity_info(actor, Some(&calendar_data));

                        let mut npc_builder = SpawnEntityData::from_entity_info(entity_info)
                            .into_npc_data_inner()
                            // EntityConfig can't represent Waypoints at all
                            // as of now, and if someone will try to spawn
                            // rtsim waypoint it is definitely error.
                            .expect("Entity loaded from assets cannot be special")
                            .to_npc_builder()
                            .0
                            .with_rtsim(actor_id);

                        if let Some(agent) = &mut npc_builder.agent {
                            agent.rtsim_outbox = Some(Default::default());
                        }

                        Some(npc_builder)
                    } else {
                        error!("Npc is loaded but vehicle is unloaded");
                        None
                    }
                };

                let steerer = data
                    .actors
                    .mounts
                    .get_steerer_link(mount)
                    .and_then(|link| actor_info(link.rider));

                let mount_actor = data.actors.actors.get(mount).expect("This should exist");
                create_event(mount, mount_actor, steerer);
            }
        }

        // Load in NPCs.
        for (actor_id, actor) in data.actors.actors.iter_mut() {
            let chunk = actor.wpos.xy().as_::<i32>().wpos_to_cpos();

            // Load the NPC into the world if it's in a loaded chunk and is not already
            // loaded
            if matches!(actor.mode, SimulationMode::Simulated)
                && chunk_states.0.get(chunk).is_some_and(|c| c.is_some())
                // Riding npcs will be spawned by the vehicle.
                && data.actors.mounts.get_mount_link(actor_id).is_none()
            {
                actor.mode = SimulationMode::Loaded;
                // Don't 'spawn in' players, their entities are managed by the server
                if actor.character().is_none() {
                    create_event(actor_id, actor, None);
                }
            }
        }

        // Synchronise rtsim NPC with entity data
        for (entity, pos, body, rtsim_actor, mut agent) in (
            &entities,
            &positions,
            &bodies,
            &rtsim_actors,
            (&mut agents).maybe(),
        )
            .join()
        {
            if let Some(actor) = data.actors.get_mut(*rtsim_actor) {
                // Update actor state
                actor.wpos = pos.0;
                actor.body = *body;

                // For players, let rtsim know that the character is present in the world
                if let Some(character) = actor.character_mut() {
                    character.last_present_at = Some(data.tick);
                    actor.presence.get_or_insert(Presence {
                        // TODO: This isn't correct, use the actual health %
                        health_fraction: 1.0,
                    });
                }

                // TODO: Update other attributes here

                match actor.mode {
                    SimulationMode::Loaded => {
                        // Update entity state
                        if let Some(agent) = &mut agent
                            && let Some(npc) = actor.npc_mut()
                        {
                            agent.rtsim_controller.personality = npc.personality;
                            agent.rtsim_controller.look_dir = npc.controller.look_dir;
                            agent.rtsim_controller.activity = npc.controller.activity;
                            agent
                                .rtsim_controller
                                .actions
                                .extend(std::mem::take(&mut npc.controller.actions));
                            if let Some(rtsim_outbox) = &mut agent.rtsim_outbox {
                                npc.inbox.append(rtsim_outbox);
                            }
                        }
                    },
                    SimulationMode::Simulated => {
                        // Never try to 'dissolve' players back into the rtsim matrix
                        if actor.character().is_none() {
                            delete_emitter.emit(DeleteEvent(entity));
                        }
                    },
                }
            }
        }
    }
}

#[test]
fn orun_professions_keep_their_roles_without_synthesizing_trade_stock() {
    use common::{
        comp::agent::Mark,
        rtsim::{Profession::*, Role},
    };

    for job in [
        Merchant, Farmer, Herbalist, Chef, Blacksmith, Hunter, Alchemist, Guard,
    ] {
        let actor = Actor::new_npc(
            123,
            Vec3::zero(),
            comp::humanoid::Body::random().into(),
            Role::Civilised(Some(job)),
        );
        let orun = get_actor_entity_info(&actor, None);
        assert_eq!(orun.body, actor.body);
        let inventory = comp::Inventory::with_loadout(orun.loadout.build(), orun.body);
        assert!(
            inventory.equipped_items_with_slot().next().is_some(),
            "{job:?}"
        );
        if matches!(job, Guard) {
            assert_eq!(orun.agent_mark, Some(Mark::Guard));
        } else {
            assert_eq!(orun.agent_mark, None);
        }
    }
}
