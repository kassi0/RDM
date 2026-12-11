use crate::crypto::VaultEnvelope;
use anyhow::{anyhow, Context, Result};
use reqwest::multipart::{Form, Part};
use reqwest::{Client, StatusCode};
use serde::Deserialize;

pub const VAULT_FILENAME: &str = "rust_rdm_vault.enc";
const DRIVE_FILES_URL: &str = "https://www.googleapis.com/drive/v3/files";
const DRIVE_UPLOAD_URL: &str = "https://www.googleapis.com/upload/drive/v3/files";

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveFileMeta {
    pub id: String,
    #[allow(dead_code)]
    pub name: String,
    #[allow(dead_code)]
    pub modified_time: Option<String>,
    #[allow(dead_code)]
    pub size: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DriveFileList {
    files: Vec<DriveFileMeta>,
}

#[derive(Debug, Deserialize)]
struct UploadResponse {
    id: String,
}

fn parse_drive_error(action: &str, status: StatusCode, body: &str) -> anyhow::Error {
    if body.contains("ACCESS_TOKEN_SCOPE_INSUFFICIENT") || body.contains("insufficientPermissions")
    {
        return anyhow!(
            "Token Google sem permissão para o Google Drive (drive.appdata). Clique em 'Desconectar Gmail', faça login novamente e marque a caixa de permissão do Google Drive na tela do Google."
        );
    }

    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
        if let Some(msg) = json
            .get("error")
            .and_then(|e| e.get("message"))
            .and_then(|v| v.as_str())
        {
            let clean = msg.split_whitespace().collect::<Vec<_>>().join(" ");
            return anyhow!("{action} ({status}): {clean}");
        }
    }

    let clean = body.split_whitespace().collect::<Vec<_>>().join(" ");
    anyhow!("{action} ({status}): {clean}")
}

pub async fn find_vault_file(http: &Client, access_token: &str) -> Result<Option<DriveFileMeta>> {
    let query = format!("name='{VAULT_FILENAME}' and trashed=false");
    let resp = http
        .get(DRIVE_FILES_URL)
        .bearer_auth(access_token)
        .query(&[
            ("spaces", "appDataFolder"),
            ("q", query.as_str()),
            ("fields", "files(id,name,modifiedTime,size)"),
            ("orderBy", "modifiedTime desc"),
            ("pageSize", "1"),
        ])
        .send()
        .await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(parse_drive_error(
            "Falha ao consultar Google Drive",
            status,
            &body,
        ));
    }

    let list: DriveFileList = resp.json().await?;
    Ok(list.files.into_iter().next())
}

pub async fn download_vault(
    http: &Client,
    access_token: &str,
    file_id: &str,
) -> Result<VaultEnvelope> {
    let url = format!("{DRIVE_FILES_URL}/{file_id}?alt=media");
    let resp = http.get(url).bearer_auth(access_token).send().await?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(parse_drive_error(
            "Falha ao baixar cofre do Drive",
            status,
            &body,
        ));
    }

    let envelope: VaultEnvelope = resp
        .json()
        .await
        .context("Cofre baixado do Google Drive possui formato inválido")?;
    Ok(envelope)
}

pub async fn upload_vault(
    http: &Client,
    access_token: &str,
    existing_file_id: Option<&str>,
    envelope: &VaultEnvelope,
) -> Result<String> {
    let body_json = serde_json::to_string_pretty(envelope)?;

    if let Some(file_id) = existing_file_id {
        let url = format!("{DRIVE_UPLOAD_URL}/{file_id}?uploadType=media");
        let resp = http
            .patch(url)
            .bearer_auth(access_token)
            .header("Content-Type", "application/json")
            .body(body_json)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(parse_drive_error(
                "Falha ao atualizar cofre no Drive",
                status,
                &body,
            ));
        }

        let uploaded: UploadResponse = resp.json().await?;
        Ok(uploaded.id)
    } else {
        let metadata = serde_json::json!({
            "name": VAULT_FILENAME,
            "parents": ["appDataFolder"],
            "mimeType": "application/json"
        })
        .to_string();

        let meta_part = Part::text(metadata).mime_str("application/json")?;
        let media_part = Part::text(body_json).mime_str("application/json")?;
        let form = Form::new()
            .part("metadata", meta_part)
            .part("file", media_part);

        let url = format!("{DRIVE_UPLOAD_URL}?uploadType=multipart");
        let resp = http
            .post(url)
            .bearer_auth(access_token)
            .multipart(form)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(parse_drive_error(
                "Falha ao enviar novo cofre ao Drive",
                status,
                &body,
            ));
        }

        let uploaded: UploadResponse = resp.json().await?;
        Ok(uploaded.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_drive_scope_insufficient_error_is_concise() {
        let raw = r#"{
  "error": {
    "code": 403,
    "message": "Request had insufficient authentication scopes.",
    "errors": [
      {
        "message": "Insufficient Permission",
        "reason": "insufficientPermissions"
      }
    ],
    "details": [
      {
        "reason": "ACCESS_TOKEN_SCOPE_INSUFFICIENT"
      }
    ]
  }
}"#;
        let err = parse_drive_error("Falha ao consultar Google Drive", StatusCode::FORBIDDEN, raw);
        let msg = err.to_string();
        assert!(!msg.contains('\n'));
        assert!(msg.contains("drive.appdata"));
        assert!(msg.contains("Desconectar Gmail"));
    }
}
