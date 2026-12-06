//! Authentication & RBAC for `osar-server`:
//! - Static admin bearer token (default zero-config local mode)
//! - Scoped API keys (`Admin`, `Member`, `Viewer`) with optional project binding
//! - HS256 JWT / OIDC bearer token verification (`exp`, `iss`, `aud`, `sub`, `role` claims)
use axum::http::Method;
use osar_core::Principal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "snake_case")]
pub enum RolePerm { Viewer, Member, Admin }

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScopedKey {
    pub user_id: String,
    pub role: RolePerm,
    #[serde(default)] pub project_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JwtConfig {
    pub secret: String,
    #[serde(default)] pub issuer: Option<String>,
    #[serde(default)] pub audience: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct AuthConfig {
    pub admin_token: String,
    pub scoped_keys: HashMap<String, ScopedKey>,
    pub jwt: Option<JwtConfig>,
}

impl AuthConfig {
    pub fn static_token(token: String) -> Self {
        Self { admin_token: token, ..Default::default() }
    }
    pub fn with_scoped_key(mut self, key: impl Into<String>, info: ScopedKey) -> Self {
        self.scoped_keys.insert(key.into(), info);
        self
    }
    pub fn with_jwt(mut self, jwt: JwtConfig) -> Self {
        self.jwt = Some(jwt);
        self
    }
}

#[derive(Debug, Clone)]
pub struct AuthIdentity {
    pub user_id: Option<String>,
    pub project_id: Option<String>,
    pub role: RolePerm,
}

impl AuthIdentity {
    pub fn apply_to(&self, p: &mut Principal) {
        if let Some(u) = &self.user_id { p.user_id = u.clone(); }
        if let Some(pr) = &self.project_id { p.project_id = Some(pr.clone()); }
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() { return false; }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) { diff |= x ^ y; }
    diff == 0
}

fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        let h = Sha256::digest(key);
        k[..32].copy_from_slice(&h);
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 { ipad[i] ^= k[i]; opad[i] ^= k[i]; }
    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(data);
    let ih = inner.finalize();
    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(ih);
    outer.finalize().into()
}

fn b64url_encode(input: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(T[((n >> 18) & 63) as usize] as char);
        out.push(T[((n >> 12) & 63) as usize] as char);
        if chunk.len() > 1 { out.push(T[((n >> 6) & 63) as usize] as char); }
        if chunk.len() > 2 { out.push(T[(n & 63) as usize] as char); }
    }
    out
}

fn b64url_decode(s: &str) -> Option<Vec<u8>> {
    let val = |c: u8| -> Option<u32> {
        match c {
            b'A'..=b'Z' => Some((c - b'A') as u32),
            b'a'..=b'z' => Some((c - b'a' + 26) as u32),
            b'0'..=b'9' => Some((c - b'0' + 52) as u32),
            b'-' | b'+' => Some(62),
            b'_' | b'/' => Some(63),
            _ => None,
        }
    };
    let bytes: Vec<u8> = s.bytes().filter(|&b| b != b'=').collect();
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    for chunk in bytes.chunks(4) {
        if chunk.len() < 2 { return None; }
        let a = val(chunk[0])?; let b = val(chunk[1])?;
        out.push(((a << 2) | (b >> 4)) as u8);
        if chunk.len() > 2 {
            let c = val(chunk[2])?;
            out.push((((b & 0xf) << 4) | (c >> 2)) as u8);
            if chunk.len() > 3 {
                let d = val(chunk[3])?;
                out.push((((c & 0x3) << 6) | d) as u8);
            }
        }
    }
    Some(out)
}

/// Sign a JSON claims payload with HS256 (handy for tests and local token issuance).
pub fn sign_hs256(claims: &Value, secret: &str) -> String {
    let h = b64url_encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let p = b64url_encode(claims.to_string().as_bytes());
    let signing_input = format!("{h}.{p}");
    let sig = b64url_encode(&hmac_sha256(secret.as_bytes(), signing_input.as_bytes()));
    format!("{signing_input}.{sig}")
}

/// Verify an HS256 JWT token, validating signature, `exp`, `iss`, and `aud`.
pub fn verify_hs256(token: &str, cfg: &JwtConfig) -> Option<AuthIdentity> {
    let mut parts = token.split('.');
    let h = parts.next()?; let p = parts.next()?; let sig = parts.next()?;
    if parts.next().is_some() { return None; }
    let expected = b64url_encode(&hmac_sha256(cfg.secret.as_bytes(), format!("{h}.{p}").as_bytes()));
    if !ct_eq(sig.as_bytes(), expected.as_bytes()) { return None; }
    let payload: Value = serde_json::from_slice(&b64url_decode(p)?).ok()?;
    let now_s = osar_core::now_ms() / 1000;
    if let Some(exp) = payload["exp"].as_i64() { if now_s >= exp { return None; } }
    if let Some(want_iss) = &cfg.issuer { if payload["iss"].as_str() != Some(want_iss.as_str()) { return None; } }
    if let Some(want_aud) = &cfg.audience { if payload["aud"].as_str() != Some(want_aud.as_str()) { return None; } }
    let role = match payload["role"].as_str().unwrap_or("member").to_ascii_lowercase().as_str() {
        "admin" => RolePerm::Admin,
        "viewer" | "read_only" => RolePerm::Viewer,
        _ => RolePerm::Member,
    };
    Some(AuthIdentity {
        user_id: payload["sub"].as_str().map(String::from),
        project_id: payload["project_id"].as_str().map(String::from),
        role,
    })
}

/// Authenticate a bearer token against static admin token, scoped keys, or HS256 JWT config.
pub fn authenticate(cfg: &AuthConfig, given: Option<&str>) -> Option<AuthIdentity> {
    if cfg.admin_token.is_empty() && cfg.scoped_keys.is_empty() && cfg.jwt.is_none() {
        return Some(AuthIdentity { user_id: None, project_id: None, role: RolePerm::Admin });
    }
    let tok = given?;
    if !cfg.admin_token.is_empty() && ct_eq(tok.as_bytes(), cfg.admin_token.as_bytes()) {
        return Some(AuthIdentity { user_id: None, project_id: None, role: RolePerm::Admin });
    }
    if let Some(sk) = cfg.scoped_keys.get(tok) {
        return Some(AuthIdentity { user_id: Some(sk.user_id.clone()), project_id: sk.project_id.clone(), role: sk.role });
    }
    if let Some(jwt) = &cfg.jwt {
        return verify_hs256(tok, jwt);
    }
    None
}

/// Minimum RBAC role required for an HTTP `(method, path)`.
pub fn required_role(method: &Method, path: &str) -> RolePerm {
    if *method == Method::GET { return RolePerm::Viewer; }
    if path.starts_with("/v1/agents") || path.starts_with("/v1/providers") {
        return RolePerm::Admin;
    }
    RolePerm::Member
}
