//! Prompted tool-calling protocol for providers/CLIs without native JSON tool-calling APIs
//! (e.g. Claude Code CLI, Codex CLI, Antigravity CLI, or local open-weight models).
use crate::osar_core::{ToolCall, ToolSpec};
use serde_json::{json, Value};

/// Render the tool catalogue and calling convention injected into the system prompt
/// when running in prompted (non-native) tool mode.
pub fn prompted_tools_block(tools: &[ToolSpec]) -> String {
    let mut s = String::from(
        "\n\nTOOLS: you can act, not just talk. To call a tool, reply with one or more blocks exactly like this and nothing after them:\n\
         ```tool_call\n{\"name\":\"files.list\",\"arguments\":{\"path\":\".\"}}\n```\n\
         Then stop: the results arrive in the next message. Use tools whenever the request needs the web, live data, files, connected apps, \
         workflows or any action. NEVER tell the user you lack a tool that is listed below, and never invent tool results. \
         When you have what you need, reply with the final answer and no tool_call block.\nAVAILABLE TOOLS (name [risk]: what it does | args JSON schema):\n",
    );
    for t in tools {
        let d: String = t.description.chars().take(900).collect();
        let p: String = t.params.to_string().chars().take(1200).collect();
        s.push_str(&format!("- {} [{:?}]: {} | {}\n", t.name, t.risk, d.replace('\n', " "), p));
    }
    s
}

/// Extract ```tool_call {json}``` or `<tool_call>{json}</tool_call>` blocks from a model reply.
pub fn parse_prompted_tool_calls(text: &str, turn: usize) -> Vec<ToolCall> {
    let mut out = vec![];
    let mut push = |body: &str| {
        let body = body.trim();
        let Ok(v) = serde_json::from_str::<Value>(body) else { return };
        let items = if let Some(a) = v.as_array() { a.clone() } else { vec![v] };
        for it in items {
            let name = it["name"]
                .as_str()
                .or_else(|| it["tool"].as_str())
                .unwrap_or("")
                .to_string();
            if name.is_empty() {
                continue;
            }
            let args = it
                .get("arguments")
                .or_else(|| it.get("args"))
                .or_else(|| it.get("input"))
                .cloned()
                .unwrap_or_else(|| json!({}));
            let args = match args {
                Value::String(st) => serde_json::from_str(&st).unwrap_or_else(|_| json!({})),
                a => a,
            };
            out.push(ToolCall {
                id: format!("pt{turn}_{}", out.len()),
                name,
                args,
            });
        }
    };
    let mut rest = text;
    while let Some(i) = rest.find("```tool_call") {
        let after = &rest[i + "```tool_call".len()..];
        let Some(end) = after.find("```") else { break };
        push(&after[..end]);
        rest = &after[end + 3..];
    }
    let mut rest = text;
    while let Some(i) = rest.find("<tool_call>") {
        let after = &rest[i + "<tool_call>".len()..];
        let Some(end) = after.find("</tool_call>") else { break };
        push(&after[..end]);
        rest = &after[end + "</tool_call>".len()..];
    }
    out
}

/// Remove ```tool_call ...``` and `<tool_call>...</tool_call>` blocks from assistant text.
pub fn strip_tool_call_blocks(text: &str) -> String {
    let mut s = text.to_string();
    for (open, close) in [("```tool_call", "```"), ("<tool_call>", "</tool_call>")] {
        while let Some(i) = s.find(open) {
            let start_body = i + open.len();
            match s[start_body..].find(close) {
                Some(e) => s.replace_range(i..start_body + e + close.len(), ""),
                None => {
                    s.truncate(i);
                    break;
                }
            }
        }
    }
    s.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_strips_fenced_and_xml_tool_calls() {
        let text = "Let me look.\n```tool_call\n{\"name\":\"web.fetch\",\"arguments\":{\"url\":\"https://example.com\"}}\n```";
        let calls = parse_prompted_tool_calls(text, 0);
        assert_eq!(calls.len(), 1);
        assert_eq!(calls[0].name, "web.fetch");
        assert_eq!(calls[0].args["url"], "https://example.com");
        assert_eq!(strip_tool_call_blocks(text), "Let me look.");
        assert!(parse_prompted_tool_calls("plain answer", 1).is_empty());

        let xml = "Checking <tool_call>{\"tool\":\"files.list\",\"args\":{\"path\":\".\"}}</tool_call> done";
        let calls2 = parse_prompted_tool_calls(xml, 2);
        assert_eq!(calls2.len(), 1);
        assert_eq!(calls2[0].name, "files.list");
        assert_eq!(calls2[0].id, "pt2_0");
    }
}
