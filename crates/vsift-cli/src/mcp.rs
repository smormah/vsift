//! `vsift mcp` (ADR 0039): composes the MCP host of `vsift-mcp` with this
//! executable's own path and the caller's operator options, then serves one
//! client over the standard streams. It writes nothing of its own to
//! standard output, which carries only MCP messages.

use crate::{job, output::ProcessExit};

/// Serves one MCP client until it closes the connection.
pub(crate) async fn serve(options: &job::RunnerOptions) -> ProcessExit {
    // Each tool runs this same executable by its own path, as `job start`
    // starts its runner.
    let Ok(executable) = std::env::current_exe() else {
        return ProcessExit::UsageOrCapability;
    };
    let host = vsift_mcp::McpHost::new(executable, job::operator_arguments(options));
    match vsift_mcp::serve(host).await {
        Ok(()) => ProcessExit::Success,
        Err(vsift_mcp::McpServeError::Initialize) => ProcessExit::UsageOrCapability,
        Err(vsift_mcp::McpServeError::Service) => ProcessExit::Internal,
    }
}
