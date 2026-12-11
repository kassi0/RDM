use crate::model::ConnectionEntry;
use anyhow::{anyhow, Context, Result};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use uuid::Uuid;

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
        for candidate in ["xfreerdp3", "xfreerdp", "sdl-freerdp", "wlfreerdp", "remmina"] {
            if let Ok(path) = which::which(candidate) {
                return Some((candidate.to_string(), path));
            }
        }
        None
    }
}

#[cfg_attr(not(any(target_os = "windows", test)), allow(dead_code))]
pub fn build_rdp_file_content(conn: &ConnectionEntry) -> String {
    let mut lines = vec![
        format!("full address:s:{}:{}", conn.host.trim(), conn.port),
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

    if !conn.username.trim().is_empty() {
        let qualified = if conn.rdp.domain.trim().is_empty() {
            conn.username.trim().to_string()
        } else {
            format!("{}\\{}", conn.rdp.domain.trim(), conn.username.trim())
        };
        lines.push(format!("username:s:{qualified}"));
    }
    if !conn.rdp.domain.trim().is_empty() {
        lines.push(format!("domain:s:{}", conn.rdp.domain.trim()));
    }

    lines.join("\r\n") + "\r\n"
}

pub fn build_freerdp_args(conn: &ConnectionEntry) -> Vec<String> {
    let mut args = vec![format!("/v:{}:{}", conn.host.trim(), conn.port)];

    if !conn.username.trim().is_empty() {
        args.push(format!("/u:{}", conn.username.trim()));
    }
    if !conn.rdp.domain.trim().is_empty() {
        args.push(format!("/d:{}", conn.rdp.domain.trim()));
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
        args.push("/dynamic-resolution".to_string());
    }
    if conn.rdp.clipboard {
        args.push("+clipboard".to_string());
    } else {
        args.push("-clipboard".to_string());
    }
    if conn.rdp.ignore_cert {
        args.push("/cert:ignore".to_string());
    }
    if !conn.name.trim().is_empty() {
        args.push(format!("/t:{}", conn.name.trim()));
    }

    for extra in split_extra_args(&conn.rdp.extra_args) {
        args.push(extra);
    }

    args
}

pub fn split_extra_args(raw: &str) -> Vec<String> {
    raw.split_whitespace().map(str::to_string).collect()
}

pub fn launch_rdp(conn: &ConnectionEntry, custom_binary: &str) -> Result<String> {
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
fn launch_rdp_windows(conn: &ConnectionEntry, custom_binary: &str) -> Result<String> {
    let (name, bin_path) = detect_rdp_binary(custom_binary)
        .ok_or_else(|| anyhow!("mstsc.exe não encontrado no sistema."))?;

    let temp_rdp = std::env::temp_dir().join(format!("rustrdm_{}.rdp", Uuid::new_v4()));
    let content = build_rdp_file_content(conn);
    std::fs::write(&temp_rdp, content.as_bytes())
        .with_context(|| format!("Falha ao gravar arquivo .rdp em {}", temp_rdp.display()))?;

    let host_target = format!("TERMSRV/{}", conn.host.trim());
    let has_password = !conn.password.is_empty() && !conn.username.trim().is_empty();
    if has_password {
        let qualified_user = if conn.rdp.domain.trim().is_empty() {
            conn.username.trim().to_string()
        } else {
            format!("{}\\{}", conn.rdp.domain.trim(), conn.username.trim())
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

    Ok(format!("Sessão RDP iniciada via {name} ({}:{})", conn.host, conn.port))
}

#[cfg(not(target_os = "windows"))]
fn launch_rdp_unix(conn: &ConnectionEntry, custom_binary: &str) -> Result<String> {
    let (name, bin_path) = detect_rdp_binary(custom_binary).ok_or_else(|| {
        anyhow!(
            "Nenhum cliente RDP encontrado (xfreerdp3, xfreerdp, sdl-freerdp, wlfreerdp ou remmina).\n\
             Instale com: sudo dnf install freerdp (Fedora) ou sudo apt install freerdp2-x11 (Ubuntu/Debian)."
        )
    })?;

    if name.contains("remmina") {
        let remmina_path = std::env::temp_dir().join(format!("rustrdm_{}.remmina", Uuid::new_v4()));
        let profile = format!(
            "[remmina]\nname={}\nprotocol=RDP\nserver={}:{}\nusername={}\ndomain={}\nignore-tls-errors={}\ndisableclipboard={}\n",
            conn.name,
            conn.host.trim(),
            conn.port,
            conn.username.trim(),
            conn.rdp.domain.trim(),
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
            std::thread::sleep(std::time::Duration::from_secs(20));
            let _ = std::fs::remove_file(remmina_path);
        });

        return Ok(format!(
            "Sessão RDP iniciada via Remmina ({}:{})",
            conn.host, conn.port
        ));
    }

    let mut args = build_freerdp_args(conn);
    let has_password = !conn.password.is_empty();
    if has_password {
        args.push("/from-stdin".to_string());
    }

    let mut cmd = Command::new(&bin_path);
    cmd.args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    if has_password {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }

    let mut child = cmd
        .spawn()
        .with_context(|| format!("Falha ao iniciar {name}"))?;

    if has_password {
        if let Some(mut stdin) = child.stdin.take() {
            let pw = format!("{}\n", conn.password);
            let _ = stdin.write_all(pw.as_bytes());
        }
    }

    Ok(format!(
        "Sessão RDP iniciada via {name} ({}:{})",
        conn.host, conn.port
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Protocol;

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
        assert!(args.contains(&"/cert:ignore".to_string()));
        assert!(args.contains(&"+clipboard".to_string()));

        conn.rdp.clipboard = false;
        let args_no_clip = build_freerdp_args(&conn);
        assert!(args_no_clip.contains(&"-clipboard".to_string()));
        assert!(build_rdp_file_content(&conn).contains("redirectclipboard:i:0"));
    }
}
