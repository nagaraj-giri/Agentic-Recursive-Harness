//! API keys live in the OS keychain (Windows Credential Manager, macOS Keychain). On other systems they go
//! to `~/.osar/secrets.json` with user-only permissions. Keys never enter the database, config, logs or spans.
#[allow(unused_imports)]
use crate::osar_core::{Error, Result};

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

/// Environment variable override (handy for CI & standard BYOK env vars):
/// checks `OSAR_KEY_<ID>`, standard provider env vars (e.g. `OPENAI_API_KEY`, `OLLAMA_API_KEY`),
/// and finally the OS keychain.
pub fn resolve(name: &str) -> Option<String> {
    let env = format!("OSAR_KEY_{}", name.to_uppercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>());
    if let Ok(v) = std::env::var(&env) {
        if !v.is_empty() { return Some(v); }
    }
    if let Some(k) = std_env_var(name) {
        if let Ok(v) = std::env::var(k) {
            if !v.is_empty() { return Some(v); }
        }
    }
    get(name)
}

/// The conventional environment variable for a provider preset (e.g. `openai` -> `OPENAI_API_KEY`).
pub fn std_env_var(name: &str) -> Option<&'static str> {
    match name.to_lowercase().as_str() {
        "anthropic" => Some("ANTHROPIC_API_KEY"),
        "openai" => Some("OPENAI_API_KEY"),
        "gemini" => Some("GEMINI_API_KEY"),
        "deepseek" => Some("DEEPSEEK_API_KEY"),
        "groq" => Some("GROQ_API_KEY"),
        "openrouter" => Some("OPENROUTER_API_KEY"),
        "together" => Some("TOGETHER_API_KEY"),
        "fireworks" => Some("FIREWORKS_API_KEY"),
        "deepinfra" => Some("DEEPINFRA_API_KEY"),
        "cerebras" => Some("CEREBRAS_API_KEY"),
        "perplexity" => Some("PERPLEXITY_API_KEY"),
        "mistral" => Some("MISTRAL_API_KEY"),
        "xai" => Some("XAI_API_KEY"),
        "cohere" => Some("COHERE_API_KEY"),
        "huggingface" => Some("HF_TOKEN"),
        "ollama-cloud" => Some("OLLAMA_API_KEY"),
        "kimi" => Some("MOONSHOT_API_KEY"),
        "zai" | "zai-coding" => Some("ZAI_API_KEY"),
        "nvidia" => Some("NVIDIA_API_KEY"),
        _ => None,
    }
}
