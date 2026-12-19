pub mod client;
pub mod compression;
pub mod ecs_packet;
pub mod orun;
pub mod server;
pub mod world_msg;

// Reexports
pub use self::{
    client::{ClientGeneral, ClientMsg, ClientRegister, ClientType},
    compression::{
        CompressedData, GridLtrPacking, PackingFormula, QuadPngEncoding, TriPngEncoding,
        VoxelImageEncoding, WidePacking, WireChonk,
    },
    ecs_packet::EcsCompPacket,
    server::{
        CharacterInfo, ChatTypeContext, DisconnectReason, InviteAnswer, Notification, PlayerInfo,
        PlayerListUpdate, RegisterError, SerializedTerrainChunk, ServerGeneral, ServerInfo,
        ServerInit, ServerMsg, ServerRegisterAnswer,
    },
    world_msg::WorldMapMsg,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PingMsg {
    Ping,
    Pong,
}

/// A session-scoped permission, independent of party invites and sign-in.
/// Appended to the in-game message enums to preserve existing discriminants.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrunInvite {
    pub epoch: i64,
    pub guest: common::uuid::Uuid,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrunInviteResult {
    Allowed,
    Full,
    Denied,
}

/// Reserve the single step at B for one admitted visitor. None releases it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct OrunTread {
    pub epoch: i64,
    pub expected: i64,
    pub builder: Option<common::uuid::Uuid>,
}

/// Saves, commands and the wire share a single current build identity.
pub fn orun_profile(campaign: String) -> common::orun::Profile {
    common::orun::Profile::new(campaign)
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum OrunStatus {
    #[default]
    Recovering,
    Active,
    HostAway {
        seconds: u8,
    },
}
