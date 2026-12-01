# Architecture

## Job lifecycle

```
WorkRequest (chat · task assignment · comment/channel @mention · API · schedule)
  │
  ├─ addressed to one agent ──► single work phase → deliver
  └─ otherwise ──► Orchestrator plans (structured JSON)
        ├─ mode "answer"  → reply in place, done. No tasks created.
        └─ mode "project" → phases: requirements? → work+ → qa → deliver
              │  router: project agent > global agent; role match > skill match > Builder
              │  host.materialize → task + subtasks (+ requirement doc later)
              ▼
         run each phase: agent loop (max 16 turns)
              action = tool | done | ask_user | handoff
              tool → policy → Allow (run) | NeedsApproval (job waits) | Deny
              qa verdict fail → back to last work phase with the issues (max 2 rounds)
              ▼
         deliver: results + files → post to the origin thread, tag the user,
                  host.sync, remember a summary
```

Job state lives in SQLite (`job`, `step`). Each agent turn is a `step` row with the model's action (input) and the result (output); the transcript is rebuilt from rows, so a restart resumes mid-phase. Statuses: `planning, running, waiting_user, qa, review, done, failed, cancelled, paused`.

## Gateways

| Gateway | Entry | Span | Usage row |
|---|---|---|---|
| Agent | `Runtime::submit / mention / reply / decide` | `invoke_agent {name}` | — |
| LLM | `Gateway::chat` (chain + budgets + JSON) → `call` | `chat {model}` | `gateway=llm` tokens, AED |
| Tool | `ToolGateway::call` (policy) → `exec` | `execute_tool {name}` | `gateway=tool` |
| MCP | same, tools named `mcp:<server>/<tool>` | `execute_tool …` + `osar.mcp.server` | `gateway=mcp` |

## Policy

1. An agent sees only tools its `tools` patterns grant (`files.*`, `mcp:github/*`, `!tasks.delete`). Empty list = host + built-in tools.
2. `destructive` and `external` tools need approval unless pre-approved (`auto_approve`).
3. After untrusted content (web page, outside file) is read, write tools need approval too.
4. Bulk changes over `bulk_limit` items need approval.
5. Hand-offs: no self hand-off, max hops per chain, max 2 exchanges between the same two agents.

## Extension points

| Trait | Implement to… |
|---|---|
| `Provider` | add an LLM backend (or use `openai-compat` / `command` / plugin) |
| `Tool` | add an action (or `fn_tool(...)`, MCP server, plugin) |
| `Host` | connect your app: items, replies, context, your actions |
| `Memory` | swap memory (local SQLite FTS, Cognee, your vector DB) |
| `SpanSink` | send spans somewhere else |
