pub mod google_auth;
pub mod google_drive;

use crate::config::{AppConfig, GoogleTokens};
use crate::crypto::{
    decrypt_vault_and_key, decrypt_vault_with_key, encrypt_vault_with_key, DerivedVaultKey,
    VaultEnvelope,
};
use crate::model::Vault;
use anyhow::{anyhow, Result};
use reqwest::Client;
use std::sync::OnceLock;
use std::time::Duration;

static HTTP_CLIENT: OnceLock<Client> = OnceLock::new();

pub fn shared_http_client() -> &'static Client {
    HTTP_CLIENT.get_or_init(|| {
        Client::builder()
            .pool_max_idle_per_host(4)
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(30))
            .build()
            .unwrap_or_else(|_| Client::new())
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncComparison {
    InSync,
    LocalOnly,
    RemoteOnly,
    LocalNewer,
    RemoteNewer,
    Conflict,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncStrategy {
    Auto,
    ForcePush,
    ForcePull,
}

#[derive(Debug, Clone)]
pub struct SyncOutcome {
    pub updated_tokens: GoogleTokens,
    pub vault: Vault,
    pub envelope: VaultEnvelope,
    pub derived_key: DerivedVaultKey,
    pub message: String,
}

pub fn compare_envelopes(
    local: Option<&VaultEnvelope>,
    remote: Option<&VaultEnvelope>,
) -> SyncComparison {
    match (local, remote) {
        (None, None) => SyncComparison::InSync,
        (Some(_), None) => SyncComparison::LocalOnly,
        (None, Some(_)) => SyncComparison::RemoteOnly,
        (Some(loc), Some(rem)) => {
            if loc.vault_id != rem.vault_id {
                if rem.updated_at > loc.updated_at {
                    return SyncComparison::RemoteNewer;
                }
                return SyncComparison::Conflict;
            }
            if loc.revision == rem.revision && loc.updated_at == rem.updated_at {
                SyncComparison::InSync
            } else if loc.revision > rem.revision
                || (loc.revision == rem.revision && loc.updated_at > rem.updated_at)
            {
                SyncComparison::LocalNewer
            } else {
                SyncComparison::RemoteNewer
            }
        }
    }
}

pub async fn pull_remote_envelope(
    config: &AppConfig,
) -> Result<(Option<VaultEnvelope>, GoogleTokens)> {
    let tokens = config
        .google_tokens
        .as_ref()
        .ok_or_else(|| anyhow!("Nenhuma conta Gmail conectada."))?;

    let valid_tokens = google_auth::ensure_valid_token(
        &config.effective_client_id(),
        &config.effective_client_secret(),
        tokens,
    )
    .await?;

    let http = shared_http_client();
    let meta = google_drive::find_vault_file(http, &valid_tokens.access_token).await?;
    if let Some(file_meta) = meta {
        let env =
            google_drive::download_vault(http, &valid_tokens.access_token, &file_meta.id).await?;
        Ok((Some(env), valid_tokens))
    } else {
        Ok((None, valid_tokens))
    }
}

pub async fn sync_vault(
    config: &AppConfig,
    drive_vault: &Vault,
    drive_key: &DerivedVaultKey,
    master_password: &str,
    strategy: SyncStrategy,
) -> Result<SyncOutcome> {
    let tokens = config
        .google_tokens
        .as_ref()
        .ok_or_else(|| anyhow!("Conecte uma conta Gmail antes de sincronizar."))?;

    let valid_tokens = google_auth::ensure_valid_token(
        &config.effective_client_id(),
        &config.effective_client_secret(),
        tokens,
    )
    .await?;

    let http = shared_http_client();
    let cache_path = AppConfig::drive_vault_cache_path()?;
    let local_env = encrypt_vault_with_key(drive_vault, drive_key)?;
    local_env.save_to_path(&cache_path)?;

    let remote_meta = google_drive::find_vault_file(http, &valid_tokens.access_token).await?;
    let remote_env = match &remote_meta {
        Some(meta) => {
            Some(google_drive::download_vault(http, &valid_tokens.access_token, &meta.id).await?)
        }
        None => None,
    };

    let remote_id = remote_meta.as_ref().map(|m| m.id.as_str());

    let decrypt_remote = |rem: &VaultEnvelope| -> Result<(Vault, DerivedVaultKey)> {
        if let Ok(v) = decrypt_vault_with_key(rem, drive_key) {
            return Ok((v, drive_key.clone()));
        }
        if !master_password.is_empty() {
            return decrypt_vault_and_key(rem, master_password);
        }
        Err(anyhow!("Senha mestra necessária para descriptografar o cofre do Drive."))
    };

    match strategy {
        SyncStrategy::ForcePush => {
            push_drive_vault(
                http,
                &valid_tokens,
                remote_id,
                drive_vault,
                &local_env,
                drive_key,
                &cache_path,
            )
            .await
        }
        SyncStrategy::ForcePull => {
            let rem = remote_env
                .ok_or_else(|| anyhow!("Nenhum cofre encontrado no Google Drive para baixar."))?;
            let (pulled, pulled_key) = decrypt_remote(&rem)?;
            rem.save_to_path(&cache_path)?;
            Ok(SyncOutcome {
                updated_tokens: valid_tokens.clone(),
                vault: pulled.clone(),
                envelope: rem,
                derived_key: pulled_key,
                message: format!(
                    "Cofre restaurado do Google Drive ({}, rev. {})",
                    valid_tokens.email, pulled.revision
                ),
            })
        }
        SyncStrategy::Auto => match compare_envelopes(Some(&local_env), remote_env.as_ref()) {
            SyncComparison::InSync => Ok(SyncOutcome {
                updated_tokens: valid_tokens.clone(),
                vault: drive_vault.clone(),
                envelope: local_env,
                derived_key: drive_key.clone(),
                message: format!(
                    "Google Drive sincronizado com {} (rev. {})",
                    valid_tokens.email, drive_vault.revision
                ),
            }),
            SyncComparison::LocalOnly | SyncComparison::LocalNewer => {
                push_drive_vault(
                    http,
                    &valid_tokens,
                    remote_id,
                    drive_vault,
                    &local_env,
                    drive_key,
                    &cache_path,
                )
                .await
            }
            SyncComparison::RemoteNewer | SyncComparison::RemoteOnly => {
                let rem = remote_env.expect("remote exists");
                let (pulled, pulled_key) = decrypt_remote(&rem)?;
                rem.save_to_path(&cache_path)?;
                Ok(SyncOutcome {
                    updated_tokens: valid_tokens.clone(),
                    vault: pulled.clone(),
                    envelope: rem,
                    derived_key: pulled_key,
                    message: format!(
                        "Google Drive atualizado ({}, rev. {})",
                        valid_tokens.email, pulled.revision
                    ),
                })
            }
            SyncComparison::Conflict => Err(anyhow!(
                "Conflito detectado: o cache do Drive e o remoto possuem IDs diferentes. Use 'Enviar para Drive' ou 'Baixar do Drive' nas Configurações."
            )),
        },
    }
}

async fn push_drive_vault(
    http: &Client,
    valid_tokens: &GoogleTokens,
    remote_id: Option<&str>,
    vault_to_push: &Vault,
    env_to_push: &VaultEnvelope,
    drive_key: &DerivedVaultKey,
    cache_path: &std::path::Path,
) -> Result<SyncOutcome> {
    google_drive::upload_vault(http, &valid_tokens.access_token, remote_id, env_to_push).await?;
    env_to_push.save_to_path(cache_path)?;
    Ok(SyncOutcome {
        updated_tokens: valid_tokens.clone(),
        vault: vault_to_push.clone(),
        envelope: env_to_push.clone(),
        derived_key: drive_key.clone(),
        message: format!(
            "Cofre enviado para o Google Drive ({}, rev. {})",
            valid_tokens.email, vault_to_push.revision
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::encrypt_vault;
    use crate::model::{ConnectionEntry, Protocol};

    #[test]
    fn compare_local_and_remote_revisions() {
        let mut v1 = Vault::new();
        let e1 = encrypt_vault(&v1, "pass1234").unwrap();

        assert_eq!(compare_envelopes(Some(&e1), None), SyncComparison::LocalOnly);
        assert_eq!(
            compare_envelopes(None, Some(&e1)),
            SyncComparison::RemoteOnly
        );
        assert_eq!(
            compare_envelopes(Some(&e1), Some(&e1)),
            SyncComparison::InSync
        );

        v1.upsert_connection(ConnectionEntry::new(Protocol::Ssh, "Srv", "1.2.3.4"));
        let e2 = encrypt_vault(&v1, "pass1234").unwrap();
        assert_eq!(
            compare_envelopes(Some(&e2), Some(&e1)),
            SyncComparison::LocalNewer
        );
        assert_eq!(
            compare_envelopes(Some(&e1), Some(&e2)),
            SyncComparison::RemoteNewer
        );
    }
}
