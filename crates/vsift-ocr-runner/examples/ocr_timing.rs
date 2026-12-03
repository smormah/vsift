//! Where one OCR reading's time goes: a measurement tool for hosted runners
//! only (`P16 OCR runner`, its `timing` job; never shipped, never run by `VSift`).
//!
//! It loads the runner's own folder as the runner does ([`Layout::beside`]) and
//! reads each PNG through the runner's own pipeline steps, timing each one:
//! file read, PNG decode, the detector's input, the detector, the boxes, the
//! line crops, and recognition (its inputs, the recogniser and decoding). Its
//! default variant is exactly `read_frame`'s pipeline, so its lines are the
//! runner's; the hosted job checks that against the runner's own `read`.
//!
//! Since runner 0.1.1 a session opened with `--threads <n>` holds a detector
//! of `n` threads and `n` one-thread recognisers (ADR 0030's note of
//! 2026-12-04). The `single` and `same-width` variants read every line on the
//! first recogniser, one after another, so they time a line's own cost;
//! `runner` times the runner's own `read_frame`, lines on all `n` at once.
//!
//! The variants answer what a faster pipeline would read:
//!
//! - `--max-side <n>`: the detector's frame reduced so its longer side is at
//!   most `n` (the shipped setting is 2,000);
//! - `--batching same-width`: lines whose recogniser input is the same width
//!   read together, so each line's input tensor is the one it gets alone;
//! - `--batching workers-<n>`: each line read alone, as the runner reads it,
//!   but the lines shared among `n` recognisers of one thread each, run at
//!   once (the detector keeps `--threads`).
//!
//! ```console
//! ocr_timing <runner-folder> --threads 1,2,4 --max-side 2000,1280 \
//!     --batching single,same-width frame-1.png frame-2.png
//! ```
//!
//! One JSON object a line goes to standard output: a `build` record (hashing
//! and runtime load), an `open` record per thread count (both models loaded),
//! and a `frame` record per image and variant with its timings and lines.

#![forbid(unsafe_code)]

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    io::{self, Write},
    num::NonZeroU16,
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};

use serde::Serialize;
use vsift_ocr_runner::{
    cli::{Backend, BuildDigests, Layout, MAX_LINES},
    detection::{DetectionSettings, detected_boxes, detection_input},
    image::{RgbImage, ratio},
    onnx::{OnnxRuntime, OnnxSession},
    pipeline::{Inference, MAX_LINE_CHARACTERS, MIN_CONFIDENCE, Model, read_frame},
    png::decode_rgb8,
    recognition::{
        Dictionary, LINE_HEIGHT, MIN_LINE_WIDTH, batches, decode_batch, line_image,
        recognition_input,
    },
};

/// Most lines one same-width recogniser call takes.
const SAME_WIDTH_BATCH: usize = 16;

/// How lines go to the recogniser.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Batching {
    /// One line a call, as the runner reads.
    Single,
    /// Lines of the same input width together, at most [`SAME_WIDTH_BATCH`].
    SameWidth,
    /// One line a call, the lines shared among this many one-thread recognisers.
    Workers(usize),
    /// The runner's own `read_frame`, timed whole.
    Runner,
}

impl Batching {
    fn label(self) -> String {
        match self {
            Self::Single => "single".to_owned(),
            Self::SameWidth => "same-width".to_owned(),
            Self::Workers(count) => format!("workers-{count}"),
            Self::Runner => "runner".to_owned(),
        }
    }

    const fn workers(self) -> usize {
        match self {
            Self::Workers(count) => count,
            Self::Single | Self::SameWidth | Self::Runner => 0,
        }
    }
}

/// Most recognisers `workers-<n>` may run at once.
const MAX_WORKERS: usize = 8;

struct Arguments {
    folder: PathBuf,
    threads: Vec<NonZeroU16>,
    max_sides: Vec<usize>,
    batchings: Vec<Batching>,
    images: Vec<PathBuf>,
}

#[derive(Serialize)]
struct BuildRecord {
    record: &'static str,
    hash_ms: f64,
    runtime_load_ms: f64,
    runtime_version: String,
}

#[derive(Serialize)]
struct OpenRecord {
    record: &'static str,
    threads: u16,
    open_ms: f64,
}

#[derive(Serialize)]
struct LineOut {
    x: usize,
    y: usize,
    width: usize,
    height: usize,
    text: String,
    confidence: f64,
}

/// Milliseconds spent in each step of one reading.
#[derive(Default, Serialize)]
struct Stages {
    file: f64,
    decode: f64,
    detect_input: f64,
    detect: f64,
    boxes: f64,
    crops: f64,
    recognise_input: f64,
    recognise: f64,
    recognise_decode: f64,
    /// The runner's whole `read_frame` (the `runner` variant only).
    pipeline: f64,
}

#[derive(Serialize)]
struct FrameRecord {
    record: &'static str,
    image: String,
    width: usize,
    height: usize,
    threads: u16,
    max_side: usize,
    batching: String,
    map_width: usize,
    map_height: usize,
    boxes: usize,
    recogniser_calls: usize,
    total_ms: f64,
    stages_ms: Stages,
    lines: Vec<LineOut>,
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
            eprintln!("ocr_timing: {message}");
            ExitCode::FAILURE
        }
    }
}

fn parse(arguments: &[OsString]) -> Result<Arguments, Failure> {
    let mut folder = None;
    let mut threads = vec![NonZeroU16::MIN];
    let mut max_sides = vec![DetectionSettings::PP_OCR_V5.max_side];
    let mut batchings = vec![Batching::Single];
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
                threads = list(value()?, |item| {
                    item.parse::<u16>().ok().and_then(NonZeroU16::new)
                })?;
            }
            "--max-side" => {
                max_sides = list(value()?, |item| {
                    item.parse::<usize>().ok().filter(|side| *side >= 32)
                })?;
            }
            "--batching" => {
                batchings = list(value()?, |item| match item {
                    "single" => Some(Batching::Single),
                    "same-width" => Some(Batching::SameWidth),
                    "runner" => Some(Batching::Runner),
                    other => other
                        .strip_prefix("workers-")
                        .and_then(|count| count.parse::<usize>().ok())
                        .filter(|count| (2..=MAX_WORKERS).contains(count))
                        .map(Batching::Workers),
                })?;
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
        max_sides,
        batchings,
        images,
    })
}

fn list<T>(value: &str, item: impl Fn(&str) -> Option<T>) -> Result<Vec<T>, Failure> {
    let parsed: Option<Vec<T>> = value.split(',').map(&item).collect();
    parsed
        .filter(|items| !items.is_empty())
        .ok_or_else(|| Failure::new(format!("{value} is not a list this tool accepts")))
}

fn milliseconds(duration: Duration) -> f64 {
    (duration.as_secs_f64() * 1_000_000.0).round() / 1_000.0
}

fn emit(record: &impl Serialize) -> Result<(), Failure> {
    let line = serde_json::to_string(record).map_err(|error| Failure::new(error.to_string()))?;
    let mut stdout = io::stdout().lock();
    stdout
        .write_all(line.as_bytes())
        .and_then(|()| stdout.write_all(b"\n"))
        .and_then(|()| stdout.flush())
        .map_err(|error| Failure::new(error.to_string()))
}

fn measure(arguments: &Arguments) -> Result<(), Failure> {
    let layout = Layout::beside(&arguments.folder);
    let started = Instant::now();
    let digests = BuildDigests::of(&layout)
        .map_err(|failure| Failure::new(format!("hashing failed: {}", failure.code())))?;
    let hashed = started.elapsed();
    let started = Instant::now();
    let runtime_version = OnnxRuntime
        .runtime_version(&layout, &digests.runtime)
        .map_err(|failure| Failure::new(format!("runtime load failed: {}", failure.code())))?;
    emit(&BuildRecord {
        record: "build",
        hash_ms: milliseconds(hashed),
        runtime_load_ms: milliseconds(started.elapsed()),
        runtime_version,
    })?;
    let most_workers = arguments
        .batchings
        .iter()
        .map(|batching| batching.workers())
        .max()
        .unwrap_or(0);
    let mut workers = Vec::with_capacity(most_workers);
    for _ in 0..most_workers {
        let (worker, _) = OnnxRuntime
            .open(&layout, NonZeroU16::MIN)
            .map_err(|failure| Failure::new(format!("open failed: {}", failure.code())))?;
        workers.push(worker);
    }
    for threads in &arguments.threads {
        let started = Instant::now();
        let (mut session, dictionary) = OnnxRuntime
            .open(&layout, *threads)
            .map_err(|failure| Failure::new(format!("open failed: {}", failure.code())))?;
        emit(&OpenRecord {
            record: "open",
            threads: threads.get(),
            open_ms: milliseconds(started.elapsed()),
        })?;
        for max_side in &arguments.max_sides {
            for batching in &arguments.batchings {
                let settings = DetectionSettings {
                    max_side: *max_side,
                    ..DetectionSettings::PP_OCR_V5
                };
                for image in &arguments.images {
                    let variant = Variant {
                        threads: *threads,
                        settings,
                        batching: *batching,
                    };
                    emit(&read_one(
                        &mut session,
                        &mut workers,
                        &dictionary,
                        image,
                        variant,
                    )?)?;
                }
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct Variant {
    threads: NonZeroU16,
    settings: DetectionSettings,
    batching: Batching,
}

/// `read_frame`'s pipeline with a clock around each step.
#[allow(
    clippy::too_many_lines,
    reason = "The steps are timed in the order the runner takes them; keep them in one place"
)]
fn read_one(
    inference: &mut impl Inference,
    workers: &mut [OnnxSession],
    dictionary: &Dictionary,
    path: &Path,
    variant: Variant,
) -> Result<FrameRecord, Failure> {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("image")
        .to_owned();
    let mut stages = Stages::default();
    let whole = Instant::now();
    let mut clock = Instant::now();
    let mut lap = |slot: &mut f64| {
        *slot += milliseconds(clock.elapsed());
        clock = Instant::now();
    };
    let bytes = fs::read(path).map_err(|error| Failure::new(format!("{name}: {error}")))?;
    lap(&mut stages.file);
    let frame = decode_rgb8(&bytes).map_err(|error| Failure::new(format!("{name}: {error}")))?;
    lap(&mut stages.decode);
    if variant.batching == Batching::Runner {
        let reading = read_frame(inference, &frame, dictionary, &variant.settings, MAX_LINES)
            .map_err(|error| Failure::new(format!("{name}: {error}")))?;
        lap(&mut stages.pipeline);
        return Ok(FrameRecord {
            record: "frame",
            image: name,
            width: frame.width(),
            height: frame.height(),
            threads: variant.threads.get(),
            max_side: variant.settings.max_side,
            batching: variant.batching.label(),
            map_width: 0,
            map_height: 0,
            boxes: reading.lines.len(),
            recogniser_calls: 0,
            total_ms: milliseconds(whole.elapsed()),
            stages_ms: stages,
            lines: reading
                .lines
                .iter()
                .map(|line| LineOut {
                    x: line.line.rect.x,
                    y: line.line.rect.y,
                    width: line.line.rect.width,
                    height: line.line.rect.height,
                    text: line.line.text.clone(),
                    confidence: (f64::from(line.line.confidence.clamp(0.0, 1.0)) * 10_000.0)
                        .round()
                        / 10_000.0,
                })
                .collect(),
        });
    }
    let (input, scale) = detection_input(&frame, &variant.settings)
        .map_err(|error| Failure::new(format!("{name}: {error}")))?;
    let (map_width, map_height) = (input.shape().get(3), input.shape().get(2));
    lap(&mut stages.detect_input);
    let map = inference
        .run(Model::Detector, &input)
        .map_err(|error| Failure::new(format!("{name}: {error}")))?;
    lap(&mut stages.detect);
    let boxes = detected_boxes(&map, &scale, &variant.settings)
        .map_err(|error| Failure::new(format!("{name}: {error}")))?;
    lap(&mut stages.boxes);
    let images = boxes
        .iter()
        .map(|detected| line_image(&frame, detected))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| Failure::new(format!("{name}: {error}")))?;
    lap(&mut stages.crops);
    let groups = match variant.batching {
        Batching::Single | Batching::Workers(_) | Batching::Runner => batches(&images),
        Batching::SameWidth => same_width_groups(&images),
    };
    let mut decoded: Vec<Option<(String, f32)>> = vec![None; images.len()];
    if let Batching::Workers(count) = variant.batching {
        let used = workers.get_mut(..count).unwrap_or_default();
        for (index, read) in read_in_parallel(used, &images, &groups, dictionary)
            .map_err(|message| Failure::new(format!("{name}: {message}")))?
        {
            if let Some(slot) = decoded.get_mut(index) {
                *slot = Some(read);
            }
        }
        lap(&mut stages.recognise);
    }
    for group in groups.iter().filter(|_| variant.batching.workers() == 0) {
        let members: Vec<&RgbImage> = group
            .iter()
            .filter_map(|index| images.get(*index))
            .collect();
        let tensor = recognition_input(&members)
            .map_err(|error| Failure::new(format!("{name}: {error}")))?;
        lap(&mut stages.recognise_input);
        let output = inference
            .run(Model::Recognizer, &tensor)
            .map_err(|error| Failure::new(format!("{name}: {error}")))?;
        lap(&mut stages.recognise);
        let reads = decode_batch(&output, members.len(), dictionary)
            .map_err(|error| Failure::new(format!("{name}: {error}")))?;
        for (index, read) in group.iter().zip(reads) {
            if let Some(slot) = decoded.get_mut(*index) {
                *slot = Some(read);
            }
        }
        lap(&mut stages.recognise_decode);
    }
    let total_ms = milliseconds(whole.elapsed());
    Ok(FrameRecord {
        record: "frame",
        image: name,
        width: frame.width(),
        height: frame.height(),
        threads: variant.threads.get(),
        max_side: variant.settings.max_side,
        batching: variant.batching.label(),
        map_width: map_width.copied().unwrap_or(0),
        map_height: map_height.copied().unwrap_or(0),
        boxes: boxes.len(),
        recogniser_calls: groups.len(),
        total_ms,
        stages_ms: stages,
        lines: kept_lines(&boxes, decoded),
    })
}

/// A line's index and its text and confidence.
type IndexedRead = (usize, (String, f32));

/// Each line alone, as the runner reads it, the groups dealt round-robin to the
/// `workers`, which run at once; the time includes building each input and
/// decoding each output.
fn read_in_parallel(
    workers: &mut [OnnxSession],
    images: &[RgbImage],
    groups: &[Vec<usize>],
    dictionary: &Dictionary,
) -> Result<Vec<IndexedRead>, String> {
    let count = workers.len().max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = workers
            .iter_mut()
            .enumerate()
            .map(|(worker, session)| {
                let mine: Vec<&Vec<usize>> = groups.iter().skip(worker).step_by(count).collect();
                scope.spawn(move || -> Result<Vec<IndexedRead>, String> {
                    let mut reads = Vec::new();
                    for group in mine {
                        let members: Vec<&RgbImage> = group
                            .iter()
                            .filter_map(|index| images.get(*index))
                            .collect();
                        let tensor =
                            recognition_input(&members).map_err(|error| error.to_string())?;
                        let output = session
                            .run(Model::Recognizer, &tensor)
                            .map_err(|error| error.to_string())?;
                        let decoded = decode_batch(&output, members.len(), dictionary)
                            .map_err(|error| error.to_string())?;
                        reads.extend(group.iter().copied().zip(decoded));
                    }
                    Ok(reads)
                })
            })
            .collect();
        let mut all = Vec::new();
        for handle in handles {
            all.extend(
                handle
                    .join()
                    .map_err(|_| "a recogniser thread stopped".to_owned())??,
            );
        }
        Ok(all)
    })
}

/// The lines `read_frame` keeps: confident, not blank, at most [`MAX_LINES`],
/// each cut at [`MAX_LINE_CHARACTERS`].
fn kept_lines(
    boxes: &[vsift_ocr_runner::detection::DetectedBox],
    decoded: Vec<Option<(String, f32)>>,
) -> Vec<LineOut> {
    boxes
        .iter()
        .zip(decoded)
        .filter_map(|(detected, read)| {
            let (text, confidence) = read?;
            (confidence >= MIN_CONFIDENCE && !text.trim().is_empty()).then(|| LineOut {
                x: detected.rect.x,
                y: detected.rect.y,
                width: detected.rect.width,
                height: detected.rect.height,
                text: text.chars().take(MAX_LINE_CHARACTERS).collect(),
                confidence: (f64::from(confidence.clamp(0.0, 1.0)) * 10_000.0).round() / 10_000.0,
            })
        })
        .take(MAX_LINES)
        .collect()
}

/// Lines grouped by the width `recognition_input` gives each alone, so every
/// line's part of the batch tensor is exactly its tensor alone.
fn same_width_groups(lines: &[RgbImage]) -> Vec<Vec<usize>> {
    let min_aspect = ratio(MIN_LINE_WIDTH, LINE_HEIGHT);
    let mut by_width: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (index, line) in lines.iter().enumerate() {
        let aspect = ratio(line.width(), line.height()).max(min_aspect);
        let width = vsift_ocr_runner::image::floor_index(
            vsift_ocr_runner::image::index_to_f32(LINE_HEIGHT) * aspect,
        );
        by_width.entry(width).or_default().push(index);
    }
    by_width
        .into_values()
        .flat_map(|indices| {
            indices
                .chunks(SAME_WIDTH_BATCH)
                .map(<[usize]>::to_vec)
                .collect::<Vec<_>>()
        })
        .collect()
}
