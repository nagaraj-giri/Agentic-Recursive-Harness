//! Built-in provider adapters. Each one is small on purpose: the gateway handles retries, structured
//! output, budgets and telemetry, so an adapter only translates one request into one API call.
use async_trait::async_trait;
use osar_core::{Caps, ContentPart, Ctx, Error, LlmRequest, LlmResponse, Message, ModelInfo, Provider, Result, Role, ToolCall, ToolSpec, Usage};
use serde_json::{json, Value};
use std::time::Duration;

fn http() -> reqwest::Client { reqwest::Client::builder().connect_timeout(Duration::from_secs(10)).build().unwrap_or_default() }
fn secs(r: &LlmRequest) -> Duration { Duration::from_secs(r.timeout_secs.unwrap_or(180)) }
async fn check(resp: reqwest::Response) -> Result<Value> {
    let st = resp.status();
    let body = resp.text().await.map_err(|e| Error::Provider(e.to_string()))?;
    if st.as_u16() == 429 { return Err(Error::RateLimited(body.chars().take(300).collect())); }
    if !st.is_success() { return Err(Error::Provider(format!("HTTP {}: {}", st.as_u16(), body.chars().take(400).collect::<String>()))); }
    serde_json::from_str(&body).map_err(|e| Error::Provider(format!("bad JSON from provider: {e}")))
}
fn net(e: reqwest::Error) -> Error { Error::Provider(if e.is_timeout() { "timed out".into() } else { e.to_string() }) }

/// Parse an SSE response body, invoking `on_data` for every `data:` payload (chunked, no full buffering).
async fn sse(mut resp: reqwest::Response, mut on_data: impl FnMut(&str)) -> Result<()> {
    let st = resp.status();
    if st.as_u16() == 429 { return Err(Error::RateLimited(resp.text().await.unwrap_or_default().chars().take(300).collect())); }
    if !st.is_success() { return Err(Error::Provider(format!("HTTP {}: {}", st.as_u16(), resp.text().await.unwrap_or_default().chars().take(400).collect::<String>()))); }
    let mut buf = String::new();
    while let Some(chunk) = resp.chunk().await.map_err(net)? {
        buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(pos) = buf.find('\n') {
            let line = buf[..pos].trim().to_string();
            buf.drain(..=pos);
            if let Some(data) = line.strip_prefix("data:") { on_data(data.trim()); }
        }
    }
    Ok(())
}
fn est_usage(prompt_chars: usize, text: &str) -> Usage { Usage { input_tokens: (prompt_chars / 4) as u64, output_tokens: (text.len() / 4) as u64, ..Default::default() } }

/// Deterministic tool name encoder for providers that restrict tool names to `[a-zA-Z0-9_-]` (e.g. Anthropic/OpenAI).
/// Maps `mcp:github/list_issues` -> `mcp__github__list_issues` and decodes back cleanly via a lookup map.
fn safe_tool_name(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}
fn tool_name_map(tools: &[ToolSpec]) -> std::collections::HashMap<String, String> {
    tools.iter().map(|t| (safe_tool_name(&t.name), t.name.clone())).collect()
}
fn openai_messages(r: &LlmRequest) -> Vec<Value> {
    let sys: Vec<&str> = r.messages.iter().filter(|m| m.role == Role::System).map(|m| m.content.as_str()).collect();
    let mut msgs: Vec<Value> = if sys.is_empty() { vec![] } else { vec![json!({"role": "system", "content": sys.join("\n\n")})] };
    for m in r.messages.iter().filter(|m| m.role != Role::System) {
        match m.role {
            Role::Tool => msgs.push(json!({"role": "tool", "tool_call_id": m.tool_call_id.clone().unwrap_or_default(), "content": m.content})),
            Role::Assistant if !m.tool_calls.is_empty() => {
                let tcs: Vec<Value> = m.tool_calls.iter().map(|tc| json!({"id": tc.id, "type": "function", "function": {"name": safe_tool_name(&tc.name), "arguments": tc.args.to_string()}})).collect();
                msgs.push(json!({"role": "assistant", "content": if m.content.is_empty() { Value::Null } else { json!(m.content) }, "tool_calls": tcs}));
            }
            _ if !m.parts.is_empty() => {
                let mut arr: Vec<Value> = vec![];
                if !m.content.is_empty() { arr.push(json!({"type": "text", "text": m.content})); }
                for part in &m.parts {
                    match part {
                        ContentPart::Text { text } => arr.push(json!({"type": "text", "text": text})),
                        ContentPart::ImageUrl { url } => arr.push(json!({"type": "image_url", "image_url": {"url": url}})),
                        ContentPart::ImageBase64 { media_type, data } => arr.push(json!({"type": "image_url", "image_url": {"url": format!("data:{media_type};base64,{data}")}})),
                        ContentPart::DocumentPdf { media_type, data, filename } => arr.push(json!({"type": "file", "file": {"filename": filename.as_deref().unwrap_or("document.pdf"), "file_data": format!("data:{media_type};base64,{data}")}})),
                    }
                }
                msgs.push(json!({"role": m.role, "content": arr}));
            }
            _ => msgs.push(json!({"role": m.role, "content": m.content})),
        }
    }
    msgs
}
fn openai_tools(tools: &[ToolSpec]) -> Vec<Value> {
    let mut sorted: Vec<&ToolSpec> = tools.iter().collect();
    sorted.sort_by(|a, b| a.name.cmp(&b.name));
    sorted.into_iter().map(|t| json!({"type": "function", "function": {"name": safe_tool_name(&t.name), "description": t.description, "parameters": if t.params.is_object() { t.params.clone() } else { json!({"type": "object", "properties": {}}) }}})).collect()
}
fn parse_openai_tool_calls(arr: Option<&Vec<Value>>, map: &std::collections::HashMap<String, String>) -> Vec<ToolCall> {
    arr.cloned().unwrap_or_default().into_iter().filter_map(|tc| {
        let raw_name = tc["function"]["name"].as_str()?.to_string();
        let name = map.get(&raw_name).cloned().unwrap_or(raw_name);
        let args = match &tc["function"]["arguments"] {
            Value::String(s) => serde_json::from_str(s).unwrap_or_else(|_| json!({})),
            Value::Object(o) => Value::Object(o.clone()),
            _ => json!({}),
        };
        Some(ToolCall { id: tc["id"].as_str().map(String::from).unwrap_or_else(|| osar_core::new_id("tc")), name, args })
    }).collect()
}

// ------------------------------------------------------------------ OpenAI-compatible
/// Works with OpenAI, Groq, DeepSeek, Mistral, xAI, OpenRouter, Together, Fireworks, Ollama, LM Studio, vLLM…
pub struct OpenAiCompat { pub id: String, pub base_url: String, pub key: Option<String>, pub json_mode: bool, pub local: bool, pub ollama: bool }
#[async_trait]
impl Provider for OpenAiCompat {
    fn id(&self) -> &str { &self.id }
    fn kind(&self) -> &str { "openai-compat" }
    fn caps(&self) -> Caps { Caps { json_mode: self.json_mode, local: self.local, native_tools: true, ..Default::default() } }
    async fn models(&self) -> Result<Vec<ModelInfo>> {
        let mut rq = http().get(format!("{}/models", self.base_url.trim_end_matches('/'))).timeout(Duration::from_secs(20));
        if let Some(k) = &self.key { rq = rq.bearer_auth(k); }
        let resp = rq.send().await.map_err(net)?;
        // Z.ai has no /models endpoint: fall back to its published GLM chat models.
        let zai = self.base_url.contains("z.ai") || self.base_url.contains("bigmodel.cn");
        if zai && !resp.status().is_success() {
            return Ok(["glm-5.2", "glm-5.1", "glm-4.6", "glm-4.5", "glm-4.5-air"].iter().map(|m| ModelInfo { id: m.to_string(), name: m.to_string() }).collect());
        }
        let v = check(resp).await?;
        // OpenAI lists every model it serves; keep the ones that chat.
        let openai = self.base_url.contains("api.openai.com");
        const NOT_CHAT: &[&str] = &["embedding", "tts", "whisper", "dall-e", "moderation", "image", "audio", "transcribe", "realtime", "davinci", "babbage", "sora", "computer-use"];
        let mut out: Vec<ModelInfo> = v["data"].as_array().cloned().unwrap_or_default().iter()
            .filter_map(|m| m["id"].as_str().map(|id| (id.to_string(), m["name"].as_str().unwrap_or(id).to_string())))
            .filter(|(id, _)| !openai || !NOT_CHAT.iter().any(|x| id.contains(x)))
            .map(|(id, name)| ModelInfo { id, name })
            .collect();
        out.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(out)
    }
    async fn complete(&self, r: &LlmRequest, _cx: &Ctx) -> Result<LlmResponse> {
        let msgs = openai_messages(r);
        let tmap = tool_name_map(&r.tools);
        if self.ollama {
            let root = self.base_url.trim_end_matches('/').trim_end_matches("/v1");
            let mut body = json!({"model": r.model, "messages": msgs, "stream": false});
            if !r.tools.is_empty() { body["tools"] = json!(openai_tools(&r.tools)); }
            if let Some(t) = r.max_tokens { body["options"] = json!({"num_predict": t}); }
            if let Some(t) = r.temperature { body["options"]["temperature"] = json!(t); }
            let v = check(http().post(format!("{root}/api/chat")).json(&body).timeout(secs(r)).send().await.map_err(net)?).await?;
            let content = v["message"]["content"].as_str().unwrap_or("");
            let thinking = v["message"]["thinking"].as_str().unwrap_or("").trim();
            let text = if !thinking.is_empty() && !content.contains("<work>") && !content.contains("<think>") {
                format!("<work>\n{thinking}\n</work>\n{content}")
            } else {
                content.to_string()
            };
            let tool_calls = parse_openai_tool_calls(v["message"]["tool_calls"].as_array(), &tmap);
            return Ok(LlmResponse { text, model: v["model"].as_str().unwrap_or(&r.model).into(), json: None, tool_calls,
                usage: Usage { input_tokens: v["prompt_eval_count"].as_u64().unwrap_or(0), output_tokens: v["eval_count"].as_u64().unwrap_or(0), ..Default::default() } });
        }
        let mut body = json!({"model": r.model, "messages": msgs});
        if !r.tools.is_empty() { body["tools"] = json!(openai_tools(&r.tools)); }
        if let Some(t) = r.max_tokens { body["max_tokens"] = json!(t); }
        if let Some(t) = r.temperature { body["temperature"] = json!(t); }
        if r.json_schema.is_some() && self.json_mode && r.tools.is_empty() { body["response_format"] = json!({"type": "json_object"}); }
        let mut rq = http().post(format!("{}/chat/completions", self.base_url.trim_end_matches('/'))).json(&body).timeout(secs(r));
        if let Some(k) = &self.key { rq = rq.bearer_auth(k); }
        let v = check(rq.send().await.map_err(net)?).await?;
        let msg = &v["choices"][0]["message"];
        let content = msg["content"].as_str().unwrap_or("");
        let thinking = msg["reasoning_content"].as_str().or_else(|| msg["reasoning"].as_str()).unwrap_or("").trim();
        let text = if !thinking.is_empty() && !content.contains("<work>") && !content.contains("<think>") {
            format!("<work>\n{thinking}\n</work>\n{content}")
        } else {
            content.to_string()
        };
        let tool_calls = parse_openai_tool_calls(msg["tool_calls"].as_array(), &tmap);
        let cached = v["usage"]["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0);
        let reasoning = v["usage"]["completion_tokens_details"]["reasoning_tokens"].as_u64().unwrap_or(0);
        Ok(LlmResponse { text, model: v["model"].as_str().unwrap_or(&r.model).into(), json: None, tool_calls,
            usage: Usage { input_tokens: v["usage"]["prompt_tokens"].as_u64().unwrap_or(0), output_tokens: v["usage"]["completion_tokens"].as_u64().unwrap_or(0), cached_input_tokens: cached, reasoning_tokens: reasoning, cost_usd: None } })
    }
    async fn complete_stream(&self, r: &LlmRequest, _cx: &Ctx, on_chunk: &(dyn Fn(String) + Send + Sync)) -> Result<LlmResponse> {
        let sys: Vec<&str> = r.messages.iter().filter(|m| m.role == Role::System).map(|m| m.content.as_str()).collect();
        let mut msgs: Vec<Value> = if sys.is_empty() { vec![] } else { vec![json!({"role": "system", "content": sys.join("\n\n")})] };
        msgs.extend(r.messages.iter().filter(|m| m.role != Role::System).map(|m| json!({"role": m.role, "content": m.content})));
        if self.ollama {
            let root = self.base_url.trim_end_matches('/').trim_end_matches("/v1");
            let mut body = json!({"model": r.model, "messages": msgs, "stream": true});
            if let Some(t) = r.max_tokens { body["options"] = json!({"num_predict": t}); }
            if let Some(t) = r.temperature { body["options"]["temperature"] = json!(t); }
            let mut resp = http().post(format!("{root}/api/chat")).json(&body).timeout(secs(r)).send().await.map_err(net)?;
            let st = resp.status();
            if !st.is_success() { return Err(Error::Provider(format!("HTTP {}: {}", st.as_u16(), resp.text().await.unwrap_or_default().chars().take(400).collect::<String>()))); }
            let mut text = String::new();
            let mut model = r.model.clone();
            let mut usage = Usage::default();
            let mut buf = String::new();
            let mut in_think = false;
            while let Some(chunk) = resp.chunk().await.map_err(net)? {
                buf.push_str(&String::from_utf8_lossy(&chunk));
                while let Some(pos) = buf.find('\n') {
                    let line = buf[..pos].trim().to_string();
                    buf.drain(..=pos);
                    if line.is_empty() { continue; }
                    let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
                    if let Some(m) = v["model"].as_str() { model = m.into(); }
                    if let Some(th) = v["message"]["thinking"].as_str() {
                        if !th.is_empty() {
                            if !in_think { in_think = true; text.push_str("<work>"); on_chunk("<work>".into()); }
                            text.push_str(th); on_chunk(th.to_string());
                        }
                    }
                    if let Some(c) = v["message"]["content"].as_str() {
                        if !c.is_empty() {
                            if in_think { in_think = false; text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
                            text.push_str(c); on_chunk(c.to_string());
                        }
                    }
                    if v["done"].as_bool() == Some(true) {
                        if in_think { in_think = false; text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
                        usage.input_tokens = v["prompt_eval_count"].as_u64().unwrap_or(0);
                        usage.output_tokens = v["eval_count"].as_u64().unwrap_or(0);
                    }
                }
            }
            if in_think { text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
            return Ok(LlmResponse { text, model, json: None, usage, ..Default::default() });
        }
        let mut body = json!({"model": r.model, "messages": msgs, "stream": true, "stream_options": {"include_usage": true}});
        if let Some(t) = r.max_tokens { body["max_tokens"] = json!(t); }
        if let Some(t) = r.temperature { body["temperature"] = json!(t); }
        let mut rq = http().post(format!("{}/chat/completions", self.base_url.trim_end_matches('/'))).json(&body).timeout(secs(r));
        if let Some(k) = &self.key { rq = rq.bearer_auth(k); }
        let resp = rq.send().await.map_err(net)?;
        let mut text = String::new();
        let mut model = r.model.clone();
        let mut usage = Usage::default();
        let mut in_think = false;
        sse(resp, |data| {
            if data == "[DONE]" { return; }
            let Ok(v) = serde_json::from_str::<Value>(data) else { return };
            if let Some(m) = v["model"].as_str() { model = m.into(); }
            let delta = &v["choices"][0]["delta"];
            if let Some(th) = delta["reasoning_content"].as_str().or_else(|| delta["reasoning"].as_str()) {
                if !th.is_empty() {
                    if !in_think { in_think = true; text.push_str("<work>"); on_chunk("<work>".into()); }
                    text.push_str(th); on_chunk(th.to_string());
                }
            }
            if let Some(d) = delta["content"].as_str() {
                if !d.is_empty() {
                    if in_think { in_think = false; text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
                    text.push_str(d); on_chunk(d.to_string());
                }
            }
            if !v["usage"].is_null() {
                usage.input_tokens = v["usage"]["prompt_tokens"].as_u64().unwrap_or(usage.input_tokens);
                usage.output_tokens = v["usage"]["completion_tokens"].as_u64().unwrap_or(usage.output_tokens);
            }
        }).await?;
        if in_think { text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
        if usage.input_tokens == 0 && usage.output_tokens == 0 { usage = est_usage(r.messages.iter().map(|m| m.content.len()).sum(), &text); }
        Ok(LlmResponse { text, model, json: None, usage, ..Default::default() })
    }
}

// ------------------------------------------------------------------ Anthropic
pub struct Anthropic { pub id: String, pub key: String, pub base_url: String }
#[async_trait]
impl Provider for Anthropic {
    fn id(&self) -> &str { &self.id }
    fn kind(&self) -> &str { "anthropic" }
    fn caps(&self) -> Caps { Caps { native_tools: true, ..Default::default() } }
    async fn models(&self) -> Result<Vec<ModelInfo>> {
        let v = check(http().get(format!("{}/v1/models?limit=1000", self.base_url)).header("x-api-key", &self.key).header("anthropic-version", "2023-06-01").timeout(Duration::from_secs(15)).send().await.map_err(net)?).await?;
        Ok(v["data"].as_array().cloned().unwrap_or_default().iter().map(|m| ModelInfo { id: m["id"].as_str().unwrap_or("").into(), name: m["display_name"].as_str().unwrap_or("").into() }).collect())
    }
    async fn complete(&self, r: &LlmRequest, _cx: &Ctx) -> Result<LlmResponse> {
        let system: String = r.messages.iter().filter(|m| m.role == Role::System).map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n\n");
        let tmap = tool_name_map(&r.tools);
        let msgs: Vec<Value> = r.messages.iter().filter(|m| m.role != Role::System).map(|m| match m.role {
            Role::Tool => json!({"role": "user", "content": [{"type": "tool_result", "tool_use_id": m.tool_call_id.clone().unwrap_or_default(), "content": m.content}]}),
            Role::Assistant if !m.tool_calls.is_empty() => {
                let mut blocks: Vec<Value> = vec![];
                if !m.content.is_empty() { blocks.push(json!({"type": "text", "text": m.content})); }
                for tc in &m.tool_calls { blocks.push(json!({"type": "tool_use", "id": tc.id, "name": safe_tool_name(&tc.name), "input": tc.args})); }
                json!({"role": "assistant", "content": blocks})
            }
            _ if !m.parts.is_empty() => {
                let mut blocks: Vec<Value> = vec![];
                if !m.content.is_empty() { blocks.push(json!({"type": "text", "text": m.content})); }
                for part in &m.parts {
                    match part {
                        ContentPart::Text { text } => blocks.push(json!({"type": "text", "text": text})),
                        ContentPart::ImageUrl { url } => blocks.push(json!({"type": "image", "source": {"type": "url", "url": url}})),
                        ContentPart::ImageBase64 { media_type, data } => blocks.push(json!({"type": "image", "source": {"type": "base64", "media_type": media_type, "data": data}})),
                        ContentPart::DocumentPdf { media_type, data, .. } => blocks.push(json!({"type": "document", "source": {"type": "base64", "media_type": media_type, "data": data}})),
                    }
                }
                json!({"role": m.role, "content": blocks})
            }
            _ => json!({"role": m.role, "content": m.content}),
        }).collect();
        let mut body = json!({"model": r.model, "max_tokens": r.max_tokens.unwrap_or(4096), "messages": msgs});
        if !system.is_empty() {
            if r.cache_system { body["system"] = json!([{"type": "text", "text": system, "cache_control": {"type": "ephemeral"}}]); }
            else { body["system"] = json!(system); }
        }
        if !r.tools.is_empty() {
            let mut sorted: Vec<&ToolSpec> = r.tools.iter().collect();
            sorted.sort_by(|a, b| a.name.cmp(&b.name));
            let last_i = sorted.len() - 1;
            body["tools"] = json!(sorted.into_iter().enumerate().map(|(i, t)| {
                let mut o = json!({"name": safe_tool_name(&t.name), "description": t.description, "input_schema": if t.params.is_object() { t.params.clone() } else { json!({"type": "object", "properties": {}}) }});
                if r.cache_system && i == last_i { o["cache_control"] = json!({"type": "ephemeral"}); }
                o
            }).collect::<Vec<_>>());
        }
        if let Some(t) = r.temperature { body["temperature"] = json!(t); }
        let v = check(http().post(format!("{}/v1/messages", self.base_url)).header("x-api-key", &self.key).header("anthropic-version", "2023-06-01").json(&body).timeout(secs(r)).send().await.map_err(net)?).await?;
        let mut text = String::new();
        let mut tool_calls = vec![];
        if let Some(arr) = v["content"].as_array() {
            for b in arr {
                match b["type"].as_str().unwrap_or("") {
                    "thinking" => if let Some(s) = b["thinking"].as_str() {
                        if !s.trim().is_empty() { text.push_str("<work>\n"); text.push_str(s); text.push_str("\n</work>\n"); }
                    }
                    "text" => if let Some(s) = b["text"].as_str() { text.push_str(s); }
                    "tool_use" => if let Some(raw) = b["name"].as_str() {
                        tool_calls.push(ToolCall { id: b["id"].as_str().map(String::from).unwrap_or_else(|| osar_core::new_id("tc")), name: tmap.get(raw).cloned().unwrap_or_else(|| raw.into()), args: b["input"].clone() });
                    }
                    _ => {}
                }
            }
        }
        Ok(LlmResponse { text, model: v["model"].as_str().unwrap_or(&r.model).into(), json: None, tool_calls,
            usage: Usage { input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0), output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0),
                cached_input_tokens: v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0), ..Default::default() } })
    }
    async fn complete_stream(&self, r: &LlmRequest, _cx: &Ctx, on_chunk: &(dyn Fn(String) + Send + Sync)) -> Result<LlmResponse> {
        let system: String = r.messages.iter().filter(|m| m.role == Role::System).map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n\n");
        let msgs: Vec<Value> = r.messages.iter().filter(|m| m.role != Role::System).map(|m| json!({"role": m.role, "content": m.content})).collect();
        let mut body = json!({"model": r.model, "max_tokens": r.max_tokens.unwrap_or(4096), "messages": msgs, "stream": true});
        if !system.is_empty() { body["system"] = json!(system); }
        if let Some(t) = r.temperature { body["temperature"] = json!(t); }
        let resp = http().post(format!("{}/v1/messages", self.base_url)).header("x-api-key", &self.key).header("anthropic-version", "2023-06-01").json(&body).timeout(secs(r)).send().await.map_err(net)?;
        let mut text = String::new();
        let mut model = r.model.clone();
        let mut usage = Usage::default();
        let mut in_think = false;
        sse(resp, |data| {
            let Ok(v) = serde_json::from_str::<Value>(data) else { return };
            match v["type"].as_str().unwrap_or("") {
                "message_start" => {
                    if let Some(m) = v["message"]["model"].as_str() { model = m.into(); }
                    usage.input_tokens = v["message"]["usage"]["input_tokens"].as_u64().unwrap_or(0);
                }
                "content_block_delta" => {
                    if let Some(th) = v["delta"]["thinking"].as_str() {
                        if !th.is_empty() {
                            if !in_think { in_think = true; text.push_str("<work>"); on_chunk("<work>".into()); }
                            text.push_str(th); on_chunk(th.to_string());
                        }
                    }
                    if let Some(t) = v["delta"]["text"].as_str() {
                        if !t.is_empty() {
                            if in_think { in_think = false; text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
                            text.push_str(t); on_chunk(t.to_string());
                        }
                    }
                }
                "message_delta" => { usage.output_tokens = v["usage"]["output_tokens"].as_u64().unwrap_or(usage.output_tokens); }
                "error" => { /* surfaced via empty text + HTTP status; keep accumulated chunks */ }
                _ => {}
            }
        }).await?;
        if in_think { text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
        if usage.output_tokens == 0 { usage.output_tokens = (text.len() / 4) as u64; }
        Ok(LlmResponse { text, model, json: None, usage, ..Default::default() })
    }
}

// ------------------------------------------------------------------ Gemini
pub struct Gemini { pub id: String, pub key: String, pub base_url: String }
#[async_trait]
impl Provider for Gemini {
    fn id(&self) -> &str { &self.id }
    fn kind(&self) -> &str { "gemini" }
    fn caps(&self) -> Caps { Caps { json_mode: true, native_tools: true, ..Default::default() } }
    async fn models(&self) -> Result<Vec<ModelInfo>> {
        let v = check(http().get(format!("{}/v1beta/models", self.base_url)).header("x-goog-api-key", &self.key).timeout(Duration::from_secs(15)).send().await.map_err(net)?).await?;
        Ok(v["models"].as_array().cloned().unwrap_or_default().iter()
            .filter(|m| m["supportedGenerationMethods"].as_array().is_none_or(|a| a.iter().any(|x| x == "generateContent")))
            .map(|m| ModelInfo { id: m["name"].as_str().unwrap_or("").trim_start_matches("models/").into(), name: m["displayName"].as_str().unwrap_or("").into() }).collect())
    }
    async fn complete(&self, r: &LlmRequest, _cx: &Ctx) -> Result<LlmResponse> {
        let system: String = r.messages.iter().filter(|m| m.role == Role::System).map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n\n");
        let tmap = tool_name_map(&r.tools);
        let contents: Vec<Value> = r.messages.iter().filter(|m| m.role != Role::System).map(|m| match m.role {
            Role::Tool => json!({"role": "user", "parts": [{"functionResponse": {"name": m.tool_call_id.clone().unwrap_or_else(|| "tool".into()), "response": {"content": m.content}}}]}),
            Role::Assistant if !m.tool_calls.is_empty() => {
                let mut parts: Vec<Value> = vec![];
                if !m.content.is_empty() { parts.push(json!({"text": m.content})); }
                for tc in &m.tool_calls { parts.push(json!({"functionCall": {"name": safe_tool_name(&tc.name), "args": tc.args}})); }
                json!({"role": "model", "parts": parts})
            }
            _ if !m.parts.is_empty() => {
                let mut parts: Vec<Value> = vec![];
                if !m.content.is_empty() { parts.push(json!({"text": m.content})); }
                for part in &m.parts {
                    match part {
                        ContentPart::Text { text } => parts.push(json!({"text": text})),
                        ContentPart::ImageUrl { url } => parts.push(json!({"fileData": {"fileUri": url, "mimeType": "image/png"}})),
                        ContentPart::ImageBase64 { media_type, data } => parts.push(json!({"inlineData": {"mimeType": media_type, "data": data}})),
                        ContentPart::DocumentPdf { media_type, data, .. } => parts.push(json!({"inlineData": {"mimeType": media_type, "data": data}})),
                    }
                }
                json!({"role": if m.role == Role::Assistant { "model" } else { "user" }, "parts": parts})
            }
            _ => json!({"role": if m.role == Role::Assistant { "model" } else { "user" }, "parts": [{"text": m.content}]}),
        }).collect();
        let mut body = json!({"contents": contents, "generationConfig": {}});
        if !system.is_empty() { body["systemInstruction"] = json!({"parts": [{"text": system}]}); }
        if !r.tools.is_empty() {
            let mut sorted: Vec<&ToolSpec> = r.tools.iter().collect();
            sorted.sort_by(|a, b| a.name.cmp(&b.name));
            body["tools"] = json!([{"functionDeclarations": sorted.into_iter().map(|t| json!({"name": safe_tool_name(&t.name), "description": t.description, "parameters": if t.params.is_object() { t.params.clone() } else { json!({"type": "OBJECT", "properties": {}}) }})).collect::<Vec<_>>()}]);
        }
        if r.json_schema.is_some() && r.tools.is_empty() { body["generationConfig"]["responseMimeType"] = json!("application/json"); }
        if let Some(t) = r.max_tokens { body["generationConfig"]["maxOutputTokens"] = json!(t); }
        let v = check(http().post(format!("{}/v1beta/models/{}:generateContent", self.base_url, r.model)).header("x-goog-api-key", &self.key).json(&body).timeout(secs(r)).send().await.map_err(net)?).await?;
        let mut text = String::new();
        let mut tool_calls = vec![];
        if let Some(parts) = v["candidates"][0]["content"]["parts"].as_array() {
            for p in parts {
                if let Some(s) = p["text"].as_str() {
                    if p["thought"].as_bool() == Some(true) {
                        text.push_str("<work>\n"); text.push_str(s); text.push_str("\n</work>\n");
                    } else {
                        text.push_str(s);
                    }
                }
                if let Some(fc) = p.get("functionCall") {
                    if let Some(raw) = fc["name"].as_str() {
                        tool_calls.push(ToolCall { id: osar_core::new_id("tc"), name: tmap.get(raw).cloned().unwrap_or_else(|| raw.into()), args: fc["args"].clone() });
                    }
                }
            }
        }
        Ok(LlmResponse { text, model: r.model.clone(), json: None, tool_calls,
            usage: Usage { input_tokens: v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(0), output_tokens: v["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(0),
                cached_input_tokens: v["usageMetadata"]["cachedContentTokenCount"].as_u64().unwrap_or(0), reasoning_tokens: v["usageMetadata"]["thoughtsTokenCount"].as_u64().unwrap_or(0), cost_usd: None } })
    }
    async fn complete_stream(&self, r: &LlmRequest, _cx: &Ctx, on_chunk: &(dyn Fn(String) + Send + Sync)) -> Result<LlmResponse> {
        let system: String = r.messages.iter().filter(|m| m.role == Role::System).map(|m| m.content.as_str()).collect::<Vec<_>>().join("\n\n");
        let contents: Vec<Value> = r.messages.iter().filter(|m| m.role != Role::System)
            .map(|m| json!({"role": if m.role == Role::Assistant { "model" } else { "user" }, "parts": [{"text": m.content}]})).collect();
        let mut body = json!({"contents": contents, "generationConfig": {}});
        if !system.is_empty() { body["systemInstruction"] = json!({"parts": [{"text": system}]}); }
        if let Some(t) = r.max_tokens { body["generationConfig"]["maxOutputTokens"] = json!(t); }
        let resp = http().post(format!("{}/v1beta/models/{}:streamGenerateContent?alt=sse", self.base_url, r.model))
            .header("x-goog-api-key", &self.key).json(&body).timeout(secs(r)).send().await.map_err(net)?;
        let mut text = String::new();
        let mut usage = Usage::default();
        let mut in_think = false;
        sse(resp, |data| {
            let Ok(v) = serde_json::from_str::<Value>(data) else { return };
            if let Some(parts) = v["candidates"][0]["content"]["parts"].as_array() {
                for p in parts {
                    if let Some(s) = p["text"].as_str() {
                        if s.is_empty() { continue; }
                        if p["thought"].as_bool() == Some(true) {
                            if !in_think { in_think = true; text.push_str("<work>"); on_chunk("<work>".into()); }
                            text.push_str(s); on_chunk(s.to_string());
                        } else {
                            if in_think { in_think = false; text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
                            text.push_str(s); on_chunk(s.to_string());
                        }
                    }
                }
            }
            if !v["usageMetadata"].is_null() {
                usage.input_tokens = v["usageMetadata"]["promptTokenCount"].as_u64().unwrap_or(usage.input_tokens);
                usage.output_tokens = v["usageMetadata"]["candidatesTokenCount"].as_u64().unwrap_or(usage.output_tokens);
                usage.cached_input_tokens = v["usageMetadata"]["cachedContentTokenCount"].as_u64().unwrap_or(usage.cached_input_tokens);
            }
        }).await?;
        if in_think { text.push_str("</work>\n"); on_chunk("</work>\n".into()); }
        Ok(LlmResponse { text, model: r.model.clone(), json: None, usage, ..Default::default() })
    }
}

// ------------------------------------------------------------------ CLI agents (subscription)
/// Find an executable on PATH (+ common user install folders).
pub fn which(bin: &str) -> Option<std::path::PathBuf> {
    let exts: &[&str] = if cfg!(windows) { &[".exe", ".cmd", ".bat", ""] } else { &[""] };
    let mut dirs: Vec<std::path::PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(h) = dirs::home_dir() {
        dirs.push(h.join(".local").join("bin"));
        dirs.push(h.join("AppData").join("Local").join("agy").join("bin"));
        dirs.push(h.join("AppData").join("Roaming").join("npm"));
    }
    for d in dirs { for e in exts { let p = d.join(format!("{bin}{e}")); if p.is_file() { return Some(p); } } }
    None
}

/// Flatten chat messages into one prompt for tools that read a single prompt.
pub fn flatten(msgs: &[Message]) -> String {
    msgs.iter().map(|m| match m.role { Role::System => format!("<instructions>\n{}\n</instructions>", m.content), Role::User => m.content.clone(), Role::Assistant => format!("(your earlier reply)\n{}", m.content), Role::Tool => format!("(tool result)\n{}", m.content) }).collect::<Vec<_>>().join("\n\n")
}

pub async fn run_process(bin: &std::path::Path, args: &[String], stdin: &str, cwd: Option<&std::path::Path>, timeout: Duration) -> Result<String> {
    use tokio::io::AsyncWriteExt;
    let mut cmd = tokio::process::Command::new(bin);
    cmd.args(args).env("NO_COLOR", "1").env("PYTHONUTF8", "1").env("GEMINI_CLI_TRUST_WORKSPACE", "true").stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).kill_on_drop(true);
    if let Some(d) = cwd { cmd.current_dir(d); }
    #[cfg(windows)] { cmd.creation_flags(0x08000000); }
    let mut child = cmd.spawn().map_err(|e| Error::Provider(format!("could not start {}: {e}", bin.display())))?;
    if let Some(mut s) = child.stdin.take() { let _ = s.write_all(stdin.as_bytes()).await; drop(s); }
    let out = tokio::time::timeout(timeout, child.wait_with_output()).await.map_err(|_| Error::Provider(format!("timed out after {}s", timeout.as_secs())))?.map_err(|e| Error::Provider(e.to_string()))?;
    let so = String::from_utf8_lossy(&out.stdout).to_string();
    if !out.status.success() && so.trim().is_empty() {
        let se = String::from_utf8_lossy(&out.stderr).to_string();
        let lim = se.to_lowercase();
        if lim.contains("rate") && lim.contains("limit") || lim.contains("usage limit") { return Err(Error::RateLimited(se.chars().take(300).collect())); }
        return Err(Error::Provider(se.chars().take(400).collect()));
    }
    Ok(so)
}

/// Claude Code, Codex and Kimi CLIs — use the user's existing subscription. They can build files in `cx.workdir`.
pub struct Cli { pub id: String, pub tool: String, pub bin: std::path::PathBuf, pub allowed_tools: Vec<String> }
#[async_trait]
impl Provider for Cli {
    fn id(&self) -> &str { &self.id }
    fn kind(&self) -> &str { "cli" }
    fn caps(&self) -> Caps { Caps { builds_files: true, subscription: true, ..Default::default() } }
    async fn models(&self) -> Result<Vec<ModelInfo>> {
        Ok(match self.tool.as_str() {
            "antigravity" => agy_models(&self.bin).await,
            "claude-code" => ["sonnet", "opus", "haiku"].iter().map(|m| ModelInfo { id: m.to_string(), name: m.to_string() }).collect(),
            "qwen-code" => qwen_models(),
            "gemini-cli" => ["default", "gemini-2.5-pro", "gemini-2.5-flash"].iter().map(|m| ModelInfo { id: m.to_string(), name: m.to_string() }).collect(),
            _ => vec![ModelInfo { id: "default".into(), name: "default".into() }],
        })
    }
    async fn complete(&self, r: &LlmRequest, cx: &Ctx) -> Result<LlmResponse> {
        let prompt = flatten(&r.messages);
        let wd = cx.workdir.clone();
        let mut a: Vec<String> = vec![];
        match self.tool.as_str() {
            "antigravity" => {
                // Official Google Antigravity CLI (`agy`): uses the user's own Antigravity OAuth sign-in.
                a.extend(["--output-format".into(), "json".into(), "--disable-slash-commands".into()]);
                if !r.model.is_empty() && r.model != "default" { a.extend(["--model".into(), r.model.clone()]); }
                let safe_prompt: String = if prompt.len() > 24_000 { prompt.chars().take(24_000).collect() } else { prompt.clone() };
                a.extend(["-p".into(), safe_prompt]);
                let home = dirs::home_dir().unwrap_or_else(|| std::env::temp_dir().join("osar-agy"));
                let _ = std::fs::create_dir_all(&home);
                let out = run_process(&self.bin, &a, "", Some(wd.as_deref().unwrap_or(&home)), secs(r)).await?;
                let start = out.find('{').unwrap_or(0);
                let v: Value = serde_json::from_str(out[start..].trim()).unwrap_or_else(|_| json!({"response": out}));
                if v["status"].as_str().is_some_and(|s| s.eq_ignore_ascii_case("error")) {
                    let msg = v["error"].as_str().unwrap_or("Antigravity CLI error (run `agy` once to sign in)");
                    return Err(Error::Provider(msg.chars().take(400).collect()));
                }
                let text = v["response"].as_str().unwrap_or("").trim().to_string();
                let u = &v["usage"];
                let usage = Usage {
                    input_tokens: u["input_tokens"].as_u64().unwrap_or(0),
                    output_tokens: u["output_tokens"].as_u64().unwrap_or(0),
                    cached_input_tokens: u["cache_read_tokens"].as_u64().unwrap_or(0),
                    reasoning_tokens: u["thinking_tokens"].as_u64().unwrap_or(0),
                    cost_usd: None,
                };
                Ok(LlmResponse { text, model: if r.model.is_empty() || r.model == "default" { "antigravity".into() } else { r.model.clone() }, json: None, usage, ..Default::default() })
            }
            "claude-code" => {
                a.extend(["-p".into(), "--output-format".into(), "json".into()]);
                if !r.model.is_empty() && r.model != "default" { a.extend(["--model".into(), r.model.clone()]); }
                // Build steps may edit files only inside the job folder; everything else is read-only.
                let tools = if self.allowed_tools.is_empty() { if wd.is_some() { vec!["Read".to_string(), "Write".into(), "Edit".into(), "Glob".into(), "Grep".into()] } else { vec![] } } else { self.allowed_tools.clone() };
                if !tools.is_empty() { a.push("--allowedTools".into()); a.push(tools.join(",")); a.extend(["--permission-mode".into(), "acceptEdits".into()]); }
                let out = run_process(&self.bin, &a, &prompt, wd.as_deref(), secs(r)).await?;
                let v: Value = serde_json::from_str(out.trim()).unwrap_or_else(|_| json!({"result": out}));
                if v["is_error"] == true { return Err(Error::Provider(v["result"].as_str().unwrap_or("claude error").chars().take(400).collect())); }
                Ok(LlmResponse { text: v["result"].as_str().unwrap_or("").into(), model: if r.model.is_empty() { "claude-code".into() } else { r.model.clone() }, json: None,
                    usage: Usage { input_tokens: v["usage"]["input_tokens"].as_u64().unwrap_or(0) + v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0),
                        output_tokens: v["usage"]["output_tokens"].as_u64().unwrap_or(0), cost_usd: v["total_cost_usd"].as_f64(), cached_input_tokens: v["usage"]["cache_read_input_tokens"].as_u64().unwrap_or(0), ..Default::default() }, ..Default::default() })
            }
            "qwen-code" => {
                // Qwen Code on the user's Qwen plan: prompt on stdin, JSON event list out, last "result" event is the answer.
                // With a job folder it may edit files there (auto-edit); without one it only analyses (plan mode) in a scratch folder.
                a.extend(["--output-format".into(), "json".into(), "--approval-mode".into(), if wd.is_some() { "auto-edit".into() } else { "plan".into() }]);
                if !r.model.is_empty() && r.model != "default" { a.extend(["-m".into(), r.model.clone()]); }
                let scratch = std::env::temp_dir().join("osar-qwen"); let _ = std::fs::create_dir_all(&scratch);
                let out = run_process(&self.bin, &a, &prompt, Some(wd.as_deref().unwrap_or(&scratch)), secs(r)).await?;
                let events: Vec<Value> = serde_json::from_str(out.trim()).unwrap_or_default();
                let res = events.iter().rev().find(|e| e["type"] == "result").cloned()
                    .ok_or_else(|| Error::Provider(format!("Qwen Code gave no result (signed in? run `qwen` once): {}", out.chars().take(300).collect::<String>())))?;
                if res["is_error"] == true { return Err(Error::Provider(format!("Qwen Code: {}", res["result"].as_str().or(res["error"].as_str()).unwrap_or("error").chars().take(400).collect::<String>()))); }
                let model = events.iter().find(|e| e["type"] == "system").and_then(|e| e["model"].as_str()).unwrap_or("qwen-code").to_string();
                Ok(LlmResponse { text: res["result"].as_str().unwrap_or("").into(), model, json: None,
                    usage: Usage { input_tokens: res["usage"]["input_tokens"].as_u64().unwrap_or(0), output_tokens: res["usage"]["output_tokens"].as_u64().unwrap_or(0), ..Default::default() }, ..Default::default() })
            }
            "gemini-cli" => {
                // Gemini CLI on the user's Google sign-in: prompt on stdin, JSON out ({response, stats}).
                a.extend(["--output-format".into(), "json".into()]);
                if !r.model.is_empty() && r.model != "default" { a.extend(["-m".into(), r.model.clone()]); }
                let scratch = std::env::temp_dir().join("osar-gemini"); let _ = std::fs::create_dir_all(&scratch);
                let out = run_process(&self.bin, &a, &prompt, Some(wd.as_deref().unwrap_or(&scratch)), secs(r)).await?;
                let start = out.find('{').unwrap_or(0);
                let v: Value = serde_json::from_str(out[start..].trim()).unwrap_or_else(|_| json!({"response": out}));
                if let Some(e) = v["error"]["message"].as_str() { return Err(Error::Provider(format!("Gemini CLI: {}", e.chars().take(400).collect::<String>()))); }
                let text = v["response"].as_str().unwrap_or("").to_string();
                let mut usage = est(&prompt, &text);
                if let Some(models) = v["stats"]["models"].as_object() {
                    let (mut i, mut o) = (0u64, 0u64);
                    for (_, m) in models { i += m["tokens"]["prompt"].as_u64().unwrap_or(0); o += m["tokens"]["candidates"].as_u64().unwrap_or(0); }
                    if i + o > 0 { usage = Usage { input_tokens: i, output_tokens: o, ..Default::default() }; }
                }
                Ok(LlmResponse { text, model: if r.model.is_empty() || r.model == "default" { "gemini-cli".into() } else { r.model.clone() }, json: None, usage, ..Default::default() })
            }
            "codex" => {
                let f = std::env::temp_dir().join(format!("osar-codex-{}.txt", osar_core::new_id("x")));
                a.extend(["exec".into(), "--skip-git-repo-check".into(), "--color".into(), "never".into(), "--sandbox".into(),
                    if wd.is_some() { "workspace-write".into() } else { "read-only".into() }, "--output-last-message".into(), f.to_string_lossy().into()]);
                if !r.model.is_empty() && r.model != "default" { a.extend(["-m".into(), r.model.clone()]); }
                a.push("-".into());
                let so = run_process(&self.bin, &a, &prompt, wd.as_deref(), secs(r)).await?;
                let last = std::fs::read_to_string(&f).unwrap_or(so); let _ = std::fs::remove_file(&f);
                Ok(LlmResponse { usage: est(&prompt, &last), text: last, model: "codex".into(), json: None, ..Default::default() })
            }
            _ => {
                a.push("--print".into());
                if !r.model.is_empty() && r.model != "default" { a.extend(["--model".into(), r.model.clone()]); }
                let so = run_process(&self.bin, &a, &prompt, wd.as_deref(), secs(r)).await?;
                Ok(LlmResponse { usage: est(&prompt, &so), text: so, model: self.tool.clone(), json: None, ..Default::default() })
            }
        }
    }
}

/// Estimated usage (~4 characters per token) for tools that don't report it.
fn est(prompt: &str, out: &str) -> Usage { Usage { input_tokens: prompt.len() as u64 / 4, output_tokens: out.len() as u64 / 4, ..Default::default() } }

// ------------------------------------------------------------------ any command (stdin → stdout)
pub struct Command { pub id: String, pub cmd: Vec<String> }
#[async_trait]
impl Provider for Command {
    fn id(&self) -> &str { &self.id }
    fn kind(&self) -> &str { "command" }
    async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![ModelInfo { id: "default".into(), name: "default".into() }]) }
    async fn complete(&self, r: &LlmRequest, cx: &Ctx) -> Result<LlmResponse> {
        let (bin, args) = self.cmd.split_first().ok_or_else(|| Error::Invalid("empty command".into()))?;
        let path = which(bin).unwrap_or_else(|| std::path::PathBuf::from(bin));
        let prompt = flatten(&r.messages);
        let so = run_process(&path, args, &prompt, cx.workdir.as_deref(), secs(r)).await?;
        // commands don't report usage: estimate (~4 chars per token) so dashboards aren't blank
        let usage = Usage { input_tokens: prompt.len() as u64 / 4, output_tokens: so.len() as u64 / 4, ..Default::default() };
        Ok(LlmResponse { text: so, model: "command".into(), json: None, usage, ..Default::default() })
    }
}

// ------------------------------------------------------------------ scripted (tests, demos, dry runs)
/// Returns queued answers in order; when the queue is empty, calls the fallback closure.
pub struct Scripted { pub id: String, pub queue: std::sync::Mutex<std::collections::VecDeque<String>>, pub fallback: Box<dyn Fn(&LlmRequest) -> String + Send + Sync> }
impl Scripted {
    pub fn new(id: &str, answers: Vec<String>, fallback: impl Fn(&LlmRequest) -> String + Send + Sync + 'static) -> Self {
        Self { id: id.into(), queue: std::sync::Mutex::new(answers.into()), fallback: Box::new(fallback) }
    }
}
#[async_trait]
impl Provider for Scripted {
    fn id(&self) -> &str { &self.id }
    fn kind(&self) -> &str { "scripted" }
    fn caps(&self) -> Caps { Caps { local: true, ..Default::default() } }
    async fn models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![ModelInfo { id: "script".into(), name: "script".into() }]) }
    async fn complete(&self, r: &LlmRequest, _cx: &Ctx) -> Result<LlmResponse> {
        let next = self.queue.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
        let text = next.unwrap_or_else(|| (self.fallback)(r));
        let n = r.messages.iter().map(|m| m.content.len() as u64 / 4).sum();
        Ok(LlmResponse { usage: Usage { input_tokens: n, output_tokens: text.len() as u64 / 4, ..Default::default() }, text, model: "script".into(), json: None, ..Default::default() })
    }
}

/// Models available to the signed-in Google Antigravity CLI (`agy models`).
async fn agy_models(bin: &std::path::Path) -> Vec<ModelInfo> {
    let mut out = vec![ModelInfo { id: "default".into(), name: "Antigravity (Default)".into() }];
    if let Ok(raw) = run_process(bin, &["models".into()], "", None, Duration::from_secs(12)).await {
        for line in raw.lines() {
            if let Some((id, name)) = line.split_once('\t') {
                let id = id.trim();
                let name = name.trim();
                if !id.is_empty() && !id.contains(' ') && !out.iter().any(|m| m.id == id) {
                    out.push(ModelInfo { id: id.into(), name: if name.is_empty() { id.into() } else { name.into() } });
                }
            }
        }
    }
    out
}

/// Models the Qwen Code CLI knows about (its own registry), else its default.
fn qwen_models() -> Vec<ModelInfo> {
    let reg = dirs::home_dir().map(|h| h.join(".qwen").join("model-registry.json")).and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str::<Value>(&s).ok());
    let mut v: Vec<ModelInfo> = vec![];
    let mut walk = |x: &Value| { if let Some(id) = x["id"].as_str().or(x["name"].as_str()).or(x["model"].as_str()) { if !v.iter().any(|m| m.id == id) { v.push(ModelInfo { id: id.into(), name: x["label"].as_str().or(x["displayName"].as_str()).unwrap_or(id).into() }); } } };
    match &reg { Some(Value::Array(a)) => a.iter().for_each(&mut walk), Some(Value::Object(o)) => { for (_, x) in o { if let Value::Array(a) = x { a.iter().for_each(&mut walk) } else { walk(x) } } } _ => {} }
    if v.is_empty() { v.push(ModelInfo { id: "default".into(), name: "Qwen Code default".into() }); }
    v
}
