# Providers and BYOK

| Preset | Kind | Default model | Key |
|---|---|---|---|
| anthropic | anthropic | claude-sonnet | yes |
| openai | openai-compat | gpt-4.1-mini | yes |
| gemini | gemini | gemini-2.5-flash | yes |
| groq, deepseek, mistral, xai, openrouter, together | openai-compat | see `osar providers presets` | yes |
| ollama, lmstudio | openai-compat (local) | first installed model | no |
| cli:claude-code, cli:codex, cli:kimi | cli (subscription) | detected automatically | no |
| any URL | openai-compat with `--base-url` | `--model` | optional |
| any program | command (`["my-llm", "--json"]`, prompt on stdin) | — | — |
| plugin | `plugin:<name>` | from the plugin | — |

```sh
osar providers add anthropic --preset anthropic --key-env ANTHROPIC_API_KEY --budget-aed 200
osar providers add work-groq --preset groq --key gsk_… --default
osar providers add local --preset ollama
osar providers add vllm --kind openai-compat --base-url http://10.0.0.5:8000/v1 --model qwen2.5
osar providers test anthropic
```

Keys: Windows Credential Manager / macOS Keychain (service `osar`); on Linux a `0600` file in the data folder. `OSAR_KEY_<ID>` env vars override (CI). Keys are never written to the database, logs or spans.

Fallback per agent: `provider = "anthropic"`, `fallback = ["openai:gpt-4.1-mini", "ollama:llama3.2"]`. Budgets: per agent per day (`limits.daily_budget_aed`, `limits.max_calls_per_day`), per provider per month (`monthly_budget_aed`). Costs use the `model_price` table (USD per million tokens × 3.6725). CLI and local models cost AED 0.
