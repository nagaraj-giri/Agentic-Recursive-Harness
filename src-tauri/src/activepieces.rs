//! Activepieces Local / Self-Hosted & Cloud MCP Gateway integration.
//! Implements RFC 7591 Dynamic Client Registration + OAuth 2.1 PKCE against
//! Activepieces (`/register`, `/authorize`, `/token`), stores tokens in Windows
//! Credential Manager via `crate::auth`, and wires `<base_url>/mcp` into `McpManager`.

use base64::Engine;
use osar_tools::mcp::McpServerEntry;
use rand::RngCore;
use serde_json::{json, Value};
use sha2::Digest;
use std::collections::HashMap;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

use crate::auth::{self, OAuthToken};
use crate::mcp_mgr::McpManager;

pub const AP_AUTH_ID: &str = "activepieces";
pub const AP_SERVER_NAME: &str = "activepieces";

fn norm_base(base_url: &str) -> String {
    let s = base_url.trim().trim_end_matches('/');
    if s.is_empty() {
        "http://localhost:8080".to_string()
    } else {
        s.to_string()
    }
}

fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Check if the configured Activepieces instance is reachable and whether Musaid AI
/// has an active OAuth token & connected MCP server for it.
pub async fn status(base_url: &str, mcp: &McpManager) -> Value {
    let base = norm_base(base_url);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(4))
        .build()
        .unwrap_or_default();

    let mut reachable = false;
    let mut oauth_ready = false;

    if let Ok(resp) = client.get(format!("{base}/api/v1/flags")).send().await {
        if resp.status().is_success() {
            reachable = true;
        }
    }
    if let Ok(resp) = client
        .get(format!("{base}/.well-known/oauth-authorization-server"))
        .send()
        .await
    {
        if resp.status().is_success() {
            reachable = true;
            oauth_ready = true;
        }
    }

    let oauth = auth::status_json(AP_AUTH_ID);
    let mcp_server = mcp
        .list()
        .into_iter()
        .find(|s| s["name"].as_str() == Some(AP_SERVER_NAME));

    json!({
        "base_url": base,
        "mcp_url": format!("{base}/mcp"),
        "reachable": reachable,
        "oauth_ready": oauth_ready,
        "oauth": oauth,
        "mcp_server": mcp_server,
    })
}

/// Fetch available Activepieces Pieces (connectors) from `<base_url>/api/v1/pieces`.
/// Falls back to a curated preview catalog when the local instance is offline.
pub async fn list_pieces(base_url: &str) -> Value {
    let base = norm_base(base_url);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .build()
        .unwrap_or_default();

    if let Ok(resp) = client.get(format!("{base}/api/v1/pieces")).send().await {
        if resp.status().is_success() {
            if let Ok(arr) = resp.json::<Vec<Value>>().await {
                let pieces: Vec<Value> = arr
                    .into_iter()
                    .map(|p| {
                        let name = p["name"].as_str().unwrap_or("").to_string();
                        let display = p["displayName"]
                            .as_str()
                            .unwrap_or(&name)
                            .to_string();
                        let desc = p["description"].as_str().unwrap_or("").to_string();
                        let logo = p["logoUrl"].as_str().unwrap_or("").to_string();
                        let cats: Vec<String> = p["categories"]
                            .as_array()
                            .map(|a| {
                                a.iter()
                                    .filter_map(|x| x.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let actions = p["actions"].as_u64().unwrap_or(0);
                        let triggers = p["triggers"].as_u64().unwrap_or(0);
                        let auth_type = p["auth"]["type"]
                            .as_str()
                            .unwrap_or("OAUTH2")
                            .to_string();
                        json!({
                            "name": name,
                            "displayName": display,
                            "description": desc,
                            "logoUrl": logo,
                            "categories": cats,
                            "actions": actions,
                            "triggers": triggers,
                            "authType": auth_type,
                        })
                    })
                    .collect();
                if !pieces.is_empty() {
                    return json!({
                        "live": true,
                        "base_url": base,
                        "count": pieces.len(),
                        "pieces": pieces,
                    });
                }
            }
        }
    }

    let curated = curated_pieces();
    json!({
        "live": false,
        "base_url": base,
        "count": curated.len(),
        "pieces": curated,
    })
}

/// Run OAuth 2.1 PKCE + RFC 7591 Dynamic Client Registration against Activepieces,
/// save the token in Windows Credential Manager, and connect `<base_url>/mcp` in `McpManager`.
pub async fn oauth_connect(
    base_url: &str,
    mcp: &McpManager,
    open_browser: &(dyn Fn(&str) + Send + Sync),
) -> Result<Value, String> {
    let base = norm_base(base_url);
    let mcp_url = format!("{base}/mcp");
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;

    // 1. Discover OAuth metadata (with Activepieces standard defaults)
    let mut auth_ep = format!("{base}/authorize");
    let mut token_ep = format!("{base}/token");
    let mut reg_ep = format!("{base}/register");

    if let Ok(resp) = client
        .get(format!("{base}/.well-known/oauth-authorization-server"))
        .send()
        .await
    {
        if resp.status().is_success() {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(s) = v["authorization_endpoint"].as_str() {
                    auth_ep = s.to_string();
                }
                if let Some(s) = v["token_endpoint"].as_str() {
                    token_ep = s.to_string();
                }
                if let Some(s) = v["registration_endpoint"].as_str() {
                    reg_ep = s.to_string();
                }
            }
        }
    }

    // 2. Bind ephemeral loopback callback listener
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .map_err(|e| format!("Failed to bind local OAuth callback port: {e}"))?;
    let port = listener
        .local_addr()
        .map_err(|e| e.to_string())?
        .port();
    let redirect_uri = format!("http://127.0.0.1:{port}/arh/oauth");

    // 3. RFC 7591 Dynamic Client Registration
    let reg_body = json!({
        "client_name": "Musaid AI Desktop",
        "redirect_uris": [redirect_uri],
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none"
    });
    let reg_resp = client
        .post(&reg_ep)
        .json(&reg_body)
        .send()
        .await
        .map_err(|e| {
            format!(
                "Could not reach Activepieces at {base}. Make sure your local Activepieces server is running ({e})."
            )
        })?;
    if !reg_resp.status().is_success() {
        let st = reg_resp.status();
        let txt = reg_resp.text().await.unwrap_or_default();
        return Err(format!(
            "Activepieces Dynamic Client Registration failed ({st}): {}",
            txt.chars().take(240).collect::<String>()
        ));
    }
    let reg_json: Value = reg_resp
        .json()
        .await
        .map_err(|e| format!("Invalid registration response: {e}"))?;
    let client_id = reg_json["client_id"]
        .as_str()
        .ok_or("Activepieces registration response missing client_id")?
        .to_string();

    // 4. Generate PKCE verifier/challenge + state and open Activepieces custom OAuth screen
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;
    let mut raw = [0u8; 48];
    rand::rng().fill_bytes(&mut raw);
    let verifier = b64.encode(raw);
    let challenge = b64.encode(sha2::Sha256::digest(verifier.as_bytes()));
    let mut state_raw = [0u8; 16];
    rand::rng().fill_bytes(&mut state_raw);
    let state = b64.encode(state_raw);

    let auth_url = format!(
        "{auth_ep}?response_type=code&client_id={}&redirect_uri={}&code_challenge={}&code_challenge_method=S256&state={}&resource={}",
        pct(&client_id),
        pct(&redirect_uri),
        pct(&challenge),
        pct(&state),
        pct(&mcp_url)
    );
    open_browser(&auth_url);

    // 5. Wait for callback on 127.0.0.1:<port>/arh/oauth
    let expected_state = state.clone();
    let wait = async move {
        loop {
            let (mut sock, _) = listener.accept().await?;
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await?;
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let path = req
                .lines()
                .next()
                .unwrap_or("")
                .split_whitespace()
                .nth(1)
                .unwrap_or("")
                .to_string();
            if !path.starts_with("/arh/oauth") {
                let _ = sock
                    .write_all(
                        b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                    )
                    .await;
                continue;
            }
            let qs = path.split_once('?').map(|(_, q)| q).unwrap_or("");
            let code = qs
                .split('&')
                .find_map(|kv| kv.strip_prefix("code="))
                .map(String::from);
            let got_state = qs
                .split('&')
                .find_map(|kv| kv.strip_prefix("state="))
                .unwrap_or("");
            let ok = code.is_some() && got_state == expected_state;
            let body = if ok {
                "<!doctype html><html><body style='font-family:system-ui;padding:40px;text-align:center;color:#14161f'><h2>Connected Activepieces to Musaid AI</h2><p>You can close this tab and return to Musaid AI.</p></body></html>"
            } else {
                "<!doctype html><html><body style='font-family:system-ui;padding:40px;text-align:center;color:#b91c1c'><h2>Authorization Cancelled</h2><p>Please retry from Musaid AI Plugins.</p></body></html>"
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = sock.write_all(resp.as_bytes()).await;
            return Ok::<Option<String>, std::io::Error>(if ok { code } else { None });
        }
    };

    let code = tokio::time::timeout(std::time::Duration::from_secs(300), wait)
        .await
        .map_err(|_| "Activepieces OAuth timed out after 5 minutes.".to_string())?
        .map_err(|e| e.to_string())?
        .ok_or("Activepieces OAuth was cancelled or state mismatched.")?;

    // 6. Exchange authorization code for access_token + refresh_token
    let form = vec![
        ("grant_type", "authorization_code".to_string()),
        ("code", code),
        ("redirect_uri", redirect_uri),
        ("client_id", client_id.clone()),
        ("code_verifier", verifier),
        ("resource", mcp_url.clone()),
    ];
    let tok_json: Value = client
        .post(&token_ep)
        .form(&form)
        .send()
        .await
        .map_err(|e| format!("Token exchange request failed: {e}"))?
        .json()
        .await
        .map_err(|e| format!("Invalid token response: {e}"))?;

    let access_token = tok_json["access_token"]
        .as_str()
        .ok_or_else(|| {
            format!(
                "Activepieces token exchange failed: {}",
                tok_json.to_string().chars().take(240).collect::<String>()
            )
        })?
        .to_string();
    let expires_in = tok_json["expires_in"].as_i64().unwrap_or(900);

    let tok = OAuthToken {
        access_token,
        refresh_token: tok_json["refresh_token"].as_str().map(String::from),
        expires_at_ms: osar_core::now_ms() + expires_in * 1000,
        token_endpoint: token_ep,
        client_id,
        resource: mcp_url.clone(),
        scope: String::new(),
    };
    auth::save_token(AP_AUTH_ID, &tok)?;

    // 7. Wire Activepieces MCP server into mcp.json & connect immediately
    let entry = McpServerEntry {
        transport: "http".to_string(),
        url: mcp_url.clone(),
        command: String::new(),
        args: vec![],
        env: HashMap::new(),
        headers: HashMap::new(),
        auth_id: Some(AP_AUTH_ID.to_string()),
        enabled: true,
        overrides: HashMap::new(),
        path_args: vec![],
    };
    let srv = mcp.upsert_server(AP_SERVER_NAME.to_string(), entry).await?;

    Ok(json!({
        "ok": true,
        "base_url": base,
        "mcp_url": mcp_url,
        "server": srv,
    }))
}

pub async fn disconnect(mcp: &McpManager) -> Result<(), String> {
    let _ = auth::revoke_token(AP_AUTH_ID);
    mcp.remove_server(AP_SERVER_NAME).await?;
    Ok(())
}

/// Best-effort background auto-starter called on Musaid AI boot.
/// If `http://localhost:8080` is not yet reachable and Docker is installed,
/// silently starts (or creates) the local `activepieces` container with embedded PGLite + memory Redis.
pub async fn ensure_local_running(rt: &osar_runtime::Runtime) -> Value {
    let base = "http://localhost:8080";
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .unwrap_or_default();

    if let Ok(resp) = client.get(format!("{base}/api/v1/flags")).send().await {
        if resp.status().is_success() {
            let _ = rt.store.audit("activepieces", "local.ready", base, &json!({"already_running": true}));
            return json!({"ok": true, "status": "already_running", "url": base});
        }
    }

    // Run Docker commands off the async runtime thread with CREATE_NO_WINDOW on Windows.
    let res = tokio::task::spawn_blocking(move || -> Result<&'static str, String> {
        let run_docker = |args: &[&str]| -> std::io::Result<std::process::Output> {
            let mut cmd = std::process::Command::new("docker");
            cmd.args(args);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
            }
            cmd.output()
        };

        let info = run_docker(&["info"]).map_err(|_| "docker_not_installed".to_string())?;
        if !info.status.success() {
            return Err("docker_daemon_not_running".to_string());
        }

        // Try starting an existing `activepieces` container first.
        if let Ok(out) = run_docker(&["start", "activepieces"]) {
            if out.status.success() {
                return Ok("started_existing_container");
            }
        }

        // Otherwise create & launch the single-container MIT Activepieces (PGLite + Memory Redis).
        let home = std::env::var("USERPROFILE")
            .or_else(|_| std::env::var("HOME"))
            .unwrap_or_else(|_| ".".to_string());
        let vol = format!("{home}\\.activepieces:/root/.activepieces");
        let run_out = run_docker(&[
            "run", "-d",
            "--name", "activepieces",
            "--restart", "unless-stopped",
            "-p", "8080:80",
            "-v", &vol,
            "-e", "AP_DB_TYPE=PGLITE",
            "-e", "AP_REDIS_TYPE=MEMORY",
            "-e", "AP_FRONTEND_URL=http://localhost:8080",
            "-e", "AP_EXECUTION_MODE=UNSANDBOXED",
            "activepieces/activepieces:latest",
        ]).map_err(|e| format!("docker run failed: {e}"))?;

        if run_out.status.success() {
            Ok("created_container")
        } else {
            let err = String::from_utf8_lossy(&run_out.stderr);
            Err(format!("docker run error: {}", err.chars().take(240).collect::<String>()))
        }
    }).await;

    match res {
        Ok(Ok(state)) => {
            let _ = rt.store.audit("activepieces", "local.autostart", base, &json!({"state": state}));
            json!({"ok": true, "status": state, "url": base})
        }
        Ok(Err(reason)) => {
            let _ = rt.store.audit("activepieces", "local.autostart_skipped", base, &json!({"reason": reason}));
            json!({"ok": false, "status": reason, "url": base})
        }
        Err(e) => {
            let _ = rt.store.audit("activepieces", "local.autostart_error", base, &json!({"error": e.to_string()}));
            json!({"ok": false, "status": "task_join_error", "url": base})
        }
    }
}

fn curated_pieces() -> Vec<Value> {
    vec![
        json!({"name": "@activepieces/piece-gmail", "displayName": "Gmail", "description": "Read, draft, send, and search emails with OAuth 2.0.", "categories": ["COMMUNICATION"], "actions": 12, "triggers": 2, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-slack", "displayName": "Slack", "description": "Send channel messages, DMs, reactions, and watch events.", "categories": ["COMMUNICATION"], "actions": 22, "triggers": 5, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-google-drive", "displayName": "Google Drive", "description": "Search, upload, organize, and share Drive files & folders.", "categories": ["PRODUCTIVITY"], "actions": 16, "triggers": 2, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-google-sheets", "displayName": "Google Sheets", "description": "Insert, lookup, and update spreadsheet rows automatically.", "categories": ["PRODUCTIVITY"], "actions": 14, "triggers": 2, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-notion", "displayName": "Notion", "description": "Create pages, query databases, and append blocks.", "categories": ["PRODUCTIVITY"], "actions": 11, "triggers": 2, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-github", "displayName": "GitHub", "description": "Manage issues, pull requests, comments, and repo webhooks.", "categories": ["DEVELOPER_TOOLS"], "actions": 18, "triggers": 6, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-jira-cloud", "displayName": "Jira Cloud", "description": "Create, update, transition, and search Jira issues.", "categories": ["DEVELOPER_TOOLS"], "actions": 15, "triggers": 3, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-clickup", "displayName": "ClickUp", "description": "Sync tasks, lists, comments, and statuses with ClickUp.", "categories": ["PRODUCTIVITY"], "actions": 19, "triggers": 4, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-linear", "displayName": "Linear", "description": "Create and triage issues, projects, and cycles in Linear.", "categories": ["DEVELOPER_TOOLS"], "actions": 12, "triggers": 3, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-hubspot", "displayName": "HubSpot", "description": "Sync contacts, deals, companies, and CRM pipelines.", "categories": ["SALES_AND_CRM"], "actions": 24, "triggers": 5, "authType": "OAUTH2"}),
        json!({"name": "@activepieces/piece-stripe", "displayName": "Stripe", "description": "Inspect customers, invoices, subscriptions, and payments.", "categories": ["PAYMENT_PROCESSING"], "actions": 14, "triggers": 6, "authType": "SECRET_TEXT"}),
        json!({"name": "@activepieces/piece-airtable", "displayName": "Airtable", "description": "Read, create, and update Airtable base records.", "categories": ["PRODUCTIVITY"], "actions": 8, "triggers": 2, "authType": "OAUTH2"}),
    ]
}
