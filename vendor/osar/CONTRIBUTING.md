# Contributing

1. `cargo test --workspace` must pass; `cargo clippy --workspace -- -D warnings` should be clean.
2. New provider? Prefer a preset over a new adapter if the API is OpenAI-compatible.
3. New tool risk levels or policy changes need a test in `osar-policy`.
4. Keep the store schema backwards compatible; add columns, don't rename.
5. User-visible text: plain, short, sentence case.

By contributing you agree your work is licensed under Apache-2.0.
