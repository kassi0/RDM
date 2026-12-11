use crate::model::ConnectionEntry;
use anyhow::{anyhow, Context, Result};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use uuid::Uuid;

#[cfg(not(target_os = "windows"))]
use std::{
    collections::HashMap,
    io::Write,
    path::Path,
    process::Child,
    sync::{Mutex, OnceLock},
    time::{Duration, Instant},
};

#[cfg(not(target_os = "windows"))]
use zeroize::Zeroize;

pub struct RdpLaunch {
    pub status_message: String,
    #[cfg(not(target_os = "windows"))]
    pub monitor: Option<RdpChildMonitor>,
}

#[cfg(not(target_os = "windows"))]
pub struct RdpChildMonitor {
    pub child: Child,
    pub binary_name: String,
    pub target: String,
    pub had_password: bool,
    pub started_at: Instant,
}

pub fn detect_rdp_binary(custom_binary: &str) -> Option<(String, PathBuf)> {
    let custom = custom_binary.trim();
    if !custom.is_empty() {
        let p = PathBuf::from(custom);
        if p.exists() {
            let name = p
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("custom")
                .to_string();
            return Some((name, p));
        }
        if let Ok(found) = which::which(custom) {
            return Some((custom.to_string(), found));
        }
    }

    #[cfg(target_os = "windows")]
    {
        if let Ok(found) = which::which("mstsc.exe") {
            return Some(("mstsc.exe".to_string(), found));
        }
        let sys = PathBuf::from(r"C:\Windows\System32\mstsc.exe");
        if sys.exists() {
            return Some(("mstsc.exe".to_string(), sys));
        }
        None
    }

    #[cfg(not(target_os = "windows"))]
    {
        for candidate in [
            "sdl-freerdp3",
            "sdl-freerdp",
            "xfreerdp3",
            "xfreerdp",
            "remmina",
            "wlfreerdp",
        ] {
            if let Ok(path) = which::which(candidate) {
                return Some((candidate.to_string(), path));
            }
        }
        None
    }
}

pub fn format_rdp_target(host: &str, port: u16) -> String {
    let host = host.trim();
    let effective_port = if port == 0 { 3389 } else { port };

    if host.starts_with('[') {
        if host.contains("]:") {
            return host.to_string();
        }
        return format!("{host}:{effective_port}");
    }

    if host.matches(':').count() > 1 {
        return format!("[{host}]:{effective_port}");
    }

    if let Some((_, suffix)) = host.rsplit_once(':') {
        if !suffix.is_empty() && suffix.parse::<u16>().is_ok() {
            return host.to_string();
        }
    }

    format!("{host}:{effective_port}")
}

pub fn normalize_rdp_credentials(username: &str, domain: &str) -> (String, String) {
    let user = username.trim();
    let dom = match domain.trim() {
        "." => "",
        other => other,
    };

    if dom.is_empty() {
        if let Some((d, u)) = user.split_once('\\') {
            let d = d.trim();
            let u = u.trim();
            if d == "." && !u.is_empty() {
                return (u.to_string(), String::new());
            }
            if !d.is_empty() && !u.is_empty() {
                return (u.to_string(), d.to_string());
            }
        }
        return (user.to_string(), String::new());
    }

    let prefix = format!("{dom}\\");
    if user.len() > prefix.len()
        && user[..prefix.len()].eq_ignore_ascii_case(&prefix)
    {
        return (user[prefix.len()..].trim().to_string(), dom.to_string());
    }

    (user.to_string(), dom.to_string())
}

#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn extract_host_without_port(host: &str) -> &str {
    let host = host.trim();
    if let Some(rest) = host.strip_prefix('[') {
        if let Some((addr, _)) = rest.split_once(']') {
            return addr;
        }
    }
    if host.matches(':').count() == 1 {
        if let Some((addr, suffix)) = host.split_once(':') {
            if suffix.parse::<u16>().is_ok() {
                return addr;
            }
        }
    }
    host
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub fn build_rdp_file_content(conn: &ConnectionEntry) -> String {
    let target = format_rdp_target(&conn.host, conn.port);
    let (user, dom) = normalize_rdp_credentials(&conn.username, &conn.rdp.domain);

    let mut lines = vec![
        format!("full address:s:{target}"),
        format!("screen mode id:i:{}", if conn.rdp.fullscreen { 2 } else { 1 }),
        format!("desktopwidth:i:{}", conn.rdp.width.max(640)),
        format!("desktopheight:i:{}", conn.rdp.height.max(480)),
        format!(
            "redirectclipboard:i:{}",
            if conn.rdp.clipboard { 1 } else { 0 }
        ),
        "smart sizing:i:1".to_string(),
        "authentication level:i:0".to_string(),
    ];

    if !user.is_empty() {
        let qualified = if dom.is_empty() {
            user
        } else {
            format!("{dom}\\{user}")
        };
        lines.push(format!("username:s:{qualified}"));
    }
    if !dom.is_empty() {
        lines.push(format!("domain:s:{dom}"));
    }

    lines.join("\r\n") + "\r\n"
}

#[cfg_attr(not(test), allow(dead_code))]
pub fn build_freerdp_args(conn: &ConnectionEntry) -> Vec<String> {
    build_freerdp_args_for_version(conn, true)
}

pub fn build_freerdp_args_for_version(conn: &ConnectionEntry, is_v3: bool) -> Vec<String> {
    let target = format_rdp_target(&conn.host, conn.port);
    let (user, dom) = normalize_rdp_credentials(&conn.username, &conn.rdp.domain);
    let extra = split_extra_args(&conn.rdp.extra_args);

    let mut args = vec![format!("/v:{target}")];

    if !user.is_empty() {
        args.push(format!("/u:{user}"));
    }
    if !dom.is_empty() {
        args.push(format!("/d:{dom}"));
    }
    if conn.rdp.fullscreen {
        args.push("/f".to_string());
    } else {
        args.push(format!(
            "/size:{}x{}",
            conn.rdp.width.max(640),
            conn.rdp.height.max(480)
        ));
    }
    if conn.rdp.dynamic_resolution {
        args.push("+dynamic-resolution".to_string());
    }
    if conn.rdp.clipboard {
        args.push("+clipboard".to_string());
    } else {
        args.push("-clipboard".to_string());
    }
    if conn.rdp.ignore_cert {
        args.push("/cert:ignore".to_string());
        if is_v3
            && !extra
                .iter()
                .any(|a| a.to_ascii_lowercase().starts_with("/tls:"))
        {
            args.push("/tls:seclevel:0".to_string());
        }
    }
    if !conn.name.trim().is_empty() {
        args.push(format!("/t:{}", conn.name.trim()));
    }

    args.extend(extra);
    args
}

pub fn split_extra_args(raw: &str) -> Vec<String> {
    raw.split_whitespace().map(str::to_string).collect()
}

#[cfg(not(target_os = "windows"))]
fn is_freerdp3(bin_path: &Path) -> bool {
    if bin_path
        .file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|n| n.contains('3'))
    {
        return true;
    }

    static CACHE: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(&cached) = guard.get(bin_path) {
            return cached;
        }
    }

    let detected = Command::new(bin_path)
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map(|out| {
            let mut combined = String::from_utf8_lossy(&out.stdout).to_lowercase();
            combined.push_str(&String::from_utf8_lossy(&out.stderr).to_lowercase());
            combined.contains("version 3.")
        })
        .unwrap_or(false);

    if let Ok(mut guard) = cache.lock() {
        guard.insert(bin_path.to_path_buf(), detected);
    }

    detected
}

pub fn launch_rdp(conn: &ConnectionEntry, custom_binary: &str) -> Result<RdpLaunch> {
    if conn.host.trim().is_empty() {
        return Err(anyhow!("Informe o host/IP para conectar via RDP."));
    }

    #[cfg(target_os = "windows")]
    {
        launch_rdp_windows(conn, custom_binary)
    }

    #[cfg(not(target_os = "windows"))]
    {
        launch_rdp_unix(conn, custom_binary)
    }
}

#[cfg(target_os = "windows")]
fn launch_rdp_windows(conn: &ConnectionEntry, custom_binary: &str) -> Result<RdpLaunch> {
    let (name, bin_path) = detect_rdp_binary(custom_binary)
        .ok_or_else(|| anyhow!("mstsc.exe não encontrado no sistema."))?;

    let target = format_rdp_target(&conn.host, conn.port);
    let (user, dom) = normalize_rdp_credentials(&conn.username, &conn.rdp.domain);

    let temp_rdp = std::env::temp_dir().join(format!("rustrdm_{}.rdp", Uuid::new_v4()));
    let content = build_rdp_file_content(conn);
    std::fs::write(&temp_rdp, content.as_bytes())
        .with_context(|| format!("Falha ao gravar arquivo .rdp em {}", temp_rdp.display()))?;

    let host_target = format!("TERMSRV/{}", extract_host_without_port(&conn.host));
    let has_password = !conn.password.is_empty() && !user.is_empty();
    if has_password {
        let qualified_user = if dom.is_empty() {
            user
        } else {
            format!("{dom}\\{user}")
        };
        let _ = Command::new("cmdkey")
            .args([
                &format!("/generic:{host_target}"),
                &format!("/user:{qualified_user}"),
                &format!("/pass:{}", conn.password),
            ])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    Command::new(&bin_path)
        .arg(&temp_rdp)
        .spawn()
        .with_context(|| format!("Falha ao iniciar {name}"))?;

    let cleanup_path = temp_rdp.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(20));
        let _ = std::fs::remove_file(cleanup_path);
        if has_password {
            let _ = Command::new("cmdkey")
                .args([&format!("/delete:{host_target}")])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        }
    });

    Ok(RdpLaunch {
        status_message: format!("Sessão RDP iniciada via {name} ({target})"),
    })
}

#[cfg(not(target_os = "windows"))]
fn launch_rdp_unix(conn: &ConnectionEntry, custom_binary: &str) -> Result<RdpLaunch> {
    let (name, bin_path) = detect_rdp_binary(custom_binary).ok_or_else(|| {
        anyhow!(
            "Nenhum cliente RDP encontrado (sdl-freerdp3, sdl-freerdp, xfreerdp3, xfreerdp, remmina ou wlfreerdp).\n\
             Instale com: sudo dnf install freerdp (Fedora) ou sudo apt install freerdp2-x11 (Ubuntu/Debian)."
        )
    })?;

    let target = format_rdp_target(&conn.host, conn.port);
    let (user, dom) = normalize_rdp_credentials(&conn.username, &conn.rdp.domain);

    if name.contains("remmina") {
        let remmina_path = std::env::temp_dir().join(format!("rustrdm_{}.remmina", Uuid::new_v4()));
        let profile = format!(
            "[remmina]\nname={}\nprotocol=RDP\nserver={target}\nusername={user}\ndomain={dom}\nignore-tls-errors={}\ndisableclipboard={}\n",
            conn.name,
            if conn.rdp.ignore_cert { 1 } else { 0 },
            if conn.rdp.clipboard { 0 } else { 1 }
        );
        crate::config::write_private_atomic(&remmina_path, profile.as_bytes())?;
        Command::new(&bin_path)
            .arg("-c")
            .arg(&remmina_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .with_context(|| format!("Falha ao iniciar {name}"))?;

        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(20));
            let _ = std::fs::remove_file(remmina_path);
        });

        return Ok(RdpLaunch {
            status_message: format!("Sessão RDP iniciada via Remmina ({target})"),
            monitor: None,
        });
    }

    let is_v3 = is_freerdp3(&bin_path);
    let mut args = build_freerdp_args_for_version(conn, is_v3);
    let has_password = !conn.password.is_empty();
    let has_newlines =
        conn.password.contains(['\n', '\r']) || args.iter().any(|a| a.contains(['\n', '\r']));

    let child = if has_password && is_v3 && !has_newlines {
        args.push(format!("/p:{}", conn.password));
        let mut child = Command::new(&bin_path)
            .arg("/args-from:stdin")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("Falha ao iniciar {name}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            let mut payload = args.join("\n");
            payload.push('\n');
            let _ = stdin.write_all(payload.as_bytes());
            let _ = stdin.flush();
            payload.zeroize();
        }
        for arg in &mut args {
            arg.zeroize();
        }
        child
    } else if has_password {
        if !args.iter().any(|a| a.starts_with("/d:"))
            && !args.iter().any(|a| a.starts_with("/u:") && a.contains('\\'))
        {
            args.push("/d:".to_string());
        }
        args.push("/from-stdin".to_string());

        let mut child = Command::new(&bin_path)
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("Falha ao iniciar {name}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            let mut pw = format!("{}\n", conn.password);
            let _ = stdin.write_all(pw.as_bytes());
            let _ = stdin.flush();
            pw.zeroize();
        }
        child
    } else {
        Command::new(&bin_path)
            .args(&args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("Falha ao iniciar {name}"))?
    };

    Ok(RdpLaunch {
        status_message: format!("Sessão RDP iniciada via {name} ({target})"),
        monitor: Some(RdpChildMonitor {
            child,
            binary_name: name,
            target,
            had_password: has_password,
            started_at: Instant::now(),
        }),
    })
}

#[cfg(not(target_os = "windows"))]
pub fn wait_rdp_monitor(monitor: RdpChildMonitor) -> Option<String> {
    let elapsed = monitor.started_at.elapsed();
    let output = match monitor.child.wait_with_output() {
        Ok(out) => out,
        Err(err) => {
            return Some(format!(
                "Falha ao monitorar sessão RDP ({}) via {}: {err}",
                monitor.target, monitor.binary_name
            ));
        }
    };

    let mut combined = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.stdout.is_empty() {
        if !combined.is_empty() {
            combined.push('\n');
        }
        combined.push_str(&String::from_utf8_lossy(&output.stdout));
    }

    classify_freerdp_error(
        &combined,
        output.status.code(),
        &monitor.target,
        &monitor.binary_name,
        monitor.had_password,
        elapsed,
    )
}

#[cfg_attr(target_os = "windows", allow(dead_code))]
pub fn classify_freerdp_error(
    output: &str,
    exit_code: Option<i32>,
    target: &str,
    binary_name: &str,
    had_password: bool,
    elapsed: std::time::Duration,
) -> Option<String> {
    let lower = output.to_ascii_lowercase();

    if matches!(exit_code, Some(0) | Some(12))
        || lower.contains("errinfo_logoff_by_user")
        || lower.contains("errinfo_rpc_initiated_disconnect_by_user")
    {
        return None;
    }

    if lower.contains("errconnect_connect_failed")
        || lower.contains("connection refused")
        || lower.contains("conexão recusada")
    {
        return Some(format!(
            "Falha RDP ({target}): conexão recusada ou host inacessível (porta fechada/firewall)."
        ));
    }

    if lower.contains("errconnect_dns_name_not_found")
        || lower.contains("errconnect_name_resolver")
        || (lower.contains("getaddrinfo") && lower.contains("failed"))
    {
        return Some(format!(
            "Falha RDP ({target}): não foi possível resolver o endereço/DNS do host."
        ));
    }

    if lower.contains("errconnect_account_locked_out")
        || lower.contains("errconnect_account_expired")
        || lower.contains("errconnect_password_expired")
        || lower.contains("connect_password_expired")
        || lower.contains("connect_password_must_change")
    {
        return Some(format!(
            "Falha RDP ({target}): conta bloqueada ou senha expirada no servidor."
        ));
    }

    if lower.contains("errconnect_authentication_failed")
        || lower.contains("errconnect_logon_failure")
        || lower.contains("connect_wrong_password")
        || lower.contains("status_logon_failure")
    {
        if !had_password && !binary_name.contains("sdl") {
            return Some(format!(
                "Falha RDP ({target}): servidor exigiu autenticação e {binary_name} não possui janela de login. Salve usuário/senha ou use sdl-freerdp."
            ));
        }
        return Some(format!(
            "Falha RDP ({target}): usuário, domínio ou senha inválidos."
        ));
    }

    if lower.contains("connect_no_or_missing_credentials")
        || lower.contains("errconnect_connect_cancelled")
        || lower.contains("most likely, the dialog was canceled")
    {
        if binary_name.contains("sdl") {
            return None;
        }
        return Some(format!(
            "Falha RDP ({target}): servidor exigiu credenciais (NLA) e {binary_name} não possui janela de login. Salve usuário/senha no host ou use sdl-freerdp."
        ));
    }

    if lower.contains("errconnect_tls_connect_failed")
        || lower.contains("errconnect_security_nego_connect_failed")
        || (lower.contains("tls") && lower.contains("handshake"))
    {
        return Some(format!(
            "Falha RDP ({target}): erro na negociação TLS/NLA com o servidor. Tente marcar 'Ignorar certificado' ou adicionar /sec:tls ou /sec:rdp em Argumentos extras."
        ));
    }

    if lower.contains("command line parsing failed") {
        return Some(format!(
            "Falha RDP ({target}): argumento inválido para {binary_name}. Verifique 'Argumentos extras'."
        ));
    }

    if exit_code == Some(131) && elapsed >= std::time::Duration::from_secs(5) {
        return None;
    }

    let last_error = output
        .lines()
        .rev()
        .map(str::trim)
        .find(|line| {
            let l = line.to_ascii_lowercase();
            line.contains("[ERROR]")
                && !l.contains("cliprdr_file_session_terminate")
                && !l.contains("load_map_from_xkbfile")
        });

    if let Some(err_line) = last_error {
        return Some(format!(
            "Falha RDP ({target}) via {binary_name}: {err_line}"
        ));
    }

    if elapsed < std::time::Duration::from_secs(5) {
        if let Some(code) = exit_code {
            return Some(format!(
                "Falha RDP ({target}) via {binary_name} (código {code})."
            ));
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Protocol;
    use std::time::Duration;

    #[test]
    fn rdp_file_and_freerdp_args_generation() {
        let mut conn = ConnectionEntry::new(Protocol::Rdp, "WinSrv", "10.10.1.50");
        conn.username = "administrator".into();
        conn.rdp.domain = "CORP".into();
        conn.rdp.width = 1600;
        conn.rdp.height = 900;

        let rdp_file = build_rdp_file_content(&conn);
        assert!(rdp_file.contains("full address:s:10.10.1.50:3389"));
        assert!(rdp_file.contains("username:s:CORP\\administrator"));
        assert!(rdp_file.contains("desktopwidth:i:1600"));

        let args = build_freerdp_args(&conn);
        assert!(args.contains(&"/v:10.10.1.50:3389".to_string()));
        assert!(args.contains(&"/u:administrator".to_string()));
        assert!(args.contains(&"/d:CORP".to_string()));
        assert!(args.contains(&"/size:1600x900".to_string()));
        assert!(args.contains(&"+dynamic-resolution".to_string()));
        assert!(args.contains(&"/cert:ignore".to_string()));
        assert!(args.contains(&"/tls:seclevel:0".to_string()));
        assert!(args.contains(&"+clipboard".to_string()));

        conn.rdp.clipboard = false;
        let args_no_clip = build_freerdp_args(&conn);
        assert!(args_no_clip.contains(&"-clipboard".to_string()));
        assert!(build_rdp_file_content(&conn).contains("redirectclipboard:i:0"));
    }

    #[test]
    fn format_rdp_target_handles_ports_and_ipv6() {
        assert_eq!(format_rdp_target("10.0.0.5", 3389), "10.0.0.5:3389");
        assert_eq!(format_rdp_target("10.0.0.5:3390", 3389), "10.0.0.5:3390");
        assert_eq!(format_rdp_target("10.0.0.5", 0), "10.0.0.5:3389");
        assert_eq!(format_rdp_target("fe80::1", 3389), "[fe80::1]:3389");
        assert_eq!(format_rdp_target("[fe80::1]", 3389), "[fe80::1]:3389");
        assert_eq!(format_rdp_target("[fe80::1]:3390", 3389), "[fe80::1]:3390");
        assert_eq!(extract_host_without_port("10.0.0.5:3390"), "10.0.0.5");
        assert_eq!(extract_host_without_port("[fe80::1]:3390"), "fe80::1");
    }

    #[test]
    fn normalize_credentials_avoids_domain_duplication() {
        assert_eq!(
            normalize_rdp_credentials(r"CORP\alice", ""),
            ("alice".to_string(), "CORP".to_string())
        );
        assert_eq!(
            normalize_rdp_credentials(r"corp\alice", "CORP"),
            ("alice".to_string(), "CORP".to_string())
        );
        assert_eq!(
            normalize_rdp_credentials("bob", "CONTOSO"),
            ("bob".to_string(), "CONTOSO".to_string())
        );
        assert_eq!(
            normalize_rdp_credentials(r".\administrator", ""),
            ("administrator".to_string(), String::new())
        );
        assert_eq!(
            normalize_rdp_credentials("administrator", "."),
            ("administrator".to_string(), String::new())
        );
        assert_eq!(
            normalize_rdp_credentials(r".\administrator", "."),
            ("administrator".to_string(), String::new())
        );
    }

    #[test]
    fn freerdp_v2_vs_v3_tls_flag_generation() {
        let mut conn = ConnectionEntry::new(Protocol::Rdp, "Srv", "10.0.0.1");
        conn.rdp.ignore_cert = true;

        let v3 = build_freerdp_args_for_version(&conn, true);
        assert!(v3.contains(&"/tls:seclevel:0".to_string()));
        assert!(v3.contains(&"+dynamic-resolution".to_string()));

        let v2 = build_freerdp_args_for_version(&conn, false);
        assert!(!v2.contains(&"/tls:seclevel:0".to_string()));

        conn.rdp.extra_args = "/tls:seclevel:1".into();
        let v3_custom_tls = build_freerdp_args_for_version(&conn, true);
        assert!(!v3_custom_tls.contains(&"/tls:seclevel:0".to_string()));
        assert!(v3_custom_tls.contains(&"/tls:seclevel:1".to_string()));
    }

    #[test]
    fn classify_freerdp_errors_and_normal_exits() {
        assert_eq!(
            classify_freerdp_error(
                "",
                Some(0),
                "10.0.0.1:3389",
                "sdl-freerdp",
                true,
                Duration::from_secs(2)
            ),
            None
        );
        assert_eq!(
            classify_freerdp_error(
                "",
                Some(12),
                "10.0.0.1:3389",
                "sdl-freerdp",
                true,
                Duration::from_secs(10)
            ),
            None
        );
        assert_eq!(
            classify_freerdp_error(
                "",
                Some(131),
                "10.0.0.1:3389",
                "sdl-freerdp",
                true,
                Duration::from_secs(15)
            ),
            None
        );

        let refused = classify_freerdp_error(
            "[ERROR][com.freerdp.core] - [get_next_addrinfo]: ERRCONNECT_CONNECT_FAILED",
            Some(141),
            "10.0.0.1:3389",
            "sdl-freerdp",
            false,
            Duration::from_millis(200),
        )
        .unwrap();
        assert!(refused.contains("conexão recusada"));

        let auth_no_gui = classify_freerdp_error(
            "[ERROR] ERRCONNECT_AUTHENTICATION_FAILED",
            Some(131),
            "10.0.0.1:3389",
            "xfreerdp",
            false,
            Duration::from_millis(500),
        )
        .unwrap();
        assert!(auth_no_gui.contains("sdl-freerdp"));

        let auth_with_pw = classify_freerdp_error(
            "[ERROR] ERRCONNECT_LOGON_FAILURE",
            Some(131),
            "10.0.0.1:3389",
            "sdl-freerdp",
            true,
            Duration::from_millis(500),
        )
        .unwrap();
        assert!(auth_with_pw.contains("inválidos"));

        let tls_err = classify_freerdp_error(
            "[ERROR] ERRCONNECT_TLS_CONNECT_FAILED",
            Some(131),
            "10.0.0.1:3389",
            "sdl-freerdp",
            true,
            Duration::from_millis(400),
        )
        .unwrap();
        assert!(tls_err.contains("TLS/NLA"));
    }
}
