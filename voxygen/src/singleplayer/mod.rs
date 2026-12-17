use common::{clock::Clock, match_some};
use crossbeam_channel::{Receiver, Sender, TryRecvError, bounded, unbounded};
use server::{Error as ServerError, Event, Input, Server, ServerInitStage};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};
use tokio::runtime::Runtime;
use tracing::{info, trace};

const TPS: u64 = 30;

/// Used to start and stop the background thread running the server
/// when in singleplayer mode.
pub struct Singleplayer {
    _server_thread: JoinHandle<()>,
    stop_server_s: Sender<()>,
    pub receiver: Receiver<Result<(), ServerError>>,
    pub solo_campaign: String,
    pub init_stage_receiver: Receiver<ServerInitStage>,
    // Wether the server is stopped or not
    paused: Arc<AtomicBool>,
}

impl Singleplayer {
    /// Returns wether or not the server is paused
    pub fn is_paused(&self) -> bool { self.paused.load(Ordering::SeqCst) }

    /// Pauses if true is passed and unpauses if false (Does nothing if in that
    /// state already)
    pub fn pause(&self, state: bool) { self.paused.store(state, Ordering::SeqCst); }
}

impl Drop for Singleplayer {
    fn drop(&mut self) {
        // Ignore the result
        let _ = self.stop_server_s.send(());
    }
}

pub struct SoloSignIn {
    task: tokio::task::JoinHandle<()>,
    result: Receiver<Option<server::SoloCampaign>>,
}

impl Drop for SoloSignIn {
    fn drop(&mut self) {
        // Also drops the loopback callback listener on cancellation.
        self.task.abort();
    }
}

#[derive(Default)]
pub enum SingleplayerState {
    #[default]
    None,
    SigningIn(SoloSignIn),
    Running(Singleplayer),
}

impl SingleplayerState {
    pub fn sign_in(runtime: &Runtime) -> Self {
        let (tx, result) = bounded(1);
        let task = runtime.spawn(async move {
            let permit = server::SoloCampaign::authorize(client::joyid::prepare_solo).await;
            let _ = tx.send(permit);
        });
        Self::SigningIn(SoloSignIn { task, result })
    }

    pub fn poll_sign_in(&mut self, runtime: &Arc<Runtime>) -> Result<(), ()> {
        let Self::SigningIn(pending) = self else {
            return Ok(());
        };
        match pending.result.try_recv() {
            Ok(Some(permit)) => {
                self.launch(runtime, permit);
                Ok(())
            },
            Err(TryRecvError::Empty) => Ok(()),
            Ok(None) | Err(TryRecvError::Disconnected) => {
                *self = Self::None;
                Err(())
            },
        }
    }

    fn launch(&mut self, runtime: &Arc<Runtime>, permit: server::SoloCampaign) {
        let solo_campaign = permit.campaign().to_owned();
        let root = common_base::userdata_dir();
        let (stop_server_s, stop_server_r) = unbounded();
        let (server_stage_tx, server_stage_rx) = unbounded();
        let paused = Arc::new(AtomicBool::new(false));
        let paused1 = Arc::clone(&paused);
        let (result_sender, result_receiver) = bounded(1);
        let runtime = Arc::clone(runtime);
        let thread = thread::Builder::new()
            .name("singleplayer-server-thread".into())
            .spawn(move || {
                trace!("starting singleplayer server thread");
                let server = permit.start(
                    &root,
                    &|stage| {
                        let _ = server_stage_tx.send(stage);
                    },
                    runtime,
                );
                match server {
                    Ok(server) => {
                        if result_sender.send(Ok(())).is_ok() {
                            run_server(server, stop_server_r, paused1);
                        }
                    },
                    Err(err) => {
                        let _ = result_sender.send(Err(err));
                    },
                }
                trace!("ending singleplayer server thread");
            })
            .unwrap();
        *self = Self::Running(Singleplayer {
            _server_thread: thread,
            stop_server_s,
            init_stage_receiver: server_stage_rx,
            receiver: result_receiver,
            solo_campaign,
            paused,
        });
    }

    pub fn as_running(&self) -> Option<&Singleplayer> {
        match_some!(self, SingleplayerState::Running(s) => s)
    }

    pub fn is_running(&self) -> bool { matches!(self, SingleplayerState::Running(_)) }
}

fn run_server(mut server: Server, stop_server_r: Receiver<()>, paused: Arc<AtomicBool>) {
    info!("Starting server-cli...");

    // Set up an fps clock
    let mut clock = Clock::new(Duration::from_secs_f64(1.0 / TPS as f64));

    loop {
        // Check any event such as stopping and pausing
        match stop_server_r.try_recv() {
            Ok(()) => break,
            Err(TryRecvError::Disconnected) => break,
            Err(TryRecvError::Empty) => (),
        }

        // Wait for the next tick.
        clock.tick();

        // Skip updating the server if it's paused
        if paused.load(Ordering::SeqCst) && server.number_of_players() < 2 {
            continue;
        } else if server.number_of_players() > 1 {
            paused.store(false, Ordering::SeqCst);
        }

        let events = server
            .tick(Input::default(), clock.game_dt())
            .expect("Failed to tick server!");

        for event in events {
            match event {
                Event::ClientConnected { .. } => info!("Client connected!"),
                Event::ClientDisconnected { .. } => info!("Client disconnected!"),
                Event::Chat { entity: _, msg } => info!("[Client] {}", msg),
            }
        }

        // Clean up the server after a tick.
        server.cleanup();
    }
}
