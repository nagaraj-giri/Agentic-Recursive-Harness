//! API keys live in the OS keychain (Windows Credential Manager, macOS Keychain). On other systems they go
//! to `~/.osar/secrets.json` with user-only permissions. Keys never enter the database, config, logs or spans.
#[allow(unused_imports)]
use osar_core::{Error, Result};

#[allow(dead_code)]
const SERVICE: &str = "osar";

#[cfg(any(windows, target_os = "macos"))]
pub fn set(name: &str, secret: &str) -> Result<()> {
    keyring::Entry::new(SERVICE, name).and_then(|e| e.set_password(secret)).map_err(|e| Error::Internal(format!("keychain: {e}")))
}
#[cfg(any(windows, target_os = "macos"))]
pub fn get(name: &str) -> Option<String> { keyring::Entry::new(SERVICE, name).ok()?.get_password().ok() }
#[cfg(any(windows, target_os = "macos"))]
pub fn delete(name: &str) -> Result<()> { if let Ok(e) = keyring::Entry::new(SERVICE, name) { let _ = e.delete_credential(); } Ok(()) }

#[cfg(not(any(windows, target_os = "macos")))]
fn file() -> std::path::PathBuf { std::env::var_os("OSAR_HOME").map(std::path::PathBuf::from).unwrap_or_else(|| dirs::home_dir().unwrap_or_default().join(".osar")).join("secrets.json") }
#[cfg(not(any(windows, target_os = "macos")))]
fn load() -> serde_json::Map<String, serde_json::Value> { std::fs::read_to_string(file()).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default() }
#[cfg(not(any(windows, target_os = "macos")))]
fn save(m: &serde_json::Map<String, serde_json::Value>) -> Result<()> {
    let f = file(); if let Some(p) = f.parent() { std::fs::create_dir_all(p)?; }
    std::fs::write(&f, serde_json::to_string(m)?)?;
    #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&f, std::fs::Permissions::from_mode(0o600)); }
    Ok(())
}
#[cfg(not(any(windows, target_os = "macos")))]
pub fn set(name: &str, secret: &str) -> Result<()> { let mut m = load(); m.insert(name.into(), secret.into()); save(&m) }
#[cfg(not(any(windows, target_os = "macos")))]
pub fn get(name: &str) -> Option<String> { load().get(name).and_then(|v| v.as_str()).map(String::from) }
#[cfg(not(any(windows, target_os = "macos")))]
pub fn delete(name: &str) -> Result<()> { let mut m = load(); m.remove(name); save(&m) }

/// Environment variable override (handy for CI): OSAR_KEY_<PROVIDER_ID> (non-alphanumerics → _).
pub fn resolve(name: &str) -> Option<String> {
    let env = format!("OSAR_KEY_{}", name.to_uppercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>());
    std::env::var(env).ok().filter(|s| !s.is_empty()).or_else(|| get(name))
}
