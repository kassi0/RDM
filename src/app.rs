use crate::cloud::google_auth;
use crate::cloud::{self, SyncOutcome, SyncStrategy};
use crate::config::{AppConfig, GoogleTokens};
use crate::crypto::{
    decrypt_vault_and_key, encrypt_vault_with_key, DerivedVaultKey, VaultEnvelope,
};
use crate::icon::app_logo;
use crate::model::{
    AccentPalette, AuthMethod, CloseBehavior, ConnectionEntry, Folder, Protocol, ThemePreset, Vault,
};
use crate::protocols::rdp;
use crate::protocols::rdp_client::{self, RdpCommand, RdpEvent, RdpMouseButton};
use crate::protocols::sftp::{parent_remote_path, SftpEntry, SftpHandle};
use crate::protocols::ssh::{
    spawn_ssh_stream, Osc52Action, Osc52Scanner, SshCommand, SshEvent,
};
use crate::protocols::vnc;
use crate::theme::{
    card_style, input_style, main_bg, opaque_main_bg, palette, primary_button, secondary_button,
    status_bar_style,
};
use crate::tray::TrayAction;
use crate::ui::{
    close_prompt, connection_form, dashboard, folder_form, host_details, rdp_prompt, rdp_view,
    settings_view, sftp_view, sidebar, ssh_view, tab_bar,
};
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use iced::widget::{
    button, canvas, column, container, row, scrollable, stack, text, text_input, Space,
};
use iced::{Alignment, Element, Length, Subscription, Task, Theme};
use std::collections::HashMap;
use std::num::NonZeroU16;
use std::path::PathBuf;
use tokio::sync::mpsc;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StorageScope {
    Drive,
    Local,
}

impl StorageScope {
    pub const ALL: [StorageScope; 2] = [StorageScope::Drive, StorageScope::Local];

    pub fn label(self) -> &'static str {
        match self {
            StorageScope::Drive => "Google Drive (Nuvem)",
            StorageScope::Local => "Local (Este PC)",
        }
    }

    pub fn short_badge(self) -> &'static str {
        match self {
            StorageScope::Drive => "Drive",
            StorageScope::Local => "Local",
        }
    }
}

impl std::fmt::Display for StorageScope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Screen {
    Locked,
    Workspace,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabKind {
    Dashboard,
    HostDetails,
    Rdp(Uuid),
    Ssh(Uuid),
    Sftp(Uuid),
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DetachedTab {
    Rdp(Uuid),
    Ssh(Uuid),
    Sftp(Uuid),
}

impl DetachedTab {
    pub fn as_tab_kind(self) -> TabKind {
        match self {
            DetachedTab::Rdp(id) => TabKind::Rdp(id),
            DetachedTab::Ssh(id) => TabKind::Ssh(id),
            DetachedTab::Sftp(id) => TabKind::Sftp(id),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RdpStatus {
    Connecting(String),
    Connected,
    Disconnected(String),
    Error(String),
}

pub struct RdpSessionState {
    pub id: Uuid,
    pub connection: ConnectionEntry,
    pub title: String,
    pub address: String,
    pub status: RdpStatus,
    pub desktop_width: u16,
    pub desktop_height: u16,
    pub viewport_size: (u16, u16),
    pub frame_strips: Vec<rdp_view::RdpFrameStrip>,
    pub cmd_tx: Option<mpsc::UnboundedSender<RdpCommand>>,
    pub task_handle: Option<iced::task::Handle>,
    pub pressed_unicode: HashMap<iced::keyboard::key::Code, char>,
}

#[derive(Debug, Clone)]
pub enum SshStatus {
    Connecting,
    Connected,
    Closed(String),
    Error(String),
}

pub struct SshSessionState {
    pub id: Uuid,
    pub connection: ConnectionEntry,
    pub title: String,
    pub address: String,
    pub status: SshStatus,
    pub parser: vt100::Parser,
    pub cols: u16,
    pub rows: u16,
    pub font_size: f32,
    pub cmd_tx: Option<mpsc::UnboundedSender<SshCommand>>,
    pub task_handle: Option<iced::task::Handle>,
    pub server_fingerprint: Option<String>,
    pub selection: Option<((u16, u16), (u16, u16))>,
    pub selecting: bool,
    pub osc52: Osc52Scanner,
    pub cache: canvas::Cache,
}

pub struct SftpSessionState {
    pub id: Uuid,
    pub title: String,
    pub address: String,
    pub current_path: String,
    pub path_input: String,
    pub new_dir_name: String,
    pub entries: Vec<SftpEntry>,
    pub handle: Option<SftpHandle>,
    pub busy: bool,
    pub status_text: String,
}

#[derive(Debug, Clone)]
pub struct ConnectionFormState {
    pub is_new: bool,
    pub id: Uuid,
    pub scope: StorageScope,
    pub original_scope: Option<StorageScope>,
    pub name: String,
    pub folder_id: Option<Uuid>,
    pub protocol: Protocol,
    pub host: String,
    pub port: String,
    pub port_customized: bool,
    pub username: String,
    pub auth_method: AuthMethod,
    pub password: String,
    pub show_password: bool,
    pub private_key_path: String,
    pub private_key_pem: String,
    pub key_passphrase: String,
    pub rdp_domain: String,
    pub rdp_width: String,
    pub rdp_height: String,
    pub rdp_fullscreen: bool,
    pub rdp_ignore_cert: bool,
    pub rdp_clipboard: bool,
    pub rdp_dynamic_resolution: bool,
    pub rdp_extra_args: String,
    pub ssh_initial_command: String,
    pub ssh_clipboard: bool,
    pub sftp_initial_path: String,
    pub vnc_view_only: bool,
    pub vnc_shared: bool,
    pub vnc_clipboard: bool,
    pub vnc_extra_args: String,
    pub notes: String,
    pub favorite: bool,
}

impl ConnectionFormState {
    pub fn new_empty(scope: StorageScope) -> Self {
        let proto = Protocol::Ssh;
        Self {
            is_new: true,
            id: Uuid::new_v4(),
            scope,
            original_scope: None,
            name: String::new(),
            folder_id: None,
            protocol: proto,
            host: String::new(),
            port: proto.default_port().to_string(),
            port_customized: false,
            username: String::new(),
            auth_method: AuthMethod::Password,
            password: String::new(),
            show_password: false,
            private_key_path: String::new(),
            private_key_pem: String::new(),
            key_passphrase: String::new(),
            rdp_domain: String::new(),
            rdp_width: "1920".to_string(),
            rdp_height: "1080".to_string(),
            rdp_fullscreen: false,
            rdp_ignore_cert: true,
            rdp_clipboard: true,
            rdp_dynamic_resolution: true,
            rdp_extra_args: String::new(),
            ssh_initial_command: String::new(),
            ssh_clipboard: true,
            sftp_initial_path: ".".to_string(),
            vnc_view_only: false,
            vnc_shared: false,
            vnc_clipboard: true,
            vnc_extra_args: String::new(),
            notes: String::new(),
            favorite: false,
        }
    }

    pub fn from_entry(c: &ConnectionEntry, scope: StorageScope) -> Self {
        Self {
            is_new: false,
            id: c.id,
            scope,
            original_scope: Some(scope),
            name: c.name.clone(),
            folder_id: c.folder_id,
            protocol: c.protocol,
            host: c.host.clone(),
            port: c.port.to_string(),
            port_customized: c.port != c.protocol.default_port(),
            username: c.username.clone(),
            auth_method: c.auth_method,
            password: c.password.clone(),
            show_password: false,
            private_key_path: c.private_key_path.clone(),
            private_key_pem: c.private_key_pem.clone(),
            key_passphrase: c.key_passphrase.clone(),
            rdp_domain: c.rdp.domain.clone(),
            rdp_width: c.rdp.width.to_string(),
            rdp_height: c.rdp.height.to_string(),
            rdp_fullscreen: c.rdp.fullscreen,
            rdp_ignore_cert: c.rdp.ignore_cert,
            rdp_clipboard: c.rdp.clipboard,
            rdp_dynamic_resolution: c.rdp.dynamic_resolution,
            rdp_extra_args: c.rdp.extra_args.clone(),
            ssh_initial_command: c.ssh.initial_command.clone(),
            ssh_clipboard: c.ssh.clipboard,
            sftp_initial_path: c.sftp.initial_path.clone(),
            vnc_view_only: c.vnc.view_only,
            vnc_shared: c.vnc.shared,
            vnc_clipboard: c.vnc.clipboard,
            vnc_extra_args: c.vnc.extra_args.clone(),
            notes: c.notes.clone(),
            favorite: c.favorite,
        }
    }

    pub fn to_entry(&self, existing: Option<&ConnectionEntry>) -> Result<ConnectionEntry, String> {
        let host = self.host.trim();
        if host.is_empty() {
            return Err("O campo Host / IP é obrigatório.".to_string());
        }
        let port: u16 = self
            .port
            .trim()
            .parse()
            .map_err(|_| "Porta inválida (use 1..65535).".to_string())?;
        if port == 0 {
            return Err("Porta inválida (use 1..65535).".to_string());
        }

        let name = if self.name.trim().is_empty() {
            host.to_string()
        } else {
            self.name.trim().to_string()
        };

        let now = chrono::Utc::now();
        let mut entry = existing.cloned().unwrap_or_default();
        entry.id = self.id;
        entry.name = name;
        entry.folder_id = self.folder_id;
        entry.protocol = self.protocol;
        entry.host = host.to_string();
        entry.port = port;
        entry.username = self.username.trim().to_string();
        entry.auth_method = if matches!(self.protocol, Protocol::Rdp | Protocol::Vnc) {
            AuthMethod::Password
        } else {
            self.auth_method
        };
        entry.password = self.password.clone();
        entry.private_key_path = self.private_key_path.trim().to_string();
        entry.private_key_pem = self.private_key_pem.clone();
        entry.key_passphrase = self.key_passphrase.clone();
        entry.rdp.domain = self.rdp_domain.trim().to_string();
        entry.rdp.width = self.rdp_width.trim().parse().unwrap_or(1920);
        entry.rdp.height = self.rdp_height.trim().parse().unwrap_or(1080);
        entry.rdp.fullscreen = self.rdp_fullscreen;
        entry.rdp.ignore_cert = self.rdp_ignore_cert;
        entry.rdp.clipboard = self.rdp_clipboard;
        entry.rdp.dynamic_resolution = self.rdp_dynamic_resolution;
        entry.rdp.extra_args = self.rdp_extra_args.trim().to_string();
        entry.ssh.initial_command = self.ssh_initial_command.clone();
        entry.ssh.clipboard = self.ssh_clipboard;
        entry.sftp.initial_path = self.sftp_initial_path.trim().to_string();
        entry.vnc.view_only = self.vnc_view_only;
        entry.vnc.shared = self.vnc_shared;
        entry.vnc.clipboard = self.vnc_clipboard;
        entry.vnc.extra_args = self.vnc_extra_args.trim().to_string();
        entry.notes = self.notes.clone();
        entry.favorite = self.favorite;
        if existing.is_none() {
            entry.created_at = now;
        }
        entry.updated_at = now;
        Ok(entry)
    }
}

#[derive(Debug, Clone)]
pub struct FolderFormState {
    pub id: Uuid,
    pub scope: StorageScope,
    pub name: String,
    pub parent_id: Option<Uuid>,
    pub new_subfolder_name: String,
    pub confirm_delete_all: bool,
}

#[derive(Debug, Clone)]
pub struct QuickMoveHostState {
    pub conn_id: Uuid,
    pub conn_name: String,
    pub source_scope: StorageScope,
    pub target_scope: StorageScope,
    pub target_folder_id: Option<Uuid>,
}

#[derive(Debug, Clone)]
pub struct QuickRenameHostState {
    pub conn_id: Uuid,
    pub name: String,
}

#[derive(Debug, Clone)]
pub enum ConfirmDeleteTarget {
    Connection { id: Uuid, name: String },
    Folder { id: Uuid, name: String },
}

#[derive(Debug, Clone)]
pub struct ClosePromptState {
    pub dont_ask_again: bool,
    pub active_sessions: usize,
}

#[derive(Debug, Clone)]
pub struct RdpPromptState {
    pub connection: ConnectionEntry,
    pub save_history: bool,
    pub saved_scope: Option<StorageScope>,
    pub username: String,
    pub domain: String,
    pub password: String,
    pub show_password: bool,
    pub save_credentials: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct UnlockOutcome {
    pub local_vault: Vault,
    pub local_key: DerivedVaultKey,
    pub drive_vault: Option<Vault>,
    pub drive_key: Option<DerivedVaultKey>,
    pub drive_needs_password: bool,
    pub master_password: String,
}

#[derive(Debug, Clone)]
pub enum Message {
    // Lock Screen & Async Crypto
    MasterPasswordChanged(String),
    ConfirmPasswordChanged(String),
    UnlockVaultSubmit,
    CreateVaultSubmit,
    UnlockFinished(Result<UnlockOutcome, String>),
    ToggleLockOAuthSetup,
    LockClientIdChanged(String),
    LockClientSecretChanged(String),
    RemoteVaultChecked(Result<(Option<VaultEnvelope>, GoogleTokens), String>),

    // Drive Unlock / Workspace Connect
    DriveUnlockPasswordChanged(String),
    SubmitDriveUnlockPassword,
    DriveVaultDecrypted(Result<(Vault, DerivedVaultKey), String>),
    DriveVaultInitialized(Result<(Vault, DerivedVaultKey), String>),
    DriveEnvelopePulledInWorkspace(Result<(Option<VaultEnvelope>, GoogleTokens), String>),
    DiskSaveFinished(Result<(), String>),

    // Google Auth & Drive Sync
    GoogleSignIn,
    GoogleSignInFinished(Result<GoogleTokens, String>),
    GoogleSignOut,
    SyncNow,
    ForcePushDrive,
    ForcePullDrive,
    SyncFinished(Result<SyncOutcome, String>),

    // Workspace Navigation & Tabs
    SelectTab(TabKind),
    LockVault,

    // Sidebar & Sections & Folders
    SearchChanged(String),
    SetProtocolFilter(Option<Protocol>),
    ToggleOrganizeMode,
    ToggleDriveSection,
    ToggleLocalSection,
    ToggleFolder(Uuid),
    StartNewFolder(StorageScope),
    StartNewSubfolder(Uuid),
    NewFolderNameChanged(String),
    ConfirmNewFolder,
    CancelNewFolder,
    ToggleFavorite(Uuid),

    // Folder Editor & Tree Management
    OpenFolderForm(Uuid),
    CancelFolderForm,
    FolderFormNameChanged(String),
    FolderFormParentChanged(Option<Uuid>),
    FolderFormSubfolderNameChanged(String),
    FolderFormCreateSubfolder,
    FolderFormAskDeleteAll,
    FolderFormCancelDeleteAll,
    SaveFolderForm,
    DeleteFolderKeepChildren(Uuid),
    DeleteFolderWithContents(Uuid),

    // Quick Host Rename / Move & Safe Delete Confirmation
    MoveConnectionToScope(Uuid, StorageScope),
    StartQuickMoveHost(Uuid),
    QuickMoveHostScopeChanged(StorageScope),
    QuickMoveHostTargetChanged(Option<Uuid>),
    ConfirmQuickMoveHost,
    CancelQuickMoveHost,
    StartQuickRenameHost(Uuid),
    QuickRenameHostChanged(String),
    ConfirmQuickRenameHost,
    CancelQuickRenameHost,
    AskDeleteConnection(Uuid),
    AskDeleteFolder(Uuid),
    ConfirmPendingDelete,
    CancelPendingDelete,

    // Quick Connect
    QuickProtocolChanged(Protocol),
    QuickHostChanged(String),
    QuickPortChanged(String),
    QuickUsernameChanged(String),
    QuickPasswordChanged(String),
    QuickConnectSubmit,

    // Connection Form Modal
    OpenNewConnectionModal,
    OpenEditConnectionModal(Uuid),
    CancelConnectionForm,
    SaveConnectionForm,
    DeleteConnection(Uuid),
    FormScopeChanged(StorageScope),
    FormNameChanged(String),
    FormProtocolChanged(Protocol),
    FormFolderChanged(Option<Uuid>),
    FormHostChanged(String),
    FormPortChanged(String),
    FormUsernameChanged(String),
    FormAuthMethodChanged(AuthMethod),
    FormPasswordChanged(String),
    FormToggleShowPassword,
    FormKeyPathChanged(String),
    FormPickKeyFile,
    FormKeyFilePicked(Option<PathBuf>),
    FormKeyPemChanged(String),
    FormKeyPassphraseChanged(String),
    FormRdpDomainChanged(String),
    FormRdpWidthChanged(String),
    FormRdpHeightChanged(String),
    FormRdpFullscreenChanged(bool),
    FormRdpIgnoreCertChanged(bool),
    FormRdpClipboardChanged(bool),
    FormRdpDynamicResChanged(bool),
    FormRdpExtraChanged(String),
    FormSshInitCmdChanged(String),
    FormSshClipboardChanged(bool),
    FormSftpInitialPathChanged(String),
    FormVncViewOnlyChanged(bool),
    FormVncSharedChanged(bool),
    FormVncClipboardChanged(bool),
    FormVncExtraChanged(String),
    FormNotesChanged(String),

    // Launch & Sessions
    HostClicked(Uuid),
    ConnectById(Uuid),
    OpenSftpForHost(Uuid),
    #[cfg_attr(target_os = "windows", allow(dead_code))]
    RdpMonitorDone(Option<String>),
    RdpPromptUsernameChanged(String),
    RdpPromptDomainChanged(String),
    RdpPromptPasswordChanged(String),
    RdpPromptToggleShowPassword,
    RdpPromptSaveCredentialsChanged(bool),
    RdpPromptSubmit,
    RdpPromptConnectWithoutPassword,
    RdpPromptCancel,
    CloseRdpTab(Uuid),
    RdpStreamEvent(Uuid, RdpEvent),
    RdpMouseMove(Uuid, u16, u16),
    RdpMouseButton(Uuid, RdpMouseButton, bool),
    RdpMouseWheel(Uuid, bool, i16),
    RdpViewportMeasured(Uuid, u16, u16),
    RdpSendCtrlAltDel(Uuid),
    RdpPushClipboardRequest(Uuid),
    RdpPushClipboardData(Uuid, Option<String>),
    RdpFitResolution(Uuid),
    RdpReconnect(Uuid),
    RdpOpenExternal(Uuid),
    LaunchExternalRdpById(Uuid),
    ToggleDetailShowPassword,
    CopyToClipboard(String, String),
    CloseSshTab(Uuid),
    SshStreamEvent(Uuid, SshEvent),
    SshResize(Uuid, u16, u16),
    SshAdjustFont(Uuid, f32),
    SshScroll(Uuid, i32),
    SshSelectionStart(Uuid, u16, u16),
    SshSelectionUpdate(Uuid, u16, u16),
    SshSelectionEnd(Uuid),
    SshPasteRequest(Uuid),
    SshPasteClipboard(Uuid, Option<String>),
    SshOsc52ClipboardReply(Uuid, Option<String>),
    SshCopyScreen(Uuid),
    SshReconnect(Uuid),

    // SFTP
    CloseSftpTab(Uuid),
    SftpConnected(Uuid, Result<(SftpHandle, String, Vec<SftpEntry>), String>),
    SftpPathInputChanged(Uuid, String),
    SftpGoToPath(Uuid),
    SftpNavigateUp(Uuid),
    SftpRefresh(Uuid),
    SftpOpenDir(Uuid, String),
    SftpDirListed(Uuid, Result<(String, Vec<SftpEntry>), String>),
    SftpNewDirChanged(Uuid, String),
    SftpCreateDir(Uuid),
    SftpDirCreated(Uuid, Result<(), String>),
    SftpDeleteEntry(Uuid, String, bool),
    SftpEntryDeleted(Uuid, Result<(), String>),
    SftpPickDownload(Uuid, String, String),
    SftpDownloadDestinationPicked(Uuid, String, Option<PathBuf>),
    SftpPickUpload(Uuid),
    SftpUploadSourcePicked(Uuid, Option<PathBuf>),
    SftpTransferFinished(Uuid, Result<String, String>),

    // Settings
    SettingsClientIdChanged(String),
    SettingsClientSecretChanged(String),
    ToggleOAuthHelp,
    OpenGoogleCloudConsole,
    SettingsAutoSyncChanged(bool),
    SettingsThemePresetChanged(ThemePreset),
    SettingsAccentPaletteChanged(AccentPalette),
    SettingsBackgroundOpacityChanged(u8),
    SettingsPickBackgroundImage,
    BackgroundImagePicked(Option<PathBuf>),
    BackgroundImageLoaded(String, Result<iced::widget::image::Handle, String>),
    SettingsClearBackgroundImage,
    SettingsSystrayEnabledChanged(bool),
    SettingsCloseBehaviorChanged(CloseBehavior),
    SettingsDontAskCloseChanged(bool),
    SettingsRdpBinChanged(String),
    SettingsVncBinChanged(String),
    SaveAppConfig,
    ChangePwCurrentChanged(String),
    ChangePwNewChanged(String),
    ChangePwConfirmChanged(String),
    SubmitChangeMasterPassword,
    PasswordReencrypted(Result<(DerivedVaultKey, Option<DerivedVaultKey>), String>),

    // Window Lifecycle & Systray
    WindowOpened(iced::window::Id),
    WindowFocused(iced::window::Id),
    WindowUnfocused(iced::window::Id),
    WindowCloseRequested(iced::window::Id),
    DetachTab(DetachedTab),
    ReattachTab(DetachedTab),
    FocusDetachedTab(DetachedTab),
    TrayEvent(TrayAction),
    ClosePromptDontAskChanged(bool),
    ClosePromptCancel,
    ClosePromptConfirmTray,
    ClosePromptConfirmExit,
    ForceExitTimeout,
    MinimizeToTrayNow,

    // RDM Import
    ImportScopeChanged(StorageScope),
    PickRdmImportFile,
    RdmImportFilePicked(Vec<PathBuf>),

    // Auto-Update (GitHub Releases)
    SettingsAutoCheckUpdatesChanged(bool),
    CheckForUpdatesManual,
    UpdateCheckFinished(bool, Result<crate::updater::CheckOutcome, String>),
    StartUpdateInstall,
    UpdateApplyFinished(Result<crate::updater::ApplyOutcome, String>),
    DismissUpdateBanner,
    IgnoreAvailableUpdateVersion,
    OpenUpdateReleasePage,

    // Global Keyboard
    KeyboardEvent(iced::window::Id, iced::keyboard::Event),
    ClearStatus,
}

pub struct App {
    pub screen: Screen,
    pub config: AppConfig,

    // Dual Vaults: Local vs Google Drive
    pub local_vault: Vault,
    pub local_key: Option<DerivedVaultKey>,
    pub drive_vault: Option<Vault>,
    pub drive_key: Option<DerivedVaultKey>,
    pub drive_section_expanded: bool,
    pub local_section_expanded: bool,
    pub drive_unlock_password: String,

    pub master_password: String,
    pub local_envelope: Option<VaultEnvelope>,
    pub drive_cache_envelope: Option<VaultEnvelope>,
    pub remote_envelope: Option<VaultEnvelope>,
    pub legacy_vault_loaded: bool,

    // Lock screen inputs
    pub lock_password_input: String,
    pub lock_confirm_input: String,
    pub lock_show_oauth_setup: bool,
    pub show_oauth_help: bool,
    pub unlock_busy: bool,
    pub auth_busy: bool,
    pub sync_busy: bool,

    // Workspace state
    pub active_tab: TabKind,
    pub selected_connection_id: Option<Uuid>,
    pub last_host_click: Option<(Uuid, std::time::Instant)>,
    pub detail_show_password: bool,
    pub search_query: String,
    pub protocol_filter: Option<Protocol>,
    pub organize_mode: bool,
    pub creating_folder: bool,
    pub new_folder_scope: StorageScope,
    pub new_folder_parent_id: Option<Uuid>,
    pub new_folder_name: String,
    pub connection_form: Option<ConnectionFormState>,
    pub folder_form: Option<FolderFormState>,
    pub quick_move_host: Option<QuickMoveHostState>,
    pub quick_rename_host: Option<QuickRenameHostState>,
    pub confirm_delete: Option<ConfirmDeleteTarget>,
    pub rdp_prompt: Option<RdpPromptState>,
    pub import_scope: StorageScope,

    // Quick connect
    pub quick_protocol: Protocol,
    pub quick_host: String,
    pub quick_port: String,
    pub quick_username: String,
    pub quick_password: String,

    // Active sessions
    pub rdp_sessions: Vec<RdpSessionState>,
    pub ssh_sessions: Vec<SshSessionState>,
    pub sftp_sessions: Vec<SftpSessionState>,
    pub terminal_focused: bool,
    pub rdp_focused: bool,

    // Window & Systray
    pub main_window_id: Option<iced::window::Id>,
    pub detached_windows: HashMap<iced::window::Id, DetachedTab>,
    pub focused_window: Option<iced::window::Id>,
    pub tray_available: bool,
    pub close_prompt: Option<ClosePromptState>,
    pub pending_exit_after_sync: bool,
    pub background_image: Option<iced::widget::image::Handle>,

    // Auto-Update (GitHub Releases)
    pub available_update: Option<crate::updater::UpdateInfo>,
    pub update_banner_dismissed: bool,
    pub update_checking: bool,
    pub update_applying: bool,
    pub update_last_note: String,

    // Settings password change
    pub change_pw_current: String,
    pub change_pw_new: String,
    pub change_pw_confirm: String,

    // Status feedback
    pub status_message: String,
    pub status_is_error: bool,
}

impl App {
    pub fn boot() -> (Self, Task<Message>) {
        let config = AppConfig::load().unwrap_or_default();

        let local_path = AppConfig::local_vault_path().ok();
        let drive_cache_path = AppConfig::drive_vault_cache_path().ok();
        let legacy_path = AppConfig::vault_cache_path().ok();

        let mut legacy_vault_loaded = false;
        let local_envelope = local_path
            .as_ref()
            .filter(|p| p.exists())
            .and_then(|p| VaultEnvelope::load_from_path(p).ok())
            .or_else(|| {
                let env = legacy_path
                    .as_ref()
                    .filter(|p| p.exists())
                    .and_then(|p| VaultEnvelope::load_from_path(p).ok());
                if env.is_some() {
                    legacy_vault_loaded = true;
                }
                env
            });

        let drive_cache_envelope = drive_cache_path
            .as_ref()
            .filter(|p| p.exists())
            .and_then(|p| VaultEnvelope::load_from_path(p).ok());

        let has_google = config.google_tokens.is_some();
        let auto_check_updates = config.auto_check_updates;
        let tray_available = crate::tray::set_tray_enabled(config.systray_enabled);
        let background_image = if !config.background_image_path.trim().is_empty() {
            load_background_image_handle(&config.background_image_path).ok()
        } else {
            None
        };
        let (main_win_id, open_window_task) =
            iced::window::open(crate::icon::main_window_settings());

        let status_message = if local_envelope.is_some() || drive_cache_envelope.is_some() {
            "Digite sua senha mestra para desbloquear.".to_string()
        } else if has_google {
            "Verificando cofre salvo no Google Drive...".to_string()
        } else {
            "Crie um cofre local ou entre com seu Gmail para restaurar do Google Drive.".to_string()
        };

        let default_import = if has_google {
            StorageScope::Drive
        } else {
            StorageScope::Local
        };

        let mut app = Self {
            screen: Screen::Locked,
            config,
            local_vault: Vault::new(),
            local_key: None,
            drive_vault: None,
            drive_key: None,
            drive_section_expanded: true,
            local_section_expanded: true,
            drive_unlock_password: String::new(),
            master_password: String::new(),
            local_envelope,
            drive_cache_envelope,
            remote_envelope: None,
            legacy_vault_loaded,
            lock_password_input: String::new(),
            lock_confirm_input: String::new(),
            lock_show_oauth_setup: false,
            show_oauth_help: false,
            unlock_busy: false,
            auth_busy: false,
            sync_busy: false,
            active_tab: TabKind::Dashboard,
            selected_connection_id: None,
            last_host_click: None,
            detail_show_password: false,
            search_query: String::new(),
            protocol_filter: None,
            organize_mode: false,
            creating_folder: false,
            new_folder_scope: default_import,
            new_folder_parent_id: None,
            new_folder_name: String::new(),
            connection_form: None,
            folder_form: None,
            quick_move_host: None,
            quick_rename_host: None,
            confirm_delete: None,
            rdp_prompt: None,
            import_scope: default_import,
            quick_protocol: Protocol::Ssh,
            quick_host: String::new(),
            quick_port: Protocol::Ssh.default_port().to_string(),
            quick_username: String::new(),
            quick_password: String::new(),
            rdp_sessions: Vec::new(),
            ssh_sessions: Vec::new(),
            sftp_sessions: Vec::new(),
            terminal_focused: false,
            rdp_focused: false,
            main_window_id: Some(main_win_id),
            detached_windows: HashMap::new(),
            focused_window: Some(main_win_id),
            tray_available,
            close_prompt: None,
            pending_exit_after_sync: false,
            background_image,
            available_update: None,
            update_banner_dismissed: false,
            update_checking: false,
            update_applying: false,
            update_last_note: format!(
                "Versão atual: v{}. Verificação automática {}.",
                env!("CARGO_PKG_VERSION"),
                if auto_check_updates {
                    "ativada"
                } else {
                    "desativada"
                }
            ),
            change_pw_current: String::new(),
            change_pw_new: String::new(),
            change_pw_confirm: String::new(),
            status_message,
            status_is_error: false,
        };
        app.sync_active_theme();

        let mut init_tasks = vec![open_window_task.discard()];
        if app.config.google_tokens.is_some() {
            let cfg_clone = app.config.clone();
            app.sync_busy = true;
            init_tasks.push(Task::perform(
                async move {
                    cloud::pull_remote_envelope(&cfg_clone)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::RemoteVaultChecked,
            ));
        }

        if app.config.auto_check_updates {
            app.update_checking = true;
            init_tasks.push(Task::perform(
                async {
                    crate::updater::check_for_updates(env!("CARGO_PKG_VERSION"))
                        .await
                        .map_err(|e| format!("{e:#}"))
                },
                |res| Message::UpdateCheckFinished(false, res),
            ));
        }

        (app, Task::batch(init_tasks))
    }

    pub fn is_tab_detached(&self, tab: DetachedTab) -> bool {
        self.detached_windows.values().any(|&t| t == tab)
    }

    fn detached_window_for(&self, tab: DetachedTab) -> Option<iced::window::Id> {
        self.detached_windows
            .iter()
            .find_map(|(&wid, &t)| if t == tab { Some(wid) } else { None })
    }

    fn pick_fallback_docked_tab(&self) -> TabKind {
        if let Some(s) = self
            .rdp_sessions
            .iter()
            .find(|s| !self.is_tab_detached(DetachedTab::Rdp(s.id)))
        {
            return TabKind::Rdp(s.id);
        }
        if let Some(s) = self
            .ssh_sessions
            .iter()
            .find(|s| !self.is_tab_detached(DetachedTab::Ssh(s.id)))
        {
            return TabKind::Ssh(s.id);
        }
        if let Some(s) = self
            .sftp_sessions
            .iter()
            .find(|s| !self.is_tab_detached(DetachedTab::Sftp(s.id)))
        {
            return TabKind::Sftp(s.id);
        }
        TabKind::Dashboard
    }

    pub fn window_title(&self, id: iced::window::Id) -> String {
        if let Some(&tab) = self.detached_windows.get(&id) {
            return match tab {
                DetachedTab::Rdp(sid) => self
                    .rdp_sessions
                    .iter()
                    .find(|s| s.id == sid)
                    .map(|s| format!("RDP: {} — Remote Access Manager", s.title))
                    .unwrap_or_else(|| "RDP — Remote Access Manager".to_string()),
                DetachedTab::Ssh(sid) => self
                    .ssh_sessions
                    .iter()
                    .find(|s| s.id == sid)
                    .map(|s| format!("SSH: {} — Remote Access Manager", s.title))
                    .unwrap_or_else(|| "SSH — Remote Access Manager".to_string()),
                DetachedTab::Sftp(sid) => self
                    .sftp_sessions
                    .iter()
                    .find(|s| s.id == sid)
                    .map(|s| format!("SFTP: {} — Remote Access Manager", s.title))
                    .unwrap_or_else(|| "SFTP — Remote Access Manager".to_string()),
            };
        }
        self.title()
    }

    pub fn window_theme(&self, _id: iced::window::Id) -> Theme {
        self.theme()
    }

    pub fn view_window(&self, id: iced::window::Id) -> Element<'_, Message> {
        if let Some(&tab) = self.detached_windows.get(&id) {
            return self.view_detached_window(id, tab);
        }
        self.view()
    }

    fn view_detached_window(&self, win_id: iced::window::Id, tab: DetachedTab) -> Element<'_, Message> {
        let dark = self.config.dark_mode;
        let p = palette(dark);

        let content: Element<'_, Message> = match tab {
            DetachedTab::Rdp(sid) => {
                if let Some(s) = self.rdp_sessions.iter().find(|s| s.id == sid) {
                    let focused = self.focused_window == Some(win_id)
                        || (self.focused_window.is_none() && self.rdp_focused);
                    rdp_view::view_rdp_tab(s, focused, true, dark)
                } else {
                    container(text("Sessão RDP encerrada.").size(14).color(p.text_muted))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                }
            }
            DetachedTab::Ssh(sid) => {
                if let Some(s) = self.ssh_sessions.iter().find(|s| s.id == sid) {
                    ssh_view::view_ssh_tab(s, true, dark)
                } else {
                    container(text("Sessão SSH encerrada.").size(14).color(p.text_muted))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                }
            }
            DetachedTab::Sftp(sid) => {
                if let Some(s) = self.sftp_sessions.iter().find(|s| s.id == sid) {
                    sftp_view::view_sftp_tab(s, true, dark)
                } else {
                    container(text("Sessão SFTP encerrada.").size(14).color(p.text_muted))
                        .center_x(Length::Fill)
                        .center_y(Length::Fill)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                }
            }
        };

        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(opaque_main_bg(dark))
            .into()
    }

    fn view_detached_placeholder(&self, tab: DetachedTab, dark: bool) -> Element<'_, Message> {
        let p = palette(dark);
        let card = container(
            column![
                text("Aba aberta em janela separada")
                    .size(18)
                    .color(p.text_primary),
                text("Esta sessão está sendo exibida em uma janela independente para uso em múltiplas telas.")
                    .size(13)
                    .color(p.text_muted),
                row![
                    button(text("Focar Janela").size(13))
                        .padding([8, 16])
                        .style(primary_button(dark))
                        .on_press(Message::FocusDetachedTab(tab)),
                    button(text("↙ Voltar p/ Aba").size(13))
                        .padding([8, 16])
                        .style(secondary_button(dark))
                        .on_press(Message::ReattachTab(tab)),
                ]
                .spacing(10),
            ]
            .spacing(12)
            .max_width(480),
        )
        .padding(24)
        .style(card_style(dark));

        container(card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .into()
    }

    pub fn title(&self) -> String {
        match self.screen {
            Screen::Locked => "Remote Access Manager — Cofre Bloqueado".to_string(),
            Screen::Workspace => {
                if let Some(tokens) = &self.config.google_tokens {
                    format!("Remote Access Manager — {}", tokens.email)
                } else {
                    "Remote Access Manager".to_string()
                }
            }
        }
    }

    pub fn sync_active_theme(&self) {
        crate::theme::set_active_theme(crate::theme::ThemeAppearance {
            preset: self.config.resolved_theme_preset(),
            accent: self.config.accent_palette,
            has_background_image: self.background_image.is_some(),
            background_opacity: self.config.clamped_background_opacity(),
        });
    }

    pub fn theme(&self) -> Theme {
        crate::theme::iced_theme()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let runtime_events = iced::event::listen_with(|event, status, window| match event {
            iced::Event::Keyboard(kb) if status == iced::event::Status::Ignored => {
                Some(Message::KeyboardEvent(window, kb))
            }
            iced::Event::Window(iced::window::Event::Focused) => {
                Some(Message::WindowFocused(window))
            }
            iced::Event::Window(iced::window::Event::Unfocused) => {
                Some(Message::WindowUnfocused(window))
            }
            _ => None,
        });

        Subscription::batch([
            runtime_events,
            iced::window::close_requests().map(Message::WindowCloseRequested),
            iced::window::open_events().map(Message::WindowOpened),
            crate::tray::subscription().map(Message::TrayEvent),
        ])
    }

    pub fn default_scope(&self) -> StorageScope {
        if self.drive_vault.is_some() {
            StorageScope::Drive
        } else {
            StorageScope::Local
        }
    }

    pub fn vault_ref(&self, scope: StorageScope) -> Option<&Vault> {
        match scope {
            StorageScope::Local => Some(&self.local_vault),
            StorageScope::Drive => self.drive_vault.as_ref(),
        }
    }

    fn vault_mut(&mut self, scope: StorageScope) -> Option<&mut Vault> {
        match scope {
            StorageScope::Local => Some(&mut self.local_vault),
            StorageScope::Drive => self.drive_vault.as_mut(),
        }
    }

    pub fn find_connection(&self, id: Uuid) -> Option<(StorageScope, &ConnectionEntry)> {
        if let Some(dv) = &self.drive_vault {
            if let Some(c) = dv.connections.iter().find(|c| c.id == id) {
                return Some((StorageScope::Drive, c));
            }
        }
        self.local_vault
            .connections
            .iter()
            .find(|c| c.id == id)
            .map(|c| (StorageScope::Local, c))
    }

    pub fn find_folder(&self, id: Uuid) -> Option<(StorageScope, &Folder)> {
        if let Some(dv) = &self.drive_vault {
            if let Some(f) = dv.folders.iter().find(|f| f.id == id) {
                return Some((StorageScope::Drive, f));
            }
        }
        self.local_vault
            .folders
            .iter()
            .find(|f| f.id == id)
            .map(|f| (StorageScope::Local, f))
    }

    pub fn all_connections(&self) -> Vec<(StorageScope, &ConnectionEntry)> {
        let mut out = Vec::new();
        if let Some(dv) = &self.drive_vault {
            for c in &dv.connections {
                out.push((StorageScope::Drive, c));
            }
        }
        for c in &self.local_vault.connections {
            out.push((StorageScope::Local, c));
        }
        out
    }

    pub fn total_connection_count(&self) -> usize {
        self.local_vault.connections.len()
            + self
                .drive_vault
                .as_ref()
                .map_or(0, |v| v.connections.len())
    }

    fn set_status(&mut self, msg: impl Into<String>, is_error: bool) {
        let raw = msg.into();
        self.status_message = raw.split_whitespace().collect::<Vec<_>>().join(" ");
        self.status_is_error = is_error;
    }

    fn save_scope_async(&mut self, scope: StorageScope) -> Task<Message> {
        match scope {
            StorageScope::Local => {
                let Some(dk) = self.local_key.clone() else {
                    return Task::none();
                };
                let env = match encrypt_vault_with_key(&self.local_vault, &dk) {
                    Ok(e) => e,
                    Err(e) => {
                        self.set_status(format!("Erro ao criptografar cofre local: {e}"), true);
                        return Task::none();
                    }
                };
                self.local_envelope = Some(env.clone());
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let path = AppConfig::local_vault_path()?;
                            env.save_to_path(&path)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                        .map_err(|e| e.to_string())
                    },
                    Message::DiskSaveFinished,
                )
            }
            StorageScope::Drive => {
                let (Some(dv), Some(dk)) = (&self.drive_vault, self.drive_key.clone()) else {
                    return Task::none();
                };
                let env = match encrypt_vault_with_key(dv, &dk) {
                    Ok(e) => e,
                    Err(e) => {
                        self.set_status(format!("Erro ao criptografar cofre Drive: {e}"), true);
                        return Task::none();
                    }
                };
                self.drive_cache_envelope = Some(env.clone());
                let disk_task = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let path = AppConfig::drive_vault_cache_path()?;
                            env.save_to_path(&path)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                        .map_err(|e| e.to_string())
                    },
                    Message::DiskSaveFinished,
                );
                if self.config.auto_sync && self.config.google_tokens.is_some() && !self.sync_busy {
                    let sync_task = self.trigger_sync(SyncStrategy::Auto);
                    Task::batch([disk_task, sync_task])
                } else {
                    disk_task
                }
            }
        }
    }

    fn active_session_count(&self) -> usize {
        self.rdp_sessions.len() + self.ssh_sessions.len() + self.sftp_sessions.len()
    }

    fn persist_preferences_and_sync(&mut self, force_drive_push: bool) -> Task<Message> {
        let now = chrono::Utc::now();
        self.config.prefs_updated_at = Some(now);
        let _ = self.config.save();
        self.tray_available = crate::tray::set_tray_enabled(self.config.systray_enabled);

        if self.screen != Screen::Workspace {
            return Task::none();
        }

        let prefs = self.config.to_synced_preferences(now);
        let mut tasks = Vec::new();
        if self.local_key.is_some() {
            self.local_vault.set_preferences(prefs.clone());
            tasks.push(self.save_scope_async(StorageScope::Local));
        }
        if let Some(dv) = &mut self.drive_vault {
            dv.set_preferences(prefs);
            tasks.push(self.save_scope_async(StorageScope::Drive));
            if force_drive_push
                && self.config.google_tokens.is_some()
                && !self.config.auto_sync
                && !self.sync_busy
            {
                tasks.push(self.trigger_sync(SyncStrategy::Auto));
            }
        }
        if tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(tasks)
        }
    }

    fn reconcile_preferences_from_vaults(&mut self) -> Task<Message> {
        let vault_prefs = self
            .drive_vault
            .as_ref()
            .and_then(|v| v.preferences.clone())
            .or_else(|| self.local_vault.preferences.clone());

        if let Some(vp) = vault_prefs {
            let epoch = chrono::DateTime::<chrono::Utc>::UNIX_EPOCH;
            let should_apply = vp.updated_at > epoch
                && self
                    .config
                    .prefs_updated_at
                    .is_none_or(|local_ts| vp.updated_at >= local_ts);
            if should_apply {
                self.config.apply_synced_preferences(&vp);
                let _ = self.config.save();
                self.sync_active_theme();
                self.tray_available = crate::tray::set_tray_enabled(self.config.systray_enabled);
                return Task::none();
            }
        }

        if let Some(local_ts) = self.config.prefs_updated_at {
            let needs_push_to_drive = self
                .drive_vault
                .as_ref()
                .is_some_and(|dv| dv.preferences.as_ref().is_none_or(|p| local_ts > p.updated_at));
            if needs_push_to_drive {
                let prefs = self.config.to_synced_preferences(local_ts);
                if let Some(dv) = &mut self.drive_vault {
                    dv.set_preferences(prefs);
                }
                return self.save_scope_async(StorageScope::Drive);
            }
        }
        Task::none()
    }

    fn minimize_to_tray(&mut self) -> Task<Message> {
        if !self.config.systray_enabled {
            self.config.systray_enabled = true;
            let _ = self.config.save();
        }
        self.tray_available = crate::tray::set_tray_enabled(true);
        if !self.tray_available {
            self.set_status(
                "Bandeja do sistema (Systray) indisponível neste ambiente gráfico.",
                true,
            );
            return Task::none();
        }

        self.close_prompt = None;
        for s in &mut self.ssh_sessions {
            s.cache.clear();
        }

        if let Some(win_id) = self.main_window_id.take() {
            if self.focused_window == Some(win_id) {
                self.focused_window = None;
            }
            iced::window::close(win_id)
        } else {
            Task::none()
        }
    }

    fn restore_from_tray(&mut self) -> Task<Message> {
        if let Some(id) = self.main_window_id {
            return Task::batch([iced::window::minimize(id, false), iced::window::gain_focus(id)]);
        }
        let (win_id, open_task) = iced::window::open(crate::icon::main_window_settings());
        self.main_window_id = Some(win_id);
        open_task.discard()
    }

    fn disconnect_all_sessions(&mut self) {
        for s in &self.rdp_sessions {
            if let Some(tx) = &s.cmd_tx {
                let _ = tx.send(RdpCommand::Disconnect);
            }
            if let Some(h) = &s.task_handle {
                h.abort();
            }
        }
        for s in &self.ssh_sessions {
            if let Some(tx) = &s.cmd_tx {
                let _ = tx.send(SshCommand::Disconnect);
            }
            if let Some(h) = &s.task_handle {
                h.abort();
            }
        }
        for s in &self.sftp_sessions {
            if let Some(h) = &s.handle {
                h.disconnect();
            }
        }
        self.rdp_sessions.clear();
        self.ssh_sessions.clear();
        self.sftp_sessions.clear();
        self.rdp_focused = false;
        self.terminal_focused = false;
    }

    fn shutdown_and_exit(&mut self) -> Task<Message> {
        self.pending_exit_after_sync = false;
        self.close_prompt = None;
        self.detached_windows.clear();
        self.disconnect_all_sessions();
        let _ = crate::tray::set_tray_enabled(false);
        iced::exit()
    }

    fn trigger_sync(&mut self, strategy: SyncStrategy) -> Task<Message> {
        if self.config.google_tokens.is_none() {
            self.set_status("Conecte uma conta Gmail primeiro.", true);
            return Task::none();
        }
        let (Some(dv), Some(dk)) = (self.drive_vault.clone(), self.drive_key.clone()) else {
            // If Drive vault wasn't pulled/unlocked yet, pull it now
            self.sync_busy = true;
            let cfg = self.config.clone();
            return Task::perform(
                async move {
                    cloud::pull_remote_envelope(&cfg)
                        .await
                        .map_err(|e| e.to_string())
                },
                Message::DriveEnvelopePulledInWorkspace,
            );
        };
        self.sync_busy = true;
        self.set_status("Sincronizando cofre com o Google Drive...", false);
        let cfg = self.config.clone();
        let pw = self.master_password.clone();
        Task::perform(
            async move {
                cloud::sync_vault(&cfg, &dv, &dk, &pw, strategy)
                    .await
                    .map_err(|e| e.to_string())
            },
            Message::SyncFinished,
        )
    }

    fn launch_rdp_external(&mut self, conn: ConnectionEntry) -> Task<Message> {
        match rdp::launch_rdp(&conn, &self.config.custom_rdp_binary) {
            Ok(launched) => {
                self.set_status(launched.status_message, false);
                #[cfg(not(target_os = "windows"))]
                if let Some(monitor) = launched.monitor {
                    return Task::perform(
                        async move {
                            tokio::task::spawn_blocking(move || rdp::wait_rdp_monitor(monitor))
                                .await
                                .ok()
                                .flatten()
                        },
                        Message::RdpMonitorDone,
                    );
                }
            }
            Err(e) => self.set_status(e.to_string(), true),
        }
        Task::none()
    }

    fn launch_rdp_now(&mut self, mut conn: ConnectionEntry, save_history: bool) -> Task<Message> {
        let mut sync_task = Task::none();
        if save_history {
            if let Some((scope, _)) = self.find_connection(conn.id) {
                if let Some(v) = self.vault_mut(scope) {
                    v.mark_connected(conn.id);
                }
                sync_task = self.save_scope_async(scope);
            }
        }

        if conn.name.trim().is_empty() {
            conn.name = conn.host.trim().to_string();
        }
        let session_id = Uuid::new_v4();
        let req_w = u16::try_from(conn.rdp.width.max(640)).unwrap_or(1280);
        let req_h = u16::try_from(conn.rdp.height.max(480)).unwrap_or(720);
        let (init_w, init_h) = rdp_client::clamp_even_resolution(req_w, req_h);
        let address = rdp::format_rdp_target(&conn.host, conn.port);
        let title = conn.name.clone();

        let stream = rdp_client::spawn_rdp_stream(conn.clone(), init_w, init_h);
        let (stream_task, handle) =
            Task::run(stream, move |evt| Message::RdpStreamEvent(session_id, evt)).abortable();

        self.rdp_sessions.push(RdpSessionState {
            id: session_id,
            connection: conn,
            title,
            address: address.clone(),
            status: RdpStatus::Connecting(format!("Conectando em {address}...")),
            desktop_width: init_w,
            desktop_height: init_h,
            viewport_size: (init_w, init_h),
            frame_strips: Vec::new(),
            cmd_tx: None,
            task_handle: Some(handle),
            pressed_unicode: HashMap::new(),
        });
        self.active_tab = TabKind::Rdp(session_id);
        self.rdp_focused = true;
        self.terminal_focused = false;
        self.set_status(format!("Conectando RDP em {address}..."), false);
        Task::batch([sync_task, stream_task])
    }

    fn launch_connection(&mut self, mut conn: ConnectionEntry, save_history: bool) -> Task<Message> {
        if conn.protocol == Protocol::Rdp {
            if conn.host.trim().is_empty() {
                self.set_status("Informe o host/IP para conectar via RDP.", true);
                return Task::none();
            }
            if conn.username.trim().is_empty() || conn.password.is_empty() {
                let saved_scope = if save_history {
                    self.find_connection(conn.id).map(|(s, _)| s)
                } else {
                    None
                };
                let username = conn.username.clone();
                let domain = conn.rdp.domain.clone();
                let password = conn.password.clone();
                let initial_id = if username.trim().is_empty() {
                    rdp_prompt::RDP_PROMPT_USER_ID
                } else {
                    rdp_prompt::RDP_PROMPT_PASS_ID
                };
                self.rdp_prompt = Some(RdpPromptState {
                    connection: conn,
                    save_history,
                    saved_scope,
                    username,
                    domain,
                    password,
                    show_password: false,
                    save_credentials: false,
                    error: None,
                });
                return iced::widget::operation::focus(iced::widget::Id::new(initial_id));
            }
            return self.launch_rdp_now(conn, save_history);
        }

        let mut sync_task = Task::none();
        if save_history {
            if let Some((scope, _)) = self.find_connection(conn.id) {
                if let Some(v) = self.vault_mut(scope) {
                    v.mark_connected(conn.id);
                }
                sync_task = self.save_scope_async(scope);
            }
        }

        match conn.protocol {
            Protocol::Rdp => unreachable!(),
            Protocol::Vnc => {
                match vnc::launch_vnc(&conn, &self.config.custom_vnc_binary) {
                    Ok(msg) => self.set_status(msg, false),
                    Err(e) => self.set_status(e.to_string(), true),
                }
                sync_task
            }
            Protocol::Ssh => {
                if conn.host.trim().is_empty() || conn.username.trim().is_empty() {
                    self.set_status("Informe host e usuário para conectar via SSH.", true);
                    return sync_task;
                }
                if conn.name.trim().is_empty() {
                    conn.name = conn.host.clone();
                }
                let session_id = Uuid::new_v4();
                let cols = conn.ssh.term_cols.max(80);
                let rows = conn.ssh.term_rows.max(24);
                let parser = vt100::Parser::new(
                    NonZeroU16::new(rows).unwrap(),
                    NonZeroU16::new(cols).unwrap(),
                    2000,
                );
                let address = conn.display_address();
                let title = conn.name.clone();
                let stream = spawn_ssh_stream(conn.clone(), cols, rows);
                let (stream_task, handle) =
                    Task::run(stream, move |evt| Message::SshStreamEvent(session_id, evt))
                        .abortable();

                self.ssh_sessions.push(SshSessionState {
                    id: session_id,
                    connection: conn,
                    title,
                    address,
                    status: SshStatus::Connecting,
                    parser,
                    cols,
                    rows,
                    font_size: 14.0,
                    cmd_tx: None,
                    task_handle: Some(handle),
                    server_fingerprint: None,
                    selection: None,
                    selecting: false,
                    osc52: Osc52Scanner::new(),
                    cache: canvas::Cache::new(),
                });
                self.active_tab = TabKind::Ssh(session_id);
                self.terminal_focused = true;
                self.rdp_focused = false;
                self.set_status("Conectando sessão SSH...", false);
                Task::batch([sync_task, stream_task])
            }
            Protocol::Sftp => {
                if conn.host.trim().is_empty() || conn.username.trim().is_empty() {
                    self.set_status("Informe host e usuário para conectar via SFTP.", true);
                    return sync_task;
                }
                if conn.name.trim().is_empty() {
                    conn.name = conn.host.clone();
                }
                let session_id = Uuid::new_v4();
                let address = conn.display_address();
                let title = conn.name.clone();
                self.sftp_sessions.push(SftpSessionState {
                    id: session_id,
                    title,
                    address,
                    current_path: ".".to_string(),
                    path_input: ".".to_string(),
                    new_dir_name: String::new(),
                    entries: Vec::new(),
                    handle: None,
                    busy: true,
                    status_text: "Conectando SFTP...".to_string(),
                });
                self.active_tab = TabKind::Sftp(session_id);
                self.terminal_focused = false;
                self.rdp_focused = false;

                let sftp_task = Task::perform(
                    async move {
                        crate::protocols::sftp::SftpHandle::connect(conn)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |res| Message::SftpConnected(session_id, res),
                );
                Task::batch([sync_task, sftp_task])
            }
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            // Lock Screen & Async Unlock
            Message::MasterPasswordChanged(s) => {
                self.lock_password_input = s;
                Task::none()
            }
            Message::ConfirmPasswordChanged(s) => {
                self.lock_confirm_input = s;
                Task::none()
            }
            Message::ToggleLockOAuthSetup => {
                self.lock_show_oauth_setup = !self.lock_show_oauth_setup;
                Task::none()
            }
            Message::LockClientIdChanged(s) => {
                self.config.google_client_id = s;
                let _ = self.config.save();
                Task::none()
            }
            Message::LockClientSecretChanged(s) => {
                self.config.google_client_secret = s;
                let _ = self.config.save();
                Task::none()
            }
            Message::RemoteVaultChecked(res) => {
                self.sync_busy = false;
                match res {
                    Ok((env_opt, tokens)) => {
                        self.config.google_tokens = Some(tokens.clone());
                        let _ = self.config.save();
                        self.remote_envelope = env_opt;
                        if self.remote_envelope.is_some() && self.local_envelope.is_none() {
                            self.set_status(
                                format!(
                                    "Cofre encontrado no Google Drive ({})! Digite sua senha mestra para desbloquear.",
                                    tokens.email
                                ),
                                false,
                            );
                        } else if self.remote_envelope.is_some() {
                            self.set_status(
                                format!(
                                    "Conta {} verificada. Cofre disponível no Drive.",
                                    tokens.email
                                ),
                                false,
                            );
                        } else {
                            self.set_status(
                                format!(
                                    "Conectado ao Gmail ({}). Nenhum cofre existente no Drive ainda.",
                                    tokens.email
                                ),
                                false,
                            );
                        }
                    }
                    Err(err) => {
                        self.set_status(format!("Aviso Drive: {err}"), true);
                    }
                }
                Task::none()
            }
            Message::UnlockVaultSubmit => {
                if self.unlock_busy {
                    return Task::none();
                }
                if self.lock_password_input.is_empty() {
                    self.set_status("Digite a senha mestra.", true);
                    return Task::none();
                }

                let local_env = self.local_envelope.clone();
                let drive_env = pick_newest_envelope(
                    self.remote_envelope.clone(),
                    self.drive_cache_envelope.clone(),
                );
                if local_env.is_none() && drive_env.is_none() {
                    self.set_status("Nenhum cofre encontrado. Crie um novo cofre abaixo.", true);
                    return Task::none();
                }

                let pw = self.lock_password_input.clone();
                let legacy = self.legacy_vault_loaded;
                let has_google = self.config.google_tokens.is_some();
                self.unlock_busy = true;
                self.set_status("Descriptografando cofre...", false);

                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            unlock_vaults_blocking(pw, local_env, drive_env, legacy, has_google)
                        })
                        .await
                        .map_err(|e| e.to_string())?
                    },
                    Message::UnlockFinished,
                )
            }
            Message::CreateVaultSubmit => {
                if self.unlock_busy {
                    return Task::none();
                }
                if self.lock_password_input.len() < 8 {
                    self.set_status("A senha mestra deve ter pelo menos 8 caracteres.", true);
                    return Task::none();
                }
                if self.lock_password_input != self.lock_confirm_input {
                    self.set_status("As senhas mestras não coincidem.", true);
                    return Task::none();
                }
                let pw = self.lock_password_input.clone();
                let has_google = self.config.google_tokens.is_some();
                self.unlock_busy = true;
                self.set_status("Criando cofre criptografado...", false);

                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let local_vault = Vault::new();
                            let local_key = DerivedVaultKey::derive_new(&pw)?;
                            let local_env = encrypt_vault_with_key(&local_vault, &local_key)?;
                            local_env.save_to_path(&AppConfig::local_vault_path()?)?;

                            let (drive_vault, drive_key) = if has_google {
                                let dv = Vault::new();
                                let dk = DerivedVaultKey::derive_new(&pw)?;
                                let denv = encrypt_vault_with_key(&dv, &dk)?;
                                denv.save_to_path(&AppConfig::drive_vault_cache_path()?)?;
                                (Some(dv), Some(dk))
                            } else {
                                (None, None)
                            };

                            Ok(UnlockOutcome {
                                local_vault,
                                local_key,
                                drive_vault,
                                drive_key,
                                drive_needs_password: false,
                                master_password: pw,
                            })
                        })
                        .await
                        .map_err(|e| e.to_string())?
                        .map_err(|e: anyhow::Error| e.to_string())
                    },
                    Message::UnlockFinished,
                )
            }
            Message::UnlockFinished(res) => {
                self.unlock_busy = false;
                match res {
                    Ok(out) => {
                        self.master_password = out.master_password;
                        self.lock_password_input.clear();
                        self.lock_confirm_input.clear();
                        self.local_vault = out.local_vault;
                        self.local_key = Some(out.local_key);
                        self.drive_vault = out.drive_vault;
                        self.drive_key = out.drive_key;
                        self.import_scope = self.default_scope();
                        self.new_folder_scope = self.default_scope();
                        self.screen = Screen::Workspace;
                        self.active_tab = TabKind::Dashboard;

                        let total = self.total_connection_count();
                        if out.drive_needs_password {
                            self.set_status(
                                "Cofre local aberto. Digite a senha mestra do Google Drive na barra lateral para abrir suas conexões da nuvem.",
                                false,
                            );
                        } else {
                            self.set_status(
                                format!("Cofre desbloqueado ({total} conexões)."),
                                false,
                            );
                        }

                        let mut tasks = vec![self.save_scope_async(StorageScope::Local)];
                        let pref_task = self.reconcile_preferences_from_vaults();
                        tasks.push(pref_task);
                        if !out.drive_needs_password
                            && self.config.google_tokens.is_some()
                            && (self.drive_vault.is_none() || self.config.auto_sync)
                        {
                            tasks.push(self.trigger_sync(SyncStrategy::Auto));
                        }
                        Task::batch(tasks)
                    }
                    Err(e) => {
                        self.set_status(e, true);
                        Task::none()
                    }
                }
            }

            // Drive Unlock inside Workspace (when Drive has a different master password)
            Message::DriveUnlockPasswordChanged(s) => {
                self.drive_unlock_password = s;
                Task::none()
            }
            Message::SubmitDriveUnlockPassword => {
                if self.drive_unlock_password.is_empty() {
                    self.set_status("Digite a senha mestra do cofre do Google Drive.", true);
                    return Task::none();
                }
                let Some(env) = pick_newest_envelope(
                    self.remote_envelope.clone(),
                    self.drive_cache_envelope.clone(),
                ) else {
                    return Task::none();
                };
                let pw = self.drive_unlock_password.clone();
                self.sync_busy = true;
                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || decrypt_vault_and_key(&env, &pw))
                            .await
                            .map_err(|e| e.to_string())?
                            .map_err(|e| e.to_string())
                    },
                    Message::DriveVaultDecrypted,
                )
            }
            Message::DriveVaultDecrypted(res) => {
                self.sync_busy = false;
                match res {
                    Ok((vault, key)) => {
                        let count = vault.connections.len();
                        self.drive_unlock_password.clear();
                        self.drive_vault = Some(vault);
                        self.drive_key = Some(key);
                        self.import_scope = StorageScope::Drive;
                        self.set_status(
                            format!(
                                "Google Drive desbloqueado ({count} conexões)! Seus dados locais continuam separados na pasta Local."
                            ),
                            false,
                        );
                        let pref_task = self.reconcile_preferences_from_vaults();
                        let save_task = self.save_scope_async(StorageScope::Drive);
                        Task::batch([pref_task, save_task])
                    }
                    Err(e) => {
                        self.set_status(format!("Falha ao desbloquear Drive: {e}"), true);
                        Task::none()
                    }
                }
            }
            Message::DriveVaultInitialized(res) => {
                self.sync_busy = false;
                match res {
                    Ok((vault, key)) => {
                        self.drive_vault = Some(vault);
                        self.drive_key = Some(key);
                        self.import_scope = StorageScope::Drive;
                        let pref_task = self.reconcile_preferences_from_vaults();
                        let push_task = self.trigger_sync(SyncStrategy::ForcePush);
                        Task::batch([pref_task, push_task])
                    }
                    Err(e) => {
                        self.set_status(format!("Erro ao inicializar cofre Drive: {e}"), true);
                        Task::none()
                    }
                }
            }
            Message::DriveEnvelopePulledInWorkspace(res) => {
                self.sync_busy = false;
                match res {
                    Ok((Some(env), tokens)) => {
                        self.config.google_tokens = Some(tokens.clone());
                        let _ = self.config.save();
                        self.remote_envelope = Some(env.clone());
                        let pw = self.master_password.clone();
                        self.sync_busy = true;
                        self.set_status("Carregando conexões do Google Drive...", false);
                        return Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    decrypt_vault_and_key(&env, &pw)
                                })
                                .await
                                .map_err(|e| e.to_string())?
                                .map_err(|e| e.to_string())
                            },
                            Message::DriveVaultDecrypted,
                        );
                    }
                    Ok((None, tokens)) => {
                        self.config.google_tokens = Some(tokens);
                        let _ = self.config.save();
                        let pw = self.master_password.clone();
                        self.sync_busy = true;
                        return Task::perform(
                            async move {
                                tokio::task::spawn_blocking(move || {
                                    let dv = Vault::new();
                                    let dk = DerivedVaultKey::derive_new(&pw)?;
                                    Ok((dv, dk))
                                })
                                .await
                                .map_err(|e| e.to_string())?
                                .map_err(|e: anyhow::Error| e.to_string())
                            },
                            Message::DriveVaultInitialized,
                        );
                    }
                    Err(e) => {
                        self.set_status(format!("Erro ao consultar Google Drive: {e}"), true);
                    }
                }
                Task::none()
            }
            Message::DiskSaveFinished(res) => {
                if let Err(e) = res {
                    self.set_status(format!("Erro ao salvar arquivo local: {e}"), true);
                }
                Task::none()
            }

            // Google Auth & Drive Sync
            Message::GoogleSignIn => {
                let client_id = self.config.effective_client_id();
                let client_secret = self.config.effective_client_secret();
                if client_id.is_empty() {
                    self.lock_show_oauth_setup = true;
                    self.set_status(
                        "Informe o Google OAuth Client ID antes de entrar com o Gmail.",
                        true,
                    );
                    return Task::none();
                }
                self.auth_busy = true;
                self.set_status("Abrindo navegador para login com o Gmail...", false);
                Task::perform(
                    async move {
                        google_auth::sign_in_with_google(&client_id, &client_secret)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    Message::GoogleSignInFinished,
                )
            }
            Message::GoogleSignInFinished(res) => {
                self.auth_busy = false;
                match res {
                    Ok(tokens) => {
                        let email = tokens.email.clone();
                        self.config.google_tokens = Some(tokens);
                        let _ = self.config.save();
                        self.set_status(
                            format!("Gmail {email} conectado! Carregando Google Drive..."),
                            false,
                        );
                        let cfg = self.config.clone();
                        self.sync_busy = true;
                        if self.screen == Screen::Locked {
                            return Task::perform(
                                async move {
                                    cloud::pull_remote_envelope(&cfg)
                                        .await
                                        .map_err(|e| e.to_string())
                                },
                                Message::RemoteVaultChecked,
                            );
                        } else {
                            return Task::perform(
                                async move {
                                    cloud::pull_remote_envelope(&cfg)
                                        .await
                                        .map_err(|e| e.to_string())
                                },
                                Message::DriveEnvelopePulledInWorkspace,
                            );
                        }
                    }
                    Err(e) => {
                        self.set_status(format!("Erro no login Google: {e}"), true);
                    }
                }
                Task::none()
            }
            Message::GoogleSignOut => {
                self.config.google_tokens = None;
                self.config.last_sync_at = None;
                self.remote_envelope = None;
                self.drive_cache_envelope = None;
                self.drive_vault = None;
                self.drive_key = None;
                self.drive_unlock_password.clear();
                self.import_scope = StorageScope::Local;
                let _ = self.config.save();
                if let Ok(path) = AppConfig::drive_vault_cache_path() {
                    let _ = std::fs::remove_file(path);
                }
                self.set_status(
                    "Conta Gmail desconectada. Suas conexões locais permanecem salvas.",
                    false,
                );
                Task::none()
            }
            Message::SyncNow => self.trigger_sync(SyncStrategy::Auto),
            Message::ForcePushDrive => self.trigger_sync(SyncStrategy::ForcePush),
            Message::ForcePullDrive => self.trigger_sync(SyncStrategy::ForcePull),
            Message::SyncFinished(res) => {
                self.sync_busy = false;
                let mut tasks = Vec::new();
                match res {
                    Ok(outcome) => {
                        self.config.google_tokens = Some(outcome.updated_tokens);
                        self.config.last_sync_at = Some(chrono::Utc::now());
                        let _ = self.config.save();
                        self.drive_vault = Some(outcome.vault);
                        self.drive_key = Some(outcome.derived_key);
                        self.drive_cache_envelope = Some(outcome.envelope);
                        self.set_status(outcome.message, false);
                        tasks.push(self.reconcile_preferences_from_vaults());
                    }
                    Err(e) => {
                        self.set_status(format!("Erro na sincronização Drive: {e}"), true);
                    }
                }
                if self.pending_exit_after_sync {
                    return self.shutdown_and_exit();
                }
                if tasks.is_empty() {
                    Task::none()
                } else {
                    Task::batch(tasks)
                }
            }

            // Navigation & Lock
            Message::SelectTab(tab) => {
                self.active_tab = tab;
                self.terminal_focused = matches!(tab, TabKind::Ssh(_));
                self.rdp_focused = matches!(tab, TabKind::Rdp(_));
                Task::none()
            }
            Message::LockVault => {
                let detached_ids: Vec<iced::window::Id> =
                    self.detached_windows.drain().map(|(wid, _)| wid).collect();
                self.disconnect_all_sessions();
                self.connection_form = None;
                self.folder_form = None;
                self.quick_move_host = None;
                self.quick_rename_host = None;
                self.confirm_delete = None;
                self.rdp_prompt = None;
                self.close_prompt = None;
                self.pending_exit_after_sync = false;
                self.selected_connection_id = None;
                self.last_host_click = None;
                self.detail_show_password = false;
                self.master_password.clear();
                self.drive_unlock_password.clear();
                self.local_vault = Vault::new();
                self.local_key = None;
                self.drive_vault = None;
                self.drive_key = None;
                self.screen = Screen::Locked;
                self.terminal_focused = false;
                self.set_status("Cofre bloqueado.", false);
                if detached_ids.is_empty() {
                    Task::none()
                } else {
                    Task::batch(detached_ids.into_iter().map(iced::window::close))
                }
            }

            // Sidebar & Sections & Folders
            Message::SearchChanged(q) => {
                self.search_query = q;
                Task::none()
            }
            Message::SetProtocolFilter(f) => {
                self.protocol_filter = f;
                Task::none()
            }
            Message::ToggleOrganizeMode => {
                self.organize_mode = !self.organize_mode;
                Task::none()
            }
            Message::ToggleDriveSection => {
                self.drive_section_expanded = !self.drive_section_expanded;
                Task::none()
            }
            Message::ToggleLocalSection => {
                self.local_section_expanded = !self.local_section_expanded;
                Task::none()
            }
            Message::ToggleFolder(id) => {
                if let Some((scope, _)) = self.find_folder(id) {
                    if let Some(v) = self.vault_mut(scope) {
                        v.toggle_folder_expanded(id);
                    }
                }
                Task::none()
            }
            Message::StartNewFolder(scope) => {
                self.creating_folder = true;
                self.new_folder_scope = scope;
                self.new_folder_parent_id = None;
                self.new_folder_name.clear();
                Task::none()
            }
            Message::StartNewSubfolder(parent_id) => {
                if let Some((scope, _)) = self.find_folder(parent_id) {
                    if let Some(v) = self.vault_mut(scope) {
                        if let Some(f) = v.folders.iter_mut().find(|f| f.id == parent_id) {
                            f.expanded = true;
                        }
                    }
                    self.creating_folder = true;
                    self.new_folder_scope = scope;
                    self.new_folder_parent_id = Some(parent_id);
                    self.new_folder_name.clear();
                }
                Task::none()
            }
            Message::NewFolderNameChanged(name) => {
                self.new_folder_name = name;
                Task::none()
            }
            Message::ConfirmNewFolder => {
                let name = self.new_folder_name.trim().to_string();
                let scope = self.new_folder_scope;
                let parent_id = self.new_folder_parent_id;
                self.creating_folder = false;
                self.new_folder_parent_id = None;
                self.new_folder_name.clear();
                if !name.is_empty() {
                    if let Some(v) = self.vault_mut(scope) {
                        v.add_folder(name.clone(), parent_id);
                        self.set_status(
                            format!("Pasta '{name}' criada em {}.", scope.short_badge()),
                            false,
                        );
                        return self.save_scope_async(scope);
                    }
                }
                Task::none()
            }
            Message::CancelNewFolder => {
                self.creating_folder = false;
                self.new_folder_parent_id = None;
                self.new_folder_name.clear();
                Task::none()
            }
            Message::ToggleFavorite(id) => {
                if let Some((scope, _)) = self.find_connection(id) {
                    if let Some(v) = self.vault_mut(scope) {
                        v.toggle_favorite(id);
                    }
                    return self.save_scope_async(scope);
                }
                Task::none()
            }

            // Folder Editor & Tree Management
            Message::OpenFolderForm(id) => {
                if let Some((scope, folder)) = self.find_folder(id) {
                    let state = FolderFormState {
                        id: folder.id,
                        scope,
                        name: folder.name.clone(),
                        parent_id: folder.parent_id,
                        new_subfolder_name: String::new(),
                        confirm_delete_all: false,
                    };
                    self.connection_form = None;
                    self.folder_form = Some(state);
                    self.terminal_focused = false;
                }
                Task::none()
            }
            Message::CancelFolderForm => {
                self.folder_form = None;
                Task::none()
            }
            Message::FolderFormNameChanged(v) => {
                if let Some(f) = &mut self.folder_form {
                    f.name = v;
                }
                Task::none()
            }
            Message::FolderFormParentChanged(pid) => {
                if let Some(f) = &mut self.folder_form {
                    f.parent_id = pid;
                }
                Task::none()
            }
            Message::FolderFormSubfolderNameChanged(v) => {
                if let Some(f) = &mut self.folder_form {
                    f.new_subfolder_name = v;
                }
                Task::none()
            }
            Message::FolderFormCreateSubfolder => {
                let Some(f) = &mut self.folder_form else {
                    return Task::none();
                };
                let sub_name = f.new_subfolder_name.trim().to_string();
                let parent_id = f.id;
                let scope = f.scope;
                f.new_subfolder_name.clear();
                if sub_name.is_empty() {
                    return Task::none();
                }
                if let Some(v) = self.vault_mut(scope) {
                    if let Some(parent) = v.folders.iter_mut().find(|pf| pf.id == parent_id) {
                        parent.expanded = true;
                    }
                    v.add_folder(sub_name.clone(), Some(parent_id));
                    self.set_status(format!("Subpasta '{sub_name}' criada."), false);
                    return self.save_scope_async(scope);
                }
                Task::none()
            }
            Message::FolderFormAskDeleteAll => {
                if let Some(f) = &mut self.folder_form {
                    f.confirm_delete_all = true;
                }
                Task::none()
            }
            Message::FolderFormCancelDeleteAll => {
                if let Some(f) = &mut self.folder_form {
                    f.confirm_delete_all = false;
                }
                Task::none()
            }
            Message::SaveFolderForm => {
                let Some(form) = self.folder_form.clone() else {
                    return Task::none();
                };
                if form.name.trim().is_empty() {
                    self.set_status("O nome da pasta não pode ficar vazio.", true);
                    return Task::none();
                }
                let Some(v) = self.vault_mut(form.scope) else {
                    return Task::none();
                };
                if let Err(e) = v.move_folder(form.id, form.parent_id) {
                    self.set_status(e, true);
                    return Task::none();
                }
                v.rename_folder(form.id, &form.name);
                self.folder_form = None;
                self.set_status(format!("Pasta '{}' atualizada.", form.name.trim()), false);
                self.save_scope_async(form.scope)
            }
            Message::DeleteFolderKeepChildren(id) => {
                if let Some((scope, _)) = self.find_folder(id) {
                    if let Some(v) = self.vault_mut(scope) {
                        let (df, _) = v.delete_folder_with_contents(id, false);
                        if df > 0 {
                            self.folder_form = None;
                            self.set_status(
                                "Pasta removida (subpastas e hosts movidos para o nível superior).",
                                false,
                            );
                            return self.save_scope_async(scope);
                        }
                    }
                }
                Task::none()
            }
            Message::DeleteFolderWithContents(id) => {
                if let Some((scope, _)) = self.find_folder(id) {
                    if let Some(v) = self.vault_mut(scope) {
                        let (df, dc) = v.delete_folder_with_contents(id, true);
                        if df > 0 || dc > 0 {
                            self.folder_form = None;
                            if let Some(sel) = self.selected_connection_id {
                                if self.find_connection(sel).is_none() {
                                    self.selected_connection_id = None;
                                    if self.active_tab == TabKind::HostDetails {
                                        self.active_tab = TabKind::Dashboard;
                                    }
                                }
                            }
                            self.set_status(
                                format!("Excluído: {df} pasta(s) e {dc} host(s)."),
                                false,
                            );
                            return self.save_scope_async(scope);
                        }
                    }
                }
                Task::none()
            }

            // Move & Quick Rename / Safe Delete
            Message::MoveConnectionToScope(conn_id, target_scope) => {
                let Some((src_scope, conn)) = self.find_connection(conn_id) else {
                    return Task::none();
                };
                if src_scope == target_scope {
                    return Task::none();
                }
                if target_scope == StorageScope::Drive && self.drive_vault.is_none() {
                    self.set_status(
                        "Conecte e desbloqueie o Google Drive antes de mover hosts para a nuvem.",
                        true,
                    );
                    return Task::none();
                }
                let mut moved = conn.clone();
                moved.folder_id = None;
                let name = moved.name.clone();
                if let Some(src_v) = self.vault_mut(src_scope) {
                    src_v.delete_connection(conn_id);
                }
                if let Some(dst_v) = self.vault_mut(target_scope) {
                    dst_v.upsert_connection(moved);
                }
                self.set_status(
                    format!("Host '{name}' movido para {}.", target_scope.label()),
                    false,
                );
                Task::batch([
                    self.save_scope_async(src_scope),
                    self.save_scope_async(target_scope),
                ])
            }
            Message::StartQuickMoveHost(conn_id) => {
                if let Some((scope, conn)) = self.find_connection(conn_id) {
                    let state = QuickMoveHostState {
                        conn_id,
                        conn_name: conn.name.clone(),
                        source_scope: scope,
                        target_scope: scope,
                        target_folder_id: conn.folder_id,
                    };
                    self.quick_rename_host = None;
                    self.confirm_delete = None;
                    self.quick_move_host = Some(state);
                    self.terminal_focused = false;
                }
                Task::none()
            }
            Message::QuickMoveHostScopeChanged(new_scope) => {
                if let Some(m) = &mut self.quick_move_host {
                    if new_scope == StorageScope::Drive && self.drive_vault.is_none() {
                        self.set_status("Google Drive não está conectado/desbloqueado.", true);
                        return Task::none();
                    }
                    if m.target_scope != new_scope {
                        m.target_scope = new_scope;
                        m.target_folder_id = None;
                    }
                }
                Task::none()
            }
            Message::QuickMoveHostTargetChanged(fid) => {
                if let Some(m) = &mut self.quick_move_host {
                    m.target_folder_id = fid;
                }
                Task::none()
            }
            Message::ConfirmQuickMoveHost => {
                let Some(m) = self.quick_move_host.take() else {
                    return Task::none();
                };
                if m.source_scope == m.target_scope {
                    if let Some(v) = self.vault_mut(m.target_scope) {
                        if v.move_connection(m.conn_id, m.target_folder_id) {
                            if let Some(fid) = m.target_folder_id {
                                if let Some(f) = v.folders.iter_mut().find(|f| f.id == fid) {
                                    f.expanded = true;
                                }
                            }
                            self.set_status(format!("Host '{}' movido.", m.conn_name), false);
                            return self.save_scope_async(m.target_scope);
                        }
                    }
                } else if let Some((_, existing)) = self.find_connection(m.conn_id) {
                    let mut entry = existing.clone();
                    entry.folder_id = m.target_folder_id;
                    if let Some(src_v) = self.vault_mut(m.source_scope) {
                        src_v.delete_connection(m.conn_id);
                    }
                    if let Some(dst_v) = self.vault_mut(m.target_scope) {
                        if let Some(fid) = m.target_folder_id {
                            if let Some(f) = dst_v.folders.iter_mut().find(|f| f.id == fid) {
                                f.expanded = true;
                            }
                        }
                        dst_v.upsert_connection(entry);
                    }
                    self.set_status(
                        format!(
                            "Host '{}' movido para {}.",
                            m.conn_name,
                            m.target_scope.label()
                        ),
                        false,
                    );
                    return Task::batch([
                        self.save_scope_async(m.source_scope),
                        self.save_scope_async(m.target_scope),
                    ]);
                }
                Task::none()
            }
            Message::CancelQuickMoveHost => {
                self.quick_move_host = None;
                Task::none()
            }
            Message::StartQuickRenameHost(conn_id) => {
                if let Some((_, conn)) = self.find_connection(conn_id) {
                    let state = QuickRenameHostState {
                        conn_id,
                        name: conn.name.clone(),
                    };
                    self.quick_move_host = None;
                    self.confirm_delete = None;
                    self.quick_rename_host = Some(state);
                    self.terminal_focused = false;
                }
                Task::none()
            }
            Message::QuickRenameHostChanged(v) => {
                if let Some(r) = &mut self.quick_rename_host {
                    r.name = v;
                }
                Task::none()
            }
            Message::ConfirmQuickRenameHost => {
                if let Some(r) = self.quick_rename_host.take() {
                    let trimmed = r.name.trim().to_string();
                    if trimmed.is_empty() {
                        self.set_status("O nome do host não pode ficar vazio.", true);
                        return Task::none();
                    }
                    if let Some((scope, _)) = self.find_connection(r.conn_id) {
                        if let Some(v) = self.vault_mut(scope) {
                            if v.rename_connection(r.conn_id, &trimmed) {
                                self.set_status(
                                    format!("Host renomeado para '{trimmed}'."),
                                    false,
                                );
                                return self.save_scope_async(scope);
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::CancelQuickRenameHost => {
                self.quick_rename_host = None;
                Task::none()
            }
            Message::AskDeleteConnection(conn_id) => {
                if let Some((_, conn)) = self.find_connection(conn_id) {
                    let target = ConfirmDeleteTarget::Connection {
                        id: conn.id,
                        name: conn.name.clone(),
                    };
                    self.quick_move_host = None;
                    self.quick_rename_host = None;
                    self.confirm_delete = Some(target);
                }
                Task::none()
            }
            Message::AskDeleteFolder(folder_id) => {
                if let Some((_, folder)) = self.find_folder(folder_id) {
                    let target = ConfirmDeleteTarget::Folder {
                        id: folder.id,
                        name: folder.name.clone(),
                    };
                    self.quick_move_host = None;
                    self.quick_rename_host = None;
                    self.confirm_delete = Some(target);
                }
                Task::none()
            }
            Message::ConfirmPendingDelete => {
                let Some(target) = self.confirm_delete.take() else {
                    return Task::none();
                };
                match target {
                    ConfirmDeleteTarget::Connection { id, name } => {
                        if let Some((scope, _)) = self.find_connection(id) {
                            if let Some(v) = self.vault_mut(scope) {
                                if v.delete_connection(id) {
                                    if self
                                        .connection_form
                                        .as_ref()
                                        .is_some_and(|f| f.id == id)
                                    {
                                        self.connection_form = None;
                                    }
                                    if self.selected_connection_id == Some(id) {
                                        self.selected_connection_id = None;
                                        if self.active_tab == TabKind::HostDetails {
                                            self.active_tab = TabKind::Dashboard;
                                        }
                                    }
                                    self.set_status(format!("Host '{name}' excluído."), false);
                                    return self.save_scope_async(scope);
                                }
                            }
                        }
                    }
                    ConfirmDeleteTarget::Folder { id, name } => {
                        if let Some((scope, _)) = self.find_folder(id) {
                            if let Some(v) = self.vault_mut(scope) {
                                let (df, _) = v.delete_folder_with_contents(id, false);
                                if df > 0 {
                                    if self.folder_form.as_ref().is_some_and(|f| f.id == id) {
                                        self.folder_form = None;
                                    }
                                    self.set_status(
                                        format!(
                                            "Pasta '{name}' excluída (hosts mantidos no nível superior)."
                                        ),
                                        false,
                                    );
                                    return self.save_scope_async(scope);
                                }
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::CancelPendingDelete => {
                self.confirm_delete = None;
                Task::none()
            }

            // Quick Connect
            Message::QuickProtocolChanged(proto) => {
                self.quick_protocol = proto;
                self.quick_port = proto.default_port().to_string();
                Task::none()
            }
            Message::QuickHostChanged(s) => {
                self.quick_host = s;
                Task::none()
            }
            Message::QuickPortChanged(s) => {
                self.quick_port = s;
                Task::none()
            }
            Message::QuickUsernameChanged(s) => {
                self.quick_username = s;
                Task::none()
            }
            Message::QuickPasswordChanged(s) => {
                self.quick_password = s;
                Task::none()
            }
            Message::QuickConnectSubmit => {
                let port: u16 = self
                    .quick_port
                    .trim()
                    .parse()
                    .unwrap_or_else(|_| self.quick_protocol.default_port());
                let mut conn = ConnectionEntry::new(
                    self.quick_protocol,
                    self.quick_host.trim(),
                    self.quick_host.trim(),
                );
                conn.port = port;
                conn.username = self.quick_username.trim().to_string();
                conn.password = self.quick_password.clone();
                conn.auth_method = if conn.password.is_empty() {
                    AuthMethod::None
                } else {
                    AuthMethod::Password
                };
                self.launch_connection(conn, false)
            }

            // Connection Form
            Message::OpenNewConnectionModal => {
                self.folder_form = None;
                self.connection_form = Some(ConnectionFormState::new_empty(self.default_scope()));
                self.terminal_focused = false;
                Task::none()
            }
            Message::OpenEditConnectionModal(id) => {
                if let Some((scope, conn)) = self.find_connection(id) {
                    let form_state = ConnectionFormState::from_entry(conn, scope);
                    self.folder_form = None;
                    self.connection_form = Some(form_state);
                    self.terminal_focused = false;
                }
                Task::none()
            }
            Message::CancelConnectionForm => {
                self.connection_form = None;
                Task::none()
            }
            Message::SaveConnectionForm => {
                let Some(form) = self.connection_form.as_ref().cloned() else {
                    return Task::none();
                };
                if form.scope == StorageScope::Drive && self.drive_vault.is_none() {
                    self.set_status(
                        "Google Drive não está conectado/desbloqueado. Escolha Local ou conecte o Gmail.",
                        true,
                    );
                    return Task::none();
                }

                let existing = self
                    .find_connection(form.id)
                    .map(|(_, c)| c.clone());
                match form.to_entry(existing.as_ref()) {
                    Ok(mut entry) => {
                        let name = entry.name.clone();
                        let target_scope = form.scope;
                        let mut tasks = Vec::new();

                        if let Some(orig_scope) = form.original_scope {
                            if orig_scope != target_scope {
                                if let Some(orig_v) = self.vault_mut(orig_scope) {
                                    orig_v.delete_connection(entry.id);
                                }
                                // Keep folder_id only if that folder exists in target_scope
                                let folder_valid = entry.folder_id.is_some_and(|fid| {
                                    self.vault_ref(target_scope)
                                        .is_some_and(|v| v.folders.iter().any(|f| f.id == fid))
                                });
                                if !folder_valid {
                                    entry.folder_id = None;
                                }
                                tasks.push(self.save_scope_async(orig_scope));
                            }
                        }

                        if let Some(dst_v) = self.vault_mut(target_scope) {
                            dst_v.upsert_connection(entry);
                        }
                        self.connection_form = None;
                        self.set_status(
                            format!("Conexão '{name}' salva em {}.", target_scope.short_badge()),
                            false,
                        );
                        tasks.push(self.save_scope_async(target_scope));
                        Task::batch(tasks)
                    }
                    Err(e) => {
                        self.set_status(e, true);
                        Task::none()
                    }
                }
            }
            Message::DeleteConnection(id) => {
                if let Some((scope, _)) = self.find_connection(id) {
                    if let Some(v) = self.vault_mut(scope) {
                        if v.delete_connection(id) {
                            self.connection_form = None;
                            if self.selected_connection_id == Some(id) {
                                self.selected_connection_id = None;
                                if self.active_tab == TabKind::HostDetails {
                                    self.active_tab = TabKind::Dashboard;
                                }
                            }
                            self.set_status("Conexão excluída.", false);
                            return self.save_scope_async(scope);
                        }
                    }
                }
                Task::none()
            }
            Message::FormScopeChanged(scope) => {
                if scope == StorageScope::Drive && self.drive_vault.is_none() {
                    self.set_status("Google Drive não está conectado/desbloqueado.", true);
                    return Task::none();
                }
                if let Some(f) = &mut self.connection_form {
                    if f.scope != scope {
                        f.scope = scope;
                        f.folder_id = None;
                    }
                }
                Task::none()
            }
            Message::FormNameChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.name = v;
                }
                Task::none()
            }
            Message::FormProtocolChanged(p) => {
                if let Some(f) = &mut self.connection_form {
                    f.protocol = p;
                    if !f.port_customized {
                        f.port = p.default_port().to_string();
                    }
                }
                Task::none()
            }
            Message::FormFolderChanged(fid) => {
                if let Some(f) = &mut self.connection_form {
                    f.folder_id = fid;
                }
                Task::none()
            }
            Message::FormHostChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.host = v;
                }
                Task::none()
            }
            Message::FormPortChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.port = v;
                    f.port_customized = true;
                }
                Task::none()
            }
            Message::FormUsernameChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.username = v;
                }
                Task::none()
            }
            Message::FormAuthMethodChanged(m) => {
                if let Some(f) = &mut self.connection_form {
                    f.auth_method = m;
                }
                Task::none()
            }
            Message::FormPasswordChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.password = v;
                }
                Task::none()
            }
            Message::FormToggleShowPassword => {
                if let Some(f) = &mut self.connection_form {
                    f.show_password = !f.show_password;
                }
                Task::none()
            }
            Message::FormKeyPathChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.private_key_path = v;
                }
                Task::none()
            }
            Message::FormPickKeyFile => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("Selecionar Chave Privada SSH")
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::FormKeyFilePicked,
            ),
            Message::FormKeyFilePicked(path_opt) => {
                if let (Some(f), Some(path)) = (&mut self.connection_form, path_opt) {
                    f.private_key_path = path.to_string_lossy().to_string();
                }
                Task::none()
            }
            Message::FormKeyPemChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.private_key_pem = v;
                }
                Task::none()
            }
            Message::FormKeyPassphraseChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.key_passphrase = v;
                }
                Task::none()
            }
            Message::FormRdpDomainChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.rdp_domain = v;
                }
                Task::none()
            }
            Message::FormRdpWidthChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.rdp_width = v;
                }
                Task::none()
            }
            Message::FormRdpHeightChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.rdp_height = v;
                }
                Task::none()
            }
            Message::FormRdpFullscreenChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.rdp_fullscreen = v;
                }
                Task::none()
            }
            Message::FormRdpIgnoreCertChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.rdp_ignore_cert = v;
                }
                Task::none()
            }
            Message::FormRdpClipboardChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.rdp_clipboard = v;
                }
                Task::none()
            }
            Message::FormRdpDynamicResChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.rdp_dynamic_resolution = v;
                }
                Task::none()
            }
            Message::FormRdpExtraChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.rdp_extra_args = v;
                }
                Task::none()
            }
            Message::FormSshInitCmdChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.ssh_initial_command = v;
                }
                Task::none()
            }
            Message::FormSshClipboardChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.ssh_clipboard = v;
                }
                Task::none()
            }
            Message::FormSftpInitialPathChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.sftp_initial_path = v;
                }
                Task::none()
            }
            Message::FormVncViewOnlyChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.vnc_view_only = v;
                }
                Task::none()
            }
            Message::FormVncSharedChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.vnc_shared = v;
                }
                Task::none()
            }
            Message::FormVncClipboardChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.vnc_clipboard = v;
                }
                Task::none()
            }
            Message::FormVncExtraChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.vnc_extra_args = v;
                }
                Task::none()
            }
            Message::FormNotesChanged(v) => {
                if let Some(f) = &mut self.connection_form {
                    f.notes = v;
                }
                Task::none()
            }

            // Connect & SSH
            Message::HostClicked(id) => {
                let now = std::time::Instant::now();
                let is_double_click = self.last_host_click.is_some_and(|(prev_id, prev_at)| {
                    prev_id == id
                        && now.duration_since(prev_at) <= std::time::Duration::from_millis(400)
                });

                self.selected_connection_id = Some(id);
                self.connection_form = None;
                self.folder_form = None;
                self.terminal_focused = false;
                self.rdp_focused = false;

                if is_double_click {
                    self.last_host_click = None;
                    return self.update(Message::ConnectById(id));
                }

                self.last_host_click = Some((id, now));
                self.detail_show_password = false;
                self.active_tab = TabKind::HostDetails;
                Task::none()
            }
            Message::ConnectById(id) => {
                if let Some((_, conn)) = self.find_connection(id) {
                    let cloned = conn.clone();
                    return self.launch_connection(cloned, true);
                }
                Task::none()
            }
            Message::OpenSftpForHost(id) => {
                if let Some((_, conn)) = self.find_connection(id) {
                    let sftp_conn = build_sftp_entry_from_host(conn);
                    return self.launch_connection(sftp_conn, false);
                }
                Task::none()
            }
            Message::RdpMonitorDone(Some(err)) => {
                self.set_status(err, true);
                Task::none()
            }
            Message::RdpMonitorDone(None) => Task::none(),
            Message::RdpPromptUsernameChanged(v) => {
                if let Some(p) = &mut self.rdp_prompt {
                    p.username = v;
                    p.error = None;
                }
                Task::none()
            }
            Message::RdpPromptDomainChanged(v) => {
                if let Some(p) = &mut self.rdp_prompt {
                    p.domain = v;
                    p.error = None;
                }
                Task::none()
            }
            Message::RdpPromptPasswordChanged(v) => {
                if let Some(p) = &mut self.rdp_prompt {
                    p.password = v;
                    p.error = None;
                }
                Task::none()
            }
            Message::RdpPromptToggleShowPassword => {
                if let Some(p) = &mut self.rdp_prompt {
                    p.show_password = !p.show_password;
                }
                Task::none()
            }
            Message::RdpPromptSaveCredentialsChanged(v) => {
                if let Some(p) = &mut self.rdp_prompt {
                    p.save_credentials = v;
                }
                Task::none()
            }
            Message::RdpPromptCancel => {
                self.rdp_prompt = None;
                Task::none()
            }
            Message::RdpPromptSubmit => {
                let Some(mut prompt) = self.rdp_prompt.take() else {
                    return Task::none();
                };
                if prompt.username.trim().is_empty() {
                    prompt.error = Some("Informe o usuário ou clique em 'Sem senha'.".into());
                    self.rdp_prompt = Some(prompt);
                    return Task::none();
                }
                let (user, dom) = rdp::normalize_rdp_credentials(&prompt.username, &prompt.domain);
                let mut conn = prompt.connection;
                conn.username = user.clone();
                conn.rdp.domain = dom.clone();
                conn.password = prompt.password.clone();
                if prompt.save_credentials {
                    if let Some(scope) = prompt.saved_scope {
                        if let Some(v) = self.vault_mut(scope) {
                            if let Some(mut updated) =
                                v.connections.iter().find(|c| c.id == conn.id).cloned()
                            {
                                updated.username = user;
                                updated.rdp.domain = dom;
                                updated.password = prompt.password;
                                v.upsert_connection(updated);
                            }
                        }
                    }
                }
                self.launch_rdp_now(conn, prompt.save_history)
            }
            Message::RdpPromptConnectWithoutPassword => {
                let Some(prompt) = self.rdp_prompt.take() else {
                    return Task::none();
                };
                let (user, dom) = rdp::normalize_rdp_credentials(&prompt.username, &prompt.domain);
                let mut conn = prompt.connection;
                conn.username = user;
                conn.rdp.domain = dom;
                conn.password.clear();
                self.launch_rdp_now(conn, prompt.save_history)
            }
            Message::CloseRdpTab(id) => {
                if let Some(pos) = self.rdp_sessions.iter().position(|s| s.id == id) {
                    let s = self.rdp_sessions.remove(pos);
                    if let Some(tx) = s.cmd_tx {
                        let _ = tx.send(RdpCommand::Disconnect);
                    }
                    if let Some(h) = s.task_handle {
                        h.abort();
                    }
                }
                if self.active_tab == TabKind::Rdp(id) {
                    self.active_tab = self.pick_fallback_docked_tab();
                    self.rdp_focused = matches!(self.active_tab, TabKind::Rdp(_));
                    self.terminal_focused = matches!(self.active_tab, TabKind::Ssh(_));
                }
                if let Some(wid) = self.detached_window_for(DetachedTab::Rdp(id)) {
                    self.detached_windows.remove(&wid);
                    if self.focused_window == Some(wid) {
                        self.focused_window = self.main_window_id;
                    }
                    return iced::window::close(wid);
                }
                Task::none()
            }
            Message::RdpStreamEvent(id, evt) => {
                let mut pending_status: Option<(String, bool)> = None;
                let mut follow_up: Vec<Task<Message>> = Vec::new();
                if let Some(session) = self.rdp_sessions.iter_mut().find(|s| s.id == id) {
                    match evt {
                        RdpEvent::Status(msg) => {
                            session.status = RdpStatus::Connecting(msg);
                        }
                        RdpEvent::Connected {
                            width,
                            height,
                            cmd_tx,
                        } => {
                            session.desktop_width = width;
                            session.desktop_height = height;
                            session.cmd_tx = Some(cmd_tx);
                            session.status = RdpStatus::Connected;
                            pending_status = Some((
                                format!(
                                    "Conectado via RDP em {} ({width}×{height})",
                                    session.address
                                ),
                                false,
                            ));
                        }
                        RdpEvent::Frame {
                            width,
                            height,
                            rgba,
                        } => {
                            if rgba.len() == usize::from(width) * usize::from(height) * 4 {
                                session.desktop_width = width;
                                session.desktop_height = height;
                                session.frame_strips =
                                    rdp_view::split_rgba_into_strips(width, height, &rgba);
                            }
                        }
                        RdpEvent::DesktopResized { width, height } => {
                            session.desktop_width = width;
                            session.desktop_height = height;
                        }
                        RdpEvent::RemoteClipboardText(text) => {
                            if session.connection.rdp.clipboard {
                                follow_up.push(iced::clipboard::write(text));
                            }
                        }
                        RdpEvent::Disconnected(reason) => {
                            session.status = RdpStatus::Disconnected(reason);
                            session.cmd_tx = None;
                        }
                        RdpEvent::Error(err) => {
                            session.status = RdpStatus::Error(err.clone());
                            session.cmd_tx = None;
                            pending_status = Some((err, true));
                        }
                    }
                }
                if let Some((msg, is_err)) = pending_status {
                    self.set_status(msg, is_err);
                }
                if follow_up.is_empty() {
                    Task::none()
                } else {
                    Task::batch(follow_up)
                }
            }
            Message::RdpMouseMove(id, x, y) => {
                if let Some(session) = self.rdp_sessions.iter().find(|s| s.id == id) {
                    if let Some(tx) = &session.cmd_tx {
                        let _ = tx.send(RdpCommand::MouseMove { x, y });
                    }
                }
                Task::none()
            }
            Message::RdpMouseButton(id, button, pressed) => {
                if pressed {
                    if let Some(wid) = self.detached_window_for(DetachedTab::Rdp(id)) {
                        self.focused_window = Some(wid);
                        self.rdp_focused = true;
                        self.terminal_focused = false;
                    } else if self.active_tab == TabKind::Rdp(id) {
                        self.rdp_focused = true;
                        self.terminal_focused = false;
                    }
                }
                if let Some(session) = self.rdp_sessions.iter().find(|s| s.id == id) {
                    if let Some(tx) = &session.cmd_tx {
                        let _ = tx.send(RdpCommand::MouseButton { button, pressed });
                    }
                }
                Task::none()
            }
            Message::RdpMouseWheel(id, vertical, steps) => {
                if let Some(session) = self.rdp_sessions.iter().find(|s| s.id == id) {
                    if let Some(tx) = &session.cmd_tx {
                        let _ = tx.send(RdpCommand::MouseWheel { vertical, steps });
                    }
                }
                Task::none()
            }
            Message::RdpViewportMeasured(id, w, h) => {
                if let Some(session) = self.rdp_sessions.iter_mut().find(|s| s.id == id) {
                    session.viewport_size = (w, h);
                }
                Task::none()
            }
            Message::RdpSendCtrlAltDel(id) => {
                if let Some(session) = self.rdp_sessions.iter().find(|s| s.id == id) {
                    if let Some(tx) = &session.cmd_tx {
                        let _ = tx.send(RdpCommand::SendCtrlAltDel);
                        self.set_status("Ctrl+Alt+Del enviado para a sessão RDP.", false);
                    }
                }
                Task::none()
            }
            Message::RdpPushClipboardRequest(id) => {
                iced::clipboard::read().map(move |opt| Message::RdpPushClipboardData(id, opt))
            }
            Message::RdpPushClipboardData(id, opt) => {
                if let Some(text) = opt {
                    if let Some(session) = self.rdp_sessions.iter().find(|s| s.id == id) {
                        if session.connection.rdp.clipboard {
                            if let Some(tx) = &session.cmd_tx {
                                let _ = tx.send(RdpCommand::ClipboardTextFromLocal(text));
                                self.set_status(
                                    "Área de transferência local sincronizada para a sessão RDP.",
                                    false,
                                );
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::RdpFitResolution(id) => {
                if let Some(session) = self.rdp_sessions.iter().find(|s| s.id == id) {
                    let (vw, vh) = if session.viewport_size.0 >= 640 && session.viewport_size.1 >= 480 {
                        session.viewport_size
                    } else {
                        (1280, 720)
                    };
                    if let Some(tx) = &session.cmd_tx {
                        let _ = tx.send(RdpCommand::Resize {
                            width: vw,
                            height: vh,
                        });
                        self.set_status(format!("Solicitado ajuste de tela RDP para {vw}×{vh}."), false);
                    }
                }
                Task::none()
            }
            Message::RdpReconnect(id) => {
                let Some(session) = self.rdp_sessions.iter_mut().find(|s| s.id == id) else {
                    return Task::none();
                };
                if let Some(tx) = session.cmd_tx.take() {
                    let _ = tx.send(RdpCommand::Disconnect);
                }
                if let Some(h) = session.task_handle.take() {
                    h.abort();
                }
                let (init_w, init_h) = if session.viewport_size.0 >= 640 && session.viewport_size.1 >= 480 {
                    rdp_client::clamp_even_resolution(session.viewport_size.0, session.viewport_size.1)
                } else {
                    (session.desktop_width, session.desktop_height)
                };
                session.status = RdpStatus::Connecting(format!("Reconectando em {}...", session.address));
                session.frame_strips.clear();
                session.pressed_unicode.clear();
                let stream = rdp_client::spawn_rdp_stream(session.connection.clone(), init_w, init_h);
                let (stream_task, handle) =
                    Task::run(stream, move |evt| Message::RdpStreamEvent(id, evt)).abortable();
                session.task_handle = Some(handle);
                self.set_status("Reconectando sessão RDP...", false);
                stream_task
            }
            Message::RdpOpenExternal(id) => {
                if let Some(conn) = self
                    .rdp_sessions
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.connection.clone())
                {
                    return self.launch_rdp_external(conn);
                }
                Task::none()
            }
            Message::LaunchExternalRdpById(id) => {
                if let Some((_, conn)) = self.find_connection(id) {
                    let cloned = conn.clone();
                    return self.launch_rdp_external(cloned);
                }
                Task::none()
            }
            Message::ToggleDetailShowPassword => {
                self.detail_show_password = !self.detail_show_password;
                Task::none()
            }
            Message::CopyToClipboard(label, value) => {
                self.set_status(format!("{label} copiado para a área de transferência."), false);
                iced::clipboard::write(value)
            }
            Message::CloseSshTab(id) => {
                if let Some(pos) = self.ssh_sessions.iter().position(|s| s.id == id) {
                    let s = self.ssh_sessions.remove(pos);
                    if let Some(tx) = s.cmd_tx {
                        let _ = tx.send(SshCommand::Disconnect);
                    }
                    if let Some(h) = s.task_handle {
                        h.abort();
                    }
                }
                if self.active_tab == TabKind::Ssh(id) {
                    self.active_tab = self.pick_fallback_docked_tab();
                    self.rdp_focused = matches!(self.active_tab, TabKind::Rdp(_));
                    self.terminal_focused = matches!(self.active_tab, TabKind::Ssh(_));
                }
                if let Some(wid) = self.detached_window_for(DetachedTab::Ssh(id)) {
                    self.detached_windows.remove(&wid);
                    if self.focused_window == Some(wid) {
                        self.focused_window = self.main_window_id;
                    }
                    return iced::window::close(wid);
                }
                Task::none()
            }
            Message::SshStreamEvent(id, evt) => {
                let mut pending_status: Option<(String, bool)> = None;
                let mut follow_up: Vec<Task<Message>> = Vec::new();
                if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
                    match evt {
                        SshEvent::Connected {
                            cmd_tx,
                            server_fingerprint,
                        } => {
                            session.cmd_tx = Some(cmd_tx);
                            session.server_fingerprint = Some(server_fingerprint.clone());
                            session.status = SshStatus::Connected;
                            session.cache.clear();
                            pending_status = Some((
                                format!(
                                    "SSH conectado em {} (fingerprint: {})",
                                    session.address, server_fingerprint
                                ),
                                false,
                            ));
                        }
                        SshEvent::Output(bytes) => {
                            session.parser.process(&bytes);
                            session.cache.clear();
                            if session.connection.ssh.clipboard {
                                for action in session.osc52.feed(&bytes) {
                                    match action {
                                        Osc52Action::SetClipboard(clip_txt) => {
                                            pending_status = Some((
                                                "Área de transferência atualizada pelo servidor remoto (OSC 52)."
                                                    .to_string(),
                                                false,
                                            ));
                                            follow_up.push(iced::clipboard::write(clip_txt));
                                        }
                                        Osc52Action::QueryClipboard => {
                                            follow_up.push(iced::clipboard::read().map(
                                                move |opt| Message::SshOsc52ClipboardReply(id, opt),
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        SshEvent::Closed(reason) => {
                            session.status = SshStatus::Closed(reason);
                            session.cmd_tx = None;
                            session.cache.clear();
                        }
                        SshEvent::Error(err) => {
                            session.status = SshStatus::Error(err.clone());
                            session.cmd_tx = None;
                            session.cache.clear();
                            pending_status = Some((err, true));
                        }
                    }
                }
                if let Some((msg, is_err)) = pending_status {
                    self.set_status(msg, is_err);
                }
                if follow_up.is_empty() {
                    Task::none()
                } else {
                    Task::batch(follow_up)
                }
            }
            Message::SshResize(id, cols, rows) => {
                if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
                    if let (Some(r), Some(c)) = (NonZeroU16::new(rows), NonZeroU16::new(cols)) {
                        session.cols = cols;
                        session.rows = rows;
                        session.parser.screen_mut().set_size(r, c);
                        session.cache.clear();
                        if let Some(tx) = &session.cmd_tx {
                            let _ = tx.send(SshCommand::Resize { cols, rows });
                        }
                    }
                }
                Task::none()
            }
            Message::SshAdjustFont(id, delta) => {
                if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
                    session.font_size = (session.font_size + delta).clamp(10.0, 26.0);
                    session.cache.clear();
                }
                Task::none()
            }
            Message::SshScroll(id, lines) => {
                if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
                    let cur = session.parser.screen().scrollback() as i32;
                    let next = (cur + lines).max(0) as usize;
                    session.parser.screen_mut().set_scrollback(next);
                    session.cache.clear();
                }
                Task::none()
            }
            Message::SshSelectionStart(id, row, col) => {
                if let Some(wid) = self.detached_window_for(DetachedTab::Ssh(id)) {
                    self.focused_window = Some(wid);
                    self.terminal_focused = true;
                    self.rdp_focused = false;
                } else if self.active_tab == TabKind::Ssh(id) {
                    self.terminal_focused = true;
                    self.rdp_focused = false;
                }
                if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
                    session.selection = Some(((row, col), (row, col)));
                    session.selecting = true;
                    session.cache.clear();
                }
                Task::none()
            }
            Message::SshSelectionUpdate(id, row, col) => {
                if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
                    if session.selecting {
                        if let Some((start, prev_end)) = session.selection {
                            if prev_end != (row, col) {
                                session.selection = Some((start, (row, col)));
                                session.cache.clear();
                            }
                        }
                    }
                }
                Task::none()
            }
            Message::SshSelectionEnd(id) => {
                let mut copied: Option<String> = None;
                if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
                    session.selecting = false;
                    if session.connection.ssh.clipboard {
                        if let Some((a, b)) = session.selection {
                            if a != b {
                                let text = extract_ssh_selection(session);
                                if !text.is_empty() {
                                    copied = Some(text);
                                }
                            } else {
                                session.selection = None;
                            }
                        }
                    }
                    session.cache.clear();
                }
                if let Some(txt) = copied {
                    self.set_status("Seleção copiada para a área de transferência.", false);
                    return iced::clipboard::write(txt);
                }
                Task::none()
            }
            Message::SshPasteRequest(id) => {
                iced::clipboard::read().map(move |opt| Message::SshPasteClipboard(id, opt))
            }
            Message::SshPasteClipboard(id, text_opt) => {
                if let (Some(session), Some(txt)) =
                    (self.ssh_sessions.iter().find(|s| s.id == id), text_opt)
                {
                    if !session.connection.ssh.clipboard {
                        self.set_status(
                            "Área de transferência desativada para esta conexão SSH.",
                            true,
                        );
                        return Task::none();
                    }
                    if let Some(tx) = &session.cmd_tx {
                        let bracketed = session.parser.screen().bracketed_paste();
                        let normalized = txt.replace("\r\n", "\r").replace('\n', "\r");
                        let payload = if bracketed {
                            format!("\x1b[200~{normalized}\x1b[201~").into_bytes()
                        } else {
                            normalized.into_bytes()
                        };
                        let _ = tx.send(SshCommand::Input(payload));
                    }
                }
                Task::none()
            }
            Message::SshOsc52ClipboardReply(id, text_opt) => {
                if let Some(session) = self.ssh_sessions.iter().find(|s| s.id == id) {
                    if session.connection.ssh.clipboard {
                        if let Some(tx) = &session.cmd_tx {
                            let b64 = B64.encode(text_opt.unwrap_or_default().as_bytes());
                            let resp = format!("\x1b]52;c;{b64}\x07").into_bytes();
                            let _ = tx.send(SshCommand::Input(resp));
                        }
                    }
                }
                Task::none()
            }
            Message::SshCopyScreen(id) => {
                if let Some(session) = self.ssh_sessions.iter().find(|s| s.id == id) {
                    if !session.connection.ssh.clipboard {
                        self.set_status(
                            "Área de transferência desativada para esta conexão SSH.",
                            true,
                        );
                        return Task::none();
                    }
                    let sel_text = session
                        .selection
                        .filter(|(a, b)| a != b)
                        .map(|_| extract_ssh_selection(session))
                        .filter(|s| !s.is_empty());
                    let (contents, label) = match sel_text {
                        Some(s) => (s, "Seleção copiada para a área de transferência."),
                        None => (
                            session.parser.screen().contents(),
                            "Conteúdo visível do terminal copiado.",
                        ),
                    };
                    self.set_status(label, false);
                    return iced::clipboard::write(contents);
                }
                Task::none()
            }
            Message::SshReconnect(id) => {
                if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
                    if let Some(tx) = session.cmd_tx.take() {
                        let _ = tx.send(SshCommand::Disconnect);
                    }
                    if let Some(h) = session.task_handle.take() {
                        h.abort();
                    }
                    session.status = SshStatus::Connecting;
                    session.selection = None;
                    session.selecting = false;
                    session.osc52 = Osc52Scanner::new();
                    session.parser = vt100::Parser::new(
                        NonZeroU16::new(session.rows.max(24)).unwrap(),
                        NonZeroU16::new(session.cols.max(80)).unwrap(),
                        2000,
                    );
                    session.cache.clear();
                    let stream =
                        spawn_ssh_stream(session.connection.clone(), session.cols, session.rows);
                    let (task, handle) =
                        Task::run(stream, move |evt| Message::SshStreamEvent(id, evt)).abortable();
                    session.task_handle = Some(handle);
                    return task;
                }
                Task::none()
            }

            // SFTP
            Message::CloseSftpTab(id) => {
                if let Some(pos) = self.sftp_sessions.iter().position(|s| s.id == id) {
                    let s = self.sftp_sessions.remove(pos);
                    if let Some(h) = s.handle {
                        h.disconnect();
                    }
                }
                if self.active_tab == TabKind::Sftp(id) {
                    self.active_tab = self.pick_fallback_docked_tab();
                    self.rdp_focused = matches!(self.active_tab, TabKind::Rdp(_));
                    self.terminal_focused = matches!(self.active_tab, TabKind::Ssh(_));
                }
                if let Some(wid) = self.detached_window_for(DetachedTab::Sftp(id)) {
                    self.detached_windows.remove(&wid);
                    if self.focused_window == Some(wid) {
                        self.focused_window = self.main_window_id;
                    }
                    return iced::window::close(wid);
                }
                Task::none()
            }
            Message::SftpConnected(id, res) => {
                let mut pending_status: Option<(String, bool)> = None;
                if let Some(session) = self.sftp_sessions.iter_mut().find(|s| s.id == id) {
                    session.busy = false;
                    match res {
                        Ok((handle, cwd, entries)) => {
                            session.handle = Some(handle);
                            session.current_path = cwd.clone();
                            session.path_input = cwd;
                            session.entries = entries;
                            session.status_text = "Conectado".to_string();
                            pending_status =
                                Some((format!("SFTP conectado em {}", session.address), false));
                        }
                        Err(e) => {
                            session.status_text = format!("Erro: {e}");
                            pending_status = Some((e, true));
                        }
                    }
                }
                if let Some((msg, is_err)) = pending_status {
                    self.set_status(msg, is_err);
                }
                Task::none()
            }
            Message::SftpPathInputChanged(id, v) => {
                if let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) {
                    s.path_input = v;
                }
                Task::none()
            }
            Message::SftpGoToPath(id) => {
                let target = self
                    .sftp_sessions
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.path_input.trim().to_string());
                if let Some(path) = target {
                    return self.sftp_list_dir(id, path);
                }
                Task::none()
            }
            Message::SftpNavigateUp(id) => {
                let parent = self
                    .sftp_sessions
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| parent_remote_path(&s.current_path));
                if let Some(path) = parent {
                    return self.sftp_list_dir(id, path);
                }
                Task::none()
            }
            Message::SftpRefresh(id) => {
                let current = self
                    .sftp_sessions
                    .iter()
                    .find(|s| s.id == id)
                    .map(|s| s.current_path.clone());
                if let Some(path) = current {
                    return self.sftp_list_dir(id, path);
                }
                Task::none()
            }
            Message::SftpOpenDir(id, path) => self.sftp_list_dir(id, path),
            Message::SftpDirListed(id, res) => {
                if let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) {
                    s.busy = false;
                    match res {
                        Ok((cwd, entries)) => {
                            s.current_path = cwd.clone();
                            s.path_input = cwd;
                            s.entries = entries;
                            s.status_text = format!("{} itens", s.entries.len());
                        }
                        Err(e) => {
                            s.status_text = format!("Erro: {e}");
                            self.set_status(e, true);
                        }
                    }
                }
                Task::none()
            }
            Message::SftpNewDirChanged(id, v) => {
                if let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) {
                    s.new_dir_name = v;
                }
                Task::none()
            }
            Message::SftpCreateDir(id) => {
                let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) else {
                    return Task::none();
                };
                let name = s.new_dir_name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                let Some(handle) = s.handle.clone() else {
                    return Task::none();
                };
                let target = crate::protocols::sftp::join_remote_path(&s.current_path, &name);
                s.new_dir_name.clear();
                s.busy = true;
                Task::perform(
                    async move { handle.create_dir(target).await.map_err(|e| e.to_string()) },
                    move |res| Message::SftpDirCreated(id, res),
                )
            }
            Message::SftpDirCreated(id, res) => {
                match res {
                    Ok(()) => return self.update(Message::SftpRefresh(id)),
                    Err(e) => {
                        if let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) {
                            s.busy = false;
                        }
                        self.set_status(e, true);
                    }
                }
                Task::none()
            }
            Message::SftpDeleteEntry(id, path, is_dir) => {
                let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) else {
                    return Task::none();
                };
                let Some(handle) = s.handle.clone() else {
                    return Task::none();
                };
                s.busy = true;
                Task::perform(
                    async move {
                        handle
                            .delete_entry(path, is_dir)
                            .await
                            .map_err(|e| e.to_string())
                    },
                    move |res| Message::SftpEntryDeleted(id, res),
                )
            }
            Message::SftpEntryDeleted(id, res) => {
                match res {
                    Ok(()) => return self.update(Message::SftpRefresh(id)),
                    Err(e) => {
                        if let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) {
                            s.busy = false;
                        }
                        self.set_status(e, true);
                    }
                }
                Task::none()
            }
            Message::SftpPickDownload(id, remote_path, filename) => Task::perform(
                async move {
                    rfd::AsyncFileDialog::new()
                        .set_title("Salvar arquivo baixado")
                        .set_file_name(&filename)
                        .save_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                move |dest| Message::SftpDownloadDestinationPicked(id, remote_path.clone(), dest),
            ),
            Message::SftpDownloadDestinationPicked(id, remote_path, dest_opt) => {
                let Some(dest) = dest_opt else {
                    return Task::none();
                };
                let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) else {
                    return Task::none();
                };
                let Some(handle) = s.handle.clone() else {
                    return Task::none();
                };
                s.status_text = "Baixando arquivo...".to_string();
                Task::perform(
                    async move {
                        let bytes = handle
                            .download_file(remote_path, dest.clone())
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(format!(
                            "Download concluído ({} — {}).",
                            dest.display(),
                            crate::protocols::sftp::format_bytes(bytes)
                        ))
                    },
                    move |res| Message::SftpTransferFinished(id, res),
                )
            }
            Message::SftpPickUpload(id) => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("Selecionar arquivo para enviar via SFTP")
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                move |src| Message::SftpUploadSourcePicked(id, src),
            ),
            Message::SftpUploadSourcePicked(id, src_opt) => {
                let Some(src) = src_opt else {
                    return Task::none();
                };
                let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) else {
                    return Task::none();
                };
                let Some(handle) = s.handle.clone() else {
                    return Task::none();
                };
                let filename = src
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("upload.bin")
                    .to_string();
                let remote_path =
                    crate::protocols::sftp::join_remote_path(&s.current_path, &filename);
                s.status_text = "Enviando arquivo...".to_string();
                Task::perform(
                    async move {
                        let bytes = handle
                            .upload_file(src, remote_path.clone())
                            .await
                            .map_err(|e| e.to_string())?;
                        Ok(format!(
                            "Upload concluído ({remote_path} — {}).",
                            crate::protocols::sftp::format_bytes(bytes)
                        ))
                    },
                    move |res| Message::SftpTransferFinished(id, res),
                )
            }
            Message::SftpTransferFinished(id, res) => {
                match res {
                    Ok(msg) => {
                        if let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) {
                            s.status_text = msg.clone();
                        }
                        self.set_status(msg, false);
                        return self.update(Message::SftpRefresh(id));
                    }
                    Err(e) => {
                        if let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) {
                            s.status_text = format!("Erro: {e}");
                        }
                        self.set_status(e, true);
                    }
                }
                Task::none()
            }

            // Settings
            Message::SettingsClientIdChanged(v) => {
                self.config.google_client_id = v;
                Task::none()
            }
            Message::SettingsClientSecretChanged(v) => {
                self.config.google_client_secret = v;
                Task::none()
            }
            Message::ToggleOAuthHelp => {
                self.show_oauth_help = !self.show_oauth_help;
                Task::none()
            }
            Message::OpenGoogleCloudConsole => {
                match open::that("https://console.cloud.google.com/apis/credentials") {
                    Ok(()) => {
                        self.set_status("Google Cloud Console aberto no navegador.", false);
                    }
                    Err(e) => {
                        self.set_status(format!("Não foi possível abrir o navegador: {e}"), true);
                    }
                }
                Task::none()
            }
            Message::SettingsAutoSyncChanged(v) => {
                self.config.auto_sync = v;
                self.persist_preferences_and_sync(false)
            }
            Message::SettingsThemePresetChanged(preset) => {
                self.config.theme_preset = Some(preset);
                self.config.dark_mode = preset.is_dark();
                self.sync_active_theme();
                self.set_status(format!("Tema alterado para {}.", preset.label()), false);
                self.persist_preferences_and_sync(false)
            }
            Message::SettingsAccentPaletteChanged(accent) => {
                self.config.accent_palette = accent;
                self.sync_active_theme();
                self.set_status(
                    format!("Paleta de destaque alterada para {}.", accent.label()),
                    false,
                );
                self.persist_preferences_and_sync(false)
            }
            Message::SettingsBackgroundOpacityChanged(opacity) => {
                self.config.background_opacity = opacity.clamp(20, 95);
                self.sync_active_theme();
                let _ = self.config.save();
                Task::none()
            }
            Message::SettingsPickBackgroundImage => Task::perform(
                async move {
                    rfd::AsyncFileDialog::new()
                        .set_title("Selecionar Imagem de Plano de Fundo")
                        .add_filter("Imagens", &["png", "jpg", "jpeg", "webp", "bmp"])
                        .pick_file()
                        .await
                        .map(|h| h.path().to_path_buf())
                },
                Message::BackgroundImagePicked,
            ),
            Message::BackgroundImagePicked(None) => Task::none(),
            Message::BackgroundImagePicked(Some(path)) => {
                let path_str = path.to_string_lossy().to_string();
                self.set_status("Carregando imagem de plano de fundo...", false);
                let path_clone = path_str.clone();
                Task::perform(
                    tokio::task::spawn_blocking(move || load_background_image_handle(&path_clone)),
                    move |join_res| {
                        let res = match join_res {
                            Ok(r) => r,
                            Err(e) => Err(format!("Falha ao processar imagem: {e}")),
                        };
                        Message::BackgroundImageLoaded(path_str.clone(), res)
                    },
                )
            }
            Message::BackgroundImageLoaded(path_str, Ok(handle)) => {
                self.background_image = Some(handle);
                self.config.background_image_path = path_str;
                self.sync_active_theme();
                let _ = self.config.save();
                self.set_status("Imagem de plano de fundo aplicada.", false);
                Task::none()
            }
            Message::BackgroundImageLoaded(_path_str, Err(err)) => {
                self.set_status(format!("Erro ao carregar imagem de fundo: {err}"), true);
                Task::none()
            }
            Message::SettingsClearBackgroundImage => {
                self.background_image = None;
                self.config.background_image_path.clear();
                self.sync_active_theme();
                let _ = self.config.save();
                self.set_status("Imagem de plano de fundo removida.", false);
                Task::none()
            }
            Message::SettingsSystrayEnabledChanged(v) => {
                self.config.systray_enabled = v;
                if !v && self.config.close_behavior == CloseBehavior::MinimizeToTray {
                    self.config.close_behavior = CloseBehavior::AskEveryTime;
                }
                let task = self.persist_preferences_and_sync(true);
                if v && !self.tray_available {
                    self.set_status(
                        "Systray ativado nas configurações, mas não há suporte a bandeja disponível neste ambiente.",
                        true,
                    );
                } else {
                    self.set_status(
                        if v {
                            "Systray ativado."
                        } else {
                            "Systray desativado."
                        },
                        false,
                    );
                }
                task
            }
            Message::SettingsCloseBehaviorChanged(behavior) => {
                self.config.close_behavior = behavior;
                if behavior == CloseBehavior::MinimizeToTray && !self.config.systray_enabled {
                    self.config.systray_enabled = true;
                }
                let task = self.persist_preferences_and_sync(true);
                self.set_status(
                    format!("Comportamento ao fechar: {}.", behavior.label()),
                    false,
                );
                task
            }
            Message::SettingsDontAskCloseChanged(dont_ask) => {
                self.config.close_behavior = if dont_ask {
                    if self.config.systray_enabled && self.tray_available {
                        CloseBehavior::MinimizeToTray
                    } else {
                        CloseBehavior::ExitApp
                    }
                } else {
                    CloseBehavior::AskEveryTime
                };
                self.persist_preferences_and_sync(true)
            }
            Message::SettingsRdpBinChanged(v) => {
                self.config.custom_rdp_binary = v;
                Task::none()
            }
            Message::SettingsVncBinChanged(v) => {
                self.config.custom_vnc_binary = v;
                Task::none()
            }
            Message::SaveAppConfig => {
                let save_res = self.config.save();
                let sync_task = self.persist_preferences_and_sync(true);
                match save_res {
                    Ok(()) => self.set_status("Configurações salvas.", false),
                    Err(e) => self.set_status(format!("Erro ao salvar configurações: {e}"), true),
                }
                sync_task
            }
            Message::SettingsAutoCheckUpdatesChanged(v) => {
                self.config.auto_check_updates = v;
                let _ = self.config.save();
                self.update_last_note = if v {
                    "Verificação automática de atualizações ativada.".to_string()
                } else {
                    "Verificação automática de atualizações desativada.".to_string()
                };
                Task::none()
            }
            Message::CheckForUpdatesManual => {
                if self.update_checking {
                    return Task::none();
                }
                self.update_checking = true;
                self.update_last_note = "Verificando atualizações no GitHub...".to_string();
                Task::perform(
                    async {
                        crate::updater::check_for_updates(env!("CARGO_PKG_VERSION"))
                            .await
                            .map_err(|e| format!("{e:#}"))
                    },
                    |res| Message::UpdateCheckFinished(true, res),
                )
            }
            Message::UpdateCheckFinished(manual, res) => {
                self.update_checking = false;
                match res {
                    Ok(crate::updater::CheckOutcome::Available(info)) => {
                        let ver = info.version.clone();
                        let should_show =
                            manual || ver != self.config.ignored_update_version;
                        self.available_update = Some(info);
                        if should_show {
                            self.update_banner_dismissed = false;
                        }
                        self.update_last_note =
                            format!("Nova versão v{ver} disponível no GitHub!");
                        if manual {
                            self.set_status(
                                format!("Nova versão v{ver} disponível para atualização!"),
                                false,
                            );
                        }
                    }
                    Ok(crate::updater::CheckOutcome::UpToDate { current, .. }) => {
                        self.available_update = None;
                        self.update_last_note =
                            format!("Você já está na versão mais recente (v{current}).");
                        if manual {
                            self.set_status(self.update_last_note.clone(), false);
                        }
                    }
                    Ok(crate::updater::CheckOutcome::NoReleasesYet) => {
                        self.available_update = None;
                        self.update_last_note =
                            "Nenhuma release publicada no GitHub ainda.".to_string();
                        if manual {
                            self.set_status(self.update_last_note.clone(), false);
                        }
                    }
                    Err(err) => {
                        if manual {
                            self.update_last_note =
                                format!("Erro ao verificar atualizações: {err}");
                            self.set_status(self.update_last_note.clone(), true);
                        } else {
                            tracing::debug!("Falha silenciosa ao verificar atualizações: {err}");
                        }
                    }
                }
                Task::none()
            }
            Message::StartUpdateInstall => {
                if self.update_applying {
                    return Task::none();
                }
                if let Some(info) = self.available_update.clone() {
                    self.update_applying = true;
                    let ver = info.version.clone();
                    self.update_last_note =
                        format!("Baixando e verificando atualização v{ver}...");
                    self.set_status(self.update_last_note.clone(), false);
                    return Task::perform(
                        async move {
                            crate::updater::download_and_apply_update(info)
                                .await
                                .map_err(|e| format!("{e:#}"))
                        },
                        Message::UpdateApplyFinished,
                    );
                }
                Task::none()
            }
            Message::UpdateApplyFinished(res) => {
                self.update_applying = false;
                match res {
                    Ok(crate::updater::ApplyOutcome::RestartAndExit) => {
                        let _ = crate::tray::set_tray_enabled(false);
                        return iced::exit();
                    }
                    Ok(crate::updater::ApplyOutcome::InstalledWithManualRestart(msg)) => {
                        self.update_last_note = msg.clone();
                        self.set_status(msg, false);
                    }
                    Ok(crate::updater::ApplyOutcome::OpenBrowserFallback(url)) => {
                        let _ = open::that(&url);
                        self.set_status(
                            "Abrindo página da release no navegador para download manual.",
                            false,
                        );
                    }
                    Err(err) => {
                        self.update_last_note = format!("Falha ao atualizar: {err}");
                        self.set_status(self.update_last_note.clone(), true);
                    }
                }
                Task::none()
            }
            Message::DismissUpdateBanner => {
                self.update_banner_dismissed = true;
                Task::none()
            }
            Message::IgnoreAvailableUpdateVersion => {
                if let Some(info) = &self.available_update {
                    self.config.ignored_update_version = info.version.clone();
                    let _ = self.config.save();
                }
                self.update_banner_dismissed = true;
                self.set_status("Versão ignorada para avisos automáticos.", false);
                Task::none()
            }
            Message::OpenUpdateReleasePage => {
                let url = self
                    .available_update
                    .as_ref()
                    .map(|u| u.release_url.as_str())
                    .unwrap_or(crate::updater::RELEASES_PAGE_URL);
                if let Err(err) = open::that(url) {
                    self.set_status(format!("Não foi possível abrir o navegador: {err}"), true);
                }
                Task::none()
            }
            Message::MinimizeToTrayNow => self.minimize_to_tray(),
            Message::WindowOpened(id) => {
                if !self.detached_windows.contains_key(&id)
                    && (self.main_window_id.is_none() || self.main_window_id == Some(id))
                {
                    self.main_window_id = Some(id);
                }
                Task::none()
            }
            Message::WindowFocused(id) => {
                self.focused_window = Some(id);
                if let Some(&tab) = self.detached_windows.get(&id) {
                    match tab {
                        DetachedTab::Rdp(_) => {
                            self.rdp_focused = true;
                            self.terminal_focused = false;
                        }
                        DetachedTab::Ssh(_) => {
                            self.terminal_focused = true;
                            self.rdp_focused = false;
                        }
                        DetachedTab::Sftp(_) => {
                            self.rdp_focused = false;
                            self.terminal_focused = false;
                        }
                    }
                }
                Task::none()
            }
            Message::WindowUnfocused(id) => {
                if self.focused_window == Some(id) {
                    self.focused_window = None;
                }
                Task::none()
            }
            Message::DetachTab(tab) => {
                if let Some(wid) = self.detached_window_for(tab) {
                    return Task::batch([
                        iced::window::minimize(wid, false),
                        iced::window::gain_focus(wid),
                    ]);
                }
                let (w, h) = match tab {
                    DetachedTab::Rdp(sid) => self
                        .rdp_sessions
                        .iter()
                        .find(|s| s.id == sid)
                        .map(|s| (f32::from(s.desktop_width).max(960.0), f32::from(s.desktop_height).max(600.0) + 64.0))
                        .unwrap_or((1280.0, 780.0)),
                    DetachedTab::Ssh(_) => (980.0, 640.0),
                    DetachedTab::Sftp(_) => (1000.0, 680.0),
                };
                let (win_id, open_task) =
                    iced::window::open(crate::icon::detached_window_settings(w, h));
                self.detached_windows.insert(win_id, tab);
                self.focused_window = Some(win_id);
                match tab {
                    DetachedTab::Rdp(_) => {
                        self.rdp_focused = true;
                        self.terminal_focused = false;
                    }
                    DetachedTab::Ssh(_) => {
                        self.terminal_focused = true;
                        self.rdp_focused = false;
                    }
                    DetachedTab::Sftp(_) => {
                        self.rdp_focused = false;
                        self.terminal_focused = false;
                    }
                }
                if self.active_tab == tab.as_tab_kind() {
                    self.active_tab = self.pick_fallback_docked_tab();
                }
                open_task.discard()
            }
            Message::ReattachTab(tab) => {
                let target_tab = tab.as_tab_kind();
                self.active_tab = target_tab;
                self.rdp_focused = matches!(target_tab, TabKind::Rdp(_));
                self.terminal_focused = matches!(target_tab, TabKind::Ssh(_));
                let mut tasks = Vec::new();
                if let Some(wid) = self.detached_window_for(tab) {
                    self.detached_windows.remove(&wid);
                    tasks.push(iced::window::close(wid));
                }
                let restore = self.restore_from_tray();
                tasks.push(restore);
                if let Some(main_id) = self.main_window_id {
                    self.focused_window = Some(main_id);
                }
                Task::batch(tasks)
            }
            Message::FocusDetachedTab(tab) => {
                if let Some(wid) = self.detached_window_for(tab) {
                    return Task::batch([
                        iced::window::minimize(wid, false),
                        iced::window::gain_focus(wid),
                    ]);
                }
                Task::none()
            }
            Message::WindowCloseRequested(id) => {
                if let Some(tab) = self.detached_windows.remove(&id) {
                    if self.focused_window == Some(id) {
                        self.focused_window = self.main_window_id;
                    }
                    let close_session_task = match tab {
                        DetachedTab::Rdp(sid) => self.update(Message::CloseRdpTab(sid)),
                        DetachedTab::Ssh(sid) => self.update(Message::CloseSshTab(sid)),
                        DetachedTab::Sftp(sid) => self.update(Message::CloseSftpTab(sid)),
                    };
                    return Task::batch([close_session_task, iced::window::close(id)]);
                }
                if self.main_window_id != Some(id) {
                    return iced::window::close(id);
                }
                if !self.config.systray_enabled {
                    return self.shutdown_and_exit();
                }
                match self.config.close_behavior {
                    CloseBehavior::MinimizeToTray => self.minimize_to_tray(),
                    CloseBehavior::ExitApp => self.shutdown_and_exit(),
                    CloseBehavior::AskEveryTime => {
                        self.tray_available = crate::tray::set_tray_enabled(true);
                        if !self.tray_available {
                            return self.shutdown_and_exit();
                        }
                        self.close_prompt = Some(ClosePromptState {
                            dont_ask_again: false,
                            active_sessions: self.active_session_count(),
                        });
                        Task::none()
                    }
                }
            }
            Message::TrayEvent(action) => match action {
                TrayAction::ShowWindow => self.restore_from_tray(),
                TrayAction::HideWindow => self.minimize_to_tray(),
                TrayAction::LockVault => {
                    let restore = self.restore_from_tray();
                    let lock = if self.screen == Screen::Workspace {
                        self.update(Message::LockVault)
                    } else {
                        Task::none()
                    };
                    Task::batch([restore, lock])
                }
                TrayAction::Quit => self.shutdown_and_exit(),
            },
            Message::ClosePromptDontAskChanged(v) => {
                if let Some(cp) = &mut self.close_prompt {
                    cp.dont_ask_again = v;
                }
                Task::none()
            }
            Message::ClosePromptCancel => {
                self.close_prompt = None;
                Task::none()
            }
            Message::ClosePromptConfirmTray => {
                let persist = self
                    .close_prompt
                    .as_ref()
                    .is_some_and(|cp| cp.dont_ask_again);
                self.close_prompt = None;
                let sync_task = if persist {
                    self.config.close_behavior = CloseBehavior::MinimizeToTray;
                    self.persist_preferences_and_sync(true)
                } else {
                    Task::none()
                };
                let hide_task = self.minimize_to_tray();
                Task::batch([sync_task, hide_task])
            }
            Message::ClosePromptConfirmExit => {
                let persist = self
                    .close_prompt
                    .as_ref()
                    .is_some_and(|cp| cp.dont_ask_again);
                self.close_prompt = None;
                if persist {
                    self.config.close_behavior = CloseBehavior::ExitApp;
                    let sync_task = self.persist_preferences_and_sync(true);
                    let drive_sync_started = self.screen == Screen::Workspace
                        && self.config.google_tokens.is_some()
                        && self.drive_vault.is_some()
                        && self.sync_busy;
                    if drive_sync_started {
                        self.pending_exit_after_sync = true;
                        self.set_status(
                            "Salvando preferência no Google Drive antes de encerrar...",
                            false,
                        );
                        let timeout_task = Task::perform(
                            async {
                                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                            },
                            |()| Message::ForceExitTimeout,
                        );
                        return Task::batch([sync_task, timeout_task]);
                    }
                    let _ = sync_task;
                }
                self.shutdown_and_exit()
            }
            Message::ForceExitTimeout => {
                if self.pending_exit_after_sync {
                    self.shutdown_and_exit()
                } else {
                    Task::none()
                }
            }
            Message::ChangePwCurrentChanged(v) => {
                self.change_pw_current = v;
                Task::none()
            }
            Message::ChangePwNewChanged(v) => {
                self.change_pw_new = v;
                Task::none()
            }
            Message::ChangePwConfirmChanged(v) => {
                self.change_pw_confirm = v;
                Task::none()
            }
            Message::SubmitChangeMasterPassword => {
                if self.change_pw_current != self.master_password {
                    self.set_status("Senha mestra atual incorreta.", true);
                    return Task::none();
                }
                if self.change_pw_new.len() < 8 {
                    self.set_status("Nova senha mestra deve ter ao menos 8 caracteres.", true);
                    return Task::none();
                }
                if self.change_pw_new != self.change_pw_confirm {
                    self.set_status("Nova senha e confirmação não coincidem.", true);
                    return Task::none();
                }
                let new_pw = self.change_pw_new.clone();
                let has_drive = self.drive_vault.is_some();
                self.master_password = new_pw.clone();
                self.change_pw_current.clear();
                self.change_pw_new.clear();
                self.change_pw_confirm.clear();
                self.set_status("Re-criptografando cofres...", false);

                Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let lk = DerivedVaultKey::derive_new(&new_pw)?;
                            let dk = if has_drive {
                                Some(DerivedVaultKey::derive_new(&new_pw)?)
                            } else {
                                None
                            };
                            Ok((lk, dk))
                        })
                        .await
                        .map_err(|e| e.to_string())?
                        .map_err(|e: anyhow::Error| e.to_string())
                    },
                    Message::PasswordReencrypted,
                )
            }
            Message::PasswordReencrypted(res) => match res {
                Ok((lk, dk)) => {
                    self.local_key = Some(lk);
                    self.local_vault.bump_revision();
                    let mut tasks = vec![self.save_scope_async(StorageScope::Local)];
                    if let (Some(dv), Some(drive_k)) = (&mut self.drive_vault, dk) {
                        dv.bump_revision();
                        self.drive_key = Some(drive_k);
                        tasks.push(self.save_scope_async(StorageScope::Drive));
                    }
                    self.set_status("Senha mestra alterada e cofres re-criptografados!", false);
                    Task::batch(tasks)
                }
                Err(e) => {
                    self.set_status(format!("Erro ao re-criptografar: {e}"), true);
                    Task::none()
                }
            },

            // RDM Import
            Message::ImportScopeChanged(scope) => {
                if scope == StorageScope::Drive && self.drive_vault.is_none() {
                    self.set_status("Conecte e desbloqueie o Google Drive primeiro.", true);
                    return Task::none();
                }
                self.import_scope = scope;
                Task::none()
            }
            Message::PickRdmImportFile => Task::perform(
                async {
                    rfd::AsyncFileDialog::new()
                        .set_title("Importar conexões (.rdm / .rdg / .rdp / .csv / .json)")
                        .add_filter(
                            "Todos os suportados (.rdm, .rdg, .rdp, .xml, .csv, .json)",
                            &["rdm", "rdg", "rdp", "xml", "csv", "json"],
                        )
                        .add_filter("Windows RDP (.rdp)", &["rdp"])
                        .add_filter("RDCMan (.rdg)", &["rdg"])
                        .add_filter(
                            "Devolutions RDM (.rdm, .xml, .csv, .json)",
                            &["rdm", "xml", "csv", "json"],
                        )
                        .pick_files()
                        .await
                        .map(|list| list.into_iter().map(|h| h.path().to_path_buf()).collect())
                        .unwrap_or_default()
                },
                Message::RdmImportFilePicked,
            ),
            Message::RdmImportFilePicked(paths) => {
                if paths.is_empty() {
                    return Task::none();
                }
                let target_scope = if self.import_scope == StorageScope::Drive
                    && self.drive_vault.is_some()
                {
                    StorageScope::Drive
                } else {
                    StorageScope::Local
                };
                let Some(v) = self.vault_mut(target_scope) else {
                    return Task::none();
                };
                let mut total = crate::import::rdm::ImportReport::default();
                let mut errors: Vec<String> = Vec::new();
                for path in &paths {
                    match crate::import::rdm::import_from_path(v, path) {
                        Ok(report) => total.merge(&report),
                        Err(e) => {
                            let fname = path
                                .file_name()
                                .and_then(|n| n.to_str())
                                .unwrap_or("arquivo");
                            errors.push(format!("{fname}: {e}"));
                        }
                    }
                }
                if errors.is_empty() {
                    self.set_status(
                        format!("[{}] {}", target_scope.short_badge(), total.summary()),
                        false,
                    );
                } else if total.imported_connections > 0 || total.created_folders > 0 {
                    self.set_status(
                        format!(
                            "[{}] {} • Erros: {}",
                            target_scope.short_badge(),
                            total.summary(),
                            errors.join(" | ")
                        ),
                        true,
                    );
                } else {
                    self.set_status(format!("Erro ao importar: {}", errors.join(" | ")), true);
                }
                if total.imported_connections > 0 || total.created_folders > 0 {
                    return self.save_scope_async(target_scope);
                }
                Task::none()
            }

            Message::ClearStatus => {
                self.status_message.clear();
                self.status_is_error = false;
                Task::none()
            }

            // Global Keyboard
            Message::KeyboardEvent(win_id, evt) => {
                if let Some(&detached) = self.detached_windows.get(&win_id) {
                    self.focused_window = Some(win_id);
                    if self.screen != Screen::Workspace {
                        return Task::none();
                    }
                    return match detached {
                        DetachedTab::Rdp(id) => {
                            self.rdp_focused = true;
                            self.handle_rdp_keyboard(id, &evt)
                        }
                        DetachedTab::Ssh(id) => {
                            self.terminal_focused = true;
                            self.handle_ssh_keyboard(id, &evt)
                        }
                        DetachedTab::Sftp(_) => {
                            if let iced::keyboard::Event::KeyPressed {
                                key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
                                modifiers,
                                ..
                            } = &evt
                            {
                                if !modifiers.control() && !modifiers.alt() && !modifiers.logo() {
                                    return if modifiers.shift() {
                                        iced::widget::operation::focus_previous()
                                    } else {
                                        iced::widget::operation::focus_next()
                                    };
                                }
                            }
                            Task::none()
                        }
                    };
                }

                if let iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Tab),
                    modifiers,
                    ..
                } = &evt
                {
                    if !modifiers.control() && !modifiers.alt() && !modifiers.logo() {
                        let any_modal = self.close_prompt.is_some()
                            || self.rdp_prompt.is_some()
                            || self.connection_form.is_some()
                            || self.folder_form.is_some()
                            || self.quick_move_host.is_some()
                            || self.quick_rename_host.is_some()
                            || self.confirm_delete.is_some()
                            || self.creating_folder;
                        let remote_session_focused = self.screen == Screen::Workspace
                            && !any_modal
                            && ((matches!(self.active_tab, TabKind::Ssh(id) if !self.is_tab_detached(DetachedTab::Ssh(id)))
                                && self.terminal_focused)
                                || (matches!(self.active_tab, TabKind::Rdp(id) if !self.is_tab_detached(DetachedTab::Rdp(id)))
                                    && self.rdp_focused));

                        if !remote_session_focused {
                            if self.rdp_prompt.is_some() {
                                let shift = modifiers.shift();
                                let user_id = iced::widget::Id::new(rdp_prompt::RDP_PROMPT_USER_ID);
                                let dom_id =
                                    iced::widget::Id::new(rdp_prompt::RDP_PROMPT_DOMAIN_ID);
                                let pass_id =
                                    iced::widget::Id::new(rdp_prompt::RDP_PROMPT_PASS_ID);
                                if shift {
                                    return iced::widget::operation::is_focused(pass_id.clone())
                                        .then(move |on_pass| {
                                            if on_pass {
                                                iced::widget::operation::focus(dom_id.clone())
                                            } else {
                                                let u = user_id.clone();
                                                let p = pass_id.clone();
                                                iced::widget::operation::is_focused(dom_id.clone())
                                                    .then(move |on_dom| {
                                                        if on_dom {
                                                            iced::widget::operation::focus(
                                                                u.clone(),
                                                            )
                                                        } else {
                                                            iced::widget::operation::focus(
                                                                p.clone(),
                                                            )
                                                        }
                                                    })
                                            }
                                        });
                                } else {
                                    return iced::widget::operation::is_focused(user_id.clone())
                                        .then(move |on_user| {
                                            if on_user {
                                                iced::widget::operation::focus(dom_id.clone())
                                            } else {
                                                let u = user_id.clone();
                                                let p = pass_id.clone();
                                                iced::widget::operation::is_focused(dom_id.clone())
                                                    .then(move |on_dom| {
                                                        if on_dom {
                                                            iced::widget::operation::focus(
                                                                p.clone(),
                                                            )
                                                        } else {
                                                            iced::widget::operation::focus(
                                                                u.clone(),
                                                            )
                                                        }
                                                    })
                                            }
                                        });
                                }
                            }
                            return if modifiers.shift() {
                                iced::widget::operation::focus_previous()
                            } else {
                                iced::widget::operation::focus_next()
                            };
                        }
                    }
                }
                if let iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                } = &evt
                {
                    if self.close_prompt.is_some() {
                        self.close_prompt = None;
                        return Task::none();
                    }
                }
                if self.screen != Screen::Workspace {
                    return Task::none();
                }
                if let iced::keyboard::Event::KeyPressed {
                    key: iced::keyboard::Key::Named(iced::keyboard::key::Named::Escape),
                    ..
                } = &evt
                {
                    if self.rdp_prompt.is_some() {
                        self.rdp_prompt = None;
                        return Task::none();
                    }
                    if self.connection_form.is_some() {
                        self.connection_form = None;
                        return Task::none();
                    }
                    if self.folder_form.is_some() {
                        self.folder_form = None;
                        return Task::none();
                    }
                    if self.quick_move_host.is_some() {
                        self.quick_move_host = None;
                        return Task::none();
                    }
                    if self.quick_rename_host.is_some() {
                        self.quick_rename_host = None;
                        return Task::none();
                    }
                    if self.confirm_delete.is_some() {
                        self.confirm_delete = None;
                        return Task::none();
                    }
                    if self.creating_folder {
                        self.creating_folder = false;
                        self.new_folder_parent_id = None;
                        return Task::none();
                    }
                }
                if self.close_prompt.is_some()
                    || self.rdp_prompt.is_some()
                    || self.connection_form.is_some()
                    || self.folder_form.is_some()
                    || self.quick_move_host.is_some()
                    || self.quick_rename_host.is_some()
                    || self.confirm_delete.is_some()
                    || self.creating_folder
                {
                    return Task::none();
                }
                if let TabKind::Rdp(id) = self.active_tab {
                    if self.rdp_focused && !self.is_tab_detached(DetachedTab::Rdp(id)) {
                        return self.handle_rdp_keyboard(id, &evt);
                    }
                }
                if let TabKind::Ssh(id) = self.active_tab {
                    if self.terminal_focused && !self.is_tab_detached(DetachedTab::Ssh(id)) {
                        return self.handle_ssh_keyboard(id, &evt);
                    }
                }
                Task::none()
            }
        }
    }

    fn handle_rdp_keyboard(&mut self, id: Uuid, evt: &iced::keyboard::Event) -> Task<Message> {
        let mut extra_tasks: Vec<Task<Message>> = Vec::new();
        if let Some(session) = self.rdp_sessions.iter_mut().find(|s| s.id == id) {
            match evt {
                iced::keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    ..
                } => {
                    if let iced::keyboard::key::Physical::Code(code) = physical_key {
                        if modifiers.control()
                            && !modifiers.alt()
                            && !modifiers.logo()
                            && *code == iced::keyboard::key::Code::KeyV
                            && session.connection.rdp.clipboard
                        {
                            extra_tasks.push(iced::clipboard::read().map(move |opt| {
                                Message::RdpPushClipboardData(id, opt)
                            }));
                        }
                    }

                    let mut sent_unicode = false;
                    if !modifiers.control() && !modifiers.alt() && !modifiers.logo() {
                        if let iced::keyboard::Key::Character(s) = key.as_ref() {
                            let mut chars = s.chars();
                            if let (Some(ch), None) = (chars.next(), chars.next()) {
                                if !ch.is_control() {
                                    if let Some(tx) = &session.cmd_tx {
                                        let _ = tx.send(RdpCommand::UnicodeKey {
                                            ch,
                                            pressed: true,
                                        });
                                    }
                                    if let iced::keyboard::key::Physical::Code(code) = physical_key
                                    {
                                        session.pressed_unicode.insert(*code, ch);
                                    }
                                    sent_unicode = true;
                                }
                            }
                        }
                    }

                    if !sent_unicode {
                        if let iced::keyboard::key::Physical::Code(code) = physical_key {
                            if let Some((scancode, extended)) =
                                rdp_view::map_physical_code_to_scancode(*code)
                            {
                                if let Some(tx) = &session.cmd_tx {
                                    let _ = tx.send(RdpCommand::Key {
                                        scancode,
                                        extended,
                                        pressed: true,
                                    });
                                }
                            }
                        }
                    }
                }
                iced::keyboard::Event::KeyReleased {
                    physical_key: iced::keyboard::key::Physical::Code(code),
                    ..
                } => {
                    if let Some(ch) = session.pressed_unicode.remove(code) {
                        if let Some(tx) = &session.cmd_tx {
                            let _ = tx.send(RdpCommand::UnicodeKey { ch, pressed: false });
                        }
                    } else if let Some((scancode, extended)) =
                        rdp_view::map_physical_code_to_scancode(*code)
                    {
                        if let Some(tx) = &session.cmd_tx {
                            let _ = tx.send(RdpCommand::Key {
                                scancode,
                                extended,
                                pressed: false,
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        if extra_tasks.is_empty() {
            Task::none()
        } else {
            Task::batch(extra_tasks)
        }
    }

    fn handle_ssh_keyboard(&mut self, id: Uuid, evt: &iced::keyboard::Event) -> Task<Message> {
        if let Some(session) = self.ssh_sessions.iter_mut().find(|s| s.id == id) {
            let app_cursor = session.parser.screen().application_cursor();
            match ssh_view::translate_key_event(evt, app_cursor) {
                ssh_view::KeyTranslation::Bytes(bytes) => {
                    session.parser.screen_mut().set_scrollback(0);
                    session.cache.clear();
                    if let Some(tx) = &session.cmd_tx {
                        let _ = tx.send(SshCommand::Input(bytes));
                    }
                }
                ssh_view::KeyTranslation::Paste => {
                    return iced::clipboard::read()
                        .map(move |opt| Message::SshPasteClipboard(id, opt));
                }
                ssh_view::KeyTranslation::Copy => {
                    if session.connection.ssh.clipboard {
                        let sel = session
                            .selection
                            .filter(|(a, b)| a != b)
                            .map(|_| extract_ssh_selection(session))
                            .filter(|s| !s.is_empty());
                        let contents =
                            sel.unwrap_or_else(|| session.parser.screen().contents());
                        return iced::clipboard::write(contents);
                    }
                }
                ssh_view::KeyTranslation::None => {}
            }
        }
        Task::none()
    }

    fn sftp_list_dir(&mut self, id: Uuid, path: String) -> Task<Message> {
        let Some(s) = self.sftp_sessions.iter_mut().find(|s| s.id == id) else {
            return Task::none();
        };
        let Some(handle) = s.handle.clone() else {
            return Task::none();
        };
        s.busy = true;
        Task::perform(
            async move { handle.list_dir(path).await.map_err(|e| e.to_string()) },
            move |res| Message::SftpDirListed(id, res),
        )
    }

    pub fn view(&self) -> Element<'_, Message> {
        let dark = self.config.dark_mode;
        let p = palette(dark);

        let main_area: Element<'_, Message> = match self.screen {
            Screen::Locked => self.view_lock_screen(),
            Screen::Workspace => {
                let content: Element<'_, Message> = if let Some(form) = &self.connection_form {
                    connection_form::view_connection_form(self, form)
                } else if let Some(form) = &self.folder_form {
                    folder_form::view_folder_form(self, form)
                } else {
                    match self.active_tab {
                        TabKind::Dashboard => dashboard::view_dashboard(self),
                        TabKind::HostDetails => {
                            if let Some((scope, conn)) = self
                                .selected_connection_id
                                .and_then(|id| self.find_connection(id))
                            {
                                host_details::view_host_details(self, conn, scope)
                            } else {
                                dashboard::view_dashboard(self)
                            }
                        }
                        TabKind::Settings => settings_view::view_settings(self),
                        TabKind::Rdp(id) => {
                            if self.is_tab_detached(DetachedTab::Rdp(id)) {
                                self.view_detached_placeholder(DetachedTab::Rdp(id), dark)
                            } else if let Some(s) = self.rdp_sessions.iter().find(|s| s.id == id) {
                                let main_focused =
                                    self.rdp_focused && self.focused_window == self.main_window_id;
                                rdp_view::view_rdp_tab(s, main_focused, false, dark)
                            } else {
                                dashboard::view_dashboard(self)
                            }
                        }
                        TabKind::Ssh(id) => {
                            if self.is_tab_detached(DetachedTab::Ssh(id)) {
                                self.view_detached_placeholder(DetachedTab::Ssh(id), dark)
                            } else if let Some(s) = self.ssh_sessions.iter().find(|s| s.id == id) {
                                ssh_view::view_ssh_tab(s, false, dark)
                            } else {
                                dashboard::view_dashboard(self)
                            }
                        }
                        TabKind::Sftp(id) => {
                            if self.is_tab_detached(DetachedTab::Sftp(id)) {
                                self.view_detached_placeholder(DetachedTab::Sftp(id), dark)
                            } else if let Some(s) = self.sftp_sessions.iter().find(|s| s.id == id) {
                                sftp_view::view_sftp_tab(s, false, dark)
                            } else {
                                dashboard::view_dashboard(self)
                            }
                        }
                    }
                };

                let mut ws_col = column![tab_bar::view_tab_bar(self)];

                if let Some(upd) = &self.available_update {
                    if !self.update_banner_dismissed
                        && upd.version != self.config.ignored_update_version
                    {
                        let banner_text = if self.update_applying {
                            format!(
                                "Baixando e instalando atualização v{}...",
                                upd.version
                            )
                        } else {
                            format!(
                                "Nova versão v{} disponível no GitHub!",
                                upd.version
                            )
                        };
                        let mut banner_row = row![
                            text(banner_text).size(12).color(p.text_primary),
                            Space::new().width(Length::Fill),
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center);

                        if !self.update_applying {
                            let apply_label = if upd.asset.is_some() {
                                "Atualizar Agora"
                            } else {
                                "Baixar Manualmente"
                            };
                            banner_row = banner_row
                                .push(
                                    button(text(apply_label).size(11))
                                        .padding([4, 10])
                                        .style(primary_button(dark))
                                        .on_press(Message::StartUpdateInstall),
                                )
                                .push(
                                    button(text("Ver no GitHub ↗").size(11))
                                        .padding([4, 10])
                                        .style(secondary_button(dark))
                                        .on_press(Message::OpenUpdateReleasePage),
                                )
                                .push(
                                    button(text("Depois").size(11))
                                        .padding([4, 10])
                                        .style(secondary_button(dark))
                                        .on_press(Message::DismissUpdateBanner),
                                );
                        }

                        ws_col = ws_col.push(
                            container(banner_row)
                                .padding([6, 14])
                                .width(Length::Fill)
                                .style(crate::theme::badge_style(p.accent)),
                        );
                    }
                }

                ws_col
                    .push(
                        row![
                            sidebar::view_sidebar(self),
                            container(content)
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .style(main_bg(dark)),
                        ]
                        .height(Length::Fill),
                    )
                    .height(Length::Fill)
                    .into()
            }
        };

        let mut status_row = row![
            container(
                scrollable(
                    text(&self.status_message)
                        .size(12)
                        .color(if self.status_is_error {
                            if crate::theme::active_theme().has_background_image {
                                iced::Color::WHITE
                            } else {
                                p.danger
                            }
                        } else {
                            p.text_muted
                        }),
                )
                .height(Length::Shrink),
            )
            .width(Length::Fill)
            .max_height(48),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        if self.status_is_error && !self.status_message.is_empty() {
            status_row = status_row.push(
                button(text("×").size(12))
                    .padding([2, 7])
                    .style(secondary_button(dark))
                    .on_press(Message::ClearStatus),
            );
        }

        status_row = status_row.push(
            text(format!(
                "v{} • {}",
                env!("CARGO_PKG_VERSION"),
                if cfg!(target_os = "windows") {
                    "Windows"
                } else {
                    "Linux"
                }
            ))
            .size(11)
            .color(p.text_muted),
        );

        let status_bar = container(status_row)
            .padding([5, 12])
            .width(Length::Fill)
            .max_height(64)
            .style(status_bar_style(dark, self.status_is_error));

        let base: Element<'_, Message> = container(column![main_area, status_bar].height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(main_bg(dark))
            .into();

        let base: Element<'_, Message> = if let Some(bg_handle) = &self.background_image {
            let appearance = crate::theme::active_theme();
            stack![
                iced::widget::image(bg_handle.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(iced::ContentFit::Cover),
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(crate::theme::overlay_scrim_style(appearance)),
                base,
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            base
        };

        if let Some(cp) = &self.close_prompt {
            let drive_connected =
                self.config.google_tokens.is_some() && self.drive_vault.is_some();
            stack![
                base,
                close_prompt::view_close_prompt(cp, drive_connected, dark)
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else if let Some(prompt) = &self.rdp_prompt {
            stack![base, rdp_prompt::view_rdp_prompt(prompt, dark)]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            base
        }
    }

    fn view_lock_screen(&self) -> Element<'_, Message> {
        let dark = self.config.dark_mode;
        let p = palette(dark);

        let has_existing_vault = self.local_envelope.is_some()
            || self.drive_cache_envelope.is_some()
            || self.remote_envelope.is_some();

        let drive_env = self
            .remote_envelope
            .as_ref()
            .or(self.drive_cache_envelope.as_ref());

        let vault_source_label = match (&self.local_envelope, drive_env) {
            (Some(loc), Some(rem)) => format!(
                "Cofre Local (rev. {}) e Google Drive (rev. {}) detectados.",
                loc.revision, rem.revision
            ),
            (Some(loc), None) => format!("Cofre Local detectado (rev. {}).", loc.revision),
            (None, Some(rem)) => format!(
                "Cofre encontrado no Google Drive (rev. {})! Pronto para restaurar.",
                rem.revision
            ),
            (None, None) => "Nenhum cofre encontrado ainda neste dispositivo.".to_string(),
        };

        let google_section = {
            let status = if let Some(tokens) = &self.config.google_tokens {
                format!("Gmail conectado: {}", tokens.email)
            } else {
                "Entre com seu Gmail para carregar suas conexões do Google Drive (suas conexões locais ficam separadas na pasta Local)."
                    .to_string()
            };

            let mut buttons = row![].spacing(8).align_y(Alignment::Center);
            if self.config.google_tokens.is_some() {
                buttons = buttons.push(
                    button(text("Desconectar Gmail").size(12))
                        .padding([7, 12])
                        .style(secondary_button(dark))
                        .on_press(Message::GoogleSignOut),
                );
            } else {
                buttons = buttons.push(
                    button(
                        text(if self.auth_busy {
                            "Aguardando navegador..."
                        } else {
                            "Entrar com Google (Gmail)"
                        })
                        .size(13),
                    )
                    .padding([8, 14])
                    .style(primary_button(dark))
                    .on_press(Message::GoogleSignIn),
                );
            }
            buttons = buttons.push(
                button(text("Configurar OAuth").size(12))
                    .padding([7, 12])
                    .style(secondary_button(dark))
                    .on_press(Message::ToggleLockOAuthSetup),
            );

            let header_col = column![
                text("Conta Google (Google Drive Sync)")
                    .size(14)
                    .color(p.text_primary)
                    .align_x(iced::alignment::Horizontal::Center),
                text(status)
                    .size(12)
                    .color(p.text_muted)
                    .align_x(iced::alignment::Horizontal::Center),
                buttons,
            ]
            .spacing(8)
            .align_x(Alignment::Center)
            .width(Length::Fill);

            let mut col = column![header_col].spacing(8).width(Length::Fill);

            if self.lock_show_oauth_setup {
                let mut oauth_col = column![
                    text("Google OAuth Client ID").size(11).color(p.text_muted),
                    text_input(
                        "xxxx.apps.googleusercontent.com",
                        &self.config.google_client_id
                    )
                    .on_input(Message::LockClientIdChanged)
                    .padding(7)
                    .size(12)
                    .style(input_style(dark)),
                    text("Client Secret (opcional)").size(11).color(p.text_muted),
                    text_input("GOCSPX-...", &self.config.google_client_secret)
                        .on_input(Message::LockClientSecretChanged)
                        .secure(true)
                        .padding(7)
                        .size(12)
                        .style(input_style(dark)),
                    row![
                        button(
                            text(if self.show_oauth_help {
                                "Ocultar Ajuda"
                            } else {
                                "? Como criar Client ID e Secret"
                            })
                            .size(11),
                        )
                        .padding([5, 10])
                        .style(secondary_button(dark))
                        .on_press(Message::ToggleOAuthHelp),
                    ]
                    .align_y(Alignment::Center),
                ]
                .spacing(6)
                .width(Length::Fill);

                if self.show_oauth_help {
                    oauth_col = oauth_col.push(settings_view::view_google_oauth_help(dark));
                }

                col = col.push(oauth_col);
            }

            col
        };

        let vault_action_section: Element<'_, Message> = if has_existing_vault {
            let mut unlock_btn = button(
                container(
                    text(if self.unlock_busy {
                        "Desbloqueando..."
                    } else {
                        "Desbloquear"
                    })
                    .size(14),
                )
                .width(Length::Fill)
                .center_x(Length::Fill),
            )
            .padding([10, 18])
            .width(Length::Fill)
            .style(primary_button(dark));
            if !self.unlock_busy {
                unlock_btn = unlock_btn.on_press(Message::UnlockVaultSubmit);
            }

            column![
                column![
                    text("Desbloquear Cofre")
                        .size(16)
                        .color(p.text_primary)
                        .align_x(iced::alignment::Horizontal::Center),
                    text(vault_source_label)
                        .size(12)
                        .color(p.text_muted)
                        .align_x(iced::alignment::Horizontal::Center),
                ]
                .spacing(4)
                .align_x(Alignment::Center)
                .width(Length::Fill),
                text_input("Digite sua Senha Mestra", &self.lock_password_input)
                    .on_input(Message::MasterPasswordChanged)
                    .on_submit(Message::UnlockVaultSubmit)
                    .secure(true)
                    .padding(10)
                    .style(input_style(dark)),
                unlock_btn,
            ]
            .spacing(10)
            .width(Length::Fill)
            .into()
        } else {
            let mut create_btn = button(
                container(
                    text(if self.unlock_busy {
                        "Criando cofre..."
                    } else {
                        "Criar Cofre"
                    })
                    .size(14),
                )
                .width(Length::Fill)
                .center_x(Length::Fill),
            )
            .padding([10, 18])
            .width(Length::Fill)
            .style(primary_button(dark));
            if !self.unlock_busy {
                create_btn = create_btn.on_press(Message::CreateVaultSubmit);
            }

            column![
                column![
                    text("Criar Novo Cofre Criptografado")
                        .size(16)
                        .color(p.text_primary)
                        .align_x(iced::alignment::Horizontal::Center),
                    text(vault_source_label)
                        .size(12)
                        .color(p.text_muted)
                        .align_x(iced::alignment::Horizontal::Center),
                ]
                .spacing(4)
                .align_x(Alignment::Center)
                .width(Length::Fill),
                text_input(
                    "Nova Senha Mestra (mín. 8 caracteres)",
                    &self.lock_password_input
                )
                .on_input(Message::MasterPasswordChanged)
                .secure(true)
                .padding(10)
                .style(input_style(dark)),
                text_input("Confirmar Senha Mestra", &self.lock_confirm_input)
                    .on_input(Message::ConfirmPasswordChanged)
                    .on_submit(Message::CreateVaultSubmit)
                    .secure(true)
                    .padding(10)
                    .style(input_style(dark)),
                create_btn,
            ]
            .spacing(10)
            .width(Length::Fill)
            .into()
        };

        let card = container(
            column![
                column![
                    app_logo(56.0),
                    text("Remote Access Manager")
                        .size(26)
                        .color(p.text_primary)
                        .align_x(iced::alignment::Horizontal::Center),
                    text("Linux & Windows • Cofre Local + Google Drive Criptografado")
                        .size(13)
                        .color(p.text_muted)
                        .align_x(iced::alignment::Horizontal::Center),
                ]
                .spacing(6)
                .align_x(Alignment::Center)
                .width(Length::Fill),
                Space::new().height(8),
                container(google_section)
                    .padding(14)
                    .width(Length::Fill)
                    .style(card_style(dark)),
                container(vault_action_section)
                    .padding(16)
                    .width(Length::Fill)
                    .style(card_style(dark)),
            ]
            .spacing(12)
            .width(Length::Fill),
        )
        .padding(24)
        .width(Length::Fill)
        .max_width(520)
        .style(card_style(dark));

        container(
            scrollable(
                container(card)
                    .width(Length::Fill)
                    .center_x(Length::Fill)
                    .padding(32),
            )
            .width(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
    }
}

fn pick_newest_envelope(
    a: Option<VaultEnvelope>,
    b: Option<VaultEnvelope>,
) -> Option<VaultEnvelope> {
    match (a, b) {
        (Some(ea), Some(eb)) => {
            if ea.revision > eb.revision
                || (ea.revision == eb.revision && ea.updated_at >= eb.updated_at)
            {
                Some(ea)
            } else {
                Some(eb)
            }
        }
        (Some(ea), None) => Some(ea),
        (None, Some(eb)) => Some(eb),
        (None, None) => None,
    }
}

fn unlock_vaults_blocking(
    pw: String,
    local_env: Option<VaultEnvelope>,
    drive_env: Option<VaultEnvelope>,
    legacy_loaded: bool,
    has_google: bool,
) -> Result<UnlockOutcome, String> {
    let same_legacy_id = legacy_loaded
        && local_env
            .as_ref()
            .zip(drive_env.as_ref())
            .is_some_and(|(l, d)| l.vault_id == d.vault_id);

    let (local_vault, local_key) = if same_legacy_id {
        (Vault::new(), DerivedVaultKey::derive_new(&pw).map_err(|e| e.to_string())?)
    } else if let Some(env) = &local_env {
        decrypt_vault_and_key(env, &pw).map_err(|e| e.to_string())?
    } else {
        (Vault::new(), DerivedVaultKey::derive_new(&pw).map_err(|e| e.to_string())?)
    };

    let (drive_vault, drive_key, drive_needs_password) = if let Some(denv) = &drive_env {
        match decrypt_vault_and_key(denv, &pw) {
            Ok((dv, dk)) => (Some(dv), Some(dk), false),
            Err(_) if local_env.is_some() && !same_legacy_id => (None, None, true),
            Err(e) => return Err(e.to_string()),
        }
    } else if has_google {
        let dv = Vault::new();
        let dk = DerivedVaultKey::derive_new(&pw).map_err(|e| e.to_string())?;
        (Some(dv), Some(dk), false)
    } else {
        (None, None, false)
    };

    Ok(UnlockOutcome {
        local_vault,
        local_key,
        drive_vault,
        drive_key,
        drive_needs_password,
        master_password: pw,
    })
}

fn extract_ssh_selection(session: &SshSessionState) -> String {
    let Some((a, b)) = session.selection else {
        return String::new();
    };
    if a == b {
        return String::new();
    }
    let ((r1, c1), (r2, c2)) = if a <= b { (a, b) } else { (b, a) };
    let screen = session.parser.screen();
    let (_, cols_nz) = screen.size();
    let cols = cols_nz.get();
    let raw = screen.contents_between(r1, c1, r2, (c2 + 1).min(cols));
    raw.lines()
        .map(|l| l.trim_end())
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn build_sftp_entry_from_host(conn: &ConnectionEntry) -> ConnectionEntry {
    let mut sftp_conn = conn.clone();
    let orig_proto = conn.protocol;
    sftp_conn.protocol = Protocol::Sftp;
    match orig_proto {
        Protocol::Sftp | Protocol::Ssh => {}
        Protocol::Rdp | Protocol::Vnc => {
            if sftp_conn.port == orig_proto.default_port() {
                sftp_conn.port = Protocol::Sftp.default_port();
            }
            sftp_conn.auth_method = if sftp_conn.password.is_empty() {
                AuthMethod::None
            } else {
                AuthMethod::Password
            };
        }
    }
    sftp_conn
}

pub fn load_background_image_handle(path: &str) -> Result<iced::widget::image::Handle, String> {
    let trimmed = path.trim();
    if trimmed.is_empty() {
        return Err("Caminho da imagem está vazio.".to_string());
    }
    let img = ::image::open(trimmed)
        .map_err(|e| format!("Não foi possível abrir a imagem '{trimmed}': {e}"))?;
    let resized = if img.width() > 1920 || img.height() > 1080 {
        img.resize(1920, 1080, ::image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = resized.to_rgba8();
    let (w, h) = rgba.dimensions();
    Ok(iced::widget::image::Handle::from_rgba(w, h, rgba.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_sftp_from_various_protocols() {
        let mut ssh = ConnectionEntry::new(Protocol::Ssh, "Web", "10.0.0.10");
        ssh.port = 2222;
        ssh.username = "deploy".into();
        ssh.auth_method = AuthMethod::PrivateKeyFile;
        ssh.private_key_path = "/tmp/id_ed25519".into();

        let sftp_from_ssh = build_sftp_entry_from_host(&ssh);
        assert_eq!(sftp_from_ssh.protocol, Protocol::Sftp);
        assert_eq!(sftp_from_ssh.port, 2222);
        assert_eq!(sftp_from_ssh.auth_method, AuthMethod::PrivateKeyFile);

        let mut rdp = ConnectionEntry::new(Protocol::Rdp, "Win", "10.0.0.20");
        rdp.username = "admin".into();
        rdp.password = "pw123".into();

        let sftp_from_rdp = build_sftp_entry_from_host(&rdp);
        assert_eq!(sftp_from_rdp.protocol, Protocol::Sftp);
        assert_eq!(sftp_from_rdp.port, 22);
        assert_eq!(sftp_from_rdp.auth_method, AuthMethod::Password);
    }

    #[test]
    fn detached_tab_maps_to_tab_kind() {
        let id = Uuid::new_v4();
        assert_eq!(DetachedTab::Rdp(id).as_tab_kind(), TabKind::Rdp(id));
        assert_eq!(DetachedTab::Ssh(id).as_tab_kind(), TabKind::Ssh(id));
        assert_eq!(DetachedTab::Sftp(id).as_tab_kind(), TabKind::Sftp(id));
    }
}
