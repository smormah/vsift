//! THROWAWAY BRANCH ONLY: Q20's domain-terms experiment, never merged.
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
//! - `V4` context carried across chunks: each chunk is prompted with the
//!   kept text of the chunk before it that ends before its own audio starts;
//! - `V5` one language: `-l <language>` instead of `-l auto`;
//! - `V0S` the control on a seam-shifted plan (the range starts 12.5 s in).
//!
//! Only counts, term hits and times are printed (lines starting `Q20`) and
//! written to the optional JSON report: no text of any recording or clip
//! reaches the log or the report. The terms themselves come from the
//! committed manifests.
//!
//! ```text
//! VSIFT_TEST_WHISPER_CLI=... Q20_WHISPER_MODEL=... Q20_MODEL_LABEL=small \
//! Q20_SETS="S1 S2 S3" Q20_VARIANTS="V0 V1 V2 V3" Q20_S1_DIR=... Q20_MEDIA_DIR=... \
//! Q20_REPORT=<file> cargo test --release -p vsift-infrastructure --test q20_terms_experiment \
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
use vsift_domain::{
    ChunkLoops, ChunkPlan, DurabilityRequirement, LoopRetryVerdict, MediaSelection, MediaTime,
    OperationId, PlannedChunk, ProviderChunkOutput, SearchCoverage, SessionId, TimeRange,
    ValidatedChunk, decoded_audio_range, recognizer_threads, validate_chunk_output,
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
/// 5 s, note D9).
const EDGE_US: u64 = 5_000_000;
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
}

impl Set {
    fn parse(value: &str) -> Built<Self> {
        match value {
            "S1" => Ok(Self::S1),
            "S2" => Ok(Self::S2),
            "S3" => Ok(Self::S3),
            "S4" => Ok(Self::S4),
            other => Err(format!("unknown set {other:?}; the sets are S1, S2, S3 and S4").into()),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::S1 => "S1",
            Self::S2 => "S2",
            Self::S3 => "S3",
            Self::S4 => "S4",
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
    /// A real recording with no reference on the runner: compared with the control.
    Unscripted,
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
                path: directory.join(format!("{id}-{level}.m4a")),
                truth: scripted(
                    id,
                    "q20-s1",
                    text(&passage["script"], "an S1 script")?,
                    strings(&passage["expected_terms"], "S1 expected_terms")?,
                ),
                language: whisper_language(text(&passage["language"], "an S1 language")?),
                true_terms: strings(&passage["expected_terms"], "S1 expected_terms")?,
                decoys: strings(&passage["decoy_terms"], "S1 decoy_terms")?,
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
        path: directory.join(format!("noise-only-{level}.m4a")),
        truth: Truth::NoiseOnly,
        language: None,
        true_terms: Vec::new(),
        decoys: decoys.to_vec(),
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

fn s4_items(items_manifest: &Value, directory: &Path) -> Built<Vec<Item>> {
    let entries = items_manifest["sets"]["S4"]["items"]
        .as_array()
        .ok_or("the item manifest has no S4 items")?;
    entries
        .iter()
        .map(|entry| {
            let item = text(&entry["item"], "an S4 item")?;
            Ok(Item {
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
            other => Err(format!("unknown variant {other:?}; V0 to V5 and V0S").into()),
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
/// apply (no true terms for V1 and V2, no decoys for V2 and V3, no known
/// language for V5, a scripted clip for the seam shift).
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
        Variant::V4 => Some(Recipe {
            carry: true,
            ..Recipe::default()
        }),
        Variant::V5 => item.language.clone().map(|language| Recipe {
            language: Some(language),
            ..Recipe::default()
        }),
        Variant::V0Shifted => (item.set == Set::S4).then(|| Recipe {
            from_us: SHIFT_US,
            ..Recipe::default()
        }),
    }
}

fn chosen_variants() -> Built<Vec<Variant>> {
    let names = env::var("Q20_VARIANTS").map_err(|_| "set Q20_VARIANTS, for example \"V0 V1\"")?;
    // The control always runs first: S4's invented words are counted against it.
    let mut variants = vec![Variant::V0];
    for name in names.split_whitespace() {
        let variant = Variant::parse(name)?;
        if !variants.contains(&variant) {
            variants.push(variant);
        }
    }
    Ok(variants)
}

// ---------------------------------------------------------------- recognizers

/// Forwards to another recognizer and counts the second decodings decoding
/// profile `r0-v2` asks for, so the report says which chunks decoded twice.
struct Counted<'a, R> {
    inner: &'a R,
    second: AtomicU64,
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
        self.inner.recognize(chunk, pcm).await
    }

    async fn recognize_again(
        &self,
        chunk: &PlannedChunk,
        pcm: &SpeechPcm,
    ) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        self.second.fetch_add(1, Ordering::SeqCst);
        self.inner.recognize_again(chunk, pcm).await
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
                self.cli.clone().with_prompt_for_experiment(prompt)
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
    band: Band,
    sure: Sure,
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
}

impl Outcome {
    fn words(&self) -> Vec<String> {
        self.segments
            .iter()
            .flat_map(|segment| segment.words.iter().cloned())
            .collect()
    }

    /// The words of the segments that start at or after `from_us`.
    fn words_from(&self, from_us: u64) -> Vec<String> {
        self.segments
            .iter()
            .filter(|segment| segment.start_us >= from_us)
            .flat_map(|segment| segment.words.iter().cloned())
            .collect()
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
        let mut cli = base.clone();
        if let Some(prompt) = recipe.prompt() {
            cli = cli.with_prompt_for_experiment(prompt);
        }
        if let Some(language) = &recipe.language {
            cli = cli.with_language_for_experiment(language.clone());
        }
        let request = TranscribeRangeRequest {
            source_segment: &source,
            range,
            plan: ChunkPlan::R0,
            audio_stream: stream,
            expected,
        };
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
            let counted = Counted {
                inner: &carry,
                second: AtomicU64::new(0),
            };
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
            let counted = Counted {
                inner: &recognizer,
                second: AtomicU64::new(0),
            };
            let transcription =
                transcribe_range(request, &audio, &counted, &ProcessCancellation::new()).await?;
            (transcription, counted.second.load(Ordering::SeqCst), None)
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
                band: band_of(merged.segment.range(), windows.get(&merged.chunk).copied()),
                sure: Sure::of(merged.segment.confidence().basis_points()),
            })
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
        bound.release_verified()?;
        Ok(Some(Outcome {
            segments,
            wall,
            duration_us: range.duration_micros(),
            flagged: Some(flagged),
            unplaced: Some(unplaced),
            second_decodings: Some(second),
            prompted_chunks: prompted,
        }))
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

/// One term's counts in one run.
#[derive(Clone, Debug, Eq, PartialEq)]
struct TermCount {
    term: String,
    /// Times the reference says it (the script, or the control on S4).
    reference: Option<usize>,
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
}

/// The counts of one run of one item.
#[derive(Clone, Debug)]
struct Row {
    item: Item,
    variant: String,
    recipe: Recipe,
    outcome: Outcome,
    edits: Option<Edits>,
    terms: Vec<TermCount>,
    decoys: Vec<TermCount>,
    hits_by_band: BTreeMap<&'static str, usize>,
    hits_by_sure: BTreeMap<&'static str, usize>,
    invented_prompt_words: Option<usize>,
    echo_segments: Option<usize>,
    changed_vs_control: Option<usize>,
}

/// The reference words of a run: the script, nothing for noise, or the
/// control's words over the same range for an unscripted recording.
fn reference_words(item: &Item, recipe: &Recipe, control: Option<&Outcome>) -> Option<Vec<String>> {
    match &item.truth {
        Truth::Script(expectation) => Some(normalise(&expectation.script)),
        Truth::NoiseOnly => Some(Vec::new()),
        Truth::Unscripted => control.map(|control| control.words_from(recipe.from_us)),
    }
}

fn score(
    item: &Item,
    variant: &str,
    recipe: &Recipe,
    outcome: Outcome,
    control: Option<&Outcome>,
    is_control: bool,
) -> Row {
    let heard = outcome.words();
    // The control is not compared with itself.
    let reference = if is_control && matches!(item.truth, Truth::Unscripted) {
        None
    } else {
        reference_words(item, recipe, control)
    };
    let edits = match &item.truth {
        Truth::Script(_) | Truth::NoiseOnly => reference
            .as_ref()
            .map(|reference| word_edits(reference, &heard)),
        Truth::Unscripted => None,
    };
    let count = |term: &String| TermCount {
        term: term.clone(),
        reference: reference
            .as_ref()
            .map(|reference| count_term(reference, &normalise(term))),
        heard: count_term(&heard, &normalise(term)),
    };
    let terms: Vec<TermCount> = item.true_terms.iter().map(count).collect();
    let decoys: Vec<TermCount> = item.decoys.iter().map(count).collect();
    let mut hits_by_band: BTreeMap<&'static str, usize> =
        Band::ALL.iter().map(|band| (band.name(), 0)).collect();
    let mut hits_by_sure: BTreeMap<&'static str, usize> =
        Sure::ALL.iter().map(|sure| (sure.name(), 0)).collect();
    for segment in &outcome.segments {
        let hits: usize = item
            .true_terms
            .iter()
            .map(|term| count_term(&segment.words, &normalise(term)))
            .sum();
        *hits_by_band.entry(segment.band.name()).or_default() += hits;
        *hits_by_sure.entry(segment.sure.name()).or_default() += hits;
    }
    let prompt_words: BTreeSet<String> = recipe
        .prompt_terms
        .iter()
        .flat_map(|term| normalise(term))
        .collect();
    let invented_prompt_words = if prompt_words.is_empty() {
        None
    } else {
        reference.as_ref().map(|reference| {
            prompt_words
                .iter()
                .map(|word| count_word(&heard, word).saturating_sub(count_word(reference, word)))
                .sum()
        })
    };
    let echo_segments = (!prompt_words.is_empty()).then(|| {
        outcome
            .segments
            .iter()
            .filter(|segment| {
                let prompted = segment
                    .words
                    .iter()
                    .filter(|word| prompt_words.contains(*word))
                    .count();
                segment.words.len() >= 2
                    && prompted * 100 >= segment.words.len() * ECHO_SHARE_PERCENT
            })
            .count()
    });
    let changed_vs_control = match (&item.truth, control, is_control) {
        (Truth::Unscripted, Some(control), false) => {
            Some(word_edits(&control.words_from(recipe.from_us), &heard).errors())
        }
        _ => None,
    };
    Row {
        item: item.clone(),
        variant: variant.to_owned(),
        recipe: recipe.clone(),
        outcome,
        edits,
        terms,
        decoys,
        hits_by_band,
        hits_by_sure,
        invented_prompt_words,
        echo_segments,
        changed_vs_control,
    }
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

fn sum_option(values: impl Iterator<Item = Option<usize>>) -> Option<usize> {
    values.fold(None, |total, value| match (total, value) {
        (None, None) => None,
        (total, value) => Some(total.unwrap_or(0) + value.unwrap_or(0)),
    })
}

fn term_json(term: &TermCount) -> Value {
    json!({
        "term": term.term,
        "reference": term.reference,
        "heard": term.heard,
        "found": term.found(),
        "invented": term.invented(),
    })
}

fn print_row(label: &str, row: &Row) {
    let found = sum_option(row.terms.iter().map(TermCount::found));
    let expected = sum_option(row.terms.iter().map(|term| term.reference));
    let heard: usize = row.terms.iter().map(|term| term.heard).sum();
    let invented_decoys = sum_option(row.decoys.iter().map(TermCount::invented));
    println!(
        "Q20 {label} {} {} {} {}: duration {:.1} s, wall {:.1} s, segments {}, true-term hits {heard} (found {} of {}), WER {}, invented decoy terms {}, invented prompt words {}, echo segments {}, changed words vs control {}, flagged {}, unplaced {}, second decodings {}, prompted chunks {}, hits by position {:?}, hits by confidence {:?}",
        row.item.set.name(),
        row.item.name,
        row.item.level,
        row.variant,
        seconds(row.outcome.duration_us),
        row.outcome.wall.as_secs_f64(),
        row.outcome.segments.len(),
        option(found),
        option(expected),
        row.edits.map_or_else(
            || String::from("n/a"),
            |edits| format!(
                "{} (S{} D{} I{} of {})",
                percent(edits.wer_basis_points()),
                edits.substitutions,
                edits.deletions,
                edits.insertions,
                edits.reference_words
            )
        ),
        option(invented_decoys),
        option(row.invented_prompt_words),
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
    );
    for term in row.terms.iter().chain(&row.decoys) {
        let kind = if row.terms.contains(term) {
            "true"
        } else {
            "decoy"
        };
        println!(
            "Q20 {label} {} {} {} {} {kind} term {:?}: heard {}, reference {}",
            row.item.set.name(),
            row.item.name,
            row.item.level,
            row.variant,
            term.term,
            term.heard,
            option(term.reference),
        );
    }
}

fn row_json(row: &Row) -> Value {
    json!({
        "set": row.item.set.name(),
        "item": row.item.name,
        "level": row.item.level,
        "group": row.item.group,
        "variant": row.variant,
        "prompt_terms": row.recipe.prompt_terms,
        "language": row.recipe.language,
        "context_carry": row.recipe.carry,
        "from_us": row.recipe.from_us,
        "duration_s": seconds(row.outcome.duration_us),
        "wall_s": row.outcome.wall.as_secs_f64(),
        "segments": row.outcome.segments.len(),
        "edits": row.edits.map(|edits| json!({
            "reference_words": edits.reference_words,
            "substitutions": edits.substitutions,
            "deletions": edits.deletions,
            "insertions": edits.insertions,
        })),
        "true_terms": row.terms.iter().map(term_json).collect::<Vec<_>>(),
        "decoys": row.decoys.iter().map(term_json).collect::<Vec<_>>(),
        "hits_by_position": row.hits_by_band,
        "hits_by_confidence": row.hits_by_sure,
        "invented_prompt_words": row.invented_prompt_words,
        "echo_segments": row.echo_segments,
        "changed_words_vs_control": row.changed_vs_control,
        "flagged_segments": row.outcome.flagged,
        "unplaced_stretches": row.outcome.unplaced,
        "second_decodings": row.outcome.second_decodings,
        "prompted_chunks": row.outcome.prompted_chunks,
    })
}

/// Pools the rows of one set, group and variant.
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
        let found = sum_option(
            rows.iter()
                .flat_map(|row| row.terms.iter().map(TermCount::found)),
        );
        let expected = sum_option(
            rows.iter()
                .flat_map(|row| row.terms.iter().map(|term| term.reference)),
        );
        let heard: usize = rows
            .iter()
            .flat_map(|row| row.terms.iter().map(|term| term.heard))
            .sum();
        let invented_decoys = sum_option(
            rows.iter()
                .flat_map(|row| row.decoys.iter().map(TermCount::invented)),
        );
        let invented_words = sum_option(rows.iter().map(|row| row.invented_prompt_words));
        let echo = sum_option(rows.iter().map(|row| row.echo_segments));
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
        println!(
            "Q20 SUMMARY {label} {set} {group} {variant}: items {}, true terms found {} of {} (hits {heard}), WER {} over {} words (inserted {}), invented decoy terms {}, invented prompt words {}, echo segments {}, flagged {}, second decodings {second}, wall {wall:.1} s for {duration:.1} s of media (RTF {rtf:.3})",
            rows.len(),
            option(found),
            option(expected),
            if edits.reference_words == 0 && edits.insertions == 0 {
                String::from("n/a")
            } else {
                percent(edits.wer_basis_points())
            },
            edits.reference_words,
            edits.insertions,
            option(invented_decoys),
            option(invented_words),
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
            "edits": {
                "reference_words": edits.reference_words,
                "substitutions": edits.substitutions,
                "deletions": edits.deletions,
                "insertions": edits.insertions,
            },
            "invented_decoy_terms": invented_decoys,
            "invented_prompt_words": invented_words,
            "echo_segments": echo,
            "flagged_segments": flagged,
            "second_decodings": second,
            "wall_s": wall,
            "media_s": duration,
            "real_time_factor": rtf,
        }));
    }
    pooled
}

fn write_report(label: &str, engine: &str, rows: &[Row]) -> TestResult {
    let pooled = summary(label, rows);
    if let Some(path) = env::var_os("Q20_REPORT").map(PathBuf::from) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let report = json!({
            "experiment": "Q20 domain terms (throwaway branch, never merged)",
            "engine": engine,
            "model": label,
            "rows": rows.iter().map(row_json).collect::<Vec<_>>(),
            "summary": pooled,
        });
        fs::write(path, serde_json::to_vec_pretty(&report)?)?;
    }
    Ok(())
}

// ---------------------------------------------------------------- the runs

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
    let mut rows = Vec::new();
    for item in &items {
        let mut control: Option<Outcome> = None;
        for variant in &variants {
            let Some(recipe) = recipe(*variant, item) else {
                continue;
            };
            let Some(outcome) = bench.transcribe(item, &base, &recipe, &expected).await? else {
                println!(
                    "Q20 {label} {} {} {} {}: skipped, too short for the shift",
                    item.set.name(),
                    item.name,
                    item.level,
                    variant.name()
                );
                continue;
            };
            let is_control = *variant == Variant::V0;
            let row = score(
                item,
                variant.name(),
                &recipe,
                outcome.clone(),
                control.as_ref(),
                is_control,
            );
            print_row(&label, &row);
            if is_control {
                control = Some(outcome);
            }
            rows.push(row);
        }
    }
    write_report(&label, "whisper.cpp", &rows)?;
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
            Ok(SegmentFacts {
                words: normalise(text(&segment["text"], "a segment's text")?),
                start_us: Duration::try_from_secs_f64(start.max(0.0))?
                    .as_micros()
                    .try_into()?,
                band: Band::NoChunk,
                sure: Sure::Unknown,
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
        segments,
        wall: Duration::try_from_secs_f64(wall.max(0.0))?,
        duration_us: Duration::try_from_secs_f64(duration.max(0.0))?
            .as_micros()
            .try_into()?,
        flagged: None,
        unplaced: None,
        second_decodings: None,
        prompted_chunks: None,
    })
}

#[test]
#[ignore = "throwaway Q20 experiment: scores engine F's answers in Q20_ENGINE_F_DIR; requires Q20_SETS (and Q20_S1_DIR or Q20_MEDIA_DIR for S1 or S4)"]
fn q20_score_engine_f() -> TestResult {
    let directory = required_path("Q20_ENGINE_F_DIR")?;
    let items = plan(&chosen_sets()?)?;
    let label = env::var("Q20_MODEL_LABEL").unwrap_or_else(|_| String::from("small-int8"));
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
                control.as_ref(),
                is_control,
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
    assert_eq!(
        recipe(Variant::V5, &item).and_then(|recipe| recipe.language),
        Some(String::from("en"))
    );
    assert!(recipe(Variant::V4, &item).is_some_and(|recipe| recipe.carry));
    assert_eq!(recipe(Variant::V0Shifted, &item), None);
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
    let outcome = Outcome {
        segments: vec![
            SegmentFacts {
                words: normalise("Open the board now"),
                start_us: 0,
                band: Band::First5,
                sure: Sure::High,
            },
            SegmentFacts {
                words: normalise("Veeyo Mail Veeyo Mail"),
                start_us: 2_000_000,
                band: Band::Middle,
                sure: Sure::Low,
            },
        ],
        wall: Duration::ZERO,
        duration_us: 1,
        flagged: None,
        unplaced: None,
        second_decodings: None,
        prompted_chunks: None,
    };
    let recipe = Recipe {
        prompt_terms: vec![String::from("Veeyo Mail")],
        ..Recipe::default()
    };
    let row = score(&item, "V3", &recipe, outcome, None, false);
    assert_eq!(row.decoys.first().and_then(TermCount::invented), Some(2));
    assert_eq!(row.terms.first().and_then(TermCount::found), Some(0));
    assert_eq!(row.invented_prompt_words, Some(4));
    assert_eq!(row.echo_segments, Some(1));
}

/// The experiment's builders add exactly `-l <language>` and `--prompt
/// <text>`, one argument each, and leave the product's list alone otherwise.
#[test]
fn the_experiment_builders_change_only_the_language_and_the_prompt() -> TestResult {
    let executable = TrustedExecutable::explicit(env::current_exe()?)?;
    let model = env::temp_dir().join(format!("vsift-q20-argv-{}.bin", std::process::id()));
    fs::write(&model, b"model")?;
    let cli = WhisperCli::new(
        executable,
        &model,
        NonZeroU16::new(4).ok_or("zero")?,
        HostIsolation::ProcessOnly,
    );
    fs::remove_file(&model)?;
    let cli = cli?;
    let work = Path::new("/work");
    let argv = |cli: &WhisperCli| -> Vec<String> {
        cli.argv(
            WhisperDecoding::First,
            &work.join("chunk-00000.wav"),
            &work.join("chunk-00000"),
        )
        .into_iter()
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect()
    };
    let product = argv(&cli);
    assert!(product.windows(2).any(|pair| pair == ["-l", "auto"]));
    assert!(!product.iter().any(|argument| argument == "--prompt"));
    let changed = argv(
        &cli.clone()
            .with_prompt_for_experiment("Sitee Desk, \"quoted\" -x")
            .with_language_for_experiment("en"),
    );
    assert!(changed.windows(2).any(|pair| pair == ["-l", "en"]));
    assert_eq!(
        changed.get(changed.len().saturating_sub(2)..),
        Some(
            [
                String::from("--prompt"),
                String::from("Sitee Desk, \"quoted\" -x")
            ]
            .as_slice()
        )
    );
    assert_eq!(changed.len(), product.len() + 2);
    Ok(())
}
