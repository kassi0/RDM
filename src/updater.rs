use anyhow::{anyhow, Context, Result};
use reqwest::StatusCode;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Write;
#[cfg(not(target_os = "windows"))]
use std::path::PathBuf;

pub const DEFAULT_GITHUB_REPO: &str = "kassi0/RDM";
pub const RELEASES_PAGE_URL: &str = "https://github.com/kassi0/RDM/releases";

#[derive(Debug, Clone, Deserialize)]
pub struct GitHubAsset {
    pub name: String,
    pub browser_download_url: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    body: String,
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GitHubAsset>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateAssetKind {
    WindowsSetup,
    WindowsPortable,
    LinuxRpm,
    LinuxDeb,
}

impl UpdateAssetKind {
    pub fn label(self) -> &'static str {
        match self {
            UpdateAssetKind::WindowsSetup => "Instalador Windows (Setup.exe)",
            UpdateAssetKind::WindowsPortable => "Executável Portátil Windows (.exe)",
            UpdateAssetKind::LinuxRpm => "Pacote Linux RPM (.rpm)",
            UpdateAssetKind::LinuxDeb => "Pacote Linux DEB (.deb)",
        }
    }
}

#[derive(Debug, Clone)]
pub struct UpdateAsset {
    pub name: String,
    pub download_url: String,
    pub size: u64,
    pub kind: UpdateAssetKind,
}

#[derive(Debug, Clone)]
pub struct UpdateInfo {
    pub version: String,
    #[allow(dead_code)]
    pub tag_name: String,
    pub release_url: String,
    pub notes: String,
    #[allow(dead_code)]
    pub published_at: Option<String>,
    pub asset: Option<UpdateAsset>,
    pub expected_sha256: Option<String>,
}

#[derive(Debug, Clone)]
pub enum CheckOutcome {
    UpToDate {
        current: String,
        #[allow(dead_code)]
        latest: String,
    },
    Available(UpdateInfo),
    NoReleasesYet,
}

#[derive(Debug, Clone)]
pub enum ApplyOutcome {
    RestartAndExit,
    #[allow(dead_code)]
    InstalledWithManualRestart(String),
    OpenBrowserFallback(String),
}

pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?.trim();
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next()?.parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

pub fn parse_sha256sums(content: &str) -> HashMap<String, String> {
    let mut map = HashMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let mut iter = trimmed.splitn(2, char::is_whitespace);
        let Some(hash_raw) = iter.next() else {
            continue;
        };
        let Some(rest) = iter.next() else {
            continue;
        };
        let hash = hash_raw.trim().to_ascii_lowercase();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let fname_raw = rest.trim().trim_start_matches('*').trim();
        let file_name = fname_raw
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(fname_raw)
            .to_string();
        if !file_name.is_empty() {
            map.insert(file_name, hash);
        }
    }
    map
}

fn asset_matches_arch(name_lower: &str, target_arch: &str) -> bool {
    match target_arch {
        "x86_64" => {
            name_lower.contains("x86_64")
                || name_lower.contains("amd64")
                || name_lower.contains("x64")
                || (!name_lower.contains("aarch64") && !name_lower.contains("arm64"))
        }
        "aarch64" => {
            name_lower.contains("aarch64") || name_lower.contains("arm64")
        }
        _ => true,
    }
}

pub fn select_best_asset_for(
    assets: &[GitHubAsset],
    target_os: &str,
    target_arch: &str,
    prefer_rpm: bool,
    prefer_deb: bool,
    windows_installed_via_nsis: bool,
) -> Option<UpdateAsset> {
    if target_os == "windows" {
        let find_setup = || {
            assets
                .iter()
                .find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".exe") && n.contains("setup")
                })
                .map(|a| UpdateAsset {
                    name: a.name.clone(),
                    download_url: a.browser_download_url.clone(),
                    size: a.size,
                    kind: UpdateAssetKind::WindowsSetup,
                })
        };
        let find_portable = || {
            assets
                .iter()
                .find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".exe") && !n.contains("setup")
                })
                .map(|a| UpdateAsset {
                    name: a.name.clone(),
                    download_url: a.browser_download_url.clone(),
                    size: a.size,
                    kind: UpdateAssetKind::WindowsPortable,
                })
        };

        return if windows_installed_via_nsis {
            find_setup().or_else(find_portable)
        } else {
            find_portable().or_else(find_setup)
        };
    }

    if target_os == "linux" {
        let find_rpm = || {
            assets
                .iter()
                .find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".rpm") && asset_matches_arch(&n, target_arch)
                })
                .map(|a| UpdateAsset {
                    name: a.name.clone(),
                    download_url: a.browser_download_url.clone(),
                    size: a.size,
                    kind: UpdateAssetKind::LinuxRpm,
                })
        };
        let find_deb = || {
            assets
                .iter()
                .find(|a| {
                    let n = a.name.to_ascii_lowercase();
                    n.ends_with(".deb") && asset_matches_arch(&n, target_arch)
                })
                .map(|a| UpdateAsset {
                    name: a.name.clone(),
                    download_url: a.browser_download_url.clone(),
                    size: a.size,
                    kind: UpdateAssetKind::LinuxDeb,
                })
        };

        if prefer_rpm {
            return find_rpm().or_else(find_deb);
        }
        if prefer_deb {
            return find_deb().or_else(find_rpm);
        }
        return find_rpm().or_else(find_deb);
    }

    None
}

fn detect_windows_installed_via_nsis() -> bool {
    #[cfg(target_os = "windows")]
    {
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("Uninstall.exe").exists()))
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

fn detect_linux_package_prefs() -> (bool, bool) {
    #[cfg(target_os = "linux")]
    {
        let has_rpm = which::which("dnf").is_ok() || which::which("rpm").is_ok();
        let has_deb = which::which("apt-get").is_ok() || which::which("dpkg").is_ok();
        (has_rpm, has_deb)
    }
    #[cfg(not(target_os = "linux"))]
    {
        (false, false)
    }
}

pub async fn check_for_updates(current_version: &str) -> Result<CheckOutcome> {
    let url = format!("https://api.github.com/repos/{DEFAULT_GITHUB_REPO}/releases/latest");
    let http = crate::cloud::shared_http_client();
    let resp = http
        .get(&url)
        .header(
            "User-Agent",
            format!("remote-access-manager/{current_version}"),
        )
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .context("Não foi possível consultar atualizações no GitHub")?;

    let status = resp.status();
    if status == StatusCode::NOT_FOUND {
        return Ok(CheckOutcome::NoReleasesYet);
    }
    if status == StatusCode::FORBIDDEN || status == StatusCode::TOO_MANY_REQUESTS {
        return Err(anyhow!(
            "Limite de consultas à API do GitHub atingido ({status}). Tente novamente em alguns minutos."
        ));
    }
    if !status.is_success() {
        return Err(anyhow!(
            "Erro ao consultar GitHub Releases ({status})."
        ));
    }

    let release: GitHubRelease = resp
        .json()
        .await
        .context("Resposta inválida da API do GitHub Releases")?;

    let clean_latest = release
        .tag_name
        .trim()
        .trim_start_matches(['v', 'V'])
        .to_string();

    if !is_newer_version(current_version, &release.tag_name) {
        return Ok(CheckOutcome::UpToDate {
            current: current_version.to_string(),
            latest: clean_latest,
        });
    }

    let (prefer_rpm, prefer_deb) = detect_linux_package_prefs();
    let win_nsis = detect_windows_installed_via_nsis();
    let asset = select_best_asset_for(
        &release.assets,
        std::env::consts::OS,
        std::env::consts::ARCH,
        prefer_rpm,
        prefer_deb,
        win_nsis,
    );

    let expected_sha256 = if let Some(ref selected) = asset {
        if let Some(sums_asset) = release
            .assets
            .iter()
            .find(|a| a.name.eq_ignore_ascii_case("SHA256SUMS.txt"))
        {
            match http
                .get(&sums_asset.browser_download_url)
                .header(
                    "User-Agent",
                    format!("remote-access-manager/{current_version}"),
                )
                .send()
                .await
            {
                Ok(r) if r.status().is_success() => r
                    .text()
                    .await
                    .ok()
                    .and_then(|txt| parse_sha256sums(&txt).remove(&selected.name)),
                _ => None,
            }
        } else {
            None
        }
    } else {
        None
    };

    Ok(CheckOutcome::Available(UpdateInfo {
        version: clean_latest,
        tag_name: release.tag_name,
        release_url: if release.html_url.is_empty() {
            RELEASES_PAGE_URL.to_string()
        } else {
            release.html_url
        },
        notes: release.body.trim().to_string(),
        published_at: release.published_at,
        asset,
        expected_sha256,
    }))
}

fn hex_encode_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub async fn download_and_apply_update(info: UpdateInfo) -> Result<ApplyOutcome> {
    let Some(asset) = info.asset else {
        return Ok(ApplyOutcome::OpenBrowserFallback(info.release_url));
    };

    if !asset.download_url.starts_with("https://") {
        return Err(anyhow!(
            "URL de download recusada por não utilizar HTTPS seguro."
        ));
    }

    let safe_name = asset
        .name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("update-package")
        .to_string();

    let update_dir = std::env::temp_dir().join("remote-access-manager-update");
    std::fs::create_dir_all(&update_dir).context("Falha ao criar diretório temporário")?;
    let dest_path = update_dir.join(&safe_name);

    let http = crate::cloud::shared_http_client();
    let resp = http
        .get(&asset.download_url)
        .header(
            "User-Agent",
            format!("remote-access-manager/{}", env!("CARGO_PKG_VERSION")),
        )
        .send()
        .await
        .context("Falha ao iniciar download da atualização")?;

    if !resp.status().is_success() {
        return Err(anyhow!(
            "Falha no download da atualização (HTTP {}).",
            resp.status()
        ));
    }

    let mut resp = resp;
    let mut file = std::fs::File::create(&dest_path)
        .with_context(|| format!("Falha ao criar {}", dest_path.display()))?;
    let mut hasher = Sha256::new();

    while let Some(chunk) = resp
        .chunk()
        .await
        .context("Erro durante o download da atualização")?
    {
        hasher.update(&chunk);
        file.write_all(&chunk)
            .context("Erro ao gravar arquivo de atualização no disco")?;
    }
    file.flush()?;
    drop(file);

    let actual_sha = hex_encode_lower(&hasher.finalize());
    if let Some(expected) = info.expected_sha256 {
        let expected_lower = expected.trim().to_ascii_lowercase();
        if actual_sha != expected_lower {
            let _ = std::fs::remove_file(&dest_path);
            return Err(anyhow!(
                "Falha de integridade SHA-256 no arquivo baixado. Atualização cancelada por segurança."
            ));
        }
    }

    apply_downloaded_asset(&dest_path, asset.kind).await
}

#[cfg(not(target_os = "windows"))]
async fn apply_downloaded_asset(path: &std::path::Path, kind: UpdateAssetKind) -> Result<ApplyOutcome> {
    let path_str = path.to_string_lossy().to_string();

    let (args, manual_hint): (Vec<&str>, String) = match kind {
        UpdateAssetKind::LinuxRpm => {
            if which::which("dnf").is_ok() {
                (
                    vec!["dnf", "install", "-y", &path_str],
                    format!(
                        "Pacote baixado em {path_str}. Instale com: sudo dnf install -y \"{path_str}\""
                    ),
                )
            } else {
                (
                    vec!["rpm", "-Uvh", &path_str],
                    format!(
                        "Pacote baixado em {path_str}. Instale com: sudo rpm -Uvh \"{path_str}\""
                    ),
                )
            }
        }
        UpdateAssetKind::LinuxDeb => {
            if which::which("apt-get").is_ok() {
                (
                    vec!["apt-get", "install", "-y", &path_str],
                    format!(
                        "Pacote baixado em {path_str}. Instale com: sudo apt install -y \"{path_str}\""
                    ),
                )
            } else {
                (
                    vec!["dpkg", "-i", &path_str],
                    format!(
                        "Pacote baixado em {path_str}. Instale com: sudo dpkg -i \"{path_str}\""
                    ),
                )
            }
        }
        _ => {
            return Err(anyhow!("Tipo de pacote incompatível com Linux."));
        }
    };

    if which::which("pkexec").is_err() {
        return Ok(ApplyOutcome::InstalledWithManualRestart(manual_hint));
    }

    let output = tokio::process::Command::new("pkexec")
        .args(&args)
        .output()
        .await
        .context("Falha ao executar pkexec para instalar a atualização")?;

    if output.status.success() {
        crate::single_instance::release_global();
        let bin_path = if std::path::Path::new("/usr/bin/remote-access-manager").exists() {
            PathBuf::from("/usr/bin/remote-access-manager")
        } else {
            std::env::current_exe().unwrap_or_else(|_| PathBuf::from("remote-access-manager"))
        };
        let _ = std::process::Command::new(bin_path)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        return Ok(ApplyOutcome::RestartAndExit);
    }

    let code = output.status.code().unwrap_or(-1);
    if code == 126 || code == 127 {
        return Err(anyhow!(
            "Atualização cancelada pelo usuário (autorização não concedida)."
        ));
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let clean = stderr.split_whitespace().collect::<Vec<_>>().join(" ");
    let snippet: String = clean.chars().take(240).collect();
    Err(anyhow!("Falha ao instalar pacote ({code}): {snippet}"))
}

#[cfg(target_os = "windows")]
async fn apply_downloaded_asset(path: &std::path::Path, kind: UpdateAssetKind) -> Result<ApplyOutcome> {
    match kind {
        UpdateAssetKind::WindowsSetup => {
            crate::single_instance::release_global();
            let escaped = path.to_string_lossy().replace('\'', "''");
            let ps_cmd = format!(
                "Start-Process -FilePath '{escaped}' -ArgumentList '/S' -Verb RunAs"
            );
            let status = std::process::Command::new("powershell.exe")
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &ps_cmd])
                .spawn();
            if status.is_err() {
                std::process::Command::new("cmd")
                    .args(["/C", "start", "", &path.to_string_lossy(), "/S"])
                    .spawn()
                    .context("Falha ao iniciar o instalador da atualização")?;
            }
            Ok(ApplyOutcome::RestartAndExit)
        }
        UpdateAssetKind::WindowsPortable => {
            let current_exe =
                std::env::current_exe().context("Não foi possível localizar o executável atual")?;
            let backup_exe = current_exe.with_extension("exe.old");
            let _ = std::fs::remove_file(&backup_exe);
            std::fs::rename(&current_exe, &backup_exe)
                .context("Não foi possível preparar o executável atual para substituição")?;
            if let Err(err) = std::fs::copy(path, &current_exe) {
                let _ = std::fs::rename(&backup_exe, &current_exe);
                return Err(err).context("Falha ao copiar novo executável");
            }
            crate::single_instance::release_global();
            let _ = std::process::Command::new(&current_exe).spawn();
            Ok(ApplyOutcome::RestartAndExit)
        }
        _ => Err(anyhow!("Tipo de pacote incompatível com Windows.")),
    }
}

pub fn cleanup_stale_files() {
    #[cfg(target_os = "windows")]
    {
        if let Ok(exe) = std::env::current_exe() {
            let old = exe.with_extension("exe.old");
            if old.exists() {
                let _ = std::fs::remove_file(old);
            }
        }
    }
}

pub fn format_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_parsing_and_comparison() {
        assert_eq!(parse_semver("0.2.6"), Some((0, 2, 6)));
        assert_eq!(parse_semver("v0.2.7"), Some((0, 2, 7)));
        assert_eq!(parse_semver("V1.10.2-beta.1+build.5"), Some((1, 10, 2)));
        assert_eq!(parse_semver("invalid"), None);

        assert!(is_newer_version("0.2.6", "v0.2.7"));
        assert!(is_newer_version("0.2.9", "0.10.0"));
        assert!(!is_newer_version("0.2.7", "v0.2.7"));
        assert!(!is_newer_version("0.3.0", "0.2.9"));
    }

    #[test]
    fn sha256sums_parser_handles_standard_and_binary_formats() {
        let hash1 = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let hash2 = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
        let content = format!(
            "# comment\n{hash1}  dist/remote-access-manager-0.2.7-1.fc44.x86_64.rpm\n{hash2} *RemoteAccessManager-0.2.7-Setup.exe\nnot-a-valid-line\n"
        );
        let parsed = parse_sha256sums(&content);
        assert_eq!(
            parsed
                .get("remote-access-manager-0.2.7-1.fc44.x86_64.rpm")
                .map(String::as_str),
            Some(hash1)
        );
        assert_eq!(
            parsed
                .get("RemoteAccessManager-0.2.7-Setup.exe")
                .map(String::as_str),
            Some(hash2)
        );
        assert_eq!(parsed.len(), 2);
    }

    #[test]
    fn asset_selection_picks_right_package_per_platform() {
        let assets = vec![
            GitHubAsset {
                name: "remote-access-manager-0.2.7-1.fc44.x86_64.rpm".into(),
                browser_download_url: "https://example.com/app.rpm".into(),
                size: 13_000_000,
            },
            GitHubAsset {
                name: "remote-access-manager_0.2.7_amd64.deb".into(),
                browser_download_url: "https://example.com/app.deb".into(),
                size: 12_000_000,
            },
            GitHubAsset {
                name: "RemoteAccessManager-0.2.7-Setup.exe".into(),
                browser_download_url: "https://example.com/setup.exe".into(),
                size: 12_000_000,
            },
            GitHubAsset {
                name: "remote-access-manager.exe".into(),
                browser_download_url: "https://example.com/portable.exe".into(),
                size: 51_000_000,
            },
        ];

        assert_eq!(
            select_best_asset_for(&assets, "linux", "x86_64", true, false, false)
                .unwrap()
                .kind,
            UpdateAssetKind::LinuxRpm
        );
        assert_eq!(
            select_best_asset_for(&assets, "linux", "x86_64", false, true, false)
                .unwrap()
                .kind,
            UpdateAssetKind::LinuxDeb
        );
        assert_eq!(
            select_best_asset_for(&assets, "windows", "x86_64", false, false, true)
                .unwrap()
                .kind,
            UpdateAssetKind::WindowsSetup
        );
        assert_eq!(
            select_best_asset_for(&assets, "windows", "x86_64", false, false, false)
                .unwrap()
                .kind,
            UpdateAssetKind::WindowsPortable
        );
    }

    #[tokio::test]
    #[ignore = "Teste de rede ao vivo contra a API do GitHub Releases"]
    async fn live_github_releases_check_with_system_certs() {
        let outcome = check_for_updates("0.2.6")
            .await
            .expect("consulta ao GitHub Releases deve funcionar usando os certificados do sistema");
        match outcome {
            CheckOutcome::Available(info) => {
                println!(
                    "Release encontrada: v{} | asset: {:?} | sha256: {:?}",
                    info.version,
                    info.asset.as_ref().map(|a| &a.name),
                    info.expected_sha256
                );
                assert!(is_newer_version("0.2.6", &info.version));
            }
            other => panic!("esperado CheckOutcome::Available, recebido: {other:?}"),
        }
    }
}
