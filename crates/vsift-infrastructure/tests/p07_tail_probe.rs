//! Opt-in synthetic tail probe (story Q19, P1): what whisper.cpp writes at the
//! end of a recording that stops inside speech.
//!
//! A recording's last chunk is shorter than its 30 s window. When speech is
//! cut off there, whisper.cpp can end its last segment past the decoded audio,
//! leave it empty, or write a pass with no timestamp at all; the domain rejects each
//! of those, and the words are listed as unplaced rather than kept (ADR 0017,
//! note of 2026-12-15; known limit L-300). Which of those whisper.cpp actually
//! produces, how far a closed tail runs on past the audio (the allowance a
//! later change would raise), and whether a silent tail stays empty, can only
//! be measured on the real recogniser. This probe measures it; it asserts
//! nothing about the recogniser's answer and fails only when the chain itself
//! fails.
//!
//! It builds its clips on the runner from the committed utterance
//! `fixtures/corpus/generated/speech/F01-utterance.wav`, with the media tool on
//! `PATH`, so nothing is fetched for them:
//!
//! - **cut:** the utterance ends 0.8 s after the recording's end, so the
//!   recording stops inside it;
//! - **speech control:** the utterance ends 0.5 s before the recording's end;
//! - **silent control:** the utterance ends 3.5 s before the recording's end,
//!   and the rest is digital silence, where no fix may add words.
//!
//! The utterance is about 4.2 s long, so for the 6 s final chunk the silent
//! control's utterance starts before the final chunk's window, and that chunk
//! starts inside it: what the recogniser writes there is a cut-at-the-start,
//! not only a silent tail. Every result records where its utterance lies
//! (`utterance_from_us`, `utterance_to_us`) and whether it starts inside the
//! final window, so the reading can set such clips apart.
//!
//! Each variant is built for a final chunk of 6.0, 12.0, 20.0, 27.5, 29.6 and
//! 30.0 s (a recording of 25 s plus that, so the run has two chunks), in two
//! containers: MP4 with AAC at 16 kHz and a millisecond video timescale, and
//! MP4 with AAC at 44.1 kHz and a 90,000 video timescale, whose end lies off
//! the 62.5 microsecond sample grid.
//!
//! Only the final chunk is decoded and recognised, through the same adapters a
//! run uses, and checked by the domain's `validate_chunk_output`. The report
//! keeps times only: each raw segment's chunk-relative start and end and
//! whether it holds a letter or digit, never its text, and what the domain
//! kept, rejected (with the kind and chunk, as a run records them) and listed.
//!
//! ```console
//! VSIFT_TEST_WHISPER_CLI=<absolute whisper-cli path>
//! VSIFT_TEST_WHISPER_MODEL=<absolute ggml-base.bin path>
//! VSIFT_TEST_WHISPER_MODEL_SMALL=<absolute ggml-small.bin path>   # optional
//! cargo test --release -p vsift-infrastructure --locked --test p07_tail_probe -- --ignored --nocapture
//! ```
//!
//! The report is written to `.vsift/e2e-runs/p07-tail-probe-<run>/report.json`.
//! The `P07 local ASR` workflow runs it when dispatched with `tail_probe`.

use std::{
    env,
    error::Error,
    ffi::OsStr,
    fs,
    num::NonZeroU16,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde_json::{Value, json};
use vsift_application::{
    InitializeSessionStorage, InitializeSessionStorageRequest, SpeechAudioSource, SpeechRecognizer,
    whole_file_source_segment,
};
use vsift_domain::{
    ChunkPlan, DurabilityRequirement, MediaSelection, OperationId, SessionId, decoded_audio_range,
    plan_chunks, validate_chunk_output,
};
use vsift_infrastructure::{
    BoundSource, ExecutableResolver, FfmpegMedia, FfmpegSpeechAudio, FilesystemSessionStore,
    HostIsolation, MediaProviderConformance, ProcessCancellation, ProcessWorkingDirectory,
    SourceSnapshot, TrustedExecutable, WhisperCli, WhisperSpeechRecognizer,
};

type Probed<T> = Result<T, Box<dyn Error>>;

/// The final chunk lengths the diagnosis named, in microseconds.
const FINAL_CHUNK_US: [u64; 6] = [
    6_000_000, 12_000_000, 20_000_000, 27_500_000, 29_600_000, 30_000_000,
];

/// Where the run's second chunk starts under the R0 plan.
const SECOND_CHUNK_START_US: u64 = 25_000_000;

/// How each clip's utterance ends relative to the recording's end.
#[derive(Clone, Copy)]
enum Variant {
    /// The recording stops 0.8 s before the utterance ends.
    Cut,
    /// The utterance ends 0.5 s before the recording does.
    SpeechControl,
    /// The utterance ends 3.5 s before the recording does; silence follows.
    SilentControl,
}

impl Variant {
    const ALL: [Self; 3] = [Self::Cut, Self::SpeechControl, Self::SilentControl];

    const fn label(self) -> &'static str {
        match self {
            Self::Cut => "cut",
            Self::SpeechControl => "speech_control",
            Self::SilentControl => "silent_control",
        }
    }

    /// Where the utterance ends, given the recording's length.
    const fn utterance_end_us(self, length_us: u64) -> u64 {
        match self {
            Self::Cut => length_us + 800_000,
            Self::SpeechControl => length_us - 500_000,
            Self::SilentControl => length_us - 3_500_000,
        }
    }
}

/// The two containers the diagnosis named.
#[derive(Clone, Copy)]
enum Container {
    /// AAC at 16 kHz, video timescale 1,000.
    Aac16kMillisecond,
    /// AAC at 44.1 kHz, video timescale 90,000.
    Aac44kTimescale90k,
}

impl Container {
    const ALL: [Self; 2] = [Self::Aac16kMillisecond, Self::Aac44kTimescale90k];

    const fn label(self) -> &'static str {
        match self {
            Self::Aac16kMillisecond => "mp4_aac16k_ts1000",
            Self::Aac44kTimescale90k => "mp4_aac44k_ts90000",
        }
    }

    const fn sample_rate(self) -> &'static str {
        match self {
            Self::Aac16kMillisecond => "16000",
            Self::Aac44kTimescale90k => "44100",
        }
    }

    const fn timescale(self) -> &'static str {
        match self {
            Self::Aac16kMillisecond => "1000",
            Self::Aac44kTimescale90k => "90000",
        }
    }
}

struct OwnedRoot(PathBuf);

impl Drop for OwnedRoot {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| name.starts_with("vsift-p07-tail-"))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

fn repository(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn required_path(name: &str) -> Probed<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| format!("set {name} to an absolute path").into())
}

fn optional_path(name: &str) -> Option<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn seconds(micros: u64) -> String {
    format!("{:.6}", Duration::from_micros(micros).as_secs_f64())
}

/// Duration of a 16-bit PCM WAV from its header: data bytes over byte rate.
fn wav_duration_us(path: &Path) -> Probed<u64> {
    let bytes = fs::read(path)?;
    let field = |at: usize| -> Probed<u32> {
        Ok(u32::from_le_bytes(
            bytes
                .get(at..at + 4)
                .ok_or("short WAV header")?
                .try_into()?,
        ))
    };
    let byte_rate = u64::from(field(28)?);
    let mut offset = 12_usize;
    while offset + 8 <= bytes.len() {
        let size = u64::from(field(offset + 4)?);
        if bytes.get(offset..offset + 4) == Some(b"data".as_slice()) {
            return Ok(size * 1_000_000 / byte_rate.max(1));
        }
        offset += 8 + usize::try_from(size)?;
    }
    Err("WAV has no data chunk".into())
}

/// Builds one clip: black video of `length_us` and the utterance placed so it
/// ends where `variant` says, cut at the recording's end. Returns where the
/// utterance starts, in whole milliseconds as the media tool delays it.
fn build_clip(
    ffmpeg: &Path,
    utterance: &Path,
    utterance_us: u64,
    length_us: u64,
    variant: Variant,
    container: Container,
    clip: &Path,
) -> Probed<u64> {
    let start_us = variant
        .utterance_end_us(length_us)
        .checked_sub(utterance_us)
        .ok_or("the utterance is longer than the recording before it")?;
    let delay_ms = start_us / 1_000;
    let length = seconds(length_us);
    let filter = format!(
        "[1:a]aresample={rate},adelay={delay_ms}:all=1,apad[speech]",
        rate = container.sample_rate()
    );
    let arguments: Vec<String> = vec![
        "-hide_banner".into(),
        "-nostdin".into(),
        "-y".into(),
        "-f".into(),
        "lavfi".into(),
        "-i".into(),
        format!("color=c=black:s=320x240:r=10:d={length}"),
        "-i".into(),
        utterance.to_string_lossy().into_owned(),
        "-filter_complex".into(),
        filter,
        "-map".into(),
        "0:v".into(),
        "-map".into(),
        "[speech]".into(),
        "-c:v".into(),
        "mpeg4".into(),
        "-pix_fmt".into(),
        "yuv420p".into(),
        "-video_track_timescale".into(),
        container.timescale().into(),
        "-c:a".into(),
        "aac".into(),
        "-ar".into(),
        container.sample_rate().into(),
        "-t".into(),
        length,
        clip.to_string_lossy().into_owned(),
    ];
    let status = Command::new(ffmpeg)
        .args(&arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(format!("the media tool could not build {}", clip.display()).into());
    }
    Ok(delay_ms * 1_000)
}

fn has_words(text: &str) -> bool {
    text.chars().any(char::is_alphanumeric)
}

#[tokio::test]
#[ignore = "requires VSIFT_TEST_WHISPER_CLI, VSIFT_TEST_WHISPER_MODEL (optionally VSIFT_TEST_WHISPER_MODEL_SMALL) and FFmpeg/FFprobe on PATH; use --release"]
#[allow(clippy::too_many_lines)] // One measurement loop, reported as it runs.
async fn what_the_recogniser_writes_where_a_recording_stops_inside_speech() -> Probed<()> {
    let whisper = required_path("VSIFT_TEST_WHISPER_CLI")?;
    let mut models = vec![("base", required_path("VSIFT_TEST_WHISPER_MODEL")?)];
    if let Some(small) = optional_path("VSIFT_TEST_WHISPER_MODEL_SMALL") {
        models.push(("small", small));
    }
    let resolver = ExecutableResolver::from_current_path();
    let ffmpeg = resolver.resolve(OsStr::new("ffmpeg"))?;
    let ffprobe = resolver.resolve(OsStr::new("ffprobe"))?;
    let utterance = repository("fixtures/corpus/generated/speech/F01-utterance.wav");
    let utterance_us = wav_duration_us(&utterance)?;

    let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let root =
        OwnedRoot(env::temp_dir().join(format!("vsift-p07-tail-{}-{stamp}", std::process::id())));
    let clips = root.0.join("clips");
    let workspace_path = root.0.join("asr-work");
    fs::create_dir_all(&clips)?;
    fs::create_dir_all(&workspace_path)?;
    let store_root = root.0.join("sessions");
    let store = FilesystemSessionStore::provision_default(&store_root)?;
    let session_id = SessionId::parse("ses_0123456789abcdef")?;
    InitializeSessionStorage::new(store)
        .execute(InitializeSessionStorageRequest::new(
            session_id.clone(),
            OperationId::parse("op_0123456789abcdef")?,
            DurabilityRequirement::Ephemeral,
        ))
        .await?;
    let store = FilesystemSessionStore::open_existing(&store_root)?;
    let media = FfmpegMedia::new(
        MediaProviderConformance::r0(ffmpeg.clone(), ffprobe),
        HostIsolation::ProcessOnly,
        &store,
    );

    let mut built = Vec::new();
    for final_us in FINAL_CHUNK_US {
        let length_us = SECOND_CHUNK_START_US + final_us;
        for variant in Variant::ALL {
            for container in Container::ALL {
                let clip = clips.join(format!(
                    "tail-{final_us}-{}-{}.mp4",
                    variant.label(),
                    container.label()
                ));
                let utterance_from_us = build_clip(
                    ffmpeg.path(),
                    &utterance,
                    utterance_us,
                    length_us,
                    variant,
                    container,
                    &clip,
                )?;
                built.push((
                    final_us,
                    length_us,
                    variant,
                    container,
                    clip,
                    utterance_from_us,
                ));
            }
        }
    }

    let mut results = Vec::new();
    let mut operation = 1_u64;
    for (model_label, model) in &models {
        let recognizer = WhisperSpeechRecognizer::new(
            WhisperCli::new(
                TrustedExecutable::explicit(whisper.clone())?,
                model,
                NonZeroU16::new(4).ok_or("zero")?,
                HostIsolation::ProcessOnly,
            )?,
            ProcessWorkingDirectory::new(&workspace_path)?,
            ProcessCancellation::new(),
        );
        for (final_us, length_us, variant, container, clip, utterance_from_us) in &built {
            let bound = BoundSource::bind(SourceSnapshot::stage(
                &store,
                &session_id,
                &OperationId::parse(format!("op_{operation:016x}"))?,
                clip,
            )?)?;
            operation += 1;
            let description = media.probe(&bound, ProcessCancellation::new()).await?;
            let source = whole_file_source_segment(bound.snapshot().id(), description.duration)?;
            let chunks = plan_chunks(source.id(), source.range(), ChunkPlan::R0)?;
            let last = chunks.last().ok_or("no chunk planned")?;
            let audio_source = FfmpegSpeechAudio::new(
                &media,
                &bound,
                &description,
                MediaSelection {
                    video: Some(0),
                    audio: Some(1),
                },
                ProcessCancellation::new(),
            );
            let pcm = audio_source.speech_pcm(last).await?;
            drop(audio_source);
            let audio = decoded_audio_range(pcm.actual_start, pcm.samples.len())
                .ok_or("the final chunk decoded no audio")?;
            let output = recognizer.recognize(last, &pcm).await?;
            let raw: Vec<Value> = output
                .segments
                .iter()
                .map(|segment| {
                    json!({
                        "start_us": segment.start.as_micros(),
                        "end_us": segment.end.as_micros(),
                        "has_words": segment
                            .text
                            .as_ref()
                            .is_some_and(|text| has_words(text.text())),
                    })
                })
                .collect();
            let validated = match validate_chunk_output(last, audio, source.range(), output) {
                Ok(chunk) => json!({
                    "kept": chunk
                        .segments()
                        .iter()
                        .map(|segment| json!({
                            "from_us": segment.range().start().as_micros(),
                            "to_us": segment.range().end().as_micros(),
                            "provider_start_us": segment.provider_start().as_micros(),
                            "provider_end_us": segment.provider_end().as_micros(),
                        }))
                        .collect::<Vec<_>>(),
                    "rejected": chunk
                        .warnings()
                        .rejected_segments()
                        .iter()
                        .map(|rejection| json!({
                            "chunk_ordinal": rejection.chunk_ordinal().get(),
                            "kind": rejection.kind().identifier(),
                            "count": rejection.count().get(),
                        }))
                        .collect::<Vec<_>>(),
                    "unplaced": chunk
                        .unplaced()
                        .iter()
                        .map(|range| json!({
                            "from_us": range.start().as_micros(),
                            "to_us": range.end().as_micros(),
                        }))
                        .collect::<Vec<_>>(),
                }),
                Err(error) => json!({ "unusable": format!("{error:?}") }),
            };
            let result = json!({
                "model": model_label,
                "final_chunk_us": final_us,
                "recording_us": length_us,
                "variant": variant.label(),
                "container": container.label(),
                "source_end_us": source.range().end().as_micros(),
                "chunk_window_start_us": last.window().start().as_micros(),
                "utterance_from_us": utterance_from_us,
                "utterance_to_us": utterance_from_us + utterance_us,
                "utterance_starts_in_final_window":
                    *utterance_from_us >= last.window().start().as_micros(),
                "audio_from_us": audio.start().as_micros(),
                "audio_to_us": audio.end().as_micros(),
                "raw_segments": raw,
                "validated": validated,
            });
            println!("{result}");
            results.push(result);
            drop(bound);
        }
    }

    let run = env::var("GITHUB_RUN_ID").unwrap_or_else(|_| format!("local-{stamp}"));
    let report_dir = repository(".vsift/e2e-runs").join(format!("p07-tail-probe-{run}"));
    fs::create_dir_all(&report_dir)?;
    fs::write(
        report_dir.join("report.json"),
        serde_json::to_vec_pretty(&json!({
            "probe": "q19-p1-synthetic-tail",
            "utterance_us": utterance_us,
            "results": results,
        }))?,
    )?;
    if fs::read_dir(&workspace_path)?.next().is_some() {
        return Err("chunk files were left in the work directory".into());
    }
    Ok(())
}
