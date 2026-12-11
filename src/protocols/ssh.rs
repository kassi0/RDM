use crate::model::{AuthMethod, ConnectionEntry};
use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use futures::SinkExt;
use russh::client;
use russh::keys::{decode_secret_key, load_secret_key, HashAlg, PrivateKeyWithHashAlg, PublicKeyOrCertificate};
use russh::ChannelMsg;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

#[derive(Debug, Clone)]
pub enum SshCommand {
    Input(Vec<u8>),
    Resize { cols: u16, rows: u16 },
    Disconnect,
}

#[derive(Debug, Clone)]
pub enum SshEvent {
    Connected {
        cmd_tx: mpsc::UnboundedSender<SshCommand>,
        server_fingerprint: String,
    },
    Output(Vec<u8>),
    Closed(String),
    Error(String),
}

pub struct SshClientHandler {
    pub fingerprint: Arc<tokio::sync::Mutex<String>>,
}

impl client::Handler for SshClientHandler {
    type Error = russh::Error;

    async fn check_server_key(
        &mut self,
        server_public_key: &PublicKeyOrCertificate,
    ) -> std::result::Result<bool, Self::Error> {
        let fp = match server_public_key {
            PublicKeyOrCertificate::PublicKey { key, .. } => {
                key.fingerprint(HashAlg::Sha256).to_string()
            }
            PublicKeyOrCertificate::Certificate(cert) => {
                cert.public_key().fingerprint(HashAlg::Sha256).to_string()
            }
        };
        let mut guard = self.fingerprint.lock().await;
        *guard = fp;
        Ok(true)
    }
}

pub async fn connect_and_authenticate(
    conn: &ConnectionEntry,
) -> Result<(client::Handle<SshClientHandler>, String)> {
    if conn.host.trim().is_empty() {
        return Err(anyhow!("Host SSH não informado."));
    }
    let username = if conn.username.trim().is_empty() {
        return Err(anyhow!("Usuário SSH não informado."));
    } else {
        conn.username.trim().to_string()
    };

    let keepalive = if conn.ssh.keepalive_secs > 0 {
        Some(Duration::from_secs(conn.ssh.keepalive_secs))
    } else {
        None
    };

    let config = Arc::new(client::Config {
        keepalive_interval: keepalive,
        keepalive_max: 3,
        ..Default::default()
    });

    let fp_store = Arc::new(tokio::sync::Mutex::new(String::new()));
    let handler = SshClientHandler {
        fingerprint: fp_store.clone(),
    };

    let addr = format!("{}:{}", conn.host.trim(), conn.port);
    let mut session = tokio::time::timeout(
        Duration::from_secs(20),
        client::connect(config, addr.as_str(), handler),
    )
    .await
    .map_err(|_| anyhow!("Timeout ao conectar em {addr}"))?
    .with_context(|| format!("Falha ao conectar via SSH em {addr}"))?;

    let passphrase = if conn.key_passphrase.is_empty() {
        None
    } else {
        Some(conn.key_passphrase.as_str())
    };

    let auth_res = match conn.auth_method {
        AuthMethod::Password => {
            session
                .authenticate_password(&username, &conn.password)
                .await?
        }
        AuthMethod::PrivateKeyFile => {
            if conn.private_key_path.trim().is_empty() {
                return Err(anyhow!("Caminho da chave privada não informado."));
            }
            let key_pair = load_secret_key(conn.private_key_path.trim(), passphrase)
                .context("Falha ao carregar chave privada SSH")?;
            let hash_alg = session.best_supported_rsa_hash().await?.flatten();
            session
                .authenticate_publickey(
                    &username,
                    PrivateKeyWithHashAlg::new(Arc::new(key_pair), hash_alg),
                )
                .await?
        }
        AuthMethod::PrivateKeyInline => {
            if conn.private_key_pem.trim().is_empty() {
                return Err(anyhow!("Conteúdo da chave privada não informado."));
            }
            let key_pair = decode_secret_key(conn.private_key_pem.trim(), passphrase)
                .context("Falha ao decodificar chave privada PEM/OpenSSH")?;
            let hash_alg = session.best_supported_rsa_hash().await?.flatten();
            session
                .authenticate_publickey(
                    &username,
                    PrivateKeyWithHashAlg::new(Arc::new(key_pair), hash_alg),
                )
                .await?
        }
        AuthMethod::None => session.authenticate_none(&username).await?,
    };

    if !auth_res.success() {
        return Err(anyhow!(
            "Autenticação SSH falhou para {username}@{addr}. Verifique usuário, senha ou chave."
        ));
    }

    let fp = fp_store.lock().await.clone();
    Ok((session, fp))
}

pub fn spawn_ssh_stream(
    conn: ConnectionEntry,
    cols: u16,
    rows: u16,
) -> impl futures::Stream<Item = SshEvent> {
    iced::stream::channel(128, move |mut output: futures::channel::mpsc::Sender<SshEvent>| async move {
        let (session, fp) = match connect_and_authenticate(&conn).await {
            Ok(res) => res,
            Err(e) => {
                let _ = output.send(SshEvent::Error(e.to_string())).await;
                return;
            }
        };

        let mut channel = match session.channel_open_session().await {
            Ok(ch) => ch,
            Err(e) => {
                let _ = output
                    .send(SshEvent::Error(format!("Falha ao abrir canal SSH: {e}")))
                    .await;
                return;
            }
        };

        if let Err(e) = channel
            .request_pty(
                true,
                "xterm-256color",
                cols.max(20) as u32,
                rows.max(5) as u32,
                0,
                0,
                &[],
            )
            .await
        {
            let _ = output
                .send(SshEvent::Error(format!("Falha ao solicitar PTY: {e}")))
                .await;
            return;
        }

        if let Err(e) = channel.request_shell(true).await {
            let _ = output
                .send(SshEvent::Error(format!("Falha ao iniciar shell: {e}")))
                .await;
            return;
        }

        if !conn.ssh.initial_command.trim().is_empty() {
            let init_cmd = format!("{}\n", conn.ssh.initial_command.trim());
            let _ = channel.data(init_cmd.as_bytes()).await;
        }

        let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel::<SshCommand>();
        if output
            .send(SshEvent::Connected {
                cmd_tx,
                server_fingerprint: fp,
            })
            .await
            .is_err()
        {
            return;
        }

        let mut close_reason = "Sessão encerrada.".to_string();

        loop {
            tokio::select! {
                Some(cmd) = cmd_rx.recv() => {
                    match cmd {
                        SshCommand::Input(bytes) => {
                            if !bytes.is_empty() {
                                if let Err(e) = channel.data(bytes.as_slice()).await {
                                    close_reason = format!("Erro ao enviar dados: {e}");
                                    break;
                                }
                            }
                        }
                        SshCommand::Resize { cols, rows } => {
                            let _ = channel
                                .window_change(cols.max(20) as u32, rows.max(5) as u32, 0, 0)
                                .await;
                        }
                        SshCommand::Disconnect => {
                            let _ = channel.eof().await;
                            let _ = session
                                .disconnect(russh::Disconnect::ByApplication, "User disconnected", "pt")
                                .await;
                            close_reason = "Desconectado pelo usuário.".to_string();
                            break;
                        }
                    }
                }
                msg = channel.wait() => {
                    match msg {
                        Some(ChannelMsg::Data { data }) => {
                            if output.send(SshEvent::Output(data.to_vec())).await.is_err() {
                                break;
                            }
                        }
                        Some(ChannelMsg::ExtendedData { data, .. }) => {
                            if output.send(SshEvent::Output(data.to_vec())).await.is_err() {
                                break;
                            }
                        }
                        Some(ChannelMsg::ExitStatus { exit_status }) => {
                            close_reason = format!("Shell finalizado (código {exit_status}).");
                        }
                        Some(ChannelMsg::Eof) | Some(ChannelMsg::Close) | None => {
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }

        let _ = output.send(SshEvent::Closed(close_reason)).await;
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Osc52Action {
    SetClipboard(String),
    QueryClipboard,
}

#[derive(Debug, Default)]
pub struct Osc52Scanner {
    state: OscScanState,
    buf: Vec<u8>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum OscScanState {
    #[default]
    Normal,
    Esc,
    Osc,
    Osc5,
    Osc52,
    Osc52Selection,
    Osc52Payload,
    Osc52PayloadEsc,
}

const MAX_OSC52_PAYLOAD: usize = 1024 * 1024;

impl Osc52Scanner {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Osc52Action> {
        let mut actions = Vec::new();
        for &b in bytes {
            match self.state {
                OscScanState::Normal => {
                    if b == 0x1b {
                        self.state = OscScanState::Esc;
                    }
                }
                OscScanState::Esc => {
                    if b == b']' {
                        self.state = OscScanState::Osc;
                    } else if b != 0x1b {
                        self.state = OscScanState::Normal;
                    }
                }
                OscScanState::Osc => {
                    if b == b'5' {
                        self.state = OscScanState::Osc5;
                    } else if b == 0x1b {
                        self.state = OscScanState::Esc;
                    } else {
                        self.state = OscScanState::Normal;
                    }
                }
                OscScanState::Osc5 => {
                    if b == b'2' {
                        self.state = OscScanState::Osc52;
                    } else if b == 0x1b {
                        self.state = OscScanState::Esc;
                    } else {
                        self.state = OscScanState::Normal;
                    }
                }
                OscScanState::Osc52 => {
                    if b == b';' {
                        self.state = OscScanState::Osc52Selection;
                    } else if b == 0x1b {
                        self.state = OscScanState::Esc;
                    } else {
                        self.state = OscScanState::Normal;
                    }
                }
                OscScanState::Osc52Selection => {
                    if b == b';' {
                        self.buf.clear();
                        self.state = OscScanState::Osc52Payload;
                    } else if b == 0x07 {
                        self.state = OscScanState::Normal;
                    } else if b == 0x1b {
                        self.state = OscScanState::Esc;
                    }
                }
                OscScanState::Osc52Payload => {
                    if b == 0x07 {
                        if let Some(act) = self.finish_payload() {
                            actions.push(act);
                        }
                        self.state = OscScanState::Normal;
                    } else if b == 0x1b {
                        self.state = OscScanState::Osc52PayloadEsc;
                    } else if self.buf.len() < MAX_OSC52_PAYLOAD {
                        self.buf.push(b);
                    } else {
                        self.buf.clear();
                        self.state = OscScanState::Normal;
                    }
                }
                OscScanState::Osc52PayloadEsc => {
                    if b == b'\\' {
                        if let Some(act) = self.finish_payload() {
                            actions.push(act);
                        }
                        self.state = OscScanState::Normal;
                    } else {
                        self.buf.clear();
                        self.state = if b == b']' {
                            OscScanState::Osc
                        } else {
                            OscScanState::Normal
                        };
                    }
                }
            }
        }
        actions
    }

    fn finish_payload(&mut self) -> Option<Osc52Action> {
        let raw = std::mem::take(&mut self.buf);
        let text = String::from_utf8_lossy(&raw);
        let trimmed = text.trim();
        if trimmed == "?" {
            return Some(Osc52Action::QueryClipboard);
        }
        if trimmed.is_empty() {
            return None;
        }
        let compact: String = trimmed.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        let decoded = B64.decode(compact.as_bytes()).ok()?;
        let utf8 = String::from_utf8(decoded).ok()?;
        Some(Osc52Action::SetClipboard(utf8))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn osc52_parses_bel_st_chunked_and_query() {
        let mut scanner = Osc52Scanner::new();

        // "ola mundo" in base64 = b2xhIG11bmRv
        let a1 = scanner.feed(b"prefix \x1b]52;c;b2xhIG11bmRv\x07 suffix");
        assert_eq!(a1, vec![Osc52Action::SetClipboard("ola mundo".into())]);

        // Split across chunks with ST terminator (\x1b\\)
        assert!(scanner.feed(b"\x1b]52;;b2xh").is_empty());
        let a2 = scanner.feed(b"IG11bmRv\x1b\\");
        assert_eq!(a2, vec![Osc52Action::SetClipboard("ola mundo".into())]);

        // Query clipboard
        let a3 = scanner.feed(b"\x1b]52;c;?\x07");
        assert_eq!(a3, vec![Osc52Action::QueryClipboard]);
    }
}
