//! whisper.cpp CLI adapter for local speech recognition.
//!
//! One chunk is written as a 16 kHz mono WAV file in a VSift-owned work
//! directory and recognized by one supervised `whisper-cli` run with a closed
//! argument list. The run's `-ojf` JSON file is the only output read: stdout
//! and stderr are bounded and ignored, because they carry absolute paths and
//! loader logs rather than results.
//!
//! **One exception, for one number (story Q23).** How sure whisper.cpp was of
//! the language it named is in no output file; it writes it only to stderr. So
//! a run with `-dl`, which names the language and transcribes nothing, has its
//! stderr searched for exactly one line of a pinned form
//! ([`parse_language_detection`]), and only for the build that form was read
//! from ([`WhisperBuildRecognition::ReviewedV1_9_5`]). The captured text stays
//! in memory, bounded, and is dropped at once: no line of it is stored, logged
//! or put in an error, because the others hold absolute paths. Anything
//! unexpected is "cannot tell", never a guess.
//!
//! The JSON is untrusted. It is size-checked
//! before it is read, opened without following links, and reduced to the few
//! fields recognition needs (detected language, segment offsets and text, and
//! token probabilities); the model path and system information it also
//! contains are never parsed into a value, stored or logged.
//!
//! The flags were checked against `whisper-cli --help` of the reviewed v1.9.2
//! build; the relevant help lines are recorded in
//! `crates/vsift-infrastructure/tests/fixtures/whisper-1.9.2/help-flags.txt`.
//! For the re-pin to v1.9.5 the command line's source (`examples/cli/cli.cpp`)
//! was compared with v1.9.2's: no flag the adapter passes, no default and no
//! line of the `-ojf` writer changed, so the v1.9.2 fixtures still describe the
//! output. `-et` (`--entropy-thold`), passed only on the second decoding of
//! decoding profile `r0-v2` ([`WhisperDecoding::AfterALoop`]), is not in that
//! recorded help: it was checked in the source of both tags on 2026-12-05
//! (`examples/cli/cli.cpp` parses it with `std::stof` into `entropy_thold`,
//! default 2.40; `src/whisper.cpp` fails a pass longer than 32 tokens whose last
//! 32 tokens have an entropy under it, and decodes that pass again at the next
//! temperature). The same decoding passes `-bs 1` after the first list's
//! `-bs 5`: the command line parses its arguments in order into one set of
//! parameters, so the later value is the one used (checked in the same source),
//! and a beam size of one or less selects greedy decoding. v1.9.5 adds exit status 3 (model file missing) and 11 (an input or
//! output file failed), which the adapter reads like any other non-zero exit.
//! Translation (`-tr`) is never requested: evidence stays in the spoken language.
//!
//! `--prompt`, passed only when the person gave terms (ADR 0040), was checked
//! in the v1.9.5 source on 2026-12-16: `examples/cli/cli.cpp` takes the next
//! argument as its value whatever it starts with (`ARGV_NEXT`), and
//! `src/whisper.cpp` keeps at most 223 prompt tokens. The prompt conditions a
//! chunk's first pass; it is replaced by the chunk's own decoded text in later
//! passes, and dropped at a fallback temperature of 0.5 or more, so it is a
//! hint rather than a constraint (L-303).

use std::{
    error::Error,
    ffi::OsString,
    fmt, io,
    io::{Read, Write},
    num::{NonZeroU16, NonZeroUsize},
    path::{Path, PathBuf},
    time::Duration,
};

use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use serde::Deserialize;
use vsift_application::{
    AsrCancellation, DecodingPass, RecognizerIdentity, SpeechPcm, SpeechRecognitionError,
    SpeechRecognizer,
};
use vsift_domain::{
    AsrDecodingProfile, AsrModel, AsrProvider, AsrProviderBuild, ChunkTime, CueText,
    DetectionProbability, DetectionReading, GivenLanguage, LanguageTag, PlannedChunk, PromptTerms,
    ProviderChunkOutput, ProviderSegment, ProviderToken, ProviderTokenKind, ReviewedAsrModel,
    SPEECH_SAMPLE_RATE, Sha256Hex, SpokenLanguage, TranscriptRejection,
};

use crate::{
    HostIsolation, ProcessCancellation, ProcessError, ProcessOutcome, ProcessRequest,
    ProcessRequestError, ProcessSupervisor, ProcessWorkingDirectory, SupervisorPolicy,
    TerminationReason, TrustedExecutable, WhisperBuildRecognition, expected_whisper_model,
    identify_whisper_build, whisper_build::hash_file_bounded, whisper_build::hex,
    whisper_model_profile,
};

/// Retained standard output of one run; whisper prints its transcript there,
/// which the adapter ignores in favour of the JSON file.
pub const WHISPER_STDOUT_LIMIT: usize = 256 * 1024;
/// Retained standard error of one run; loader and progress logs, ignored.
pub const WHISPER_STDERR_LIMIT: usize = 64 * 1024;
/// Deadline for recognizing one chunk of at most thirty seconds on a CPU with
/// `base`; a slower reviewed model gets it scaled by its pace
/// ([`whisper_chunk_deadline`]), so every model keeps `base`'s margin over its
/// measured speed (about fifteen times).
pub const WHISPER_CHUNK_DEADLINE: Duration = Duration::from_secs(120);

/// The deadline for one chunk recognised with `model`:
/// [`WHISPER_CHUNK_DEADLINE`] scaled from `base`'s pace to `model`'s, rounded
/// up to the whole second (about 374 s for `small`, 483 s for `small_q5_1`).
#[must_use]
pub fn whisper_chunk_deadline(model: ReviewedAsrModel) -> Duration {
    Duration::from_secs(model.pace().scale(
        WHISPER_CHUNK_DEADLINE.as_secs(),
        ReviewedAsrModel::Base.pace(),
    ))
}
/// Largest whisper model file the adapter will hash for provenance.
pub const MAX_WHISPER_MODEL_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Bounds on one chunk's `-ojf` JSON output.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WhisperOutputLimits {
    /// Largest output file, checked before it is read.
    pub max_bytes: u64,
    /// Most segments.
    pub max_segments: usize,
    /// Most tokens in one segment.
    pub max_tokens: usize,
}

impl WhisperOutputLimits {
    /// R0 bounds: 4 MiB, 256 segments, 512 tokens per segment. Thirty seconds
    /// of speech is a few dozen segments and well under 100 KiB of JSON.
    pub const R0: Self = Self {
        max_bytes: 4 * 1024 * 1024,
        max_segments: vsift_domain::MAX_PROVIDER_SEGMENTS,
        max_tokens: vsift_domain::MAX_PROVIDER_TOKENS,
    };
}

/// Why a whisper `-ojf` JSON document was rejected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WhisperOutputError {
    /// The document exceeds [`WhisperOutputLimits::max_bytes`].
    TooLarge,
    /// The document is not valid UTF-8.
    InvalidUtf8,
    /// The document is not the documented JSON shape.
    Unparseable,
    /// More segments than [`WhisperOutputLimits::max_segments`].
    TooManySegments,
    /// A segment has more tokens than [`WhisperOutputLimits::max_tokens`].
    TooManyTokens,
    /// Segment text contains a control character or exceeds the cue-text bound.
    InvalidText(TranscriptRejection),
}

impl fmt::Display for WhisperOutputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLarge => formatter.write_str("whisper output exceeds its size bound"),
            Self::InvalidUtf8 => formatter.write_str("whisper output is not valid UTF-8"),
            Self::Unparseable => formatter.write_str("whisper output is not the expected JSON"),
            Self::TooManySegments => formatter.write_str("whisper output has too many segments"),
            Self::TooManyTokens => formatter.write_str("whisper segment has too many tokens"),
            Self::InvalidText(rejection) => {
                write!(formatter, "whisper segment text was rejected ({rejection})")
            }
        }
    }
}

impl Error for WhisperOutputError {}

#[derive(Deserialize)]
struct RawOutput {
    result: Option<RawResult>,
    transcription: Vec<RawSegment>,
}

#[derive(Deserialize)]
struct RawResult {
    language: Option<String>,
}

#[derive(Deserialize)]
struct RawSegment {
    offsets: RawOffsets,
    text: String,
    #[serde(default)]
    tokens: Vec<RawToken>,
}

#[derive(Deserialize)]
struct RawOffsets {
    from: u64,
    to: u64,
}

#[derive(Deserialize)]
struct RawToken {
    text: String,
    p: f64,
}

/// Parses one chunk's whisper `-ojf` JSON under `limits`.
///
/// Only `result.language`, `transcription[].offsets.{from,to}` (milliseconds
/// relative to the chunk's first sample), `transcription[].text` and
/// `transcription[].tokens[].{text,p}` are read; every other field, including
/// the model path and system information, is skipped without being retained.
/// Token text is used only to tell special tokens from text tokens. Segment
/// text is trimmed and must pass the cue-text rules; whitespace-only text
/// becomes `None`. Probabilities are passed through for the domain to judge.
///
/// # Errors
///
/// Returns the first [`WhisperOutputError`]; parsing never partially succeeds.
pub fn parse_whisper_full_json(
    bytes: &[u8],
    limits: WhisperOutputLimits,
) -> Result<ProviderChunkOutput, WhisperOutputError> {
    if u64::try_from(bytes.len()).map_or(true, |length| length > limits.max_bytes) {
        return Err(WhisperOutputError::TooLarge);
    }
    std::str::from_utf8(bytes).map_err(|_| WhisperOutputError::InvalidUtf8)?;
    let raw: RawOutput =
        serde_json::from_slice(bytes).map_err(|_| WhisperOutputError::Unparseable)?;
    if raw.transcription.len() > limits.max_segments {
        return Err(WhisperOutputError::TooManySegments);
    }
    let mut segments = Vec::with_capacity(raw.transcription.len());
    for segment in raw.transcription {
        if segment.tokens.len() > limits.max_tokens {
            return Err(WhisperOutputError::TooManyTokens);
        }
        let trimmed = segment.text.trim();
        let text = if trimmed.is_empty() {
            None
        } else {
            Some(
                CueText::new(trimmed.to_owned(), trimmed.to_owned())
                    .map_err(WhisperOutputError::InvalidText)?,
            )
        };
        segments.push(ProviderSegment {
            start: ChunkTime::from_millis(segment.offsets.from)
                .ok_or(WhisperOutputError::Unparseable)?,
            end: ChunkTime::from_millis(segment.offsets.to)
                .ok_or(WhisperOutputError::Unparseable)?,
            text,
            tokens: segment
                .tokens
                .into_iter()
                .map(|token| ProviderToken {
                    kind: ProviderTokenKind::classify(&token.text),
                    probability: token.p,
                })
                .collect(),
        });
    }
    Ok(ProviderChunkOutput {
        language: raw
            .result
            .and_then(|result| result.language)
            .and_then(|tag| LanguageTag::parse(tag).ok()),
        segments,
    })
}

/// Encodes mono 16 kHz signed 16-bit samples as a canonical 44-byte-header WAV.
///
/// # Errors
///
/// Returns [`WhisperError::AudioTooLong`] when the data size does not fit a
/// WAV header; speech chunks are at most thirty seconds, far below it.
pub fn encode_speech_wav(samples: &[i16]) -> Result<Vec<u8>, WhisperError> {
    let data_bytes = samples
        .len()
        .checked_mul(2)
        .and_then(|bytes| u32::try_from(bytes).ok())
        .ok_or(WhisperError::AudioTooLong)?;
    let riff_bytes = data_bytes
        .checked_add(36)
        .ok_or(WhisperError::AudioTooLong)?;
    let mut wav = Vec::with_capacity(samples.len() * 2 + 44);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_bytes.to_le_bytes());
    wav.extend_from_slice(b"WAVEfmt ");
    wav.extend_from_slice(&16_u32.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&1_u16.to_le_bytes());
    wav.extend_from_slice(&SPEECH_SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(SPEECH_SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2_u16.to_le_bytes());
    wav.extend_from_slice(&16_u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());
    for sample in samples {
        wav.extend_from_slice(&sample.to_le_bytes());
    }
    Ok(wav)
}

/// Why one whisper run could not produce usable output.
#[derive(Debug)]
pub enum WhisperError {
    /// The model path is not an absolute, existing regular file.
    InvalidModel,
    /// The chunk's audio does not fit a WAV file.
    AudioTooLong,
    /// A chunk file from an earlier run is still in the work directory.
    StaleChunkFile,
    /// The work directory or a chunk file could not be used.
    Workspace(io::Error),
    /// The provider request could not be validated.
    Request(ProcessRequestError),
    /// The provider process could not be supervised.
    Process(ProcessError),
    /// The run exceeded its deadline.
    Deadline,
    /// The run was cancelled.
    Cancelled,
    /// The provider wrote more than its output bound.
    OutputLimit,
    /// The provider exited unsuccessfully or wrote no JSON output.
    ProviderFailed,
    /// The provider was ended by a signal or an operating-system crash status
    /// rather than exiting; running out of memory is the usual cause.
    AbnormalTermination,
    /// The JSON output was rejected.
    Output(WhisperOutputError),
}

impl fmt::Display for WhisperError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidModel => "whisper model file is invalid",
            Self::AudioTooLong => "speech chunk is too long for a WAV file",
            Self::StaleChunkFile => "a stale whisper chunk file is in the work directory",
            Self::Workspace(_) => "whisper work directory could not be used",
            Self::Request(_) => "whisper request is invalid",
            Self::Process(_) => "whisper process could not run",
            Self::Deadline => "whisper exceeded its chunk deadline",
            Self::Cancelled => "whisper was cancelled",
            Self::OutputLimit => "whisper exceeded its output bound",
            Self::ProviderFailed => "whisper did not complete",
            Self::AbnormalTermination => "whisper terminated abnormally",
            Self::Output(_) => "whisper output was rejected",
        })
    }
}

impl Error for WhisperError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Workspace(error) => Some(error),
            Self::Request(error) => Some(error),
            Self::Process(error) => Some(error),
            Self::Output(error) => Some(error),
            _ => None,
        }
    }
}

impl From<&WhisperError> for SpeechRecognitionError {
    fn from(error: &WhisperError) -> Self {
        match error {
            WhisperError::InvalidModel => Self::ModelUnavailable,
            WhisperError::Deadline => Self::Deadline,
            WhisperError::Cancelled => Self::Cancelled,
            WhisperError::OutputLimit
            | WhisperError::AudioTooLong
            | WhisperError::Output(
                WhisperOutputError::TooLarge
                | WhisperOutputError::TooManySegments
                | WhisperOutputError::TooManyTokens,
            ) => Self::ResourceLimit,
            WhisperError::ProviderFailed => Self::ProviderFailed,
            WhisperError::AbnormalTermination => Self::AbnormalTermination,
            WhisperError::Output(
                WhisperOutputError::InvalidUtf8
                | WhisperOutputError::Unparseable
                | WhisperOutputError::InvalidText(_),
            ) => Self::UnparseableOutput,
            WhisperError::StaleChunkFile | WhisperError::Workspace(_) => Self::Workspace,
            WhisperError::Request(_) | WhisperError::Process(_) => Self::Io,
        }
    }
}

/// A whisper.cpp CLI with a fixed model and decoding profile.
#[derive(Clone, Debug)]
pub struct WhisperCli {
    executable: TrustedExecutable,
    model: PathBuf,
    threads: NonZeroU16,
    host_isolation: HostIsolation,
    output_limits: WhisperOutputLimits,
    chunk_deadline: Duration,
    prompt_terms: Option<PromptTerms>,
    given_language: Option<GivenLanguage>,
}

impl WhisperCli {
    /// Selects a trusted executable and a model file for the R0 decoding profile.
    ///
    /// # Errors
    ///
    /// Returns [`WhisperError::InvalidModel`] unless `model` is an absolute
    /// path to an existing regular file; it is canonicalized so the provider
    /// is always given one exact file. Each chunk's deadline follows the model
    /// the file is expected to be ([`expected_whisper_model`]), judged by its
    /// size now; the run's identification still decides whether it runs.
    pub fn new(
        executable: TrustedExecutable,
        model: &Path,
        threads: NonZeroU16,
        host_isolation: HostIsolation,
    ) -> Result<Self, WhisperError> {
        if !model.is_absolute() {
            return Err(WhisperError::InvalidModel);
        }
        let model = std::fs::canonicalize(model).map_err(|_| WhisperError::InvalidModel)?;
        if !std::fs::metadata(&model).is_ok_and(|metadata| metadata.is_file()) {
            return Err(WhisperError::InvalidModel);
        }
        let chunk_deadline = whisper_chunk_deadline(expected_whisper_model(&model));
        Ok(Self {
            executable,
            model,
            threads,
            host_isolation,
            output_limits: WhisperOutputLimits::R0,
            chunk_deadline,
            prompt_terms: None,
            given_language: None,
        })
    }

    /// The same recognizer with tighter bounds on each chunk's JSON output.
    ///
    /// A bound can only be lowered: each value is the smaller of `limits` and
    /// [`WhisperOutputLimits::R0`]. The managed-install compatibility smoke
    /// uses it to apply the reviewed policy's transcript-file limit.
    #[must_use]
    pub fn with_output_limits(mut self, limits: WhisperOutputLimits) -> Self {
        self.output_limits = WhisperOutputLimits {
            max_bytes: limits.max_bytes.min(WhisperOutputLimits::R0.max_bytes),
            max_segments: limits
                .max_segments
                .min(WhisperOutputLimits::R0.max_segments),
            max_tokens: limits.max_tokens.min(WhisperOutputLimits::R0.max_tokens),
        };
        self
    }

    /// The same recognizer prompted with the person's terms (ADR 0040), or
    /// without a prompt when `terms` is `None`, as [`WhisperCli::new`] is.
    ///
    /// Only the decoding asked for with the prompt gets it
    /// ([`WhisperDecoding::Prompted`]), the same for every chunk: the terms
    /// joined by [`vsift_domain::PROMPT_SEPARATOR`], at most
    /// [`vsift_domain::MAX_PROMPT_BYTES`] bytes, so it always fits the 223
    /// tokens whisper.cpp keeps for a prompt.
    #[must_use]
    pub fn with_prompt_terms(mut self, terms: Option<PromptTerms>) -> Self {
        self.prompt_terms = terms;
        self
    }

    /// The same recognizer for a run whose language a person gave (story Q23),
    /// or, with `None`, for one that finds its own. It changes no argument: the
    /// run asks for a chunk in that language when it needs one
    /// ([`WhisperCli::argv_in`]). It is part of what recognises, so the
    /// identity names it.
    #[must_use]
    pub const fn with_given_language(mut self, language: Option<GivenLanguage>) -> Self {
        self.given_language = language;
        self
    }

    /// The person's terms, if any.
    #[must_use]
    pub const fn prompt_terms(&self) -> Option<&PromptTerms> {
        self.prompt_terms.as_ref()
    }

    /// The closed argument list for one decoding of a chunk (decoding profile
    /// `r0-v2`, [`AsrDecodingProfile::CURRENT`]).
    ///
    /// The first decoding's list is `r0-v1`'s, unchanged.
    ///
    /// `-ojf` writes `<output_base>.json` with token probabilities; `-np`
    /// suppresses progress output; `-l auto` detects the spoken language and
    /// never translates; `-p 1 -bs 5 -bo 5` is one processor with beam search
    /// 5 and best-of 5; `-sns` suppresses non-speech tokens; `-ng` keeps
    /// recognition on the CPU so results do not depend on a GPU driver.
    ///
    /// [`WhisperDecoding::Prompted`] is the first list and, with the person's
    /// terms ([`WhisperCli::with_prompt_terms`]), `--prompt` and the prompt as
    /// one argument at its end (ADR 0040). No other decoding has the prompt. The command line reads the argument after `--prompt` as its
    /// value whatever it starts with, so a term that starts with `-` is not
    /// taken for a flag (`examples/cli/cli.cpp` of v1.9.5, `ARGV_NEXT`).
    /// `--carry-initial-prompt` is never passed: the prompt conditions a
    /// chunk's first pass and is then replaced by the chunk's own text.
    ///
    /// The second decoding, [`WhisperDecoding::AfterALoop`], adds
    /// [`SECOND_DECODING_ARGUMENTS`]; the enum says when it runs.
    #[must_use]
    pub fn argv(
        &self,
        decoding: WhisperDecoding,
        chunk_wav: &Path,
        output_base: &Path,
    ) -> Vec<OsString> {
        self.argv_in(None, decoding, chunk_wav, output_base)
    }

    /// [`WhisperCli::argv`] with `-l` naming `language` instead of `auto`: the
    /// same list otherwise, so a chunk decoded again in the run's language
    /// differs in that alone (decoding profile `r0-v3`, story Q23). The value
    /// is one of whisper.cpp's own codes, never text from outside.
    #[must_use]
    pub fn argv_in(
        &self,
        language: Option<SpokenLanguage>,
        decoding: WhisperDecoding,
        chunk_wav: &Path,
        output_base: &Path,
    ) -> Vec<OsString> {
        let language = language.map_or("auto", SpokenLanguage::code);
        let mut arguments: Vec<OsString> = Vec::with_capacity(22);
        arguments.push("-m".into());
        arguments.push(self.model.clone().into_os_string());
        arguments.push("-f".into());
        arguments.push(chunk_wav.as_os_str().to_owned());
        arguments.push("-of".into());
        arguments.push(output_base.as_os_str().to_owned());
        for flag in ["-ojf", "-np", "-l", language, "-t"] {
            arguments.push(flag.into());
        }
        arguments.push(self.threads.get().to_string().into());
        for flag in ["-p", "1", "-bs", "5", "-bo", "5", "-sns", "-ng"] {
            arguments.push(flag.into());
        }
        if decoding == WhisperDecoding::Prompted
            && let Some(terms) = &self.prompt_terms
        {
            arguments.push(WHISPER_PROMPT_FLAG.into());
            arguments.push(terms.prompt().into());
        }
        if decoding == WhisperDecoding::AfterALoop {
            for flag in SECOND_DECODING_ARGUMENTS {
                arguments.push(flag.into());
            }
        }
        arguments
    }

    /// The closed argument list that asks only for a chunk's language: `-dl`
    /// stops after naming it. `-np` is left out, because it silences the one
    /// line that is read; no output file is asked for, and none is written.
    #[must_use]
    pub fn argv_for_detection(&self, chunk_wav: &Path) -> Vec<OsString> {
        let mut arguments: Vec<OsString> = Vec::with_capacity(10);
        arguments.push("-m".into());
        arguments.push(self.model.clone().into_os_string());
        arguments.push("-f".into());
        arguments.push(chunk_wav.as_os_str().to_owned());
        arguments.push("-dl".into());
        arguments.push("-t".into());
        arguments.push(self.threads.get().to_string().into());
        for flag in ["-p", "1", "-ng"] {
            arguments.push(flag.into());
        }
        arguments
    }

    /// Asks how sure whisper.cpp is that one chunk's samples are in `heard`.
    ///
    /// [`DetectionReading::Unreadable`] for any build but the reviewed one, for
    /// a run that did not end well, and for output that does not say it in the
    /// one form that is read ([`parse_language_detection`]).
    ///
    /// # Errors
    ///
    /// Returns a typed [`WhisperError`] when the chunk's file or the process
    /// could not be handled at all, or the run was cancelled.
    pub async fn detect_language(
        &self,
        heard: SpokenLanguage,
        workspace: &ProcessWorkingDirectory,
        index: u32,
        samples: &[i16],
        cancellation: ProcessCancellation,
    ) -> Result<DetectionReading, WhisperError> {
        let reviewed = identify_whisper_build(&self.executable)
            .await
            .is_ok_and(|build| build.recognition() == WhisperBuildRecognition::ReviewedV1_9_5);
        if !reviewed {
            return Ok(DetectionReading::Unreadable);
        }
        let wav_name = format!("chunk-{index:05}.wav");
        let directory = Dir::open_ambient_dir(workspace.path(), cap_std::ambient_authority())
            .map_err(WhisperError::Workspace)?;
        write_new_file(&directory, &wav_name, &encode_speech_wav(samples)?)?;
        let outcome = self
            .run(
                self.argv_for_detection(&workspace.path().join(&wav_name)),
                cancellation,
            )
            .await;
        let _ = directory.remove_file(&wav_name);
        let stderr = match outcome {
            Ok(outcome) => outcome.stderr,
            Err(WhisperError::ProviderFailed | WhisperError::OutputLimit) => {
                return Ok(DetectionReading::Unreadable);
            }
            Err(error) => return Err(error),
        };
        if stderr.truncated || !stderr.complete {
            return Ok(DetectionReading::Unreadable);
        }
        Ok(parse_language_detection(&stderr.bytes, heard)
            .map_or(DetectionReading::Unreadable, DetectionReading::Read))
    }

    /// Recognizes one chunk's samples in `workspace` and returns the parsed output.
    ///
    /// `workspace` holds the chunk's files, which whisper.cpp is given by
    /// absolute path; whisper.cpp itself runs in its own folder (#469).
    ///
    /// The chunk's WAV and JSON files are created fresh (an existing file of
    /// either name fails the run rather than being reused) and removed again
    /// whatever the outcome.
    ///
    /// # Errors
    ///
    /// Returns a typed [`WhisperError`] for workspace, process or output failures.
    pub async fn transcribe_chunk(
        &self,
        decoding: WhisperDecoding,
        workspace: &ProcessWorkingDirectory,
        index: u32,
        samples: &[i16],
        cancellation: ProcessCancellation,
    ) -> Result<ProviderChunkOutput, WhisperError> {
        self.transcribe_chunk_in(None, decoding, workspace, index, samples, cancellation)
            .await
    }

    /// [`WhisperCli::transcribe_chunk`] in `language`, or in the one
    /// whisper.cpp names when it is `None`.
    ///
    /// # Errors
    ///
    /// As [`WhisperCli::transcribe_chunk`].
    pub async fn transcribe_chunk_in(
        &self,
        language: Option<SpokenLanguage>,
        decoding: WhisperDecoding,
        workspace: &ProcessWorkingDirectory,
        index: u32,
        samples: &[i16],
        cancellation: ProcessCancellation,
    ) -> Result<ProviderChunkOutput, WhisperError> {
        let stem = format!("chunk-{index:05}");
        let wav_name = format!("{stem}.wav");
        let json_name = format!("{stem}.json");
        let directory = Dir::open_ambient_dir(workspace.path(), cap_std::ambient_authority())
            .map_err(WhisperError::Workspace)?;
        if directory.symlink_metadata(&json_name).is_ok() {
            return Err(WhisperError::StaleChunkFile);
        }
        write_new_file(&directory, &wav_name, &encode_speech_wav(samples)?)?;
        // The chunk files are named by absolute paths: whisper.cpp runs in
        // its own folder (see `run`).
        let arguments = self.argv_in(
            language,
            decoding,
            &workspace.path().join(&wav_name),
            &workspace.path().join(&stem),
        );
        let result = match self.run(arguments, cancellation).await {
            Ok(_) => read_bounded_output(&directory, &json_name, self.output_limits.max_bytes)
                .and_then(|bytes| {
                    parse_whisper_full_json(&bytes, self.output_limits)
                        .map_err(WhisperError::Output)
                }),
            Err(error) => Err(error),
        };
        // Only the two names this call created are removed; a failed removal
        // leaves them for the next run to refuse as stale rather than reuse.
        let _ = directory.remove_file(&wav_name);
        let _ = directory.remove_file(&json_name);
        result
    }

    /// Runs whisper.cpp once with `arguments` and returns what it left when it
    /// ended successfully; any other end is a typed error.
    async fn run(
        &self,
        arguments: Vec<OsString>,
        cancellation: ProcessCancellation,
    ) -> Result<ProcessOutcome, WhisperError> {
        // whisper.cpp runs in its own folder, because Windows starts no process in a folder
        // longer than 258 characters and a session's work folder can be
        // (#469, `ProcessWorkingDirectory::of_executable`).
        let cwd = ProcessWorkingDirectory::of_executable(&self.executable)
            .map_err(WhisperError::Request)?;
        let request = ProcessRequest::new(self.executable.clone(), cwd, self.chunk_deadline)
            .map_err(WhisperError::Request)?
            .with_arguments(arguments);
        let stdout = NonZeroUsize::new(WHISPER_STDOUT_LIMIT).unwrap_or(NonZeroUsize::MIN);
        let stderr = NonZeroUsize::new(WHISPER_STDERR_LIMIT).unwrap_or(NonZeroUsize::MIN);
        let supervisor = ProcessSupervisor::new(
            SupervisorPolicy::default().with_stream_limits(stdout, stderr),
            self.host_isolation,
        );
        let outcome = supervisor
            .run(request, cancellation)
            .await
            .map_err(|error| match error {
                ProcessError::CancelledBeforeSpawn | ProcessError::CancelledDuringStart => {
                    WhisperError::Cancelled
                }
                other => WhisperError::Process(other),
            })?;
        match outcome.termination {
            TerminationReason::Exited if outcome.status.success() => Ok(outcome),
            TerminationReason::Exited if ended_abnormally(outcome.status) => {
                Err(WhisperError::AbnormalTermination)
            }
            TerminationReason::Exited => Err(WhisperError::ProviderFailed),
            TerminationReason::Deadline => Err(WhisperError::Deadline),
            TerminationReason::Cancelled => Err(WhisperError::Cancelled),
            TerminationReason::OutputLimit(_) => Err(WhisperError::OutputLimit),
        }
    }

    /// Canonical path of the selected model.
    #[must_use]
    pub fn model(&self) -> &Path {
        &self.model
    }

    /// The selected executable.
    #[must_use]
    pub const fn executable(&self) -> &TrustedExecutable {
        &self.executable
    }

    /// Recognizer threads.
    #[must_use]
    pub const fn threads(&self) -> NonZeroU16 {
        self.threads
    }

    /// Identifies the provider build and model as they are now, from their
    /// bytes: the executable's SHA-256, the model's size and SHA-256 compared
    /// with the reviewed pinned models (its profile), the decoding profile and
    /// the threads.
    ///
    /// The model is hashed in full (the base model is about 148 MB, about
    /// 0.3 s in a release build). A run calls this before its first chunk and
    /// after every chunk the recogniser answered, so that no answer of a
    /// swapped model is kept or checkpointed (#361); a recognition of a 30 s
    /// chunk takes seconds, so the hash adds a few per cent.
    ///
    /// # Errors
    ///
    /// Returns [`SpeechRecognitionError::Io`] when the executable cannot be
    /// identified and [`SpeechRecognitionError::ModelUnavailable`] when the
    /// model cannot be read within [`MAX_WHISPER_MODEL_BYTES`].
    pub async fn recognizer_identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        let build = identify_whisper_build(&self.executable)
            .await
            .map_err(|_| SpeechRecognitionError::Io)?;
        let (bytes, sha256) = hash_file_bounded(&self.model, MAX_WHISPER_MODEL_BYTES)
            .await
            .map_err(|_| SpeechRecognitionError::ModelUnavailable)?;
        let profile = whisper_model_profile(bytes, sha256);
        Ok(RecognizerIdentity {
            provider: AsrProviderBuild::new(
                AsrProvider::WhisperCpp,
                Sha256Hex::parse(build.sha256_hex()).map_err(|_| SpeechRecognitionError::Io)?,
            ),
            model: AsrModel::new(
                profile,
                Sha256Hex::parse(hex(&sha256)).map_err(|_| SpeechRecognitionError::Io)?,
            ),
            decoding: AsrDecodingProfile::CURRENT,
            threads: self.threads,
            prompt_terms: self.prompt_terms.clone(),
            given_language: self.given_language,
        })
    }
}

/// Whether a process that was not stopped by the supervisor ended without
/// exiting normally: killed by a signal on Unix (the out-of-memory killer
/// sends `SIGKILL`), or with an NTSTATUS error code on Windows (such as
/// `STATUS_NO_MEMORY` or an access violation), which an exit call never
/// produces for whisper-cli.
#[cfg(unix)]
pub(crate) fn ended_abnormally(status: std::process::ExitStatus) -> bool {
    status.code().is_none()
}

/// See the Unix variant.
#[cfg(windows)]
pub(crate) fn ended_abnormally(status: std::process::ExitStatus) -> bool {
    const NTSTATUS_ERROR: u32 = 0xC000_0000;
    status
        .code()
        .is_some_and(|code| code.cast_unsigned() >= NTSTATUS_ERROR)
}

fn write_new_file(directory: &Dir, name: &str, bytes: &[u8]) -> Result<(), WhisperError> {
    let mut options = OpenOptions::new();
    options
        .write(true)
        .create_new(true)
        .follow(FollowSymlinks::No);
    let mut file = directory
        .open_with(name, &options)
        .map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => WhisperError::StaleChunkFile,
            _ => WhisperError::Workspace(error),
        })?;
    file.write_all(bytes).map_err(WhisperError::Workspace)?;
    file.flush().map_err(WhisperError::Workspace)
}

/// Reads a provider output file after checking its size, never following a link.
fn read_bounded_output(
    directory: &Dir,
    name: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, WhisperError> {
    let mut options = OpenOptions::new();
    options.read(true).follow(FollowSymlinks::No);
    let file = directory
        .open_with(name, &options)
        .map_err(|_| WhisperError::ProviderFailed)?;
    let metadata = file.metadata().map_err(WhisperError::Workspace)?;
    if !metadata.is_file() {
        return Err(WhisperError::ProviderFailed);
    }
    if metadata.len() > max_bytes {
        return Err(WhisperError::Output(WhisperOutputError::TooLarge));
    }
    let mut bytes = Vec::new();
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(WhisperError::Workspace)?;
    if u64::try_from(bytes.len()).map_or(true, |length| length > max_bytes) {
        return Err(WhisperError::Output(WhisperOutputError::TooLarge));
    }
    Ok(bytes)
}

/// What whisper.cpp v1.9.5 writes to stderr before the language it named.
const DETECTION_LINE_START: &str = "whisper_full_with_state: auto-detected language: ";

/// Reads how sure whisper.cpp was that a chunk is in `heard` from the stderr of
/// a run with `-dl`, or `None` when it does not say so plainly.
///
/// The line is `whisper_full_with_state: auto-detected language: en (p =
/// 0.987654)`: `src/whisper.cpp` of v1.9.5 prints it with `%f`, so six
/// decimals. There must be exactly one that starts like it, it must be exactly
/// of that form, name `heard`, and hold a value from zero to one; every other
/// line is skipped without being kept.
#[must_use]
pub fn parse_language_detection(
    stderr: &[u8],
    heard: SpokenLanguage,
) -> Option<DetectionProbability> {
    let mut lines = stderr
        .split(|byte| *byte == b'\n')
        .filter_map(|line| line.strip_prefix(DETECTION_LINE_START.as_bytes()));
    let (Some(line), None) = (lines.next(), lines.next()) else {
        return None;
    };
    let line = std::str::from_utf8(line.strip_suffix(b"\r").unwrap_or(line)).ok()?;
    let (language, value) = line.strip_suffix(')')?.split_once(" (p = ")?;
    if SpokenLanguage::parse(language)? != heard {
        return None;
    }
    let (whole, decimals) = value.split_once('.')?;
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if whole.len() != 1 || decimals.len() != 6 || !digits(whole) || !digits(decimals) {
        return None;
    }
    let whole: u32 = whole.parse().ok()?;
    let decimals: u32 = decimals.parse().ok()?;
    DetectionProbability::from_millionths(whole * 1_000_000 + decimals)
}

/// Which decoding of a chunk whisper.cpp is asked for (decoding profile
/// `r0-v2`, #678).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WhisperDecoding {
    /// The chunk's first decoding, with `r0-v1`'s argument list.
    First,
    /// The one further decoding of a chunk whose first answer the reading rule
    /// flags as a loop ([`vsift_domain::ChunkLoops`]); the application keeps
    /// whichever answer that rule prefers.
    AfterALoop,
    /// The one further decoding of a chunk in a run with the person's terms,
    /// with them as the prompt (ADR 0040); the application keeps it only when
    /// it lost none of the first answer's words (L-328).
    Prompted,
}

/// What the second decoding adds to the first's arguments: `-et 2.80 -bs 1`.
///
/// whisper.cpp fails a pass longer than 32 tokens whose last 32 tokens have an
/// entropy under `-et`, and decodes it again at the next temperature (0.2, 0.4,
/// and so on to 1.0, sampling the best of five). Its default of 2.40 misses a
/// short sentence written again and again in one pass: each copy carries its own
/// timestamp tokens, and they differ, which can hold the entropy just above
/// 2.40. 2.80 is meant to catch such a pass, while 32 tokens of ordinary speech, mostly
/// distinct, stay well above it. `-bs 1` replaces the first list's beam of five
/// with greedy decoding at temperature 0: beam search keeps the likeliest
/// sequence, and on crowd noise that is often the loop itself. Of the four
/// candidates measured on 2026-12-05 (P14 run 47582206280, counts only), this
/// one left no chunk-level loop in the real rally recording that loops most
/// and was the cheapest of the two that came closest; ADR 0017's `r0-v2` note
/// has the figures. It is passed only on a chunk already flagged, so no other
/// chunk decodes differently. Sampling at a higher temperature is seeded:
/// whisper.cpp seeds each decoder's generator with its index on every call, and
/// each chunk is its own process, so the same chunk gives the same answer on
/// the same system (every candidate gave the same answer twice in that run).
pub const SECOND_DECODING_ARGUMENTS: [&str; 4] = ["-et", "2.80", "-bs", "1"];

/// The flag that gives whisper.cpp the person's terms as its initial prompt
/// (ADR 0040); the prompt follows it as one argument.
pub const WHISPER_PROMPT_FLAG: &str = "--prompt";

/// The [`SpeechRecognizer`] port over one whisper.cpp CLI and work directory.
#[derive(Clone, Debug)]
pub struct WhisperSpeechRecognizer {
    cli: WhisperCli,
    workspace: ProcessWorkingDirectory,
    cancellation: ProcessCancellation,
}

impl WhisperSpeechRecognizer {
    /// Recognizes chunks with `cli`, writing chunk files only in `workspace`.
    ///
    /// The workspace must be a private, VSift-owned directory: chunk audio is
    /// user media.
    #[must_use]
    pub const fn new(
        cli: WhisperCli,
        workspace: ProcessWorkingDirectory,
        cancellation: ProcessCancellation,
    ) -> Self {
        Self {
            cli,
            workspace,
            cancellation,
        }
    }
}

impl SpeechRecognizer for WhisperSpeechRecognizer {
    async fn identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        self.cli.recognizer_identity().await
    }

    async fn recognize(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
        self.decode(None, WhisperDecoding::First, chunk, pcm).await
    }

    async fn recognize_again(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        self.decode(None, WhisperDecoding::AfterALoop, chunk, pcm)
            .await
            .map(Some)
    }

    async fn language_reading(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        heard: SpokenLanguage,
    ) -> Result<DetectionReading, SpeechRecognitionError> {
        self.cli
            .detect_language(
                heard,
                &self.workspace,
                chunk.index(),
                &pcm.samples,
                self.cancellation.clone(),
            )
            .await
            .map_err(|error| SpeechRecognitionError::from(&error))
    }

    async fn recognize_in(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: SpokenLanguage,
        pass: DecodingPass,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        let decoding = match pass {
            DecodingPass::First => WhisperDecoding::First,
            DecodingPass::AfterALoop => WhisperDecoding::AfterALoop,
        };
        self.decode(Some(language), decoding, chunk, pcm)
            .await
            .map(Some)
    }

    async fn recognize_prompted(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: Option<SpokenLanguage>,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        if self.cli.prompt_terms().is_none() {
            return Ok(None);
        }
        self.decode(language, WhisperDecoding::Prompted, chunk, pcm)
            .await
            .map(Some)
    }
}

impl WhisperSpeechRecognizer {
    async fn decode(
        &self,
        language: Option<SpokenLanguage>,
        decoding: WhisperDecoding,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
        self.cli
            .transcribe_chunk_in(
                language,
                decoding,
                &self.workspace,
                chunk.index(),
                &pcm.samples,
                self.cancellation.clone(),
            )
            .await
            .map_err(|error| SpeechRecognitionError::from(&error))
    }
}

impl AsrCancellation for ProcessCancellation {
    fn is_cancelled(&self) -> bool {
        Self::is_cancelled(self)
    }
}

impl vsift_application::StageCancellation for ProcessCancellation {
    fn is_cancelled(&self) -> bool {
        Self::is_cancelled(self)
    }
}
