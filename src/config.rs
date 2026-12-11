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
}

pub fn write_private_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }

    let tmp_path = path.with_extension("tmp");
    fs::write(&tmp_path, bytes)
        .with_context(|| format!("Falha ao gravar arquivo temporário {}", tmp_path.display()))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        fs::set_permissions(&tmp_path, perms)?;
    }

    fs::rename(&tmp_path, path)
        .with_context(|| format!("Falha ao mover {} para {}", tmp_path.display(), path.display()))?;
    Ok(())
}
