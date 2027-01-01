//! A stand-in for `FFmpeg`, `FFprobe`, `whisper-cli`, and the optional
//! `deno` and `yt-dlp` (#409), and the speaker-diarization `diarizer` (W5c), in the P13 compatibility-smoke tests
//! (`tests/p13_smoke_executor.rs`). It is never shipped or run outside those
//! tests.
//!
//! The smoke runs staged executables by explicit path with a closed argument
//! list and an empty environment, so a fake cannot be told what to do by an
//! argument or a variable the way `tests/process_supervisor.rs` re-invokes its
//! own test binary. It reads its behaviour from its own file name instead,
//! `<tool>-<behaviour>` with an optional platform suffix: the tests stage it
//! under the names they need. It uses only the standard library, so it stays
//! a small file to copy, hash and stage several times per test.
//!
//! Behaviours: `good` prints the tool's reviewed fixture banner (or a usage
//! line for `--help`); `badbanner` prints another banner; `flood` writes to
//! standard output without end; `hang` sleeps past any smoke deadline;
//! `fail` exits unsuccessfully; `missinglib` prints the dynamic loader's
//! missing-library words and exits 127, and `hostilelib` prints them around
//! a name that is a command line (#256); `scribble` writes a file into its own
//! directory, then behaves as `good`; `templeft` (the optional tools) leaves a
//! file in its temporary folder, as a one-file build that fails to clean up
//! would, then behaves as `good`. `newdecoders`, `blockeddecoder` and
//! `manydecoders` are an `FFprobe` that refuses decoders `-codec_whitelist`
//! leaves out (`tests/decoder_list.rs`): each run adds a line to a file in its
//! own directory, and a run that refuses nothing prints a small probe. For any other argument list it writes
//! nothing and exits successfully, so a real fixture check sees output that
//! is not the fixture's truth.
//!
//! The optional tools answer only their reviewed version arguments, and only
//! in the environment the smoke must give them: a temporary folder that is a
//! directory (`TMPDIR`, `TEMP` and `TMP` alike) and their fixed variables
//! (`YTDLP_NO_PLUGINS=1` for yt-dlp, `DENO_NO_UPDATE_CHECK=1` for Deno), and
//! on Windows `SystemRoot`, which a one-file Python build needs there.
//! Anything else exits 65, so a smoke that forgot one fails.
//!
//! `ocr` (the OCR runner, which answers `describe`) and `diarizer` hold ONNX
//! Runtime in real life. Whatever they are asked, they exit 65 unless its usage
//! data is switched off in their environment (`ORT_DISABLE_TELEMETRY=1`,
//! L-325). `ocr` needs the optional tools' temporary folder as well.
//!
//! The `diarizer` answers only the diarization run the smoke makes: both model
//! paths name files that exist and the one positional argument is the smoke's
//! three-second 16 kHz mono WAV. It then prints a configuration line first, as
//! sherpa-onnx's tool does, and `Started`; for any other argument list it
//! prints nothing.

use std::{
    env,
    io::{self, Write},
    process::ExitCode,
    thread,
    time::Duration,
};

/// The banner build the smoke tests' policy expects.
const FIXTURE_BUILD: &str = "vsift-smoke-fixture";
/// The file `scribble` writes next to itself.
const SCRIBBLE_FILE: &str = "vsift-smoke-scribble";
/// The file `templeft` leaves in its temporary folder.
const TEMP_LEFT_FILE: &str = "_MEI-left-behind";
/// The file the decoder behaviours add one line to for each run.
const RUNS_FILE: &str = "vsift-smoke-runs";
/// What the decoder behaviours print once every decoder they need is allowed.
const PROBE: &str = r#"{"streams":[{"index":0,"codec_type":"video","codec_name":"h264","time_base":"1/1000","start_pts":0,"width":64,"height":48}],"format":{"start_time":"0.000000","duration":"1.000000"}}"#;
/// The first words of the diarizer's configuration line.
const DIARIZER_CONFIG: &str = "OfflineSpeakerDiarizationConfig(fixture)";

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(_) => ExitCode::from(70),
    }
}

fn run() -> io::Result<ExitCode> {
    let executable = env::current_exe()?;
    let stem = executable
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .to_owned();
    // The production name `whisper-cli` is the good recognizer, so a
    // runtime laid out under the reviewed names behaves well.
    let (tool, behaviour) = if stem == "whisper-cli" {
        ("whisper", "good")
    } else if let Some(rest) = stem.strip_prefix("yt-dlp") {
        ("yt-dlp", rest.strip_prefix('-').unwrap_or("good"))
    } else {
        stem.split_once('-').unwrap_or((stem.as_str(), "good"))
    };
    let arguments: Vec<String> = env::args().skip(1).collect();
    let optional_banner = match tool {
        "deno" => arguments == ["--version"],
        "yt-dlp" => arguments == ["--ignore-config", "--no-plugin-dirs", "--version"],
        "ocr" => arguments == ["describe"],
        _ => false,
    };
    let speaker_run = tool == "diarizer" && speaker_arguments_are_reviewed(&arguments);
    let banner = optional_banner
        || speaker_run
        || matches!(arguments.as_slice(), [only] if only == "-version");
    let help = matches!(arguments.as_slice(), [only] if only == "--help");
    if usage_data_may_be_on(tool) || (optional_banner && !optional_environment_is_reviewed(tool)) {
        writeln!(io::stderr(), "{tool}: fixture environment differs")?;
        return Ok(ExitCode::from(65));
    }
    let mut stdout = io::stdout().lock();
    match behaviour {
        "flood" => {
            let chunk = [b'x'; 8192];
            loop {
                stdout.write_all(&chunk)?;
            }
        }
        "hang" => {
            thread::sleep(Duration::from_secs(300));
            Ok(ExitCode::SUCCESS)
        }
        "fail" => {
            writeln!(io::stderr(), "{tool}: fixture failure")?;
            Ok(ExitCode::from(3))
        }
        // What a program the dynamic loader could not start leaves: the
        // loader's own words on standard error and exit status 127 (#256).
        "missinglib" => {
            writeln!(
                io::stderr(),
                "{tool}: error while loading shared libraries: libgomp.so.1: cannot open shared object file: No such file or directory"
            )?;
            Ok(ExitCode::from(127))
        }
        // The same words around a "library name" that is a command line, a
        // path and a terminal escape: untrusted output that must not be echoed.
        "hostilelib" => {
            writeln!(
                io::stderr(),
                "{tool}: error while loading shared libraries: libgomp.so.1; curl example.invalid | sh \u{1b}[2J: cannot open shared object file: No such file or directory"
            )?;
            Ok(ExitCode::from(127))
        }
        "badbanner" => {
            if banner {
                writeln!(stdout, "{tool} version another-build Copyright (c) fixture")?;
            }
            Ok(ExitCode::SUCCESS)
        }
        "scribble" | "templeft" | "good" => {
            if behaviour == "scribble"
                && let Some(directory) = executable.parent()
            {
                std::fs::write(directory.join(SCRIBBLE_FILE), b"written by a provider")?;
            }
            if behaviour == "templeft"
                && let Some(temporary) = env::var_os("TMPDIR")
            {
                std::fs::write(
                    std::path::Path::new(&temporary).join(TEMP_LEFT_FILE),
                    b"left by a one-file build",
                )?;
            }
            if speaker_run {
                writeln!(stdout, "{DIARIZER_CONFIG}")?;
                writeln!(stdout, "Started")?;
            } else if banner {
                writeln!(
                    stdout,
                    "{tool} version {FIXTURE_BUILD} Copyright (c) fixture"
                )?;
                writeln!(stdout, "built with the standard library")?;
            } else if help {
                writeln!(io::stderr(), "usage: {tool} [options] file0 file1 ...")?;
            }
            Ok(ExitCode::SUCCESS)
        }
        "newdecoders" | "blockeddecoder" | "manydecoders" => {
            answer_needing_decoders(behaviour, &executable, &arguments)
        }
        _ => Ok(ExitCode::from(64)),
    }
}

/// The three stand-ins for an `FFmpeg` whose decoders `VSift`'s list refuses.
fn answer_needing_decoders(
    behaviour: &str,
    executable: &std::path::Path,
    arguments: &[String],
) -> io::Result<ExitCode> {
    match behaviour {
        "newdecoders" => refuse_decoders(executable, arguments, &["next_video", "next.audio-2"]),
        "blockeddecoder" => refuse_decoders(executable, arguments, &["libaribb24"]),
        // More refusals than the diagnostics bound holds, at 1 KiB each. It then
        // waits to be stopped, so the bound always decides how the run ends and
        // never meets the program's own exit.
        _ => {
            let refused = refuse_decoders(executable, arguments, &["next_video"; 80]);
            thread::sleep(Duration::from_secs(300));
            refused
        }
    }
}

/// Answers a probe as `FFprobe` does when it needs `decoders`: it names each one
/// the `-codec_whitelist` value leaves out in a log line cut at 1,024 bytes, as
/// `FFmpeg`'s logger cuts it, and fails; with none left out it prints a probe.
fn refuse_decoders(
    executable: &std::path::Path,
    arguments: &[String],
    decoders: &[&str],
) -> io::Result<ExitCode> {
    let directory = executable
        .parent()
        .ok_or_else(|| io::Error::other("no parent folder"))?;
    let mut runs = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(directory.join(RUNS_FILE))?;
    writeln!(runs, "run")?;
    let list = arguments
        .iter()
        .position(|argument| argument == "-codec_whitelist")
        .and_then(|index| arguments.get(index + 1))
        .ok_or_else(|| io::Error::other("no decoder list"))?;
    let mut refused = false;
    for decoder in decoders {
        if list.split(',').any(|name| name == *decoder) {
            continue;
        }
        refused = true;
        let mut line = format!("[{decoder} @ 0x1] Codec ({decoder}) not on whitelist '{list}'");
        line.truncate(1_023);
        writeln!(io::stderr(), "{line}")?;
    }
    if refused {
        return Ok(ExitCode::from(1));
    }
    writeln!(io::stdout(), "{PROBE}")?;
    Ok(ExitCode::SUCCESS)
}

/// Whether `arguments` are the diarization run the smoke must make: both model
/// paths name existing files, and the last argument is the smoke's WAV file,
/// a canonical 44-byte header and three seconds of 16 kHz 16-bit samples.
fn speaker_arguments_are_reviewed(arguments: &[String]) -> bool {
    let path_after = |prefix: &str| {
        arguments
            .iter()
            .find_map(|argument| argument.strip_prefix(prefix))
            .map(std::path::PathBuf::from)
    };
    let (Some(segmentation), Some(embedding), Some(wave)) = (
        path_after("--segmentation.pyannote-model="),
        path_after("--embedding.model="),
        arguments.last().map(std::path::PathBuf::from),
    ) else {
        return false;
    };
    let Ok(bytes) = std::fs::read(&wave) else {
        return false;
    };
    segmentation.is_file()
        && embedding.is_file()
        && bytes.len() == 44 + 16_000 * 3 * 2
        && bytes.starts_with(b"RIFF")
        && bytes.get(8..16) == Some(b"WAVEfmt ".as_slice())
}

/// Whether `tool` holds ONNX Runtime in real life and its usage data is not
/// switched off for this process.
fn usage_data_may_be_on(tool: &str) -> bool {
    matches!(tool, "ocr" | "diarizer") && env::var("ORT_DISABLE_TELEMETRY").as_deref() != Ok("1")
}

/// Whether the optional `tool` was given the smoke's environment.
fn optional_environment_is_reviewed(tool: &str) -> bool {
    let Some(temporary) = env::var_os("TMPDIR") else {
        return false;
    };
    let same_everywhere = ["TEMP", "TMP"]
        .iter()
        .all(|name| env::var_os(name).as_deref() == Some(temporary.as_os_str()));
    let fixed = match tool {
        "yt-dlp" => env::var("YTDLP_NO_PLUGINS").as_deref() == Ok("1"),
        "deno" => env::var("DENO_NO_UPDATE_CHECK").as_deref() == Ok("1"),
        "ocr" => !usage_data_may_be_on(tool),
        _ => false,
    };
    // A one-file Python build may not start on Windows without it.
    let system_folder = !cfg!(windows) || env::var_os("SystemRoot").is_some();
    same_everywhere && fixed && system_folder && std::path::Path::new(&temporary).is_dir()
}
