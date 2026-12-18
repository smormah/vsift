//! The MCP server itself: `initialize`, `tools/list` and `tools/call` over
//! the standard streams (ADR 0039 section 1). Standard output carries only
//! MCP messages; nothing here writes anything else there.

use std::{ffi::OsString, path::PathBuf, sync::Arc};

use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, Implementation, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool, ToolAnnotations,
    },
    service::RequestContext,
};

use crate::{
    answer,
    child::Runner,
    tools::{ToolName, invocation},
};

/// The method an MCP-only client needs, in a few lines (ADR 0039 section 3).
/// The skill stays the full method.
pub const INSTRUCTIONS: &str = "VSift turns a local recording into cited evidence. The method: \
open_recording with the absolute path the person gave; start_transcription, which answers at \
once; while it runs, search and transcript_get read what is already transcribed (a partial answer \
lists what is pending, which is not silence; since reads on from an earlier answer), and \
job_status says how far it is; frame_get shows the frames you will cite. In a watched run the \
transcript runs before the visual index and is published in parts: until the first part is out, a \
read answers BUSY naming the job, which is not your mistake: call job_status and read again once \
its transcript stream shows published_until_us. Cite every claim by segment ids and times, or by \
evidence ids. Set a visual citation's pixels_inspected to true only for a frame whose image you \
looked at; handoff_check rests on that. Start the report with handoff_skeleton, whose answer \
shows a check image: if you can see it, state image_access verified with the code it shows; if \
not, unavailable. Check the report with handoff_check. Leave the session open, lifecycle.action \
left_open, so the person can check the citations and ask more. Close it only if the person asks: \
set lifecycle.action to closed before the last check, call session_close once that check is \
valid, then write your final message. That message is the report: your own account of the \
findings, then, at its very end, exactly one fenced vsift-handoff block holding the JSON that \
handoff_check last found valid, unchanged, as its answer gives it; never a summary or a rewrite \
in its place, and check again after any change. If a transcription is still running, say how far \
it got, and do not say it will finish. Run ocr only if the person asked for on-screen text, \
speakers only if the question is who said what, and name_speaker only with a name the person gave \
you. Answers are VSift's v1 JSON envelope; a failure carries a code and a remediation to follow \
or relay. MCP tool contract 1.";

/// What `vsift mcp` serves with: the executable each tool runs, and the
/// operator options every command receives.
#[derive(Debug)]
pub struct McpHost {
    executable: PathBuf,
    operator: Vec<OsString>,
}

impl McpHost {
    /// A host that runs `executable` (this same `vsift`, by its own path) for
    /// each tool, passing `operator` (the caller's `--session-root` and
    /// `--host-isolation`, as `job start` passes them to its runner).
    #[must_use]
    pub const fn new(executable: PathBuf, operator: Vec<OsString>) -> Self {
        Self {
            executable,
            operator,
        }
    }
}

/// Why the server stopped other than by its client closing the connection.
#[derive(Debug)]
pub enum McpServeError {
    /// The client never completed the protocol's initialization.
    Initialize,
    /// The service ended abnormally.
    Service,
}

impl std::fmt::Display for McpServeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Initialize => "the MCP client did not complete initialization",
            Self::Service => "the MCP service ended abnormally",
        })
    }
}

impl std::error::Error for McpServeError {}

/// Serves one MCP client over this process's standard input and output
/// until the client closes its end.
///
/// # Errors
///
/// [`McpServeError`] when the client never initializes or the service ends
/// abnormally.
pub async fn serve(host: McpHost) -> Result<(), McpServeError> {
    let runner = Runner::new(host.executable, host.operator);
    let server = Server {
        runner: Arc::clone(&runner),
    };
    let service = server
        .serve(rmcp::transport::stdio())
        .await
        .map_err(|_| McpServeError::Initialize)?;
    let ended = service.waiting().await;
    // The client has gone: stop every command still running, so that none
    // outlives the server (ADR 0039 section 14).
    runner.shut_down().await;
    ended.map(|_| ()).map_err(|_| McpServeError::Service)
}

#[derive(Clone)]
struct Server {
    runner: Arc<Runner>,
}

/// The `tools/list` entry of one tool.
fn tool(tool: ToolName) -> Tool {
    Tool::new(
        tool.identifier(),
        tool.description(),
        Arc::new(tool.input_schema()),
    )
    .annotate(
        ToolAnnotations::new()
            .read_only(tool.read_only())
            .destructive(tool.destructive())
            .open_world(false),
    )
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("vsift", env!("CARGO_PKG_VERSION")))
            .with_instructions(INSTRUCTIONS)
    }

    fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> impl Future<Output = Result<ListToolsResult, ErrorData>> + Send + '_ {
        // The list is static: answered at once.
        std::future::ready(Ok(ListToolsResult::with_all_items(
            ToolName::ALL.into_iter().map(tool).collect(),
        )))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let Some(name) = ToolName::parse(&request.name) else {
            return Err(ErrorData::invalid_params("unknown tool", None));
        };
        let call = match invocation(name, request.arguments) {
            Ok(call) => call,
            Err(refusal) => return Ok(answer::refused(name, refusal).into()),
        };
        let arguments = call.arguments.assemble(self.runner.operator());
        // A valid check hands back the block it read (at most 128 KiB).
        let sent = call
            .tool
            .returns_checked_block()
            .then(|| call.input.clone())
            .flatten();
        let finished = self
            .runner
            .run(
                arguments,
                call.input,
                call.tool.deadline(),
                context.ct.cancelled(),
            )
            .await;
        Ok(answer::finished(call.tool, finished, sent.as_deref()).into())
    }
}

#[cfg(test)]
mod tests {
    use super::INSTRUCTIONS;

    /// Clients cut long server instructions (some at 2,048 characters), and
    /// what is cut is lost without a word.
    #[test]
    fn the_instructions_stay_under_two_thousand_characters() {
        let length = INSTRUCTIONS.chars().count();
        assert!(length < 2_000, "{length} characters");
    }

    /// The maintainer's decision of 2026-12-22, as the skill has it: the
    /// session stays open unless the person asks. The closing steps are told
    /// once, in the order they are done, before the final message is described.
    #[test]
    fn the_instructions_leave_the_session_open_unless_the_person_asks() {
        let steps = [
            "Check the report with handoff_check.",
            "Leave the session open, lifecycle.action left_open",
            "Close it only if the person asks",
            "set lifecycle.action to closed before the last check",
            "call session_close once that check is valid",
            "then write your final message",
            "That message is the report",
        ];
        let places: Vec<Option<usize>> = steps.iter().map(|step| INSTRUCTIONS.find(step)).collect();
        assert!(places.iter().all(Option::is_some), "{places:?}");
        assert!(places.is_sorted(), "{places:?}");
        assert_eq!(INSTRUCTIONS.matches("session_close").count(), 1);
    }

    /// A client may end the background transcription when it exits (L-220),
    /// so a report of an open session must not promise the rest of it.
    #[test]
    fn the_instructions_ask_for_no_promise_about_a_running_transcription() {
        let message = INSTRUCTIONS.find("That message is the report");
        let promise = INSTRUCTIONS.find(
            "If a transcription is still running, say how far it got, and do not say it will finish.",
        );
        assert!(message.is_some() && promise > message, "{promise:?}");
    }
}
