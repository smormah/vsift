//! Every place where `VSift` starts a program, and whether that program holds
//! ONNX Runtime. A start that is added, moved or loses its switch fails here;
//! that the switch arrives in the started program is shown by
//! `tests/onnx_runtime_environment.rs` and `tests/p13_smoke_executor.rs`.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// What a source file's starts may run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Program {
    /// A program with ONNX Runtime beside or inside it: each start goes
    /// through `without_onnx_usage_data`.
    HoldsOnnxRuntime,
    /// `FFmpeg`, whisper.cpp, yt-dlp, Deno or `VSift` itself: no ONNX Runtime.
    Other,
    /// The supervisor's own spawn, which runs the requests made elsewhere.
    Supervisor,
}

/// Every source file of the shipped crates that starts a program, with the
/// number of its starts. **Before you add a line: does the program hold ONNX
/// Runtime?** Then it is `HoldsOnnxRuntime`, and its request goes through
/// `without_onnx_usage_data` (L-325).
const STARTS: [(&str, usize, Program); 11] = [
    (
        "vsift-infrastructure/src/detached_runner.rs",
        1,
        Program::Other,
    ),
    (
        "vsift-infrastructure/src/ffmpeg_media.rs",
        1,
        Program::Other,
    ),
    (
        "vsift-infrastructure/src/managed_smoke.rs",
        1,
        Program::HoldsOnnxRuntime,
    ),
    (
        "vsift-infrastructure/src/ocr_runner.rs",
        1,
        Program::HoldsOnnxRuntime,
    ),
    (
        "vsift-infrastructure/src/page_acquisition.rs",
        2,
        Program::Other,
    ),
    (
        "vsift-infrastructure/src/process_dependency_probe.rs",
        1,
        Program::Other,
    ),
    (
        "vsift-infrastructure/src/process_supervisor.rs",
        1,
        Program::Supervisor,
    ),
    (
        "vsift-infrastructure/src/sherpa_diarizer.rs",
        1,
        Program::HoldsOnnxRuntime,
    ),
    (
        "vsift-infrastructure/src/user_online_tool.rs",
        1,
        Program::Other,
    ),
    ("vsift-infrastructure/src/whisper_cli.rs", 1, Program::Other),
    ("vsift-mcp/src/child.rs", 1, Program::Other),
];

/// The two ways a program is started: a supervised request, or the standard
/// library's or tokio's own command.
const START_WORDS: [&str; 2] = ["ProcessRequest::new(", "Command::new("];
const SWITCH: &str = "without_onnx_usage_data";

fn rust_files(directory: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(directory)? {
        let path = entry?.path();
        let stem = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_default();
        let is_test = stem == "tests" || stem.ends_with("_tests");
        if is_test {
            continue;
        }
        if path.is_dir() {
            rust_files(&path, found)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
    Ok(())
}

/// The part of a file that ships: without its comments and its inline test
/// modules, wherever they stand. The format check keeps a top-level module's
/// closing brace alone at the start of its line.
fn shipped(source: &str) -> String {
    let mut kept = Vec::new();
    let mut lines = source.lines().peekable();
    while let Some(line) = lines.next() {
        let tests = line.starts_with("#[cfg(test)]") || line.starts_with("#[cfg(all(test,");
        if tests
            && lines
                .peek()
                .is_some_and(|next| next.starts_with("mod ") && next.ends_with('{'))
        {
            for skipped in lines.by_ref() {
                if skipped == "}" {
                    break;
                }
            }
        } else if !line.trim_start().starts_with("//") {
            kept.push(line);
        }
    }
    kept.join("\n")
}

#[test]
fn a_start_after_a_test_module_is_still_seen() {
    let source = "// Command::new(\n#[cfg(test)]\nmod folder;\n#[cfg(all(test, unix))]\nmod tests {\n    fn it() {\n        Command::new(a)\n    }\n}\nfn real() {\n    Command::new(b)\n}\n";
    let text = shipped(source);
    assert_eq!(text.matches("Command::new(").count(), 1);
    assert!(text.contains("Command::new(b)"));
}

#[test]
fn every_start_of_a_program_is_listed_and_switches_usage_data_off_where_onnx_runtime_is_held()
-> Result<(), Box<dyn std::error::Error>> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("the crate has no parent folder")?;
    let mut files = Vec::new();
    for entry in fs::read_dir(crates)? {
        let sources = entry?.path().join("src");
        if sources.is_dir() {
            rust_files(&sources, &mut files)?;
        }
    }
    let mut found = Vec::new();
    for file in files {
        let text = shipped(&fs::read_to_string(&file)?);
        let starts: usize = START_WORDS
            .iter()
            .map(|word| text.matches(word).count())
            .sum();
        if starts > 0 {
            let name = file
                .strip_prefix(crates)?
                .to_string_lossy()
                .replace('\\', "/");
            found.push((name, starts, text.matches(SWITCH).count()));
        }
    }
    found.sort();
    let listed: Vec<(String, usize, usize)> = STARTS
        .iter()
        .map(|(name, starts, program)| {
            // One import, and one use for each start.
            let switches = match program {
                Program::HoldsOnnxRuntime => starts + 1,
                Program::Other | Program::Supervisor => 0,
            };
            ((*name).to_owned(), *starts, switches)
        })
        .collect();
    assert_eq!(
        found, listed,
        "(file, starts, uses of `{SWITCH}`): a start of a program was added, moved or changed. \
         If the program holds ONNX Runtime, its request goes through `{SWITCH}`; then update STARTS"
    );
    Ok(())
}
