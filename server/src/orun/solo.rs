//! Opening a solo save requires a separate, consumed JoyID ticket. The
//! subsequent MPSC client must still pass normal server admission.
use super::Room;
use crate::{
    EditableSettings, Error, Server, ServerInitStage, Settings,
    persistence::{DatabaseSettings, SqlLogMode},
    settings::SINGLEPLAYER_SERVER_NAME,
};
use common::uuid::Uuid;
use common_net::{
    joyid::{Scope, Service, Ticket},
    msg::{orun::solo_campaign, orun_profile},
};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::runtime::Runtime;

/// Only the issuer's verified reply can create this one-use startup handle.
pub struct SoloCampaign {
    owner: Uuid,
    campaign: String,
}

impl SoloCampaign {
    pub async fn authorize(
        request: impl AsyncFnOnce(Uuid) -> Option<(String, Ticket)>,
    ) -> Option<Self> {
        // The server chooses the audience before the desktop requests the
        // ticket. It is distinct from both a hosted server and the join scope.
        let server = Uuid::new_v4();
        let (campaign, ticket) = request(server).await?;
        let scope = Scope { server, campaign };
        let _admission = common_base::startup::phase("solo_admission");
        let (_, player) = Service::configured()?.admit(&scope, ticket).await?;
        Self::bind(scope, player)
    }

    fn bind(scope: Scope, owner: Uuid) -> Option<Self> {
        if owner.is_nil() || scope.server.is_nil() || scope.campaign != solo_campaign(owner) {
            return None;
        }
        Some(Self {
            owner,
            campaign: scope.campaign,
        })
    }

    pub fn campaign(&self) -> &str { &self.campaign }

    fn settings() -> Settings {
        Settings {
            orun: true,
            // The server always creates its in-process MPSC endpoint.
            gameserver_protocols: Vec::new(),
            server_name: SINGLEPLAYER_SERVER_NAME.to_owned(),
            world_seed: common::orun::SEED,
            max_players: 1,
            max_view_distance: Some(8),
            client_timeout: Duration::from_secs(180),
            ..Settings::default()
        }
    }

    fn open(self, dsn: String) -> Result<Room, Error> {
        Room::launch(
            orun_profile(self.campaign),
            self.owner,
            Default::default(),
            dsn,
        )
    }

    pub fn start(
        self,
        root: &Path,
        report: &(dyn Fn(ServerInitStage) + Send + Sync),
        runtime: Arc<Runtime>,
    ) -> Result<Server, Error> {
        self.start_with(root, report, runtime, Room::database()?)
    }

    fn start_with(
        self,
        root: &Path,
        report: &(dyn Fn(ServerInitStage) + Send + Sync),
        runtime: Arc<Runtime>,
        dsn: String,
    ) -> Result<Server, Error> {
        let settings = Self::settings();
        settings.check_orun()?;
        let dir = root.join("orun").join(self.campaign());
        // Acquire the same lease and check the same package as a hosted
        // campaign before accessing local character and simulation data.
        let room = self.open(dsn)?;
        Server::with_room(
            settings,
            EditableSettings::singleplayer(&dir),
            DatabaseSettings {
                db_dir: dir.join("saves"),
                sql_log_mode: SqlLogMode::Disabled,
            },
            &dir,
            report,
            runtime,
            room,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orun::{
        ledger::{Ledger, Phase},
        worker::LEASE,
    };
    use common::orun::{Command, Intent, Outcome};
    use common_net::msg::{OrunInvite, OrunInviteResult};
    use std::time::Instant;

    fn scope(owner: Uuid) -> Scope {
        Scope {
            server: Uuid::new_v4(),
            campaign: solo_campaign(owner),
        }
    }

    #[test]
    fn only_the_verified_owner_selects_a_private_slot() {
        let owner = Uuid::new_v4();
        let other = Uuid::new_v4();
        let slot = SoloCampaign::bind(scope(owner), owner).unwrap();
        assert!(slot.campaign().len() <= 64);
        assert_eq!(slot.campaign(), scope(owner).campaign);
        assert_ne!(slot.campaign(), scope(other).campaign);
        assert!(SoloCampaign::bind(scope(owner), other).is_none());
        assert!(SoloCampaign::bind(scope(Uuid::nil()), Uuid::nil()).is_none());
        assert!(
            SoloCampaign::bind(
                Scope {
                    server: Uuid::nil(),
                    ..scope(owner)
                },
                owner
            )
            .is_none()
        );
        assert!(
            SoloCampaign::bind(
                Scope {
                    campaign: "terraces04".into(),
                    ..scope(owner)
                },
                owner
            )
            .is_none()
        );
        let settings = SoloCampaign::settings();
        assert_eq!(settings.max_players, 1);
        assert!(settings.gameserver_protocols.is_empty());
        assert!(settings.orun && settings.map_file.is_none());
    }

    #[test]
    #[cfg(feature = "worldgen")]
    fn legacy_worlds_and_map_overrides_stop_before_the_ledger() {
        let mut settings = SoloCampaign::settings();
        assert!(settings.check_orun().is_ok());
        let unavailable = |settings: &Settings| {
            assert!(matches!(
                Room::open(settings),
                Err(Error::Other(reason)) if reason.contains("Custom worlds are unavailable")
            ));
        };
        unavailable(&Settings::default());
        settings.world_seed ^= 1;
        unavailable(&settings);
        settings.world_seed = common::orun::SEED;
        settings.map_file = Some(crate::FileOpts::LoadAsset("legacy".into()));
        unavailable(&settings);
        settings.map_file = None;
        assert!(settings.check_orun().is_ok());
        assert_eq!(Room::default().player_limit(&settings), 1);
        for cap in [0, 1, 32, 64, 128, 129] {
            settings.world_max_players = cap;
            assert_eq!(settings.check_orun().is_ok(), (1..=128).contains(&cap));
        }
        settings.world_max_players = 128;
        settings.max_players = 5;
        assert!(settings.check_orun().is_err());
    }

    fn database() -> String {
        let dsn = std::env::var("ORUN_TEST_DATABASE").unwrap();
        assert!(
            dsn.parse::<postgres::Config>()
                .unwrap()
                .get_dbname()
                .is_some_and(|name| name.starts_with("wildbound_test"))
        );
        dsn
    }

    #[test]
    #[ignore = "requires ORUN_TEST_DATABASE for an isolated wildbound_test database"]
    fn private_ledger_restores_one_harvest_and_cannot_invite_a_second_owner() {
        let dsn = database();
        let owner = Uuid::new_v4();
        let guest = Uuid::new_v4();
        let slot = |id| SoloCampaign::bind(scope(id), id).unwrap();
        let profile = orun_profile(solo_campaign(owner));
        let (mut store, _) = Ledger::open(&dsn, &profile, owner).unwrap();
        let (epoch, _) = store.heartbeat(true, 1).unwrap();
        let command = Command {
            id: Uuid::new_v4(),
            expected: 0,
            intent: Intent::FellOrchardTree,
        };
        let (_, receipt) = store.execute(owner, epoch, command, None).unwrap();
        assert_eq!(receipt.outcome, Outcome::Felled);
        store.close(2).unwrap();
        drop(store);

        let mut room = slot(owner).open(dsn.clone()).unwrap();
        assert!(slot(owner).open(dsn.clone()).is_err());
        let session = room.0.as_mut().unwrap();
        assert!(session.state.felled);
        assert_eq!((session.state.revision, session.state.logs), (1, 1));
        use specs::WorldExt;
        session.connection = Some(specs::World::new().entities().create());
        session.phase = Some(Phase::Active);
        session.published = true;
        session.valid_until = Instant::now() + LEASE;
        let invite = OrunInvite {
            epoch: session.state.epoch,
            guest,
        };
        assert!(session.live());
        assert!(room.admitted(owner));
        assert_eq!(room.invite(owner, invite), OrunInviteResult::Denied);
        assert!(!room.admitted(guest));
        let mut other = slot(guest).open(dsn.clone()).unwrap();
        let state = other.0.as_ref().unwrap().state;
        assert!(!state.felled);
        assert_eq!((state.revision, state.logs), (0, 0));
        assert!(!other.admitted(owner));
        other.stop(3);
        room.stop(4);
        let (mut reopened, state) = Ledger::open(&dsn, &profile, owner).unwrap();
        assert_eq!(state.logs, 1);
        let (next, _) = reopened.heartbeat(true, 5).unwrap();
        let (state, retry) = reopened.execute(owner, next, command, None).unwrap();
        assert!(retry.replay);
        assert_eq!(state.logs, 1);
        reopened.close(6).unwrap();
    }

    #[cfg(feature = "worldgen")]
    #[test]
    #[ignore = "starts the embedded server with ORUN_TEST_DATABASE and a disposable save"]
    fn embedded_server_starts_on_orun_with_a_distinct_admission_scope() {
        let dsn = database();
        // The startup sampler runs this exact test twice in a private TMPDIR.
        // Only the test binary can open the fixture without a JoyID handoff.
        let sample = std::env::var("ORUN_STARTUP_FIXTURE")
            .ok()
            .map(|id| id.parse::<Uuid>().unwrap());
        if sample.is_some() {
            common_base::startup::launch("solo_fixture");
        }
        let owner = sample.unwrap_or_else(Uuid::new_v4);
        let root = std::env::temp_dir().join(format!("wildbound-solo-{owner}"));
        std::fs::create_dir_all(&root).unwrap();
        let startup = scope(owner);
        let slot = SoloCampaign::bind(startup.clone(), owner).unwrap();
        let runtime = Arc::new(Runtime::new().unwrap());
        let mut server = slot.start_with(&root, &|_| {}, runtime, dsn).unwrap();
        let info = server.get_server_info();
        assert_ne!(startup.server, info.admission.server);
        assert_eq!(info.admission.campaign, startup.campaign);
        assert_eq!(info.orun, Some(orun_profile(startup.campaign.clone())));
        assert_eq!(server.world().profile(), world::WorldProfile::Orun);
        assert_eq!(server.number_of_players(), 0);
        server
            .tick(crate::Input::default(), Duration::from_secs_f64(1.0 / 30.0))
            .unwrap();
        server.cleanup();
        if sample.is_some() {
            server.create_centered_persister(5);
            let start = Instant::now();
            while server.chunks_pending() {
                assert!(start.elapsed() < Duration::from_secs(90));
                server
                    .tick(crate::Input::default(), Duration::from_secs_f64(1.0 / 30.0))
                    .unwrap();
                server.cleanup();
                std::thread::sleep(Duration::from_millis(33));
            }
            let terrain = server.state().terrain();
            let spawn = common::orun::feet(common::orun::SITES[0].1);
            assert!(terrain.contains_key_real(terrain.pos_key(spawn.map(|v| v.floor() as i32))));
            common_base::startup::mark("stream_ready");
        } else {
            crate::orun::crossing::check_group_invite(&mut server, owner).unwrap();
        }
        drop(server);
        assert!(
            root.join("orun")
                .join(startup.campaign)
                .join("saves")
                .is_dir()
        );
        assert!(!root.join("singleplayer_worlds").exists());
        if sample.is_none() {
            std::fs::remove_dir_all(root).unwrap();
        }
    }

    #[cfg(feature = "worldgen")]
    #[test]
    #[ignore = "opens a private TCP room with ORUN_TEST_DATABASE and a disposable save"]
    fn private_room_preserves_group_invites() {
        let owner = Uuid::new_v4();
        let root = std::env::temp_dir().join(format!("wildbound-room-{owner}"));
        std::fs::create_dir_all(&root).unwrap();
        let profile = orun_profile(format!("room-{owner}"));
        let settings = Settings {
            gameserver_protocols: vec![crate::settings::Protocol::Tcp {
                address: "127.0.0.1:0".parse().unwrap(),
            }],
            max_players: 4,
            ..SoloCampaign::settings()
        };
        settings.check_orun().unwrap();
        let room = Room::launch(profile, owner, Default::default(), database()).unwrap();
        let mut server = Server::with_room(
            settings,
            EditableSettings::singleplayer(&root),
            DatabaseSettings {
                db_dir: root.join("saves"),
                sql_log_mode: SqlLogMode::Disabled,
            },
            &root,
            &|_| {},
            Arc::new(Runtime::new().unwrap()),
            room,
        )
        .unwrap();
        crate::orun::crossing::check_group_invite(&mut server, owner).unwrap();
        drop(server);
        std::fs::remove_dir_all(root).unwrap();
    }
}
