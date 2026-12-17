use crate::client::PreparedMsg;
use common::terrain::{TerrainChunk, TerrainGrid};
use specs::Entity;
use std::sync::{Arc, Weak};
use vek::Vec2;

/// Sending a chunk to the user works the following way:
/// A system like `msg::terrain` `terrain` or `terrain_sync` either decide to
/// trigger chunk generation, or if the chunk already exists
/// push a `ChunkSendQueue` to the eventbus.
/// The `chunk_serialize` system will coordinate serializing via a SlowJob
/// outside of the tick. On the next tick, the `chunk_send` system will pick up
/// finished chunks.
///
/// Deferring allows us to remove code duplication and maybe serialize ONCE,
/// send to MULTIPLE clients
/// TODO: store a urgent flag and seperate even more, 5 ticks vs 5 seconds
#[derive(Debug, PartialEq, Eq)]
pub struct ChunkSendEntry {
    pub(crate) entity: Entity,
    pub(crate) chunk_key: Vec2<i32>,
}

pub struct SerializedChunk {
    pub(crate) source: Option<ChunkSource>,
    pub(crate) lossy_compression: bool,
    pub(crate) msg: PreparedMsg,
    pub(crate) recipients: Vec<Entity>,
}

/// A delayed full chunk must never undo a block delta that has already
/// been sent. TerrainGrid writes through Arc::make_mut, which detaches
/// weak references even after the encoder has dropped its strong copy.
pub(crate) struct ChunkSource {
    key: Vec2<i32>,
    chunk: Weak<TerrainChunk>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Delivery {
    Current,
    Refresh(Vec2<i32>),
    Unloaded,
}

impl ChunkSource {
    pub(crate) fn new(key: Vec2<i32>, chunk: &Arc<TerrainChunk>) -> Self {
        Self {
            key,
            chunk: Arc::downgrade(chunk),
        }
    }

    pub(crate) fn delivery(&self, terrain: &TerrainGrid) -> Delivery {
        match terrain.get_key_arc_real(self.key) {
            None => Delivery::Unloaded,
            Some(live) if Arc::as_ptr(live) == self.chunk.as_ptr() => Delivery::Current,
            Some(_) => Delivery::Refresh(self.key),
        }
    }
}
