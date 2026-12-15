use std::path::{Path, PathBuf};

fn extract_oauth_from_json_file(path: &Path) -> Option<(String, String)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let json: serde_json::Value = serde_json::from_str(&raw).ok()?;
    let creds = json.get("installed").or_else(|| json.get("web"))?;
    let client_id = creds
        .get("client_id")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let client_secret = creds
        .get("client_secret")
        .and_then(|v| v.as_str())
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    Some((client_id, client_secret))
}

fn strip_optional_quotes(s: &str) -> String {
    let trimmed = s.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        trimmed[1..trimmed.len() - 1].trim().to_string()
    } else {
        trimmed.to_string()
    }
}

fn extract_oauth_from_env_file(path: &Path) -> Option<(String, String)> {
    let raw = std::fs::read_to_string(path).ok()?;
    let mut client_id = String::new();
    let mut client_secret = String::new();

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, val)) = trimmed.split_once('=') {
            match key.trim() {
                "RUSTRDM_GOOGLE_CLIENT_ID" => client_id = strip_optional_quotes(val),
                "RUSTRDM_GOOGLE_CLIENT_SECRET" => client_secret = strip_optional_quotes(val),
                _ => {}
            }
        }
    }

    if client_id.is_empty() {
        None
    } else {
        Some((client_id, client_secret))
    }
}

fn resolve_build_google_oauth() -> (String, String) {
    println!("cargo:rerun-if-env-changed=RUSTRDM_GOOGLE_CLIENT_ID");
    println!("cargo:rerun-if-env-changed=RUSTRDM_GOOGLE_CLIENT_SECRET");
    println!("cargo:rerun-if-env-changed=RUSTRDM_GOOGLE_OAUTH_JSON");
    println!("cargo:rerun-if-changed=.env.oauth");

    if let Ok(env_id) = std::env::var("RUSTRDM_GOOGLE_CLIENT_ID") {
        let client_id = env_id.trim().to_string();
        if !client_id.is_empty() {
            let client_secret = std::env::var("RUSTRDM_GOOGLE_CLIENT_SECRET")
                .map(|s| s.trim().to_string())
                .unwrap_or_default();
            return (client_id, client_secret);
        }
    }

    if let Ok(json_path_raw) = std::env::var("RUSTRDM_GOOGLE_OAUTH_JSON") {
        let trimmed = json_path_raw.trim();
        if !trimmed.is_empty() {
            let path = PathBuf::from(trimmed);
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
                if let Some(pair) = extract_oauth_from_json_file(&path) {
                    return pair;
                }
            }
        }
    }

    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));

    if let Ok(entries) = std::fs::read_dir(&manifest_dir) {
        let mut json_candidates: Vec<PathBuf> = entries
            .filter_map(|entry| entry.ok().map(|e| e.path()))
            .filter(|p| {
                p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("client_secret_") && n.ends_with(".json"))
            })
            .collect();
        json_candidates.sort();
        for path in json_candidates {
            println!("cargo:rerun-if-changed={}", path.display());
            if let Some(pair) = extract_oauth_from_json_file(&path) {
                return pair;
            }
        }
    }

    let env_oauth_path = manifest_dir.join(".env.oauth");
    if env_oauth_path.exists() {
        if let Some(pair) = extract_oauth_from_env_file(&env_oauth_path) {
            return pair;
        }
    }

    (String::new(), String::new())
}

fn main() {
    println!("cargo:rerun-if-changed=packaging/assets/remote-access-manager.ico");
    println!("cargo:rerun-if-changed=packaging/assets/remote-access-manager.svg");

    let (client_id, client_secret) = resolve_build_google_oauth();
    println!("cargo:rustc-env=BUILD_GOOGLE_CLIENT_ID={client_id}");
    println!("cargo:rustc-env=BUILD_GOOGLE_CLIENT_SECRET={client_secret}");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "Remote Access Manager");
        res.set("FileDescription", "Remote Access Manager");
        res.set("OriginalFilename", "remote-access-manager.exe");

        let ico_path = std::path::Path::new("packaging/assets/remote-access-manager.ico");
        if ico_path.exists() {
            res.set_icon("packaging/assets/remote-access-manager.ico");
        }
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource skipped: {err}");
        }
    }
}
