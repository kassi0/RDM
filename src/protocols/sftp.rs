use crate::model::ConnectionEntry;
use crate::protocols::ssh::connect_and_authenticate;
use anyhow::{anyhow, Context, Result};
use russh_sftp::client::SftpSession;
use russh_sftp::protocol::OpenFlags;
use std::path::PathBuf;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

#[derive(Debug, Clone)]
pub struct SftpEntry {
    pub name: String,
    pub full_path: String,
    pub is_dir: bool,
    pub size: u64,
    pub permissions: String,
}

enum SftpRequest {
    ListDir {
        path: String,
        reply: oneshot::Sender<Result<(String, Vec<SftpEntry>)>>,
    },
    CreateDir {
        path: String,
        reply: oneshot::Sender<Result<()>>,
    },
    DeleteEntry {
        path: String,
        is_dir: bool,
        reply: oneshot::Sender<Result<()>>,
    },
    DownloadFile {
        remote_path: String,
        local_path: PathBuf,
        reply: oneshot::Sender<Result<u64>>,
    },
    UploadFile {
        local_path: PathBuf,
        remote_path: String,
        reply: oneshot::Sender<Result<u64>>,
    },
    Disconnect,
}

#[derive(Debug, Clone)]
pub struct SftpHandle {
    tx: mpsc::UnboundedSender<SftpRequest>,
}

impl SftpHandle {
    pub async fn connect(conn: ConnectionEntry) -> Result<(Self, String, Vec<SftpEntry>)> {
        let (session, _fp) = connect_and_authenticate(&conn).await?;
        let channel = session
            .channel_open_session()
            .await
            .context("Falha ao abrir canal SSH para SFTP")?;
        channel
            .request_subsystem(true, "sftp")
            .await
            .context("Servidor recusou subsistema SFTP")?;

        let sftp = SftpSession::new(channel.into_stream())
            .await
            .context("Falha ao iniciar sessão SFTP")?;

        let initial_req = if conn.sftp.initial_path.trim().is_empty() {
            ".".to_string()
        } else {
            conn.sftp.initial_path.trim().to_string()
        };

        let (cwd, entries) = read_sorted_dir(&sftp, &initial_req).await?;

        let (tx, mut rx) = mpsc::unbounded_channel::<SftpRequest>();
        tokio::spawn(async move {
            let _keep_session_alive = session;
            while let Some(req) = rx.recv().await {
                match req {
                    SftpRequest::ListDir { path, reply } => {
                        let res = read_sorted_dir(&sftp, &path).await;
                        let _ = reply.send(res);
                    }
                    SftpRequest::CreateDir { path, reply } => {
                        let res = sftp
                            .create_dir(&path)
                            .await
                            .map_err(|e| anyhow!("Erro ao criar diretório {path}: {e}"));
                        let _ = reply.send(res);
                    }
                    SftpRequest::DeleteEntry {
                        path,
                        is_dir,
                        reply,
                    } => {
                        let res = if is_dir {
                            sftp.remove_dir(&path)
                                .await
                                .map_err(|e| anyhow!("Erro ao remover pasta {path}: {e}"))
                        } else {
                            sftp.remove_file(&path)
                                .await
                                .map_err(|e| anyhow!("Erro ao remover arquivo {path}: {e}"))
                        };
                        let _ = reply.send(res);
                    }
                    SftpRequest::DownloadFile {
                        remote_path,
                        local_path,
                        reply,
                    } => {
                        let res = download_impl(&sftp, &remote_path, &local_path).await;
                        let _ = reply.send(res);
                    }
                    SftpRequest::UploadFile {
                        local_path,
                        remote_path,
                        reply,
                    } => {
                        let res = upload_impl(&sftp, &local_path, &remote_path).await;
                        let _ = reply.send(res);
                    }
                    SftpRequest::Disconnect => {
                        let _ = sftp.close().await;
                        break;
                    }
                }
            }
        });

        Ok((Self { tx }, cwd, entries))
    }

    pub async fn list_dir(&self, path: String) -> Result<(String, Vec<SftpEntry>)> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(SftpRequest::ListDir { path, reply })
            .map_err(|_| anyhow!("Sessão SFTP encerrada"))?;
        rx.await.map_err(|_| anyhow!("Worker SFTP indisponível"))?
    }

    pub async fn create_dir(&self, path: String) -> Result<()> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(SftpRequest::CreateDir { path, reply })
            .map_err(|_| anyhow!("Sessão SFTP encerrada"))?;
        rx.await.map_err(|_| anyhow!("Worker SFTP indisponível"))?
    }

    pub async fn delete_entry(&self, path: String, is_dir: bool) -> Result<()> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(SftpRequest::DeleteEntry {
                path,
                is_dir,
                reply,
            })
            .map_err(|_| anyhow!("Sessão SFTP encerrada"))?;
        rx.await.map_err(|_| anyhow!("Worker SFTP indisponível"))?
    }

    pub async fn download_file(&self, remote_path: String, local_path: PathBuf) -> Result<u64> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(SftpRequest::DownloadFile {
                remote_path,
                local_path,
                reply,
            })
            .map_err(|_| anyhow!("Sessão SFTP encerrada"))?;
        rx.await.map_err(|_| anyhow!("Worker SFTP indisponível"))?
    }

    pub async fn upload_file(&self, local_path: PathBuf, remote_path: String) -> Result<u64> {
        let (reply, rx) = oneshot::channel();
        self.tx
            .send(SftpRequest::UploadFile {
                local_path,
                remote_path,
                reply,
            })
            .map_err(|_| anyhow!("Sessão SFTP encerrada"))?;
        rx.await.map_err(|_| anyhow!("Worker SFTP indisponível"))?
    }

    pub fn disconnect(&self) {
        let _ = self.tx.send(SftpRequest::Disconnect);
    }
}

async fn read_sorted_dir(sftp: &SftpSession, path: &str) -> Result<(String, Vec<SftpEntry>)> {
    let canonical = sftp
        .canonicalize(path)
        .await
        .with_context(|| format!("Diretório remoto inválido: {path}"))?;

    let dir = sftp
        .read_dir(&canonical)
        .await
        .with_context(|| format!("Falha ao listar {canonical}"))?;

    let mut entries = Vec::new();
    for item in dir {
        let name = item.file_name();
        if name == "." || name == ".." {
            continue;
        }
        let meta = item.metadata();
        let is_dir = meta.is_dir();
        let size = meta.size.unwrap_or(0);
        let perms = meta
            .permissions
            .map(|p| format!("{:o}", p & 0o777))
            .unwrap_or_else(|| "-".to_string());
        let full_path = join_remote_path(&canonical, &name);

        entries.push(SftpEntry {
            name,
            full_path,
            is_dir,
            size,
            permissions: perms,
        });
    }

    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });

    Ok((canonical, entries))
}

async fn download_impl(sftp: &SftpSession, remote_path: &str, local_path: &PathBuf) -> Result<u64> {
    let mut remote = sftp
        .open(remote_path)
        .await
        .with_context(|| format!("Falha ao abrir arquivo remoto {remote_path}"))?;
    let mut local = tokio::fs::File::create(local_path)
        .await
        .with_context(|| format!("Falha ao criar arquivo local {}", local_path.display()))?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = remote.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        local.write_all(&buf[..n]).await?;
        total += n as u64;
    }
    local.flush().await?;
    Ok(total)
}

async fn upload_impl(sftp: &SftpSession, local_path: &PathBuf, remote_path: &str) -> Result<u64> {
    let mut local = tokio::fs::File::open(local_path)
        .await
        .with_context(|| format!("Falha ao abrir arquivo local {}", local_path.display()))?;
    let mut remote = sftp
        .open_with_flags(
            remote_path,
            OpenFlags::CREATE | OpenFlags::TRUNCATE | OpenFlags::WRITE,
        )
        .await
        .with_context(|| format!("Falha ao criar arquivo remoto {remote_path}"))?;

    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = local.read(&mut buf).await?;
        if n == 0 {
            break;
        }
        remote.write_all(&buf[..n]).await?;
        total += n as u64;
    }
    remote.flush().await?;
    remote.shutdown().await?;
    Ok(total)
}

pub fn join_remote_path(base: &str, child: &str) -> String {
    if base == "/" {
        format!("/{child}")
    } else {
        format!("{}/{}", base.trim_end_matches('/'), child)
    }
}

pub fn parent_remote_path(path: &str) -> String {
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() || trimmed == "/" {
        return "/".to_string();
    }
    match trimmed.rsplit_once('/') {
        Some(("", _)) | None => "/".to_string(),
        Some((parent, _)) => parent.to_string(),
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut val = bytes as f64;
    let mut idx = 0;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    if idx == 0 {
        format!("{bytes} B")
    } else {
        format!("{val:.1} {}", UNITS[idx])
    }
}
