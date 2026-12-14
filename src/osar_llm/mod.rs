//! # osar-llm — the LLM gateway
//! One entry point (`Gateway::chat`) for every model call made by every agent:
//! provider routing + fallback, structured output with one repair retry, per-agent and per-provider
//! budgets in AED, concurrency limits, usage ledger and `chat {model}` spans (OTel GenAI conventions).
//!
//! **BYOK**: `Gateway::add_provider(config, Some(key))` stores the key in the OS keychain, builds the
//! adapter and lists its models. Any OpenAI-compatible service works with a base URL and nothing else.
pub mod adapters;
pub mod secrets;
pub use crate::osar_core::json;

use adapters::*;
use crate::osar_core::{Agent, Ctx, Error, LlmRequest, LlmResponse, Message, ModelInfo, Provider, Result};
use crate::osar_store::{Store, UsageRow, AED_PER_USD};
use crate::osar_telemetry::Telemetry;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use tokio::sync::Semaphore;

/// Known services: (preset, kind, base_url, needs_key, json_mode, default_model).
/// Covers 26 cloud gateways, Ollama Cloud, and local OpenAI-compatible runtimes.
pub const PRESETS: &[(&str, &str, &str, bool, bool, &str)] = &[
    // Frontier & cloud providers
    ("anthropic", "anthropic", "https://api.anthropic.com", true, false, "claude-sonnet-4-6"),
    ("openai", "openai-compat", "https://api.openai.com/v1", true, true, "gpt-5"),
    ("gemini", "gemini", "https://generativelanguage.googleapis.com", true, true, "gemini-2.5-pro"),
    ("deepseek", "openai-compat", "https://api.deepseek.com/v1", true, true, "deepseek-reasoner"),
    ("groq", "openai-compat", "https://api.groq.com/openai/v1", true, true, "llama-3.3-70b-versatile"),
    ("openrouter", "openai-compat", "https://openrouter.ai/api/v1", true, true, "anthropic/claude-sonnet-4.6"),
    ("together", "openai-compat", "https://api.together.xyz/v1", true, true, "meta-llama/Llama-3.3-70B-Instruct-Turbo"),
    ("fireworks", "openai-compat", "https://api.fireworks.ai/inference/v1", true, true, "accounts/fireworks/models/deepseek-v3"),
    ("deepinfra", "openai-compat", "https://api.deepinfra.com/v1/openai", true, true, "Qwen/Qwen3-Coder-480B-A35B-Instruct"),
    ("cerebras", "openai-compat", "https://api.cerebras.ai/v1", true, true, "qwen-3-coder-480b"),
    ("perplexity", "openai-compat", "https://api.perplexity.ai", true, true, "sonar-pro"),
    ("mistral", "openai-compat", "https://api.mistral.ai/v1", true, true, "codestral-latest"),
    ("xai", "openai-compat", "https://api.x.ai/v1", true, true, "grok-4"),
    ("cohere", "openai-compat", "https://api.cohere.ai/compatibility/v1", true, true, "command-a-03-2025"),
    ("huggingface", "openai-compat", "https://router.huggingface.co/v1", true, true, "Qwen/Qwen2.5-Coder-32B-Instruct"),
    ("kimi", "openai-compat", "https://api.moonshot.ai/v1", true, true, "kimi-k2.6"),
    ("zai", "openai-compat", "https://api.z.ai/api/paas/v4", true, true, "glm-4.6"),
    ("zai-coding", "openai-compat", "https://api.z.ai/api/coding/paas/v4", true, true, "glm-4.6"),
    ("nvidia", "openai-compat", "https://integrate.api.nvidia.com/v1", true, true, "meta/llama-3.3-70b-instruct"),
    ("bedrock-gateway", "openai-compat", "http://127.0.0.1:8000/api/v1", true, true, "anthropic.claude-3-7-sonnet-20250219-v1:0"),
    // Ollama Cloud + Local ecosystem
    ("ollama-cloud", "openai-compat", "https://ollama.com/v1", true, true, "qwen3-coder:480b-cloud"),
    ("ollama", "openai-compat", "http://127.0.0.1:11434/v1", false, true, "qwen2.5-coder:14b"),
    ("lmstudio", "openai-compat", "http://127.0.0.1:1234/v1", false, true, "local-model"),
    ("llamacpp", "openai-compat", "http://127.0.0.1:8080/v1", false, true, "local-model"),
    ("vllm", "openai-compat", "http://127.0.0.1:8000/v1", false, true, "local-model"),
    ("jan", "openai-compat", "http://127.0.0.1:1337/v1", false, true, "local-model"),
    ("localai", "openai-compat", "http://127.0.0.1:8081/v1", false, true, "local-model"),
];

/// Curated model metadata entry powering `arh providers catalog`, pricing, and context-window budgets.
#[derive(Debug, Clone, Copy, Serialize)]
pub struct ModelCatalogEntry {
    pub preset: &'static str,
    pub model: &'static str,
    pub context_k: u32,
    pub native_tools: bool,
    pub input_per_m_usd: f64,
    pub output_per_m_usd: f64,
}

/// 76+ curated cloud & local models across 27 presets (OpenCode-class breadth).
pub const MODEL_CATALOG: &[ModelCatalogEntry] = &[
    // Anthropic (6)
    ModelCatalogEntry { preset: "anthropic", model: "claude-opus-4-6", context_k: 200, native_tools: true, input_per_m_usd: 15.0, output_per_m_usd: 75.0 },
    ModelCatalogEntry { preset: "anthropic", model: "claude-sonnet-4-6", context_k: 200, native_tools: true, input_per_m_usd: 3.0, output_per_m_usd: 15.0 },
    ModelCatalogEntry { preset: "anthropic", model: "claude-sonnet-4-5", context_k: 200, native_tools: true, input_per_m_usd: 3.0, output_per_m_usd: 15.0 },
    ModelCatalogEntry { preset: "anthropic", model: "claude-haiku-4-5", context_k: 200, native_tools: true, input_per_m_usd: 0.8, output_per_m_usd: 4.0 },
    ModelCatalogEntry { preset: "anthropic", model: "claude-3-7-sonnet-latest", context_k: 200, native_tools: true, input_per_m_usd: 3.0, output_per_m_usd: 15.0 },
    ModelCatalogEntry { preset: "anthropic", model: "claude-3-5-haiku-latest", context_k: 200, native_tools: true, input_per_m_usd: 0.8, output_per_m_usd: 4.0 },
    // OpenAI (9)
    ModelCatalogEntry { preset: "openai", model: "gpt-5", context_k: 400, native_tools: true, input_per_m_usd: 2.5, output_per_m_usd: 10.0 },
    ModelCatalogEntry { preset: "openai", model: "gpt-5-mini", context_k: 400, native_tools: true, input_per_m_usd: 0.25, output_per_m_usd: 2.0 },
    ModelCatalogEntry { preset: "openai", model: "gpt-5-nano", context_k: 400, native_tools: true, input_per_m_usd: 0.05, output_per_m_usd: 0.4 },
    ModelCatalogEntry { preset: "openai", model: "gpt-4.1", context_k: 1000, native_tools: true, input_per_m_usd: 2.0, output_per_m_usd: 8.0 },
    ModelCatalogEntry { preset: "openai", model: "gpt-4.1-mini", context_k: 1000, native_tools: true, input_per_m_usd: 0.4, output_per_m_usd: 1.6 },
    ModelCatalogEntry { preset: "openai", model: "gpt-4.1-nano", context_k: 1000, native_tools: true, input_per_m_usd: 0.1, output_per_m_usd: 0.4 },
    ModelCatalogEntry { preset: "openai", model: "o3", context_k: 200, native_tools: true, input_per_m_usd: 2.0, output_per_m_usd: 8.0 },
    ModelCatalogEntry { preset: "openai", model: "o4-mini", context_k: 200, native_tools: true, input_per_m_usd: 1.1, output_per_m_usd: 4.4 },
    ModelCatalogEntry { preset: "openai", model: "codex-mini-latest", context_k: 200, native_tools: true, input_per_m_usd: 1.5, output_per_m_usd: 6.0 },
    // Gemini (6)
    ModelCatalogEntry { preset: "gemini", model: "gemini-2.5-pro", context_k: 1000, native_tools: true, input_per_m_usd: 1.25, output_per_m_usd: 10.0 },
    ModelCatalogEntry { preset: "gemini", model: "gemini-2.5-flash", context_k: 1000, native_tools: true, input_per_m_usd: 0.15, output_per_m_usd: 0.6 },
    ModelCatalogEntry { preset: "gemini", model: "gemini-2.5-flash-lite", context_k: 1000, native_tools: true, input_per_m_usd: 0.075, output_per_m_usd: 0.3 },
    ModelCatalogEntry { preset: "gemini", model: "gemini-3-pro-preview", context_k: 1000, native_tools: true, input_per_m_usd: 2.0, output_per_m_usd: 12.0 },
    ModelCatalogEntry { preset: "gemini", model: "gemini-3-flash-preview", context_k: 1000, native_tools: true, input_per_m_usd: 0.2, output_per_m_usd: 0.8 },
    ModelCatalogEntry { preset: "gemini", model: "gemini-2.0-flash", context_k: 1000, native_tools: true, input_per_m_usd: 0.1, output_per_m_usd: 0.4 },
    // DeepSeek (4)
    ModelCatalogEntry { preset: "deepseek", model: "deepseek-reasoner", context_k: 128, native_tools: true, input_per_m_usd: 0.55, output_per_m_usd: 2.19 },
    ModelCatalogEntry { preset: "deepseek", model: "deepseek-chat", context_k: 128, native_tools: true, input_per_m_usd: 0.27, output_per_m_usd: 1.1 },
    ModelCatalogEntry { preset: "deepseek", model: "deepseek-v4-pro", context_k: 1000, native_tools: true, input_per_m_usd: 0.6, output_per_m_usd: 2.4 },
    ModelCatalogEntry { preset: "deepseek", model: "deepseek-v4-flash", context_k: 1000, native_tools: true, input_per_m_usd: 0.15, output_per_m_usd: 0.6 },
    // Groq (5)
    ModelCatalogEntry { preset: "groq", model: "llama-3.3-70b-versatile", context_k: 128, native_tools: true, input_per_m_usd: 0.59, output_per_m_usd: 0.79 },
    ModelCatalogEntry { preset: "groq", model: "llama-3.1-8b-instant", context_k: 128, native_tools: true, input_per_m_usd: 0.05, output_per_m_usd: 0.08 },
    ModelCatalogEntry { preset: "groq", model: "qwen-qwq-32b", context_k: 128, native_tools: true, input_per_m_usd: 0.29, output_per_m_usd: 0.39 },
    ModelCatalogEntry { preset: "groq", model: "deepseek-r1-distill-llama-70b", context_k: 128, native_tools: true, input_per_m_usd: 0.75, output_per_m_usd: 0.99 },
    ModelCatalogEntry { preset: "groq", model: "meta-llama/llama-4-scout-17b-16e-instruct", context_k: 128, native_tools: true, input_per_m_usd: 0.11, output_per_m_usd: 0.34 },
    // OpenRouter (6)
    ModelCatalogEntry { preset: "openrouter", model: "anthropic/claude-sonnet-4.6", context_k: 200, native_tools: true, input_per_m_usd: 3.0, output_per_m_usd: 15.0 },
    ModelCatalogEntry { preset: "openrouter", model: "anthropic/claude-opus-4.6", context_k: 200, native_tools: true, input_per_m_usd: 15.0, output_per_m_usd: 75.0 },
    ModelCatalogEntry { preset: "openrouter", model: "openai/gpt-5", context_k: 400, native_tools: true, input_per_m_usd: 2.5, output_per_m_usd: 10.0 },
    ModelCatalogEntry { preset: "openrouter", model: "google/gemini-2.5-pro", context_k: 1000, native_tools: true, input_per_m_usd: 1.25, output_per_m_usd: 10.0 },
    ModelCatalogEntry { preset: "openrouter", model: "deepseek/deepseek-r1", context_k: 128, native_tools: true, input_per_m_usd: 0.55, output_per_m_usd: 2.19 },
    ModelCatalogEntry { preset: "openrouter", model: "qwen/qwen3-coder", context_k: 256, native_tools: true, input_per_m_usd: 0.3, output_per_m_usd: 1.2 },
    // Together / Fireworks / DeepInfra / Cerebras (10)
    ModelCatalogEntry { preset: "together", model: "meta-llama/Llama-3.3-70B-Instruct-Turbo", context_k: 128, native_tools: true, input_per_m_usd: 0.88, output_per_m_usd: 0.88 },
    ModelCatalogEntry { preset: "together", model: "Qwen/Qwen2.5-Coder-32B-Instruct", context_k: 128, native_tools: true, input_per_m_usd: 0.8, output_per_m_usd: 0.8 },
    ModelCatalogEntry { preset: "together", model: "deepseek-ai/DeepSeek-V3", context_k: 128, native_tools: true, input_per_m_usd: 1.25, output_per_m_usd: 1.25 },
    ModelCatalogEntry { preset: "fireworks", model: "accounts/fireworks/models/deepseek-v3", context_k: 128, native_tools: true, input_per_m_usd: 0.9, output_per_m_usd: 0.9 },
    ModelCatalogEntry { preset: "fireworks", model: "accounts/fireworks/models/deepseek-r1", context_k: 128, native_tools: true, input_per_m_usd: 3.0, output_per_m_usd: 8.0 },
    ModelCatalogEntry { preset: "fireworks", model: "accounts/fireworks/models/qwen3-coder-480b-a35b-instruct", context_k: 256, native_tools: true, input_per_m_usd: 0.45, output_per_m_usd: 1.8 },
    ModelCatalogEntry { preset: "deepinfra", model: "Qwen/Qwen3-Coder-480B-A35B-Instruct", context_k: 256, native_tools: true, input_per_m_usd: 0.3, output_per_m_usd: 1.2 },
    ModelCatalogEntry { preset: "deepinfra", model: "deepseek-ai/DeepSeek-V3-0324", context_k: 128, native_tools: true, input_per_m_usd: 0.3, output_per_m_usd: 0.9 },
    ModelCatalogEntry { preset: "cerebras", model: "qwen-3-coder-480b", context_k: 128, native_tools: true, input_per_m_usd: 2.0, output_per_m_usd: 2.0 },
    ModelCatalogEntry { preset: "cerebras", model: "llama-3.3-70b", context_k: 128, native_tools: true, input_per_m_usd: 0.85, output_per_m_usd: 1.2 },
    // Mistral / xAI / Perplexity / Cohere / Kimi / Z.ai / HF / NVIDIA (12)
    ModelCatalogEntry { preset: "mistral", model: "codestral-latest", context_k: 256, native_tools: true, input_per_m_usd: 0.3, output_per_m_usd: 0.9 },
    ModelCatalogEntry { preset: "mistral", model: "mistral-large-latest", context_k: 128, native_tools: true, input_per_m_usd: 2.0, output_per_m_usd: 6.0 },
    ModelCatalogEntry { preset: "mistral", model: "devstral-small-latest", context_k: 128, native_tools: true, input_per_m_usd: 0.1, output_per_m_usd: 0.3 },
    ModelCatalogEntry { preset: "xai", model: "grok-4", context_k: 256, native_tools: true, input_per_m_usd: 3.0, output_per_m_usd: 15.0 },
    ModelCatalogEntry { preset: "xai", model: "grok-3-mini", context_k: 131, native_tools: true, input_per_m_usd: 0.3, output_per_m_usd: 0.5 },
    ModelCatalogEntry { preset: "perplexity", model: "sonar-pro", context_k: 200, native_tools: false, input_per_m_usd: 3.0, output_per_m_usd: 15.0 },
    ModelCatalogEntry { preset: "perplexity", model: "sonar-reasoning-pro", context_k: 128, native_tools: false, input_per_m_usd: 2.0, output_per_m_usd: 8.0 },
    ModelCatalogEntry { preset: "cohere", model: "command-a-03-2025", context_k: 256, native_tools: true, input_per_m_usd: 2.5, output_per_m_usd: 10.0 },
    ModelCatalogEntry { preset: "kimi", model: "kimi-k2.6", context_k: 256, native_tools: true, input_per_m_usd: 0.6, output_per_m_usd: 2.5 },
    ModelCatalogEntry { preset: "zai", model: "glm-4.6", context_k: 200, native_tools: true, input_per_m_usd: 0.5, output_per_m_usd: 2.0 },
    ModelCatalogEntry { preset: "huggingface", model: "Qwen/Qwen2.5-Coder-32B-Instruct", context_k: 128, native_tools: true, input_per_m_usd: 0.2, output_per_m_usd: 0.6 },
    ModelCatalogEntry { preset: "nvidia", model: "meta/llama-3.3-70b-instruct", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    // Ollama Cloud (6)
    ModelCatalogEntry { preset: "ollama-cloud", model: "qwen3-coder:480b-cloud", context_k: 256, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama-cloud", model: "deepseek-v3.1:671b-cloud", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama-cloud", model: "gpt-oss:120b-cloud", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama-cloud", model: "gpt-oss:20b-cloud", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama-cloud", model: "kimi-k2:1t-cloud", context_k: 256, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama-cloud", model: "glm-4.6:cloud", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    // Local Ollama / LM Studio / llama.cpp / vLLM / Jan / LocalAI (14)
    ModelCatalogEntry { preset: "ollama", model: "qwen2.5-coder:32b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "qwen2.5-coder:14b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "qwen2.5-coder:7b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "qwen3:32b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "qwen3:14b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "qwen3:8b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "deepseek-r1:14b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "devstral:24b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "llama3.3:70b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "llama3.2", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "ollama", model: "gemma3:27b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "lmstudio", model: "qwen2.5-coder-14b-instruct", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "llamacpp", model: "qwen3-coder-30b-a3b", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "vllm", model: "Qwen/Qwen2.5-Coder-32B-Instruct", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "jan", model: "llama-3.2-3b-instruct", context_k: 128, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
    ModelCatalogEntry { preset: "localai", model: "gpt-4", context_k: 64, native_tools: true, input_per_m_usd: 0.0, output_per_m_usd: 0.0 },
];

pub fn catalog_for_preset(preset_name: &str) -> Vec<&'static ModelCatalogEntry> {
    MODEL_CATALOG
        .iter()
        .filter(|m| m.preset.eq_ignore_ascii_case(preset_name))
        .collect()
}

pub fn lookup_model_catalog(model_id: &str) -> Option<&'static ModelCatalogEntry> {
    let q = model_id.to_lowercase();
    MODEL_CATALOG
        .iter()
        .find(|m| m.model.to_lowercase() == q || q.contains(&m.model.to_lowercase()))
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProviderConfig {
    /// Unique id, e.g. "openai", "anthropic", "groq-work", "cli:claude-code".
    pub id: String,
    /// "openai-compat" | "anthropic" | "gemini" | "cli" | "command". Optional when `preset` is set.
    #[serde(default)] pub kind: String,
    /// Preset name used for defaults and pricing ("openai", "groq"…); "custom" otherwise.
    #[serde(default)] pub preset: String,
    #[serde(default)] pub base_url: String,
    #[serde(default)] pub default_model: String,
    #[serde(default)] pub json_mode: Option<bool>,
    /// cli: "claude-code" | "codex" | "kimi" | "qwen-code"
    #[serde(default)] pub cli_tool: String,
    #[serde(default)] pub command: Vec<String>,
    #[serde(default)] pub monthly_budget_aed: Option<f64>,
    /// Parallel calls allowed (CLIs: 1–2).
    #[serde(default)] pub concurrency: Option<usize>,
    /// Set when a key is stored in the keychain (the key itself is never here).
    #[serde(default)] pub has_key: bool,
}

pub struct Gateway {
    providers: RwLock<HashMap<String, (Arc<dyn Provider>, ProviderConfig)>>,
    limits: RwLock<HashMap<String, Arc<Semaphore>>>,
    /// Per-provider circuit breaker: (consecutive_failures, open_until_ms).
    breakers: RwLock<HashMap<String, (u32, i64)>>,
    store: Arc<Store>,
    tel: Telemetry,
}

fn preset(name: &str) -> Option<&'static (&'static str, &'static str, &'static str, bool, bool, &'static str)> { PRESETS.iter().find(|p| p.0 == name) }
fn month_start_ms() -> i64 { let d = crate::osar_core::now_ms(); d - (d % (30 * 86_400_000)) }
fn day_start_ms() -> i64 { let d = crate::osar_core::now_ms(); d - (d % 86_400_000) }

fn is_transient(e: &Error) -> bool {
    match e {
        Error::RateLimited(_) => true,
        Error::Provider(msg) => {
            let m = msg.to_lowercase();
            m.contains("timed out") || m.contains("http 500") || m.contains("http 502") || m.contains("http 503") || m.contains("http 504") || m.contains("http 529") || m.contains("connection")
        }
        _ => false,
    }
}

/// Context window (tokens) of a local runtime. Ollama loads models with a small default window
/// (8192 here, per `ollama ps`) and silently drops the *front* of anything longer, i.e. the system
/// prompt. Set `OLLAMA_CONTEXT_LENGTH` (the same variable the Ollama server reads) or
/// `ARH_LOCAL_CONTEXT` when you raise it.
pub fn local_context_tokens(cfg: &ProviderConfig) -> Option<usize> {
    if !matches!(cfg.preset.as_str(), "ollama" | "lmstudio" | "llamacpp" | "jan" | "localai") {
        return None;
    }
    let env = |k: &str| std::env::var(k).ok().and_then(|v| v.trim().parse::<usize>().ok());
    Some(env("ARH_LOCAL_CONTEXT").or_else(|| env("OLLAMA_CONTEXT_LENGTH")).unwrap_or(8192).max(2048))
}

fn env_usize(k: &str) -> Option<usize> {
    std::env::var(k).ok().and_then(|v| v.trim().parse::<usize>().ok())
}

/// Context window (tokens) of `model` on this provider. Order: local runtime setting, then
/// `ARH_CONTEXT`, then the model catalog, then the model family, then a safe 128K default.
pub fn model_context_tokens(cfg: &ProviderConfig, model: &str) -> usize {
    if let Some(local) = local_context_tokens(cfg) {
        return local;
    }
    if let Some(v) = env_usize("ARH_CONTEXT") {
        return v.max(4_096);
    }
    let m = if model.is_empty() { cfg.default_model.as_str() } else { model };
    if !m.is_empty() {
        if let Some(e) = lookup_model_catalog(m) {
            return e.context_k as usize * 1000;
        }
    }
    let n = format!("{} {} {}", m, cfg.cli_tool, cfg.preset).to_lowercase();
    if n.contains("gemini") || n.contains("gpt-4.1") || n.contains("deepseek-v4") {
        1_000_000
    } else if n.contains("gpt-5") || n.contains("codex") {
        400_000
    } else if n.contains("qwen3-coder") || n.contains("kimi") || n.contains("grok-4") || n.contains("codestral") {
        256_000
    } else if n.contains("claude") || n.contains("o3") || n.contains("o4") || n.contains("glm") {
        200_000
    } else {
        128_000
    }
}

/// Default reply budget (tokens) for one model turn. Big enough that writing a large file in one
/// tool call is not cut off, but within each family's documented maximum (a value above it is an
/// HTTP 400). `ARH_MAX_OUTPUT` overrides; the gateway also steps down if a provider rejects it.
pub fn max_output_tokens(cfg: &ProviderConfig, model: &str) -> u32 {
    if let Some(v) = env_usize("ARH_MAX_OUTPUT") {
        return v.clamp(256, 200_000) as u32;
    }
    if let Some(ctx) = local_context_tokens(cfg) {
        return (ctx / 2).clamp(1_024, 8_192) as u32;
    }
    let m = if model.is_empty() { cfg.default_model.as_str() } else { model }.to_lowercase();
    if m.contains("claude-3-5") || m.contains("claude-3-haiku") || m.contains("deepseek-chat") || m.contains("deepseek-v3")
        || m.contains("gemini-2.0") || m.contains("llama") || m.contains("mixtral") || m.contains("gemma")
    {
        8_192
    } else if m.contains("claude") || m.contains("gpt-5") || m.contains("gpt-4.1") || m.contains("o3") || m.contains("o4")
        || m.contains("gemini-2.5") || m.contains("gemini-3") || m.contains("deepseek-reasoner") || m.contains("deepseek-r1")
        || m.contains("deepseek-v4") || m.contains("qwen3-coder") || m.contains("codex")
    {
        32_000
    } else if m.contains("kimi") || m.contains("glm") || m.contains("grok") || m.contains("qwen") || m.contains("devstral") || m.contains("codestral") {
        16_384
    } else {
        8_192
    }
}

/// Did the provider reject the requested reply length? (Then the gateway retries smaller.)
pub fn is_output_limit_error(e: &Error) -> bool {
    let m = e.to_string().to_lowercase();
    (m.contains("max_tokens") || m.contains("max_completion_tokens") || m.contains("maxoutputtokens") || m.contains("max_output_tokens") || m.contains("num_predict"))
        && (m.contains("400") || m.contains("invalid") || m.contains("exceed") || m.contains("too large") || m.contains("maximum") || m.contains("less than"))
}

/// Character budget for messages: the model's window minus tool schemas and the reply reserve.
/// Local windows are measured at ~3 chars/token (conservative for code), cloud at ~3.5.
pub fn message_char_budget(cfg: &ProviderConfig, req: &LlmRequest) -> usize {
    let tools_chars = if req.tools.is_empty() { 0 } else { serde_json::to_string(&req.tools).map(|s| s.len()).unwrap_or(0) };
    if let Some(ctx) = local_context_tokens(cfg) {
        let reply_reserve = req.max_tokens.unwrap_or(1024).min(ctx as u32 / 4) as usize;
        return (ctx.saturating_sub(reply_reserve) * 3).saturating_sub(tools_chars).max(4_000);
    }
    let ctx = model_context_tokens(cfg, &req.model);
    let reply_reserve = req.max_tokens.map(|t| t as usize).unwrap_or(8_192).min(ctx / 4);
    (ctx.saturating_sub(reply_reserve) * 7 / 2).saturating_sub(tools_chars).max(16_000)
}

/// Compact/trim middle messages when a conversation exceeds the character budget (~4 chars/token).
/// Always preserves the system message(s) and the most recent turns.
pub fn trim_to_budget(msgs: &[Message], max_chars: usize) -> Vec<Message> {
    let total: usize = msgs.iter().map(|m| m.content.len()).sum();
    if total <= max_chars || msgs.len() <= 3 { return msgs.to_vec(); }
    let mut sys: Vec<Message> = msgs.iter().filter(|m| m.role == crate::osar_core::Role::System).cloned().collect();
    let rest: Vec<Message> = msgs.iter().filter(|m| m.role != crate::osar_core::Role::System).cloned().collect();
    let sys_len: usize = sys.iter().map(|m| m.content.len()).sum();
    let mut avail = max_chars.saturating_sub(sys_len + 200);
    let mut kept_rev: Vec<Message> = vec![];
    for m in rest.iter().rev() {
        let len = m.content.len();
        if kept_rev.is_empty() || len <= avail {
            avail = avail.saturating_sub(len);
            kept_rev.push(m.clone());
        } else {
            break;
        }
    }
    kept_rev.reverse();
    // A tool result whose assistant tool-call message was cut is invalid for every provider
    // (OpenAI/Anthropic reject it with HTTP 400). Drop orphans at the cut point.
    while kept_rev.len() > 1 && kept_rev.first().is_some_and(|m| m.role == crate::osar_core::Role::Tool) {
        kept_rev.remove(0);
    }
    let dropped = rest.len().saturating_sub(kept_rev.len());
    if dropped > 0 {
        sys.push(Message::system(format!("[Context compacted: {dropped} earlier message(s) omitted to fit model context window.]")));
    }
    sys.extend(kept_rev);
    sys
}

impl Gateway {
    pub fn new(store: Arc<Store>, tel: Telemetry) -> Self { Gateway { providers: RwLock::new(HashMap::new()), limits: RwLock::new(HashMap::new()), breakers: RwLock::new(HashMap::new()), store, tel } }

    fn breaker_open(&self, id: &str) -> bool {
        let now = crate::osar_core::now_ms();
        self.breakers.read().unwrap_or_else(|e| e.into_inner()).get(id).is_some_and(|(_, until)| *until > now)
    }
    fn record_outcome(&self, id: &str, ok: bool) {
        let mut b = self.breakers.write().unwrap_or_else(|e| e.into_inner());
        if ok {
            b.remove(id);
        } else {
            let entry = b.entry(id.to_string()).or_insert((0, 0));
            entry.0 += 1;
            if entry.0 >= 3 { entry.1 = crate::osar_core::now_ms() + 30_000; }
        }
    }

    /// Build an adapter from config (+ key from keychain/env).
    fn build(&self, c: &ProviderConfig) -> Result<Arc<dyn Provider>> {
        let p = preset(&c.preset);
        let base = if c.base_url.is_empty() { p.map(|p| p.2.to_string()).unwrap_or_default() } else { c.base_url.clone() };
        let key = secrets::resolve(&c.id);
        Ok(match c.kind.as_str() {
            "openai-compat" => {
                if base.is_empty() { return Err(Error::Invalid("base_url required".into())); }
                if p.is_some_and(|p| p.3) && key.is_none() { return Err(Error::Invalid(format!("{} needs an API key", c.id))); }
                Arc::new(OpenAiCompat { id: c.id.clone(), base_url: base.clone(), key, json_mode: c.json_mode.unwrap_or(p.map(|p| p.4).unwrap_or(false)),
                    local: base.contains("127.0.0.1") || base.contains("localhost"), ollama: c.preset == "ollama" })
            }
            "anthropic" => Arc::new(Anthropic { id: c.id.clone(), key: key.ok_or_else(|| Error::Invalid("Anthropic needs an API key".into()))?, base_url: if base.is_empty() { "https://api.anthropic.com".into() } else { base } }),
            "gemini" => Arc::new(Gemini { id: c.id.clone(), key: key.ok_or_else(|| Error::Invalid("Gemini needs an API key".into()))?, base_url: if base.is_empty() { "https://generativelanguage.googleapis.com".into() } else { base } }),
            "cli" => {
                let bin_name = match c.cli_tool.as_str() { "antigravity" => "agy", "claude-code" => "claude", "codex" => "codex", "kimi" => "kimi", "qwen-code" => "qwen", "gemini-cli" => "gemini", other => other };
                let bin = which(bin_name).ok_or_else(|| Error::Invalid(format!("{bin_name} is not installed or not on PATH")))?;
                Arc::new(Cli { id: c.id.clone(), tool: c.cli_tool.clone(), bin, allowed_tools: vec![] })
            }
            "command" => Arc::new(Command { id: c.id.clone(), cmd: c.command.clone() }),
            k => return Err(Error::Invalid(format!("unknown provider kind {k}"))),
        })
    }

    /// Register an already-built adapter (custom adapters, tests, plugins).
    pub fn register(&self, p: Arc<dyn Provider>, cfg: ProviderConfig) {
        let conc = cfg.concurrency.unwrap_or(if cfg.kind == "cli" { 1 } else { 4 });
        self.limits.write().unwrap_or_else(|e| e.into_inner()).insert(cfg.id.clone(), Arc::new(Semaphore::new(conc.max(1))));
        self.providers.write().unwrap_or_else(|e| e.into_inner()).insert(cfg.id.clone(), (p, cfg));
    }

    /// BYOK: save config, store the key in the keychain, build and register the adapter.
    pub fn add_provider(&self, mut cfg: ProviderConfig, key: Option<&str>) -> Result<()> {
        if cfg.id.trim().is_empty() { return Err(Error::Invalid("provider id required".into())); }
        if cfg.kind.is_empty() { cfg.kind = preset(&cfg.preset).map(|p| p.1.to_string()).ok_or_else(|| Error::Invalid("kind or a known preset required".into()))?; }
        if cfg.default_model.is_empty() { cfg.default_model = preset(&cfg.preset).map(|p| p.5.to_string()).unwrap_or_default(); }
        if let Some(k) = key.filter(|k| !k.trim().is_empty()) { secrets::set(&cfg.id, k.trim())?; cfg.has_key = true; }
        else { cfg.has_key = secrets::resolve(&cfg.id).is_some(); } // editing without a new key keeps the saved one
        let p = self.build(&cfg)?;
        self.store.save_provider(&cfg.id, &cfg.kind, &serde_json::to_value(&cfg)?, true)?;
        self.store.audit("user", "provider.add", &cfg.id, &json!({"kind": cfg.kind, "preset": cfg.preset}))?;
        self.register(p, cfg);
        Ok(())
    }
    pub fn remove_provider(&self, id: &str) -> Result<()> {
        self.providers.write().unwrap_or_else(|e| e.into_inner()).remove(id);
        let _ = secrets::delete(id);
        self.store.delete_provider(id)?;
        self.store.audit("user", "provider.remove", id, &json!({}))
    }

    /// Load saved providers + auto-detect what's installed (Claude Code, Codex, Kimi CLIs; Ollama).
    pub async fn load(&self) -> Vec<String> {
        let mut problems = vec![];
        for (id, _kind, data, enabled) in self.store.providers().unwrap_or_default() {
            if !enabled { continue; }
            match serde_json::from_value::<ProviderConfig>(data).map_err(Error::from).and_then(|c| self.build(&c).map(|p| (p, c))) {
                Ok((p, c)) => self.register(p, c),
                Err(e) => problems.push(format!("{id}: {e}")),
            }
        }
        for (tool, bin) in [("antigravity", "agy"), ("claude-code", "claude"), ("codex", "codex"), ("kimi", "kimi"), ("qwen-code", "qwen"), ("gemini-cli", "gemini")] {
            let id = format!("cli:{tool}");
            if !self.has(&id) && which(bin).is_some() {
                let c = ProviderConfig { id: id.clone(), kind: "cli".into(), cli_tool: tool.into(), preset: "cli".into(), default_model: if tool == "claude-code" { "sonnet".into() } else { "default".into() }, ..Default::default() };
                if let Ok(p) = self.build(&c) { self.register(p, c); }
            }
        }
        if !self.has("ollama") && reqwest::Client::new().get("http://127.0.0.1:11434/api/tags").timeout(std::time::Duration::from_secs(2)).send().await.is_ok() {
            let c = ProviderConfig { id: "ollama".into(), kind: "openai-compat".into(), preset: "ollama".into(), default_model: String::new(), ..Default::default() };
            if let Ok(p) = self.build(&c) {
                let first = p.models().await.ok().and_then(|m| m.first().map(|m| m.id.clone())).unwrap_or_default();
                self.register(p, ProviderConfig { default_model: first, ..c });
            }
        }
        // Quick auto-detect for local OpenAI-compatible servers (LM Studio, llama.cpp, vLLM, Jan)
        for (id, probe_url) in [
            ("lmstudio", "http://127.0.0.1:1234/v1/models"),
            ("llamacpp", "http://127.0.0.1:8080/v1/models"),
            ("vllm", "http://127.0.0.1:8000/v1/models"),
            ("jan", "http://127.0.0.1:1337/v1/models"),
        ] {
            if !self.has(id) && reqwest::Client::new().get(probe_url).timeout(std::time::Duration::from_millis(350)).send().await.is_ok() {
                let c = ProviderConfig { id: id.into(), kind: "openai-compat".into(), preset: id.into(), default_model: String::new(), ..Default::default() };
                if let Ok(p) = self.build(&c) {
                    let first = p.models().await.ok().and_then(|m| m.first().map(|m| m.id.clone())).unwrap_or_else(|| "local-model".into());
                    self.register(p, ProviderConfig { default_model: first, ..c });
                }
            }
        }
        // Auto-register Ollama Cloud if OLLAMA_API_KEY is present
        if !self.has("ollama-cloud") && secrets::resolve("ollama-cloud").is_some() {
            let c = ProviderConfig { id: "ollama-cloud".into(), kind: "openai-compat".into(), preset: "ollama-cloud".into(), default_model: "qwen3-coder:480b-cloud".into(), has_key: true, ..Default::default() };
            if let Ok(p) = self.build(&c) { self.register(p, c); }
        }
        problems
    }

    pub fn has(&self, id: &str) -> bool { self.providers.read().unwrap_or_else(|e| e.into_inner()).contains_key(id) }
    pub fn list(&self) -> Vec<ProviderConfig> { let mut v: Vec<_> = self.providers.read().unwrap_or_else(|e| e.into_inner()).values().map(|(_, c)| c.clone()).collect(); v.sort_by(|a, b| a.id.cmp(&b.id)); v }
    pub fn get(&self, id: &str) -> Option<(Arc<dyn Provider>, ProviderConfig)> { self.providers.read().unwrap_or_else(|e| e.into_inner()).get(id).cloned() }
    pub async fn models(&self, id: &str) -> Result<Vec<ModelInfo>> { self.get(id).ok_or_else(|| Error::NotFound(id.into()))?.0.models().await }

    /// Default provider: setting `default_provider`, else configured direct API key provider
    /// (native tool calling fast path), else `cli:claude-code`, else first available.
    pub fn default_provider(&self) -> Option<String> {
        if let Some(d) = self.store.setting("default_provider").filter(|d| self.has(d)) { return Some(d); }
        let l = self.list();
        l.iter()
            .find(|c| c.kind != "cli" && c.has_key)
            .or_else(|| l.iter().find(|c| c.id == "cli:claude-code"))
            .or_else(|| l.iter().find(|c| c.kind != "cli"))
            .or(l.first())
            .map(|c| c.id.clone())
    }

    /// "provider:model" or "provider" → (provider id, model). Provider ids can contain ':' (cli:claude-code).
    pub fn parse_target(&self, spec: &str) -> Option<(String, String)> {
        let map = self.providers.read().unwrap_or_else(|e| e.into_inner());
        let mut best: Option<&String> = None;
        for id in map.keys() { if (spec == id || spec.starts_with(&format!("{id}:"))) && best.is_none_or(|b| id.len() > b.len()) { best = Some(id); } }
        let id = best?.clone();
        let model = spec.strip_prefix(&id).map(|m| m.trim_start_matches(':').to_string()).filter(|m| !m.is_empty()).unwrap_or_else(|| map[&id].1.default_model.clone());
        Some((id, model))
    }

    fn chain(&self, agent: &Agent) -> Vec<(String, String)> {
        let mut v = vec![];
        let explicit_provider = !agent.provider.is_empty();
        let first = if explicit_provider {
            Some(agent.provider.clone())
        } else {
            self.default_provider()
        };
        if let Some(p) = first {
            if let Some((id, m)) = self.parse_target(&p) {
                v.push((id, if agent.model.is_empty() { m } else { agent.model.clone() }));
            }
        }
        for f in &agent.fallback {
            if let Some(t) = self.parse_target(f) {
                if !v.contains(&t) {
                    v.push(t);
                }
            }
        }
        // Never silently jump to an unrelated default provider when the user/agent explicitly selected a provider.
        if !explicit_provider {
            if let Some(t) = self.default_provider().and_then(|d| self.parse_target(&d)) {
                if !v.iter().any(|(p, _)| p == &t.0) {
                    v.push(t);
                }
            }
        }
        v
    }

    /// Context window (tokens) of the primary provider/model resolved for an agent.
    pub fn context_tokens(&self, agent: &Agent) -> usize {
        self.chain(agent)
            .first()
            .and_then(|(pid, model)| self.get(pid).map(|(_, cfg)| model_context_tokens(&cfg, model)))
            .unwrap_or(128_000)
    }

    /// Default reply budget (tokens) of the primary provider/model resolved for an agent.
    pub fn output_tokens(&self, agent: &Agent) -> u32 {
        self.chain(agent)
            .first()
            .and_then(|(pid, model)| self.get(pid).map(|(_, cfg)| max_output_tokens(&cfg, model)))
            .unwrap_or(8_192)
    }

    /// Capabilities of the primary provider resolved for an agent.
    pub fn agent_caps(&self, agent: &Agent) -> crate::osar_core::Caps {
        self.chain(agent).first().and_then(|(pid, _)| self.get(pid)).map(|(p, _)| p.caps()).unwrap_or_default()
    }

    fn cost_aed(&self, cfg: &ProviderConfig, model: &str, u: &crate::osar_core::Usage) -> (f64, bool) {
        if cfg.kind == "cli" || cfg.preset == "ollama" || cfg.preset == "lmstudio" { return (0.0, true); } // subscription / local
        let kind = if cfg.kind == "anthropic" || cfg.kind == "gemini" { cfg.kind.as_str() } else { cfg.preset.as_str() };
        match self.store.price(kind, model) {
            Some((i, o)) => {
                let uncached = u.input_tokens.saturating_sub(u.cached_input_tokens);
                let usd = (uncached as f64 * i
                    + u.cached_input_tokens as f64 * (i * 0.1)
                    + u.cache_write_tokens as f64 * (i * 1.25)
                    + u.output_tokens as f64 * o) / 1e6;
                (usd * AED_PER_USD, true)
            }
            None => (0.0, false),
        }
    }

    /// Estimate cost in USD for a `(provider, model, usage)` triple using the local price table.
    pub fn estimate_cost_usd(&self, provider: &str, model: &str, u: &crate::osar_core::Usage) -> Option<f64> {
        if let Some(eq) = u.cost_usd { return Some(eq); }
        let (_, cfg) = self.get(provider)?;
        let (aed, priced) = self.cost_aed(&cfg, model, u);
        if priced { Some(aed / AED_PER_USD) } else { None }
    }

    fn check_budgets(&self, agent: &Agent, cfg: &ProviderConfig) -> Result<()> {
        if agent.limits.max_calls_per_day > 0 && self.store.calls_since(&agent.id, day_start_ms()) >= agent.limits.max_calls_per_day {
            return Err(Error::BudgetExceeded(format!("{} reached {} model calls today", agent.name, agent.limits.max_calls_per_day)));
        }
        if let Some(b) = agent.limits.daily_budget_aed { if self.store.spend_aed("agent_id", &agent.id, day_start_ms()) >= b { return Err(Error::BudgetExceeded(format!("{} reached its daily budget of AED {b:.2}", agent.name))); } }
        if let Some(b) = cfg.monthly_budget_aed { if self.store.spend_aed("provider", &cfg.id, month_start_ms()) >= b { return Err(Error::BudgetExceeded(format!("{} reached its monthly budget of AED {b:.2}", cfg.id))); } }
        Ok(())
    }

    /// One call on one provider with telemetry + usage. No fallback, no JSON handling.
    pub async fn call(&self, provider: &str, req: &LlmRequest, cx: &Ctx, record_content: bool) -> Result<LlmResponse> {
        self.call_inner(provider, req, cx, record_content, None).await
    }
    /// Streaming variant of [`call`]: text chunks reach `on_chunk` as they arrive.
    pub async fn call_stream(&self, provider: &str, req: &LlmRequest, cx: &Ctx, record_content: bool, on_chunk: &(dyn Fn(String) + Send + Sync)) -> Result<LlmResponse> {
        self.call_inner(provider, req, cx, record_content, Some(on_chunk)).await
    }
    async fn call_inner(&self, provider: &str, req: &LlmRequest, cx: &Ctx, record_content: bool, on_chunk: Option<&(dyn Fn(String) + Send + Sync)>) -> Result<LlmResponse> {
        let (p, cfg) = self.get(provider).ok_or_else(|| Error::NotFound(format!("provider {provider}")))?;
        if self.breaker_open(provider) {
            return Err(Error::Provider(format!("provider {provider} temporarily paused by circuit breaker")));
        }
        let mut req_owned = req.clone();
        if req_owned.max_tokens.is_none() {
            req_owned.max_tokens = Some(max_output_tokens(&cfg, &req_owned.model));
        }
        let max_chars = message_char_budget(&cfg, &req_owned);
        req_owned.messages = trim_to_budget(&req.messages, max_chars);
        let sem = self.limits.read().unwrap_or_else(|e| e.into_inner()).get(provider).cloned().unwrap_or_else(|| Arc::new(Semaphore::new(2)));
        let mut sp = self.tel.start(format!("chat {}", req_owned.model), "llm", cx);
        sp.attr("gen_ai.operation.name", "chat").attr("gen_ai.provider.name", cfg.preset.clone()).attr("osar.provider.id", provider.to_string())
            .attr("gen_ai.request.model", req_owned.model.clone()).attr("osar.provider.kind", cfg.kind.clone());
        if record_content { sp.attr("gen_ai.input.messages", serde_json::to_string(&req_owned.messages).unwrap_or_default().chars().take(20_000).collect::<String>()); }
        let t0 = std::time::Instant::now();
        let _permit = sem.acquire_owned().await.map_err(|_| Error::Internal("semaphore closed".into()))?;
        let mut r = Err(Error::Provider("no attempt".into()));
        let delays = [400u64, 1200, 2800];
        for attempt in 0..=delays.len() {
            let emitted = std::sync::atomic::AtomicBool::new(false);
            let res = match on_chunk {
                Some(f) => {
                    let wrap = |chunk: String| { emitted.store(true, std::sync::atomic::Ordering::SeqCst); f(chunk); };
                    p.complete_stream(&req_owned, cx, &wrap).await
                }
                None => p.complete(&req_owned, cx).await,
            };
            match res {
                Ok(ok) => { r = Ok(ok); break; }
                // Reply budget above this model's maximum: step down (32k → 16k → 8k → 4k) and retry.
                Err(e) if attempt < delays.len() && is_output_limit_error(&e) && req_owned.max_tokens.is_some_and(|t| t > 4_096)
                    && !emitted.load(std::sync::atomic::Ordering::SeqCst) => {
                    req_owned.max_tokens = req_owned.max_tokens.map(|t| (t / 2).max(4_096));
                    r = Err(e);
                }
                Err(e) if attempt < delays.len() && is_transient(&e) && !emitted.load(std::sync::atomic::Ordering::SeqCst) => {
                    let wait_ms = parse_retry_after_ms(&e).unwrap_or(delays[attempt]);
                    tokio::time::sleep(std::time::Duration::from_millis(wait_ms)).await;
                    r = Err(e);
                }
                Err(e) => { r = Err(e); break; }
            }
        }
        self.record_outcome(provider, r.is_ok());
        let ms = t0.elapsed().as_millis() as u64;
        let mut row = UsageRow { gateway: "llm".into(), user_id: cx.principal.user_id.clone(), agent_id: cx.principal.agent_id.clone(), job_id: cx.principal.job_id.clone(),
            project_id: cx.principal.project_id.clone(), provider: provider.into(), model: req_owned.model.clone(), ms, ok: r.is_ok(), ..Default::default() };
        match &r {
            Ok(resp) => {
                let (aed, priced) = self.cost_aed(&cfg, &resp.model, &resp.usage);
                row.in_tok = resp.usage.input_tokens; row.out_tok = resp.usage.output_tokens; row.cost_aed = aed;
                sp.attr("gen_ai.response.model", resp.model.clone()).attr("gen_ai.usage.input_tokens", resp.usage.input_tokens).attr("gen_ai.usage.output_tokens", resp.usage.output_tokens)
                    .attr("gen_ai.usage.cached_input_tokens", resp.usage.cached_input_tokens).attr("gen_ai.usage.cache_write_tokens", resp.usage.cache_write_tokens).attr("gen_ai.usage.reasoning_tokens", resp.usage.reasoning_tokens)
                    .attr("osar.cost.aed", aed).attr("osar.cost.priced", priced);
                if let Some(eq) = resp.usage.cost_usd { sp.attr("osar.cost.equivalent_aed", eq * AED_PER_USD); }
                if record_content { sp.attr("gen_ai.output.messages", resp.text.chars().take(20_000).collect::<String>()); }
            }
            Err(e) => { sp.error(&e.to_string()).attr("error.type", e.code()); }
        }
        let _ = self.store.record_usage(&row);
        r
    }

    /// The agent-facing call: provider chain with fallback, budgets, structured output + one repair retry.
    pub async fn chat(&self, agent: &Agent, mut req: LlmRequest, cx: &Ctx) -> Result<LlmResponse> {
        let chain = self.chain(agent);
        if chain.is_empty() { return Err(Error::Invalid("no AI provider configured — add one (BYOK) or install Claude Code".into())); }
        if let Some(schema) = &req.json_schema {
            let rule = format!("\n\nReply with ONE JSON object only (no prose, no code fences) that matches this JSON Schema:\n{schema}");
            // keep a single system message at the start — some chat templates (Qwen, Llama via Ollama) reject any other layout
            match req.messages.first_mut() { Some(m) if m.role == crate::osar_core::Role::System => m.content.push_str(&rule), _ => req.messages.insert(0, Message::system(rule.trim_start().to_string())) }
        }
        let mut last_err = Error::Provider("no provider answered".into());
        for (i, (pid, model)) in chain.iter().enumerate() {
            let Some((_, cfg)) = self.get(pid) else { continue };
            if let Err(e) = self.check_budgets(agent, &cfg) { last_err = e; continue; }
            let mut r = req.clone(); r.model = model.clone();
            let mut cx2 = cx.clone(); cx2.principal.agent_id = Some(agent.id.clone());
            match self.call(pid, &r, &cx2, agent.record_content).await {
                Ok(mut resp) => {
                    if let Some(schema) = &req.json_schema {
                        let parsed = json::extract(&resp.text);
                        let problems = parsed.as_ref().map(|v| json::validate(v, schema)).unwrap_or_else(|| vec!["no JSON object found".into()]);
                        if problems.is_empty() { resp.json = parsed; }
                        else {
                            // one repair attempt on the same provider
                            let mut fix = r.clone();
                            fix.messages.push(Message::assistant(resp.text.chars().take(8000).collect::<String>()));
                            fix.messages.push(Message::user(format!("That reply was not valid: {}. Send the corrected JSON object only.", problems.join("; "))));
                            match self.call(pid, &fix, &cx2, agent.record_content).await {
                                Ok(r2) => match json::extract(&r2.text) { Some(v) if json::validate(&v, schema).is_empty() => { resp = r2; resp.json = Some(v); }
                                    _ => { last_err = Error::Provider(format!("{pid} did not return valid JSON")); continue; } },
                                Err(e) => { last_err = e; continue; }
                            }
                        }
                    }
                    if i > 0 { let _ = self.store.audit(&cx.principal.actor(), "llm.fallback", pid, &json!({"from": chain[0].0})); }
                    return Ok(resp);
                }
                Err(e) => last_err = e,
            }
        }
        Err(last_err)
    }

    /// Streaming agent chat: provider chain + budgets, chunks delivered live. No JSON mode.
    /// Fallback only happens before the first chunk (after that, switching would duplicate text).
    pub async fn chat_stream(&self, agent: &Agent, mut req: LlmRequest, cx: &Ctx, on_chunk: &(dyn Fn(String) + Send + Sync)) -> Result<LlmResponse> {
        let chain = self.chain(agent);
        if chain.is_empty() { return Err(Error::Invalid("no AI provider configured — add one (BYOK) or install Claude Code".into())); }
        req.json_schema = None;
        let emitted = std::sync::atomic::AtomicBool::new(false);
        let wrap = |t: String| { emitted.store(true, std::sync::atomic::Ordering::SeqCst); on_chunk(t); };
        let mut last_err = Error::Provider("no provider answered".into());
        for (i, (pid, model)) in chain.iter().enumerate() {
            let Some((_, cfg)) = self.get(pid) else { continue };
            if let Err(e) = self.check_budgets(agent, &cfg) { last_err = e; continue; }
            let mut r = req.clone(); r.model = model.clone();
            let mut cx2 = cx.clone(); cx2.principal.agent_id = Some(agent.id.clone());
            match self.call_stream(pid, &r, &cx2, agent.record_content, &wrap).await {
                Ok(resp) => {
                    if i > 0 { let _ = self.store.audit(&cx.principal.actor(), "llm.fallback", pid, &json!({"from": chain[0].0})); }
                    return Ok(resp);
                }
                Err(e) => {
                    if emitted.load(std::sync::atomic::Ordering::SeqCst) { return Err(e); }
                    last_err = e;
                }
            }
        }
        Err(last_err)
    }

    /// Test a provider with a tiny prompt: returns (reply, seconds).
    pub async fn test(&self, id: &str, cx: &Ctx) -> Result<(String, f64)> {
        let (_, cfg) = self.get(id).ok_or_else(|| Error::NotFound(id.into()))?;
        let t = std::time::Instant::now();
        let r = self.call(id, &LlmRequest { model: cfg.default_model.clone(), messages: vec![Message::user("Reply with exactly: OK")], max_tokens: Some(16), timeout_secs: Some(120), ..Default::default() }, cx, false).await?;
        Ok((r.text.trim().chars().take(200).collect(), t.elapsed().as_secs_f64()))
    }
}

/// Extract an optional `[retry_after_secs=N]` hint from a `RateLimited` error (clamped to 1..=30s).
pub fn parse_retry_after_ms(e: &Error) -> Option<u64> {
    let Error::RateLimited(msg) = e else { return None };
    let rest = msg.split("[retry_after_secs=").nth(1)?;
    let num = rest.split(']').next()?.trim().parse::<u64>().ok()?;
    Some(num.clamp(1, 30) * 1000)
}

/// Presets for UIs ("Add provider" list).
pub fn presets_json() -> Value {
    json!(PRESETS.iter().map(|p| json!({"preset": p.0, "kind": p.1, "base_url": p.2, "needs_key": p.3, "default_model": p.5})).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn chain_fallback_json_repair_usage() {
        let store = Arc::new(Store::memory().unwrap());
        let g = Gateway::new(store.clone(), Telemetry::disabled());
        struct Down;
        #[async_trait::async_trait] impl Provider for Down { fn id(&self) -> &str { "down" } fn kind(&self) -> &str { "test" }
            async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![]) } async fn complete(&self, _: &LlmRequest, _: &Ctx) -> Result<LlmResponse> { Err(Error::Provider("boom".into())) } }
        g.register(Arc::new(Down), ProviderConfig { id: "down".into(), kind: "test".into(), ..Default::default() });
        g.register(Arc::new(Scripted::new("s", vec!["not json".into(), "{\"answer\": \"hi\"}".into()], |_| "{}".into())),
            ProviderConfig { id: "s".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() });
        let agent = Agent { id: "a".into(), name: "A".into(), provider: "down".into(), fallback: vec!["s".into()], limits: crate::osar_core::Limits { max_calls_per_day: 50, ..Default::default() }, ..Default::default() };
        let r = g.chat(&agent, LlmRequest { messages: vec![Message::user("hi")], json_schema: Some(json!({"type":"object","required":["answer"]})), ..Default::default() }, &Ctx::default()).await.unwrap();
        assert_eq!(r.json.unwrap()["answer"], "hi");
        let u = store.usage_by("provider", 0, i64::MAX).unwrap();
        assert_eq!(u.iter().map(|x| x["calls"].as_i64().unwrap()).sum::<i64>(), 3, "{u:?}"); // down + bad + repaired
        assert_eq!(g.parse_target("s:other"), Some(("s".into(), "other".into())));
    }

    #[tokio::test]
    async fn stream_delivers_chunks_and_falls_back_before_first_chunk() {
        let store = Arc::new(Store::memory().unwrap());
        let g = Gateway::new(store.clone(), Telemetry::disabled());
        struct Down;
        #[async_trait::async_trait] impl Provider for Down { fn id(&self) -> &str { "down" } fn kind(&self) -> &str { "test" }
            async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![]) } async fn complete(&self, _: &LlmRequest, _: &Ctx) -> Result<LlmResponse> { Err(Error::Provider("boom".into())) } }
        g.register(Arc::new(Down), ProviderConfig { id: "down".into(), kind: "test".into(), ..Default::default() });
        g.register(Arc::new(Scripted::new("s", vec![], |_| "hello world".into())),
            ProviderConfig { id: "s".into(), kind: "scripted".into(), default_model: "script".into(), ..Default::default() });
        let agent = Agent { id: "a".into(), name: "A".into(), provider: "down".into(), fallback: vec!["s".into()], ..Default::default() };
        let chunks = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let c2 = chunks.clone();
        let r = g.chat_stream(&agent, LlmRequest { messages: vec![Message::user("hi")], ..Default::default() }, &Ctx::default(), &move |t| c2.lock().unwrap().push(t)).await.unwrap();
        assert_eq!(r.text, "hello world");
        assert_eq!(chunks.lock().unwrap().join(""), "hello world", "chunks must reconstruct the full text");
        let u = store.usage_by("provider", 0, i64::MAX).unwrap();
        assert_eq!(u.iter().map(|x| x["calls"].as_i64().unwrap()).sum::<i64>(), 2, "down + streamed: {u:?}");
    }

    #[test]
    fn context_budgeter_trims_middle_turns() {
        let msgs = vec![
            Message::system("sys"),
            Message::user("a".repeat(500)),
            Message::assistant("b".repeat(500)),
            Message::user("c".repeat(100)),
            Message::assistant("d".repeat(100)),
        ];
        let trimmed = trim_to_budget(&msgs, 600);
        assert_eq!(trimmed[0].content, "sys");
        assert!(trimmed.iter().any(|m| m.content.contains("Context compacted")));
        assert_eq!(trimmed.last().unwrap().content, "d".repeat(100));
    }

    #[test]
    fn trim_never_leaves_a_tool_result_without_its_call() {
        let call = crate::osar_core::ToolCall { id: "c1".into(), name: "shell.exec".into(), args: json!({}) };
        let msgs = vec![
            Message::system("sys"),
            Message::user("x".repeat(4000)),
            Message::assistant_tools("", vec![call]),
            Message::tool_result("c1", "y".repeat(3000)),
            Message::user("short follow-up"),
            Message::assistant("ok"),
        ];
        // Budget fits the tool result but not the assistant call before it.
        let out = trim_to_budget(&msgs, 3_600);
        let first_non_sys = out.iter().find(|m| m.role != crate::osar_core::Role::System).unwrap();
        assert_ne!(first_non_sys.role, crate::osar_core::Role::Tool, "orphaned tool result: {out:?}");
        assert!(out.iter().any(|m| m.content == "short follow-up"));
    }

    #[test]
    fn ollama_native_messages_send_object_arguments_and_tool_names() {
        let call = crate::osar_core::ToolCall { id: "c1".into(), name: "files.write".into(), args: json!({"path": "hello.txt", "content": "a } brace"}) };
        let req = LlmRequest {
            messages: vec![Message::user("make a file"), Message::assistant_tools("", vec![call]), Message::tool_result("c1", "{\"ok\":true}")],
            ..Default::default()
        };
        let msgs = adapters::ollama_messages(&req);
        let args = &msgs[1]["tool_calls"][0]["function"]["arguments"];
        assert!(args.is_object(), "Ollama native needs an object, got {args}");
        assert_eq!(args["content"], "a } brace");
        assert_eq!(msgs[2]["role"], "tool");
        assert!(msgs[2]["tool_name"].as_str().is_some_and(|n| !n.is_empty()), "{:?}", msgs[2]);
    }

    #[test]
    fn local_budget_follows_the_real_context_window() {
        let cfg = |preset: &str| ProviderConfig { id: preset.into(), preset: preset.into(), ..Default::default() };
        let req = LlmRequest { max_tokens: Some(1024), ..Default::default() };
        if std::env::var("ARH_LOCAL_CONTEXT").is_err() && std::env::var("OLLAMA_CONTEXT_LENGTH").is_err() {
            // 8192-token window, 1024 reserved for the reply, ~3 chars/token.
            assert_eq!(message_char_budget(&cfg("ollama"), &req), (8192 - 1024) * 3);
        }
        if std::env::var("ARH_CONTEXT").is_err() {
            // Cloud: the model's own window (catalog / family), ~3.5 chars/token, minus the reply.
            assert_eq!(message_char_budget(&cfg("openai"), &req), (128_000 - 1024) * 7 / 2, "unknown model -> 128K");
            let gpt5 = LlmRequest { model: "gpt-5".into(), ..req.clone() };
            assert_eq!(message_char_budget(&cfg("openai"), &gpt5), (400_000 - 1024) * 7 / 2);
            let claude = LlmRequest { model: "claude-sonnet-4-5".into(), ..req.clone() };
            assert_eq!(model_context_tokens(&cfg("anthropic"), &claude.model), 200_000);
        }
        // Tool schemas share the window, so they shrink the message budget.
        let with_tools = LlmRequest { tools: vec![crate::osar_core::ToolSpec { name: "t".into(), description: "d".repeat(3000), params: json!({}), risk: crate::osar_core::Risk::Read, source: "x".into(), path_args: vec![] }], ..req.clone() };
        assert!(message_char_budget(&cfg("ollama"), &with_tools) < message_char_budget(&cfg("ollama"), &req));
    }

    #[test]
    fn output_budget_is_per_model_and_limit_errors_are_recognised() {
        if std::env::var("ARH_MAX_OUTPUT").is_ok() {
            return;
        }
        let cfg = |preset: &str| ProviderConfig { id: preset.into(), preset: preset.into(), ..Default::default() };
        assert_eq!(max_output_tokens(&cfg("anthropic"), "claude-sonnet-4-5"), 32_000);
        assert_eq!(max_output_tokens(&cfg("anthropic"), "claude-3-5-haiku-latest"), 8_192);
        assert_eq!(max_output_tokens(&cfg("openai"), "gpt-5"), 32_000);
        assert_eq!(max_output_tokens(&cfg("deepseek"), "deepseek-chat"), 8_192);
        assert_eq!(max_output_tokens(&cfg("groq"), "llama-3.3-70b-versatile"), 8_192);
        assert_eq!(max_output_tokens(&cfg("custom"), "some-new-model"), 8_192, "unknown -> safe default");
        if std::env::var("ARH_LOCAL_CONTEXT").is_err() && std::env::var("OLLAMA_CONTEXT_LENGTH").is_err() {
            assert_eq!(max_output_tokens(&cfg("ollama"), "qwen3:8b"), 4_096, "local: half the 8K window");
        }
        assert!(is_output_limit_error(&Error::Provider("HTTP 400: max_tokens: 32000 > 8192, which is the maximum allowed".into())));
        assert!(is_output_limit_error(&Error::Provider("invalid_request_error: max_completion_tokens is too large".into())));
        assert!(!is_output_limit_error(&Error::Provider("HTTP 500 internal".into())));
    }

    #[test]
    fn retry_after_and_gemini_schema_sanitization() {
        assert_eq!(parse_retry_after_ms(&Error::RateLimited("[retry_after_secs=7] slow down".into())), Some(7000));
        assert_eq!(parse_retry_after_ms(&Error::RateLimited("[retry_after_secs=999] slow down".into())), Some(30_000));
        assert_eq!(parse_retry_after_ms(&Error::Provider("boom".into())), None);

        let raw = json!({
            "$schema": "http://json-schema.org/draft-07/schema#",
            "title": "Args",
            "type": "object",
            "additionalProperties": false,
            "properties": {
                "path": {"type": "string", "default": ".", "examples": ["/tmp"]},
                "nested": {"type": "object"}
            }
        });
        let clean = adapters::sanitize_gemini_schema(&adapters::ensure_object_schema(&raw));
        assert!(clean.get("$schema").is_none());
        assert!(clean.get("additionalProperties").is_none());
        assert!(clean.get("title").is_none());
        assert!(clean["properties"]["path"].get("default").is_none());
        assert!(clean["properties"]["nested"]["properties"].is_object());
    }

    #[test]
    fn provider_presets_and_model_catalog_cover_cloud_and_local_ecosystem() {
        assert!(PRESETS.len() >= 25, "expected 25+ presets, got {}", PRESETS.len());
        assert!(MODEL_CATALOG.len() >= 75, "expected 75+ models, got {}", MODEL_CATALOG.len());
        for required in ["anthropic", "openai", "gemini", "deepseek", "ollama", "ollama-cloud", "lmstudio", "llamacpp", "vllm", "jan", "localai"] {
            assert!(PRESETS.iter().any(|p| p.0 == required), "missing preset {required}");
        }
        assert!(lookup_model_catalog("qwen3-coder:480b-cloud").is_some());
        assert!(!catalog_for_preset("ollama").is_empty());

        // Recursive object schema guarantees `"properties": {}` for Ollama GBNF grammar
        let fixed = adapters::ensure_object_schema(&json!({
            "type": "object",
            "properties": {
                "inner": {"type": "object"}
            }
        }));
        assert!(fixed["properties"]["inner"]["properties"].is_object());
    }

    #[tokio::test]
    async fn explicit_provider_never_silently_falls_back_to_unrelated_default() {
        let store = Arc::new(Store::memory().unwrap());
        let g = Gateway::new(store, Telemetry::disabled());
        struct BrokenOllama;
        #[async_trait::async_trait]
        impl Provider for BrokenOllama {
            fn id(&self) -> &str { "ollama" }
            fn kind(&self) -> &str { "openai-compat" }
            async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![]) }
            async fn complete(&self, _: &LlmRequest, _: &Ctx) -> Result<LlmResponse> {
                Err(Error::Provider("ollama specific error".into()))
            }
        }
        g.register(Arc::new(BrokenOllama), ProviderConfig { id: "ollama".into(), kind: "openai-compat".into(), ..Default::default() });
        g.register(
            Arc::new(Scripted::new("cli:claude-code", vec![], |_| "should never run".into())),
            ProviderConfig { id: "cli:claude-code".into(), kind: "cli".into(), default_model: "sonnet".into(), ..Default::default() },
        );

        let agent = Agent { id: "arh".into(), name: "ARH".into(), provider: "ollama".into(), model: "qwen".into(), ..Default::default() };
        let err = g.chat(&agent, LlmRequest { messages: vec![Message::user("hi")], ..Default::default() }, &Ctx::default()).await.unwrap_err();
        assert!(err.to_string().contains("ollama specific error"), "got wrong provider error: {err}");
    }
}
