use serde::{Deserialize, Serialize};

/// `NetworkingSettings` stores server and networking settings.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct NetworkingSettings {
    pub servers: Vec<String>,
    pub default_server: String,
    pub use_srv: bool,
    pub use_quic: bool,
    pub validate_tls: bool,
    pub player_physics_behavior: bool,
    pub lossy_terrain_compression: bool,
    #[cfg(feature = "discord")]
    pub enable_discord_integration: bool,
}

impl Default for NetworkingSettings {
    fn default() -> Self {
        Self {
            servers: vec!["127.0.0.1:24114".to_string()],
            default_server: "127.0.0.1:24114".to_string(),
            use_srv: false,
            use_quic: false,
            validate_tls: true,
            player_physics_behavior: false,
            lossy_terrain_compression: false,
            #[cfg(feature = "discord")]
            enable_discord_integration: false,
        }
    }
}

#[cfg(all(test, not(feature = "discord")))]
#[test]
fn retiring_presence_keeps_invited_rooms() {
    let previous = r#"(
        servers: ["127.0.0.1:24114", "127.0.0.1:24000"],
        default_server: "127.0.0.1:24000",
        enable_discord_integration: true,
    )"#;
    let settings: NetworkingSettings = ron::from_str(previous).unwrap();
    let saved = ron::ser::to_string(&settings).unwrap();
    assert!(!saved.contains("discord"));
    let reopened: NetworkingSettings = ron::from_str(&saved).unwrap();
    assert_eq!(reopened.default_server, "127.0.0.1:24000");
    assert_eq!(reopened.servers, ["127.0.0.1:24114", "127.0.0.1:24000"]);
}
