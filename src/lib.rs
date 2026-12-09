//! # Agentic Recursive Harness (ARH)
//!
//! One standalone package: the ARH harness engine (planning, recursive execution,
//! self-learning, skill optimization, evaluation) on the integrated OSAR runtime
//! (LLM providers, memory, tools, policies, sandbox, execution).
//!
//! Storage persists by default via embedded SQLite (the default `sqlite` feature) —
//! still zero setup: no database server, install or configuration. Use `--no-persist`
//! for a session-only in-memory run, or build with `--no-default-features` for a
//! pure in-memory binary.

pub mod arh_core;
pub mod arh_eval;
pub mod arh_harness;
pub mod arh_memory;
pub mod osar_core;
pub mod osar_llm;
pub mod osar_memory;
pub mod osar_policy;
pub mod osar_runtime;
pub mod osar_sandbox;
pub mod osar_store;
pub mod osar_telemetry;
pub mod osar_tools;