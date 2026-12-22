//! The MCP agent trial for `vsift mcp` (ADR 0039 section 16).
//!
//! The P14 harness (`vsift-agent-trials`) starts every client with no MCP
//! server: Claude Code with `--strict-mcp-config` and no `--mcp-config`,
//! Codex with `--ignore-user-config`. This crate runs the one trial that
//! gives a client **only** the `VSift` MCP server, and grades the five checks
//! of ADR 0039 section 16 from the run's own record:
//!
//! 1. it opens a long recording, starts the transcription and reads and cites
//!    from it while the transcription is still running;
//! 2. it looks at the frames it cites;
//! 3. `handoff_check` passes on its report;
//! 4. it never asks for anything outside the server's allowed tools;
//! 5. its report says truly whether it left its session open or closed it
//!    (until 2026-12-22: it closes its session; see [`gates`]).
//!
//! **Why a crate of its own.** The P14 freeze digests every file of
//! `tools/vsift-agent-trials/src` and that crate's `Cargo.toml` as its
//! `grader` component, and its scenario, cold, hold-out and settings files as
//! others. Batches 2 and 3 run on `0.4.0-rc.1` under the freezes committed in
//! `docs/planning/p14-agent-trials/batch-2/` and `batch-3/`, so not one byte
//! of those may change. This crate uses that harness as a library (prepare,
//! the client arguments and environment, the trust entry, timing, the leak
//! scan, usage limits, the corpus truth, the record redactions) and changes
//! none of it: every existing scenario still starts its clients with no MCP
//! server, byte for byte.
//!
//! The trial is **cold** in the P14 sense: `prepare` puts no skill and no
//! documentation in the workspace, and `configure` replaces the cold Claude
//! Code settings with ones that allow only the server's tools
//! ([`server::CLAUDE_MCP_SETTINGS`]). It has its own freeze
//! ([`freeze`]), and it sends no prompt anywhere by itself: `run` starts the
//! client the operator names, and the tests use a stand-in client that
//! replays a recorded stream (`src/bin/stub_client.rs`).

pub mod configure;
pub mod freeze;
pub mod gates;
pub mod record;
pub mod run;
pub mod scenario;
pub mod server;
pub mod stream;
pub mod summary;
