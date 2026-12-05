//! How often a call's line images repeat: a measurement tool for hosted
//! runners only (`P16 OCR runner`, its `repeats` job; never shipped, never run
//! by `VSift`). It decides whether reading each identical line once is worth a
//! runner release (0.4.1, story Q8).
//!
//! It loads the runner's own folder as the runner does ([`Layout::beside`]),
//! and for each PNG, in the order given, runs the runner's own detection and
//! line crops ([`detection_input`], the detector, [`detected_boxes`],
//! [`line_image`]). It never runs the recogniser. The frames are taken in
//! groups of `--batch` (eight, as `VSift` hands them to one runner process),
//! and it counts:
//!
//! - frames whose pixels equal an earlier frame's, in the same group and
//!   anywhere in the list;
//! - lines (every detected box, since the recogniser runs once for each)
//!   whose crop equals an earlier crop's, in the same group and anywhere;
//! - the same for the recogniser's input width, which its work grows with.
//!
//! Two crops are equal when their width, height and every pixel are; the
//! comparison is of SHA-256 digests of those. A crop's recogniser input is a
//! function of its pixels alone (one line a batch), so equal crops get equal
//! readings.
//!
//! ```console
//! ocr_repeats <runner-folder> --threads 2 --batch 8 frame-000.png frame-001.png
//! ```
//!
//! One JSON object goes to standard output: counts only, never a picture or
//! any text that was on screen.

#![forbid(unsafe_code)]

use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    io::{self, Write},
    num::NonZeroU16,
    path::PathBuf,
    process::ExitCode,
};

use serde::Serialize;
use sha2::{Digest, Sha256};
use vsift_ocr_runner::{
    cli::{Backend, BuildDigests, Layout},
    detection::{DetectionSettings, detected_boxes, detection_input},
    image::RgbImage,
    onnx::OnnxRuntime,
    pipeline::{Inference, Model},
    png::decode_rgb8,
    recognition::{line_image, recognition_input},
};

/// The frames `VSift` hands one runner process at most.
const DEFAULT_BATCH: usize = 8;

struct Arguments {
    folder: PathBuf,
    threads: NonZeroU16,
    batch: usize,
    images: Vec<PathBuf>,
}

/// Counts of one kind of item: all of them, those equal to an earlier one in
/// the same group, and those equal to an earlier one anywhere.
#[derive(Default, Serialize)]
struct Repeats {
    total: u64,
    repeat_in_batch: u64,
    repeat_in_call: u64,
}

impl Repeats {
    fn count(&mut self, weight: u64, in_batch: bool, in_call: bool) {
        self.total += weight;
        if in_batch {
            self.repeat_in_batch += weight;
        }
        if in_call {
            self.repeat_in_call += weight;
        }
    }
}

#[derive(Serialize)]
struct Report {
    record: &'static str,
    batch: usize,
    batches: usize,
    frames: Repeats,
    lines: Repeats,
    recogniser_width: Repeats,
}

#[derive(Debug)]
struct Failure(String);

impl Failure {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

fn main() -> ExitCode {
    let arguments: Vec<OsString> = std::env::args_os().skip(1).collect();
    match parse(&arguments).and_then(|parsed| measure(&parsed)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure(message)) => {
            eprintln!("ocr_repeats: {message}");
            ExitCode::FAILURE
        }
    }
}

fn parse(arguments: &[OsString]) -> Result<Arguments, Failure> {
    let mut folder = None;
    let mut threads = NonZeroU16::MIN;
    let mut batch = DEFAULT_BATCH;
    let mut images = Vec::new();
    let mut rest = arguments.iter();
    while let Some(argument) = rest.next() {
        let text = argument
            .to_str()
            .ok_or_else(|| Failure::new("an argument is not UTF-8"))?;
        let mut value = || {
            rest.next()
                .and_then(|value| value.to_str())
                .ok_or_else(|| Failure::new(format!("{text} needs a value")))
        };
        match text {
            "--threads" => {
                threads = value()?
                    .parse::<u16>()
                    .ok()
                    .and_then(NonZeroU16::new)
                    .ok_or_else(|| Failure::new("--threads is a whole number above 0"))?;
            }
            "--batch" => {
                batch = value()?
                    .parse::<usize>()
                    .ok()
                    .filter(|size| *size > 0)
                    .ok_or_else(|| Failure::new("--batch is a whole number above 0"))?;
            }
            _ if folder.is_none() => folder = Some(PathBuf::from(argument)),
            _ => images.push(PathBuf::from(argument)),
        }
    }
    let folder = folder.ok_or_else(|| Failure::new("the runner folder is missing"))?;
    if images.is_empty() {
        return Err(Failure::new("no image given"));
    }
    Ok(Arguments {
        folder,
        threads,
        batch,
        images,
    })
}

/// SHA-256 of an image's width, height and pixels.
fn image_digest(image: &RgbImage) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(
        u64::try_from(image.width())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    hasher.update(
        u64::try_from(image.height())
            .unwrap_or(u64::MAX)
            .to_le_bytes(),
    );
    hasher.update(image.pixels());
    hasher.finalize().into()
}

fn measure(arguments: &Arguments) -> Result<(), Failure> {
    let layout = Layout::beside(&arguments.folder);
    let digests = BuildDigests::of(&layout)
        .map_err(|failure| Failure::new(format!("hashing failed: {}", failure.code())))?;
    OnnxRuntime
        .runtime_version(&layout, &digests.runtime)
        .map_err(|failure| Failure::new(format!("runtime load failed: {}", failure.code())))?;
    let (mut session, _) = OnnxRuntime
        .open(&layout, arguments.threads)
        .map_err(|failure| Failure::new(format!("open failed: {}", failure.code())))?;
    let settings = DetectionSettings::PP_OCR_V5;
    let mut report = Report {
        record: "repeats",
        batch: arguments.batch,
        batches: arguments.images.len().div_ceil(arguments.batch),
        frames: Repeats::default(),
        lines: Repeats::default(),
        recogniser_width: Repeats::default(),
    };
    let mut frames_in_call = HashSet::new();
    let mut lines_in_call = HashSet::new();
    for group in arguments.images.chunks(arguments.batch) {
        let mut frames_in_batch = HashSet::new();
        let mut lines_in_batch = HashSet::new();
        for (number, path) in group.iter().enumerate() {
            // Failures name the frame by its place only, never its path.
            let fail = |step: &str| Failure::new(format!("{step} failed on a frame ({number})"));
            let bytes = fs::read(path).map_err(|_| fail("reading"))?;
            let frame = decode_rgb8(&bytes).map_err(|_| fail("decoding"))?;
            let digest = image_digest(&frame);
            report.frames.count(
                1,
                !frames_in_batch.insert(digest),
                !frames_in_call.insert(digest),
            );
            let (input, scale) = detection_input(&frame, &settings).map_err(|_| fail("input"))?;
            let map = session
                .run(Model::Detector, &input)
                .map_err(|_| fail("detection"))?;
            let boxes = detected_boxes(&map, &scale, &settings).map_err(|_| fail("boxes"))?;
            for detected in &boxes {
                let line = line_image(&frame, detected).map_err(|_| fail("cropping"))?;
                let width = recognition_input(&[&line])
                    .ok()
                    .and_then(|tensor| tensor.shape().get(3).copied())
                    .and_then(|width| u64::try_from(width).ok())
                    .unwrap_or(0);
                let digest = image_digest(&line);
                let in_batch = !lines_in_batch.insert(digest);
                let in_call = !lines_in_call.insert(digest);
                report.lines.count(1, in_batch, in_call);
                report.recogniser_width.count(width, in_batch, in_call);
            }
        }
    }
    let line = serde_json::to_string(&report).map_err(|error| Failure::new(error.to_string()))?;
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(line.as_bytes())
        .and_then(|()| stdout.write_all(b"\n"))
        .and_then(|()| stdout.flush())
        .map_err(|error| Failure::new(error.to_string()))
}
