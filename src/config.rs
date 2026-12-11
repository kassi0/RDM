use crate::model::{CloseBehavior, SyncedPreferences};
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GoogleTokens {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_at: DateTime<Utc>,
    pub email: String,
    pub display_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppConfig {
    pub google_client_id: String,
    pub google_client_secret: String,
    pub google_tokens: Option<GoogleTokens>,
    pub auto_sync: bool,
    pub dark_mode: bool,
    pub systray_enabled: bool,
    pub close_behavior: CloseBehavior,
    pub prefs_updated_at: Option<DateTime<Utc>>,
    pub custom_rdp_binary: String,
    pub custom_vnc_binary: String,
    pub last_sync_at: Option<DateTime<Utc>>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            google_client_id: String::new(),
            google_client_secret: String::new(),
            google_tokens: None,
            auto_sync: true,
            dark_mode: true,
            systray_enabled: true,
            close_behavior: CloseBehavior::AskEveryTime,
            prefs_updated_at: None,
            custom_rdp_binary: String::new(),
            custom_vnc_binary: String::new(),
            last_sync_at: None,
        }
    }
}

impl AppConfig {
    pub fn project_dirs() -> Result<ProjectDirs> {
        ProjectDirs::from("com", "rustrdm", "RustRDM")
            .context("Não foi possível determinar o diretório de configurações do sistema")
    }

    pub fn config_path() -> Result<PathBuf> {
        let dirs = Self::project_dirs()?;
        Ok(dirs.config_dir().join("config.json"))
    }

    pub fn vault_cache_path() -> Result<PathBuf> {
        let dirs = Self::project_dirs()?;
        Ok(dirs.data_local_dir().join("vault.enc"))
    }

    pub fn local_vault_path() -> Result<PathBuf> {
        let dirs = Self::project_dirs()?;
        Ok(dirs.data_local_dir().join("local_vault.enc"))
    }

    pub fn drive_vault_cache_path() -> Result<PathBuf> {
        let dirs = Self::project_dirs()?;
        Ok(dirs.data_local_dir().join("drive_vault.enc"))
    }

    pub fn load() -> Result<Self> {
        let path = Self::config_path()?;
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(&path)
            .with_context(|| format!("Falha ao ler configuração em {}", path.display()))?;
        let cfg: Self = serde_json::from_str(&raw)
            .with_context(|| format!("JSON inválido em {}", path.display()))?;
        Ok(cfg)
    }

    pub fn save(&self) -> Result<()> {
        let path = Self::config_path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)?;
        write_private_atomic(&path, json.as_bytes())
    }

    pub fn effective_client_id(&self) -> String {
        let trimmed = self.google_client_id.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
        std::env::var("RUSTRDM_GOOGLE_CLIENT_ID")
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    pub fn effective_client_secret(&self) -> String {
        let trimmed = self.google_client_secret.trim();
        if !trimmed.is_empty() {
            return trimmed.to_string();
        }
        std::env::var("RUSTRDM_GOOGLE_CLIENT_SECRET")
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    pub fn to_synced_preferences(&self, updated_at: DateTime<Utc>) -> SyncedPreferences {
        SyncedPreferences {
            systray_enabled: self.systray_enabled,
            close_behavior: self.close_behavior,
            dark_mode: self.dark_mode,
            auto_sync: self.auto_sync,
            updated_at,
        }
    }

    pub fn apply_synced_preferences(&mut self, prefs: &SyncedPreferences) {
        self.systray_enabled = prefs.systray_enabled;
        self.close_behavior = prefs.close_behavior;
        self.dark_mode = prefs.dark_mode;
        self.auto_sync = prefs.auto_sync;
        self.prefs_updated_at = Some(prefs.updated_at);
    }
}

pub fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let file_name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let tmp_path = path.with_file_name(format!(".{file_name}.{}.tmp", uuid::Uuid::new_v4()));

    if let Err(err) = fs::write(&tmp_path, bytes) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err).with_context(|| {
            format!("Falha ao gravar arquivo temporário {}", tmp_path.display())
        });
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        if let Err(err) = fs::set_permissions(&tmp_path, perms) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err).with_context(|| {
                format!("Falha ao definir permissões em {}", tmp_path.display())
            });
        }
    }

    if let Err(err) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err).with_context(|| {
            format!(
                "Falha ao mover {} para {}",
                tmp_path.display(),
                path.display()
            )
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn concurrent_write_private_atomic_is_race_free() {
        let dir = std::env::temp_dir().join(format!("rustrdm_atomic_test_{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("drive_vault.enc");

        let mut handles = Vec::new();
        for t in 0..8 {
            let path = target.clone();
            handles.push(std::thread::spawn(move || {
                for i in 0..10 {
                    let payload = format!("thread-{t}-iter-{i}");
                    write_private_atomic(&path, payload.as_bytes()).unwrap();
                }
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        let content = fs::read_to_string(&target).unwrap();
        assert!(content.starts_with("thread-"));
        let _ = fs::remove_dir_all(&dir);
    }
}
