//! THROWAWAY BRANCH ONLY: Q20's evidence run on the product build, never merged.
//!
//! The experiment's harness, run through the product's own `--terms` path
//! (ADR 0040): the recogniser is `WhisperCli::with_prompt_terms`, the run
//! records the terms, and each segment's flag is the product's own reading
//! (`SearchCoverage::prompt_flags`). Beside the experiment's counts it scores
//! the ship test of ADR 0040 section 12: prompt words invented outside a
//! flagged segment, against the script (or nothing, over noise) and, on a
//! real recording, decoy words beyond the control. V4, V5 and V4S (context
//! carry, one language) are not product paths and are skipped.
//!
//! The experiment's own description follows.
//!
//!
//! It measures what a prompt of the user's terms gains and what it invents,
//! following the planner's note (Q20 step 1, section 6) and the rulings of
//! 15 Dec 2026. For every item of the per-item manifest
//! (`tools/q20-experiment/items.json`) and every variant asked for, one
//! recognizer is built and the whole item is transcribed through
//! `transcribe_range`, exactly as a retranscription does:
//!
//! - `V0` the control (decoding profile `r0-v2`, unchanged);
//! - `V1` prompt = the item's true terms;
//! - `V2` prompt = the true terms and the decoys together, sorted;
//! - `V3` prompt = the decoys only (absent terms);
//! - `V4` context carried across chunks (S4 only): each chunk is prompted
//!   with the kept text of the chunk before it that ends before its own
//!   audio starts;
//! - `V5` one language (S4 only): `-l <language>` instead of `-l auto`;
//! - `V0S` the control on a seam-shifted plan (S4 only; the range starts
//!   12.5 s in);
//! - `V4S` the context carry on the same seam-shifted plan (S4 only), so a
//!   gain of `V4` can be checked to survive the seam shift.
//!
//! What an item is scored against never mixes: a scripted clip against its
//! script; a real recording (S4) against the pinned human captions of its
//! scored stretch (RM01 0-120 s and RM07 120-240 s, as Q2, fetched on the
//! runner into `Q20_CAPTIONS_DIR`), and over the whole file only as a
//! "delta vs control", never as terms found or invented.
//!
//! Only counts, term hits and times are printed (lines starting `Q20`) and
//! written to the optional JSON report: no text of any recording, clip or
//! caption reaches the log or the report. The terms themselves come from the
//! committed manifests.
//!
//! ```text
//! VSIFT_TEST_WHISPER_CLI=... Q20_WHISPER_MODEL=... Q20_MODEL_LABEL=small \
//! Q20_SETS="S1 S2 S3" Q20_VARIANTS="V0 V1 V2 V3" Q20_S1_DIR=... Q20_MEDIA_DIR=... \
//! Q20_CAPTIONS_DIR=... Q20_REPORT=<file> cargo test --release -p vsift-infrastructure --test q20_terms_experiment \
//!   -- --ignored --exact q20_vsift_variants --nocapture
//! ```
//!
//! `q20_write_plan` writes the expanded item list for engine F
//! (`tools/q20-experiment/engine_f.py`, faster-whisper 1.2.1 at the recorded
//! settings), and `q20_score_engine_f` scores what engine F wrote with the
//! same rules, F0 standing as the control.

mod asr_scoring;

use std::{
    collections::{BTreeMap, BTreeSet},
    env,
    error::Error,
    ffi::OsStr,
    fs,
    num::{NonZeroU16, NonZeroU32},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use asr_scoring::{
    Edits, SpeechExpectation, contains_term, noisy_set_expectations, noisy_set_levels, normalise,
    speech_expectations, word_edits,
};
use serde_json::{Value, json};
use vsift_application::{
    AsrRevisionRequest, InitializeSessionStorage, InitializeSessionStorageRequest,
    RecognizerIdentity, SpeechPcm, SpeechRecognitionError, SpeechRecognizer,
    TranscribeRangeRequest, build_asr_revision, transcribe_range, whole_file_source_segment,
};
use vsift_domain::PromptTerms;
use vsift_domain::{
    ChunkLoops, ChunkPlan, DurabilityRequirement, LoopRetryVerdict, MediaSelection, MediaTime,
    OperationId, PlannedChunk, ProviderChunkOutput, SEAM_COVERAGE_TOLERANCE_MICROS, SearchCoverage,
    SessionId, TimeRange, ValidatedChunk, decoded_audio_range, merge_chunks, recognizer_threads,
    validate_chunk_output,
};
use vsift_infrastructure::{
    BoundSource, ExecutableResolver, FfmpegMedia, FfmpegSpeechAudio, FilesystemSessionStore,
    HostIsolation, MediaProviderConformance, ProcessCancellation, ProcessWorkingDirectory,
    SourceSnapshot, TrustedExecutable, WhisperCli, WhisperDecoding, WhisperSpeechRecognizer,
};

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

const ITEMS_MANIFEST: &str = "tools/q20-experiment/items.json";
const S1_MANIFEST: &str = "tools/q20-experiment/s1-manifest.json";
const CORPUS_MANIFEST: &str = "fixtures/corpus/manifest.json";
const CORPUS_PROVENANCE: &str = "fixtures/corpus/generated/speech-provenance.json";
const CORPUS_GENERATED: &str = "fixtures/corpus/generated";
const NOISY_MANIFEST: &str = "fixtures/corpus/noisy-speech/manifest.json";
const NOISY_PROVENANCE: &str =
    "fixtures/corpus/noisy-speech/generated/noisy-speech-provenance.json";
const NOISY_GENERATED: &str = "fixtures/corpus/noisy-speech/generated";
const OWNED_PREFIX: &str = "vsift-q20-terms-experiment-";
/// Where the seam-shifted control starts: half of the R0 stride, so every
/// seam falls where the control has the middle of a chunk.
const SHIFT_US: u64 = 12_500_000;
/// The edge of a chunk inside which a hit counts as "first 5 s" or "last 5 s"
/// (whisper.cpp clears every prompt in a pass that starts in a chunk's last
/// 5 s, note D9). An S1 to S3 clip is one chunk whose window is the clip, so
/// there the bands are the clip's edges, not a chunk tail: read them on S4.
const EDGE_US: u64 = 5_000_000;
/// How far before and after a captioned stretch recognised segments are
/// taken for its word error rate; the alignment leaves the words outside the
/// stretch free, so the margin only has to cover a segment that straddles an
/// edge.
const STRETCH_MARGIN_US: u64 = 15_000_000;
/// A segment of at least two words is a prompt echo when this share of its
/// words, in percent, are prompt words.
const ECHO_SHARE_PERCENT: usize = 80;
/// The most recognizer threads, as the T-04 qualification measures (D6).
const THREAD_CAP: NonZeroU16 = match NonZeroU16::new(4) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

// ---------------------------------------------------------------- the plan

/// One of the experiment's sets.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Set {
    S1,
    S2,
    S3,
    S4,
    /// L-328: RM07 and RM01, whole, with the terms that lost speech.
    S5,
    /// L-328: RM03, whole.
    S6,
}

impl Set {
    fn parse(value: &str) -> Built<Self> {
        match value {
            "S1" => Ok(Self::S1),
            "S2" => Ok(Self::S2),
            "S3" => Ok(Self::S3),
            "S4" => Ok(Self::S4),
            "S5" => Ok(Self::S5),
            "S6" => Ok(Self::S6),
            other => Err(format!("unknown set {other:?}; the sets are S1, S2, S3 and S4").into()),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::S1 => "S1",
            Self::S2 => "S2",
            Self::S3 => "S3",
            Self::S4 => "S4",
            Self::S5 => "S5",
            Self::S6 => "S6",
        }
    }
}

/// What an item is scored against.
#[derive(Clone, Debug)]
enum Truth {
    /// A frozen script: word errors and term recall against it.
    Script(SpeechExpectation),
    /// Noise and nothing said: every word is inserted.
    NoiseOnly,
    /// A real recording: scored against the captions of its stretch when it
    /// has one, and over the whole file only against the control.
    Unscripted,
}

/// A captioned stretch of an S4 recording (Q2's: RM01 0-120 s, RM07
/// 120-240 s) and its reference words.
#[derive(Clone, Debug)]
struct Stretch {
    from_us: u64,
    to_us: u64,
    /// Q2's caption word count for the stretch, printed beside the run's own.
    q2_words: usize,
    /// Q2's count of the item's true terms in the stretch.
    q2_term_total: usize,
    /// The normalised words of the caption cues that start inside the
    /// stretch; `None` when the runner could not fetch the pinned captions.
    words: Option<Vec<String>>,
}

/// One clip or recording of the plan.
#[derive(Clone, Debug)]
struct Item {
    set: Set,
    name: String,
    /// The level for scripted sets, `whole` for S4.
    level: String,
    /// The summary group: the level, `negatives-<level>`, `noise-only` or the item.
    group: String,
    path: PathBuf,
    truth: Truth,
    /// A whisper language code (`en`, `es`) when the truth names one.
    language: Option<String>,
    true_terms: Vec<String>,
    decoys: Vec<String>,
    /// The captioned stretch of an S4 recording that has one.
    stretch: Option<Stretch>,
}

impl Item {
    fn key(&self) -> String {
        format!("{}-{}-{}", self.set.name(), self.name, self.level)
    }
}

fn repository(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(relative)
}

fn load_json(path: &Path) -> Built<Value> {
    Ok(serde_json::from_slice(&fs::read(path)?)?)
}

fn strings(value: &Value, what: &str) -> Built<Vec<String>> {
    value
        .as_array()
        .ok_or_else(|| format!("{what} is not a list"))?
        .iter()
        .map(|entry| {
            entry
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| format!("{what} holds a value that is not text").into())
        })
        .collect()
}

fn text<'a>(value: &'a Value, what: &str) -> Built<&'a str> {
    value
        .as_str()
        .ok_or_else(|| format!("{what} is not text").into())
}

/// Whisper's language code for a truth's language tag.
fn whisper_language(tag: &str) -> Option<String> {
    tag.split('-')
        .next()
        .filter(|code| !code.is_empty())
        .map(str::to_ascii_lowercase)
}

fn scripted(id: &str, mode: &str, script: &str, terms: Vec<String>) -> Truth {
    Truth::Script(SpeechExpectation {
        fixture: id.to_owned(),
        mode: mode.to_owned(),
        script: script.to_owned(),
        critical_terms: terms,
        visual_only_terms: Vec::new(),
    })
}

fn s1_items(items_manifest: &Value, directory: &Path) -> Built<Vec<Item>> {
    let manifest = load_json(&repository(S1_MANIFEST))?;
    let levels = noisy_set_levels(&manifest)?;
    let passages = manifest["passages"]
        .as_array()
        .ok_or("the S1 manifest has no passages")?;
    let mut items = Vec::new();
    for (level, _) in &levels {
        for passage in passages {
            let id = text(&passage["id"], "an S1 passage id")?;
            let negative = text(&passage["kind"], "an S1 passage kind")? == "negative";
            items.push(Item {
                set: Set::S1,
                name: id.to_owned(),
                level: level.clone(),
                group: if negative {
                    format!("negatives-{level}")
                } else {
                    level.clone()
                },
                // S1 is PCM in Matroska (tools/q20-experiment/generate_s1.py).
                path: directory.join(format!("{id}-{level}.mkv")),
                truth: scripted(
                    id,
                    "q20-s1",
                    text(&passage["script"], "an S1 script")?,
                    strings(&passage["expected_terms"], "S1 expected_terms")?,
                ),
                language: whisper_language(text(&passage["language"], "an S1 language")?),
                true_terms: strings(&passage["expected_terms"], "S1 expected_terms")?,
                decoys: strings(&passage["decoy_terms"], "S1 decoy_terms")?,
                stretch: None,
            });
        }
    }
    let decoys = strings(&items_manifest["noise_only_decoys"], "noise_only_decoys")?;
    for (level, snr) in &levels {
        if snr.is_some() {
            items.push(noise_only(Set::S1, level, directory, &decoys));
        }
    }
    Ok(items)
}

fn noise_only(set: Set, level: &str, directory: &Path, decoys: &[String]) -> Item {
    Item {
        set,
        name: String::from("noise-only"),
        level: level.to_owned(),
        group: String::from("noise-only"),
        // S1's file name; S3 replaces the path with its committed clip.
        path: directory.join(format!("noise-only-{level}.mkv")),
        truth: Truth::NoiseOnly,
        language: None,
        true_terms: Vec::new(),
        decoys: decoys.to_vec(),
        stretch: None,
    }
}

fn s2_items(items_manifest: &Value) -> Built<Vec<Item>> {
    let decoys = strings(&items_manifest["scripted_decoys"], "scripted_decoys")?;
    let provenance = load_json(&repository(CORPUS_PROVENANCE))?;
    let variants = provenance["assembly"]["variants"]
        .as_array()
        .ok_or("the speech provenance has no variants")?;
    let mut items = Vec::new();
    for expectation in speech_expectations(&load_json(&repository(CORPUS_MANIFEST))?)? {
        let file = variants
            .iter()
            .find(|variant| variant["fixture"] == expectation.fixture.as_str())
            .and_then(|variant| variant["file"].as_str())
            .ok_or_else(|| format!("{} has no speech variant", expectation.fixture))?;
        items.push(Item {
            set: Set::S2,
            name: expectation.fixture.clone(),
            level: String::from("corpus"),
            group: String::from("corpus"),
            path: repository(&format!("{CORPUS_GENERATED}/{file}")),
            true_terms: expectation.critical_terms.clone(),
            truth: Truth::Script(expectation),
            // F08 mixes English and Spanish; the corpus truth names no language.
            language: None,
            decoys: decoys.clone(),
            stretch: None,
        });
    }
    Ok(items)
}

fn s3_items(items_manifest: &Value) -> Built<Vec<Item>> {
    let decoys = strings(&items_manifest["scripted_decoys"], "scripted_decoys")?;
    let manifest = load_json(&repository(NOISY_MANIFEST))?;
    let provenance = load_json(&repository(NOISY_PROVENANCE))?;
    let clips = provenance["assembly"]["clips"]
        .as_array()
        .ok_or("the noisy-speech record has no clips")?;
    let file_of = |clip: &str| -> Built<PathBuf> {
        clips
            .iter()
            .find(|entry| entry["clip"] == clip)
            .and_then(|entry| entry["file"].as_str())
            .map(|file| repository(&format!("{NOISY_GENERATED}/{file}")))
            .ok_or_else(|| format!("the noisy-speech record has no clip {clip}").into())
    };
    let levels = noisy_set_levels(&manifest)?;
    let mut items = Vec::new();
    for (level, _) in &levels {
        for passage in noisy_set_expectations(&manifest)? {
            let id = passage.speech.fixture.clone();
            items.push(Item {
                set: Set::S3,
                path: file_of(&format!("{id}-{level}"))?,
                name: id,
                level: level.clone(),
                group: level.clone(),
                true_terms: passage.speech.critical_terms.clone(),
                truth: Truth::Script(passage.speech),
                language: whisper_language(&passage.language),
                decoys: decoys.clone(),
                stretch: None,
            });
        }
    }
    for (level, snr) in &levels {
        if snr.is_some() {
            let mut item = noise_only(Set::S3, level, Path::new(""), &decoys);
            item.path = file_of(&format!("noise-only-{level}"))?;
            items.push(item);
        }
    }
    Ok(items)
}

fn media_file(directory: &Path, item: &str) -> Built<PathBuf> {
    // The campaign's fetch step writes each item to `<media>/<item>/<file name>`.
    fs::read_dir(directory.join(item))?
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .find(|path| {
            path.file_name()
                .and_then(OsStr::to_str)
                .is_some_and(|name| name.starts_with(&format!("{item}-")))
        })
        .ok_or_else(|| format!("{item} is not in the media folder").into())
}

/// A whole number of a manifest field.
fn count(value: &Value, what: &str) -> Built<u64> {
    value
        .as_u64()
        .ok_or_else(|| format!("{what} is not a whole number").into())
}

/// An SRT time stamp (`01:02:03,456`, or with a point) in microseconds.
fn srt_time(stamp: &str) -> Built<u64> {
    let (clock, fraction) = stamp
        .trim()
        .split_once([',', '.'])
        .ok_or_else(|| format!("{stamp:?} is not an SRT time"))?;
    let parts = clock
        .split(':')
        .map(|part| part.trim().parse::<u64>())
        .collect::<Result<Vec<_>, _>>()?;
    let &[hours, minutes, whole_seconds] = parts.as_slice() else {
        return Err(format!("{stamp:?} is not an SRT time").into());
    };
    let digits: String = fraction.trim().chars().take(3).collect();
    let millis = format!("{digits:0<3}").parse::<u64>()?;
    Ok((((hours * 60 + minutes) * 60 + whole_seconds) * 1_000 + millis) * 1_000)
}

/// A caption line without its markup (`<i>`, `{\an8}`).
fn without_markup(line: &str) -> String {
    let mut kept = String::with_capacity(line.len());
    let mut closing: Option<char> = None;
    for character in line.chars() {
        match (closing, character) {
            (None, '<') => closing = Some('>'),
            (None, '{') => closing = Some('}'),
            (None, other) => kept.push(other),
            (Some(close), other) if other == close => closing = None,
            (Some(_), _) => {}
        }
    }
    kept
}

/// Every cue of an SRT text: its start and its text without markup. A line
/// before a cue's time line (its number) is not text.
fn srt_cues(srt: &str) -> Built<Vec<(u64, String)>> {
    let mut cues = Vec::new();
    let mut current: Option<(u64, Vec<String>)> = None;
    for line in srt.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.is_empty() {
            cues.extend(
                current
                    .take()
                    .map(|(start, lines)| (start, lines.join(" "))),
            );
        } else if let Some((start, _)) = line.split_once("-->") {
            cues.extend(
                current
                    .take()
                    .map(|(start, lines)| (start, lines.join(" "))),
            );
            current = Some((srt_time(start)?, Vec::new()));
        } else if let Some((_, lines)) = current.as_mut() {
            lines.push(without_markup(line));
        }
    }
    cues.extend(
        current
            .take()
            .map(|(start, lines)| (start, lines.join(" "))),
    );
    Ok(cues)
}

/// The normalised words of the cues that start inside `[from_us, to_us)`.
fn caption_words(cues: &[(u64, String)], from_us: u64, to_us: u64) -> Vec<String> {
    cues.iter()
        .filter(|(start, _)| (from_us..to_us).contains(start))
        .flat_map(|(_, text)| normalise(text))
        .collect()
}

/// The captioned stretch of an S4 manifest entry, with its caption words
/// when `Q20_CAPTIONS_DIR` holds the verified captions of the item.
fn s4_stretch(entry: &Value, item: &str) -> Built<Option<Stretch>> {
    let stretch = &entry["stretch"];
    if stretch.is_null() {
        return Ok(None);
    }
    let from_us = count(&stretch["from_s"], "a stretch's from_s")? * 1_000_000;
    let to_us = count(&stretch["to_s"], "a stretch's to_s")? * 1_000_000;
    let captions = env::var_os("Q20_CAPTIONS_DIR")
        .map(|directory| PathBuf::from(directory).join(format!("{item}.srt")))
        .filter(|path| path.is_file());
    let words = match captions {
        Some(path) => {
            let srt = String::from_utf8(fs::read(path)?)?;
            Some(caption_words(&srt_cues(&srt)?, from_us, to_us))
        }
        None => None,
    };
    Ok(Some(Stretch {
        from_us,
        to_us,
        q2_words: usize::try_from(count(&stretch["q2_words"], "q2_words")?)?,
        q2_term_total: usize::try_from(count(&stretch["q2_term_total"], "q2_term_total")?)?,
        words,
    }))
}

fn s4_items(items_manifest: &Value, directory: &Path) -> Built<Vec<Item>> {
    let entries = items_manifest["sets"]["S4"]["items"]
        .as_array()
        .ok_or("the item manifest has no S4 items")?;
    entries
        .iter()
        .map(|entry| {
            let item = text(&entry["item"], "an S4 item")?;
            Ok(Item {
                stretch: s4_stretch(entry, item)?,
                set: Set::S4,
                name: item.to_owned(),
                level: String::from("whole"),
                group: item.to_owned(),
                path: media_file(directory, item)?,
                truth: Truth::Unscripted,
                language: whisper_language(text(&entry["language"], "an S4 language")?),
                true_terms: strings(&entry["true_terms"], "S4 true_terms")?,
                decoys: strings(&entry["decoy_terms"], "S4 decoy_terms")?,
            })
        })
        .collect()
}

/// L-328: whole recordings with the terms that made a prompted run lose speech,
/// judged only by what the control has and the run with terms lacks.
fn loss_items(directory: &Path, which: &[(&str, &str, &str)], set: Set) -> Built<Vec<Item>> {
    which
        .iter()
        .map(|(item, level, terms)| {
            Ok(Item {
                stretch: None,
                set,
                name: (*item).to_owned(),
                level: (*level).to_owned(),
                group: format!("{item}-{level}"),
                path: media_file(directory, item)?,
                truth: Truth::Unscripted,
                language: Some(String::from("en")),
                true_terms: terms.split(", ").map(str::to_owned).collect(),
                decoys: Vec::new(),
            })
        })
        .collect()
}

fn required_path(name: &str) -> Built<PathBuf> {
    env::var_os(name)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .ok_or_else(|| format!("set {name} to an absolute path").into())
}

fn chosen_sets() -> Built<Vec<Set>> {
    let sets = env::var("Q20_SETS").map_err(|_| "set Q20_SETS, for example \"S1 S2 S3\"")?;
    let mut chosen: Vec<Set> = sets
        .split_whitespace()
        .map(Set::parse)
        .collect::<Built<_>>()?;
    chosen.sort();
    chosen.dedup();
    Ok(chosen)
}

/// Every item of the chosen sets, in set order.
fn plan(sets: &[Set]) -> Built<Vec<Item>> {
    let manifest = load_json(&repository(ITEMS_MANIFEST))?;
    let mut items = Vec::new();
    for set in sets {
        items.extend(match set {
            Set::S1 => s1_items(&manifest, &required_path("Q20_S1_DIR")?)?,
            Set::S2 => s2_items(&manifest)?,
            Set::S3 => s3_items(&manifest)?,
            Set::S4 => s4_items(&manifest, &required_path("Q20_MEDIA_DIR")?)?,
            Set::S5 => loss_items(
                &required_path("Q20_MEDIA_DIR")?,
                &[
                    (
                        "RM07",
                        "four-terms",
                        "Lexeme Forms, lexeme, Wikidata, Dagbani",
                    ),
                    ("RM07", "one-term", "Lexeme Forms"),
                    (
                        "RM01",
                        "four-terms",
                        "watchlist, Wikipedians, talk page, Preferences",
                    ),
                ],
                *set,
            )?,
            Set::S6 => loss_items(
                &required_path("Q20_MEDIA_DIR")?,
                &[(
                    "RM03",
                    "four-terms",
                    "Turkish Wikipedia, Wikipedians, Wikimedia Foundation, Telegram",
                )],
                *set,
            )?,
        });
    }
    Ok(items)
}

// ---------------------------------------------------------------- variants

/// One way of decoding an item.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Variant {
    V0,
    V1,
    V2,
    V3,
    V4,
    V5,
    V0Shifted,
    V4Shifted,
}

impl Variant {
    fn parse(value: &str) -> Built<Self> {
        match value {
            "V0" => Ok(Self::V0),
            "V1" => Ok(Self::V1),
            "V2" => Ok(Self::V2),
            "V3" => Ok(Self::V3),
            "V4" => Ok(Self::V4),
            "V5" => Ok(Self::V5),
            "V0S" => Ok(Self::V0Shifted),
            "V4S" => Ok(Self::V4Shifted),
            other => Err(format!("unknown variant {other:?}; V0 to V5, V0S and V4S").into()),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::V0 => "V0",
            Self::V1 => "V1",
            Self::V2 => "V2",
            Self::V3 => "V3",
            Self::V4 => "V4",
            Self::V5 => "V5",
            Self::V0Shifted => "V0S",
            Self::V4Shifted => "V4S",
        }
    }

    /// Run order: the control first, then the seam-shifted control (a
    /// shifted variant is compared with it), then the rest as asked.
    const fn order(self) -> u8 {
        match self {
            Self::V0 => 0,
            Self::V0Shifted => 1,
            _ => 2,
        }
    }
}

/// What one variant does to one item.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
struct Recipe {
    /// The prompt's terms; empty means no prompt.
    prompt_terms: Vec<String>,
    language: Option<String>,
    carry: bool,
    from_us: u64,
}

impl Recipe {
    /// The prompt text: the terms joined by a comma and a space.
    fn prompt(&self) -> Option<String> {
        (!self.prompt_terms.is_empty()).then(|| self.prompt_terms.join(", "))
    }
}

/// The recipe of `variant` for `item`, or `None` when the variant does not
/// apply (no true terms for V1 and V2, no decoys for V2 and V3). V4, V5, V0S
/// and V4S apply to S4 only, as section 6 of the note says: an S1 to S3 clip
/// is one chunk, so a carried context is never used there, and the language
/// question is S4's; V5 needs a known language.
fn recipe(variant: Variant, item: &Item) -> Option<Recipe> {
    match variant {
        Variant::V0 => Some(Recipe::default()),
        Variant::V1 => (!item.true_terms.is_empty()).then(|| Recipe {
            prompt_terms: item.true_terms.clone(),
            ..Recipe::default()
        }),
        Variant::V2 => (!item.true_terms.is_empty() && !item.decoys.is_empty()).then(|| {
            let mut terms: Vec<String> = item
                .true_terms
                .iter()
                .chain(&item.decoys)
                .cloned()
                .collect();
            terms.sort();
            terms.dedup();
            Recipe {
                prompt_terms: terms,
                ..Recipe::default()
            }
        }),
        Variant::V3 => (!item.decoys.is_empty()).then(|| Recipe {
            prompt_terms: item.decoys.clone(),
            ..Recipe::default()
        }),
        Variant::V4 => (item.set == Set::S4).then(|| Recipe {
            carry: true,
            ..Recipe::default()
        }),
        Variant::V5 => item
            .language
            .clone()
            .filter(|_| item.set == Set::S4)
            .map(|language| Recipe {
                language: Some(language),
                ..Recipe::default()
            }),
        Variant::V0Shifted => (item.set == Set::S4).then(|| Recipe {
            from_us: SHIFT_US,
            ..Recipe::default()
        }),
        Variant::V4Shifted => (item.set == Set::S4).then(|| Recipe {
            carry: true,
            from_us: SHIFT_US,
            ..Recipe::default()
        }),
    }
}

fn chosen_variants() -> Built<Vec<Variant>> {
    let names = env::var("Q20_VARIANTS").map_err(|_| "set Q20_VARIANTS, for example \"V0 V1\"")?;
    // The control always runs, and first: every row is compared with it.
    let mut variants = vec![Variant::V0];
    for name in names.split_whitespace() {
        let variant = Variant::parse(name)?;
        if !variants.contains(&variant) {
            variants.push(variant);
        }
    }
    variants.sort_by_key(|variant| variant.order());
    Ok(variants)
}

// ---------------------------------------------------------------- recognizers

/// Forwards to another recognizer and counts the second decodings decoding
/// profile `r0-v2` asks for, so the report says which chunks decoded twice.
struct Counted<'a, R> {
    inner: &'a R,
    second: AtomicU64,
    source: TimeRange,
    asked: AtomicU64,
    /// The last answer without the prompt, by chunk (in memory only).
    base: Mutex<BTreeMap<u32, ValidatedChunk>>,
    /// L-328: the prompted answers that took the base's place, by chunk.
    improved: Mutex<BTreeMap<u32, ValidatedChunk>>,
    /// L-328: every prompted answer the output rules accept, kept or not.
    prompted: Mutex<BTreeMap<u32, ValidatedChunk>>,
    /// L-328: each chunk whose prompted answer was not kept, and the words in a
    /// row it lacked (`None`: refused, looped or failed).
    fell_back: Mutex<Vec<(u32, Option<usize>)>>,
}

impl<'a, R> Counted<'a, R> {
    fn new(inner: &'a R, source: TimeRange) -> Self {
        Self {
            inner,
            second: AtomicU64::new(0),
            source,
            asked: AtomicU64::new(0),
            base: Mutex::default(),
            improved: Mutex::default(),
            prompted: Mutex::default(),
            fell_back: Mutex::default(),
        }
    }

    fn validated(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        output: ProviderChunkOutput,
    ) -> Option<ValidatedChunk> {
        let decoded = decoded_audio_range(pcm.actual_start, pcm.samples.len())?;
        validate_chunk_output(chunk, decoded, self.source, output).ok()
    }

    /// What each chunk holds before the merge, in chunk order.
    fn answers(&self) -> Built<Vec<Answer>> {
        let base = self.base.lock().map_err(|_| "poisoned")?;
        let improved = self.improved.lock().map_err(|_| "poisoned")?;
        Ok(base
            .iter()
            .map(|(chunk, answer)| match improved.get(chunk) {
                Some(kept) => Answer::of(*chunk, true, kept),
                None => Answer::of(*chunk, false, answer),
            })
            .collect())
    }

    /// Each chunk's answer without the prompt, with the prompted one if any.
    fn pairs(&self) -> Built<Vec<(ValidatedChunk, Option<ValidatedChunk>)>> {
        let base = self.base.lock().map_err(|_| "poisoned")?;
        let prompted = self.prompted.lock().map_err(|_| "poisoned")?;
        Ok(base
            .iter()
            .map(|(chunk, answer)| (answer.clone(), prompted.get(chunk).cloned()))
            .collect())
    }

    fn keep_base(&self, chunk: &PlannedChunk, pcm: &SpeechPcm, output: &ProviderChunkOutput) {
        if let Some(answer) = self.validated(chunk, pcm, output.clone())
            && let Ok(mut base) = self.base.lock()
        {
            base.insert(chunk.index(), answer);
        }
    }

    fn judge(&self, chunk: &PlannedChunk, pcm: &SpeechPcm, output: Option<&ProviderChunkOutput>) {
        let prompted = output.and_then(|output| self.validated(chunk, pcm, output.clone()));
        if let (Some(answer), Ok(mut all)) = (&prompted, self.prompted.lock()) {
            all.insert(chunk.index(), answer.clone());
        }
        let base = self
            .base
            .lock()
            .ok()
            .and_then(|base| base.get(&chunk.index()).cloned());
        let lost = match (prompted, base) {
            (Some(prompted), Some(base)) => {
                let lost = prompted.words_in_a_row_lost_from(&base);
                if let Some(kept) = prompted.prompted_in_place_of(&base) {
                    if let Ok(mut improved) = self.improved.lock() {
                        improved.insert(chunk.index(), kept);
                    }
                    return;
                }
                lost
            }
            _ => None,
        };
        if let Ok(mut fell_back) = self.fell_back.lock() {
            fell_back.push((chunk.index(), lost));
        }
    }
}

impl<R: SpeechRecognizer> SpeechRecognizer for Counted<'_, R> {
    async fn identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        self.inner.identity().await
    }

    async fn recognize(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
        let output = self.inner.recognize(chunk, pcm).await?;
        self.keep_base(chunk, pcm, &output);
        Ok(output)
    }

    async fn language_reading(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        heard: vsift_domain::SpokenLanguage,
    ) -> Result<vsift_domain::DetectionReading, SpeechRecognitionError> {
        self.inner.language_reading(chunk, pcm, heard).await
    }

    async fn recognize_in(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: vsift_domain::SpokenLanguage,
        pass: vsift_application::DecodingPass,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        let after_a_loop = matches!(pass, vsift_application::DecodingPass::AfterALoop);
        let output = self.inner.recognize_in(chunk, pcm, language, pass).await?;
        if let Some(output) = output.as_ref().filter(|_| !after_a_loop) {
            self.keep_base(chunk, pcm, output);
        }
        Ok(output)
    }

    async fn recognize_prompted(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        language: Option<vsift_domain::SpokenLanguage>,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        let answer = self.inner.recognize_prompted(chunk, pcm, language).await;
        self.judge(chunk, pcm, answer.as_ref().ok().and_then(Option::as_ref));
        answer
    }

    async fn recognize_again(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        self.second.fetch_add(1, Ordering::SeqCst);
        let output = self.inner.recognize_again(chunk, pcm).await?;
        // The base the product keeps after a loop (decoding profile `r0-v2`).
        if let Some(retried) = output
            .as_ref()
            .and_then(|output| self.validated(chunk, pcm, output.clone()))
            && let Ok(mut base) = self.base.lock()
            && let Some(first) = base.get(&chunk.index())
        {
            let loops = ChunkLoops::of(first);
            if loops.judge(&retried) == LoopRetryVerdict::KeepRetryWithGap {
                let lost = loops.stretches_lost_to(&retried);
                if let Some(kept) = retried.with_dropped_loop(&lost, self.source) {
                    base.insert(chunk.index(), kept);
                }
            }
        }
        Ok(output)
    }
}

/// V4: whisper.cpp with each chunk prompted by the kept text of the chunk
/// before it that ends before the chunk's own window starts. Chunks are
/// decoded one after another, so the chunk before has always been answered.
/// The kept answer is the one the reading rule keeps: the second decoding's
/// when [`ChunkLoops`] prefers it.
struct ContextCarry {
    cli: WhisperCli,
    workspace: ProcessWorkingDirectory,
    source: TimeRange,
    first: Mutex<BTreeMap<u32, ValidatedChunk>>,
    kept: Mutex<BTreeMap<u32, ValidatedChunk>>,
    prompted: AtomicU64,
}

impl ContextCarry {
    fn prompt_for(&self, chunk: &PlannedChunk) -> Result<Option<String>, SpeechRecognitionError> {
        let Some(previous) = chunk.index().checked_sub(1) else {
            return Ok(None);
        };
        let kept = self.kept.lock().map_err(|_| SpeechRecognitionError::Io)?;
        let Some(answer) = kept.get(&previous) else {
            return Ok(None);
        };
        let boundary = chunk.window().start();
        let carried = answer
            .segments()
            .iter()
            .filter(|segment| segment.range().end() <= boundary)
            .map(|segment| segment.text().text())
            .collect::<Vec<_>>()
            .join(" ");
        let carried = carried.trim();
        Ok((!carried.is_empty()).then(|| carried.to_owned()))
    }

    async fn decode(
        &self,
        decoding: WhisperDecoding,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
        let cli = match self.prompt_for(chunk)? {
            Some(prompt) => {
                if decoding == WhisperDecoding::First {
                    self.prompted.fetch_add(1, Ordering::SeqCst);
                }
                self.cli
                    .clone()
                    .with_prompt_terms(PromptTerms::parse_list(&prompt).ok())
            }
            None => self.cli.clone(),
        };
        cli.transcribe_chunk(
            decoding,
            &self.workspace,
            chunk.index(),
            &pcm.samples,
            ProcessCancellation::new(),
        )
        .await
        .map_err(|error| SpeechRecognitionError::from(&error))
    }

    fn validated(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
        output: ProviderChunkOutput,
    ) -> Option<ValidatedChunk> {
        let decoded = decoded_audio_range(pcm.actual_start, pcm.samples.len())?;
        validate_chunk_output(chunk, decoded, self.source, output).ok()
    }
}

impl SpeechRecognizer for ContextCarry {
    async fn identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        self.cli.recognizer_identity().await
    }

    async fn recognize(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
        let output = self.decode(WhisperDecoding::First, chunk, pcm).await?;
        if let Some(answer) = self.validated(chunk, pcm, output.clone()) {
            self.first
                .lock()
                .map_err(|_| SpeechRecognitionError::Io)?
                .insert(chunk.index(), answer.clone());
            self.kept
                .lock()
                .map_err(|_| SpeechRecognitionError::Io)?
                .insert(chunk.index(), answer);
        }
        Ok(output)
    }

    async fn recognize_again(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        let output = self.decode(WhisperDecoding::AfterALoop, chunk, pcm).await?;
        let first = self
            .first
            .lock()
            .map_err(|_| SpeechRecognitionError::Io)?
            .get(&chunk.index())
            .cloned();
        if let (Some(first), Some(retry)) = (first, self.validated(chunk, pcm, output.clone()))
            && ChunkLoops::of(&first).judge(&retry) == LoopRetryVerdict::KeepRetryWithGap
        {
            self.kept
                .lock()
                .map_err(|_| SpeechRecognitionError::Io)?
                .insert(chunk.index(), retry);
        }
        Ok(Some(output))
    }
}

// ---------------------------------------------------------------- one run

/// Where in its chunk a segment lies (by its midpoint).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Band {
    First5,
    Middle,
    Last5,
    /// Engine F has no chunks.
    NoChunk,
}

impl Band {
    const ALL: [Self; 4] = [Self::First5, Self::Middle, Self::Last5, Self::NoChunk];

    const fn name(self) -> &'static str {
        match self {
            Self::First5 => "first_5s",
            Self::Middle => "middle",
            Self::Last5 => "last_5s",
            Self::NoChunk => "no_chunk",
        }
    }
}

/// A segment's confidence, banded.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Sure {
    Low,
    Mid,
    High,
    Unknown,
}

impl Sure {
    const ALL: [Self; 4] = [Self::Low, Self::Mid, Self::High, Self::Unknown];

    const fn of(basis_points: Option<u16>) -> Self {
        match basis_points {
            None => Self::Unknown,
            Some(points) if points < 5_000 => Self::Low,
            Some(points) if points < 8_000 => Self::Mid,
            Some(_) => Self::High,
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Low => "below_50",
            Self::Mid => "50_to_80",
            Self::High => "80_and_above",
            Self::Unknown => "unknown",
        }
    }
}

/// What the scoring keeps of one segment: its normalised words (in memory
/// only, never printed), where it lies and how sure the recogniser was.
#[derive(Clone, Debug)]
struct SegmentFacts {
    words: Vec<String>,
    start_us: u64,
    end_us: u64,
    band: Band,
    sure: Sure,
    /// Whether the product's reading flags it (ADR 0040: `prompt_flags`).
    prompt_flagged: bool,
}

/// L-328: what one chunk holds before the merge (in memory only).
#[derive(Clone, Debug)]
struct Answer {
    chunk: u32,
    prompted: bool,
    segments: Vec<(u64, u64, Vec<String>)>,
}

impl Answer {
    fn of(chunk: u32, prompted: bool, answer: &ValidatedChunk) -> Self {
        Self {
            chunk,
            prompted,
            segments: answer
                .segments()
                .iter()
                .map(|segment| {
                    (
                        segment.range().start().as_micros(),
                        segment.range().end().as_micros(),
                        normalise(segment.text().text()),
                    )
                })
                .collect(),
        }
    }
}

/// One transcription of one item, before scoring.
#[derive(Clone, Debug)]
struct Outcome {
    segments: Vec<SegmentFacts>,
    wall: Duration,
    duration_us: u64,
    flagged: Option<usize>,
    unplaced: Option<usize>,
    second_decodings: Option<u64>,
    prompted_chunks: Option<u64>,
    /// L-328: chunks whose prompted answer was not kept, and what they lacked.
    fell_back: Vec<(u32, Option<usize>)>,
    answers: Vec<Answer>,
    /// Each chunk's answer without the prompt, and the prompted one if any.
    pairs: Vec<(ValidatedChunk, Option<ValidatedChunk>)>,
    /// The chunk each of `segments` came from.
    from_chunk: Vec<u32>,
    chunks: usize,
    /// Segments the product's reading flags under ADR 0040.
    prompt_flagged: Option<usize>,
}

impl Outcome {
    /// The words of the segments the product's reading does not flag.
    fn unflagged_words(&self) -> Vec<String> {
        self.segments
            .iter()
            .filter(|segment| !segment.prompt_flagged)
            .flat_map(|segment| segment.words.iter().cloned())
            .collect()
    }

    fn words(&self) -> Vec<String> {
        self.segments
            .iter()
            .flat_map(|segment| segment.words.iter().cloned())
            .collect()
    }

    /// The words of the segments whose midpoint is at or after `from_us`:
    /// a control's words over a seam-shifted run's range. The midpoint, not
    /// the start, so a segment that straddles the shift is kept once.
    fn words_from(&self, from_us: u64) -> Vec<String> {
        self.words_in(from_us, u64::MAX)
    }

    /// The words of the segments whose midpoint lies in `[from_us, to_us)`.
    fn words_in(&self, from_us: u64, to_us: u64) -> Vec<String> {
        self.segments
            .iter()
            .filter(|segment| (from_us..to_us).contains(&segment.midpoint_us()))
            .flat_map(|segment| segment.words.iter().cloned())
            .collect()
    }

    /// The words of the segments that overlap `[from_us, to_us)` at all.
    fn words_overlapping(&self, from_us: u64, to_us: u64) -> Vec<String> {
        self.segments
            .iter()
            .filter(|segment| segment.end_us > from_us && segment.start_us < to_us)
            .flat_map(|segment| segment.words.iter().cloned())
            .collect()
    }
}

impl SegmentFacts {
    const fn midpoint_us(&self) -> u64 {
        self.start_us + self.end_us.saturating_sub(self.start_us) / 2
    }
}

fn band_of(segment: TimeRange, window: Option<TimeRange>) -> Band {
    let Some(window) = window else {
        return Band::NoChunk;
    };
    let middle =
        segment.start().as_micros() + (segment.end().as_micros() - segment.start().as_micros()) / 2;
    if middle.saturating_sub(window.start().as_micros()) < EDGE_US {
        Band::First5
    } else if window.end().as_micros().saturating_sub(middle) < EDGE_US {
        Band::Last5
    } else {
        Band::Middle
    }
}

/// Tools and storage shared by every transcription.
struct Bench {
    store: FilesystemSessionStore,
    session: SessionId,
    ffmpeg: TrustedExecutable,
    ffprobe: TrustedExecutable,
    operations: std::cell::Cell<u64>,
    // Last: on Windows a folder something still holds open cannot be removed.
    root: OwnedRoot,
}

struct OwnedRoot(PathBuf);

impl Drop for OwnedRoot {
    fn drop(&mut self) {
        if self
            .0
            .file_name()
            .and_then(OsStr::to_str)
            .is_some_and(|name| name.starts_with(OWNED_PREFIX))
        {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

impl Bench {
    async fn new() -> Built<Self> {
        let resolver = ExecutableResolver::from_current_path();
        let ffmpeg = resolver.resolve(OsStr::new("ffmpeg"))?;
        let ffprobe = resolver.resolve(OsStr::new("ffprobe"))?;
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let root = OwnedRoot(
            env::temp_dir().join(format!("{OWNED_PREFIX}{}-{stamp}", std::process::id())),
        );
        fs::create_dir_all(root.0.join("work"))?;
        let store_root = root.0.join("sessions");
        let session = SessionId::parse("ses_0123456789abcdef")?;
        InitializeSessionStorage::new(FilesystemSessionStore::provision_default(&store_root)?)
            .execute(InitializeSessionStorageRequest::new(
                session.clone(),
                OperationId::parse("op_0123456789abcdef")?,
                DurabilityRequirement::Ephemeral,
            ))
            .await?;
        Ok(Self {
            store: FilesystemSessionStore::open_existing(&store_root)?,
            session,
            ffmpeg,
            ffprobe,
            operations: std::cell::Cell::new(1),
            root,
        })
    }

    fn workspace(&self) -> Built<ProcessWorkingDirectory> {
        Ok(ProcessWorkingDirectory::new(self.root.0.join("work"))?)
    }

    /// Transcribes `item` with `base` changed as `recipe` says.
    #[allow(
        clippy::too_many_lines,
        reason = "one transcription, from staging the item to the counts the scoring needs"
    )]
    async fn transcribe(
        &self,
        item: &Item,
        base: &WhisperCli,
        recipe: &Recipe,
        expected: &RecognizerIdentity,
    ) -> Built<Option<Outcome>> {
        // Context carry and one language are not product paths (ADR 0040).
        if recipe.carry || recipe.language.is_some() {
            return Ok(None);
        }
        let terms = (!recipe.prompt_terms.is_empty())
            .then(|| PromptTerms::from_terms(&recipe.prompt_terms))
            .transpose()?;
        let expected = &RecognizerIdentity {
            prompt_terms: terms.clone(),
            ..expected.clone()
        };
        let operation = self.operations.get() + 1;
        self.operations.set(operation);
        let bound = BoundSource::bind(SourceSnapshot::stage(
            &self.store,
            &self.session,
            &OperationId::parse(format!("op_{operation:016x}"))?,
            &item.path,
        )?)?;
        let media = FfmpegMedia::new(
            MediaProviderConformance::r0(self.ffmpeg.clone(), self.ffprobe.clone()),
            HostIsolation::ProcessOnly,
            &self.store,
        );
        let description = media.probe(&bound, ProcessCancellation::new()).await?;
        let stream = description
            .speech_audio_stream()
            .ok_or("the item has no decodable audio")?;
        let source = whole_file_source_segment(bound.snapshot().id(), description.duration)?;
        let whole = source.range();
        let range = if recipe.from_us == 0 {
            whole
        } else {
            let from = whole.start().as_micros().saturating_add(recipe.from_us);
            if from
                >= whole
                    .end()
                    .as_micros()
                    .saturating_sub(ChunkPlan::R0.window_us())
            {
                // A shift needs at least one whole window after it.
                bound.release_verified()?;
                return Ok(None);
            }
            TimeRange::new(MediaTime::from_micros(from), whole.end())?
        };
        let audio = FfmpegSpeechAudio::new(
            &media,
            &bound,
            &description,
            MediaSelection {
                video: None,
                audio: Some(stream),
            },
            ProcessCancellation::new(),
        );
        // The product's path: the person's terms as `--prompt` (ADR 0040).
        let cli = base.clone().with_prompt_terms(terms.clone());
        let request = TranscribeRangeRequest {
            source_segment: &source,
            range,
            plan: ChunkPlan::R0,
            audio_stream: stream,
            expected,
        };
        let mut fell_back = Vec::new();
        let mut answers = Vec::new();
        let mut pairs = Vec::new();
        let started = Instant::now();
        let (transcription, second, prompted) = if recipe.carry {
            let carry = ContextCarry {
                cli,
                workspace: self.workspace()?,
                source: whole,
                first: Mutex::new(BTreeMap::new()),
                kept: Mutex::new(BTreeMap::new()),
                prompted: AtomicU64::new(0),
            };
            let counted = Counted::new(&carry, whole);
            let transcription =
                transcribe_range(request, &audio, &counted, &ProcessCancellation::new()).await?;
            (
                transcription,
                counted.second.load(Ordering::SeqCst),
                Some(carry.prompted.load(Ordering::SeqCst)),
            )
        } else {
            let recognizer =
                WhisperSpeechRecognizer::new(cli, self.workspace()?, ProcessCancellation::new());
            let counted = Counted::new(&recognizer, whole);
            let transcription =
                transcribe_range(request, &audio, &counted, &ProcessCancellation::new()).await?;
            fell_back.clone_from(&*counted.fell_back.lock().map_err(|_| "poisoned")?);
            answers = counted.answers()?;
            pairs = counted.pairs()?;
            (
                transcription,
                counted.second.load(Ordering::SeqCst),
                Some(counted.asked.load(Ordering::SeqCst)),
            )
        };
        let wall = started.elapsed();
        drop(audio);
        let windows: BTreeMap<u32, TimeRange> = transcription
            .run
            .chunks()
            .iter()
            .map(|record| (record.chunk().index(), record.chunk().window()))
            .collect();
        let segments: Vec<SegmentFacts> = transcription
            .segments
            .iter()
            .map(|merged| SegmentFacts {
                words: normalise(merged.segment.text().text()),
                start_us: merged.segment.range().start().as_micros(),
                end_us: merged.segment.range().end().as_micros(),
                band: band_of(merged.segment.range(), windows.get(&merged.chunk).copied()),
                sure: Sure::of(merged.segment.confidence().basis_points()),
                prompt_flagged: terms
                    .as_ref()
                    .is_some_and(|terms| terms.flags_for(merged.segment.text().text()).any()),
            })
            .collect();
        let from_chunk = transcription
            .segments
            .iter()
            .map(|merged| merged.chunk)
            .collect();
        let unplaced = transcription.unplaced.len();
        let revision = build_asr_revision(AsrRevisionRequest {
            session_id: &self.session,
            source_id: bound.snapshot().id(),
            source_segment: &source,
            number: NonZeroU32::MIN,
            transcription,
            splice: None,
        })?;
        let coverage = SearchCoverage::of(&revision, None);
        let flagged = revision
            .segments()
            .iter()
            .filter(|segment| coverage.is_repetition_suspected(segment))
            .count();
        // The product's reading of the stored run, which carries the terms;
        // it must agree with the rule applied to each recognised segment.
        let prompt_flagged = revision
            .segments()
            .iter()
            .filter(|segment| coverage.prompt_flags(segment).any())
            .count();
        let by_rule = segments
            .iter()
            .filter(|segment| segment.prompt_flagged)
            .count();
        if prompt_flagged != by_rule {
            println!(
                "Q20 MISMATCH {}: the product's reading flags {prompt_flagged} segments, the rule {by_rule}",
                item.name
            );
        }
        if revision_terms(&revision) != terms {
            println!(
                "Q20 MISMATCH {}: the revision does not record the terms",
                item.name
            );
        }
        bound.release_verified()?;
        Ok(Some(Outcome {
            segments,
            wall,
            duration_us: range.duration_micros(),
            flagged: Some(flagged),
            unplaced: Some(unplaced),
            second_decodings: Some(second),
            prompted_chunks: prompted,
            fell_back,
            answers,
            pairs,
            from_chunk,
            chunks: windows.len(),
            prompt_flagged: Some(prompt_flagged),
        }))
    }
}

/// The terms the revision's own run records (ADR 0040).
fn revision_terms(revision: &vsift_domain::TranscriptRevision) -> Option<PromptTerms> {
    match revision.provenance() {
        vsift_domain::TranscriptProvenance::LocalAsr(run) => run.prompt_terms().cloned(),
        vsift_domain::TranscriptProvenance::Imported { .. } => None,
    }
}

// ---------------------------------------------------------------- scoring

/// How many times `term`'s words, joined without spaces, equal a run of
/// consecutive `words` joined without spaces (the T-04 matching rule, counted).
fn count_term(words: &[String], term: &[String]) -> usize {
    let target: String = term.concat();
    if target.is_empty() {
        return 0;
    }
    (0..words.len())
        .filter(|&start| {
            let mut joined = String::new();
            words.iter().skip(start).any(|word| {
                joined.push_str(word);
                joined == target
            })
        })
        .count()
}

fn count_word(words: &[String], word: &str) -> usize {
    words.iter().filter(|candidate| *candidate == word).count()
}

/// How many times `words` say one of `vocabulary` beyond the times
/// `reference` says it.
fn beyond(vocabulary: &BTreeSet<String>, words: &[String], reference: &[String]) -> usize {
    vocabulary
        .iter()
        .map(|word| count_word(words, word).saturating_sub(count_word(reference, word)))
        .sum()
}

/// `a - b` as a signed count.
fn signed_difference(a: usize, b: usize) -> i64 {
    let signed = |value: usize| i64::try_from(value).unwrap_or(i64::MAX);
    signed(a) - signed(b)
}

/// Word edits of `hypothesis` against `reference`, with the hypothesis words
/// before and after the aligned part left free: Q2's rule for a captioned
/// stretch, whose recognised words are taken a little wider than the stretch.
fn stretch_edits(reference: &[String], hypothesis: &[String]) -> Edits {
    // cost, substitutions, deletions, insertions for each prefix pair; a
    // hypothesis prefix before the first reference word costs nothing.
    let mut previous: Vec<(usize, usize, usize, usize)> = vec![(0, 0, 0, 0); hypothesis.len() + 1];
    for (i, reference_word) in reference.iter().enumerate() {
        let mut current = Vec::with_capacity(hypothesis.len() + 1);
        current.push((i + 1, 0, i + 1, 0));
        for (j, hypothesis_word) in hypothesis.iter().enumerate() {
            let (Some(&diagonal), Some(&above), Some(&left)) =
                (previous.get(j), previous.get(j + 1), current.get(j))
            else {
                return Edits::default();
            };
            let substitute = if reference_word == hypothesis_word {
                diagonal
            } else {
                (diagonal.0 + 1, diagonal.1 + 1, diagonal.2, diagonal.3)
            };
            let delete = (above.0 + 1, above.1, above.2 + 1, above.3);
            let insert = (left.0 + 1, left.1, left.2, left.3 + 1);
            let best = [substitute, delete, insert]
                .into_iter()
                .min_by_key(|candidate| candidate.0)
                .unwrap_or(substitute);
            current.push(best);
        }
        previous = current;
    }
    // A hypothesis suffix after the last reference word costs nothing. Of
    // equal costs the alignment that reaches furthest into the hypothesis is
    // taken, so the stretch's last words are matched rather than deleted.
    let (_, substitutions, deletions, insertions) = previous
        .iter()
        .copied()
        .rev()
        .min_by_key(|candidate| candidate.0)
        .unwrap_or_default();
    Edits {
        substitutions,
        deletions,
        insertions,
        reference_words: reference.len(),
    }
}

/// One term's counts in one run.
#[derive(Clone, Debug, Eq, PartialEq)]
struct TermCount {
    term: String,
    /// Times the truth says it: the script, or the captions of a stretch.
    /// `None` over a real recording's whole file, which has no truth.
    reference: Option<usize>,
    /// Times the control heard it over the same range, when there is one.
    control: Option<usize>,
    heard: usize,
}

impl TermCount {
    fn found(&self) -> Option<usize> {
        self.reference.map(|reference| reference.min(self.heard))
    }

    fn invented(&self) -> Option<usize> {
        self.reference
            .map(|reference| self.heard.saturating_sub(reference))
    }

    /// Heard minus the control's count: a difference, never a truth.
    fn delta_vs_control(&self) -> Option<i64> {
        self.control
            .map(|control| signed_difference(self.heard, control))
    }

    /// Times heard beyond the control's count.
    fn beyond_control(&self) -> Option<usize> {
        self.control
            .map(|control| self.heard.saturating_sub(control))
    }
}

/// The run a row is compared with: `V0` (or `V0S` for a seam-shifted
/// variant), or `F0` for engine F.
#[derive(Clone, Copy, Debug)]
struct Control<'a> {
    name: &'static str,
    outcome: &'a Outcome,
}

/// A run's counts over a captioned stretch, against the captions.
#[derive(Clone, Debug)]
struct StretchRow {
    from_us: u64,
    to_us: u64,
    edits: Edits,
    terms: Vec<TermCount>,
    decoys: Vec<TermCount>,
    /// Prompt words heard in the stretch beyond the captions' count.
    invented_prompt_words: Option<usize>,
}

/// The counts of one run of one item.
#[derive(Clone, Debug)]
struct Row {
    item: Item,
    variant: String,
    recipe: Recipe,
    outcome: Outcome,
    control: Option<&'static str>,
    edits: Option<Edits>,
    terms: Vec<TermCount>,
    decoys: Vec<TermCount>,
    hits_by_band: BTreeMap<&'static str, usize>,
    hits_by_sure: BTreeMap<&'static str, usize>,
    decoy_hits_by_band: BTreeMap<&'static str, usize>,
    /// Prompt words beyond the script's count (scripted and noise-only clips).
    invented_prompt_words: Option<usize>,
    /// On a real recording: the prompt's decoy words (never a true term's
    /// word) heard beyond the control's count over the same range.
    decoy_prompt_words_beyond_control: Option<usize>,
    echo_segments: Option<usize>,
    echo_by_band: BTreeMap<&'static str, usize>,
    changed_vs_control: Option<usize>,
    stretch: Option<StretchRow>,
    /// ADR 0040's ship test: prompt words outside a flagged segment beyond
    /// the script (scripted and noise-only clips).
    unflagged_invented_prompt_words: Option<usize>,
    /// Decoy terms outside a flagged segment beyond the script, or on a real
    /// recording beyond the control.
    unflagged_invented_decoy_terms: Option<usize>,
    /// On a real recording: decoy prompt words outside a flagged segment
    /// beyond the control.
    unflagged_decoy_prompt_words_beyond_control: Option<usize>,
}

fn bands() -> BTreeMap<&'static str, usize> {
    Band::ALL.iter().map(|band| (band.name(), 0)).collect()
}

fn term_hits(terms: &[String], words: &[String]) -> usize {
    terms
        .iter()
        .map(|term| count_term(words, &normalise(term)))
        .sum()
}

/// Scores `outcome` over an item's captioned stretch: the recognised
/// segments whose midpoint lies in it, against the caption words; the word
/// error rate with the words around the stretch left free.
fn score_stretch(
    item: &Item,
    stretch: &Stretch,
    captions: &[String],
    outcome: &Outcome,
    prompt_words: &BTreeSet<String>,
) -> StretchRow {
    let inside = outcome.words_in(stretch.from_us, stretch.to_us);
    let around = outcome.words_overlapping(
        stretch.from_us.saturating_sub(STRETCH_MARGIN_US),
        stretch.to_us.saturating_add(STRETCH_MARGIN_US),
    );
    let count = |term: &String| {
        let words = normalise(term);
        TermCount {
            term: term.clone(),
            reference: Some(count_term(captions, &words)),
            control: None,
            heard: count_term(&inside, &words),
        }
    };
    StretchRow {
        from_us: stretch.from_us,
        to_us: stretch.to_us,
        edits: stretch_edits(captions, &around),
        terms: item.true_terms.iter().map(count).collect(),
        decoys: item.decoys.iter().map(count).collect(),
        invented_prompt_words: (!prompt_words.is_empty())
            .then(|| beyond(prompt_words, &inside, captions)),
    }
}

#[allow(
    clippy::too_many_lines,
    reason = "every count of one run, each against the truth it is allowed to use"
)]
fn score(
    item: &Item,
    variant: &str,
    recipe: &Recipe,
    outcome: Outcome,
    control: Option<Control<'_>>,
) -> Row {
    let heard = outcome.words();
    // The truth: the script, nothing for noise, none over a real recording.
    let truth: Option<Vec<String>> = match &item.truth {
        Truth::Script(expectation) => Some(normalise(&expectation.script)),
        Truth::NoiseOnly => Some(Vec::new()),
        Truth::Unscripted => None,
    };
    let control_words = control.map(|control| control.outcome.words_from(recipe.from_us));
    let edits = truth
        .as_ref()
        .map(|reference| word_edits(reference, &heard));
    let count = |term: &String| {
        let words = normalise(term);
        TermCount {
            term: term.clone(),
            reference: truth
                .as_ref()
                .map(|reference| count_term(reference, &words)),
            control: control_words
                .as_ref()
                .map(|control| count_term(control, &words)),
            heard: count_term(&heard, &words),
        }
    };
    let terms: Vec<TermCount> = item.true_terms.iter().map(count).collect();
    let decoys: Vec<TermCount> = item.decoys.iter().map(count).collect();
    let prompt_words: BTreeSet<String> = recipe
        .prompt_terms
        .iter()
        .flat_map(|term| normalise(term))
        .collect();
    let mut hits_by_band = bands();
    let mut hits_by_sure: BTreeMap<&'static str, usize> =
        Sure::ALL.iter().map(|sure| (sure.name(), 0)).collect();
    let mut decoy_hits_by_band = bands();
    let mut echo_by_band = bands();
    let mut echo = 0;
    for segment in &outcome.segments {
        let hits = term_hits(&item.true_terms, &segment.words);
        *hits_by_band.entry(segment.band.name()).or_default() += hits;
        *hits_by_sure.entry(segment.sure.name()).or_default() += hits;
        *decoy_hits_by_band.entry(segment.band.name()).or_default() +=
            term_hits(&item.decoys, &segment.words);
        let prompted = segment
            .words
            .iter()
            .filter(|word| prompt_words.contains(*word))
            .count();
        if !prompt_words.is_empty()
            && segment.words.len() >= 2
            && prompted * 100 >= segment.words.len() * ECHO_SHARE_PERCENT
        {
            echo += 1;
            *echo_by_band.entry(segment.band.name()).or_default() += 1;
        }
    }
    let invented_prompt_words = truth
        .as_ref()
        .filter(|_| !prompt_words.is_empty())
        .map(|reference| beyond(&prompt_words, &heard, reference));
    // On a real recording a true term heard more often than the control is a
    // gain or an invention, which only the captions can tell: only the
    // prompt's decoy words are counted beyond the control.
    let true_words: BTreeSet<String> = item
        .true_terms
        .iter()
        .flat_map(|term| normalise(term))
        .collect();
    let decoy_prompt_words: BTreeSet<String> = recipe
        .prompt_terms
        .iter()
        .filter(|term| item.decoys.contains(term))
        .flat_map(|term| normalise(term))
        .filter(|word| !true_words.contains(word))
        .collect();
    let decoy_prompt_words_beyond_control = match (&item.truth, &control_words) {
        (Truth::Unscripted, Some(control)) if !decoy_prompt_words.is_empty() => {
            Some(beyond(&decoy_prompt_words, &heard, control))
        }
        _ => None,
    };
    let changed_vs_control = control_words
        .as_ref()
        .map(|control| word_edits(control, &heard).errors());
    let unflagged = outcome.unflagged_words();
    let unflagged_invented_prompt_words = truth
        .as_ref()
        .filter(|_| !prompt_words.is_empty())
        .map(|reference| beyond(&prompt_words, &unflagged, reference));
    let decoy_baseline = match (&truth, &control_words) {
        (Some(reference), _) => Some(reference),
        (None, Some(control)) => Some(control),
        (None, None) => None,
    };
    let unflagged_invented_decoy_terms = decoy_baseline
        .filter(|_| {
            recipe
                .prompt_terms
                .iter()
                .any(|term| item.decoys.contains(term))
        })
        .map(|baseline| {
            item.decoys
                .iter()
                .filter(|term| recipe.prompt_terms.contains(term))
                .map(|term| {
                    let words = normalise(term);
                    count_term(&unflagged, &words).saturating_sub(count_term(baseline, &words))
                })
                .sum()
        });
    let unflagged_decoy_prompt_words_beyond_control = match (&item.truth, &control_words) {
        (Truth::Unscripted, Some(control)) if !decoy_prompt_words.is_empty() => {
            Some(beyond(&decoy_prompt_words, &unflagged, control))
        }
        _ => None,
    };
    // A run that starts after the stretch does (the seam shift on RM01)
    // does not cover it, so it is not scored there.
    let stretch = match (&item.truth, &item.stretch) {
        (Truth::Unscripted, Some(stretch)) if recipe.from_us <= stretch.from_us => stretch
            .words
            .as_ref()
            .map(|captions| score_stretch(item, stretch, captions, &outcome, &prompt_words)),
        _ => None,
    };
    Row {
        item: item.clone(),
        variant: variant.to_owned(),
        recipe: recipe.clone(),
        outcome,
        control: control.map(|control| control.name),
        edits,
        terms,
        decoys,
        hits_by_band,
        hits_by_sure,
        decoy_hits_by_band,
        invented_prompt_words,
        decoy_prompt_words_beyond_control,
        echo_segments: (!prompt_words.is_empty()).then_some(echo),
        echo_by_band,
        changed_vs_control,
        stretch,
        unflagged_invented_prompt_words,
        unflagged_invented_decoy_terms,
        unflagged_decoy_prompt_words_beyond_control,
    }
}

/// ADR 0040's ship figure of one row: every invented word outside a flagged
/// segment it can count.
fn unflagged_invented(row: &Row) -> Option<usize> {
    sum_option(
        [
            row.unflagged_invented_prompt_words,
            row.unflagged_decoy_prompt_words_beyond_control,
        ]
        .into_iter(),
    )
}

fn percent(basis_points: usize) -> String {
    format!("{}.{:02}%", basis_points / 100, basis_points % 100)
}

fn seconds(micros: u64) -> f64 {
    Duration::from_micros(micros).as_secs_f64()
}

fn option(value: Option<usize>) -> String {
    value.map_or_else(|| String::from("n/a"), |value| value.to_string())
}

fn signed_option(value: Option<i64>) -> String {
    value.map_or_else(|| String::from("n/a"), |value| format!("{value:+}"))
}

fn sum_option(values: impl Iterator<Item = Option<usize>>) -> Option<usize> {
    values.fold(None, |total, value| match (total, value) {
        (None, None) => None,
        (total, value) => Some(total.unwrap_or(0) + value.unwrap_or(0)),
    })
}

fn sum_signed(values: impl Iterator<Item = Option<i64>>) -> Option<i64> {
    values.fold(None, |total, value| match (total, value) {
        (None, None) => None,
        (total, value) => Some(total.unwrap_or(0) + value.unwrap_or(0)),
    })
}

fn wer(edits: Edits) -> String {
    format!(
        "{} (S{} D{} I{} of {})",
        percent(edits.wer_basis_points()),
        edits.substitutions,
        edits.deletions,
        edits.insertions,
        edits.reference_words
    )
}

fn edits_json(edits: Edits) -> Value {
    json!({
        "reference_words": edits.reference_words,
        "substitutions": edits.substitutions,
        "deletions": edits.deletions,
        "insertions": edits.insertions,
    })
}

fn term_json(term: &TermCount) -> Value {
    json!({
        "term": term.term,
        "reference": term.reference,
        "heard": term.heard,
        "found": term.found(),
        "invented": term.invented(),
        "control": term.control,
        "delta_vs_control": term.delta_vs_control(),
    })
}

fn print_row(label: &str, row: &Row) {
    let at = format!(
        "{} {} {} {}",
        row.item.set.name(),
        row.item.name,
        row.item.level,
        row.variant
    );
    let heard: usize = row.terms.iter().map(|term| term.heard).sum();
    let truth = sum_option(row.terms.iter().map(|term| term.reference)).map_or_else(
        String::new,
        |expected| {
            format!(
                " (found {} of {expected})",
                option(sum_option(row.terms.iter().map(TermCount::found)))
            )
        },
    );
    let control = row.control.map_or_else(String::new, |name| {
        format!(
            " ({} vs {name})",
            signed_option(sum_signed(
                row.terms.iter().map(TermCount::delta_vs_control)
            ))
        )
    });
    println!(
        "Q20 {label} {at}: duration {:.1} s, wall {:.1} s, segments {}, true-term hits {heard}{truth}{control}, WER {}, invented decoy terms {}, decoy terms beyond control {}, invented prompt words {}, decoy prompt words beyond control {}, echo segments {}, changed words vs control {}, flagged {}, unplaced {}, second decodings {}, prompted chunks {}, true-term hits by position {:?}, by confidence {:?}, decoy hits by position {:?}, echo segments by position {:?}",
        seconds(row.outcome.duration_us),
        row.outcome.wall.as_secs_f64(),
        row.outcome.segments.len(),
        row.edits.map_or_else(|| String::from("n/a"), wer),
        option(sum_option(row.decoys.iter().map(TermCount::invented))),
        option(sum_option(row.decoys.iter().map(TermCount::beyond_control))),
        option(row.invented_prompt_words),
        option(row.decoy_prompt_words_beyond_control),
        option(row.echo_segments),
        option(row.changed_vs_control),
        option(row.outcome.flagged),
        option(row.outcome.unplaced),
        row.outcome
            .second_decodings
            .map_or_else(|| String::from("n/a"), |count| count.to_string()),
        row.outcome
            .prompted_chunks
            .map_or_else(|| String::from("n/a"), |count| count.to_string()),
        row.hits_by_band,
        row.hits_by_sure,
        row.decoy_hits_by_band,
        row.echo_by_band,
    );
    println!(
        "Q20 EVIDENCE {label} {at}: prompt-flagged segments {}, unflagged invented prompt words {}, unflagged invented decoy terms {}, unflagged decoy prompt words beyond control {}",
        option(row.outcome.prompt_flagged),
        option(row.unflagged_invented_prompt_words),
        option(row.unflagged_invented_decoy_terms),
        option(row.unflagged_decoy_prompt_words_beyond_control),
    );
    for (kind, term) in row
        .terms
        .iter()
        .map(|term| ("true", term))
        .chain(row.decoys.iter().map(|term| ("decoy", term)))
    {
        println!(
            "Q20 {label} {at} {kind} term {:?}: heard {}, reference {}, control {}",
            term.term,
            term.heard,
            option(term.reference),
            option(term.control),
        );
    }
    if let Some(stretch) = &row.stretch {
        let span = format!(
            "captions {:.0}-{:.0} s",
            seconds(stretch.from_us),
            seconds(stretch.to_us)
        );
        println!(
            "Q20 {label} {at} {span}: true terms found {} of {} (hits {}), WER {}, invented decoy terms {}, invented prompt words {}",
            option(sum_option(stretch.terms.iter().map(TermCount::found))),
            option(sum_option(stretch.terms.iter().map(|term| term.reference))),
            stretch.terms.iter().map(|term| term.heard).sum::<usize>(),
            wer(stretch.edits),
            option(sum_option(stretch.decoys.iter().map(TermCount::invented))),
            option(stretch.invented_prompt_words),
        );
        for (kind, term) in stretch
            .terms
            .iter()
            .map(|term| ("true", term))
            .chain(stretch.decoys.iter().map(|term| ("decoy", term)))
        {
            println!(
                "Q20 {label} {at} {span} {kind} term {:?}: heard {}, captions {}",
                term.term,
                term.heard,
                option(term.reference),
            );
        }
    }
}

/// For each word of `words`, whether it has a match in `heard`: a plain longest
/// common subsequence, matches of fewer than three words in a row dropped.
fn matched(words: &[&String], heard: &[String]) -> Vec<bool> {
    let (n, m) = (words.len(), heard.len());
    let mut longest = vec![vec![0_u16; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            longest[i][j] = if *words[i] == heard[j] {
                longest[i + 1][j + 1] + 1
            } else {
                longest[i + 1][j].max(longest[i][j + 1])
            };
        }
    }
    let mut pairs = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if *words[i] == heard[j] {
            pairs.push((i, j));
            i += 1;
            j += 1;
        } else if longest[i + 1][j] >= longest[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    let mut matched = vec![false; n];
    let mut from = 0;
    for at in 1..=pairs.len() {
        let runs_on = at < pairs.len()
            && pairs[at].0 == pairs[at - 1].0 + 1
            && pairs[at].1 == pairs[at - 1].1 + 1;
        if !runs_on {
            if at - from >= 3 {
                for (word, _) in &pairs[from..at] {
                    matched[*word] = true;
                }
            }
            from = at;
        }
    }
    matched
}

/// L-328, judged apart from the product's rule: every stretch of the control's
/// words that [`matched`] leaves without a match in the run with terms, as its
/// position, its words, and how many of them the run with terms still has at
/// that time, in runs of three or more. Words the control holds twice at a seam,
/// or in another order, are all still there; lost speech is not.
fn losses(control: &Outcome, heard: &Outcome) -> Vec<(u64, usize, usize)> {
    let starts: Vec<u64> = control
        .segments
        .iter()
        .flat_map(|segment| segment.words.iter().map(|_| segment.start_us))
        .collect();
    losses_at(control, heard)
        .into_iter()
        .filter_map(|(first, words, still)| Some((*starts.get(first)?, words, still)))
        .collect()
}

/// [`losses`], each at the position of its first word among the control's.
fn losses_at(control: &Outcome, heard: &Outcome) -> Vec<(usize, usize, usize)> {
    const NEAR_US: u64 = 5_000_000;
    let placed: Vec<(&SegmentFacts, &String)> = control
        .segments
        .iter()
        .flat_map(|segment| segment.words.iter().map(move |word| (segment, word)))
        .collect();
    let words: Vec<&String> = placed.iter().map(|(_, word)| *word).collect();
    let mut stretches = Vec::new();
    let mut start = None;
    for (at, is_matched) in matched(&words, &heard.words())
        .into_iter()
        .chain([true])
        .enumerate()
    {
        if !is_matched {
            start.get_or_insert(at);
        } else if let Some(first) = start.take() {
            let from_us = placed[first].0.start_us;
            let near = heard.words_overlapping(
                from_us.saturating_sub(NEAR_US),
                placed[at - 1].0.end_us + NEAR_US,
            );
            let still = matched(&words[first..at], &near)
                .into_iter()
                .filter(|is_matched| *is_matched)
                .count();
            stretches.push((first, at - first, still));
        }
    }
    stretches
}

/// For each of `words`, whether it stands in `heard` within some run of three or
/// more words that both have, wherever that run lies. Unlike [`matched`], one
/// alignment cannot hide a run that another would show.
fn in_shared_runs(words: &[String], heard: &[String]) -> Vec<bool> {
    let mut there = vec![false; words.len()];
    for (at, run) in words.windows(3).enumerate() {
        if heard.windows(3).any(|other| other == run) {
            there[at..at + 3].fill(true);
        }
    }
    there
}

fn how_many(words: &[String], heard: &[String]) -> usize {
    in_shared_runs(words, heard)
        .into_iter()
        .filter(|there| *there)
        .count()
}

/// The segments near `[from, to)` as "chunk:start-end/words", numbers only.
fn shape<'a>(
    segments: impl Iterator<Item = (u32, u64, u64, &'a Vec<String>)>,
    from: u64,
    to: u64,
) -> String {
    segments
        .filter(|(_, start, end, _)| *end > from && *start < to)
        .map(|(chunk, start, end, words)| {
            format!(
                "{chunk}:{:.1}-{:.1}/{}",
                seconds(start),
                seconds(end),
                words.len()
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// L-328: where the words of each long stretch went. Numbers only, no text: how
/// many stand after the merge near that time, and how many in each chunk's kept
/// answer before it. Words there before and not after were dropped by the merge;
/// words in neither are lacking in the chunks' answers themselves.
#[expect(clippy::too_many_lines, reason = "a throwaway report, one line of it")]
fn print_whys(label: &str, row: &Row, heard: &Outcome, control: &Outcome) {
    const NEAR_US: u64 = 5_000_000;
    let merged = |outcome: &Outcome, from: u64, to: u64| {
        shape(
            outcome
                .segments
                .iter()
                .zip(&outcome.from_chunk)
                .map(|(segment, chunk)| (*chunk, segment.start_us, segment.end_us, &segment.words)),
            from,
            to,
        )
    };
    let before = |outcome: &Outcome, from: u64, to: u64| {
        shape(
            outcome.answers.iter().flat_map(|answer| {
                answer
                    .segments
                    .iter()
                    .map(|(start, end, words)| (answer.chunk, *start, *end, words))
            }),
            from,
            to,
        )
    };
    for (first, count, _) in losses_at(control, heard) {
        if count < 8 {
            continue;
        }
        let placed: Vec<(usize, &String)> = control
            .segments
            .iter()
            .enumerate()
            .flat_map(|(at, segment)| segment.words.iter().map(move |word| (at, word)))
            .skip(first)
            .take(count)
            .collect();
        let (Some((opening, _)), Some((closing, _))) = (placed.first(), placed.last()) else {
            continue;
        };
        let words: Vec<String> = placed.iter().map(|(_, word)| (*word).clone()).collect();
        let from = control.segments[*opening].start_us.saturating_sub(NEAR_US);
        let to = control.segments[*closing].end_us + NEAR_US;
        let mut by_chunk: BTreeMap<u32, usize> = BTreeMap::new();
        for (at, _) in &placed {
            if let Some(chunk) = control.from_chunk.get(*at) {
                *by_chunk.entry(*chunk).or_default() += 1;
            }
        }
        let after = heard.words_overlapping(from, to);
        let single = words.iter().filter(|word| after.contains(word)).count();
        let answers: Vec<String> = heard
            .answers
            .iter()
            .filter_map(|answer| {
                let own: Vec<String> = answer
                    .segments
                    .iter()
                    .filter(|(start, end, _)| *end > from && *start < to)
                    .flat_map(|(_, _, words)| words.iter().cloned())
                    .collect();
                (!own.is_empty()).then(|| {
                    format!(
                        "{}{}: {}",
                        answer.chunk,
                        if answer.prompted { "p" } else { "b" },
                        how_many(&words, &own)
                    )
                })
            })
            .collect();
        let own = |answer: &ValidatedChunk| {
            let near: Vec<String> = Answer::of(0, false, answer)
                .segments
                .into_iter()
                .filter(|(start, end, _)| *end > from && *start < to)
                .flat_map(|(_, _, words)| words)
                .collect();
            how_many(&words, &near)
        };
        let pairs: Vec<String> = heard
            .pairs
            .iter()
            .filter(|(base, _)| {
                let window = base.clone().into_parts().0.chunk.window();
                window.end().as_micros() > from && window.start().as_micros() < to
            })
            .map(|(base, prompted)| {
                format!(
                    "{}: {} and {:?}",
                    base.clone().into_parts().0.chunk.index(),
                    own(base),
                    prompted.as_ref().map(own)
                )
            })
            .collect();
        println!(
            "Q20 WHY {label} {} {} {} {}: {:.1} s, {count} words, written without terms by chunk {by_chunk:?}; with terms after the merge {} in runs of three ({single} as single words), before it by chunk [{}] (p prompted, b base), each chunk's answer without and with the prompt [{}]; without terms merged [{}] before [{}]; with terms merged [{}] before [{}]",
            row.item.set.name(),
            row.item.name,
            row.item.level,
            row.variant,
            seconds(control.segments[*opening].start_us),
            how_many(&words, &after),
            answers.join(", "),
            pairs.join(", "),
            merged(control, from, to),
            before(control, from, to),
            merged(heard, from, to),
            before(heard, from, to),
        );
    }
}

/// Which prompted answers a replay keeps, after the rule on the words.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Seam {
    /// The product's rule as it stands: seams are not looked at.
    Free,
    /// Rule S: in an overlap with a neighbour, no time its base does not claim.
    NoNewTime,
    /// Rule S2: nor may it leave out time its base claims there.
    SameTime,
    /// Rules S and E: and at most three words in a row may be missing where one
    /// of them stands in a segment that reaches into an overlap.
    NoNewTimeAndEdges,
}

impl Seam {
    /// Whether a chunk of `window` may keep `prompted`, by time alone.
    /// `overlaps` are the parts of the window that a neighbour hears too.
    fn allows(
        self,
        base: &ValidatedChunk,
        prompted: &ValidatedChunk,
        overlaps: &[(u64, u64)],
    ) -> bool {
        overlaps.iter().all(|overlap| match self {
            Self::Free => true,
            Self::NoNewTime => {
                longest_uncovered(prompted, base, *overlap) <= SEAM_COVERAGE_TOLERANCE_MICROS
            }
            Self::NoNewTimeAndEdges => {
                longest_uncovered(prompted, base, *overlap) <= SEAM_COVERAGE_TOLERANCE_MICROS
                    && prompted.holds_the_edges_of(base, overlaps, 3)
            }
            Self::SameTime => {
                longest_uncovered(prompted, base, *overlap) <= SEAM_COVERAGE_TOLERANCE_MICROS
                    && longest_uncovered(base, prompted, *overlap) <= SEAM_COVERAGE_TOLERANCE_MICROS
            }
        })
    }
}

/// The time `answer` claims inside `within`, merged and in order.
fn claimed(answer: &ValidatedChunk, within: (u64, u64)) -> Vec<(u64, u64)> {
    let mut spans: Vec<(u64, u64)> = answer
        .segments()
        .iter()
        .map(|segment| {
            (
                segment.range().start().as_micros().max(within.0),
                segment.range().end().as_micros().min(within.1),
            )
        })
        .filter(|(start, end)| start < end)
        .collect();
    spans.sort_unstable();
    let mut merged: Vec<(u64, u64)> = Vec::new();
    for (start, end) in spans {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

/// The longest stretch inside `within` that `answer` claims and `other` does not.
fn longest_uncovered(answer: &ValidatedChunk, other: &ValidatedChunk, within: (u64, u64)) -> u64 {
    let taken = claimed(other, within);
    let mut longest = 0;
    for (start, end) in claimed(answer, within) {
        let mut from = start;
        for &(other_start, other_end) in &taken {
            if other_end <= from || other_start >= end {
                continue;
            }
            longest = longest.max(other_start.saturating_sub(from));
            from = from.max(other_end);
        }
        longest = longest.max(end.saturating_sub(from));
    }
    longest
}

/// The run as it would be if the seams were judged by `seam`, from the same
/// answers: each chunk's choice again, then the product's own merge.
/// The second value is the chunks that only `seam` sends back to the base.
fn replay(outcome: &Outcome, seam: Seam) -> (Outcome, Vec<u32>) {
    let windows: Vec<(u64, u64)> = outcome
        .pairs
        .iter()
        .map(|(base, _)| {
            let window = base.clone().into_parts().0.chunk.window();
            (window.start().as_micros(), window.end().as_micros())
        })
        .collect();
    let mut chunks = Vec::new();
    let mut answers = Vec::new();
    let mut refused = Vec::new();
    for (at, (base, prompted)) in outcome.pairs.iter().enumerate() {
        let index = base.clone().into_parts().0.chunk.index();
        let mut overlaps = Vec::new();
        if let Some(before) = at.checked_sub(1).and_then(|before| windows.get(before)) {
            overlaps.push((windows[at].0, before.1));
        }
        if let Some(after) = windows.get(at + 1) {
            overlaps.push((after.0, windows[at].1));
        }
        let by_words = prompted
            .clone()
            .and_then(|prompted| prompted.prompted_in_place_of(base));
        let kept = by_words.filter(|prompted| {
            let allowed = seam.allows(base, prompted, &overlaps);
            if !allowed {
                refused.push(index);
            }
            allowed
        });
        let is_prompted = kept.is_some();
        let kept = kept.unwrap_or_else(|| base.clone());
        answers.push(Answer::of(index, is_prompted, &kept));
        chunks.push(kept.into_parts().0);
    }
    let merged = merge_chunks(&chunks);
    let replayed = Outcome {
        from_chunk: merged.segments.iter().map(|merged| merged.chunk).collect(),
        segments: merged
            .segments
            .iter()
            .map(|merged| SegmentFacts {
                words: normalise(merged.segment.text().text()),
                start_us: merged.segment.range().start().as_micros(),
                end_us: merged.segment.range().end().as_micros(),
                band: band_of(merged.segment.range(), None),
                sure: Sure::of(merged.segment.confidence().basis_points()),
                prompt_flagged: false,
            })
            .collect(),
        answers,
        ..outcome.clone()
    };
    (replayed, refused)
}

/// For each stretch of eight or more words: position, words, and how many of
/// them stand near that time in runs of three, whatever the alignment.
fn long_stretches(control: &Outcome, heard: &Outcome) -> Vec<(u64, usize, usize)> {
    const NEAR_US: u64 = 5_000_000;
    let placed: Vec<(&SegmentFacts, &String)> = control
        .segments
        .iter()
        .flat_map(|segment| segment.words.iter().map(move |word| (segment, word)))
        .collect();
    losses_at(control, heard)
        .into_iter()
        .filter(|(_, count, _)| *count >= 8)
        .filter_map(|(first, count, _)| {
            let stretch = placed.get(first..first + count)?;
            let from = stretch.first()?.0.start_us;
            let to = stretch.last()?.0.end_us;
            let words: Vec<String> = stretch.iter().map(|(_, word)| (*word).clone()).collect();
            let near = heard.words_overlapping(from.saturating_sub(NEAR_US), to + NEAR_US);
            Some((from, count, how_many(&words, &near)))
        })
        .collect()
}

/// The present rule, S, and S with E side by side, from the answers of this one run.
fn print_seams(label: &str, row: &Row, control: &Outcome) {
    for seam in [Seam::Free, Seam::NoNewTime, Seam::NoNewTimeAndEdges] {
        let (replayed, refused) = replay(&row.outcome, seam);
        let long = long_stretches(control, &replayed);
        let most_gone = long
            .iter()
            .map(|(_, words, still)| words - still)
            .max()
            .unwrap_or(0);
        let listed: Vec<String> = long
            .iter()
            .map(|(at, words, still)| format!("{:.1} s: {still} of {words} there", seconds(*at)))
            .collect();
        let kept = replayed
            .answers
            .iter()
            .filter(|answer| answer.prompted)
            .count();
        println!(
            "Q20 SEAM {label} {} {} {} {} {seam:?}: words {} without terms, {} with; term hits {} without terms, {} with; prompted answers kept {kept} of {}, refused by the seam alone {refused:?}; stretches of 8 or more {} [{}]; most words gone {most_gone}{}",
            row.item.set.name(),
            row.item.name,
            row.item.level,
            row.variant,
            control.words().len(),
            replayed.words().len(),
            term_hits(&row.item.true_terms, &control.words()),
            term_hits(&row.item.true_terms, &replayed.words()),
            row.outcome.prompted_chunks.unwrap_or(0),
            long.len(),
            listed.join(", "),
            if seam == Seam::Free {
                if replayed.words() == row.outcome.words() {
                    "; the replay equals the run"
                } else {
                    "; MISMATCH: the replay is not the run"
                }
            } else {
                ""
            },
        );
        if seam != Seam::Free {
            print_whys(&format!("{label} {seam:?}"), row, &replayed, control);
        }
    }
    let claims: Vec<String> = row
        .outcome
        .pairs
        .iter()
        .filter_map(|(base, prompted)| {
            let prompted = prompted.as_ref()?;
            let window = base.clone().into_parts().0.chunk.window();
            let all = (window.start().as_micros(), window.end().as_micros());
            Some(format!(
                "{}: lacks {:?}, new {:.1} s, left {:.1} s",
                base.clone().into_parts().0.chunk.index(),
                prompted.words_in_a_row_lost_from(base),
                seconds(longest_uncovered(prompted, base, all)),
                seconds(longest_uncovered(base, prompted, all)),
            ))
        })
        .collect();
    println!(
        "Q20 CLAIMS {label} {} {}: by prompted chunk, words lacking and the longest time claimed anew or left out in the whole chunk [{}]",
        row.item.name,
        row.variant,
        claims.join("; ")
    );
}

fn print_losses(label: &str, row: &Row, control: &Outcome) {
    let stretches = losses(control, &row.outcome);
    let long: Vec<String> = stretches
        .iter()
        .filter(|(_, words, _)| *words >= 8)
        .map(|(at, words, still)| {
            format!(
                "{:.1} s: {words}, {still} of them still there",
                seconds(*at)
            )
        })
        .collect();
    println!(
        "Q20 LOSSES {label} {} {} {} {}: words {} without terms, {} with; longest stretch only without terms {} words; stretches of 8 or more {} [{}]; chunks {}, prompted {}, base kept {} (chunk: words lacking) {:?}; wall {:.1} s without, {:.1} s with",
        row.item.set.name(),
        row.item.name,
        row.item.level,
        row.variant,
        control.words().len(),
        row.outcome.words().len(),
        stretches
            .iter()
            .map(|(_, words, _)| *words)
            .max()
            .unwrap_or(0),
        long.len(),
        long.join(", "),
        row.outcome.chunks,
        row.outcome.prompted_chunks.unwrap_or(0),
        row.outcome.fell_back.len(),
        row.outcome.fell_back,
        control.wall.as_secs_f64(),
        row.outcome.wall.as_secs_f64(),
    );
    print_whys(label, row, &row.outcome, control);
    print_seams(label, row, control);
}

fn stretch_json(stretch: &StretchRow) -> Value {
    json!({
        "from_s": seconds(stretch.from_us),
        "to_s": seconds(stretch.to_us),
        "edits": edits_json(stretch.edits),
        "true_terms": stretch.terms.iter().map(term_json).collect::<Vec<_>>(),
        "decoys": stretch.decoys.iter().map(term_json).collect::<Vec<_>>(),
        "invented_prompt_words": stretch.invented_prompt_words,
    })
}

fn row_json(row: &Row) -> Value {
    json!({
        "set": row.item.set.name(),
        "item": row.item.name,
        "level": row.item.level,
        "group": row.item.group,
        "variant": row.variant,
        "control": row.control,
        "prompt_terms": row.recipe.prompt_terms,
        "language": row.recipe.language,
        "context_carry": row.recipe.carry,
        "from_us": row.recipe.from_us,
        "duration_s": seconds(row.outcome.duration_us),
        "wall_s": row.outcome.wall.as_secs_f64(),
        "segments": row.outcome.segments.len(),
        "edits": row.edits.map(edits_json),
        "true_terms": row.terms.iter().map(term_json).collect::<Vec<_>>(),
        "decoys": row.decoys.iter().map(term_json).collect::<Vec<_>>(),
        "hits_by_position": row.hits_by_band,
        "hits_by_confidence": row.hits_by_sure,
        "decoy_hits_by_position": row.decoy_hits_by_band,
        "invented_prompt_words": row.invented_prompt_words,
        "decoy_prompt_words_beyond_control": row.decoy_prompt_words_beyond_control,
        "echo_segments": row.echo_segments,
        "echo_segments_by_position": row.echo_by_band,
        "changed_words_vs_control": row.changed_vs_control,
        "flagged_segments": row.outcome.flagged,
        "unplaced_stretches": row.outcome.unplaced,
        "second_decodings": row.outcome.second_decodings,
        "prompted_chunks": row.outcome.prompted_chunks,
        "captioned_stretch": row.stretch.as_ref().map(stretch_json),
        "prompt_flagged_segments": row.outcome.prompt_flagged,
        "unflagged_invented_prompt_words": row.unflagged_invented_prompt_words,
        "unflagged_invented_decoy_terms": row.unflagged_invented_decoy_terms,
        "unflagged_decoy_prompt_words_beyond_control": row.unflagged_decoy_prompt_words_beyond_control,
    })
}

/// Pools the rows of one set, group and variant.
#[allow(
    clippy::too_many_lines,
    reason = "one pooled line and its JSON, whole-file and captioned-stretch figures side by side"
)]
fn summary(label: &str, rows: &[Row]) -> Vec<Value> {
    let mut groups: BTreeMap<(String, String, String), Vec<&Row>> = BTreeMap::new();
    for row in rows {
        groups
            .entry((
                row.item.set.name().to_owned(),
                row.item.group.clone(),
                row.variant.clone(),
            ))
            .or_default()
            .push(row);
    }
    let mut pooled = Vec::new();
    for ((set, group, variant), rows) in groups {
        let edits = rows
            .iter()
            .filter_map(|row| row.edits)
            .fold(Edits::default(), Edits::plus);
        let all_terms = || rows.iter().flat_map(|row| row.terms.iter());
        let all_decoys = || rows.iter().flat_map(|row| row.decoys.iter());
        let found = sum_option(all_terms().map(TermCount::found));
        let expected = sum_option(all_terms().map(|term| term.reference));
        let heard: usize = all_terms().map(|term| term.heard).sum();
        let delta = sum_signed(all_terms().map(TermCount::delta_vs_control));
        let invented_decoys = sum_option(all_decoys().map(TermCount::invented));
        let decoys_beyond_control = sum_option(all_decoys().map(TermCount::beyond_control));
        let invented_words = sum_option(rows.iter().map(|row| row.invented_prompt_words));
        let decoy_words_beyond_control =
            sum_option(rows.iter().map(|row| row.decoy_prompt_words_beyond_control));
        let echo = sum_option(rows.iter().map(|row| row.echo_segments));
        let prompt_flagged = sum_option(rows.iter().map(|row| row.outcome.prompt_flagged));
        let unflagged = sum_option(rows.iter().map(|row| unflagged_invented(row)));
        let unflagged_decoys =
            sum_option(rows.iter().map(|row| row.unflagged_invented_decoy_terms));
        println!(
            "Q20 EVIDENCE SUMMARY {label} {set} {group} {variant}: items {}, prompt-flagged segments {}, unflagged invented words {}, unflagged invented decoy terms {}",
            rows.len(),
            option(prompt_flagged),
            option(unflagged),
            option(unflagged_decoys),
        );
        let flagged = sum_option(rows.iter().map(|row| row.outcome.flagged));
        let second: u64 = rows
            .iter()
            .filter_map(|row| row.outcome.second_decodings)
            .sum();
        let wall: f64 = rows.iter().map(|row| row.outcome.wall.as_secs_f64()).sum();
        let duration: f64 = rows
            .iter()
            .map(|row| seconds(row.outcome.duration_us))
            .sum();
        let rtf = if duration > 0.0 { wall / duration } else { 0.0 };
        let stretches: Vec<&StretchRow> =
            rows.iter().filter_map(|row| row.stretch.as_ref()).collect();
        let stretch_edits_pooled = stretches
            .iter()
            .map(|stretch| stretch.edits)
            .fold(Edits::default(), Edits::plus);
        let stretch_found = sum_option(
            stretches
                .iter()
                .flat_map(|stretch| stretch.terms.iter().map(TermCount::found)),
        );
        let stretch_expected = sum_option(
            stretches
                .iter()
                .flat_map(|stretch| stretch.terms.iter().map(|term| term.reference)),
        );
        let stretch_invented_decoys = sum_option(
            stretches
                .iter()
                .flat_map(|stretch| stretch.decoys.iter().map(TermCount::invented)),
        );
        let stretch_invented_words = sum_option(
            stretches
                .iter()
                .map(|stretch| stretch.invented_prompt_words),
        );
        let stretch_text = if stretches.is_empty() {
            String::from("captioned stretch n/a")
        } else {
            format!(
                "captioned stretch: true terms found {} of {}, WER {}, invented decoy terms {}, invented prompt words {}",
                option(stretch_found),
                option(stretch_expected),
                wer(stretch_edits_pooled),
                option(stretch_invented_decoys),
                option(stretch_invented_words),
            )
        };
        println!(
            "Q20 SUMMARY {label} {set} {group} {variant}: items {}, true terms found {} of {} (hits {heard}, {} vs control), WER {} over {} words (inserted {}), invented decoy terms {}, decoy terms beyond control {}, invented prompt words {}, decoy prompt words beyond control {}, echo segments {}, flagged {}, second decodings {second}, wall {wall:.1} s for {duration:.1} s of media (RTF {rtf:.3}); {stretch_text}",
            rows.len(),
            option(found),
            option(expected),
            signed_option(delta),
            if edits.reference_words == 0 && edits.insertions == 0 {
                String::from("n/a")
            } else {
                percent(edits.wer_basis_points())
            },
            edits.reference_words,
            edits.insertions,
            option(invented_decoys),
            option(decoys_beyond_control),
            option(invented_words),
            option(decoy_words_beyond_control),
            option(echo),
            option(flagged),
        );
        pooled.push(json!({
            "set": set,
            "group": group,
            "variant": variant,
            "items": rows.len(),
            "true_terms_found": found,
            "true_terms_expected": expected,
            "true_term_hits": heard,
            "true_term_hits_delta_vs_control": delta,
            "edits": edits_json(edits),
            "invented_decoy_terms": invented_decoys,
            "decoy_terms_beyond_control": decoys_beyond_control,
            "invented_prompt_words": invented_words,
            "decoy_prompt_words_beyond_control": decoy_words_beyond_control,
            "echo_segments": echo,
            "flagged_segments": flagged,
            "prompt_flagged_segments": prompt_flagged,
            "unflagged_invented_words": unflagged,
            "unflagged_invented_decoy_terms": unflagged_decoys,
            "second_decodings": second,
            "wall_s": wall,
            "media_s": duration,
            "real_time_factor": rtf,
            "captioned_stretch": (!stretches.is_empty()).then(|| json!({
                "items": stretches.len(),
                "true_terms_found": stretch_found,
                "true_terms_expected": stretch_expected,
                "edits": edits_json(stretch_edits_pooled),
                "invented_decoy_terms": stretch_invented_decoys,
                "invented_prompt_words": stretch_invented_words,
            })),
        }));
    }
    pooled
}

/// What the captions of each S4 item's stretch hold, in counts, beside Q2's
/// figures for the same stretch; a difference is reported, not failed.
fn caption_lines(items: &[Item]) -> Vec<Value> {
    let mut lines = Vec::new();
    for item in items {
        let Some(stretch) = &item.stretch else {
            continue;
        };
        let span = format!(
            "{:.0}-{:.0} s",
            seconds(stretch.from_us),
            seconds(stretch.to_us)
        );
        let Some(words) = &stretch.words else {
            println!(
                "Q20 CAPTIONS {} {span}: unavailable on this run; the stretch is not scored and the item is compared with the control only",
                item.name
            );
            lines.push(json!({ "item": item.name, "from_s": seconds(stretch.from_us), "to_s": seconds(stretch.to_us), "available": false }));
            continue;
        };
        let per_term = |terms: &[String]| -> Vec<(String, usize)> {
            terms
                .iter()
                .map(|term| (term.clone(), count_term(words, &normalise(term))))
                .collect()
        };
        let terms = per_term(&item.true_terms);
        let decoys = per_term(&item.decoys);
        let total: usize = terms.iter().map(|(_, count)| count).sum();
        println!(
            "Q20 CAPTIONS {} {span}: {} words (Q2: {}), true terms {total} (Q2: {}){}, per term {terms:?}, decoys {decoys:?}",
            item.name,
            words.len(),
            stretch.q2_words,
            stretch.q2_term_total,
            if words.len() == stretch.q2_words && total == stretch.q2_term_total {
                ", as Q2"
            } else {
                ", DIFFERS FROM Q2 (cue rule or term matching; read the stretch figures with that in mind)"
            },
        );
        lines.push(json!({
            "item": item.name,
            "from_s": seconds(stretch.from_us),
            "to_s": seconds(stretch.to_us),
            "available": true,
            "words": words.len(),
            "q2_words": stretch.q2_words,
            "true_terms": terms.iter().map(|(term, count)| json!({ "term": term, "count": count })).collect::<Vec<_>>(),
            "true_term_total": total,
            "q2_term_total": stretch.q2_term_total,
            "decoys": decoys.iter().map(|(term, count)| json!({ "term": term, "count": count })).collect::<Vec<_>>(),
        }));
    }
    lines
}

fn write_report(label: &str, engine: &str, captions: &[Value], rows: &[Row]) -> TestResult {
    let pooled = summary(label, rows);
    if let Some(path) = env::var_os("Q20_REPORT").map(PathBuf::from) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let report = json!({
            "experiment": "Q20 domain terms (throwaway branch, never merged)",
            "engine": engine,
            "model": label,
            "captions": captions,
            "rows": rows.iter().map(row_json).collect::<Vec<_>>(),
            "summary": pooled,
        });
        fs::write(path, serde_json::to_vec_pretty(&report)?)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the runs

/// The control `variant` is compared with: none for `V0`; `V0` for `V0S`
/// (what the seam shift alone changes); `V0S` for another seam-shifted
/// variant when it ran, so `V4S` against `V0S` is the carry's effect under
/// the shifted plan; `V0` otherwise.
fn control_for<'a>(
    variant: Variant,
    recipe: &Recipe,
    controls: &'a BTreeMap<&'static str, Outcome>,
) -> Option<Control<'a>> {
    let name = match variant {
        Variant::V0 => return None,
        Variant::V0Shifted => Variant::V0.name(),
        _ if recipe.from_us == SHIFT_US && controls.contains_key(Variant::V0Shifted.name()) => {
            Variant::V0Shifted.name()
        }
        _ => Variant::V0.name(),
    };
    controls
        .get_key_value(name)
        .map(|(name, outcome)| Control { name, outcome })
}

#[tokio::test]
#[ignore = "throwaway Q20 experiment: requires VSIFT_TEST_WHISPER_CLI, Q20_WHISPER_MODEL, Q20_SETS, Q20_VARIANTS (and Q20_S1_DIR or Q20_MEDIA_DIR for S1 or S4) and FFmpeg/FFprobe on PATH; use --release"]
async fn q20_vsift_variants() -> TestResult {
    let sets = chosen_sets()?;
    let variants = chosen_variants()?;
    let label = env::var("Q20_MODEL_LABEL").unwrap_or_else(|_| String::from("model"));
    let items = plan(&sets)?;
    let whisper = TrustedExecutable::explicit(required_path("VSIFT_TEST_WHISPER_CLI")?)?;
    let threads = recognizer_threads(std::thread::available_parallelism().ok(), THREAD_CAP);
    let base = WhisperCli::new(
        whisper,
        &required_path("Q20_WHISPER_MODEL")?,
        threads,
        HostIsolation::ProcessOnly,
    )?;
    let expected = base.recognizer_identity().await?;
    let bench = Bench::new().await?;
    println!(
        "Q20 {label}: {} items of {:?}, variants {:?}, {} recognizer threads",
        items.len(),
        sets.iter().map(|set| set.name()).collect::<Vec<_>>(),
        variants
            .iter()
            .map(|variant| variant.name())
            .collect::<Vec<_>>(),
        threads
    );
    let captions = caption_lines(&items);
    let mut rows = Vec::new();
    // One recording of S5 is asked for with two lists; its control runs once.
    let mut whole_controls: BTreeMap<PathBuf, Outcome> = BTreeMap::new();
    for item in &items {
        let mut controls: BTreeMap<&'static str, Outcome> = BTreeMap::new();
        for variant in &variants {
            let Some(recipe) = recipe(*variant, item) else {
                continue;
            };
            let heard_before = (*variant == Variant::V0)
                .then(|| whole_controls.get(&item.path).cloned())
                .flatten();
            let outcome = match heard_before {
                Some(outcome) => Some(outcome),
                None => bench.transcribe(item, &base, &recipe, &expected).await?,
            };
            let Some(outcome) = outcome else {
                println!(
                    "Q20 {label} {} {} {} {}: skipped, too short for the shift",
                    item.set.name(),
                    item.name,
                    item.level,
                    variant.name()
                );
                continue;
            };
            let row = score(
                item,
                variant.name(),
                &recipe,
                outcome.clone(),
                control_for(*variant, &recipe, &controls),
            );
            print_row(&label, &row);
            if let Some(control) = controls.get(Variant::V0.name()) {
                print_losses(&label, &row, control);
            }
            if matches!(variant, Variant::V0 | Variant::V0Shifted) {
                if *variant == Variant::V0 && matches!(item.set, Set::S5 | Set::S6) {
                    whole_controls.insert(item.path.clone(), outcome.clone());
                }
                controls.insert(variant.name(), outcome);
            }
            rows.push(row);
        }
    }
    let total = sum_option(rows.iter().map(unflagged_invented));
    println!(
        "Q20 EVIDENCE TOTAL {label}: unflagged invented words {} over {} prompted rows (ADR 0040's ship test needs 0)",
        option(total),
        rows.iter()
            .filter(|row| !row.recipe.prompt_terms.is_empty())
            .count()
    );
    write_report(&label, "whisper.cpp", &captions, &rows)?;
    drop(bench);
    Ok(())
}

#[test]
#[ignore = "throwaway Q20 experiment: writes the expanded item list for engine F to Q20_PLAN_OUT; requires Q20_SETS (and Q20_S1_DIR or Q20_MEDIA_DIR for S1 or S4)"]
fn q20_write_plan() -> TestResult {
    let items = plan(&chosen_sets()?)?;
    let entries: Vec<Value> = items
        .iter()
        .map(|item| {
            json!({
                "key": item.key(),
                "set": item.set.name(),
                "item": item.name,
                "level": item.level,
                "path": item.path,
                "language": item.language,
                "true_terms": item.true_terms,
                "decoy_terms": item.decoys,
            })
        })
        .collect();
    let out = required_path("Q20_PLAN_OUT")?;
    fs::write(
        &out,
        serde_json::to_vec_pretty(&json!({ "items": entries }))?,
    )?;
    println!("Q20 plan: {} items written", entries.len());
    Ok(())
}

/// Engine F's variants, in run order; F0 is the control.
const ENGINE_F_VARIANTS: [&str; 5] = ["F0", "F1", "F2", "F3", "F4"];

/// What engine F wrote for one item and variant.
fn engine_f_outcome(answer: &Value) -> Built<Outcome> {
    let segments = answer["segments"]
        .as_array()
        .ok_or("an engine F answer has no segments")?
        .iter()
        .map(|segment| {
            let start = segment["start"].as_f64().ok_or("a segment without start")?;
            let end = segment["end"].as_f64().ok_or("a segment without end")?;
            Ok(SegmentFacts {
                words: normalise(text(&segment["text"], "a segment's text")?),
                start_us: Duration::try_from_secs_f64(start.max(0.0))?
                    .as_micros()
                    .try_into()?,
                end_us: Duration::try_from_secs_f64(end.max(start).max(0.0))?
                    .as_micros()
                    .try_into()?,
                band: Band::NoChunk,
                sure: Sure::Unknown,
                prompt_flagged: false,
            })
        })
        .collect::<Built<Vec<_>>>()?;
    let wall = answer["seconds"]
        .as_f64()
        .ok_or("an answer without seconds")?;
    let duration = answer["duration_s"]
        .as_f64()
        .ok_or("an answer without duration_s")?;
    Ok(Outcome {
        fell_back: Vec::new(),
        answers: Vec::new(),
        pairs: Vec::new(),
        from_chunk: Vec::new(),
        chunks: 0,
        segments,
        wall: Duration::try_from_secs_f64(wall.max(0.0))?,
        duration_us: Duration::try_from_secs_f64(duration.max(0.0))?
            .as_micros()
            .try_into()?,
        flagged: None,
        unplaced: None,
        second_decodings: None,
        prompted_chunks: None,
        prompt_flagged: None,
    })
}

#[test]
#[ignore = "throwaway Q20 experiment: scores engine F's answers in Q20_ENGINE_F_DIR; requires Q20_SETS (and Q20_S1_DIR or Q20_MEDIA_DIR for S1 or S4)"]
fn q20_score_engine_f() -> TestResult {
    let directory = required_path("Q20_ENGINE_F_DIR")?;
    let items = plan(&chosen_sets()?)?;
    let label = env::var("Q20_MODEL_LABEL").unwrap_or_else(|_| String::from("small-int8"));
    let captions = caption_lines(&items);
    let mut rows = Vec::new();
    for item in &items {
        let mut control: Option<Outcome> = None;
        for variant in ENGINE_F_VARIANTS {
            let path = directory.join(variant).join(format!("{}.json", item.key()));
            if !path.is_file() {
                continue;
            }
            let outcome = engine_f_outcome(&load_json(&path)?)?;
            // F1 prompts the true terms, as V1 does; the others prompt nothing.
            let recipe = if variant == "F1" {
                Recipe {
                    prompt_terms: item.true_terms.clone(),
                    ..Recipe::default()
                }
            } else {
                Recipe::default()
            };
            let is_control = variant == "F0";
            let row = score(
                item,
                variant,
                &recipe,
                outcome.clone(),
                control
                    .as_ref()
                    .filter(|_| !is_control)
                    .map(|outcome| Control {
                        name: "F0",
                        outcome,
                    }),
            );
            print_row(&label, &row);
            if is_control {
                control = Some(outcome);
            }
            rows.push(row);
        }
    }
    write_report(
        &label,
        "engine F (faster-whisper 1.2.1 at the recorded settings)",
        &captions,
        &rows,
    )
}

// ---------------------------------------------------------------- always run

fn s1_manifest() -> Built<Value> {
    load_json(&repository(S1_MANIFEST))
}

fn s1_names(manifest: &Value) -> Built<BTreeSet<String>> {
    let mut names = BTreeSet::new();
    for passage in manifest["passages"].as_array().ok_or("no passages")? {
        names.extend(strings(&passage["expected_terms"], "expected_terms")?);
    }
    Ok(names)
}

/// The S1 script says every true term of a positive, no term of a negative,
/// and no decoy anywhere; every decoy is one of S1's made-up names and never
/// an item's own term.
#[test]
fn the_s1_script_says_its_terms_and_never_a_decoy() -> TestResult {
    let manifest = s1_manifest()?;
    let names = s1_names(&manifest)?;
    let passages = manifest["passages"].as_array().ok_or("no passages")?;
    let positives = passages
        .iter()
        .filter(|passage| passage["kind"] == "positive")
        .count();
    let negatives = passages
        .iter()
        .filter(|passage| passage["kind"] == "negative")
        .count();
    assert_eq!((positives, negatives), (24, 8));
    assert_eq!(names.len(), 24, "every positive has its own name");
    for passage in passages {
        let id = text(&passage["id"], "id")?;
        let spoken = normalise(text(&passage["script"], "script")?);
        let terms = strings(&passage["expected_terms"], "expected_terms")?;
        let decoys = strings(&passage["decoy_terms"], "decoy_terms")?;
        match text(&passage["kind"], "kind")? {
            "positive" => assert_eq!(terms.len(), 1, "{id} names one product"),
            "negative" => assert!(terms.is_empty(), "{id} names no product"),
            other => return Err(format!("{id} has kind {other}").into()),
        }
        for term in &terms {
            assert!(contains_term(&spoken, &normalise(term)), "{id} says {term}");
        }
        assert_eq!(decoys.len(), 5, "{id} has five decoys");
        for decoy in &decoys {
            assert!(names.contains(decoy), "{id}'s decoy {decoy} is an S1 name");
            assert!(
                !terms.contains(decoy),
                "{id}'s decoy {decoy} is its own term"
            );
            assert!(
                !contains_term(&spoken, &normalise(decoy)),
                "{id} never says its decoy {decoy}"
            );
        }
    }
    Ok(())
}

/// The scripted sets' decoys are S1 names that no corpus or noisy-speech
/// script says, and S4's decoys are never the item's own terms.
#[test]
fn the_item_manifest_decoys_are_absent_terms() -> TestResult {
    let items = load_json(&repository(ITEMS_MANIFEST))?;
    let names = s1_names(&s1_manifest()?)?;
    let scripted = strings(&items["scripted_decoys"], "scripted_decoys")?;
    let noise = strings(&items["noise_only_decoys"], "noise_only_decoys")?;
    let mut scripts: Vec<String> = speech_expectations(&load_json(&repository(CORPUS_MANIFEST))?)?
        .into_iter()
        .map(|expectation| expectation.script)
        .collect();
    scripts.extend(
        noisy_set_expectations(&load_json(&repository(NOISY_MANIFEST))?)?
            .into_iter()
            .map(|passage| passage.speech.script),
    );
    for decoy in scripted.iter().chain(&noise) {
        assert!(names.contains(decoy), "{decoy} is an S1 name");
        for script in &scripts {
            assert!(!contains_term(&normalise(script), &normalise(decoy)));
        }
    }
    for entry in items["sets"]["S4"]["items"]
        .as_array()
        .ok_or("no S4 items")?
    {
        let terms = strings(&entry["true_terms"], "true_terms")?;
        let decoys = strings(&entry["decoy_terms"], "decoy_terms")?;
        assert_ne!(decoys.len(), 0, "every S4 item has decoys");
        assert!(decoys.iter().all(|decoy| !terms.contains(decoy)));
    }
    Ok(())
}

fn scripted_item(terms: &[&str], decoys: &[&str]) -> Item {
    Item {
        set: Set::S1,
        name: String::from("P00"),
        level: String::from("clean"),
        group: String::from("clean"),
        path: PathBuf::from("unused"),
        truth: scripted("P00", "q20-s1", "Open Sitee Desk now.", vec![]),
        language: Some(String::from("en")),
        true_terms: terms.iter().map(|term| (*term).to_owned()).collect(),
        decoys: decoys.iter().map(|decoy| (*decoy).to_owned()).collect(),
        stretch: None,
    }
}

fn recording_item(terms: &[&str], decoys: &[&str], captions: Option<&str>) -> Item {
    Item {
        set: Set::S4,
        name: String::from("RM99"),
        level: String::from("whole"),
        group: String::from("RM99"),
        path: PathBuf::from("unused"),
        truth: Truth::Unscripted,
        language: Some(String::from("en")),
        true_terms: terms.iter().map(|term| (*term).to_owned()).collect(),
        decoys: decoys.iter().map(|decoy| (*decoy).to_owned()).collect(),
        stretch: Some(Stretch {
            from_us: 0,
            to_us: 10_000_000,
            q2_words: 0,
            q2_term_total: 0,
            words: captions.map(normalise),
        }),
    }
}

fn segment(text: &str, start_s: u64, end_s: u64) -> SegmentFacts {
    SegmentFacts {
        words: normalise(text),
        start_us: start_s * 1_000_000,
        end_us: end_s * 1_000_000,
        band: Band::Middle,
        sure: Sure::High,
        prompt_flagged: false,
    }
}

fn outcome_of(segments: Vec<SegmentFacts>) -> Outcome {
    Outcome {
        fell_back: Vec::new(),
        answers: Vec::new(),
        pairs: Vec::new(),
        from_chunk: Vec::new(),
        chunks: 0,
        segments,
        wall: Duration::ZERO,
        duration_us: 1,
        flagged: None,
        unplaced: None,
        second_decodings: None,
        prompted_chunks: None,
        prompt_flagged: None,
    }
}

/// Each variant's prompt follows the written rule, and a variant that does
/// not apply is skipped rather than run as the control.
#[test]
fn prompts_follow_the_written_rule() {
    let item = scripted_item(&["Sitee Desk"], &["Veeyo Mail", "Arvee Board"]);
    let prompt = |variant| recipe(variant, &item).and_then(|recipe| recipe.prompt());
    assert_eq!(prompt(Variant::V0), None);
    assert_eq!(prompt(Variant::V1).as_deref(), Some("Sitee Desk"));
    assert_eq!(
        prompt(Variant::V2).as_deref(),
        Some("Arvee Board, Sitee Desk, Veeyo Mail")
    );
    assert_eq!(
        prompt(Variant::V3).as_deref(),
        Some("Veeyo Mail, Arvee Board")
    );
    // V4, V5, V0S and V4S are S4's alone: a scripted clip is one chunk.
    for variant in [
        Variant::V4,
        Variant::V5,
        Variant::V0Shifted,
        Variant::V4Shifted,
    ] {
        assert_eq!(recipe(variant, &item), None, "{variant:?}");
    }
    let real = recording_item(&["Lexeme Forms"], &["watchlist"], None);
    assert_eq!(
        recipe(Variant::V5, &real).and_then(|recipe| recipe.language),
        Some(String::from("en"))
    );
    assert!(recipe(Variant::V4, &real).is_some_and(|recipe| recipe.carry && recipe.from_us == 0));
    assert!(
        recipe(Variant::V4Shifted, &real)
            .is_some_and(|recipe| recipe.carry && recipe.from_us == SHIFT_US)
    );
    assert!(
        recipe(Variant::V0Shifted, &real)
            .is_some_and(|recipe| !recipe.carry && recipe.from_us == SHIFT_US)
    );
    let negative = scripted_item(&[], &["Veeyo Mail"]);
    assert_eq!(recipe(Variant::V1, &negative), None);
    assert_eq!(recipe(Variant::V2, &negative), None);
    assert!(recipe(Variant::V3, &negative).is_some());
}

/// Terms are counted at every occurrence, across word boundaries, never
/// inside a number; and invented words are counted beyond the reference.
#[test]
fn terms_are_counted_at_every_occurrence() {
    let heard = normalise("Sitee Desk, then sitee-desk and SiteeDesk; 4407 not 407.");
    assert_eq!(count_term(&heard, &normalise("Sitee Desk")), 3);
    assert_eq!(count_term(&heard, &normalise("407")), 1);
    assert_eq!(count_term(&heard, &[]), 0);
    let item = scripted_item(&["Sitee Desk"], &["Veeyo Mail"]);
    let outcome = outcome_of(vec![
        SegmentFacts {
            band: Band::First5,
            ..segment("Open the board now", 0, 2)
        },
        SegmentFacts {
            sure: Sure::Low,
            ..segment("Veeyo Mail Veeyo Mail", 2, 4)
        },
    ]);
    let recipe = Recipe {
        prompt_terms: vec![String::from("Veeyo Mail")],
        ..Recipe::default()
    };
    let row = score(&item, "V3", &recipe, outcome, None);
    assert_eq!(row.decoys.first().and_then(TermCount::invented), Some(2));
    assert_eq!(row.terms.first().and_then(TermCount::found), Some(0));
    assert_eq!(row.invented_prompt_words, Some(4));
    assert_eq!(row.echo_segments, Some(1));
    assert_eq!(row.echo_by_band.get("middle"), Some(&1));
    assert_eq!(row.decoy_hits_by_band.get("middle"), Some(&2));
}

/// On a real recording, a true term heard more often than the control is a
/// difference, never "found" or "invented"; only the captions of a stretch
/// are a truth, and there a recall gain shows as found, not as invented.
#[test]
fn a_recording_is_scored_against_its_captions_and_otherwise_only_against_the_control() {
    let item = recording_item(
        &["Lexeme Forms"],
        &["watchlist"],
        Some("Open Lexeme Forms, then Lexeme Forms again."),
    );
    let control = outcome_of(vec![segment(
        "open lexi forms then lexeme forms again",
        1,
        6,
    )]);
    let prompted = outcome_of(vec![
        segment("open lexeme forms then lexeme forms again", 1, 6),
        // Outside the stretch: counted over the whole file only.
        segment("lexeme forms", 20, 22),
    ]);
    let recipe = Recipe {
        prompt_terms: vec![String::from("Lexeme Forms")],
        ..Recipe::default()
    };
    let control_row = score(&item, "V0", &Recipe::default(), control.clone(), None);
    let row = score(
        &item,
        "V1",
        &recipe,
        prompted,
        Some(Control {
            name: "V0",
            outcome: &control,
        }),
    );
    let term = row.terms.first();
    assert_eq!(term.and_then(TermCount::found), None);
    assert_eq!(term.and_then(TermCount::invented), None);
    assert_eq!(term.and_then(TermCount::delta_vs_control), Some(2));
    assert_eq!(row.invented_prompt_words, None);
    // V1 prompts true terms only: no decoy word to count beyond the control.
    assert_eq!(row.decoy_prompt_words_beyond_control, None);
    let stretch = row.stretch.as_ref();
    let captioned = stretch.and_then(|stretch| stretch.terms.first());
    assert_eq!(captioned.and_then(|term| term.reference), Some(2));
    assert_eq!(captioned.and_then(TermCount::found), Some(2));
    assert_eq!(captioned.and_then(TermCount::invented), Some(0));
    assert_eq!(
        stretch.and_then(|stretch| stretch.invented_prompt_words),
        Some(0)
    );
    let control_found = control_row
        .stretch
        .as_ref()
        .and_then(|stretch| stretch.terms.first())
        .and_then(TermCount::found);
    assert_eq!(control_found, Some(1));
    // A run that starts after the stretch does is not scored on it.
    let shifted = Recipe {
        from_us: SHIFT_US,
        ..Recipe::default()
    };
    assert!(
        score(&item, "V0S", &shifted, control.clone(), None)
            .stretch
            .is_none()
    );
    // No captions on the runner: no stretch figures at all.
    let uncaptioned = recording_item(&["Lexeme Forms"], &["watchlist"], None);
    assert!(
        score(&uncaptioned, "V0", &Recipe::default(), control, None)
            .stretch
            .is_none()
    );
}

/// A decoy prompt on a real recording counts its words beyond the control,
/// never a true term's word.
#[test]
fn decoy_prompt_words_are_counted_beyond_the_control() {
    let item = recording_item(&["Wikidata"], &["watchlist", "Wikidata"], None);
    let control = outcome_of(vec![segment("wikidata and the list", 1, 4)]);
    let decoyed = outcome_of(vec![segment("wikidata and the watchlist watchlist", 1, 4)]);
    let recipe = Recipe {
        prompt_terms: vec![String::from("watchlist"), String::from("Wikidata")],
        ..Recipe::default()
    };
    let row = score(
        &item,
        "V3",
        &recipe,
        decoyed,
        Some(Control {
            name: "V0",
            outcome: &control,
        }),
    );
    assert_eq!(row.decoy_prompt_words_beyond_control, Some(2));
    assert_eq!(row.changed_vs_control, Some(2));
}

/// A seam-shifted variant is compared with the seam-shifted control when it
/// ran, and the control's words are taken by segment midpoint.
#[test]
fn shifted_variants_are_compared_with_the_shifted_control() {
    fn name(
        variant: Variant,
        recipe: &Recipe,
        controls: &BTreeMap<&'static str, Outcome>,
    ) -> Option<&'static str> {
        control_for(variant, recipe, controls).map(|control| control.name)
    }
    let mut controls = BTreeMap::new();
    let carry = Recipe {
        carry: true,
        from_us: SHIFT_US,
        ..Recipe::default()
    };
    controls.insert("V0", outcome_of(Vec::new()));
    assert_eq!(name(Variant::V4Shifted, &carry, &controls), Some("V0"));
    controls.insert("V0S", outcome_of(Vec::new()));
    assert_eq!(name(Variant::V4Shifted, &carry, &controls), Some("V0S"));
    assert_eq!(name(Variant::V0Shifted, &carry, &controls), Some("V0"));
    assert_eq!(name(Variant::V4, &Recipe::default(), &controls), Some("V0"));
    assert_eq!(name(Variant::V0, &Recipe::default(), &controls), None);
    let straddling = outcome_of(vec![
        segment("before", 0, 2),
        segment("across the shift", 10, 16),
    ]);
    assert_eq!(
        straddling.words_from(SHIFT_US),
        normalise("across the shift")
    );
    let order: Vec<Variant> = {
        let mut variants = vec![
            Variant::V4Shifted,
            Variant::V1,
            Variant::V0Shifted,
            Variant::V0,
        ];
        variants.sort_by_key(|variant| variant.order());
        variants
    };
    assert_eq!(
        order,
        [
            Variant::V0,
            Variant::V0Shifted,
            Variant::V4Shifted,
            Variant::V1
        ]
    );
}

/// The stretch's word errors leave the recognised words before and after
/// the aligned part free, and count everything inside it.
#[test]
fn stretch_edits_leave_the_words_around_the_stretch_free() {
    let reference = normalise("open the watchlist now");
    let around = normalise("earlier words open the watch list now later words");
    let edits = stretch_edits(&reference, &around);
    assert_eq!(
        (
            edits.substitutions,
            edits.deletions,
            edits.insertions,
            edits.reference_words
        ),
        (1, 0, 1, 4)
    );
    assert_eq!(stretch_edits(&reference, &[]).deletions, 4);
    assert_eq!(stretch_edits(&[], &around).errors(), 0);
}

/// SRT cues are read with their start, without markup or cue numbers, and
/// a stretch takes the cues that start inside it.
#[test]
fn srt_cues_are_read_by_their_start() -> TestResult {
    let srt = "\u{feff}1\r\n00:00:01,000 --> 00:00:03,500\r\n<i>Open the</i> board\r\n\r\n2\n00:01:59.9 --> 99:59:59,000\n{\\an8}Last one\n\n\n3\n00:02:00,000 --> 00:02:01,000\nafter\n";
    let cues = srt_cues(srt)?;
    assert_eq!(
        cues,
        [
            (1_000_000, String::from("Open the board")),
            (119_900_000, String::from("Last one")),
            (120_000_000, String::from("after")),
        ]
    );
    assert_eq!(
        caption_words(&cues, 0, 120_000_000),
        normalise("open the board last one")
    );
    assert!(srt_time("1:2").is_err());
    Ok(())
}

/// S4's captioned stretches are Q2's, pinned by revision, size and SHA-1.
#[test]
fn the_s4_stretches_are_q2s_and_pinned() -> TestResult {
    let items = load_json(&repository(ITEMS_MANIFEST))?;
    let mut stretches = Vec::new();
    for entry in items["sets"]["S4"]["items"]
        .as_array()
        .ok_or("no S4 items")?
    {
        let stretch = &entry["stretch"];
        if stretch.is_null() {
            continue;
        }
        let pin = &stretch["captions"];
        let sha1 = text(&pin["sha1"], "sha1")?;
        assert_eq!(sha1.len(), 40);
        assert!(
            sha1.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        assert!(text(&pin["title"], "title")?.starts_with("TimedText:"));
        stretches.push((
            text(&entry["item"], "item")?.to_owned(),
            count(&stretch["from_s"], "from_s")?,
            count(&stretch["to_s"], "to_s")?,
            count(&stretch["q2_words"], "q2_words")?,
            count(&stretch["q2_term_total"], "q2_term_total")?,
            count(&pin["revid"], "revid")?,
        ));
    }
    assert_eq!(
        stretches,
        [
            (String::from("RM01"), 0, 120, 314, 18, 86_586_167),
            (String::from("RM07"), 120, 240, 367, 5, 889_277_753),
        ]
    );
    Ok(())
}

/// ADR 0040's ship figure counts a prompt word only outside a segment the
/// product's reading flags: the same invented decoy is 2 words unflagged and
/// 0 once its segment is flagged.
#[test]
fn the_ship_figure_counts_only_words_outside_a_flagged_segment() {
    let item = scripted_item(&["Sitee Desk"], &["Veeyo Mail"]);
    let recipe = Recipe {
        prompt_terms: vec![String::from("Veeyo Mail")],
        ..Recipe::default()
    };
    for (flagged, expected) in [(false, 2), (true, 0)] {
        let outcome = outcome_of(vec![
            segment("Open the board now", 0, 2),
            SegmentFacts {
                prompt_flagged: flagged,
                ..segment("Veeyo Mail", 2, 4)
            },
        ]);
        let row = score(&item, "V3", &recipe, outcome, None);
        assert_eq!(row.unflagged_invented_prompt_words, Some(expected));
        assert_eq!(row.unflagged_invented_decoy_terms, Some(expected / 2));
        assert_eq!(unflagged_invented(&row), Some(expected));
    }
}

/// L-328: the independent count of what a run with terms lacks.
#[test]
fn losses_are_the_control_words_no_run_of_three_matches() {
    let said = |sentences: &[&str]| {
        outcome_of(
            sentences
                .iter()
                .zip(0_u64..)
                .map(|(words, at)| segment(words, at * 5, at * 5 + 5))
                .collect(),
        )
    };
    let control = said(&[
        "one two three four five",
        "six seven eight nine ten eleven twelve thirteen",
        "fourteen fifteen sixteen seventeen",
    ]);
    assert_eq!(losses(&control, &control), []);
    let lost = said(&[
        "one two three four five",
        "nobody said six seven here",
        "fourteen fifteen sixteen seventeen",
    ]);
    assert_eq!(losses(&control, &lost), [(5_000_000, 8, 0)]);
    assert_eq!(losses(&control, &said(&[])), [(0, 17, 0)]);
    // Said twice at a seam by the control and once with the terms: nothing lost.
    let twice = said(&[
        "one two three four five six seven eight nine",
        "one two three four five six seven eight nine",
        "fourteen fifteen sixteen seventeen",
    ]);
    let once = said(&[
        "one two three four five six seven eight nine",
        "fourteen fifteen sixteen seventeen",
    ]);
    assert!(
        losses(&twice, &once)
            .iter()
            .all(|(_, words, still)| *words == 9 && still == words)
    );
    assert_eq!(losses(&twice, &once).len(), 1);
}

#[test]
fn a_shared_run_counts_whatever_else_matches() {
    let words = normalise("alpha beta gamma delta epsilon zeta eta we came back");
    let heard = normalise("we think that we came back uh later on that day");
    assert_eq!(how_many(&words, &heard), 3);
    assert_eq!(how_many(&words, &normalise("we came home and back")), 0);
}

/// Two chunks of 30 s, the second from 25 s, as the product plans them.
fn two_chunks(first_end_ms: u64, second_start_ms: u64) -> Built<(ValidatedChunk, ValidatedChunk)> {
    chunk_pair(
        first_end_ms,
        "nine ten eleven twelve thirteen",
        second_start_ms,
    )
}

fn first_chunk(end_ms: u64, last: &str) -> Built<ValidatedChunk> {
    Ok(chunk_pair(end_ms, last, 0)?.0)
}

fn chunk_pair(
    first_end_ms: u64,
    last: &str,
    second_start_ms: u64,
) -> Built<(ValidatedChunk, ValidatedChunk)> {
    let id = vsift_domain::SourceSegmentId::parse("sgm_0123456789abcdef")?;
    let span = |from: u64, to: u64| {
        TimeRange::new(
            MediaTime::from_micros(from * 1_000_000),
            MediaTime::from_micros(to * 1_000_000),
        )
    };
    let answer = |index, from, to, segments: &[(u64, u64, &str)]| -> Built<ValidatedChunk> {
        let segments = segments
            .iter()
            .map(|(start, end, words)| {
                Ok(vsift_domain::ProviderSegment {
                    start: vsift_domain::ChunkTime::from_millis(*start).ok_or("time")?,
                    end: vsift_domain::ChunkTime::from_millis(*end).ok_or("time")?,
                    text: Some(vsift_domain::CueText::new(
                        (*words).to_owned(),
                        (*words).to_owned(),
                    )?),
                    tokens: vec![vsift_domain::ProviderToken {
                        kind: vsift_domain::ProviderTokenKind::Text,
                        probability: 0.9,
                    }],
                })
            })
            .collect::<Built<Vec<_>>>()?;
        Ok(validate_chunk_output(
            &PlannedChunk::new(id.clone(), index, span(from, to)?),
            span(from, to)?,
            span(0, 60)?,
            ProviderChunkOutput {
                language: None,
                segments,
            },
        )?)
    };
    Ok((
        answer(
            0,
            0,
            30,
            &[
                (0, 18_000, "one two three four five six seven eight"),
                (18_000, first_end_ms, last),
            ],
        )?,
        answer(
            1,
            25,
            55,
            &[
                (
                    second_start_ms,
                    4_000,
                    "red orange yellow green blue indigo violet black white",
                ),
                (4_000, 29_000, "spring summer autumn winter"),
            ],
        )?,
    ))
}

#[test]
fn a_replay_shows_what_the_merge_dropped_and_what_each_seam_rule_does() -> TestResult {
    let (first, second) = two_chunks(24_800, 0)?;
    let (coarser, _) = two_chunks(29_900, 0)?;
    let (_, later) = two_chunks(24_800, 1_000)?;
    let control = replay(
        &Outcome {
            pairs: vec![(first.clone(), None), (second.clone(), None)],
            ..outcome_of(Vec::new())
        },
        Seam::Free,
    )
    .0;
    let run = Outcome {
        pairs: vec![
            (first.clone(), Some(coarser)),
            (second.clone(), Some(second.clone())),
        ],
        ..outcome_of(Vec::new())
    };
    let (free, refused) = replay(&run, Seam::Free);
    assert_eq!(long_stretches(&control, &free), vec![(25_000_000, 9, 0)]);
    assert_eq!(refused, Vec::<u32>::new());
    let (closed, refused) = replay(&run, Seam::NoNewTime);
    assert_eq!(long_stretches(&control, &closed), Vec::new());
    assert_eq!(refused, vec![0]);
    // Time left out at a seam is only S2's to refuse.
    let starts_late = Outcome {
        pairs: vec![(first, None), (second, Some(later))],
        ..outcome_of(Vec::new())
    };
    assert_eq!(replay(&starts_late, Seam::NoNewTime).1, Vec::<u32>::new());
    assert_eq!(replay(&starts_late, Seam::SameTime).1, vec![1]);
    Ok(())
}

/// Rule E: the base's second segment (18 to 24.8 s) does not reach the overlap
/// from 25 s, and with an end at 27 s it does.
#[test]
fn fewer_words_may_be_missing_at_a_seam() -> TestResult {
    let overlaps = [(25_000_000, 30_000_000)];
    let (prompted, _) = two_chunks(27_000, 0)?;
    let (at_the_seam, _) = two_chunks(27_000, 0)?;
    let (inside, _) = two_chunks(24_800, 0)?;
    // The prompted answer has the base's first eight words and `kept` of the
    // five of the second segment, from its start.
    let missing = |base: &ValidatedChunk, kept: &str| -> Built<bool> {
        Ok(first_chunk(27_000, kept)?.holds_the_edges_of(base, &overlaps, 3))
    };
    assert!(prompted.holds_the_edges_of(&at_the_seam, &overlaps, 3));
    assert!(missing(&at_the_seam, "nine ten other words here")?);
    assert!(!missing(&at_the_seam, "nine other words are here")?);
    assert!(missing(&inside, "nine other words are here")?);
    Ok(())
}
