use crate::{
    chunk_serialize::{ChunkSendEntry, Delivery, SerializedChunk},
    client::Client,
    metrics::NetworkRequestMetrics,
};

use common::{comp::Presence, event::EventBus, terrain::TerrainGrid};
use common_ecs::{Job, Origin, Phase, System};
use specs::{ReadExpect, ReadStorage};

/// Deliver finished encodes, rescheduling snapshots superseded by a live edit.
#[derive(Default)]
pub struct Sys;
impl<'a> System<'a> for Sys {
    type SystemData = (
        ReadStorage<'a, Client>,
        ReadStorage<'a, Presence>,
        ReadExpect<'a, TerrainGrid>,
        ReadExpect<'a, EventBus<ChunkSendEntry>>,
        ReadExpect<'a, NetworkRequestMetrics>,
        ReadExpect<'a, crossbeam_channel::Receiver<SerializedChunk>>,
    );

    const NAME: &'static str = "chunk_send";
    const ORIGIN: Origin = Origin::Server;
    const PHASE: Phase = Phase::Create;

    fn run(
        _job: &mut Job<Self>,
        (clients, presences, terrain, requests, network_metrics, chunk_receiver): Self::SystemData,
    ) {
        let mut lossy = 0u64;
        let mut lossless = 0u64;
        let mut refresh = requests.emitter();
        for sc in chunk_receiver.try_iter() {
            if let Some(source) = &sc.source {
                match source.delivery(&terrain) {
                    Delivery::Current => {},
                    Delivery::Unloaded => continue,
                    Delivery::Refresh(chunk_key) => {
                        for entity in sc.recipients {
                            if clients.contains(entity) && presences.contains(entity) {
                                refresh.emit(ChunkSendEntry { entity, chunk_key });
                            }
                        }
                        continue;
                    },
                }
            }
            for recipient in sc.recipients {
                if let Some(client) = clients.get(recipient)
                    && client.send_prepared(&sc.msg).is_ok()
                {
                    if sc.lossy_compression {
                        lossy += 1;
                    } else {
                        lossless += 1;
                    }
                }
            }
        }
        network_metrics.chunks_served_lossy.inc_by(lossy);
        network_metrics.chunks_served_lossless.inc_by(lossless);
    }
}
