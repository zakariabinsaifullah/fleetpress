//! The SSH client: connect, check the server's identity, log in, run commands.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use russh::client::{self, Handle};
use russh::keys::{HashAlg, PrivateKey, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::{ChannelMsg, Disconnect};
use serde::Serialize;
use tokio::time::{Instant, timeout, timeout_at};

use super::errors;
use crate::error::{AppError, AppResult};

const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const KEEPALIVE_INTERVAL: Duration = Duration::from_secs(30);
const KEEPALIVE_MAX: usize = 3;
/// Output beyond this is dropped, so a runaway command cannot exhaust memory.
const MAX_OUTPUT_BYTES: usize = 16 * 1024 * 1024;
/// The stream number SSH uses for standard error.
const STDERR: u32 = 1;

/// Where to connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SshTarget {
    pub host: String,
    pub port: u16,
    pub user: String,
}

/// How to log in.
pub enum SshAuth {
    Key(Arc<PrivateKey>),
    /// Used once to install the key. Kept in memory only and never stored or logged.
    Password(String),
}

/// The identity a server showed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerKey {
    /// For example `ssh-ed25519`.
    pub key_type: String,
    /// For example `SHA256:nThbg6kXUpJWGl7E1IGOCspRomTxdCARLviKw6E5SY8`.
    pub fingerprint: String,
}

/// What a finished command produced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecOutput {
    pub stdout: String,
    pub stderr: String,
    pub exit: u32,
}

impl ExecOutput {
    pub fn succeeded(&self) -> bool {
        self.exit == 0
    }

    /// The output, or a friendly error if the command failed.
    pub fn into_success(self) -> AppResult<Self> {
        if self.succeeded() {
            Ok(self)
        } else {
            Err(errors::command_failed(
                self.exit,
                &self.stdout,
                &self.stderr,
            ))
        }
    }
}

/// Decides whether to continue with a server, based on the key it shows.
struct Handler {
    /// The fingerprint we trust for this server. `None` means: never continue
    /// (used to look at a server's key without logging in).
    trusted_fingerprint: Option<String>,
    /// The key the server showed, kept so a refusal can be explained.
    seen: Arc<Mutex<Option<ServerKey>>>,
}

impl client::Handler for Handler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_key: &PublicKeyOrCertificate,
    ) -> Result<bool, Self::Error> {
        // Host certificates are not supported: they are refused like an unknown key.
        let PublicKeyOrCertificate::PublicKey { key, .. } = server_key else {
            return Ok(false);
        };
        let shown = ServerKey {
            key_type: key.algorithm().as_str().to_owned(),
            fingerprint: key.fingerprint(HashAlg::Sha256).to_string(),
        };
        let trusted = self.trusted_fingerprint.as_deref() == Some(shown.fingerprint.as_str());
        if let Ok(mut seen) = self.seen.lock() {
            *seen = Some(shown);
        }
        Ok(trusted)
    }
}

fn config() -> Arc<client::Config> {
    Arc::new(client::Config {
        keepalive_interval: Some(KEEPALIVE_INTERVAL),
        keepalive_max: KEEPALIVE_MAX,
        ..Default::default()
    })
}

fn take_seen(seen: &Mutex<Option<ServerKey>>) -> Option<ServerKey> {
    seen.lock().ok().and_then(|mut guard| guard.take())
}

/// Asks a server for its identity without logging in.
pub async fn scan_server_key(host: &str, port: u16) -> AppResult<ServerKey> {
    let seen = Arc::new(Mutex::new(None));
    let handler = Handler {
        trusted_fingerprint: None,
        seen: Arc::clone(&seen),
    };
    let outcome = timeout(
        CONNECT_TIMEOUT,
        client::connect(config(), (host, port), handler),
    )
    .await;
    // The handler always refuses, so the connection attempt ends in an error once the key is seen.
    match (take_seen(&seen), outcome) {
        (Some(key), _) => Ok(key),
        (None, Err(_)) => Err(errors::timeout()),
        (None, Ok(Err(error))) => Err(errors::connect_failed(&error)),
        (None, Ok(Ok(_))) => Err(AppError::Internal(
            "the server did not show a host key".into(),
        )),
    }
}

/// An open, logged-in SSH connection.
pub struct SshSession {
    handle: Handle<Handler>,
}

impl std::fmt::Debug for SshSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SshSession")
            .field("closed", &self.is_closed())
            .finish()
    }
}

impl SshSession {
    /// Connects and logs in.
    ///
    /// `trusted_fingerprint` is the fingerprint stored when the user chose to trust this
    /// server. With `None` the connection is refused as `host_key_unknown`; with a
    /// fingerprint that no longer matches it is refused as `host_key_changed`.
    pub async fn connect(
        target: &SshTarget,
        auth: &SshAuth,
        trusted_fingerprint: Option<&str>,
    ) -> AppResult<Self> {
        let seen = Arc::new(Mutex::new(None));
        let handler = Handler {
            trusted_fingerprint: trusted_fingerprint.map(str::to_owned),
            seen: Arc::clone(&seen),
        };
        let address = (target.host.as_str(), target.port);

        let mut handle =
            match timeout(CONNECT_TIMEOUT, client::connect(config(), address, handler)).await {
                Err(_) => return Err(errors::timeout()),
                Ok(Err(russh::Error::UnknownKey)) => {
                    return Err(match (trusted_fingerprint, take_seen(&seen)) {
                        (Some(trusted), Some(shown)) => {
                            errors::host_key_changed(trusted, &shown.fingerprint)
                        }
                        _ => errors::host_key_unknown(),
                    });
                }
                Ok(Err(error)) => return Err(errors::connect_failed(&error)),
                Ok(Ok(handle)) => handle,
            };

        // A server that accepts the connection but never answers the login must not hold
        // up the app (or the site's connection slot) for ever.
        let login = async {
            Ok::<bool, AppError>(match auth {
                SshAuth::Key(key) => {
                    let hash = handle
                        .best_supported_rsa_hash()
                        .await
                        .map_err(|error| errors::connect_failed(&error))?
                        .flatten();
                    handle
                        .authenticate_publickey(
                            &target.user,
                            PrivateKeyWithHashAlg::new(Arc::clone(key), hash),
                        )
                        .await
                        .map_err(|error| errors::connect_failed(&error))?
                        .success()
                }
                SshAuth::Password(password) => {
                    password_login(&mut handle, &target.user, password).await?
                }
            })
        };
        let logged_in = match timeout(CONNECT_TIMEOUT, login).await {
            Err(_) => {
                let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
                return Err(errors::timeout());
            }
            Ok(outcome) => outcome?,
        };
        if !logged_in {
            let _ = handle.disconnect(Disconnect::ByApplication, "", "en").await;
            return Err(match auth {
                SshAuth::Key(_) => errors::auth_failed(None),
                SshAuth::Password(_) => errors::password_rejected(),
            });
        }
        Ok(Self { handle })
    }

    pub fn is_closed(&self) -> bool {
        self.handle.is_closed()
    }

    /// Runs one command and waits for it to finish, up to `limit`.
    pub async fn exec(&self, command: &str, limit: Duration) -> AppResult<ExecOutput> {
        self.exec_with_input(command, None, limit).await
    }

    /// Like [`SshSession::exec`], and sends `input` to the command's standard input.
    pub async fn exec_with_input(
        &self,
        command: &str,
        input: Option<&[u8]>,
        limit: Duration,
    ) -> AppResult<ExecOutput> {
        let deadline = Instant::now() + limit;
        let lost = |error: russh::Error| errors::connect_failed(&error);

        let mut channel = timeout_at(deadline, self.handle.channel_open_session())
            .await
            .map_err(|_| errors::remote_timeout(command))?
            .map_err(lost)?;
        channel.exec(true, command).await.map_err(lost)?;
        if let Some(input) = input {
            channel.data(input).await.map_err(lost)?;
        }
        if input.is_some() {
            channel.eof().await.map_err(lost)?;
        }

        let (mut stdout, mut stderr, mut exit) = (Vec::new(), Vec::new(), None);
        loop {
            let message = match timeout_at(deadline, channel.wait()).await {
                Ok(Some(message)) => message,
                Ok(None) => break,
                Err(_) => {
                    // Stop waiting. The command itself may still be running on the server.
                    let _ = channel.close().await;
                    return Err(errors::remote_timeout(command));
                }
            };
            match message {
                ChannelMsg::Data { data } => append_capped(&mut stdout, &data),
                ChannelMsg::ExtendedData { data, ext: STDERR } => append_capped(&mut stderr, &data),
                ChannelMsg::ExitStatus { exit_status } => exit = Some(exit_status),
                // Killed by a signal: report it like a shell would (128 + signal).
                ChannelMsg::ExitSignal { .. } => exit = exit.or(Some(137)),
                _ => {}
            }
        }

        let Some(exit) = exit else {
            return Err(errors::disconnected(
                "the connection closed before the command finished".into(),
            ));
        };
        Ok(ExecOutput {
            stdout: String::from_utf8_lossy(&stdout).into_owned(),
            stderr: String::from_utf8_lossy(&stderr).into_owned(),
            exit,
        })
    }

    pub async fn close(&self) {
        let _ = self
            .handle
            .disconnect(Disconnect::ByApplication, "", "en")
            .await;
    }
}

fn append_capped(buffer: &mut Vec<u8>, data: &[u8]) {
    let room = MAX_OUTPUT_BYTES.saturating_sub(buffer.len());
    buffer.extend_from_slice(&data[..data.len().min(room)]);
}

/// Logs in with a password, also trying the "keyboard-interactive" method that some
/// hosts use for passwords.
async fn password_login(
    handle: &mut Handle<Handler>,
    user: &str,
    password: &str,
) -> AppResult<bool> {
    use russh::client::KeyboardInteractiveAuthResponse as Reply;
    let lost = |error: russh::Error| errors::connect_failed(&error);

    if handle
        .authenticate_password(user, password)
        .await
        .map_err(lost)?
        .success()
    {
        return Ok(true);
    }
    // Answer every prompt with the password, for at most a few rounds.
    let Ok(mut reply) = handle
        .authenticate_keyboard_interactive_start(user, None::<String>)
        .await
    else {
        return Ok(false);
    };
    for _ in 0..3 {
        match reply {
            Reply::Success => return Ok(true),
            Reply::Failure { .. } => return Ok(false),
            Reply::InfoRequest { prompts, .. } => {
                let answers = vec![password.to_owned(); prompts.len()];
                reply = match handle
                    .authenticate_keyboard_interactive_respond(answers)
                    .await
                {
                    Ok(reply) => reply,
                    Err(_) => return Ok(false),
                };
            }
        }
    }
    Ok(false)
}
