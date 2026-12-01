# HTTP API

`osar serve --port 7400` binds `127.0.0.1`. Send `Authorization: Bearer <token>` (file `<data>/token`). Name the user with `X-OSAR-User` (and optionally `X-OSAR-Project`). Errors: `{"error": {"code", "message"}}`.

| Method | Path | Body / query | Returns |
|---|---|---|---|
| GET | `/v1/health` | — (no token) | version, providers, agents, tools |
| POST | `/v1/jobs` | `{text, agent?, origin?, dry_run?, project_id?}` | job (runs in background) |
| GET | `/v1/jobs` | `?status=&limit=` | jobs |
| GET | `/v1/jobs/{id}` | — | `{job, steps, files, workdir}` |
| POST | `/v1/jobs/{id}/reply` | `{text}` | answer an agent's question |
| POST | `/v1/jobs/{id}/cancel` | — | job |
| GET | `/v1/events` | `?job=` (SSE; `?token=` allowed) | `job.created, job.planned, phase.started, agent.step, approval.requested, qa.failed, phase.done, message, job.done, job.failed` |
| POST | `/v1/mentions` | `{text, origin}` | jobs started for each @agent |
| GET/POST | `/v1/agents` | `Agent` | list / create |
| GET/PUT/DELETE | `/v1/agents/{id}` | `Agent` | |
| GET/POST | `/v1/providers` | `{id, preset, kind?, base_url?, default_model?, monthly_budget_aed?, api_key?, make_default?}` | BYOK — key goes to keychain |
| GET | `/v1/providers/presets` | — | presets |
| POST | `/v1/providers/{id}/test` | — | `{ok, reply, seconds}` |
| GET | `/v1/providers/{id}/models` | — | models |
| DELETE | `/v1/providers/{id}` | — | |
| GET | `/v1/approvals` | `?status=pending` | approvals |
| POST | `/v1/approvals/{id}` | `{approve: bool}` | runs the call and resumes the job |
| GET | `/v1/tools` | — | tool specs |
| POST | `/v1/mcp` | JSON-RPC (`initialize`, `tools/list`, `tools/call`); `X-OSAR-Agent` | MCP over HTTP |
| POST | `/v1/llm/chat/completions` | OpenAI format; `model` = `agent:<name>` or `<provider>[:model]` | OpenAI format |
| GET | `/v1/llm/models` | — | OpenAI format |
| GET | `/v1/telemetry/traces` | `?agent=&user=&job=&kind=&limit=` | spans |
| GET | `/v1/telemetry/traces/{trace_id}` | — | span tree |
| GET | `/v1/telemetry/usage` | `?group=agent\|user\|provider\|model\|tool\|day&from=&to=` | calls, tokens, AED, errors |
| GET | `/v1/audit` | `?limit=` | `{chain_ok, entries, log}` |
| GET | `/v1/memory` | `?agent=` | memories |
| GET | `/metrics` | — | Prometheus text |

Example — any OpenAI SDK through the gateway (gets budgets, fallback and telemetry):

```python
from openai import OpenAI
c = OpenAI(base_url="http://127.0.0.1:7400/v1/llm", api_key=open(TOKEN_FILE).read().strip(), default_headers={"X-OSAR-User": "raj"})
print(c.chat.completions.create(model="agent:Analyst", messages=[{"role": "user", "content": "hi"}]).choices[0].message.content)
```
