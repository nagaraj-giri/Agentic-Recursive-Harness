//! Unified OAuth 2.1 PKCE Vault (RFC 9728 Protected Resource Metadata + RFC 8707 Resource Indicators).
//! Shared across remote MCP 2.0 servers, Signal Packs (Gmail/Calendar), and LLM OAuth.
//! Tokens are stored in Windows Credential Manager via `osar_llm::secrets` under key `oauth:<id>`.
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::Digest;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OAuthToken {
    pub access_token: String,
    #[serde(default)] pub refresh_token: Option<String>,
    /// Unix epoch milliseconds when `access_token` expires (0 = unknown/non-expiring).
    #[serde(default)] pub expires_at_ms: i64,
    #[serde(default)] pub token_endpoint: String,
    #[serde(default)] pub client_id: String,
    /// RFC 8707 resource indicator binding this token to a specific MCP server / API.
    #[serde(default)] pub resource: String,
    #[serde(default)] pub scope: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OAuthMeta {
    pub authorization_endpoint: String,
    pub token_endpoint: String,
    #[serde(default)] pub resource: String,
}

fn secret_key(id: &str) -> String { format!("oauth:{id}") }

pub fn load_token(id: &str) -> Option<OAuthToken> {
    let raw = osar_llm::secrets::resolve(&secret_key(id))?;
    serde_json::from_str(&raw).ok()
}

pub fn save_token(id: &str, tok: &OAuthToken) -> Result<(), String> {
    let s = serde_json::to_string(tok).map_err(|e| e.to_string())?;
    osar_llm::secrets::set(&secret_key(id), &s).map_err(|e| e.to_string())
}

pub fn revoke_token(id: &str) -> Result<(), String> {
    let _ = osar_llm::secrets::delete(&secret_key(id));
    Ok(())
}

/// Return a valid access token, transparently refreshing via `refresh_token` if within 60 s of expiry.
pub async fn get_valid_access_token(id: &str) -> Option<String> {
    let tok = load_token(id)?;
    let now = osar_core::now_ms();
    if tok.expires_at_ms == 0 || tok.expires_at_ms > now + 60_000 {
        return Some(tok.access_token);
    }
    let refresh = tok.refresh_token.clone()?;
    if tok.token_endpoint.is_empty() { return Some(tok.access_token); }
    let mut form = vec![
        ("grant_type", "refresh_token".to_string()),
        ("refresh_token", refresh),
    ];
    if !tok.client_id.is_empty() { form.push(("client_id", tok.client_id.clone())); }
    if !tok.resource.is_empty() { form.push(("resource", tok.resource.clone())); }
    let resp = reqwest::Client::new()
        .post(&tok.token_endpoint)
        .form(&form)
        .timeout(std::time::Duration::from_secs(20))
        .send().await.ok()?;
    if !resp.status().is_success() { return None; }
    let v: Value = resp.json().await.ok()?;
    let access = v["access_token"].as_str()?.to_string();
    let expires_in = v["expires_in"].as_i64().unwrap_or(3600);
    let updated = OAuthToken {
        access_token: access.clone(),
        refresh_token: v["refresh_token"].as_str().map(String::from).or(tok.refresh_token),
        expires_at_ms: now + expires_in * 1000,
        ..tok
    };
    let _ = save_token(id, &updated);
    Some(access)
}

/// RFC 9728 discovery: given an MCP 2.0 resource URL, discover its authorization & token endpoints.
pub async fn discover_resource_oauth(resource_url: &str) -> Result<OAuthMeta, String> {
    let u = tauri::Url::parse(resource_url).map_err(|e| format!("invalid URL: {e}"))?;
    let origin = format!("{}://{}{}", u.scheme(), u.host_str().unwrap_or(""), u.port().map(|p| format!(":{p}")).unwrap_or_default());
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let prm_url = format!("{origin}/.well-known/oauth-protected-resource");
    let auth_server = match client.get(&prm_url).send().await {
        Ok(r) if r.status().is_success() => {
            let v: Value = r.json().await.unwrap_or_default();
            v["authorization_servers"].as_array().and_then(|a| a.first()).and_then(|x| x.as_str()).map(String::from).unwrap_or_else(|| origin.clone())
        }
        _ => origin.clone(),
    };
    let as_meta_url = format!("{}/.well-known/oauth-authorization-server", auth_server.trim_end_matches('/'));
    let v: Value = client.get(&as_meta_url).send().await.map_err(|e| format!("OAuth discovery failed: {e}"))?
        .json().await.map_err(|e| format!("bad OAuth metadata: {e}"))?;
    let authorization_endpoint = v["authorization_endpoint"].as_str().ok_or("missing authorization_endpoint")?.to_string();
    let token_endpoint = v["token_endpoint"].as_str().ok_or("missing token_endpoint")?.to_string();
    Ok(OAuthMeta { authorization_endpoint, token_endpoint, resource: resource_url.to_string() })
}

fn pct(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

/// Interactive OAuth 2.1 PKCE flow on an ephemeral localhost port (RFC 8707 resource bound).
pub async fn pkce_signin(id: &str, meta: &OAuthMeta, client_id: &str, scope: &str, open_browser: &(dyn Fn(&str) + Send + Sync)) -> Result<OAuthToken, String> {
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut raw = [0u8; 48];
    rand::rng().fill_bytes(&mut raw);
    let verifier = b64.encode(raw);
    let challenge = b64.encode(sha2::Sha256::digest(verifier.as_bytes()));
    let mut state_raw = [0u8; 16];
    rand::rng().fill_bytes(&mut state_raw);
    let state = b64.encode(state_raw);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let redirect = format!("http://127.0.0.1:{port}/arh/oauth");

    let mut auth_url = format!(
        "{}?response_type=code&client_id={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state={}",
        meta.authorization_endpoint, pct(client_id), pct(&redirect), pct(&challenge), pct(&state)
    );
    if !scope.is_empty() { auth_url.push_str(&format!("&scope={}", pct(scope))); }
    if !meta.resource.is_empty() { auth_url.push_str(&format!("&resource={}", pct(&meta.resource))); }
    open_browser(&auth_url);

    let expected_state = state.clone();
    let wait = async move {
        loop {
            let (mut sock, _) = listener.accept().await?;
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await?;
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("").to_string();
            if !path.starts_with("/arh/oauth") {
                let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
                continue;
            }
            let qs = path.split_once('?').map(|(_, q)| q).unwrap_or("");
            let code = qs.split('&').find_map(|kv| kv.strip_prefix("code=")).map(String::from);
            let got_state = qs.split('&').find_map(|kv| kv.strip_prefix("state=")).unwrap_or("");
            let ok = code.is_some() && got_state == expected_state;
            let body = if ok { "<h3>Signed in to ARH. You can close this tab.</h3>" } else { "<h3>Sign-in cancelled or state mismatch.</h3>" };
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
            let _ = sock.write_all(resp.as_bytes()).await;
            return Ok::<Option<String>, std::io::Error>(if ok { code } else { None });
        }
    };
    let code = tokio::time::timeout(std::time::Duration::from_secs(300), wait).await
        .map_err(|_| "OAuth sign-in timed out after 5 minutes.".to_string())?
        .map_err(|e| e.to_string())?
        .ok_or("OAuth sign-in was cancelled.")?;

    let mut form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code),
        ("redirect_uri", redirect),
        ("client_id", client_id.to_string()),
        ("code_verifier", verifier),
    ];
    if !meta.resource.is_empty() { form.push(("resource", meta.resource.clone())); }
    let v: Value = reqwest::Client::new()
        .post(&meta.token_endpoint)
        .form(&form)
        .timeout(std::time::Duration::from_secs(30))
        .send().await.map_err(|e| e.to_string())?
        .json().await.map_err(|e| e.to_string())?;
    let access_token = v["access_token"].as_str().ok_or_else(|| format!("Token exchange failed: {}", v.to_string().chars().take(200).collect::<String>()))?.to_string();
    let expires_in = v["expires_in"].as_i64().unwrap_or(3600);
    let tok = OAuthToken {
        access_token,
        refresh_token: v["refresh_token"].as_str().map(String::from),
        expires_at_ms: osar_core::now_ms() + expires_in * 1000,
        token_endpoint: meta.token_endpoint.clone(),
        client_id: client_id.to_string(),
        resource: meta.resource.clone(),
        scope: scope.to_string(),
    };
    save_token(id, &tok)?;
    Ok(tok)
}

pub fn status_json(id: &str) -> Value {
    match load_token(id) {
        Some(t) => json!({"connected": true, "expires_at_ms": t.expires_at_ms, "resource": t.resource, "has_refresh": t.refresh_token.is_some()}),
        None => json!({"connected": false}),
    }
}
