use crate::config::GoogleTokens;
use anyhow::{anyhow, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use chrono::{Duration, Utc};
use rand::RngCore;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use url::Url;

const GOOGLE_AUTH_URL: &str = "https://accounts.google.com/o/oauth2/v2/auth";
const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const GOOGLE_USERINFO_URL: &str = "https://www.googleapis.com/oauth2/v3/userinfo";
const OAUTH_SCOPES: &str = "https://www.googleapis.com/auth/drive.appdata openid email profile";

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    expires_in: i64,
    refresh_token: Option<String>,
    scope: Option<String>,
}

#[derive(Debug, Deserialize)]
struct UserInfoResponse {
    email: Option<String>,
    name: Option<String>,
}

pub fn generate_pkce() -> (String, String) {
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    let verifier = URL_SAFE_NO_PAD.encode(raw);
    let digest = Sha256::digest(verifier.as_bytes());
    let challenge = URL_SAFE_NO_PAD.encode(digest);
    (verifier, challenge)
}

pub fn generate_state() -> String {
    let mut raw = [0u8; 24];
    rand::thread_rng().fill_bytes(&mut raw);
    URL_SAFE_NO_PAD.encode(raw)
}

pub async fn sign_in_with_google(client_id: &str, client_secret: &str) -> Result<GoogleTokens> {
    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err(anyhow!(
            "Configure o Google OAuth Client ID antes de entrar com o Gmail."
        ));
    }

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("Falha ao abrir porta local para callback OAuth")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let (verifier, challenge) = generate_pkce();
    let state = generate_state();

    let mut auth_url = Url::parse(GOOGLE_AUTH_URL)?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", OAUTH_SCOPES)
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "select_account consent");

    open::that(auth_url.as_str())
        .context("Não foi possível abrir o navegador padrão para login Google")?;

    let code = tokio::time::timeout(
        std::time::Duration::from_secs(300),
        wait_for_oauth_callback(listener, &state),
    )
    .await
    .map_err(|_| anyhow!("Tempo esgotado aguardando autenticação no navegador (5 minutos)."))??;

    let http = crate::cloud::shared_http_client();
    let mut form: Vec<(&str, String)> = vec![
        ("code", code),
        ("client_id", client_id.to_string()),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code".to_string()),
        ("code_verifier", verifier),
    ];
    if !client_secret.trim().is_empty() {
        form.push(("client_secret", client_secret.trim().to_string()));
    }

    let resp = http.post(GOOGLE_TOKEN_URL).form(&form).send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(format_google_api_error(
            "Erro na troca de token Google",
            status,
            &body
        )));
    }

    let token_data: TokenResponse = resp.json().await?;
    let granted_scopes = token_data.scope.as_deref().unwrap_or("");
    if !granted_scopes.contains("https://www.googleapis.com/auth/drive.appdata") {
        return Err(anyhow!(
            "Permissão do Google Drive (drive.appdata) não concedida. Entre novamente com o Gmail e marque a caixa de acesso ao Google Drive na tela do Google (e verifique se o escopo '.../auth/drive.appdata' está adicionado no Google Cloud Console)."
        ));
    }
    let user_info: UserInfoResponse = http
        .get(GOOGLE_USERINFO_URL)
        .bearer_auth(&token_data.access_token)
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;

    let email = user_info
        .email
        .ok_or_else(|| anyhow!("Conta Google não retornou o endereço de e-mail"))?;

    Ok(GoogleTokens {
        access_token: token_data.access_token,
        refresh_token: token_data.refresh_token,
        expires_at: Utc::now() + Duration::seconds(token_data.expires_in.max(60)),
        email,
        display_name: user_info.name,
    })
}

async fn wait_for_oauth_callback(listener: TcpListener, expected_state: &str) -> Result<String> {
    loop {
        let (mut socket, _) = listener.accept().await?;
        let mut buf = vec![0u8; 8192];
        let n = socket.read(&mut buf).await?;
        if n == 0 {
            continue;
        }
        let req_str = String::from_utf8_lossy(&buf[..n]);
        let first_line = req_str.lines().next().unwrap_or("");
        let path_part = first_line.split_whitespace().nth(1).unwrap_or("/");

        if path_part.starts_with("/favicon") {
            let _ = socket
                .write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\n\r\n")
                .await;
            continue;
        }

        let parsed = Url::parse(&format!("http://127.0.0.1{path_part}"))?;
        let params: HashMap<String, String> = parsed
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();

        if let Some(err) = params.get("error") {
            let html = format!(
                "<html><body style='font-family:sans-serif;padding:40px'><h2>Autenticacao cancelada</h2><p>Erro: {err}</p><p>Voce pode fechar esta aba.</p></body></html>"
            );
            send_http_html(&mut socket, &html).await;
            return Err(anyhow!("Autenticação Google recusada: {err}"));
        }

        let returned_state = params.get("state").map(String::as_str).unwrap_or("");
        if returned_state != expected_state {
            let html = "<html><body style='font-family:sans-serif;padding:40px'><h2>Estado OAuth invalido</h2><p>Tente autenticar novamente.</p></body></html>";
            send_http_html(&mut socket, html).await;
            return Err(anyhow!("Parâmetro state OAuth inválido"));
        }

        if let Some(code) = params.get("code") {
            let html = "<html><body style='font-family:sans-serif;background:#0d1117;color:#e6edf3;padding:48px;text-align:center'><h2>Login Google concluido!</h2><p>Sua conta Gmail foi conectada ao Remote Access Manager. Voce ja pode fechar esta aba e voltar para a aplicacao.</p></body></html>";
            send_http_html(&mut socket, html).await;
            return Ok(code.clone());
        }

        let html = "<html><body style='font-family:sans-serif;padding:40px'><h2>Resposta invalida</h2></body></html>";
        send_http_html(&mut socket, html).await;
        return Err(anyhow!("Código de autorização OAuth ausente"));
    }
}

async fn send_http_html(socket: &mut tokio::net::TcpStream, html: &str) {
    let resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        html.len(),
        html
    );
    let _ = socket.write_all(resp.as_bytes()).await;
    let _ = socket.shutdown().await;
}

pub async fn ensure_valid_token(
    client_id: &str,
    client_secret: &str,
    tokens: &GoogleTokens,
) -> Result<GoogleTokens> {
    if tokens.expires_at > Utc::now() + Duration::seconds(60) {
        return Ok(tokens.clone());
    }

    let refresh_token = tokens.refresh_token.as_ref().ok_or_else(|| {
        anyhow!("Token Google expirado e sem refresh_token. Entre novamente com o Gmail.")
    })?;

    let client_id = client_id.trim();
    if client_id.is_empty() {
        return Err(anyhow!("Google OAuth Client ID não configurado."));
    }

    let http = crate::cloud::shared_http_client();
    let mut form: Vec<(&str, String)> = vec![
        ("client_id", client_id.to_string()),
        ("refresh_token", refresh_token.clone()),
        ("grant_type", "refresh_token".to_string()),
    ];
    if !client_secret.trim().is_empty() {
        form.push(("client_secret", client_secret.trim().to_string()));
    }

    let resp = http.post(GOOGLE_TOKEN_URL).form(&form).send().await?;
    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(anyhow!(format_google_api_error(
            "Falha ao renovar sessão Google. Entre novamente",
            status,
            &body
        )));
    }

    let refreshed: TokenResponse = resp.json().await?;
    Ok(GoogleTokens {
        access_token: refreshed.access_token,
        refresh_token: refreshed
            .refresh_token
            .or_else(|| tokens.refresh_token.clone()),
        expires_at: Utc::now() + Duration::seconds(refreshed.expires_in.max(60)),
        email: tokens.email.clone(),
        display_name: tokens.display_name.clone(),
    })
}

fn format_google_api_error(prefix: &str, status: reqwest::StatusCode, body: &str) -> String {
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body) {
        let desc = json
            .get("error_description")
            .and_then(|v| v.as_str())
            .or_else(|| {
                json.get("error")
                    .and_then(|e| e.get("message"))
                    .and_then(|v| v.as_str())
            })
            .or_else(|| json.get("error").and_then(|v| v.as_str()));
        if let Some(msg) = desc {
            let clean = msg.split_whitespace().collect::<Vec<_>>().join(" ");
            return format!("{prefix} ({status}): {clean}");
        }
    }
    let clean = body.split_whitespace().collect::<Vec<_>>().join(" ");
    format!("{prefix} ({status}): {clean}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pkce_generates_valid_pair() {
        let (verifier, challenge) = generate_pkce();
        assert!(!verifier.is_empty());
        assert!(!challenge.is_empty());
        assert_ne!(verifier, challenge);
        assert!(!verifier.contains('='));
        assert!(!challenge.contains('='));
    }
}
