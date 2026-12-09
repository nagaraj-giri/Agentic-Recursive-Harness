//! Structured output: pull JSON out of model text and check it against a small JSON-Schema subset
//! (type, required, properties, items, enum). Enough to catch the common model mistakes.
use serde_json::Value;

pub fn extract(text: &str) -> Option<Value> {
    let t = text.trim();
    if let Ok(v) = serde_json::from_str::<Value>(t) { return Some(v); }
    // ```json … ``` fences
    if let Some(i) = t.find("```") {
        let rest = &t[i + 3..]; let rest = rest.strip_prefix("json").unwrap_or(rest);
        if let Some(j) = rest.find("```") { if let Ok(v) = serde_json::from_str::<Value>(rest[..j].trim()) { return Some(v); } }
    }
    // first balanced {...}
    let b = t.find('{')?; let mut depth = 0i32; let mut in_s = false; let mut esc = false;
    for (k, ch) in t[b..].char_indices() {
        if in_s { if esc { esc = false } else if ch == '\\' { esc = true } else if ch == '"' { in_s = false } continue; }
        match ch { '"' => in_s = true, '{' => depth += 1, '}' => { depth -= 1; if depth == 0 { return serde_json::from_str(&t[b..b + k + 1]).ok(); } } _ => {} }
    }
    None
}

/// Returns a list of problems (empty = valid).
pub fn validate(v: &Value, schema: &Value) -> Vec<String> { let mut out = vec![]; check(v, schema, "$", &mut out); out }

fn check(v: &Value, s: &Value, path: &str, out: &mut Vec<String>) {
    if let Some(t) = s.get("type").and_then(|t| t.as_str()) {
        let ok = match t { "object" => v.is_object(), "array" => v.is_array(), "string" => v.is_string(), "number" => v.is_number(),
            "integer" => v.is_i64() || v.is_u64(), "boolean" => v.is_boolean(), "null" => v.is_null(), _ => true };
        if !ok { out.push(format!("{path} should be {t}")); return; }
    }
    if let Some(en) = s.get("enum").and_then(|e| e.as_array()) { if !en.contains(v) { out.push(format!("{path} must be one of {}", Value::Array(en.clone()))); } }
    if let (Some(req), Some(o)) = (s.get("required").and_then(|r| r.as_array()), v.as_object()) {
        for k in req.iter().filter_map(|k| k.as_str()) { if !o.contains_key(k) { out.push(format!("{path}.{k} is missing")); } }
    }
    if let (Some(props), Some(o)) = (s.get("properties").and_then(|p| p.as_object()), v.as_object()) {
        for (k, ps) in props { if let Some(x) = o.get(k) { if !x.is_null() { check(x, ps, &format!("{path}.{k}"), out); } } }
    }
    if let (Some(items), Some(a)) = (s.get("items"), v.as_array()) { for (i, x) in a.iter().enumerate() { check(x, items, &format!("{path}[{i}]"), out); } }
}

#[cfg(test)]
mod tests {
    use super::*; use serde_json::json;
    #[test]
    fn extract_and_validate() {
        let v = extract("Sure!\n```json\n{\"a\": 1, \"b\": [\"x\"]}\n```").unwrap();
        assert_eq!(v["a"], 1);
        assert_eq!(extract("prefix {\"x\": \"}\"} suffix").unwrap()["x"], "}");
        let s = json!({"type":"object","required":["a","c"],"properties":{"a":{"type":"string"},"b":{"type":"array","items":{"type":"string"}}}});
        let errs = validate(&v, &s);
        assert_eq!(errs.len(), 2, "{errs:?}");
    }
}
