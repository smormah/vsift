//! The OCR runner adapter (ADR 0030): `vsift-ocr-runner` under the process supervisor.
//!
//! `VSift` runs the runner as it runs whisper.cpp: an explicit executable and
//! argument list, never a shell; in the runner's own folder; with a deadline,
//! bounded output and no inherited environment. Frames are handed over as PNG
//! files in a private, VSift-owned folder, created new and removed after the run.
//!
//! The runner's answer is untrusted provider output (SEC-28). It is a stream of
//! JSON lines in protocol 1 ([`parse_runner_output`]), read with every count and
//! length bounded; anything else is [`RunnerOutputError`] and no reading of the
//! batch is kept. Text checks (empty, control characters, length) and region
//! checks against the frame are the application's.
//!
//! **One engine build per index, proven at every read** (RV-2 finding 3). The
//! build is learnt once, from `describe` and the executable's own digest. Each
//! `read` then hashes the executable again before it starts the runner, and the
//! runner's greeting names the runtime and models it hashed itself before
//! loading them; a batch by any other build is refused as
//! [`ScreenTextReadError::BuildChanged`] and nothing of it is kept.
//!
//! **The call's bound holds** (RV-2 finding 4). A runner given a call deadline
//! ([`OcrRunner::with_call_deadline`]) runs each process for at most the time
//! the call has left, and starts none once it has none.

use std::{
    error::Error,
    ffi::OsString,
    fmt, io,
    io::Write,
    num::{NonZeroU16, NonZeroUsize},
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use cap_fs_ext::{FollowSymlinks, OpenOptionsFollowExt};
use cap_std::fs::{Dir, OpenOptions};
use serde::Deserialize;
use vsift_application::{
    EngineLine, EngineReading, ScreenTextImage, ScreenTextReadError, ScreenTextReader,
};
use vsift_domain::{
    LineOrigin, MAX_SCREEN_TEXT_LINES_PER_FRAME, ProviderLabel, ScreenTextProfile,
    ScreenTextProvider, ScreenTextReading, Sha256Hex,
};

use crate::{
    FilesystemSessionStore, HostIsolation, ProcessCancellation, ProcessError, ProcessRequest,
    ProcessSupervisor, ProcessWorkingDirectory, SupervisorPolicy, TerminationReason,
    TrustedExecutable,
    onnx_runtime_environment::without_onnx_usage_data,
    whisper_build::{hash_file_bounded, hex},
};

/// The newest runner protocol this adapter reads. Protocol 2 (runner 0.2.0)
/// adds each line image's SHA-256 and where a reused reading came from, and
/// takes the previous run's last lines with `--carry` (ADR 0030, note of
/// 2026-12-18); protocol 1 (runner 0.1.0) is still read, and reuses nothing.
pub const RUNNER_PROTOCOL: u32 = 2;
/// The oldest runner protocol this adapter reads.
pub const OLDEST_RUNNER_PROTOCOL: u32 = 1;
/// The carry file's name in the hand-over folder.
const CARRY_FILE: &str = "ocr-carry.jsonl";
/// Most images handed to one runner run.
pub const MAX_RUNNER_IMAGES: usize = 8;
/// Largest runner output read from one run: 256 lines of 8 images with long text.
pub const MAX_RUNNER_OUTPUT_BYTES: usize = 4 * 1024 * 1024;
/// Largest runner executable hashed for its identity.
pub const MAX_RUNNER_EXECUTABLE_BYTES: u64 = 256 * 1024 * 1024;
/// Most bytes of one line's text as the runner writes it (the domain bounds characters).
const MAX_LINE_TEXT_BYTES: usize = 4 * 512;
/// Largest region side the runner may report, before the frame check.
const MAX_REGION_SIDE: u32 = 65_536;
const DESCRIBE_DEADLINE: Duration = Duration::from_secs(30);
const READ_BASE_DEADLINE: Duration = Duration::from_secs(30);
const READ_DEADLINE_PER_IMAGE: Duration = Duration::from_secs(20);
const STDERR_LIMIT: usize = 64 * 1024;

/// Why the runner's output was refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RunnerOutputError {
    /// More bytes than [`MAX_RUNNER_OUTPUT_BYTES`].
    TooLarge,
    /// Not UTF-8, not one JSON object a line, or a record of an unknown shape.
    Malformed,
    /// Another protocol version, or no greeting first.
    Protocol,
    /// Records out of order, counts that disagree, or an image left without its end.
    Inconsistent,
    /// More lines or longer text than the bounds allow.
    OverBound,
}

impl fmt::Display for RunnerOutputError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooLarge => "the OCR runner wrote more than its output bound",
            Self::Malformed => "the OCR runner's output is not its JSON-lines protocol",
            Self::Protocol => "the OCR runner speaks another protocol",
            Self::Inconsistent => "the OCR runner's records disagree",
            Self::OverBound => "the OCR runner reported more lines or longer text than allowed",
        })
    }
}

impl Error for RunnerOutputError {}

#[derive(Debug, Deserialize)]
#[serde(tag = "record", rename_all = "snake_case", deny_unknown_fields)]
enum Record {
    Runner {
        protocol: u32,
        runner_version: String,
        runtime_version: String,
        runtime_sha256: String,
        detector_sha256: String,
        recognizer_sha256: String,
    },
    Line {
        image: usize,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        text: String,
        text_cut: bool,
        confidence: f64,
        /// Protocol 2 only.
        #[serde(default)]
        crop_sha256: Option<String>,
        /// Protocol 2 only.
        #[serde(default)]
        reused_from: Option<ReusedFrom>,
        /// Protocol 2 only.
        #[serde(default)]
        reuse: Option<ReuseRule>,
    },
    Image {
        image: usize,
        width: u32,
        height: u32,
        lines: usize,
        truncated: bool,
        /// Protocol 2 only.
        #[serde(default)]
        reused_from: Option<usize>,
        /// Protocol 2 only: the lines that took a reading by the rule `similar`,
        /// also those that have no `line` record.
        #[serde(default)]
        lines_similar: Option<usize>,
    },
    Error {
        image: Option<usize>,
        code: String,
    },
}

/// Where a protocol 2 line's reading came from when the runner did not recognise it again.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
enum ReusedFrom {
    /// An earlier image of the same run.
    Image(usize),
    /// A line of the carry file.
    Carry(usize),
}

/// The rule by which a protocol 2 line took an earlier reading.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
enum ReuseRule {
    /// A line image of the same size and bytes: the reading is exact.
    Identical,
    /// A line that looked unchanged; the reading may be wrong. Only a quick
    /// reading asks for it, so any other run that answers with it is refused.
    Similar,
}

/// A line one run read, handed to the next run so that a line image of the same
/// size and bytes takes its reading (runner protocol 2). It is the runner's own
/// output, given back as it was written, so the reading is the one the runner
/// would give again. A line read by similarity is therefore never carried: the
/// runner names a carried reading `identical`, and it would pass for exact.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CarriedLine {
    /// SHA-256 of the line image, as the runner wrote it.
    pub crop_sha256: Sha256Hex,
    /// The text, as written.
    pub text: String,
    /// Whether the runner cut the text.
    pub text_cut: bool,
    /// The confidence in basis points, as the runner wrote it to four places.
    pub confidence_basis_points: u16,
    /// The timestamp of the frame the line was recognised on. It is not written
    /// to the carry file: the runner names the line by its place there, and
    /// `VSift` keeps which frame that was.
    pub recognised_on: i64,
}

/// An image handed to the runner, as its output is checked against.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RunnerImage {
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// Its frame's timestamp.
    pub pts: i64,
}

impl CarriedLine {
    fn record(&self) -> String {
        serde_json::json!({
            "crop_sha256": self.crop_sha256.as_str(),
            "text": self.text,
            "text_cut": self.text_cut,
            "confidence": f64::from(self.confidence_basis_points) / 10_000.0,
        })
        .to_string()
    }
}

/// The build a `read` run says it is: the runner's version, and the runtime and
/// models it hashed before loading them.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunnerGreeting {
    /// The runner's version.
    pub runner_version: ProviderLabel,
    /// The ONNX Runtime library's version label, as `describe` names it.
    pub runtime_version: ProviderLabel,
    /// SHA-256 of that library.
    pub runtime_sha256: Sha256Hex,
    /// SHA-256 of the detection model.
    pub detector_sha256: Sha256Hex,
    /// SHA-256 of the recognition model.
    pub recognizer_sha256: Sha256Hex,
}

impl RunnerGreeting {
    /// Whether the run is by the build `describe` reported: the same runner
    /// version, the same runtime (named by its digest) and the same two models.
    /// The executable's own digest is `VSift`'s to check, which it does before the run.
    #[must_use]
    pub fn is_build(&self, build: &ScreenTextProvider) -> bool {
        self.runner_version == build.runner_version
            && self.runtime_version == build.runtime_version
            && self.detector_sha256 == build.detector_sha256
            && self.recognizer_sha256 == build.recognizer_sha256
    }
}

/// One `read` run's output, parsed: who answered, and one reading per image.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunnerRun {
    /// The greeting.
    pub greeting: RunnerGreeting,
    /// The protocol the runner spoke.
    pub protocol: u32,
    /// The readings, in the order the images were given.
    pub readings: Vec<EngineReading>,
    /// The lines of the run's last image that was read, to carry to the next
    /// run, without those read by similarity; none under protocol 1.
    pub carry: Vec<CarriedLine>,
}

/// Parses one run's output for `images`, in order:
/// the greeting, then each image's lines and its `image` record, or its `error`
/// record. A line the runner cut at its length bound marks its image's reading
/// as truncated.
///
/// Published for fuzzing (ADR 0016 decision 6).
///
/// # Errors
///
/// [`RunnerOutputError`] for anything but exactly that, within the bounds, or an
/// `image` record whose size is not the image's.
pub fn parse_runner_output(
    stdout: &[u8],
    images: &[RunnerImage],
) -> Result<RunnerRun, RunnerOutputError> {
    parse_runner_output_carried(stdout, images, &[])
}

/// [`parse_runner_output`] for a run handed carried lines, whose frames'
/// timestamps `carried` gives in the order they were written: a protocol 2
/// line may name one of them, by its place, as where its reading came from, and
/// an earlier image of the run; an `image` record may name an earlier image of
/// the same size whose reading it took. A line read by similarity is refused:
/// [`parse_quick_runner_output`] takes one.
///
/// # Errors
///
/// As [`parse_runner_output`], and [`RunnerOutputError::Inconsistent`] for a
/// reuse that names no earlier image or carried line, a line or a count that
/// tells of similar reuse, or protocol 2's fields in a protocol 1 run, or their
/// absence in a protocol 2 one.
pub fn parse_runner_output_carried(
    stdout: &[u8],
    images: &[RunnerImage],
    carried: &[i64],
) -> Result<RunnerRun, RunnerOutputError> {
    parse_asked(stdout, images, carried, ScreenTextReading::Complete)
}

/// [`parse_runner_output_carried`] for a run asked for a quick reading, whose
/// lines may also name the rule `similar` ([`LineOrigin::Similar`]).
///
/// # Errors
///
/// As [`parse_runner_output_carried`].
pub fn parse_quick_runner_output(
    stdout: &[u8],
    images: &[RunnerImage],
    carried: &[i64],
) -> Result<RunnerRun, RunnerOutputError> {
    parse_asked(stdout, images, carried, ScreenTextReading::Quick)
}

fn parse_asked(
    stdout: &[u8],
    images: &[RunnerImage],
    carried: &[i64],
    asked: ScreenTextReading,
) -> Result<RunnerRun, RunnerOutputError> {
    if stdout.len() > MAX_RUNNER_OUTPUT_BYTES {
        return Err(RunnerOutputError::TooLarge);
    }
    let text = std::str::from_utf8(stdout).map_err(|_| RunnerOutputError::Malformed)?;
    let mut records = text.split('\n').filter(|line| !line.is_empty());
    let (protocol, greeting) = match records.next().map(serde_json::from_str::<Record>) {
        Some(Ok(Record::Runner {
            protocol,
            runner_version,
            runtime_version,
            runtime_sha256,
            detector_sha256,
            recognizer_sha256,
        })) if (OLDEST_RUNNER_PROTOCOL..=RUNNER_PROTOCOL).contains(&protocol) => (
            protocol,
            greeting(
                runner_version,
                runtime_version,
                runtime_sha256,
                detector_sha256,
                recognizer_sha256,
            )
            .ok_or(RunnerOutputError::Malformed)?,
        ),
        Some(Ok(_)) | None => return Err(RunnerOutputError::Protocol),
        Some(Err(_)) => return Err(RunnerOutputError::Malformed),
    };
    let mut readings = Readings {
        images,
        protocol,
        carried,
        asked,
        done: Vec::with_capacity(images.len()),
        lines: Vec::new(),
        cut: false,
        carry: Vec::new(),
        last_carry: Vec::new(),
    };
    for record in records {
        let record: Record =
            serde_json::from_str(record).map_err(|_| RunnerOutputError::Malformed)?;
        readings.accept(record)?;
    }
    let carry = std::mem::take(&mut readings.last_carry);
    Ok(RunnerRun {
        greeting,
        protocol,
        readings: readings.finish()?,
        carry,
    })
}

fn greeting(
    runner_version: String,
    runtime_version: String,
    runtime_sha256: String,
    detector_sha256: String,
    recognizer_sha256: String,
) -> Option<RunnerGreeting> {
    Some(RunnerGreeting {
        runner_version: ProviderLabel::parse(runner_version).ok()?,
        runtime_version: ProviderLabel::parse(runtime_version).ok()?,
        runtime_sha256: Sha256Hex::parse(runtime_sha256).ok()?,
        detector_sha256: Sha256Hex::parse(detector_sha256).ok()?,
        recognizer_sha256: Sha256Hex::parse(recognizer_sha256).ok()?,
    })
}

/// The readings of one run as its records arrive, image by image.
struct Readings<'a> {
    images: &'a [RunnerImage],
    protocol: u32,
    carried: &'a [i64],
    asked: ScreenTextReading,
    done: Vec<EngineReading>,
    lines: Vec<EngineLine>,
    cut: bool,
    /// The current image's lines as they would be carried.
    carry: Vec<CarriedLine>,
    /// The lines of the last image whose `image` record arrived.
    last_carry: Vec<CarriedLine>,
}

impl Readings<'_> {
    fn accept(&mut self, record: Record) -> Result<(), RunnerOutputError> {
        let current = self.done.len();
        match record {
            Record::Line {
                image,
                x,
                y,
                width,
                height,
                text,
                text_cut,
                confidence,
                crop_sha256,
                reused_from,
                reuse,
            } => {
                if image != current {
                    return Err(RunnerOutputError::Inconsistent);
                }
                let (crop_sha256, origin) =
                    self.reuse_fields(current, crop_sha256, reused_from, reuse)?;
                let own = self
                    .images
                    .get(current)
                    .ok_or(RunnerOutputError::Inconsistent)?
                    .pts;
                let outside = x.max(y).max(width).max(height) > MAX_REGION_SIDE;
                if self.lines.len() >= MAX_SCREEN_TEXT_LINES_PER_FRAME
                    || text.len() > MAX_LINE_TEXT_BYTES
                    || outside
                    || !(0.0..=1.0).contains(&confidence)
                {
                    return Err(RunnerOutputError::OverBound);
                }
                self.cut |= text_cut;
                if let Some(crop_sha256) = crop_sha256.filter(|_| !origin.is_similar()) {
                    self.carry.push(CarriedLine {
                        crop_sha256,
                        text: text.clone(),
                        text_cut,
                        confidence_basis_points: basis_points(confidence),
                        recognised_on: origin.other_frame().unwrap_or(own),
                    });
                }
                self.lines.push(EngineLine {
                    x,
                    y,
                    width,
                    height,
                    text,
                    confidence_basis_points: basis_points(confidence),
                    origin,
                });
            }
            Record::Image {
                image,
                width,
                height,
                lines: count,
                truncated,
                reused_from,
                lines_similar,
            } => {
                let lines_similar = self.similar_count(lines_similar, reused_from)?;
                if image != current
                    || count != self.lines.len()
                    || !self.is_size(image, width, height)
                    || reused_from.is_some_and(|earlier| !self.repeats(earlier, width, height))
                {
                    return Err(RunnerOutputError::Inconsistent);
                }
                self.done.push(EngineReading::Lines {
                    lines: std::mem::take(&mut self.lines),
                    truncated: truncated || self.cut,
                    same_as_previous: reused_from.is_some(),
                    lines_similar,
                });
                self.last_carry = std::mem::take(&mut self.carry);
                self.cut = false;
            }
            Record::Error {
                image: Some(image),
                code,
            } => {
                if image != current || !self.lines.is_empty() {
                    return Err(RunnerOutputError::Inconsistent);
                }
                self.done.push(match code.as_str() {
                    "image_invalid" => EngineReading::Rejected,
                    "inference_failed" => EngineReading::Failed,
                    _ => return Err(RunnerOutputError::Malformed),
                });
            }
            Record::Error { image: None, .. } | Record::Runner { .. } => {
                return Err(RunnerOutputError::Inconsistent);
            }
        }
        if self.done.len() > self.images.len() {
            return Err(RunnerOutputError::Inconsistent);
        }
        Ok(())
    }

    /// The current image's count of lines read by similarity, refused when
    /// it cannot be right. The count is there exactly under
    /// protocol 2. It is no less than the similar lines written, because a line
    /// that took a similar reading may have been dropped without a record; it is
    /// that of the image whose whole reading was taken, if one was; and it is 0
    /// unless a quick reading was asked for and there is an earlier image.
    fn similar_count(
        &self,
        lines_similar: Option<usize>,
        reused_from: Option<usize>,
    ) -> Result<usize, RunnerOutputError> {
        let Some(count) = lines_similar else {
            return if self.protocol < 2 {
                Ok(0)
            } else {
                Err(RunnerOutputError::Inconsistent)
            };
        };
        let written = self
            .lines
            .iter()
            .filter(|line| line.origin.is_similar())
            .count();
        let allowed =
            count == 0 || (self.asked == ScreenTextReading::Quick && !self.done.is_empty());
        let carried_over = reused_from.is_none_or(|earlier| {
            matches!(
                self.done.get(earlier),
                Some(EngineReading::Lines { lines_similar, .. }) if *lines_similar == count
            )
        });
        if self.protocol >= 2 && count >= written && allowed && carried_over {
            Ok(count)
        } else {
            Err(RunnerOutputError::Inconsistent)
        }
    }

    /// Whether image `at` was handed over with this size.
    fn is_size(&self, at: usize, width: u32, height: u32) -> bool {
        self.images
            .get(at)
            .is_some_and(|image| (image.width, image.height) == (width, height))
    }

    /// Whether the current image, of this size and with the lines it has, can
    /// have taken the whole reading of image `earlier`: only an earlier image of
    /// the same size can have had the same pixels, and a line of an image that
    /// was not read cannot have been recognised on it.
    fn repeats(&self, earlier: usize, width: u32, height: u32) -> bool {
        self.protocol >= 2
            && earlier < self.done.len()
            && self.is_size(earlier, width, height)
            && self
                .lines
                .iter()
                .all(|line| line.origin.other_frame().is_some())
    }

    /// Checks protocol 2's fields of a line of image `current`: present, a
    /// digest, and a reuse that names an earlier image or a carried line and
    /// the rule `identical`, or `similar` when a quick reading was asked for;
    /// absent under protocol 1. The runner names the image, or the carried line,
    /// that was recognised, never one that itself reused it, so its frame is
    /// the line's origin.
    fn reuse_fields(
        &self,
        current: usize,
        crop_sha256: Option<String>,
        reused_from: Option<ReusedFrom>,
        reuse: Option<ReuseRule>,
    ) -> Result<(Option<Sha256Hex>, LineOrigin), RunnerOutputError> {
        if self.protocol < 2 {
            return if crop_sha256.is_none() && reused_from.is_none() && reuse.is_none() {
                Ok((None, LineOrigin::Recognised))
            } else {
                Err(RunnerOutputError::Inconsistent)
            };
        }
        let digest = crop_sha256
            .and_then(|digest| Sha256Hex::parse(digest).ok())
            .ok_or(RunnerOutputError::Malformed)?;
        let (from, rule) = match (reused_from, reuse) {
            (None, None) => return Ok((Some(digest), LineOrigin::Recognised)),
            (Some(from), Some(rule)) => (from, rule),
            _ => return Err(RunnerOutputError::Inconsistent),
        };
        let recognised_on = match from {
            ReusedFrom::Image(earlier) if earlier < current => {
                self.images.get(earlier).map(|image| image.pts)
            }
            ReusedFrom::Image(_) => None,
            ReusedFrom::Carry(line) => self.carried.get(line).copied(),
        };
        let pts = recognised_on.ok_or(RunnerOutputError::Inconsistent)?;
        let origin = match (rule, self.asked) {
            (ReuseRule::Identical, _) => LineOrigin::Identical { pts },
            (ReuseRule::Similar, ScreenTextReading::Quick) => LineOrigin::Similar { pts },
            (ReuseRule::Similar, ScreenTextReading::Complete) => {
                return Err(RunnerOutputError::Inconsistent);
            }
        };
        Ok((Some(digest), origin))
    }

    fn finish(self) -> Result<Vec<EngineReading>, RunnerOutputError> {
        if self.done.len() != self.images.len() || !self.lines.is_empty() {
            return Err(RunnerOutputError::Inconsistent);
        }
        Ok(self.done)
    }
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the value is checked to lie in 0..=1, so the product lies in 0..=10,000"
)]
fn basis_points(confidence: f64) -> u16 {
    (confidence * 10_000.0).round().clamp(0.0, 10_000.0) as u16
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Description {
    record: String,
    protocol: u32,
    runner_version: String,
    runtime_version: String,
    runtime_sha256: String,
    profile: String,
    detector_sha256: String,
    recognizer_sha256: String,
}

/// What `vsift-ocr-runner describe` says about itself, checked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunnerDescription {
    /// The protocol it speaks.
    pub protocol: u32,
    /// The runner's version.
    pub runner_version: ProviderLabel,
    /// The ONNX Runtime version it loaded.
    pub runtime_version: ProviderLabel,
    /// SHA-256 of the ONNX Runtime library, taken before it was loaded.
    pub runtime_sha256: Sha256Hex,
    /// The pipeline it runs.
    pub profile: ScreenTextProfile,
    /// SHA-256 of the detection model it loaded.
    pub detector_sha256: Sha256Hex,
    /// SHA-256 of the recognition model it loaded.
    pub recognizer_sha256: Sha256Hex,
}

/// Parses the runner's `describe` answer: one JSON object.
///
/// # Errors
///
/// [`RunnerOutputError`] for anything else, another protocol, or an unknown profile.
pub fn parse_runner_description(stdout: &[u8]) -> Result<RunnerDescription, RunnerOutputError> {
    if stdout.len() > 4096 {
        return Err(RunnerOutputError::TooLarge);
    }
    let text = std::str::from_utf8(stdout).map_err(|_| RunnerOutputError::Malformed)?;
    let description: Description =
        serde_json::from_str(text.trim_end()).map_err(|_| RunnerOutputError::Malformed)?;
    if description.record != "describe"
        || !(OLDEST_RUNNER_PROTOCOL..=RUNNER_PROTOCOL).contains(&description.protocol)
    {
        return Err(RunnerOutputError::Protocol);
    }
    Ok(RunnerDescription {
        protocol: description.protocol,
        runner_version: ProviderLabel::parse(description.runner_version)
            .map_err(|_| RunnerOutputError::Malformed)?,
        runtime_version: ProviderLabel::parse(description.runtime_version)
            .map_err(|_| RunnerOutputError::Malformed)?,
        runtime_sha256: Sha256Hex::parse(description.runtime_sha256)
            .map_err(|_| RunnerOutputError::Malformed)?,
        profile: ScreenTextProfile::from_identifier(&description.profile)
            .ok_or(RunnerOutputError::Protocol)?,
        detector_sha256: Sha256Hex::parse(description.detector_sha256)
            .map_err(|_| RunnerOutputError::Malformed)?,
        recognizer_sha256: Sha256Hex::parse(description.recognizer_sha256)
            .map_err(|_| RunnerOutputError::Malformed)?,
    })
}

/// The runner executable and how `VSift` runs it.
#[derive(Clone, Debug)]
pub struct OcrRunner {
    executable: TrustedExecutable,
    threads: NonZeroU16,
    host_isolation: HostIsolation,
    call_deadline: Option<Instant>,
    reading: ScreenTextReading,
}

impl OcrRunner {
    /// A runner that reads with `threads` inference threads.
    #[must_use]
    pub const fn new(
        executable: TrustedExecutable,
        threads: NonZeroU16,
        host_isolation: HostIsolation,
    ) -> Self {
        Self {
            executable,
            threads,
            host_isolation,
            call_deadline: None,
            reading: ScreenTextReading::Complete,
        }
    }

    /// The same runner asked for `reading`. A quick one passes `--reuse similar`,
    /// which only a protocol 2 runner knows; an older one refuses its arguments.
    #[must_use]
    pub const fn with_reading(mut self, reading: ScreenTextReading) -> Self {
        self.reading = reading;
        self
    }

    /// The same runner bounded by the call it serves: each run gets at most the
    /// time left until `deadline` (its own deadline otherwise), and none starts
    /// once the deadline has passed ([`ScreenTextReadError::Deadline`]).
    #[must_use]
    pub const fn with_call_deadline(mut self, deadline: Instant) -> Self {
        self.call_deadline = Some(deadline);
        self
    }

    /// The executable.
    #[must_use]
    pub const fn executable(&self) -> &TrustedExecutable {
        &self.executable
    }

    /// Inference threads, and so the admission weight of a run.
    #[must_use]
    pub const fn threads(&self) -> NonZeroU16 {
        self.threads
    }

    /// The engine build: the executable's own SHA-256 and what `describe` reports.
    ///
    /// # Errors
    ///
    /// [`ScreenTextReadError::Unavailable`] when the executable cannot be read or
    /// started, [`ScreenTextReadError::ModelUnavailable`] when it cannot load its
    /// runtime or models, and the run's own failures.
    pub async fn identity(
        &self,
        cancellation: ProcessCancellation,
    ) -> Result<ScreenTextProvider, ScreenTextReadError> {
        self.described(cancellation).await.map(|(build, _)| build)
    }

    /// [`Self::identity`], with the protocol the runner speaks.
    async fn described(
        &self,
        cancellation: ProcessCancellation,
    ) -> Result<(ScreenTextProvider, u32), ScreenTextReadError> {
        let (_, digest) = hash_file_bounded(self.executable.path(), MAX_RUNNER_EXECUTABLE_BYTES)
            .await
            .map_err(|_| ScreenTextReadError::Unavailable)?;
        let stdout = self
            .run(
                vec![OsString::from("describe")],
                DESCRIBE_DEADLINE,
                cancellation,
            )
            .await?;
        let description = parse_runner_description(&stdout)
            .map_err(|_| ScreenTextReadError::UnparseableOutput)?;
        let build = ScreenTextProvider {
            runner_sha256: Sha256Hex::parse(hex(&digest))
                .map_err(|_| ScreenTextReadError::Unavailable)?,
            runner_version: description.runner_version,
            runtime_version: description.runtime_version,
            detector_sha256: description.detector_sha256,
            recognizer_sha256: description.recognizer_sha256,
        };
        Ok((build, description.protocol))
    }

    /// Reads `images` (at most [`MAX_RUNNER_IMAGES`]) with `build`, the build
    /// [`Self::identity`] reported, handing them over in `workspace`.
    ///
    /// # Errors
    ///
    /// [`ScreenTextReadError::BuildChanged`] when the executable or the build
    /// the run's greeting names is not `build`; [`ScreenTextReadError::Workspace`]
    /// when the hand-over files cannot be written; and the run's failures. No
    /// reading is returned for a failed or refused run.
    pub async fn read(
        &self,
        workspace: &ProcessWorkingDirectory,
        build: &ScreenTextProvider,
        images: &[ScreenTextImage<'_>],
        cancellation: ProcessCancellation,
    ) -> Result<Vec<EngineReading>, ScreenTextReadError> {
        self.read_carrying(workspace, build, images, &[], cancellation)
            .await
            .map(|run| run.readings)
    }

    /// [`Self::read`], handing the runner `carried`, the last lines of a
    /// previous run (only a protocol 2 runner gives them: none is written for
    /// an empty list), and returning this run's lines to carry to the next.
    ///
    /// # Errors
    ///
    /// As [`Self::read`].
    pub async fn read_carrying(
        &self,
        workspace: &ProcessWorkingDirectory,
        build: &ScreenTextProvider,
        images: &[ScreenTextImage<'_>],
        carried: &[CarriedLine],
        cancellation: ProcessCancellation,
    ) -> Result<RunnerRun, ScreenTextReadError> {
        if images.is_empty() || images.len() > MAX_RUNNER_IMAGES {
            return Err(ScreenTextReadError::ProviderFailed);
        }
        let (_, digest) = hash_file_bounded(self.executable.path(), MAX_RUNNER_EXECUTABLE_BYTES)
            .await
            .map_err(|_| ScreenTextReadError::Unavailable)?;
        if hex(&digest) != build.runner_sha256.as_str() {
            return Err(ScreenTextReadError::BuildChanged);
        }
        let directory = Dir::open_ambient_dir(workspace.path(), cap_std::ambient_authority())
            .map_err(|_| ScreenTextReadError::Workspace)?;
        let names: Vec<String> = (0..images.len())
            .map(|index| format!("ocr-frame-{index}.png"))
            .collect();
        let mut written = Vec::with_capacity(names.len() + 1);
        for (name, image) in names.iter().zip(images) {
            if write_new_file(&directory, name, image.png).is_err() {
                break;
            }
            written.push(name.clone());
        }
        let mut complete = written.len() == names.len();
        let carry_file = if carried.is_empty() || !complete {
            None
        } else {
            let mut bytes = Vec::new();
            for line in carried {
                bytes.extend_from_slice(line.record().as_bytes());
                bytes.push(b'\n');
            }
            if write_new_file(&directory, CARRY_FILE, &bytes).is_ok() {
                written.push(String::from(CARRY_FILE));
                Some(CARRY_FILE)
            } else {
                complete = false;
                None
            }
        };
        let result = if complete {
            self.read_written(
                workspace,
                build,
                &names,
                images,
                carry_file.map(|name| (name, carried)),
                cancellation,
            )
            .await
        } else {
            Err(ScreenTextReadError::Workspace)
        };
        // Only the files this call created are removed; one left behind is refused
        // as stale by the next run rather than read again.
        for name in written {
            let _ = directory.remove_file(name);
        }
        result
    }

    async fn read_written(
        &self,
        workspace: &ProcessWorkingDirectory,
        build: &ScreenTextProvider,
        names: &[String],
        images: &[ScreenTextImage<'_>],
        carry: Option<(&str, &[CarriedLine])>,
        cancellation: ProcessCancellation,
    ) -> Result<RunnerRun, ScreenTextReadError> {
        let mut arguments: Vec<OsString> = vec![
            OsString::from("read"),
            OsString::from("--threads"),
            OsString::from(self.threads.to_string()),
            OsString::from("--max-lines"),
            OsString::from(MAX_SCREEN_TEXT_LINES_PER_FRAME.to_string()),
        ];
        if self.reading == ScreenTextReading::Quick {
            arguments.push(OsString::from("--reuse"));
            arguments.push(OsString::from("similar"));
        }
        if let Some((name, _)) = carry {
            arguments.push(OsString::from("--carry"));
            arguments.push(workspace.path().join(name).into_os_string());
        }
        arguments.extend(
            names
                .iter()
                .map(|name| workspace.path().join(name).into_os_string()),
        );
        let deadline = READ_BASE_DEADLINE
            + READ_DEADLINE_PER_IMAGE * u32::try_from(images.len()).unwrap_or(u32::MAX);
        let stdout = self.run(arguments, deadline, cancellation).await?;
        let handed: Vec<RunnerImage> = images
            .iter()
            .map(|image| RunnerImage {
                width: image.dimensions.width(),
                height: image.dimensions.height(),
                pts: image.pts,
            })
            .collect();
        let carried: Vec<i64> = carry
            .map(|(_, lines)| lines.iter().map(|line| line.recognised_on).collect())
            .unwrap_or_default();
        let run =
            parse_asked(&stdout, &handed, &carried, self.reading).map_err(|error| match error {
                RunnerOutputError::TooLarge | RunnerOutputError::OverBound => {
                    ScreenTextReadError::ResourceLimit
                }
                RunnerOutputError::Malformed
                | RunnerOutputError::Protocol
                | RunnerOutputError::Inconsistent => ScreenTextReadError::UnparseableOutput,
            })?;
        if !run.greeting.is_build(build) {
            return Err(ScreenTextReadError::BuildChanged);
        }
        Ok(run)
    }

    async fn run(
        &self,
        arguments: Vec<OsString>,
        deadline: Duration,
        cancellation: ProcessCancellation,
    ) -> Result<Vec<u8>, ScreenTextReadError> {
        let deadline = match self.call_deadline {
            None => deadline,
            Some(call) => {
                let left = call.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    return Err(ScreenTextReadError::Deadline);
                }
                deadline.min(left)
            }
        };
        let cwd = ProcessWorkingDirectory::of_executable(&self.executable)
            .map_err(|_| ScreenTextReadError::Unavailable)?;
        let request = ProcessRequest::new(self.executable.clone(), cwd, deadline)
            .and_then(without_onnx_usage_data)
            .map_err(|_| ScreenTextReadError::Unavailable)?
            .with_arguments(arguments);
        let stdout = NonZeroUsize::new(MAX_RUNNER_OUTPUT_BYTES).unwrap_or(NonZeroUsize::MIN);
        let stderr = NonZeroUsize::new(STDERR_LIMIT).unwrap_or(NonZeroUsize::MIN);
        let supervisor = ProcessSupervisor::new(
            SupervisorPolicy::default().with_stream_limits(stdout, stderr),
            self.host_isolation,
        );
        let outcome = supervisor
            .run(request, cancellation)
            .await
            .map_err(|error| match error {
                ProcessError::CancelledBeforeSpawn | ProcessError::CancelledDuringStart => {
                    ScreenTextReadError::Cancelled
                }
                _ => ScreenTextReadError::Unavailable,
            })?;
        match outcome.termination {
            TerminationReason::Exited if outcome.status.success() => Ok(outcome.stdout.bytes),
            TerminationReason::Exited if crate::whisper_cli::ended_abnormally(outcome.status) => {
                Err(ScreenTextReadError::AbnormalTermination)
            }
            TerminationReason::Exited => Err(match outcome.status.code() {
                Some(3 | 4) => ScreenTextReadError::ModelUnavailable,
                _ => ScreenTextReadError::ProviderFailed,
            }),
            TerminationReason::Deadline => Err(ScreenTextReadError::Deadline),
            TerminationReason::Cancelled => Err(ScreenTextReadError::Cancelled),
            TerminationReason::OutputLimit(_) => Err(ScreenTextReadError::ResourceLimit),
        }
    }
}

fn write_new_file(directory: &Dir, name: &str, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options
        .write(true)
        .create_new(true)
        .follow(FollowSymlinks::No);
    let mut file = directory.open_with(name, &options)?;
    file.write_all(bytes)?;
    file.flush()
}

/// The runner as the application's [`ScreenTextReader`] port: each run admitted
/// for the runner's threads, its images handed over in a session's private folder.
///
/// It keeps the last lines of its latest run and hands them to the next run
/// (runner protocol 2), so a line image that stays the same across two runs
/// is recognised once. Which lines are carried never changes what is read: a
/// carried reading is taken only by a line image of the same size and bytes.
///
/// A quick reading is asked of a protocol 2 runner only. An older one reads
/// every line instead, which is more than a quick reading asks for.
pub struct OcrScreenTextReader<'a> {
    runner: OcrRunner,
    workspace: ProcessWorkingDirectory,
    store: &'a FilesystemSessionStore,
    cancellation: ProcessCancellation,
    carry: Mutex<Vec<CarriedLine>>,
    /// The protocol [`Self::identity`] learnt the runner speaks.
    protocol: AtomicU32,
}

impl<'a> OcrScreenTextReader<'a> {
    /// A reader that hands frames over in `workspace`, a private VSift-owned folder.
    #[must_use]
    pub const fn new(
        runner: OcrRunner,
        workspace: ProcessWorkingDirectory,
        store: &'a FilesystemSessionStore,
        cancellation: ProcessCancellation,
    ) -> Self {
        Self {
            runner,
            workspace,
            store,
            cancellation,
            carry: Mutex::new(Vec::new()),
            protocol: AtomicU32::new(OLDEST_RUNNER_PROTOCOL),
        }
    }

    /// The lines the next run is handed. A poisoned lock carries nothing,
    /// which only costs a recognition.
    fn carried(&self) -> Vec<CarriedLine> {
        self.carry
            .lock()
            .map(|carried| carried.clone())
            .unwrap_or_default()
    }

    /// Keeps `lines` for the next run when the run read any image.
    fn keep(&self, lines: Vec<CarriedLine>, read_any: bool) {
        if !read_any {
            return;
        }
        if let Ok(mut carried) = self.carry.lock() {
            *carried = lines;
        }
    }
}

impl ScreenTextReader for OcrScreenTextReader<'_> {
    async fn identity(&self) -> Result<ScreenTextProvider, ScreenTextReadError> {
        let (build, protocol) = self.runner.described(self.cancellation.clone()).await?;
        self.protocol.store(protocol, Ordering::Relaxed);
        Ok(build)
    }

    fn max_images_per_run(&self) -> usize {
        MAX_RUNNER_IMAGES
    }

    fn reads_as(&self, asked: ScreenTextReading) -> ScreenTextReading {
        if self.protocol.load(Ordering::Relaxed) >= 2 {
            asked
        } else {
            ScreenTextReading::Complete
        }
    }

    async fn read(
        &self,
        build: &ScreenTextProvider,
        images: &[ScreenTextImage<'_>],
        reading: ScreenTextReading,
    ) -> Result<Vec<EngineReading>, ScreenTextReadError> {
        let _permit =
            self.store
                .try_admit(self.runner.threads().get())
                .map_err(|error| match error {
                    vsift_application::SessionStorageError::CapacityExhausted => {
                        ScreenTextReadError::ResourceLimit
                    }
                    _ => ScreenTextReadError::Busy,
                })?;
        let carried = self.carried();
        let run = self
            .runner
            .clone()
            .with_reading(self.reads_as(reading))
            .read_carrying(
                &self.workspace,
                build,
                images,
                &carried,
                self.cancellation.clone(),
            )
            .await?;
        let read_any = run
            .readings
            .iter()
            .any(|reading| matches!(reading, EngineReading::Lines { .. }));
        self.keep(run.carry, read_any);
        Ok(run.readings)
    }
}

#[cfg(test)]
mod tests;
