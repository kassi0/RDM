use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Protocol {
    Rdp,
    Ssh,
    Vnc,
    Sftp,
}

impl Protocol {
    pub const ALL: [Protocol; 4] = [
        Protocol::Rdp,
        Protocol::Ssh,
        Protocol::Sftp,
        Protocol::Vnc,
    ];

    pub fn default_port(self) -> u16 {
        match self {
            Protocol::Rdp => 3389,
            Protocol::Ssh => 22,
            Protocol::Vnc => 5900,
            Protocol::Sftp => 22,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Protocol::Rdp => "RDP (Remote Desktop)",
            Protocol::Ssh => "SSH (Terminal)",
            Protocol::Vnc => "VNC (Desktop Remoto)",
            Protocol::Sftp => "SFTP (Arquivos)",
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            Protocol::Rdp => "RDP",
            Protocol::Ssh => "SSH",
            Protocol::Vnc => "VNC",
            Protocol::Sftp => "SFTP",
        }
    }
}

impl std::fmt::Display for Protocol {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuthMethod {
    Password,
    PrivateKeyFile,
    PrivateKeyInline,
    None,
}

impl AuthMethod {
    pub const ALL: [AuthMethod; 4] = [
        AuthMethod::Password,
        AuthMethod::PrivateKeyFile,
        AuthMethod::PrivateKeyInline,
        AuthMethod::None,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AuthMethod::Password => "Senha",
            AuthMethod::PrivateKeyFile => "Arquivo de Chave Privada",
            AuthMethod::PrivateKeyInline => "Chave Privada (PEM/OpenSSH)",
            AuthMethod::None => "Sem Autenticação",
        }
    }
}

impl std::fmt::Display for AuthMethod {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct RdpOptions {
    pub domain: String,
    pub width: u32,
    pub height: u32,
    pub fullscreen: bool,
    pub ignore_cert: bool,
    pub clipboard: bool,
    pub dynamic_resolution: bool,
    pub extra_args: String,
}

impl Default for RdpOptions {
    fn default() -> Self {
        Self {
            domain: String::new(),
            width: 1920,
            height: 1080,
            fullscreen: false,
            ignore_cert: true,
            clipboard: true,
            dynamic_resolution: true,
            extra_args: String::new(),
        }
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SshOptions {
    pub term_cols: u16,
    pub term_rows: u16,
    pub keepalive_secs: u64,
    pub initial_command: String,
    #[serde(default = "default_true")]
    pub clipboard: bool,
}

impl Default for SshOptions {
    fn default() -> Self {
        Self {
            term_cols: 100,
            term_rows: 30,
            keepalive_secs: 30,
            initial_command: String::new(),
            clipboard: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VncOptions {
    pub view_only: bool,
    pub shared: bool,
    #[serde(default = "default_true")]
    pub clipboard: bool,
    pub extra_args: String,
}

impl Default for VncOptions {
    fn default() -> Self {
        Self {
            view_only: false,
            shared: false,
            clipboard: true,
            extra_args: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SftpOptions {
    pub initial_path: String,
}

impl Default for SftpOptions {
    fn default() -> Self {
        Self {
            initial_path: ".".to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: Uuid,
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub expanded: bool,
}

impl Folder {
    pub fn new(name: impl Into<String>, parent_id: Option<Uuid>) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            parent_id,
            expanded: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ConnectionEntry {
    pub id: Uuid,
    pub name: String,
    pub folder_id: Option<Uuid>,
    pub protocol: Protocol,
    pub host: String,
    pub port: u16,
    pub username: String,
    pub auth_method: AuthMethod,
    pub password: String,
    pub private_key_path: String,
    pub private_key_pem: String,
    pub key_passphrase: String,
    pub rdp: RdpOptions,
    pub ssh: SshOptions,
    pub vnc: VncOptions,
    pub sftp: SftpOptions,
    pub notes: String,
    pub favorite: bool,
    pub last_connected_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Default for ConnectionEntry {
    fn default() -> Self {
        let now = Utc::now();
        Self {
            id: Uuid::new_v4(),
            name: String::new(),
            folder_id: None,
            protocol: Protocol::Ssh,
            host: String::new(),
            port: Protocol::Ssh.default_port(),
            username: String::new(),
            auth_method: AuthMethod::Password,
            password: String::new(),
            private_key_path: String::new(),
            private_key_pem: String::new(),
            key_passphrase: String::new(),
            rdp: RdpOptions::default(),
            ssh: SshOptions::default(),
            vnc: VncOptions::default(),
            sftp: SftpOptions::default(),
            notes: String::new(),
            favorite: false,
            last_connected_at: None,
            created_at: now,
            updated_at: now,
        }
    }
}

impl ConnectionEntry {
    pub fn new(protocol: Protocol, name: impl Into<String>, host: impl Into<String>) -> Self {
        Self {
            protocol,
            port: protocol.default_port(),
            name: name.into(),
            host: host.into(),
            ..Default::default()
        }
    }

    pub fn display_address(&self) -> String {
        if self.username.trim().is_empty() {
            format!("{}:{}", self.host, self.port)
        } else {
            format!("{}@{}:{}", self.username, self.host, self.port)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum CloseBehavior {
    #[default]
    AskEveryTime,
    MinimizeToTray,
    ExitApp,
}

impl CloseBehavior {
    pub const ALL: [CloseBehavior; 3] = [
        CloseBehavior::AskEveryTime,
        CloseBehavior::MinimizeToTray,
        CloseBehavior::ExitApp,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CloseBehavior::AskEveryTime => "Perguntar sempre ao fechar",
            CloseBehavior::MinimizeToTray => "Minimizar para a bandeja (Systray)",
            CloseBehavior::ExitApp => "Encerrar o aplicativo",
        }
    }
}

impl std::fmt::Display for CloseBehavior {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemePreset {
    #[default]
    Midnight,
    CleanLight,
    Nord,
    Dracula,
    CatppuccinMocha,
    TokyoNight,
    EmeraldForest,
    SunsetAmber,
    OceanBreeze,
    WarmSand,
}

impl ThemePreset {
    pub const ALL: [ThemePreset; 10] = [
        ThemePreset::Midnight,
        ThemePreset::CleanLight,
        ThemePreset::Nord,
        ThemePreset::Dracula,
        ThemePreset::CatppuccinMocha,
        ThemePreset::TokyoNight,
        ThemePreset::EmeraldForest,
        ThemePreset::SunsetAmber,
        ThemePreset::OceanBreeze,
        ThemePreset::WarmSand,
    ];

    pub fn label(self) -> &'static str {
        match self {
            ThemePreset::Midnight => "Midnight (Escuro)",
            ThemePreset::CleanLight => "Clean Light (Claro)",
            ThemePreset::Nord => "Nord",
            ThemePreset::Dracula => "Dracula",
            ThemePreset::CatppuccinMocha => "Catppuccin Mocha",
            ThemePreset::TokyoNight => "Tokyo Night",
            ThemePreset::EmeraldForest => "Emerald Forest",
            ThemePreset::SunsetAmber => "Sunset Amber",
            ThemePreset::OceanBreeze => "Ocean Breeze (Claro)",
            ThemePreset::WarmSand => "Warm Sand (Claro)",
        }
    }

    pub fn is_dark(self) -> bool {
        !matches!(
            self,
            ThemePreset::CleanLight | ThemePreset::OceanBreeze | ThemePreset::WarmSand
        )
    }
}

impl std::fmt::Display for ThemePreset {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum AccentPalette {
    #[default]
    ThemeDefault,
    Blue,
    Emerald,
    Violet,
    Rose,
    Amber,
    Cyan,
    Red,
    Teal,
}

impl AccentPalette {
    pub const ALL: [AccentPalette; 9] = [
        AccentPalette::ThemeDefault,
        AccentPalette::Blue,
        AccentPalette::Emerald,
        AccentPalette::Violet,
        AccentPalette::Rose,
        AccentPalette::Amber,
        AccentPalette::Cyan,
        AccentPalette::Red,
        AccentPalette::Teal,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AccentPalette::ThemeDefault => "Padrão do Tema",
            AccentPalette::Blue => "Azul",
            AccentPalette::Emerald => "Esmeralda",
            AccentPalette::Violet => "Violeta",
            AccentPalette::Rose => "Rosa",
            AccentPalette::Amber => "Âmbar",
            AccentPalette::Cyan => "Ciano",
            AccentPalette::Red => "Vermelho",
            AccentPalette::Teal => "Turquesa",
        }
    }
}

impl std::fmt::Display for AccentPalette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

pub fn default_bg_opacity() -> u8 {
    78
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncedPreferences {
    pub systray_enabled: bool,
    pub close_behavior: CloseBehavior,
    pub dark_mode: bool,
    pub theme_preset: Option<ThemePreset>,
    pub accent_palette: AccentPalette,
    #[serde(default = "default_bg_opacity")]
    pub background_opacity: u8,
    pub auto_sync: bool,
    pub updated_at: DateTime<Utc>,
}

impl Default for SyncedPreferences {
    fn default() -> Self {
        Self {
            systray_enabled: true,
            close_behavior: CloseBehavior::AskEveryTime,
            dark_mode: true,
            theme_preset: None,
            accent_palette: AccentPalette::ThemeDefault,
            background_opacity: default_bg_opacity(),
            auto_sync: true,
            updated_at: DateTime::<Utc>::UNIX_EPOCH,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Vault {
    pub vault_id: Uuid,
    pub revision: u64,
    pub updated_at: DateTime<Utc>,
    pub folders: Vec<Folder>,
    pub connections: Vec<ConnectionEntry>,
    pub known_ssh_hosts: BTreeMap<String, String>,
    pub preferences: Option<SyncedPreferences>,
}

impl Default for Vault {
    fn default() -> Self {
        Self::new()
    }
}

impl Vault {
    pub fn new() -> Self {
        Self {
            vault_id: Uuid::new_v4(),
            revision: 1,
            updated_at: Utc::now(),
            folders: Vec::new(),
            connections: Vec::new(),
            known_ssh_hosts: BTreeMap::new(),
            preferences: None,
        }
    }

    pub fn set_preferences(&mut self, prefs: SyncedPreferences) {
        self.preferences = Some(prefs);
        self.bump_revision();
    }

    pub fn bump_revision(&mut self) {
        self.revision = self.revision.saturating_add(1);
        self.updated_at = Utc::now();
    }

    pub fn upsert_connection(&mut self, mut entry: ConnectionEntry) {
        entry.updated_at = Utc::now();
        if let Some(existing) = self.connections.iter_mut().find(|c| c.id == entry.id) {
            *existing = entry;
        } else {
            self.connections.push(entry);
        }
        self.bump_revision();
    }

    pub fn delete_connection(&mut self, id: Uuid) -> bool {
        let len_before = self.connections.len();
        self.connections.retain(|c| c.id != id);
        if self.connections.len() != len_before {
            self.bump_revision();
            true
        } else {
            false
        }
    }

    pub fn toggle_favorite(&mut self, id: Uuid) {
        if let Some(conn) = self.connections.iter_mut().find(|c| c.id == id) {
            conn.favorite = !conn.favorite;
            conn.updated_at = Utc::now();
            self.bump_revision();
        }
    }

    pub fn mark_connected(&mut self, id: Uuid) {
        if let Some(conn) = self.connections.iter_mut().find(|c| c.id == id) {
            conn.last_connected_at = Some(Utc::now());
            conn.updated_at = Utc::now();
            self.bump_revision();
        }
    }

    pub fn add_folder(&mut self, name: impl Into<String>, parent_id: Option<Uuid>) -> Folder {
        let folder = Folder::new(name, parent_id);
        self.folders.push(folder.clone());
        self.bump_revision();
        folder
    }

    pub fn toggle_folder_expanded(&mut self, folder_id: Uuid) {
        if let Some(folder) = self.folders.iter_mut().find(|f| f.id == folder_id) {
            folder.expanded = !folder.expanded;
        }
    }

    pub fn folder_full_path(&self, folder_id: Uuid) -> String {
        let mut parts = Vec::new();
        let mut seen = HashSet::new();
        let mut cur = Some(folder_id);
        while let Some(id) = cur {
            if !seen.insert(id) {
                break;
            }
            if let Some(f) = self.folders.iter().find(|f| f.id == id) {
                parts.push(f.name.clone());
                cur = f.parent_id;
            } else {
                break;
            }
        }
        parts.reverse();
        parts.join(" / ")
    }

    pub fn is_folder_descendant(&self, candidate_id: Uuid, ancestor_id: Uuid) -> bool {
        let mut seen = HashSet::new();
        let mut cur = Some(candidate_id);
        while let Some(id) = cur {
            if id == ancestor_id {
                return true;
            }
            if !seen.insert(id) {
                break;
            }
            cur = self
                .folders
                .iter()
                .find(|f| f.id == id)
                .and_then(|f| f.parent_id);
        }
        false
    }

    pub fn folder_options(&self, exclude_subtree_of: Option<Uuid>) -> Vec<(Option<Uuid>, String)> {
        let mut list: Vec<(Option<Uuid>, String)> = self
            .folders
            .iter()
            .filter(|f| match exclude_subtree_of {
                Some(root_id) => !self.is_folder_descendant(f.id, root_id),
                None => true,
            })
            .map(|f| (Some(f.id), self.folder_full_path(f.id)))
            .collect();
        list.sort_by_key(|(_, path)| path.to_lowercase());
        let mut result = vec![(None, "(Raiz / Sem pasta)".to_string())];
        result.extend(list);
        result
    }

    pub fn rename_folder(&mut self, folder_id: Uuid, new_name: impl Into<String>) -> bool {
        let trimmed = new_name.into().trim().to_string();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(folder) = self.folders.iter_mut().find(|f| f.id == folder_id) {
            folder.name = trimmed;
            self.bump_revision();
            true
        } else {
            false
        }
    }

    pub fn move_folder(
        &mut self,
        folder_id: Uuid,
        new_parent_id: Option<Uuid>,
    ) -> Result<(), String> {
        if !self.folders.iter().any(|f| f.id == folder_id) {
            return Err("Pasta não encontrada.".to_string());
        }
        if let Some(target_parent) = new_parent_id {
            if self.is_folder_descendant(target_parent, folder_id) {
                return Err(
                    "Não é possível mover uma pasta para dentro dela mesma ou de uma subpasta."
                        .to_string(),
                );
            }
        }
        if let Some(folder) = self.folders.iter_mut().find(|f| f.id == folder_id) {
            folder.parent_id = new_parent_id;
        }
        self.bump_revision();
        Ok(())
    }

    pub fn delete_folder_with_contents(
        &mut self,
        folder_id: Uuid,
        delete_children: bool,
    ) -> (usize, usize) {
        let Some(parent_of_deleted) = self
            .folders
            .iter()
            .find(|f| f.id == folder_id)
            .map(|f| f.parent_id)
        else {
            return (0, 0);
        };

        if !delete_children {
            self.folders.retain(|f| f.id != folder_id);
            for child_folder in &mut self.folders {
                if child_folder.parent_id == Some(folder_id) {
                    child_folder.parent_id = parent_of_deleted;
                }
            }
            for conn in &mut self.connections {
                if conn.folder_id == Some(folder_id) {
                    conn.folder_id = parent_of_deleted;
                }
            }
            self.bump_revision();
            return (1, 0);
        }

        let to_remove: HashSet<Uuid> = self
            .folders
            .iter()
            .filter(|f| self.is_folder_descendant(f.id, folder_id))
            .map(|f| f.id)
            .collect();

        let folders_before = self.folders.len();
        let conns_before = self.connections.len();

        self.folders.retain(|f| !to_remove.contains(&f.id));
        self.connections.retain(|c| match c.folder_id {
            Some(fid) => !to_remove.contains(&fid),
            None => true,
        });

        let deleted_folders = folders_before.saturating_sub(self.folders.len());
        let deleted_conns = conns_before.saturating_sub(self.connections.len());
        if deleted_folders > 0 || deleted_conns > 0 {
            self.bump_revision();
        }
        (deleted_folders, deleted_conns)
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub fn delete_folder(&mut self, folder_id: Uuid) -> bool {
        self.delete_folder_with_contents(folder_id, false).0 > 0
    }

    pub fn rename_connection(&mut self, conn_id: Uuid, new_name: impl Into<String>) -> bool {
        let trimmed = new_name.into().trim().to_string();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(conn) = self.connections.iter_mut().find(|c| c.id == conn_id) {
            conn.name = trimmed;
            conn.updated_at = Utc::now();
            self.bump_revision();
            true
        } else {
            false
        }
    }

    pub fn move_connection(&mut self, conn_id: Uuid, new_folder_id: Option<Uuid>) -> bool {
        if let Some(conn) = self.connections.iter_mut().find(|c| c.id == conn_id) {
            conn.folder_id = new_folder_id;
            conn.updated_at = Utc::now();
            self.bump_revision();
            true
        } else {
            false
        }
    }

    pub fn filtered_connections(
        &self,
        query: &str,
        protocol_filter: Option<Protocol>,
    ) -> Vec<&ConnectionEntry> {
        let q = query.trim().to_lowercase();
        let mut items: Vec<&ConnectionEntry> = self
            .connections
            .iter()
            .filter(|c| {
                if let Some(proto) = protocol_filter {
                    if c.protocol != proto {
                        return false;
                    }
                }
                if q.is_empty() {
                    return true;
                }
                c.name.to_lowercase().contains(&q)
                    || c.host.to_lowercase().contains(&q)
                    || c.username.to_lowercase().contains(&q)
                    || c.notes.to_lowercase().contains(&q)
                    || c.protocol.short_badge().to_lowercase().contains(&q)
            })
            .collect();
        items.sort_by_key(|a| a.name.to_lowercase());
        items
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_crud_and_filtering() {
        let mut vault = Vault::new();
        assert_eq!(vault.revision, 1);

        let folder = vault.add_folder("Produção", None);
        assert_eq!(vault.revision, 2);

        let mut ssh = ConnectionEntry::new(Protocol::Ssh, "Web01", "10.0.0.10");
        ssh.folder_id = Some(folder.id);
        ssh.username = "deploy".into();
        let ssh_id = ssh.id;
        vault.upsert_connection(ssh);
        assert_eq!(vault.revision, 3);

        let rdp = ConnectionEntry::new(Protocol::Rdp, "AD-Server", "10.0.0.20");
        vault.upsert_connection(rdp);
        assert_eq!(vault.filtered_connections("web", None).len(), 1);
        assert_eq!(vault.filtered_connections("", Some(Protocol::Rdp)).len(), 1);

        assert!(vault.delete_folder(folder.id));
        let web01 = vault.connections.iter().find(|c| c.id == ssh_id).unwrap();
        assert_eq!(web01.folder_id, None);
    }

    #[test]
    fn folder_tree_rename_move_and_delete_modes() {
        let mut vault = Vault::new();
        let root = vault.add_folder("Clientes", None);
        let prod = vault.add_folder("Producao", Some(root.id));
        let other = vault.add_folder("Interno", None);

        assert_eq!(vault.folder_full_path(prod.id), "Clientes / Producao");

        // Cycle prevention: moving root into its own descendant must fail
        assert!(vault.move_folder(root.id, Some(prod.id)).is_err());
        assert!(vault.move_folder(root.id, Some(root.id)).is_err());

        // Options excluding subtree of `root` must exclude `root` and `prod`, keeping `None` and `Interno`
        let opts = vault.folder_options(Some(root.id));
        assert_eq!(opts.len(), 2);
        assert!(opts.iter().any(|(id, _)| *id == Some(other.id)));

        // Rename & move connection
        let mut conn = ConnectionEntry::new(Protocol::Ssh, "Srv1", "10.0.0.1");
        conn.folder_id = Some(prod.id);
        let conn_id = conn.id;
        vault.upsert_connection(conn);
        assert!(vault.rename_connection(conn_id, "Srv-Renomeado"));
        assert_eq!(
            vault.connections.iter().find(|c| c.id == conn_id).unwrap().name,
            "Srv-Renomeado"
        );

        // Move folder `prod` under `other`
        assert!(vault.move_folder(prod.id, Some(other.id)).is_ok());
        assert_eq!(vault.folder_full_path(prod.id), "Interno / Producao");

        // Delete `prod` keeping children -> connection moves up to `other`
        let (df, dc) = vault.delete_folder_with_contents(prod.id, false);
        assert_eq!((df, dc), (1, 0));
        assert_eq!(
            vault
                .connections
                .iter()
                .find(|c| c.id == conn_id)
                .unwrap()
                .folder_id,
            Some(other.id)
        );

        // Rename folder `other` and delete with contents
        assert!(vault.rename_folder(other.id, "Lab"));
        let sub = vault.add_folder("SubLab", Some(other.id));
        assert!(vault.move_connection(conn_id, Some(sub.id)));
        let (df2, dc2) = vault.delete_folder_with_contents(other.id, true);
        assert_eq!((df2, dc2), (2, 1));
        assert!(vault.connections.is_empty());
    }

    #[test]
    fn synced_preferences_roundtrip_and_backward_compat() {
        let legacy_json = r#"{
            "vault_id": "00000000-0000-0000-0000-000000000001",
            "revision": 4,
            "updated_at": "2026-12-11T00:00:00Z",
            "folders": [],
            "connections": [],
            "known_ssh_hosts": {}
        }"#;
        let mut vault: Vault = serde_json::from_str(legacy_json).unwrap();
        assert!(vault.preferences.is_none());

        let prefs = SyncedPreferences {
            systray_enabled: true,
            close_behavior: CloseBehavior::MinimizeToTray,
            dark_mode: false,
            auto_sync: true,
            updated_at: Utc::now(),
            ..Default::default()
        };
        vault.set_preferences(prefs.clone());
        assert_eq!(vault.revision, 5);
        assert_eq!(vault.preferences.as_ref(), Some(&prefs));

        let serialized = serde_json::to_string(&vault).unwrap();
        let reloaded: Vault = serde_json::from_str(&serialized).unwrap();
        assert_eq!(reloaded.preferences, Some(prefs));
    }
}
