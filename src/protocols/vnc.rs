use crate::model::ConnectionEntry;
use crate::protocols::rdp::split_extra_args;
use anyhow::{anyhow, Context, Result};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use uuid::Uuid;

pub fn detect_vnc_binary(custom_binary: &str) -> Option<(String, PathBuf)> {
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
        for candidate in ["vncviewer.exe", "tvnviewer.exe"] {
            if let Ok(found) = which::which(candidate) {
                return Some((candidate.to_string(), found));
            }
        }
        for fallback in [
            r"C:\Program Files\TigerVNC\vncviewer.exe",
            r"C:\Program Files\RealVNC\VNC Viewer\vncviewer.exe",
            r"C:\Program Files\TightVNC\tvnviewer.exe",
        ] {
            let p = PathBuf::from(fallback);
            if p.exists() {
                return Some(("vncviewer.exe".to_string(), p));
            }
        }
        None
    }

    #[cfg(not(target_os = "windows"))]
    {
        for candidate in ["vncviewer", "xtigervncviewer", "gvncviewer", "remmina"] {
            if let Ok(path) = which::which(candidate) {
                return Some((candidate.to_string(), path));
            }
        }
        None
    }
}

pub fn launch_vnc(conn: &ConnectionEntry, custom_binary: &str) -> Result<String> {
    if conn.host.trim().is_empty() {
        return Err(anyhow!("Informe o host/IP para conectar via VNC."));
    }

    let (name, bin_path) = detect_vnc_binary(custom_binary).ok_or_else(|| {
        #[cfg(target_os = "windows")]
        {
            anyhow!(
                "Nenhum cliente VNC encontrado (TigerVNC / RealVNC / TightVNC).\n\
                 Instale o TigerVNC ou configure o caminho do executável em Configurações."
            )
        }
        #[cfg(not(target_os = "windows"))]
        {
            anyhow!(
                "Nenhum cliente VNC encontrado (vncviewer, xtigervncviewer, gvncviewer ou remmina).\n\
                 Instale com: sudo dnf install tigervnc (Fedora) ou sudo apt install tigervnc-viewer (Ubuntu/Debian)."
            )
        }
    })?;

    if name.contains("remmina") {
        let remmina_path = std::env::temp_dir().join(format!("rustrdm_{}.remmina", Uuid::new_v4()));
        let profile = format!(
            "[remmina]\nname={}\nprotocol=VNC\nserver={}:{}\nviewonly={}\ndisableclipboard={}\n",
            conn.name,
            conn.host.trim(),
            conn.port,
            if conn.vnc.view_only { 1 } else { 0 },
            if conn.vnc.clipboard { 0 } else { 1 }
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
            "Sessão VNC iniciada via Remmina ({}:{})",
            conn.host, conn.port
        ));
    }

    let mut args = build_tigervnc_args(conn);

    let mut temp_passwd_file: Option<PathBuf> = None;
    if !conn.password.is_empty() {
        if let Ok(vncpasswd) = which::which("vncpasswd") {
            if let Ok(mut child) = Command::new(vncpasswd)
                .arg("-f")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
            {
                if let Some(mut stdin) = child.stdin.take() {
                    let _ = stdin.write_all(format!("{}\n", conn.password).as_bytes());
                }
                if let Ok(out) = child.wait_with_output() {
                    if out.status.success() && !out.stdout.is_empty() {
                        let p = std::env::temp_dir()
                            .join(format!("rustrdm_vnc_{}.passwd", Uuid::new_v4()));
                        if crate::config::write_private_atomic(&p, &out.stdout).is_ok() {
                            args.push("-passwd".to_string());
                            args.push(p.to_string_lossy().to_string());
                            temp_passwd_file = Some(p);
                        }
                    }
                }
            }
        }
    }

    for extra in split_extra_args(&conn.vnc.extra_args) {
        args.push(extra);
    }

    args.push(format!("{}::{}", conn.host.trim(), conn.port));

    Command::new(&bin_path)
        .args(&args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .with_context(|| format!("Falha ao iniciar {name}"))?;

    if let Some(p) = temp_passwd_file {
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(20));
            let _ = std::fs::remove_file(p);
        });
    }

    Ok(format!(
        "Sessão VNC iniciada via {name} ({}:{})",
        conn.host, conn.port
    ))
}

pub fn build_tigervnc_args(conn: &ConnectionEntry) -> Vec<String> {
    let mut args = Vec::new();
    if conn.vnc.view_only {
        args.push("-ViewOnly".to_string());
    }
    if conn.vnc.shared {
        args.push("-Shared".to_string());
    }
    if conn.vnc.clipboard {
        args.push("-SendClipboard=1".to_string());
        args.push("-AcceptClipboard=1".to_string());
    } else {
        args.push("-SendClipboard=0".to_string());
        args.push("-AcceptClipboard=0".to_string());
    }
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Protocol;

    #[test]
    fn tigervnc_clipboard_flags() {
        let mut conn = ConnectionEntry::new(Protocol::Vnc, "Desktop", "10.0.0.5");
        let args = build_tigervnc_args(&conn);
        assert!(args.contains(&"-SendClipboard=1".to_string()));
        assert!(args.contains(&"-AcceptClipboard=1".to_string()));

        conn.vnc.clipboard = false;
        let args_disabled = build_tigervnc_args(&conn);
        assert!(args_disabled.contains(&"-SendClipboard=0".to_string()));
        assert!(args_disabled.contains(&"-AcceptClipboard=0".to_string()));
    }
}
