# Telemetry

Spans follow the OpenTelemetry GenAI semantic conventions.

| Span | Kind | Key attributes |
|---|---|---|
| `invoke_agent {name}` | agent | `gen_ai.agent.name`, `gen_ai.agent.id`, `osar.phase` |
| `chat {model}` | llm | `gen_ai.system`, `gen_ai.request.model`, `gen_ai.usage.input_tokens`, `gen_ai.usage.output_tokens`, `osar.cost_aed`, `osar.provider` |
| `execute_tool {name}` | tool / mcp / plugin | `gen_ai.tool.name`, `osar.tool.risk`, `osar.tool.source`, `osar.mcp.server`, `osar.policy` |

Every span carries `enduser.id`, `osar.agent.id`, `osar.job.id`, `osar.project.id`. Prompts and outputs are recorded only for agents with `record_content = true`, after redaction of keys and tokens.

Local: spans go to the `span` table (pruned after 30 days); `osar traces`, `GET /v1/telemetry/*`.
Export: set `"otlp_endpoint": "http://localhost:4318"` in `config.json` (or `OTEL_EXPORTER_OTLP_ENDPOINT`) — OTLP/HTTP JSON to Jaeger, Grafana Tempo, Honeycomb, Langfuse, Phoenix…
Metrics: `GET /metrics` — `osar_calls_total`, `osar_errors_total`, `osar_tokens_total`, `osar_cost_aed_total`, `osar_latency_ms_avg` by agent / provider / user and gateway.
