//! A scripted MCP client for the contract tests of `vsift mcp` (ADR 0039
//! section 15): it starts the built `vsift` with `mcp` over pipes, completes
//! the protocol's initialization, and sends requests one at a time, each
//! answer awaited with a bound so that a server that never answers fails the
//! test rather than hanging it.
//!
//! Every line the server writes to its standard output must be one JSON-RPC
//! message: anything else fails the test (section 1).

#![allow(
    dead_code,
    reason = "each contract test crate includes this module and uses only part of it"
)]

use std::{
    error::Error,
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdin, Command, ExitStatus, Stdio},
    sync::mpsc::{Receiver, RecvTimeoutError, channel},
    time::{Duration, Instant},
};

use serde_json::{Value, json};

pub type Built<T> = Result<T, Box<dyn Error>>;

/// The protocol version the client asks for.
pub const PROTOCOL_VERSION: &str = "2025-06-18";

/// How long any one answer may take in these tests.
pub const ANSWER_BOUND: Duration = Duration::from_secs(60);

/// One line the server wrote: a message, or text that is not one.
enum Line {
    Message(Value),
    NotJson(String),
}

/// A running `vsift mcp` and its pipes.
pub struct McpClient {
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Line>,
    next_id: u64,
    /// The `initialize` result.
    pub initialized: Value,
}

impl McpClient {
    /// Starts `vsift --session-root <root> mcp` with an isolated per-user
    /// folder (`user`) and an empty `PATH`, and initializes it.
    pub fn start(root: &Path, user: &Path) -> Built<Self> {
        let mut child = Command::new(env!("CARGO_BIN_EXE_vsift"))
            .env("LOCALAPPDATA", user)
            .env("XDG_CONFIG_HOME", user)
            .env("HOME", user)
            .env("PATH", "")
            .arg("--session-root")
            .arg(root)
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().ok_or("no stdin")?;
        let stdout = child.stdout.take().ok_or("no stdout")?;
        let (sender, lines) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                let parsed = serde_json::from_str::<Value>(&line)
                    .map_or_else(|_| Line::NotJson(line), Line::Message);
                if sender.send(parsed).is_err() {
                    break;
                }
            }
        });
        let mut client = Self {
            child,
            stdin: Some(stdin),
            lines,
            next_id: 1,
            initialized: Value::Null,
        };
        client.initialized = client.request(
            "initialize",
            json!({
                "protocolVersion": PROTOCOL_VERSION,
                "capabilities": {},
                "clientInfo": {"name": "vsift-contract-test", "version": "0"}
            }),
        )?;
        client.notify("notifications/initialized", Value::Null)?;
        Ok(client)
    }

    fn send(&mut self, message: &Value) -> Built<()> {
        let stdin = self.stdin.as_mut().ok_or("stdin closed")?;
        stdin.write_all(format!("{message}\n").as_bytes())?;
        stdin.flush()?;
        Ok(())
    }

    /// The server's process id.
    pub fn id(&self) -> u32 {
        self.child.id()
    }

    /// Sends a notification (no answer).
    pub fn notify(&mut self, method: &str, params: Value) -> Built<()> {
        let mut message = json!({"jsonrpc": "2.0", "method": method});
        if !params.is_null() {
            message["params"] = params;
        }
        self.send(&message)
    }

    /// Sends a request without waiting; returns its id.
    pub fn send_request(&mut self, method: &str, params: Value) -> Built<u64> {
        let id = self.next_id;
        self.next_id += 1;
        let mut message = json!({"jsonrpc": "2.0", "id": id, "method": method});
        message["params"] = params;
        self.send(&message)?;
        Ok(id)
    }

    /// The whole answer to request `id` (its `result` or `error`), within
    /// `bound`.
    pub fn answer(&mut self, id: u64, bound: Duration) -> Built<Value> {
        let deadline = Instant::now() + bound;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match self.lines.recv_timeout(left) {
                Ok(Line::Message(message)) => {
                    if message.get("id").and_then(Value::as_u64) == Some(id) {
                        return Ok(message);
                    }
                }
                Ok(Line::NotJson(line)) => {
                    return Err(
                        format!("the server wrote a line that is not JSON: {line:?}").into(),
                    );
                }
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!("no answer to request {id} within {bound:?}").into());
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(format!("the server closed before answering {id}").into());
                }
            }
        }
    }

    /// Sends a request and returns its `result`; an `error` fails.
    pub fn request(&mut self, method: &str, params: Value) -> Built<Value> {
        let id = self.send_request(method, params)?;
        let answer = self.answer(id, ANSWER_BOUND)?;
        answer
            .get("result")
            .cloned()
            .ok_or_else(|| format!("{method} failed: {answer}").into())
    }

    /// Calls a tool and returns its result.
    pub fn call(&mut self, tool: &str, arguments: Value) -> Built<Value> {
        let mut params = json!({"name": tool});
        params["arguments"] = arguments;
        self.request("tools/call", params)
    }

    /// Calls a tool and returns its structured content: the v1 envelope.
    pub fn envelope(&mut self, tool: &str, arguments: Value) -> Built<Value> {
        let result = self.call(tool, arguments)?;
        check_text_copy(&result)?;
        Ok(result["structuredContent"].clone())
    }

    /// Closes the server's input and waits for it to exit.
    pub fn close(mut self) -> Built<ExitStatus> {
        drop(self.stdin.take());
        let deadline = Instant::now() + ANSWER_BOUND;
        loop {
            if let Some(status) = self.child.try_wait()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                return Err("the server did not exit after its input closed".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

impl Drop for McpClient {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A tool result's first content block is the text copy of its structured
/// content (ADR 0039 section 4).
pub fn check_text_copy(result: &Value) -> Built<()> {
    let text = result["content"][0]["text"]
        .as_str()
        .ok_or("the first content block is not text")?;
    let copy: Value = serde_json::from_str(text)?;
    if copy == result["structuredContent"] {
        Ok(())
    } else {
        Err(format!("the text copy differs from the structured content: {result}").into())
    }
}

/// Runs `vsift --session-root <root> <arguments>` with the same isolated
/// environment as the server, and returns its whole v1 envelope.
pub fn cli_envelope(root: &Path, user: &Path, arguments: &[&str]) -> Built<Value> {
    let output = Command::new(env!("CARGO_BIN_EXE_vsift"))
        .env("LOCALAPPDATA", user)
        .env("XDG_CONFIG_HOME", user)
        .env("HOME", user)
        .env("PATH", "")
        .arg("--session-root")
        .arg(root)
        .args(arguments)
        .arg("--json")
        .stdin(Stdio::null())
        .output()?;
    Ok(serde_json::from_slice(&output.stdout)?)
}
