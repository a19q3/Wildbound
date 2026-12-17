use client::{
    Client, ClientInitStage, CredentialProvider, Credentials, ServerInfo,
    addr::ConnectionArgs,
    error::{Error as ClientError, NetworkConnectError, NetworkError},
};
use common_net::msg::ClientType;
use crossbeam_channel::{Receiver, Sender, TryRecvError, unbounded};
use std::{path::Path, sync::Arc, time::Duration};
use tokio::{
    runtime,
    sync::{Mutex, Notify, mpsc},
};
use tracing::{trace, warn};

#[derive(Debug)]
#[expect(clippy::enum_variant_names)] //TODO: evaluate ClientError ends with Enum name
pub enum Error {
    ClientError {
        error: ClientError,
        mismatched_server_info: Option<ServerInfo>,
    },
    ClientCrashed,
    ServerNotFound,
}

#[expect(clippy::large_enum_variant)]
pub enum InitOutMsg {
    RequestCredentials,
    Done(Result<Client, Error>),
}

struct UiCredentialProvider {
    solo_campaign: Option<String>,
    request_tx: Sender<InitOutMsg>,
    credentials_response_rx: Mutex<mpsc::Receiver<Result<Credentials, ()>>>,
}

impl CredentialProvider for UiCredentialProvider {
    fn solo_campaign(&self) -> Option<&str> { self.solo_campaign.as_deref() }

    async fn get_credentials(&self) -> Result<Credentials, ()> {
        // The player has already pressed Continue with JoyID to open this
        // private save. The client still requests a new scoped ticket.
        if self.solo_campaign.is_some() {
            return Ok(Credentials::JoyId);
        }
        self.request_tx
            .send(InitOutMsg::RequestCredentials)
            .map_err(|_| ())?;
        self.credentials_response_rx
            .lock()
            .await
            .recv()
            .await
            .ok_or(())?
    }
}

// Used to asynchronously parse the server address, resolve host names,
// and create the client (which involves establishing a connection to the
// server).
pub struct ClientInit {
    rx: Receiver<InitOutMsg>,
    stage_rx: Receiver<ClientInitStage>,
    credentials_tx: mpsc::Sender<Result<Credentials, ()>>,
    cancel: Arc<Notify>,
}
impl ClientInit {
    pub fn new(
        connection_args: ConnectionArgs,
        runtime: Arc<runtime::Runtime>,
        locale: Option<String>,
        config_dir: &Path,
        client_type: ClientType,
        solo_campaign: Option<String>,
    ) -> Self {
        let (tx, rx) = unbounded();
        let (credentials_tx, credentials_rx) = mpsc::channel(1);
        let (init_stage_tx, init_stage_rx) = unbounded();
        let cancel = Arc::new(Notify::new());
        let cancel2 = Arc::clone(&cancel);

        let runtime2 = Arc::clone(&runtime);
        let config_dir = config_dir.to_path_buf();

        runtime.spawn(async move {
            let credential_provider = UiCredentialProvider {
                solo_campaign,
                request_tx: tx.clone(),
                credentials_response_rx: Mutex::new(credentials_rx),
            };

            let mut last_err = None;

            const FOUR_MINUTES_RETRIES: u64 = 48;
            'tries: for _ in 0..FOUR_MINUTES_RETRIES {
                let mismatched_server_info: Arc<std::sync::Mutex<Option<ServerInfo>>> =
                    Default::default();

                // Dropping the connection attempt also drops an outstanding
                // browser callback listener. Pings keep flowing during UI input.
                let on_stage = |stage: ClientInitStage| {
                    if let ClientInitStage::ServerVersionArrived(ref info) = stage {
                        *mismatched_server_info.lock().unwrap() = Some(info.clone());
                    }
                    let _ = init_stage_tx.send(stage);
                };
                let connect = Client::new(
                    connection_args.clone(),
                    Arc::clone(&runtime2),
                    locale.clone(),
                    &credential_provider,
                    &on_stage,
                    crate::ecs::sys::add_local_systems,
                    config_dir.clone(),
                    client_type,
                );
                let result = tokio::select! {
                    biased;
                    _ = cancel2.notified() => break 'tries,
                    result = connect => result,
                };
                match result {
                    Ok(client) => {
                        let _ = tx.send(InitOutMsg::Done(Ok(client)));
                        tokio::task::block_in_place(move || drop(runtime2));
                        return;
                    },
                    Err(ClientError::NetworkErr(NetworkError::ConnectFailed(
                        NetworkConnectError::Io(e),
                    ))) => {
                        warn!(?e, "Failed to connect to the server. Retrying...");
                    },
                    Err(e) => {
                        trace!(?e, "Aborting server connection attempt");
                        let mismatched_server_info = mismatched_server_info.lock().unwrap().take();
                        last_err = Some(Error::ClientError {
                            error: e,
                            mismatched_server_info,
                        });
                        break 'tries;
                    },
                }
                tokio::select! {
                    _ = cancel2.notified() => break 'tries,
                    _ = tokio::time::sleep(Duration::from_secs(5)) => (),
                }
            }

            // Parsing/host name resolution successful but no connection succeeded
            // If last_err is None this typically means there was no server up at the input
            // address and all the attempts timed out.
            let _ = tx.send(InitOutMsg::Done(Err(
                last_err.unwrap_or(Error::ServerNotFound)
            )));

            // Safe drop runtime
            tokio::task::block_in_place(move || drop(runtime2));
        });

        ClientInit {
            rx,
            stage_rx: init_stage_rx,
            credentials_tx,
            cancel,
        }
    }

    /// Poll if the thread is complete.
    /// Returns None if the thread is still running, otherwise returns the
    /// Result of client creation.
    pub fn poll(&self) -> Option<InitOutMsg> {
        match self.rx.try_recv() {
            Ok(msg) => Some(msg),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(InitOutMsg::Done(Err(Error::ClientCrashed))),
        }
    }

    /// Poll for connection stage updates from the client
    pub fn stage_update(&self) -> Option<ClientInitStage> { self.stage_rx.try_recv().ok() }

    pub fn provide_credentials(&self, credentials: Result<Credentials, ()>) {
        let _ = self.credentials_tx.try_send(credentials);
    }

    pub fn cancel(&mut self) { self.cancel.notify_one(); }
}

impl Drop for ClientInit {
    fn drop(&mut self) { self.cancel(); }
}
