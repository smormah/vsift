//! A stand-in for `vsift-ocr-runner` in the OCR adapter's tests (`tests/ocr_runner.rs`).
//! It is never shipped or run outside those tests.
//!
//! `VSift` runs the runner with a closed argument list and an empty environment,
//! so the stand-in reads its behaviour from its own file name,
//! `ocr-<behaviour>`, as the smoke fixture does. It uses only the standard
//! library.
//!
//! Whatever its behaviour, it does nothing and exits 65 unless ONNX Runtime's
//! usage data is switched off in its environment, as it must be at every start
//! of the real runner (L-325).
//!
//! Behaviours:
//! - `good`: `describe` answers protocol 1 with fixed digests; `read` reads each
//!   image's size from its PNG header and writes one line per image whose text
//!   is the file's bytes after the header, as UTF-8 (the tests choose them);
//! - `garbage`: writes text that is not the protocol;
//! - `hang`: sleeps past any deadline;
//! - `nomodel`: exits 4, the runner's "model unavailable";
//! - `crash`: aborts, as a crashed or killed runner ends;
//! - `liar`: answers for one image fewer than it was given;
//! - `drift`: describes itself as `good` does, but its `read` greeting names
//!   another detection model, as a runner whose model changed between the two
//!   runs would;
//! - `carry`: speaks protocol 2 as runner 0.2.0 does: `read` takes an optional
//!   `--carry <file>` before the images, and an image whose text equals a
//!   carried line's text takes that line's reading (`reused_from` names it),
//!   so the tests see what `VSift` handed over. With `--reuse similar` before
//!   that, an image whose text differs from the image before it only in its last
//!   character takes that image's text, as a changed digit can be missed.

use std::{
    env, fs,
    io::{self, Write},
    process::ExitCode,
    thread,
    time::Duration,
};

/// The greeting of the build `describe` reports: runtime `f…`, models `d…` and `e…`.
const HELLO: &str = r#"{"record":"runner","protocol":1,"runner_version":"0.1.0","runtime_version":"1.31.0","runtime_sha256":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","detector_sha256":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd","recognizer_sha256":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}"#;
/// The greeting of a run whose detection model changed after `describe`.
const DRIFTED: &str = r#"{"record":"runner","protocol":1,"runner_version":"0.1.0","runtime_version":"1.31.0","runtime_sha256":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","detector_sha256":"0000000000000000000000000000000000000000000000000000000000000000","recognizer_sha256":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}"#;
/// The greeting of the protocol 2 build.
const HELLO_TWO: &str = r#"{"record":"runner","protocol":2,"runner_version":"0.2.0","runtime_version":"1.31.0","runtime_sha256":"ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff","detector_sha256":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd","recognizer_sha256":"eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee"}"#;
/// Bytes of a PNG signature and its `IHDR` chunk up to the end of the height.
const HEADER: usize = 24;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(_) => ExitCode::from(70),
    }
}

fn run() -> io::Result<ExitCode> {
    if env::var("ORT_DISABLE_TELEMETRY").as_deref() != Ok("1") {
        writeln!(io::stderr(), "ocr: usage data is not switched off")?;
        return Ok(ExitCode::from(65));
    }
    let executable = env::current_exe()?;
    let stem = executable
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    let behaviour = stem.strip_prefix("ocr-").unwrap_or("good").to_owned();
    let arguments: Vec<String> = env::args().skip(1).collect();
    let mut stdout = io::stdout().lock();
    match behaviour.as_str() {
        "garbage" => {
            writeln!(stdout, "this is not the runner protocol")?;
            return Ok(ExitCode::SUCCESS);
        }
        "hang" => {
            thread::sleep(Duration::from_secs(600));
            return Ok(ExitCode::SUCCESS);
        }
        "nomodel" => return Ok(ExitCode::from(4)),
        "crash" => std::process::abort(),
        _ => {}
    }
    match arguments.first().map(String::as_str) {
        Some("describe") => {
            let (protocol, version) = if behaviour == "carry" {
                (2, "0.2.0")
            } else {
                (1, "0.1.0")
            };
            writeln!(
                stdout,
                r#"{{"record":"describe","protocol":{protocol},"runner_version":"{version}","runtime_version":"1.31.0","runtime_sha256":"{}","profile":"ppocrv5-latin-v1","detector_sha256":"{}","recognizer_sha256":"{}"}}"#,
                "f".repeat(64),
                "d".repeat(64),
                "e".repeat(64)
            )?;
            Ok(ExitCode::SUCCESS)
        }
        Some("read") if behaviour == "carry" => read_carrying(&arguments, &mut stdout),
        Some("read") => {
            let images: Vec<&String> = arguments.iter().skip(5).collect();
            let answered = if behaviour == "liar" {
                images.len().saturating_sub(1)
            } else {
                images.len()
            };
            let greeting = if behaviour == "drift" { DRIFTED } else { HELLO };
            writeln!(stdout, "{greeting}")?;
            for (index, path) in images.iter().take(answered).enumerate() {
                let bytes = fs::read(path)?;
                let (width, height) = size(&bytes);
                let text = String::from_utf8_lossy(bytes.get(HEADER..).unwrap_or_default())
                    .replace(['"', '\\'], "");
                writeln!(
                    stdout,
                    r#"{{"record":"line","image":{index},"x":1,"y":1,"width":10,"height":5,"text":"{text}","text_cut":false,"confidence":0.9}}"#
                )?;
                writeln!(
                    stdout,
                    r#"{{"record":"image","image":{index},"width":{width},"height":{height},"lines":1,"truncated":false}}"#
                )?;
            }
            Ok(ExitCode::SUCCESS)
        }
        _ => Ok(ExitCode::from(2)),
    }
}

/// `read` as protocol 2 with a carry file: each image's one line is its text,
/// taken from the carried line of the same text when there is one.
fn read_carrying(arguments: &[String], stdout: &mut impl Write) -> io::Result<ExitCode> {
    let mut at = 5;
    let similar = arguments.get(at).is_some_and(|flag| flag == "--reuse")
        && arguments.get(at + 1).is_some_and(|rule| rule == "similar");
    if similar {
        at += 2;
    }
    let carried = if arguments.get(at).is_some_and(|flag| flag == "--carry") {
        let file = arguments.get(at + 1).map(fs::read_to_string).transpose()?;
        at += 2;
        carried_lines(&file.unwrap_or_default())
    } else {
        Vec::new()
    };
    writeln!(stdout, "{HELLO_TWO}")?;
    // The last text recognised, and the image it was recognised on.
    let mut shown: Option<(usize, String)> = None;
    for (index, path) in arguments.iter().skip(at).enumerate() {
        let bytes = fs::read(path)?;
        let (width, height) = size(&bytes);
        let text = String::from_utf8_lossy(bytes.get(HEADER..).unwrap_or_default())
            .replace(['"', '\\'], "");
        if let Some((image, earlier)) = &shown
            && similar
            && looks_like(&text, earlier)
        {
            writeln!(
                stdout,
                r#"{{"record":"line","image":{index},"x":1,"y":1,"width":10,"height":5,"text":"{earlier}","text_cut":false,"confidence":0.9,"crop_sha256":"{}","reused_from":{{"image":{image}}},"reuse":"similar"}}"#,
                "9".repeat(64)
            )?;
            writeln!(
                stdout,
                r#"{{"record":"image","image":{index},"width":{width},"height":{height},"lines":1,"truncated":false,"reused_from":null,"lines_similar":1}}"#
            )?;
            continue;
        }
        let (digest, reused_from) = carried
            .iter()
            .position(|(_, carried)| *carried == text)
            .and_then(|line| {
                carried
                    .get(line)
                    .map(|(digest, _)| (digest.clone(), format!(r#"{{"carry":{line}}}"#)))
            })
            .unwrap_or_else(|| ("c".repeat(64), String::from("null")));
        let reuse = if reused_from == "null" {
            "null"
        } else {
            r#""identical""#
        };
        writeln!(
            stdout,
            r#"{{"record":"line","image":{index},"x":1,"y":1,"width":10,"height":5,"text":"{text}","text_cut":false,"confidence":0.9,"crop_sha256":"{digest}","reused_from":{reused_from},"reuse":{reuse}}}"#
        )?;
        writeln!(
            stdout,
            r#"{{"record":"image","image":{index},"width":{width},"height":{height},"lines":1,"truncated":false,"reused_from":null,"lines_similar":0}}"#
        )?;
        shown = Some((index, text));
    }
    Ok(ExitCode::SUCCESS)
}

/// Whether two different texts have all but their last character in common.
fn looks_like(text: &str, earlier: &str) -> bool {
    let start = |text: &str| {
        let mut characters: Vec<char> = text.chars().collect();
        characters.pop();
        characters
    };
    text != earlier && start(text) == start(earlier)
}

/// The digest and text of each line of a carry file, read the plain way the
/// tests write it (no escapes in the text).
fn carried_lines(file: &str) -> Vec<(String, String)> {
    let field = |line: &str, name: &str| {
        let start = line.find(&format!(r#""{name}":""#))? + name.len() + 4;
        let rest = line.get(start..)?;
        Some(rest.get(..rest.find('"')?)?.to_owned())
    };
    file.lines()
        .filter_map(|line| Some((field(line, "crop_sha256")?, field(line, "text")?)))
        .collect()
}

fn size(bytes: &[u8]) -> (u32, u32) {
    let field = |at: usize| {
        bytes
            .get(at..at + 4)
            .and_then(|field| <[u8; 4]>::try_from(field).ok())
            .map_or(0, u32::from_be_bytes)
    };
    (field(16), field(20))
}
