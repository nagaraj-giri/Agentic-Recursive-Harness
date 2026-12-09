//! # osar-telemetry
//! Spans for the three gateways, named and attributed per the OpenTelemetry GenAI semantic conventions:
//! `invoke_agent {agent}`, `chat {model}`, `execute_tool {tool}` with `gen_ai.*` attributes, plus OSAR
//! attributes (`osar.user.id`, `osar.job.id`, `osar.project.id`, `osar.surface`, `osar.cost.aed`).
//! Spans go to a local [`SpanSink`] (SQLite by default) and, optionally, to any OTLP/HTTP collector
//! (Jaeger, Grafana Tempo, Langfuse, Phoenix…). Nothing leaves the machine unless an endpoint is set.
use crate::osar_core::{Ctx, Principal};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SpanData {
    pub trace_id: String,
    pub span_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    /// "agent" | "job" | "llm" | "tool" | "mcp" | "plugin"
    pub kind: String,
    pub start_ns: i64,
    pub end_ns: i64,
    /// "ok" | "error"
    pub status: String,
    pub attrs: Map<String, Value>,
}

/// Where finished spans go. `osar-store` implements this for SQLite.
pub trait SpanSink: Send + Sync { fn write(&self, spans: &[SpanData]); }

fn now_ns() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos() as i64).unwrap_or(0) }
pub fn new_trace_id() -> String { format!("{:032x}", rand::random::<u128>()) }
fn new_span_id() -> String { format!("{:016x}", rand::random::<u64>()) }

/// Mask secrets that could slip into attributes.
pub fn redact(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for w in s.split_inclusive(char::is_whitespace) {
        let t = w.trim();
        let secret = (t.starts_with("sk-") || t.starts_with("sk_") || t.starts_with("AIza") || t.starts_with("xai-") || t.starts_with("gsk_")) && t.len() > 16;
        if secret { out.push_str("[redacted]"); out.push_str(&w[t.len()..]); } else { out.push_str(w); }
    }
    out
}

#[derive(Clone, Default)]
pub struct TelemetryConfig {
    /// OTLP/HTTP endpoint, e.g. "http://localhost:4318". None = local only.
    pub otlp_endpoint: Option<String>,
    pub service_name: String,
}

struct Inner { sink: Option<Arc<dyn SpanSink>>, buf: Mutex<Vec<SpanData>>, cfg: TelemetryConfig, http: reqwest::Client }

#[derive(Clone)]
pub struct Telemetry(Arc<Inner>);

impl Telemetry {
    pub fn new(sink: Option<Arc<dyn SpanSink>>, cfg: TelemetryConfig) -> Self {
        let t = Telemetry(Arc::new(Inner { sink, buf: Mutex::new(vec![]), cfg, http: reqwest::Client::new() }));
        // background flush every second (only when a Tokio runtime is present)
        if let Ok(h) = tokio::runtime::Handle::try_current() {
            let t2 = t.clone();
            h.spawn(async move { loop { tokio::time::sleep(std::time::Duration::from_secs(1)).await; t2.flush().await; } });
        }
        t
    }
    pub fn disabled() -> Self { Self::new(None, TelemetryConfig::default()) }

    /// Start a span. Principal attributes are added automatically.
    pub fn start(&self, name: impl Into<String>, kind: &str, cx: &Ctx) -> Span {
        let mut attrs = Map::new();
        principal_attrs(&cx.principal, &mut attrs);
        let trace_id = if cx.trace_id.is_empty() { new_trace_id() } else { cx.trace_id.clone() };
        Span { tel: self.clone(), data: Some(SpanData { trace_id, span_id: new_span_id(), parent_id: cx.parent_span.clone(), name: name.into(),
            kind: kind.into(), start_ns: now_ns(), end_ns: 0, status: "ok".into(), attrs }) }
    }

    fn push(&self, s: SpanData) {
        let mut b = self.0.buf.lock().unwrap_or_else(|e| e.into_inner());
        b.push(s);
        if b.len() > 5000 { b.drain(0..1000); } // never grow unbounded if the sink is slow
    }

    /// Write buffered spans to the sink and the OTLP endpoint.
    pub async fn flush(&self) {
        let spans: Vec<SpanData> = { let mut b = self.0.buf.lock().unwrap_or_else(|e| e.into_inner()); std::mem::take(&mut *b) };
        if spans.is_empty() { return; }
        if let Some(s) = &self.0.sink { s.write(&spans); }
        if let Some(ep) = &self.0.cfg.otlp_endpoint {
            let body = to_otlp_json(&spans, if self.0.cfg.service_name.is_empty() { "osar" } else { &self.0.cfg.service_name });
            let _ = self.0.http.post(format!("{}/v1/traces", ep.trim_end_matches('/'))).json(&body).timeout(std::time::Duration::from_secs(5)).send().await;
        }
    }
    /// Synchronous flush to the sink only (tests, shutdown).
    pub fn flush_now(&self) {
        let spans: Vec<SpanData> = { let mut b = self.0.buf.lock().unwrap_or_else(|e| e.into_inner()); std::mem::take(&mut *b) };
        if let Some(s) = &self.0.sink { if !spans.is_empty() { s.write(&spans); } }
    }
}

fn principal_attrs(p: &Principal, a: &mut Map<String, Value>) {
    a.insert("osar.user.id".into(), json!(p.user_id));
    if let Some(x) = &p.agent_id { a.insert("gen_ai.agent.id".into(), json!(x)); }
    if let Some(x) = &p.job_id { a.insert("osar.job.id".into(), json!(x)); }
    if let Some(x) = &p.project_id { a.insert("osar.project.id".into(), json!(x)); }
    a.insert("osar.surface".into(), serde_json::to_value(&p.surface).unwrap_or(Value::Null));
}

/// A live span; ends when dropped (or with [`Span::end`]).
pub struct Span { tel: Telemetry, data: Option<SpanData> }
impl Span {
    pub fn attr(&mut self, k: &str, v: impl Into<Value>) -> &mut Self {
        if let Some(d) = &mut self.data { let v = v.into(); let v = match v { Value::String(s) => Value::String(redact(&s)), o => o }; d.attrs.insert(k.into(), v); }
        self
    }
    pub fn error(&mut self, msg: &str) -> &mut Self {
        if let Some(d) = &mut self.data { d.status = "error".into(); d.attrs.insert("error.message".into(), json!(redact(msg))); }
        self
    }
    pub fn id(&self) -> String { self.data.as_ref().map(|d| d.span_id.clone()).unwrap_or_default() }
    pub fn trace_id(&self) -> String { self.data.as_ref().map(|d| d.trace_id.clone()).unwrap_or_default() }
    /// Context for child operations (same trace, this span as parent).
    pub fn child(&self, cx: &Ctx) -> Ctx { let mut c = cx.clone(); c.trace_id = self.trace_id(); c.parent_span = Some(self.id()); c }
    pub fn end(mut self) { self.finish(); }
    fn finish(&mut self) { if let Some(mut d) = self.data.take() { d.end_ns = now_ns(); self.tel.push(d); } }
}
impl Drop for Span { fn drop(&mut self) { self.finish(); } }

/// Convert spans to the OTLP/HTTP JSON payload.
pub fn to_otlp_json(spans: &[SpanData], service: &str) -> Value {
    let kv = |k: &str, v: &Value| -> Value {
        let val = match v { Value::String(s) => json!({"stringValue": s}), Value::Bool(b) => json!({"boolValue": b}),
            Value::Number(n) if n.is_i64() => json!({"intValue": n.as_i64().unwrap_or(0).to_string()}),
            Value::Number(n) => json!({"doubleValue": n.as_f64().unwrap_or(0.0)}), o => json!({"stringValue": o.to_string()}) };
        json!({"key": k, "value": val})
    };
    let otlp: Vec<Value> = spans.iter().map(|s| json!({
        "traceId": s.trace_id, "spanId": s.span_id, "parentSpanId": s.parent_id.clone().unwrap_or_default(), "name": s.name,
        "kind": if s.kind == "llm" || s.kind == "mcp" { 3 } else { 1 },
        "startTimeUnixNano": s.start_ns.to_string(), "endTimeUnixNano": s.end_ns.to_string(),
        "attributes": s.attrs.iter().map(|(k, v)| kv(k, v)).chain(std::iter::once(kv("osar.span.kind", &json!(s.kind)))).collect::<Vec<_>>(),
        "status": {"code": if s.status == "error" { 2 } else { 1 }}
    })).collect();
    json!({"resourceSpans": [{"resource": {"attributes": [kv("service.name", &json!(service))]},
        "scopeSpans": [{"scope": {"name": "osar", "version": env!("CARGO_PKG_VERSION")}, "spans": otlp}]}]})
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Mem(Mutex<Vec<SpanData>>);
    impl SpanSink for Mem { fn write(&self, s: &[SpanData]) { self.0.lock().unwrap().extend_from_slice(s); } }
    #[test]
    fn spans_nest_and_redact() {
        let sink = Arc::new(Mem(Mutex::new(vec![])));
        let t = Telemetry::new(Some(sink.clone()), TelemetryConfig::default());
        let cx = Ctx { principal: Principal::user("raj").as_agent("a1"), ..Default::default() };
        let mut a = t.start("invoke_agent Builder", "agent", &cx);
        let cx2 = a.child(&cx);
        { let mut l = t.start("chat gpt", "llm", &cx2); l.attr("gen_ai.usage.input_tokens", 12).attr("note", "key sk-abcdefghijklmnopqrstuv here"); }
        a.attr("x", 1); a.end();
        t.flush_now();
        let v = sink.0.lock().unwrap();
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].parent_id.as_deref(), Some(v[1].span_id.as_str()));
        assert_eq!(v[0].attrs["note"], "key [redacted] here");
        assert_eq!(v[0].attrs["osar.user.id"], "raj");
        let o = to_otlp_json(&v, "test");
        assert_eq!(o["resourceSpans"][0]["scopeSpans"][0]["spans"].as_array().unwrap().len(), 2);
    }
}
