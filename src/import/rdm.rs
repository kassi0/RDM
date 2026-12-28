use crate::model::{AuthMethod, ConnectionEntry, Folder, Protocol, Vault};
use anyhow::{anyhow, Context, Result};
use roxmltree::{Document, Node};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use uuid::Uuid;

#[derive(Debug, Default, Clone)]
pub struct ImportReport {
    pub imported_connections: usize,
    pub skipped_duplicates: usize,
    pub created_folders: usize,
    pub skipped_unsupported: usize,
    pub encrypted_passwords_count: usize,
}

impl ImportReport {
    pub fn merge(&mut self, other: &ImportReport) {
        self.imported_connections += other.imported_connections;
        self.skipped_duplicates += other.skipped_duplicates;
        self.created_folders += other.created_folders;
        self.skipped_unsupported += other.skipped_unsupported;
        self.encrypted_passwords_count += other.encrypted_passwords_count;
    }

    pub fn summary(&self) -> String {
        let mut parts = vec![format!(
            "Importado: {} conexões, {} pastas criadas",
            self.imported_connections, self.created_folders
        )];
        if self.skipped_duplicates > 0 {
            parts.push(format!("{} duplicadas ignoradas", self.skipped_duplicates));
        }
        if self.skipped_unsupported > 0 {
            parts.push(format!(
                "{} tipos não suportados ignorados",
                self.skipped_unsupported
            ));
        }
        if self.encrypted_passwords_count > 0 {
            parts.push(format!(
                "{} senhas criptografadas (SafePassword/DPAPI) não puderam ser lidas e ficaram em branco",
                self.encrypted_passwords_count
            ));
        }
        parts.join(" • ")
    }
}

pub fn import_from_path(vault: &mut Vault, path: &Path) -> Result<ImportReport> {
    let bytes = fs::read(path)
        .with_context(|| format!("Falha ao ler arquivo {}", path.display()))?;
    let raw_str = decode_import_text(&bytes, path)?;
    let text = raw_str.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err(anyhow!("O arquivo selecionado está vazio."));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    match ext.as_str() {
        "rdp" => import_rdp_file(vault, text, path.file_stem().and_then(|s| s.to_str())),
        "rdg" => import_rdg_xml(vault, text),
        "rdm" | "xml" => import_rdm_xml(vault, text),
        "json" => import_rdm_json(vault, text),
        "csv" => import_rdm_csv(vault, text),
        _ => {
            if text.starts_with('<') {
                import_rdm_xml(vault, text)
            } else if text.starts_with('{') || text.starts_with('[') {
                import_rdm_json(vault, text)
            } else if looks_like_rdp_file(text) {
                import_rdp_file(vault, text, path.file_stem().and_then(|s| s.to_str()))
            } else {
                import_rdm_csv(vault, text)
            }
        }
    }
}

fn looks_like_rdp_file(content: &str) -> bool {
    let lower = content.to_ascii_lowercase();
    lower.contains("full address:s:") || lower.contains("alternate full address:s:")
}

fn parse_rdp_port(raw: &str) -> Option<u16> {
    let t = raw.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u16::from_str_radix(hex, 16).ok().filter(|&p| p > 0)
    } else {
        t.parse::<u16>().ok().filter(|&p| p > 0)
    }
}

pub fn import_rdp_file(
    vault: &mut Vault,
    content: &str,
    file_stem: Option<&str>,
) -> Result<ImportReport> {
    let mut fields: HashMap<String, String> = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with(';') {
            continue;
        }
        let mut parts = trimmed.splitn(3, ':');
        let Some(key_raw) = parts.next() else {
            continue;
        };
        let Some(_kind) = parts.next() else {
            continue;
        };
        let Some(val_raw) = parts.next() else {
            continue;
        };
        let key = key_raw.trim().to_ascii_lowercase();
        let val = val_raw.trim().to_string();
        if !key.is_empty() {
            fields.insert(key, val);
        }
    }

    let raw_addr = fields
        .get("full address")
        .or_else(|| fields.get("alternate full address"))
        .map(String::as_str)
        .unwrap_or("")
        .trim();

    if raw_addr.is_empty() {
        return Err(anyhow!(
            "Arquivo .rdp não contém o campo 'full address' com o endereço do servidor."
        ));
    }

    let explicit_port = fields.get("server port").and_then(|v| parse_rdp_port(v));
    let (host, port) = split_host_and_port(raw_addr, explicit_port, Protocol::Rdp.default_port());
    if host.is_empty() {
        return Err(anyhow!(
            "Endereço de servidor inválido no campo 'full address' do arquivo .rdp."
        ));
    }

    let stem_clean = file_stem.map(str::trim).filter(|s| !s.is_empty());
    let name = match stem_clean {
        Some(stem) if !stem.eq_ignore_ascii_case("default") => stem.to_string(),
        _ => host.clone(),
    };

    let mut username = fields.get("username").cloned().unwrap_or_default();
    let mut domain = fields.get("domain").cloned().unwrap_or_default();
    if domain.is_empty() {
        if let Some((dom, usr)) = username.split_once('\\') {
            domain = dom.trim().to_string();
            username = usr.trim().to_string();
        }
    }

    let mut report = ImportReport::default();
    if fields
        .get("password 51")
        .is_some_and(|pw| !pw.trim().is_empty())
    {
        report.encrypted_passwords_count += 1;
    }

    let mut entry = ConnectionEntry::new(Protocol::Rdp, name, host);
    entry.port = port;
    entry.username = username;
    entry.rdp.domain = domain;

    if let Some(w) = fields
        .get("desktopwidth")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|&n| n > 0)
    {
        entry.rdp.width = w;
    }
    if let Some(h) = fields
        .get("desktopheight")
        .and_then(|v| v.trim().parse::<u32>().ok())
        .filter(|&n| n > 0)
    {
        entry.rdp.height = h;
    }
    if let Some(mode) = fields
        .get("screen mode id")
        .and_then(|v| v.trim().parse::<u32>().ok())
    {
        if mode == 2 {
            entry.rdp.fullscreen = true;
        } else if mode == 1 {
            entry.rdp.fullscreen = false;
        }
    }
    if let Some(clip) = fields
        .get("redirectclipboard")
        .and_then(|v| v.trim().parse::<u32>().ok())
    {
        entry.rdp.clipboard = clip != 0;
    }
    if let Some(dyn_res) = fields
        .get("dynamic resolution")
        .and_then(|v| v.trim().parse::<u32>().ok())
    {
        entry.rdp.dynamic_resolution = dyn_res != 0;
    }

    let mut notes_parts = Vec::new();
    if let Some(stem) = stem_clean {
        notes_parts.push(format!("Importado de {stem}.rdp"));
    }
    if let Some(gw) = fields
        .get("gatewayhostname")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        notes_parts.push(format!("Gateway: {}", gw.trim()));
    }
    if let Some(shell) = fields
        .get("alternate shell")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        notes_parts.push(format!("Shell alternativo: {}", shell.trim()));
    }
    if let Some(drives) = fields
        .get("drivestoredirect")
        .map(String::as_str)
        .filter(|s| !s.trim().is_empty())
    {
        notes_parts.push(format!("Drives redirecionados: {}", drives.trim()));
    }
    entry.notes = notes_parts.join(" | ");

    insert_or_skip_duplicate(vault, entry, &mut report);
    Ok(report)
}

fn decode_import_text(bytes: &[u8], path: &Path) -> Result<String> {
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let (chunks, rem) = rest.as_chunks::<2>();
        if !rem.is_empty() {
            return Err(anyhow!(
                "Arquivo UTF-16LE inválido em '{}'.",
                path.display()
            ));
        }
        let units: Vec<u16> = chunks.iter().copied().map(u16::from_le_bytes).collect();
        return String::from_utf16(&units).map_err(|_| {
            anyhow!("Falha ao decodificar UTF-16LE em '{}'.", path.display())
        });
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let (chunks, rem) = rest.as_chunks::<2>();
        if !rem.is_empty() {
            return Err(anyhow!(
                "Arquivo UTF-16BE inválido em '{}'.",
                path.display()
            ));
        }
        let units: Vec<u16> = chunks.iter().copied().map(u16::from_be_bytes).collect();
        return String::from_utf16(&units).map_err(|_| {
            anyhow!("Falha ao decodificar UTF-16BE em '{}'.", path.display())
        });
    }
    let utf8_bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8(utf8_bytes.to_vec()).map_err(|_| {
        anyhow!(
            "O arquivo '{}' não é texto UTF-8 válido (pode estar criptografado/binário). Exporte do RDM sem criptografia Master Key, ou exporte em CSV/JSON.",
            path.display()
        )
    })
}

pub fn import_rdm_xml(vault: &mut Vault, xml_content: &str) -> Result<ImportReport> {
    let trimmed = xml_content.trim_start_matches('\u{feff}').trim();
    if trimmed.contains("<EncryptedData")
        || trimmed.contains("<Encrypted>")
        || trimmed.contains("<EncryptedContent")
    {
        return Err(anyhow!(
            "Este arquivo .rdm está criptografado com Master Key no Devolutions RDM. Exporte novamente desmarcando a criptografia (ou exporte em CSV/JSON com 'Include credentials')."
        ));
    }

    let doc = Document::parse(trimmed).map_err(|e| {
        anyhow!(
            "XML inválido no arquivo ({e}). Se o arquivo estiver criptografado, exporte sem senha/Master Key ou use CSV/JSON."
        )
    })?;

    let root = doc.root_element();
    if root.tag_name().name().eq_ignore_ascii_case("RDCMan") {
        return import_rdg_doc(&doc, vault);
    }
    if root.tag_name().name().eq_ignore_ascii_case("Encrypted") {
        return Err(anyhow!(
            "Arquivo .rdm criptografado não suportado diretamente. Exporte do RDM sem Master Key ou em CSV/JSON."
        ));
    }

    let mut report = ImportReport::default();
    walk_xml_connections(root, vault, &mut report, None);

    if report.imported_connections > 0 || report.created_folders > 0 {
        vault.bump_revision();
    }

    Ok(report)
}

#[derive(Debug, Clone, Default)]
struct RdgCreds {
    username: String,
    domain: String,
    clear_password: String,
    has_encrypted_password: bool,
}

#[derive(Debug, Clone)]
struct RdgInheritedSettings {
    creds: RdgCreds,
    port: Option<u16>,
    width: Option<u32>,
    height: Option<u32>,
    fullscreen: bool,
    same_size_as_client_area: bool,
    clipboard: bool,
}

impl Default for RdgInheritedSettings {
    fn default() -> Self {
        Self {
            creds: RdgCreds::default(),
            port: None,
            width: None,
            height: None,
            fullscreen: false,
            same_size_as_client_area: true,
            clipboard: true,
        }
    }
}

pub fn import_rdg_xml(vault: &mut Vault, xml_content: &str) -> Result<ImportReport> {
    let trimmed = xml_content.trim_start_matches('\u{feff}').trim();
    let doc = Document::parse(trimmed).map_err(|e| anyhow!("XML inválido no arquivo .rdg ({e})."))?;
    if !doc
        .root_element()
        .tag_name()
        .name()
        .eq_ignore_ascii_case("RDCMan")
    {
        return Err(anyhow!(
            "Arquivo .rdg inválido: elemento raiz <RDCMan> não encontrado."
        ));
    }
    import_rdg_doc(&doc, vault)
}

fn import_rdg_doc(doc: &Document<'_>, vault: &mut Vault) -> Result<ImportReport> {
    let mut report = ImportReport::default();
    let root = doc.root_element();
    let profiles = HashMap::new();
    let settings = RdgInheritedSettings::default();

    for child in root.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        if tag.eq_ignore_ascii_case("file") || tag.eq_ignore_ascii_case("group") {
            walk_rdg_container(child, vault, &mut report, "", &profiles, &settings);
        } else if tag.eq_ignore_ascii_case("server") {
            process_rdg_server(child, vault, &mut report, "", &profiles, &settings);
        }
    }

    if report.imported_connections > 0 || report.created_folders > 0 {
        vault.bump_revision();
    }

    Ok(report)
}

fn walk_rdg_container(
    container_node: Node<'_, '_>,
    vault: &mut Vault,
    report: &mut ImportReport,
    parent_folder: &str,
    parent_profiles: &HashMap<String, RdgCreds>,
    parent_settings: &RdgInheritedSettings,
) {
    let mut profiles = parent_profiles.clone();
    collect_rdg_profiles(container_node, &mut profiles);

    let settings = merge_rdg_settings(container_node, &profiles, parent_settings);

    let raw_name = rdg_properties_text(container_node, &["name"]).unwrap_or_default();
    let folder_path = join_folder_paths(parent_folder, &raw_name);
    if !folder_path.is_empty() {
        let _ = ensure_folder_path(vault, &folder_path, report);
    }

    for child in container_node.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        if tag.eq_ignore_ascii_case("group") {
            walk_rdg_container(child, vault, report, &folder_path, &profiles, &settings);
        } else if tag.eq_ignore_ascii_case("server") {
            process_rdg_server(child, vault, report, &folder_path, &profiles, &settings);
        }
    }
}

fn process_rdg_server(
    server_node: Node<'_, '_>,
    vault: &mut Vault,
    report: &mut ImportReport,
    folder_path: &str,
    profiles: &HashMap<String, RdgCreds>,
    parent_settings: &RdgInheritedSettings,
) {
    let raw_host = rdg_properties_text(server_node, &["name"]).unwrap_or_default();
    if raw_host.trim().is_empty() {
        return;
    }

    let settings = merge_rdg_settings(server_node, profiles, parent_settings);
    let display_name = rdg_properties_text(server_node, &["displayName"]).unwrap_or_default();
    let notes = rdg_properties_text(server_node, &["comment", "description"]).unwrap_or_default();

    let (host, port) = split_host_and_port(&raw_host, settings.port, Protocol::Rdp.default_port());
    if host.is_empty() {
        return;
    }

    let entry_name = if display_name.trim().is_empty() {
        host.clone()
    } else {
        display_name.trim().to_string()
    };

    if settings.creds.has_encrypted_password && settings.creds.clear_password.is_empty() {
        report.encrypted_passwords_count += 1;
    }

    let folder_id = ensure_folder_path(vault, folder_path, report);
    let mut entry = ConnectionEntry::new(Protocol::Rdp, entry_name, host);
    entry.port = port;
    entry.folder_id = folder_id;
    entry.username = settings.creds.username.trim().to_string();
    entry.password = settings.creds.clear_password;
    entry.notes = notes;

    let domain = settings.creds.domain.trim();
    if domain == "." && (entry.username.starts_with(".\\") || entry.username.starts_with("./")) {
        entry.rdp.domain = String::new();
    } else {
        entry.rdp.domain = domain.to_string();
    }

    entry.rdp.fullscreen = settings.fullscreen;
    entry.rdp.dynamic_resolution = settings.same_size_as_client_area;
    entry.rdp.clipboard = settings.clipboard;
    if let Some(w) = settings.width.filter(|&v| v >= 640) {
        entry.rdp.width = w;
    }
    if let Some(h) = settings.height.filter(|&v| v >= 480) {
        entry.rdp.height = h;
    }

    insert_or_skip_duplicate(vault, entry, report);
}

fn collect_rdg_profiles(node: Node<'_, '_>, profiles: &mut HashMap<String, RdgCreds>) {
    for child in node.children().filter(|n| n.is_element()) {
        if child.tag_name().name().eq_ignore_ascii_case("credentialsProfiles") {
            for prof in child.children().filter(|n| {
                n.is_element()
                    && n.tag_name()
                        .name()
                        .eq_ignore_ascii_case("credentialsProfile")
            }) {
                let Some(profile_name) = xml_text(prof, &["profileName"]) else {
                    continue;
                };
                let (clear_pw, has_enc_pw) = parse_rdg_password(prof);
                profiles.insert(
                    profile_name.trim().to_ascii_lowercase(),
                    RdgCreds {
                        username: xml_text(prof, &["userName", "username"]).unwrap_or_default(),
                        domain: xml_text(prof, &["domain"]).unwrap_or_default(),
                        clear_password: clear_pw.unwrap_or_default(),
                        has_encrypted_password: has_enc_pw,
                    },
                );
            }
        }
    }
}

fn merge_rdg_settings(
    node: Node<'_, '_>,
    profiles: &HashMap<String, RdgCreds>,
    parent: &RdgInheritedSettings,
) -> RdgInheritedSettings {
    let mut out = parent.clone();

    for child in node.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        if tag.eq_ignore_ascii_case("logonCredentials") && !rdg_inherits_parent(child) {
            let mut creds = RdgCreds::default();
            if let Some(profile_name) = xml_text(child, &["profileName"]) {
                if let Some(found) = profiles.get(&profile_name.trim().to_ascii_lowercase()) {
                    creds = found.clone();
                }
            }
            if let Some(u) = xml_text(child, &["userName", "username"]) {
                creds.username = u;
            }
            if let Some(d) = xml_text(child, &["domain"]) {
                creds.domain = d;
            }
            let (clear_pw, has_enc_pw) = parse_rdg_password(child);
            if let Some(pw) = clear_pw {
                creds.clear_password = pw;
                creds.has_encrypted_password = false;
            } else if has_enc_pw {
                creds.clear_password.clear();
                creds.has_encrypted_password = true;
            }
            out.creds = creds;
        } else if tag.eq_ignore_ascii_case("connectionSettings") && !rdg_inherits_parent(child) {
            out.port = xml_text(child, &["port"])
                .and_then(|s| s.parse::<u16>().ok())
                .filter(|&p| p > 0);
        } else if tag.eq_ignore_ascii_case("remoteDesktop") && !rdg_inherits_parent(child) {
            if let Some(fs) = xml_text(child, &["fullScreen"]) {
                out.fullscreen = parse_bool(&fs);
            }
            if let Some(same) = xml_text(child, &["sameSizeAsClientArea"]) {
                out.same_size_as_client_area = parse_bool(&same);
            }
            if let Some(size_str) = xml_text(child, &["size"]) {
                if let Some((w, h)) = parse_rdg_size(&size_str) {
                    out.width = Some(w);
                    out.height = Some(h);
                }
            }
            if let Some(w) = xml_text(child, &["width"]).and_then(|s| s.parse::<u32>().ok()) {
                out.width = Some(w);
            }
            if let Some(h) = xml_text(child, &["height"]).and_then(|s| s.parse::<u32>().ok()) {
                out.height = Some(h);
            }
        } else if tag.eq_ignore_ascii_case("localResources") && !rdg_inherits_parent(child) {
            if let Some(clip) = xml_text(child, &["redirectClipboard"]) {
                out.clipboard = parse_bool(&clip);
            }
        }
    }

    out
}

fn rdg_inherits_parent(section: Node<'_, '_>) -> bool {
    section
        .attribute("inherit")
        .is_none_or(|v| v.trim().eq_ignore_ascii_case("FromParent"))
}

fn rdg_properties_text(parent: Node<'_, '_>, names: &[&str]) -> Option<String> {
    for child in parent.children().filter(|n| n.is_element()) {
        if child.tag_name().name().eq_ignore_ascii_case("properties") {
            if let Some(v) = xml_text(child, names) {
                return Some(v);
            }
        }
    }
    xml_text(parent, names)
}

fn parse_rdg_password(parent: Node<'_, '_>) -> (Option<String>, bool) {
    for child in parent.children().filter(|n| n.is_element()) {
        if child.tag_name().name().eq_ignore_ascii_case("password") {
            let txt = child.text().map(str::trim).unwrap_or("");
            if txt.is_empty() {
                return (None, false);
            }
            let store_clear = child
                .attribute("storeAsClearText")
                .is_some_and(parse_bool);
            if store_clear {
                return (Some(txt.to_string()), false);
            }
            return (None, true);
        }
    }
    (None, false)
}

fn parse_rdg_size(raw: &str) -> Option<(u32, u32)> {
    let lower = raw.trim().to_ascii_lowercase();
    let (w_str, h_str) = lower.split_once('x')?;
    let w = w_str.trim().parse::<u32>().ok()?;
    let h = h_str.trim().parse::<u32>().ok()?;
    Some((w, h))
}

fn walk_xml_connections(
    node: Node<'_, '_>,
    vault: &mut Vault,
    report: &mut ImportReport,
    inherited_folder_path: Option<&str>,
) {
    for child in node.children().filter(|n| n.is_element()) {
        let tag = child.tag_name().name();
        if tag.eq_ignore_ascii_case("Connection") {
            process_xml_connection(child, vault, report, inherited_folder_path);
        } else {
            walk_xml_connections(child, vault, report, inherited_folder_path);
        }
    }
}

fn process_xml_connection(
    conn_node: Node<'_, '_>,
    vault: &mut Vault,
    report: &mut ImportReport,
    inherited_folder_path: Option<&str>,
) {
    let conn_type = xml_text(conn_node, &["ConnectionType", "Type"]).unwrap_or_default();
    let name = xml_text(conn_node, &["Name"]).unwrap_or_default();
    let raw_group = xml_text(conn_node, &["Group"]).unwrap_or_default();

    let effective_group = if raw_group.trim().is_empty() {
        inherited_folder_path.unwrap_or("").to_string()
    } else {
        raw_group
    };

    if is_group_type(&conn_type) {
        let full_folder = join_folder_paths(&effective_group, &name);
        let _ = ensure_folder_path(vault, &full_folder, report);
        for sub_container in conn_node.children().filter(|n| n.is_element()) {
            let tag = sub_container.tag_name().name();
            if tag.eq_ignore_ascii_case("SubConnections")
                || tag.eq_ignore_ascii_case("Connections")
                || tag.eq_ignore_ascii_case("ArrayOfConnection")
            {
                walk_xml_connections(sub_container, vault, report, Some(&full_folder));
            }
        }
        return;
    }

    if let Some(proto) = map_connection_type(&conn_type) {
        let folder_id = ensure_folder_path(vault, &effective_group, report);

        let sub_blocks = xml_sub_blocks(conn_node);
        let raw_host = xml_lookup(conn_node, &sub_blocks, &["Host", "Url", "HostName", "Server"])
            .unwrap_or_default();
        let explicit_port = xml_lookup(
            conn_node,
            &sub_blocks,
            &["Port", "HostPort", "RDPPort", "SSHPort", "VNCPort", "FtpPort"],
        )
        .and_then(|s| s.trim().parse::<u16>().ok())
        .filter(|&p| p > 0);

        let (host, port) = split_host_and_port(&raw_host, explicit_port, proto.default_port());

        if !host.is_empty() {
            let username = xml_lookup(
                conn_node,
                &sub_blocks,
                &["UserName", "Username", "User"],
            )
            .unwrap_or_default();
            let domain = xml_lookup(conn_node, &sub_blocks, &["Domain"]).unwrap_or_default();
            let notes = xml_lookup(conn_node, &sub_blocks, &["Description", "Notes"])
                .unwrap_or_default();

            let clear_pw = xml_lookup(
                conn_node,
                &sub_blocks,
                &["Password", "ClearTextPassword", "ClearPassword"],
            )
            .unwrap_or_default();
            let safe_pw = xml_lookup(conn_node, &sub_blocks, &["SafePassword"]).unwrap_or_default();

            if clear_pw.is_empty() && !safe_pw.is_empty() {
                report.encrypted_passwords_count += 1;
            }

            let key_path = xml_lookup(
                conn_node,
                &sub_blocks,
                &["PrivateKeyFilePath", "PrivateKeyPath", "KeyFilePath"],
            )
            .unwrap_or_default();
            let key_pem = xml_lookup(
                conn_node,
                &sub_blocks,
                &["PrivateKeyData", "PrivateKeyPem"],
            )
            .unwrap_or_default();
            let key_passphrase = xml_lookup(
                conn_node,
                &sub_blocks,
                &["PrivateKeyPassPhrase", "KeyPassphrase", "Passphrase"],
            )
            .unwrap_or_default();

            let mut entry = ConnectionEntry::new(
                proto,
                if name.trim().is_empty() {
                    host.clone()
                } else {
                    name.trim().to_string()
                },
                host,
            );
            entry.port = port;
            entry.folder_id = folder_id;
            entry.username = username;
            entry.password = clear_pw;
            entry.notes = notes;
            entry.key_passphrase = key_passphrase;

            if matches!(proto, Protocol::Ssh | Protocol::Sftp) {
                if !key_path.trim().is_empty() {
                    entry.auth_method = AuthMethod::PrivateKeyFile;
                    entry.private_key_path = key_path.trim().to_string();
                } else if !key_pem.trim().is_empty() {
                    entry.auth_method = AuthMethod::PrivateKeyInline;
                    entry.private_key_pem = key_pem;
                } else if entry.password.is_empty() {
                    entry.auth_method = AuthMethod::None;
                } else {
                    entry.auth_method = AuthMethod::Password;
                }
            }

            match proto {
                Protocol::Rdp => {
                    entry.rdp.domain = domain;
                    let screen_size = xml_lookup(conn_node, &sub_blocks, &["ScreenSize"])
                        .unwrap_or_default();
                    let fullscreen_flag =
                        xml_lookup(conn_node, &sub_blocks, &["FullScreen", "Fullscreen"])
                            .map(|v| parse_bool(&v))
                            .unwrap_or(false);
                    entry.rdp.fullscreen =
                        fullscreen_flag || screen_size.eq_ignore_ascii_case("FullScreen");
                    if let Some(w) = xml_lookup(conn_node, &sub_blocks, &["DesktopWidth", "Width"])
                        .and_then(|s| s.trim().parse::<u32>().ok())
                        .filter(|&v| v >= 640)
                    {
                        entry.rdp.width = w;
                    }
                    if let Some(h) =
                        xml_lookup(conn_node, &sub_blocks, &["DesktopHeight", "Height"])
                            .and_then(|s| s.trim().parse::<u32>().ok())
                            .filter(|&v| v >= 480)
                    {
                        entry.rdp.height = h;
                    }
                }
                Protocol::Vnc => {
                    if let Some(vo) = xml_lookup(conn_node, &sub_blocks, &["ViewOnly"]) {
                        entry.vnc.view_only = parse_bool(&vo);
                    }
                    if let Some(sh) = xml_lookup(conn_node, &sub_blocks, &["Shared"]) {
                        entry.vnc.shared = parse_bool(&sh);
                    }
                }
                Protocol::Sftp => {
                    if let Some(init_dir) =
                        xml_lookup(conn_node, &sub_blocks, &["InitialDirectory", "RemotePath"])
                    {
                        if !init_dir.trim().is_empty() {
                            entry.sftp.initial_path = init_dir.trim().to_string();
                        }
                    }
                }
                Protocol::Ssh => {}
            }

            insert_or_skip_duplicate(vault, entry, report);
        }
    } else if !conn_type.trim().is_empty() {
        report.skipped_unsupported += 1;
    }

    for sub_container in conn_node.children().filter(|n| n.is_element()) {
        let tag = sub_container.tag_name().name();
        if tag.eq_ignore_ascii_case("SubConnections")
            || tag.eq_ignore_ascii_case("Connections")
            || tag.eq_ignore_ascii_case("ArrayOfConnection")
        {
            walk_xml_connections(sub_container, vault, report, Some(&effective_group));
        }
    }
}

fn xml_sub_blocks<'a, 'input>(conn_node: Node<'a, 'input>) -> Vec<Node<'a, 'input>> {
    const BLOCK_NAMES: &[&str] = &[
        "RDP",
        "Terminal",
        "Putty",
        "SSH",
        "VNC",
        "Ftp",
        "Sftp",
        "Credentials",
        "DataEntry",
        "MetaInformation",
    ];
    conn_node
        .children()
        .filter(|n| {
            n.is_element()
                && BLOCK_NAMES
                    .iter()
                    .any(|b| n.tag_name().name().eq_ignore_ascii_case(b))
        })
        .collect()
}

fn xml_lookup(conn_node: Node<'_, '_>, blocks: &[Node<'_, '_>], names: &[&str]) -> Option<String> {
    if let Some(v) = xml_text(conn_node, names) {
        return Some(v);
    }
    for block in blocks {
        if let Some(v) = xml_text(*block, names) {
            return Some(v);
        }
    }
    None
}

fn xml_text(parent: Node<'_, '_>, names: &[&str]) -> Option<String> {
    for target in names {
        for child in parent.children().filter(|n| n.is_element()) {
            if child.tag_name().name().eq_ignore_ascii_case(target) {
                if let Some(txt) = child.text() {
                    let trimmed = txt.trim();
                    if !trimmed.is_empty() {
                        return Some(trimmed.to_string());
                    }
                }
            }
        }
    }
    None
}

pub fn import_rdm_json(vault: &mut Vault, json_content: &str) -> Result<ImportReport> {
    let val: Value = serde_json::from_str(json_content)
        .context("JSON inválido ao importar exportação do RDM")?;

    let items: Vec<&Value> = if let Some(arr) = val.as_array() {
        arr.iter().collect()
    } else if let Some(arr) = val
        .get("Connections")
        .or_else(|| val.get("connections"))
        .and_then(|v| v.as_array())
    {
        arr.iter().collect()
    } else {
        return Err(anyhow!(
            "Estrutura JSON não reconhecida (esperado array ou objeto com 'Connections')."
        ));
    };

    let mut report = ImportReport::default();
    for item in items {
        process_json_item(item, vault, &mut report, None);
    }

    if report.imported_connections > 0 || report.created_folders > 0 {
        vault.bump_revision();
    }
    Ok(report)
}

fn process_json_item(
    item: &Value,
    vault: &mut Vault,
    report: &mut ImportReport,
    inherited_group: Option<&str>,
) {
    let conn_type = json_str(item, &["ConnectionType", "Type"]).unwrap_or_default();
    let name = json_str(item, &["Name"]).unwrap_or_default();
    let raw_group = json_str(item, &["Group"]).unwrap_or_default();
    let effective_group = if raw_group.trim().is_empty() {
        inherited_group.unwrap_or("").to_string()
    } else {
        raw_group
    };

    if is_group_type(&conn_type) {
        let full_folder = join_folder_paths(&effective_group, &name);
        let _ = ensure_folder_path(vault, &full_folder, report);
        if let Some(subs) = item
            .get("SubConnections")
            .or_else(|| item.get("Connections"))
            .and_then(|v| v.as_array())
        {
            for sub in subs {
                process_json_item(sub, vault, report, Some(&full_folder));
            }
        }
        return;
    }

    if let Some(proto) = map_connection_type(&conn_type) {
        let raw_host = json_lookup_nested(item, &["Host", "Url", "HostName", "Server"])
            .unwrap_or_default();
        let explicit_port = json_lookup_nested(item, &["Port", "HostPort", "RDPPort", "SSHPort"])
            .and_then(|s| s.trim().parse::<u16>().ok())
            .filter(|&p| p > 0);
        let (host, port) = split_host_and_port(&raw_host, explicit_port, proto.default_port());

        if !host.is_empty() {
            let folder_id = ensure_folder_path(vault, &effective_group, report);
            let username =
                json_lookup_nested(item, &["UserName", "Username", "User"]).unwrap_or_default();
            let password =
                json_lookup_nested(item, &["Password", "ClearTextPassword"]).unwrap_or_default();
            let safe_pw = json_lookup_nested(item, &["SafePassword"]).unwrap_or_default();
            if password.is_empty() && !safe_pw.is_empty() {
                report.encrypted_passwords_count += 1;
            }
            let domain = json_lookup_nested(item, &["Domain"]).unwrap_or_default();
            let notes = json_lookup_nested(item, &["Description", "Notes"]).unwrap_or_default();

            let mut entry = ConnectionEntry::new(
                proto,
                if name.trim().is_empty() {
                    host.clone()
                } else {
                    name.trim().to_string()
                },
                host,
            );
            entry.port = port;
            entry.folder_id = folder_id;
            entry.username = username;
            entry.password = password;
            entry.notes = notes;
            if proto == Protocol::Rdp {
                entry.rdp.domain = domain;
            }
            if matches!(proto, Protocol::Ssh | Protocol::Sftp) && entry.password.is_empty() {
                entry.auth_method = AuthMethod::None;
            }

            insert_or_skip_duplicate(vault, entry, report);
        }
    } else if !conn_type.trim().is_empty() {
        report.skipped_unsupported += 1;
    }

    if let Some(subs) = item
        .get("SubConnections")
        .or_else(|| item.get("Connections"))
        .and_then(|v| v.as_array())
    {
        for sub in subs {
            process_json_item(sub, vault, report, Some(&effective_group));
        }
    }
}

fn json_str(obj: &Value, keys: &[&str]) -> Option<String> {
    let map = obj.as_object()?;
    for key in keys {
        for (k, v) in map {
            if k.eq_ignore_ascii_case(key) {
                if let Some(s) = v.as_str() {
                    let t = s.trim();
                    if !t.is_empty() {
                        return Some(t.to_string());
                    }
                } else if let Some(n) = v.as_u64() {
                    return Some(n.to_string());
                } else if let Some(b) = v.as_bool() {
                    return Some(b.to_string());
                }
            }
        }
    }
    None
}

fn json_lookup_nested(obj: &Value, keys: &[&str]) -> Option<String> {
    if let Some(v) = json_str(obj, keys) {
        return Some(v);
    }
    for sub_key in ["RDP", "Terminal", "Putty", "SSH", "VNC", "Ftp", "Sftp", "Credentials"] {
        if let Some(sub) = obj.get(sub_key) {
            if let Some(v) = json_str(sub, keys) {
                return Some(v);
            }
        }
    }
    None
}

pub fn import_rdm_csv(vault: &mut Vault, csv_content: &str) -> Result<ImportReport> {
    let first_line = csv_content.lines().next().unwrap_or("");
    let delimiter = if first_line.matches(';').count() > first_line.matches(',').count() {
        ';'
    } else {
        ','
    };

    let rows = parse_csv_rows(csv_content, delimiter);
    if rows.len() < 2 {
        return Err(anyhow!(
            "Arquivo CSV não possui cabeçalho e linhas de conexões."
        ));
    }

    let headers: HashMap<String, usize> = rows[0]
        .iter()
        .enumerate()
        .map(|(idx, h)| (h.trim().to_ascii_lowercase(), idx))
        .collect();

    let mut report = ImportReport::default();

    for row in rows.iter().skip(1) {
        if row.iter().all(|c| c.trim().is_empty()) {
            continue;
        }
        let get_col = |names: &[&str]| -> String {
            for name in names {
                if let Some(&idx) = headers.get(&name.to_ascii_lowercase()) {
                    if let Some(val) = row.get(idx) {
                        let t = val.trim();
                        if !t.is_empty() {
                            return t.to_string();
                        }
                    }
                }
            }
            String::new()
        };

        let conn_type = get_col(&["ConnectionType", "Type", "SessionType", "Protocol"]);
        let name = get_col(&["Name", "SessionName", "Title"]);
        let group = get_col(&["Group", "Folder", "GroupName"]);

        if is_group_type(&conn_type) {
            let full = join_folder_paths(&group, &name);
            let _ = ensure_folder_path(vault, &full, &mut report);
            continue;
        }

        let Some(proto) = map_connection_type(&conn_type) else {
            if !conn_type.is_empty() {
                report.skipped_unsupported += 1;
            }
            continue;
        };

        let raw_host = get_col(&["Host", "Url", "HostName", "Server", "IP"]);
        let explicit_port = get_col(&["Port", "HostPort"])
            .parse::<u16>()
            .ok()
            .filter(|&p| p > 0);
        let (host, port) = split_host_and_port(&raw_host, explicit_port, proto.default_port());
        if host.is_empty() {
            continue;
        }

        let folder_id = ensure_folder_path(vault, &group, &mut report);
        let username = get_col(&["UserName", "Username", "User"]);
        let password = get_col(&["Password", "ClearTextPassword"]);
        let domain = get_col(&["Domain"]);
        let notes = get_col(&["Description", "Notes"]);

        let mut entry = ConnectionEntry::new(
            proto,
            if name.is_empty() { host.clone() } else { name },
            host,
        );
        entry.port = port;
        entry.folder_id = folder_id;
        entry.username = username;
        entry.password = password;
        entry.notes = notes;
        if proto == Protocol::Rdp {
            entry.rdp.domain = domain;
        }
        if matches!(proto, Protocol::Ssh | Protocol::Sftp) && entry.password.is_empty() {
            entry.auth_method = AuthMethod::None;
        }

        insert_or_skip_duplicate(vault, entry, &mut report);
    }

    if report.imported_connections > 0 || report.created_folders > 0 {
        vault.bump_revision();
    }

    Ok(report)
}

fn parse_csv_rows(input: &str, delimiter: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut current_row = Vec::new();
    let mut current_field = String::new();
    let mut in_quotes = false;
    let mut chars = input.chars().peekable();

    while let Some(c) = chars.next() {
        if in_quotes {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    current_field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                current_field.push(c);
            }
        } else if c == '"' {
            in_quotes = true;
        } else if c == delimiter {
            current_row.push(std::mem::take(&mut current_field));
        } else if c == '\r' {
            if chars.peek() == Some(&'\n') {
                chars.next();
            }
            current_row.push(std::mem::take(&mut current_field));
            rows.push(std::mem::take(&mut current_row));
        } else if c == '\n' {
            current_row.push(std::mem::take(&mut current_field));
            rows.push(std::mem::take(&mut current_row));
        } else {
            current_field.push(c);
        }
    }

    if !current_field.is_empty() || !current_row.is_empty() {
        current_row.push(current_field);
        rows.push(current_row);
    }

    rows
}

fn is_group_type(raw: &str) -> bool {
    let norm = raw.trim().to_ascii_lowercase();
    matches!(norm.as_str(), "group" | "folder" | "25")
}

fn map_connection_type(raw: &str) -> Option<Protocol> {
    let norm = raw.trim().to_ascii_lowercase();
    match norm.as_str() {
        "rdpconfigured" | "rdp" | "1" => Some(Protocol::Rdp),
        "sshshell" | "ssh" | "putty" | "terminal" | "7" | "77" => Some(Protocol::Ssh),
        "sftp" | "ftp" | "78" => Some(Protocol::Sftp),
        "vnc" | "14" => Some(Protocol::Vnc),
        _ => None,
    }
}

fn join_folder_paths(base: &str, child: &str) -> String {
    let b = base.trim().trim_matches(['\\', '/']);
    let c = child.trim().trim_matches(['\\', '/']);
    match (b.is_empty(), c.is_empty()) {
        (true, true) => String::new(),
        (true, false) => c.to_string(),
        (false, true) => b.to_string(),
        (false, false) => format!("{b}\\{c}"),
    }
}

fn ensure_folder_path(
    vault: &mut Vault,
    raw_path: &str,
    report: &mut ImportReport,
) -> Option<Uuid> {
    let mut parent_id: Option<Uuid> = None;
    for segment in raw_path
        .split(['\\', '/'])
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if let Some(existing) = vault
            .folders
            .iter()
            .find(|f| f.parent_id == parent_id && f.name.eq_ignore_ascii_case(segment))
        {
            parent_id = Some(existing.id);
        } else {
            let folder = Folder::new(segment, parent_id);
            let fid = folder.id;
            vault.folders.push(folder);
            report.created_folders += 1;
            parent_id = Some(fid);
        }
    }
    parent_id
}

fn split_host_and_port(
    raw_host: &str,
    explicit_port: Option<u16>,
    default_port: u16,
) -> (String, u16) {
    let trimmed = raw_host.trim();
    if trimmed.is_empty() {
        return (String::new(), explicit_port.unwrap_or(default_port));
    }

    // Strip scheme if a URL was placed in Host/Url (e.g. sftp://host:22)
    let without_scheme = trimmed
        .split_once("://")
        .map(|(_, rest)| rest.split('/').next().unwrap_or(rest))
        .unwrap_or(trimmed);

    // Bracketed IPv6: [::1]:3389
    if let Some(rest) = without_scheme.strip_prefix('[') {
        if let Some((addr, after)) = rest.split_once(']') {
            let parsed_port = after
                .strip_prefix(':')
                .and_then(|p| p.parse::<u16>().ok())
                .filter(|&p| p > 0);
            return (
                addr.to_string(),
                explicit_port.or(parsed_port).unwrap_or(default_port),
            );
        }
    }

    // Single colon host:port (avoid breaking unbracketed IPv6 with multiple colons)
    if without_scheme.matches(':').count() == 1 {
        if let Some((h, p_str)) = without_scheme.split_once(':') {
            if let Ok(parsed_port) = p_str.parse::<u16>() {
                if parsed_port > 0 {
                    return (
                        h.trim().to_string(),
                        explicit_port.unwrap_or(parsed_port),
                    );
                }
            }
        }
    }

    (
        without_scheme.to_string(),
        explicit_port.unwrap_or(default_port),
    )
}

fn insert_or_skip_duplicate(
    vault: &mut Vault,
    entry: ConnectionEntry,
    report: &mut ImportReport,
) {
    let is_dup = vault.connections.iter().any(|c| {
        c.protocol == entry.protocol
            && c.name.eq_ignore_ascii_case(&entry.name)
            && c.host.eq_ignore_ascii_case(&entry.host)
            && c.port == entry.port
    });
    if is_dup {
        report.skipped_duplicates += 1;
    } else {
        vault.connections.push(entry);
        report.imported_connections += 1;
    }
}

fn parse_bool(raw: &str) -> bool {
    matches!(raw.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn import_rdm_xml_full_hierarchy_and_protocols() {
        let xml = r#"<?xml version="1.0"?>
<ArrayOfConnection>
  <Connection>
    <ConnectionType>Group</ConnectionType>
    <Name>Producao</Name>
    <Group>Clientes</Group>
  </Connection>
  <Connection>
    <ConnectionType>RDPConfigured</ConnectionType>
    <Name>AD-DC01</Name>
    <Group>Clientes\Producao</Group>
    <Host>10.20.0.10:3390</Host>
    <UserName>administrator</UserName>
    <Domain>CORP</Domain>
    <SafePassword>ENCRYPTED_BLOB</SafePassword>
    <RDP>
      <DesktopWidth>1600</DesktopWidth>
      <DesktopHeight>900</DesktopHeight>
      <FullScreen>false</FullScreen>
    </RDP>
  </Connection>
  <Connection>
    <ConnectionType>SSHShell</ConnectionType>
    <Name>Linux-Web</Name>
    <Group>Clientes/Producao</Group>
    <Terminal>
      <Host>web01.empresa.local</Host>
      <Port>2222</Port>
      <UserName>deploy</UserName>
      <PrivateKeyFilePath>/home/user/.ssh/id_ed25519</PrivateKeyFilePath>
    </Terminal>
    <SubConnections>
      <Connection>
        <ConnectionType>SFTP</ConnectionType>
        <Name>Linux-Web SFTP</Name>
        <Ftp>
          <Host>web01.empresa.local</Host>
          <Port>2222</Port>
          <UserName>deploy</UserName>
          <InitialDirectory>/var/www</InitialDirectory>
        </Ftp>
      </Connection>
    </SubConnections>
  </Connection>
  <Connection>
    <ConnectionType>VNC</ConnectionType>
    <Name>Kiosk</Name>
    <Url>192.168.1.99</Url>
    <VNC>
      <ViewOnly>true</ViewOnly>
    </VNC>
  </Connection>
  <Connection>
    <ConnectionType>WebBrowser</ConnectionType>
    <Name>Portal</Name>
    <Url>https://example.com</Url>
  </Connection>
</ArrayOfConnection>"#;

        let mut vault = Vault::new();
        let report = import_rdm_xml(&mut vault, xml).unwrap();

        assert_eq!(report.created_folders, 2); // Clientes -> Producao
        assert_eq!(report.imported_connections, 4); // RDP, SSH, SFTP, VNC
        assert_eq!(report.skipped_unsupported, 1); // WebBrowser
        assert_eq!(report.encrypted_passwords_count, 1);

        let rdp = vault.connections.iter().find(|c| c.name == "AD-DC01").unwrap();
        assert_eq!(rdp.protocol, Protocol::Rdp);
        assert_eq!(rdp.host, "10.20.0.10");
        assert_eq!(rdp.port, 3390);
        assert_eq!(rdp.rdp.domain, "CORP");
        assert_eq!(rdp.rdp.width, 1600);
        assert!(rdp.folder_id.is_some());

        let ssh = vault
            .connections
            .iter()
            .find(|c| c.name == "Linux-Web")
            .unwrap();
        assert_eq!(ssh.protocol, Protocol::Ssh);
        assert_eq!(ssh.port, 2222);
        assert_eq!(ssh.auth_method, AuthMethod::PrivateKeyFile);

        let sftp = vault
            .connections
            .iter()
            .find(|c| c.name == "Linux-Web SFTP")
            .unwrap();
        assert_eq!(sftp.protocol, Protocol::Sftp);
        assert_eq!(sftp.sftp.initial_path, "/var/www");
        assert_eq!(sftp.folder_id, ssh.folder_id);

        // Re-importing the same XML must skip duplicates
        let second = import_rdm_xml(&mut vault, xml).unwrap();
        assert_eq!(second.imported_connections, 0);
        assert_eq!(second.skipped_duplicates, 4);
    }

    #[test]
    fn import_rdm_xml_detects_encrypted_file() {
        let mut vault = Vault::new();
        let encrypted = r#"<RDMExport><EncryptedData>abc</EncryptedData></RDMExport>"#;
        let err = import_rdm_xml(&mut vault, encrypted).unwrap_err();
        assert!(err.to_string().contains("criptografado"));
    }

    #[test]
    fn import_rdm_csv_with_passwords() {
        let csv = "Name,Group,ConnectionType,Host,Port,Username,Password,Domain,Description\n\
                   \"App01\",\"Infra\\Linux\",SSHShell,10.0.0.5,22,root,\"s3cr3t!\",,\"Servidor web\"\n\
                   \"Win01\",\"Infra\\Win\",RDPConfigured,10.0.0.6,3389,admin,Pass123,AD,\"DC\"";

        let mut vault = Vault::new();
        let report = import_rdm_csv(&mut vault, csv).unwrap();
        assert_eq!(report.imported_connections, 2);
        assert_eq!(report.created_folders, 3); // Infra -> Linux, Win
        let app = vault.connections.iter().find(|c| c.name == "App01").unwrap();
        assert_eq!(app.password, "s3cr3t!");
        assert_eq!(app.notes, "Servidor web");
    }

    #[test]
    fn import_rdm_json_with_passwords() {
        let json = r#"{
          "Connections": [
            {
              "ConnectionType": "SSHShell",
              "Name": "Bastion",
              "Group": "Cloud",
              "Host": "bastion.cloud.local",
              "Port": 22,
              "UserName": "ubuntu",
              "Password": "json-password"
            }
          ]
        }"#;
        let mut vault = Vault::new();
        let report = import_rdm_json(&mut vault, json).unwrap();
        assert_eq!(report.imported_connections, 1);
        assert_eq!(report.created_folders, 1);
        assert_eq!(vault.connections[0].password, "json-password");
    }

    #[test]
    fn import_rdg_xml_with_profiles_groups_and_inheritance() {
        let rdg = r#"<?xml version="1.0" encoding="utf-8"?>
<RDCMan programVersion="2.93" schemaVersion="3">
  <file>
    <credentialsProfiles>
      <credentialsProfile inherit="None">
        <profileName scope="Local">AdminClear</profileName>
        <userName>adm_local</userName>
        <password storeAsClearText="True">SenhaClara123!</password>
        <domain>CORP</domain>
      </credentialsProfile>
      <credentialsProfile inherit="None">
        <profileName scope="Local">AdminDpapi</profileName>
        <userName>.\administrator</userName>
        <password>AQAAANCMnd8ENCRYPTED</password>
        <domain>.</domain>
      </credentialsProfile>
    </credentialsProfiles>
    <properties>
      <name>Empresa</name>
    </properties>
    <remoteDesktop inherit="None">
      <sameSizeAsClientArea>False</sameSizeAsClientArea>
      <fullScreen>True</fullScreen>
      <size>1600 x 900</size>
    </remoteDesktop>
    <localResources inherit="None">
      <redirectClipboard>False</redirectClipboard>
    </localResources>
    <group>
      <properties>
        <name>Producao</name>
      </properties>
      <logonCredentials inherit="None">
        <profileName scope="File">AdminClear</profileName>
      </logonCredentials>
      <connectionSettings inherit="None">
        <port>3391</port>
      </connectionSettings>
      <server>
        <properties>
          <displayName>SRV-SQL01</displayName>
          <name>10.10.1.50</name>
          <comment>Banco principal</comment>
        </properties>
      </server>
      <server>
        <properties>
          <name>10.10.1.51:3399</name>
        </properties>
        <logonCredentials inherit="None">
          <profileName scope="File">AdminDpapi</profileName>
        </logonCredentials>
      </server>
    </group>
  </file>
</RDCMan>"#;

        let mut vault = Vault::new();
        let report = import_rdg_xml(&mut vault, rdg).unwrap();

        assert_eq!(report.created_folders, 2); // Empresa -> Producao
        assert_eq!(report.imported_connections, 2);
        assert_eq!(report.encrypted_passwords_count, 1);

        let sql = vault
            .connections
            .iter()
            .find(|c| c.name == "SRV-SQL01")
            .unwrap();
        assert_eq!(sql.protocol, Protocol::Rdp);
        assert_eq!(sql.host, "10.10.1.50");
        assert_eq!(sql.port, 3391);
        assert_eq!(sql.username, "adm_local");
        assert_eq!(sql.password, "SenhaClara123!");
        assert_eq!(sql.rdp.domain, "CORP");
        assert_eq!(sql.rdp.width, 1600);
        assert_eq!(sql.rdp.height, 900);
        assert!(sql.rdp.fullscreen);
        assert!(!sql.rdp.dynamic_resolution);
        assert!(!sql.rdp.clipboard);
        assert_eq!(sql.notes, "Banco principal");

        let dpapi_srv = vault
            .connections
            .iter()
            .find(|c| c.name == "10.10.1.51")
            .unwrap();
        assert_eq!(dpapi_srv.host, "10.10.1.51");
        assert_eq!(dpapi_srv.port, 3391);
        assert_eq!(dpapi_srv.username, r".\administrator");
        assert_eq!(dpapi_srv.rdp.domain, "");
        assert_eq!(dpapi_srv.password, "");

        let second = import_rdg_xml(&mut vault, rdg).unwrap();
        assert_eq!(second.imported_connections, 0);
        assert_eq!(second.skipped_duplicates, 2);
    }

    #[test]
    fn import_example_servidores_windows_rdg() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("ServidoresWindows.rdg");
        if !path.exists() {
            return;
        }
        let mut vault = Vault::new();
        let report = import_from_path(&mut vault, &path).unwrap();

        assert_eq!(report.created_folders, 1);
        assert_eq!(report.imported_connections, 42);
        assert_eq!(report.encrypted_passwords_count, 2);
        assert_eq!(vault.folders[0].name, "ServidoresWindows");

        let srv_25 = vault
            .connections
            .iter()
            .find(|c| c.host == "10.21.2.25")
            .unwrap();
        assert_eq!(srv_25.username, r".\administrator");
        assert_eq!(srv_25.password, "");

        let clinica = vault
            .connections
            .iter()
            .find(|c| c.host == "10.21.246.201")
            .unwrap();
        assert_eq!(clinica.name, "10.21.246.201 - CLINICA DEV");
        assert_eq!(clinica.username, r".\administrator");
        assert_eq!(clinica.rdp.domain, "");
        assert_eq!(clinica.password, "");

        let detran = vault
            .connections
            .iter()
            .find(|c| c.name == "10.21.246.18 - DETRAN-DTRBGCON")
            .unwrap();
        assert_eq!(detran.host, "DETRAN-DTRBGCON");
    }

    #[test]
    fn import_windows_rdp_file_fields_and_dpapi_password() {
        let rdp = "\
screen mode id:i:2
desktopwidth:i:1600
desktopheight:i:900
full address:s:srv-app01.local
server port:i:0x0D3E
username:s:CONTOSO\\alice
redirectclipboard:i:0
dynamic resolution:i:0
gatewayhostname:s:gw.contoso.com
drivestoredirect:s:C:\\;
password 51:b:01000000D08C9DDF
";
        let mut vault = Vault::new();
        let report = import_rdp_file(&mut vault, rdp, Some("Servidor App 01")).unwrap();
        assert_eq!(report.imported_connections, 1);
        assert_eq!(report.encrypted_passwords_count, 1);
        assert_eq!(report.skipped_duplicates, 0);

        let entry = &vault.connections[0];
        assert_eq!(entry.name, "Servidor App 01");
        assert_eq!(entry.host, "srv-app01.local");
        assert_eq!(entry.port, 3390);
        assert_eq!(entry.username, "alice");
        assert_eq!(entry.rdp.domain, "CONTOSO");
        assert_eq!(entry.password, "");
        assert_eq!(entry.rdp.width, 1600);
        assert_eq!(entry.rdp.height, 900);
        assert!(entry.rdp.fullscreen);
        assert!(!entry.rdp.clipboard);
        assert!(!entry.rdp.dynamic_resolution);
        assert!(entry.notes.contains("gw.contoso.com"));
        assert!(entry.notes.contains("C:\\;"));

        let dup = import_rdp_file(&mut vault, rdp, Some("Servidor App 01")).unwrap();
        assert_eq!(dup.imported_connections, 0);
        assert_eq!(dup.skipped_duplicates, 1);

        let default_named = import_rdp_file(&mut vault, rdp, Some("Default")).unwrap();
        assert_eq!(default_named.imported_connections, 1);
        assert_eq!(vault.connections.last().unwrap().name, "srv-app01.local");
    }

    #[test]
    fn import_example_default_rdp() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Default.rdp");
        if !path.exists() {
            return;
        }
        let mut vault = Vault::new();
        let report = import_from_path(&mut vault, &path).unwrap();
        assert_eq!(report.imported_connections, 1);
        assert_eq!(report.created_folders, 0);

        let entry = &vault.connections[0];
        assert_eq!(entry.protocol, Protocol::Rdp);
        assert_eq!(entry.name, "10.21.246.183");
        assert_eq!(entry.host, "10.21.246.183");
        assert_eq!(entry.port, 3389);
        assert_eq!(entry.rdp.width, 1920);
        assert_eq!(entry.rdp.height, 1080);
        assert!(entry.rdp.fullscreen);
        assert!(entry.rdp.clipboard);
        assert!(entry.notes.contains(r"R:\;"));
    }
}
