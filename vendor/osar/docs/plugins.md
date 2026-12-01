# Plugins and MCP

## MCP servers (outside tools)
Add to `<data>/config.json`:
```json
{ "mcp_servers": { "github": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-github"], "env": {"GITHUB_TOKEN": "…"} } } }
```
Tools appear as `mcp:github/<tool>`; risk comes from the server's annotations (`readOnlyHint`, `destructiveHint`, `openWorldHint`). Grant them per agent: `tools = ["mcp:github/*"]`.

## OSAR as an MCP server
`osar mcp-serve --agent Builder` (stdio) or `POST /v1/mcp` (HTTP). Claude Code: `claude mcp add osar -- osar mcp-serve`.

## Plugins in any language
A folder in `<data>/plugins/` with `osar-plugin.json` (`{"name", "command": [...], "env": {}}`). Newline-delimited JSON-RPC 2.0 on stdio, protocol `osar-plugin/1`:

| Method | Params | Result |
|---|---|---|
| `initialize` | `{protocol, host}` | `{name, version, tools: [{name, description, params, risk}], providers: [{id, models}]}` |
| `tools/call` | `{name, args, principal}` | `{ok, output, summary}` |
| `llm/complete` | `{provider, request}` | `{text, model, usage}` |
| `shutdown` | `{}` | `{}` |

`risk`: `read` · `write` · `destructive` · `external`. Example: [`examples/echo-plugin`](../examples/echo-plugin/plugin.py).
