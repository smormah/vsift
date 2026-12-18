//! The runner's command line and its two commands, over an inference [`Backend`].
//!
//! `VSift` runs the runner with a closed argument list (ADR 0030 decision 8):
//!
//! - `describe`: one `describe` record naming the runner's version, the ONNX
//!   Runtime version it loaded and that library's SHA-256, its profile and its
//!   two models' SHA-256, so `VSift` can tell one engine build from another;
//! - `read --threads <1..8> --max-lines <1..256> [--reuse identical]
//!   [--carry <file>] <png>...` (one to eight images): the `runner` record,
//!   which names the build again from the files this run hashed before it
//!   loaded them ([`BuildDigests`]), then for each image its lines and its
//!   `image` record, or its `error` record, in the order given
//!   ([`crate::output`]). A line image of the same size and bytes as one read
//!   earlier in the run, or as a line of the `--carry` file (the readings
//!   `VSift` carries over from its previous run, [`read_carry`]), takes that
//!   reading; an image of the same pixels as the image before it takes that
//!   image's reading without detecting again ([`LineReuse`]).
//!
//! The runtime library and the models sit beside the executable
//! ([`Layout`]), so the runner reads no environment and no configuration. A
//! failure of the whole run is one `error` record without an image and a
//! nonzero exit status ([`RunnerFailure::exit_status`]); an image that cannot be
//! read is an `error` record of its own and the run goes on.

use std::{
    ffi::OsString,
    fs::File,
    io::{self, Read, Write},
    num::NonZeroU16,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::{
    RunnerFailure,
    detection::{DetectionError, DetectionSettings},
    image::RgbImage,
    onnx::MAX_RUNTIME_LIBRARY_BYTES,
    output::{ErrorRecord, Hello, PROTOCOL, hex, reading_records, to_line},
    pipeline::{
        Carried, FrameReading, Inference, LineCache, MAX_LINE_CHARACTERS, MIN_CONFIDENCE, Origin,
        ReadError, read_frame_reusing,
    },
    png::{MAX_FILE_BYTES, decode_rgb8},
    recognition::Dictionary,
};

/// The runner's own version, as `describe` and `read` report it.
pub const RUNNER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// The profile the runner reads with: `PP-OCRv5` mobile with the Latin recognizer.
pub const PROFILE: &str = "ppocrv5-latin-v1";
/// Most images one `read` takes; `VSift` hands it at most eight.
pub const MAX_IMAGES: usize = 8;
/// Most threads one run uses.
pub const MAX_THREADS: u16 = 8;
/// Most lines one image may report.
pub const MAX_LINES: usize = 256;
/// Most lines one `--carry` file may hold: one image's lines.
pub const MAX_CARRIED_LINES: usize = MAX_LINES;
/// Largest `--carry` file: its lines at their longest text, with room for the JSON.
pub const MAX_CARRY_BYTES: u64 = 1024 * 1024;
/// Largest model file the runner hashes or loads.
pub const MAX_MODEL_BYTES: u64 = 64 * 1024 * 1024;
/// The folder beside the executable that holds the two models.
pub const MODELS_FOLDER: &str = "models";
/// The detector's file name in [`MODELS_FOLDER`], as `RapidOCR`'s list names it.
pub const DETECTOR_FILE: &str = "ch_PP-OCRv5_det_mobile.onnx";
/// The Latin recognizer's file name in [`MODELS_FOLDER`].
pub const RECOGNIZER_FILE: &str = "latin_PP-OCRv5_rec_mobile.onnx";
/// The folder beside the executable that holds the ONNX Runtime library.
pub const RUNTIME_FOLDER: &str = "onnxruntime";
/// The ONNX Runtime library's file name, as Microsoft's 1.31.0 archive names it
/// in its `lib` folder.
#[cfg(target_os = "windows")]
pub const RUNTIME_LIBRARY: &str = "onnxruntime.dll";
/// See the Windows definition.
#[cfg(target_os = "macos")]
pub const RUNTIME_LIBRARY: &str = "libonnxruntime.1.31.0.dylib";
/// See the Windows definition.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub const RUNTIME_LIBRARY: &str = "libonnxruntime.so.1.31.0";

/// Where the runner's files are: everything beside its own executable.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Layout {
    /// The ONNX Runtime shared library.
    pub runtime_library: PathBuf,
    /// The detection model.
    pub detector: PathBuf,
    /// The recognition model.
    pub recognizer: PathBuf,
}

impl Layout {
    /// The layout of a runner installed in `folder`. Each file is looked for in
    /// its subfolder first (`onnxruntime/`, `models/`, as a release archive
    /// unpacks), then under the same name beside the executable (as the managed
    /// store keeps a component's files, in one flat folder). A file found in
    /// neither place keeps its subfolder path, so the failure names that.
    #[must_use]
    pub fn beside(folder: &Path) -> Self {
        let either = |subfolder: &str, name: &str| {
            let nested = folder.join(subfolder).join(name);
            let flat = folder.join(name);
            if !nested.is_file() && flat.is_file() {
                flat
            } else {
                nested
            }
        };
        Self {
            runtime_library: either(RUNTIME_FOLDER, RUNTIME_LIBRARY),
            detector: either(MODELS_FOLDER, DETECTOR_FILE),
            recognizer: either(MODELS_FOLDER, RECOGNIZER_FILE),
        }
    }
}

/// The inference runtime the runner reads with.
pub trait Backend {
    /// A loaded pair of models, ready to run.
    type Session: Inference;

    /// Loads the runtime from `layout.runtime_library`, whose SHA-256 the
    /// runner computed just before as `library_sha256`, and returns the
    /// version label that names it.
    ///
    /// # Errors
    ///
    /// [`RunnerFailure::RuntimeUnavailable`] when the runtime cannot be loaded.
    fn runtime_version(
        &self,
        layout: &Layout,
        library_sha256: &str,
    ) -> Result<String, RunnerFailure>;

    /// Loads the two models with `threads` inference threads, and the
    /// recognizer's dictionary from the model's own metadata.
    ///
    /// # Errors
    ///
    /// [`RunnerFailure::RuntimeUnavailable`] or [`RunnerFailure::ModelUnavailable`].
    fn open(
        &self,
        layout: &Layout,
        threads: NonZeroU16,
    ) -> Result<(Self::Session, Dictionary), RunnerFailure>;
}

/// Which earlier readings a line image may take instead of being recognised.
///
/// A closed set: a further value (a reading of a similar line image, which
/// would say what it skipped) is a new protocol value, never a flag.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LineReuse {
    /// Only a line image of the same size and bytes, so the reading is the one
    /// a fresh recognition would give.
    Identical,
}

impl LineReuse {
    fn parse(value: &str) -> Option<Self> {
        match value {
            "identical" => Some(Self::Identical),
            _ => None,
        }
    }
}

/// A parsed command line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Command {
    /// `describe`.
    Describe,
    /// `read --threads <n> --max-lines <n> [--reuse <mode>] [--carry <file>] <png>...`.
    Read {
        /// Inference threads.
        threads: NonZeroU16,
        /// Most lines an image reports.
        max_lines: usize,
        /// Which earlier readings a line may take.
        reuse: LineReuse,
        /// `VSift`'s file of readings carried over from its previous run.
        carry: Option<PathBuf>,
        /// The images, in order.
        images: Vec<PathBuf>,
    },
}

impl Command {
    /// Parses the arguments after the program name.
    ///
    /// # Errors
    ///
    /// [`RunnerFailure::Usage`] for anything but the two forms above, within their bounds.
    pub fn parse(arguments: &[OsString]) -> Result<Self, RunnerFailure> {
        let text = |index: usize| arguments.get(index).and_then(|value| value.to_str());
        match text(0) {
            Some("describe") if arguments.len() == 1 => Ok(Self::Describe),
            Some("read") => {
                if text(1) != Some("--threads") || text(3) != Some("--max-lines") {
                    return Err(RunnerFailure::Usage);
                }
                let threads = text(2)
                    .and_then(|value| value.parse::<u16>().ok())
                    .filter(|threads| *threads <= MAX_THREADS)
                    .and_then(NonZeroU16::new)
                    .ok_or(RunnerFailure::Usage)?;
                let max_lines = text(4)
                    .and_then(|value| value.parse::<usize>().ok())
                    .filter(|lines| (1..=MAX_LINES).contains(lines))
                    .ok_or(RunnerFailure::Usage)?;
                let mut next = 5;
                let mut reuse = LineReuse::Identical;
                if text(next) == Some("--reuse") {
                    reuse = text(next + 1)
                        .and_then(LineReuse::parse)
                        .ok_or(RunnerFailure::Usage)?;
                    next += 2;
                }
                let mut carry = None;
                if text(next) == Some("--carry") {
                    carry = Some(PathBuf::from(
                        arguments.get(next + 1).ok_or(RunnerFailure::Usage)?,
                    ));
                    next += 2;
                }
                let images: Vec<PathBuf> = arguments.iter().skip(next).map(PathBuf::from).collect();
                if images.is_empty() || images.len() > MAX_IMAGES {
                    return Err(RunnerFailure::Usage);
                }
                Ok(Self::Read {
                    threads,
                    max_lines,
                    reuse,
                    carry,
                    images,
                })
            }
            _ => Err(RunnerFailure::Usage),
        }
    }
}

/// The `describe` record.
#[derive(Debug, Serialize)]
struct Description<'a> {
    record: &'static str,
    protocol: u32,
    runner_version: &'static str,
    runtime_version: &'a str,
    runtime_sha256: &'a str,
    profile: &'static str,
    detector_sha256: &'a str,
    recognizer_sha256: &'a str,
}

/// The SHA-256 of the three files that, with the executable, make one engine
/// build. `describe` and every `read` hash them before any of them is loaded,
/// so a `read` proves in its greeting which build read its images (RV-2
/// finding 3). The layout may be nested or flat ([`Layout::beside`]); the
/// digests are of the files the run then loads, wherever they are.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BuildDigests {
    /// The ONNX Runtime library.
    pub runtime: String,
    /// The detection model.
    pub detector: String,
    /// The recognition model.
    pub recognizer: String,
}

impl BuildDigests {
    /// Hashes the layout's files, the models first, each within its bound.
    ///
    /// # Errors
    ///
    /// [`RunnerFailure::ModelUnavailable`] when a model is missing, unreadable
    /// or too large, and [`RunnerFailure::RuntimeUnavailable`] for the library.
    pub fn of(layout: &Layout) -> Result<Self, RunnerFailure> {
        let detector = file_sha256(&layout.detector, MAX_MODEL_BYTES)
            .map_err(|_| RunnerFailure::ModelUnavailable)?;
        let recognizer = file_sha256(&layout.recognizer, MAX_MODEL_BYTES)
            .map_err(|_| RunnerFailure::ModelUnavailable)?;
        let runtime = file_sha256(&layout.runtime_library, MAX_RUNTIME_LIBRARY_BYTES)
            .map_err(|_| RunnerFailure::RuntimeUnavailable)?;
        Ok(Self {
            runtime,
            detector,
            recognizer,
        })
    }
}

/// Runs the command line `arguments` and returns the exit status.
///
/// Records go to `stdout`, one a line; nothing else is ever written there. A
/// failure to write is [`RunnerFailure::OutputFailed`].
pub fn run(
    arguments: &[OsString],
    layout: &Layout,
    backend: &impl Backend,
    stdout: &mut impl Write,
) -> u8 {
    let outcome = match Command::parse(arguments) {
        Ok(Command::Describe) => describe(layout, backend, stdout),
        Ok(Command::Read {
            threads,
            max_lines,
            reuse,
            carry,
            images,
        }) => read(
            layout,
            backend,
            stdout,
            &ReadOptions {
                threads,
                max_lines,
                reuse,
                carry,
            },
            &images,
        ),
        Err(failure) => Err(failure),
    };
    match outcome {
        Ok(()) => 0,
        Err(failure) => {
            if failure != RunnerFailure::OutputFailed {
                // Best effort: the status says what happened if the record cannot be written.
                let _ = write_record(stdout, &whole_run_error(failure));
            }
            failure.exit_status()
        }
    }
}

fn whole_run_error(failure: RunnerFailure) -> String {
    to_line(&ErrorRecord {
        record: "error",
        image: None,
        code: failure.code(),
    })
}

fn write_record(stdout: &mut impl Write, record: &str) -> Result<(), RunnerFailure> {
    stdout
        .write_all(record.as_bytes())
        .and_then(|()| stdout.write_all(b"\n"))
        .map_err(|_| RunnerFailure::OutputFailed)
}

fn describe(
    layout: &Layout,
    backend: &impl Backend,
    stdout: &mut impl Write,
) -> Result<(), RunnerFailure> {
    let digests = BuildDigests::of(layout)?;
    let runtime_version = backend.runtime_version(layout, &digests.runtime)?;
    write_record(
        stdout,
        &to_line(&Description {
            record: "describe",
            protocol: PROTOCOL,
            runner_version: RUNNER_VERSION,
            runtime_version: &runtime_version,
            runtime_sha256: &digests.runtime,
            profile: PROFILE,
            detector_sha256: &digests.detector,
            recognizer_sha256: &digests.recognizer,
        }),
    )?;
    stdout.flush().map_err(|_| RunnerFailure::OutputFailed)
}

struct ReadOptions {
    threads: NonZeroU16,
    max_lines: usize,
    reuse: LineReuse,
    carry: Option<PathBuf>,
}

/// One line of a `--carry` file, as `VSift` writes it from a `line` record.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CarryLine {
    crop_sha256: String,
    text: String,
    text_cut: bool,
    confidence: f64,
}

/// Reads a `--carry` file: one JSON object a line, at most
/// [`MAX_CARRIED_LINES`] and [`MAX_CARRY_BYTES`], each a line this runner's
/// protocol could have written (a digest of 64 lowercase hexadecimal
/// characters, text that is not blank and not longer than
/// [`MAX_LINE_CHARACTERS`], a confidence the runner keeps).
///
/// # Errors
///
/// [`RunnerFailure::Usage`] for anything else: the file is `VSift`'s, so a bad
/// one is a caller's mistake, never a reason to read less carefully.
pub fn read_carry(path: &Path) -> Result<Vec<Carried>, RunnerFailure> {
    let bytes = read_bounded(path, MAX_CARRY_BYTES).map_err(|_| RunnerFailure::Usage)?;
    parse_carry(&bytes)
}

/// Parses the bytes of a `--carry` file; see [`read_carry`].
///
/// # Errors
///
/// [`RunnerFailure::Usage`] for anything but such lines.
pub fn parse_carry(bytes: &[u8]) -> Result<Vec<Carried>, RunnerFailure> {
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_CARRY_BYTES {
        return Err(RunnerFailure::Usage);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| RunnerFailure::Usage)?;
    let mut carried = Vec::new();
    for line in text.split('\n').filter(|line| !line.is_empty()) {
        if carried.len() == MAX_CARRIED_LINES {
            return Err(RunnerFailure::Usage);
        }
        let line: CarryLine = serde_json::from_str(line).map_err(|_| RunnerFailure::Usage)?;
        let digest = digest_from_hex(&line.crop_sha256).ok_or(RunnerFailure::Usage)?;
        if line.text.trim().is_empty()
            || line.text.chars().count() > MAX_LINE_CHARACTERS
            || !(f64::from(MIN_CONFIDENCE)..=1.0).contains(&line.confidence)
        {
            return Err(RunnerFailure::Usage);
        }
        carried.push(Carried {
            digest,
            text: line.text,
            cut: line.text_cut,
            confidence: narrowed(line.confidence),
        });
    }
    Ok(carried)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "the confidence is checked to lie in 0.5..=1 and is written to four places, which f32 holds"
)]
const fn narrowed(confidence: f64) -> f32 {
    confidence as f32
}

fn digest_from_hex(text: &str) -> Option<[u8; 32]> {
    let digit = |byte: u8| match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    };
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut digest = [0_u8; 32];
    let (pairs, _) = bytes.as_chunks::<2>();
    for (slot, [high, low]) in digest.iter_mut().zip(pairs) {
        *slot = (digit(*high)? << 4) | digit(*low)?;
    }
    Some(digest)
}

/// The image read just before, kept to see whether the next one is the same.
struct Previous {
    index: usize,
    frame: RgbImage,
    reading: FrameReading,
}

impl Previous {
    fn same_pixels(&self, frame: &RgbImage) -> bool {
        self.frame.width() == frame.width()
            && self.frame.height() == frame.height()
            && self.frame.pixels() == frame.pixels()
    }

    /// Its reading for an image of the same pixels: each line taken from where
    /// this image took it, or from this image.
    fn reused(&self) -> FrameReading {
        let mut reading = self.reading.clone();
        for line in &mut reading.lines {
            line.reused_from = line.reused_from.or(Some(Origin::Image(self.index)));
        }
        reading
    }
}

fn read(
    layout: &Layout,
    backend: &impl Backend,
    stdout: &mut impl Write,
    options: &ReadOptions,
    images: &[PathBuf],
) -> Result<(), RunnerFailure> {
    let carried = match &options.carry {
        Some(path) => read_carry(path)?,
        None => Vec::new(),
    };
    // The build is proven before the greeting: the files are hashed, the
    // runtime is loaded and named, and only then does the greeting say which
    // build reads. VSift refuses a run whose greeting is not the build
    // `describe` reported (RV-2 finding 3).
    let digests = BuildDigests::of(layout)?;
    let runtime_version = backend.runtime_version(layout, &digests.runtime)?;
    write_record(
        stdout,
        &to_line(&Hello {
            record: "runner",
            protocol: PROTOCOL,
            runner_version: RUNNER_VERSION,
            runtime_version: &runtime_version,
            runtime_sha256: &digests.runtime,
            detector_sha256: &digests.detector,
            recognizer_sha256: &digests.recognizer,
        }),
    )?;
    let (mut session, dictionary) = backend.open(layout, options.threads)?;
    // Identical is today's only mode; a further one is matched here.
    let LineReuse::Identical = options.reuse;
    let mut cache = LineCache::with_carried(&carried);
    let mut previous: Option<Previous> = None;
    for (index, path) in images.iter().enumerate() {
        let frame = read_bounded(path, MAX_FILE_BYTES)
            .ok()
            .and_then(|bytes| decode_rgb8(&bytes).ok());
        let records = match frame {
            None => vec![image_error(index, RunnerFailure::ImageInvalid)],
            Some(frame) => match &previous {
                Some(before) if before.same_pixels(&frame) => reading_records(
                    index,
                    frame.width(),
                    frame.height(),
                    &before.reused(),
                    Some(before.index),
                ),
                _ => match read_frame_reusing(
                    &mut session,
                    &frame,
                    &dictionary,
                    &DetectionSettings::PP_OCR_V5,
                    options.max_lines,
                    &mut cache,
                    index,
                ) {
                    Ok(reading) => {
                        let records =
                            reading_records(index, frame.width(), frame.height(), &reading, None);
                        previous = Some(Previous {
                            index,
                            frame,
                            reading,
                        });
                        records
                    }
                    // A frame whose detection map would break its bound is the
                    // image's fault, not the models'.
                    Err(ReadError::Detection(DetectionError::InvalidSize)) => {
                        vec![image_error(index, RunnerFailure::ImageInvalid)]
                    }
                    Err(_) => vec![image_error(index, RunnerFailure::InferenceFailed)],
                },
            },
        };
        for record in records {
            write_record(stdout, &record)?;
        }
    }
    stdout.flush().map_err(|_| RunnerFailure::OutputFailed)
}

fn image_error(image: usize, failure: RunnerFailure) -> String {
    to_line(&ErrorRecord {
        record: "error",
        image: Some(image),
        code: failure.code(),
    })
}

/// Reads at most `limit` bytes of `path`; a longer file is refused.
fn read_bounded(path: &Path, limit: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit.saturating_add(1))
        .read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > limit {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    Ok(bytes)
}

/// The lower-case SHA-256 of a file of at most `limit` bytes, read in blocks.
pub(crate) fn file_sha256(path: &Path, limit: u64) -> io::Result<String> {
    let mut file = File::open(path)?.take(limit.saturating_add(1));
    let mut hasher = Sha256::new();
    let mut block = vec![0_u8; 64 * 1024];
    let mut total = 0_u64;
    loop {
        let read = file.read(&mut block)?;
        if read == 0 {
            break;
        }
        total = total.saturating_add(u64::try_from(read).unwrap_or(u64::MAX));
        if total > limit {
            return Err(io::Error::from(io::ErrorKind::InvalidData));
        }
        hasher.update(block.get(..read).unwrap_or_default());
    }
    Ok(hex(&hasher.finalize()))
}

#[cfg(test)]
mod tests;
