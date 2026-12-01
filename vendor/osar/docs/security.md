# Security model

| Threat | Control |
|---|---|
| Other local programs calling the API | binds 127.0.0.1 only; random 256-bit token required |
| Leaked keys | OS keychain; never in DB, logs, spans; redaction of `sk-…`, bearer tokens, `key=` patterns |
| Prompt injection from web pages / files | untrusted text is fenced; after reading it, write tools need approval |
| Agent deletes or sends something | destructive/external tools need a human yes; every non-read call is audited |
| Runaway cost | per-agent daily calls + AED budget, per-provider monthly AED budget, step limit per job |
| Agent loops | max turns per phase, max hand-off hops, ping-pong guard, QA rounds capped at 2 |
| File access | job tools confined to the job folder (no `..`, no absolute paths) |
| Tampering with history | audit log is a SHA-256 hash chain; `GET /v1/audit` verifies it |

Report vulnerabilities privately to the maintainers (see SECURITY contact in the repository settings), not in public issues.
