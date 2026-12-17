use common::{
    comp::{
        Content, UtteranceKind,
        agent::{AgentEvent, Target, TimerAction},
    },
    rtsim::NpcInput,
};
use rand::RngExt;

use crate::sys::agent::util::get_entity_by_id;

use super::{BehaviorData, BehaviorTree};

enum ActionStateInteractionTimers {
    TimerInteraction = 0,
}

/// Interact if incoming messages
pub fn process_inbox_sound_and_hurt(bdata: &mut BehaviorData) -> bool {
    if !bdata.agent.inbox.is_empty() {
        if matches!(
            bdata.agent.inbox.front(),
            Some(AgentEvent::ServerSound(_)) | Some(AgentEvent::Hurt)
        ) {
            let sound = bdata.agent.inbox.pop_front();
            match sound {
                Some(AgentEvent::ServerSound(sound)) => {
                    bdata.agent.sounds_heard.push(sound);
                },
                Some(AgentEvent::Hurt) => {
                    // Hurt utterances at random upon receiving damage
                    if bdata.rng.random::<f32>() < 0.4 {
                        bdata.controller.push_utterance(UtteranceKind::Hurt);
                    }
                },
                //Note: this should be unreachable
                Some(_) | None => {},
            }
        } else {
            bdata.agent.behavior_state.timers
                [ActionStateInteractionTimers::TimerInteraction as usize] = 0.1;
        }
    }
    false
}

/// If we receive a new interaction, start the interaction timer
pub fn process_inbox_interaction(bdata: &mut BehaviorData) -> bool {
    if BehaviorTree::interaction(bdata.agent).run(bdata) {
        bdata
            .agent
            .timer
            .start(bdata.read_data.time.0, TimerAction::Interact);
    }
    false
}

/// Increment agent's behavior_state timer
pub fn increment_timer_deltatime(bdata: &mut BehaviorData) -> bool {
    bdata.agent.behavior_state.timers[ActionStateInteractionTimers::TimerInteraction as usize] +=
        bdata.read_data.dt.0;
    false
}

pub fn handle_inbox_dialogue(bdata: &mut BehaviorData) -> bool {
    let BehaviorData {
        agent, read_data, ..
    } = bdata;

    if !matches!(agent.inbox.front(), Some(AgentEvent::Dialogue(_, _))) {
        return false;
    }

    if let Some(AgentEvent::Dialogue(sender, dialogue)) = agent.inbox.pop_front()
        && let Some(rtsim_outbox) = &mut agent.rtsim_outbox
        && let Some(sender_entity) = read_data.id_maps.uid_entity(sender)
        && let Some(sender_actor_id) = read_data.rtsim_actors.get(sender_entity)
    {
        rtsim_outbox.push_back(NpcInput::Dialogue(*sender_actor_id, dialogue));
        return false;
    }
    true
}

/// Handles Talk event if the front of the agent's inbox contains one
pub fn handle_inbox_talk(bdata: &mut BehaviorData) -> bool {
    let BehaviorData {
        agent, read_data, ..
    } = bdata;

    if !matches!(agent.inbox.front(), Some(AgentEvent::Talk(_))) {
        return false;
    }

    if let Some(AgentEvent::Talk(by)) = agent.inbox.pop_front() {
        let by_entity = get_entity_by_id(by, read_data);

        if let Some(rtsim_outbox) = &mut agent.rtsim_outbox
            && let Some(by_entity) = by_entity
            && let Some(actor_id) = read_data.rtsim_actors.get(by_entity)
        {
            rtsim_outbox.push_back(NpcInput::Interaction(*actor_id));
            return false;
        }

        if agent.allowed_to_speak()
            && let Some(target) = by_entity
        {
            let target_pos = read_data.positions.get(target).map(|pos| pos.0);

            agent.target = Some(Target::new(
                target,
                false,
                read_data.time.0,
                false,
                target_pos,
            ));
            // We're always aware of someone we're talking to
            agent.awareness.set_maximally_aware();
        }
    }
    true
}

/// End conversations when the agent is busy.
pub fn handle_inbox_cancel_interactions(bdata: &mut BehaviorData) -> bool {
    let BehaviorData {
        agent,
        agent_data,
        emitters,
        ..
    } = bdata;

    if let Some(msg) = agent.inbox.front() {
        match msg {
            AgentEvent::Talk(by) | AgentEvent::Dialogue(by, _) => {
                if agent
                    .target
                    .zip(get_entity_by_id(*by, bdata.read_data))
                    // In combat, speak to players that aren't the current target.
                    .is_some_and(|(target, speaker)| !target.hostile || target.target != speaker)
                {
                    agent_data.chat_npc_if_allowed_to_speak(
                        Content::localized("npc-speech-villager_busy"),
                        agent,
                        emitters,
                    );
                }
            },
            AgentEvent::ServerSound(_) | AgentEvent::Hurt => return false,
        };

        agent.inbox.pop_front();
    }
    false
}
