//! A run with the person's terms (ADR 0040, the note of 2026-12-30; L-328):
//! each chunk is recognised without them first, and the answer the terms prompt
//! takes its place only when it lost none of its words.
//!
//! Each chunk is scripted by what it answers to each question. The recognizer
//! writes down every question in order, so a test says how often, in what order
//! and in which language it was asked.

use std::{
    collections::BTreeMap,
    future::Future,
    num::NonZeroU16,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
};

use vsift_domain::{
    AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider, AsrProviderBuild,
    CheckpointOutcome, ChunkCheckpoint, ChunkPlan, ChunkTime, CueText, DetectionProbability,
    DetectionReading, LanguageTag, MediaTime, PlannedChunk, PromptTerms, ProviderChunkOutput,
    ProviderSegment, ProviderToken, ProviderTokenKind, RecognitionKey, Sha256Hex, SourceSegment,
    SourceSegmentId, SpokenLanguage, TimeRange,
};

use super::{
    AsrCancellation, AsrFailureReason, AsrRunFailure, AsrTranscription, CheckpointScope,
    CheckpointUse, DecodingPass, RecognizerIdentity, SpeechAudioError, SpeechAudioSource,
    SpeechPcm, SpeechRecognitionError, SpeechRecognizer, TranscribeRangeRequest,
    transcribe_range_checkpointed,
};
use crate::job::{CheckpointRead, CheckpointStoreError, ChunkCheckpoints};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER_DIGEST: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
const SECOND: u64 = 1_000_000;
const STRIDE_SECONDS: u64 = 25;

const OPENING: &str = "thank you all very much for coming out here tonight";
const MISSPELT: &str = "and now we open the lexime forms page together";
const SPELT: &str = "and now we open the Lexeme Forms page together";
const TURKISH: &str = "bugün size yeni raporu göstermek istiyorum çünkü her şey değişti";

/// What one question is answered with.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Heard {
    /// The recognizer has no answer of this kind (a host's, by default).
    NoSetting,
    /// These words over 6 to 12 s, and the second ones over 14 to 22 s.
    Says(&'static str, &'static str, &'static str),
    /// Every word, but the last segment claims the time up to the chunk's end.
    RunsOn(&'static str, &'static str, &'static str),
    /// The second words alone, over the time of both: how a prompted answer
    /// loses speech.
    Loses(&'static str, &'static str),
    /// Both, then the same short sentence six times.
    Loops(&'static str, &'static str, &'static str),
    /// No segment at all.
    Nothing,
    /// One segment that starts after the audio ends: the rules refuse it.
    Unplaceable,
    Fails(SpeechRecognitionError),
}

const BASE: Heard = Heard::Says("en", OPENING, MISSPELT);
const PROMPTED: Heard = Heard::Says("en", OPENING, SPELT);

/// What a chunk answers to each question.
#[derive(Clone, Copy, Debug)]
struct Script {
    first: Heard,
    after_a_loop: Heard,
    prompted: Heard,
    /// Told English after it was heard as another language.
    told: Heard,
    /// Told English and prompted.
    told_and_prompted: Heard,
}

impl Script {
    const fn new(first: Heard, prompted: Heard) -> Self {
        Self {
            first,
            after_a_loop: Heard::NoSetting,
            prompted,
            told: Heard::NoSetting,
            told_and_prompted: prompted,
        }
    }
}

/// One question the recognizer was asked: about which chunk, and in which
/// language when one was named.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Asked {
    First(u32),
    AfterALoop(u32),
    Reading(u32),
    Told(u32, &'static str),
    Prompted(u32, Option<&'static str>),
}

struct Recogniser {
    chunks: Vec<Script>,
    terms: Option<PromptTerms>,
    asked: Mutex<Vec<Asked>>,
    /// Set as a first answer is given, for the test that cancels there.
    stop_after_the_first: Option<Arc<Stop>>,
}

impl Recogniser {
    fn new(chunks: &[Script], terms: Option<PromptTerms>) -> Self {
        Self {
            chunks: chunks.to_vec(),
            terms,
            asked: Mutex::default(),
            stop_after_the_first: None,
        }
    }

    fn asked(&self) -> Built<Vec<Asked>> {
        Ok(self.asked.lock().map_err(|_| "poisoned")?.clone())
    }

    fn script(&self, chunk: &PlannedChunk, asked: Asked) -> Result<Script, SpeechRecognitionError> {
        self.asked
            .lock()
            .map_err(|_| SpeechRecognitionError::Io)?
            .push(asked);
        usize::try_from(chunk.index())
            .ok()
            .and_then(|index| self.chunks.get(index).copied())
            .ok_or(SpeechRecognitionError::Io)
    }
}

impl SpeechRecognizer for Recogniser {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(identity(self.terms.clone()).map_err(|_| SpeechRecognitionError::Io))
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        if let Some(stop) = &self.stop_after_the_first {
            stop.0.store(true, Ordering::SeqCst);
        }
        std::future::ready(
            self.script(chunk, Asked::First(chunk.index()))
                .and_then(|script| answer(script.first)?.ok_or(SpeechRecognitionError::Io)),
        )
    }

    fn recognize_again(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        std::future::ready(
            self.script(chunk, Asked::AfterALoop(chunk.index()))
                .and_then(|script| answer(script.after_a_loop)),
        )
    }

    fn language_reading(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
        _heard: SpokenLanguage,
    ) -> impl Future<Output = Result<DetectionReading, SpeechRecognitionError>> + Send {
        std::future::ready(self.script(chunk, Asked::Reading(chunk.index())).map(|_| {
            DetectionProbability::from_millionths(539_012)
                .map_or(DetectionReading::Unreadable, DetectionReading::Read)
        }))
    }

    fn recognize_in(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
        language: SpokenLanguage,
        _pass: DecodingPass,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        std::future::ready(
            self.script(chunk, Asked::Told(chunk.index(), language.code()))
                .and_then(|script| answer(script.told)),
        )
    }

    fn recognize_prompted(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
        language: Option<SpokenLanguage>,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        let language = language.map(SpokenLanguage::code);
        std::future::ready(
            self.script(chunk, Asked::Prompted(chunk.index(), language))
                .and_then(|script| {
                    let heard_as_another = matches!(script.first, Heard::Says("tr", ..));
                    answer(if heard_as_another && language == Some("en") {
                        script.told_and_prompted
                    } else {
                        script.prompted
                    })
                }),
        )
    }
}

fn answer(heard: Heard) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
    let (language, segments) = match heard {
        Heard::NoSetting => return Ok(None),
        Heard::Fails(error) => return Err(error),
        Heard::Says(language, first, last) => (
            language,
            vec![(6_000, 12_000, first), (14_000, 22_000, last)],
        ),
        Heard::RunsOn(language, first, last) => (
            language,
            vec![(6_000, 12_000, first), (14_000, 29_900, last)],
        ),
        Heard::Loses(language, last) => (language, vec![(6_000, 22_000, last)]),
        Heard::Loops(language, first, last) => {
            let mut segments = vec![(6_000, 10_000, first), (10_000, 14_000, last)];
            segments.extend(
                (14..20).map(|second| (second * 1_000, second * 1_000 + 1_000, "we will win this")),
            );
            (language, segments)
        }
        Heard::Nothing => ("en", vec![]),
        Heard::Unplaceable => ("en", vec![(40_000, 41_000, OPENING)]),
    };
    let time = |ms| ChunkTime::from_millis(ms).ok_or(SpeechRecognitionError::Io);
    Ok(Some(ProviderChunkOutput {
        language: LanguageTag::parse(language).ok(),
        segments: segments
            .into_iter()
            .map(|(start, end, words)| {
                Ok(ProviderSegment {
                    start: time(start)?,
                    end: time(end)?,
                    text: Some(
                        CueText::new(words.to_owned(), words.to_owned())
                            .map_err(|_| SpeechRecognitionError::Io)?,
                    ),
                    tokens: vec![ProviderToken {
                        kind: ProviderTokenKind::Text,
                        probability: 0.8,
                    }],
                })
            })
            .collect::<Result<_, _>>()?,
    }))
}

fn identity(terms: Option<PromptTerms>) -> Built<RecognizerIdentity> {
    Ok(RecognizerIdentity {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(DIGEST)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(DIGEST)?),
        decoding: AsrDecodingProfile::CURRENT,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        prompt_terms: terms,
        given_language: None,
    })
}

struct Audio;

impl SpeechAudioSource for Audio {
    fn speech_pcm(
        &self,
        chunk: &PlannedChunk,
    ) -> impl Future<Output = Result<SpeechPcm, SpeechAudioError>> + Send {
        std::future::ready(
            usize::try_from(chunk.window().duration_micros() / 1_000 * 16)
                .map_err(|_| SpeechAudioError::ResourceLimit)
                .map(|count| SpeechPcm {
                    actual_start: chunk.window().start(),
                    samples: vec![3_000; count],
                }),
        )
    }
}

struct Stop(AtomicBool);

impl AsrCancellation for Stop {
    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Checkpoints in memory, by chunk index.
#[derive(Default)]
struct Checkpoints(Mutex<BTreeMap<u32, ChunkCheckpoint>>);

impl ChunkCheckpoints for Checkpoints {
    fn load(&self, index: u32) -> CheckpointRead {
        self.0
            .lock()
            .ok()
            .and_then(|stored| stored.get(&index).cloned())
            .map_or(CheckpointRead::Absent, |checkpoint| {
                CheckpointRead::Found(Box::new(checkpoint))
            })
    }

    fn store(&self, checkpoint: &ChunkCheckpoint) -> Result<(), CheckpointStoreError> {
        if let Ok(mut stored) = self.0.lock() {
            stored.insert(checkpoint.index(), checkpoint.clone());
        }
        Ok(())
    }

    fn discard(&self, index: u32) {
        if let Ok(mut stored) = self.0.lock() {
            stored.remove(&index);
        }
    }
}

type Ran = Result<(AsrTranscription, CheckpointUse), AsrRunFailure>;

/// The recording that the recogniser's chunks cover.
fn recording(recogniser: &Recogniser) -> Built<SourceSegment> {
    let chunks = u64::try_from(recogniser.chunks.len())?;
    Ok(SourceSegment::whole_file(
        SourceSegmentId::parse("sgm_0123456789abcdef")?,
        MediaTime::from_micros((chunks * STRIDE_SECONDS + 5) * SECOND),
    )?)
}

async fn run_with(
    recogniser: &Recogniser,
    checkpoints: &Checkpoints,
    key: &str,
    stop: &Stop,
) -> Built<Ran> {
    let range = recording(recogniser)?.range();
    run_over(recogniser, checkpoints, key, stop, range).await
}

/// A run over `range`, which may be a part of the recording.
async fn run_over(
    recogniser: &Recogniser,
    checkpoints: &Checkpoints,
    key: &str,
    stop: &Stop,
    range: TimeRange,
) -> Built<Ran> {
    let source = recording(recogniser)?;
    let expected = identity(recogniser.terms.clone())?;
    let key = RecognitionKey::new(Sha256Hex::parse(key)?);
    Ok(transcribe_range_checkpointed(
        TranscribeRangeRequest {
            source_segment: &source,
            range,
            plan: ChunkPlan::R0,
            audio_stream: 1,
            expected: &expected,
        },
        CheckpointScope {
            checkpoints,
            key: &key,
            progress: &crate::NoProgress,
            observer: &crate::NoObserver,
            stopwatch: &crate::StoppedStopwatch,
            seed: None,
            gate: None,
        },
        &Audio,
        recogniser,
        stop,
    )
    .await)
}

async fn run(recogniser: &Recogniser, checkpoints: &Checkpoints) -> Built<Ran> {
    run_with(
        recogniser,
        checkpoints,
        DIGEST,
        &Stop(AtomicBool::new(false)),
    )
    .await
}

async fn run_once(recogniser: &Recogniser) -> Built<AsrTranscription> {
    Ok(run(recogniser, &Checkpoints::default()).await??.0)
}

fn terms() -> Built<Option<PromptTerms>> {
    Ok(Some(PromptTerms::parse_list("Lexeme Forms")?))
}

fn texts(transcription: &AsrTranscription) -> Vec<&str> {
    transcription
        .segments
        .iter()
        .map(|segment| segment.segment.text().text())
        .collect()
}

/// The checkpoint's raw answer of chunk `index`.
fn stored(checkpoints: &Checkpoints, index: u32) -> Built<Option<ProviderChunkOutput>> {
    match checkpoints.load(index) {
        CheckpointRead::Found(found) => match found.outcome() {
            CheckpointOutcome::Recognised { output, .. } => Ok(Some(output.clone())),
            _ => Err("the stored outcome is not a recognised answer".into()),
        },
        _ => Ok(None),
    }
}

/// Without terms nothing is asked that was not asked before. With them every
/// chunk is asked once more, in the language it was heard in.
#[tokio::test]
async fn a_run_with_terms_asks_twice_and_one_without_asks_once() -> TestResult {
    let chunks = [Script::new(BASE, PROMPTED); 2];
    let without = Recogniser::new(&chunks, None);
    let kept = run_once(&without).await?;
    assert_eq!(without.asked()?, [Asked::First(0), Asked::First(1)]);
    assert_eq!(texts(&kept), [OPENING, MISSPELT, OPENING, MISSPELT]);

    let with = Recogniser::new(&chunks, terms()?);
    let kept = run_once(&with).await?;
    assert_eq!(
        with.asked()?,
        [
            Asked::First(0),
            Asked::Prompted(0, Some("en")),
            Asked::First(1),
            Asked::Prompted(1, Some("en")),
        ]
    );
    assert_eq!(texts(&kept), [OPENING, SPELT, OPENING, SPELT]);
    assert_eq!(kept.run.prompt_terms(), terms()?.as_ref());
    Ok(())
}

/// L-328: whatever is wrong with the prompted answer, the chunk keeps the one
/// without the prompt, whole, and the run goes on. Each chunk is judged alone.
#[tokio::test]
async fn the_answer_without_the_terms_stands_unless_the_prompted_one_is_as_complete() -> TestResult
{
    let cases = [
        Heard::NoSetting,
        Heard::Loses("en", SPELT),
        Heard::Says(
            "en",
            "something else was said here in the same place",
            SPELT,
        ),
        Heard::Loops("en", OPENING, SPELT),
        Heard::Says("tr", OPENING, SPELT),
        Heard::Nothing,
        Heard::Unplaceable,
        Heard::Fails(SpeechRecognitionError::Io),
        Heard::Fails(SpeechRecognitionError::Deadline),
    ];
    for prompted in cases {
        let chunks = [Script::new(BASE, prompted), Script::new(BASE, PROMPTED)];
        let recogniser = Recogniser::new(&chunks, terms()?);
        let kept = run_once(&recogniser).await?;
        assert_eq!(
            texts(&kept),
            [OPENING, MISSPELT, OPENING, SPELT],
            "{prompted:?}"
        );
        assert_eq!(kept.unplaced, [], "{prompted:?}");
        assert_eq!(recogniser.asked()?.len(), 4, "{prompted:?}");
    }
    Ok(())
}

/// In the overlap with the next chunk the base claims nothing, so a prompted
/// answer that runs on into it is refused, though it has every word. The last
/// chunk's end is the recording's: nobody else hears that time.
#[tokio::test]
async fn a_prompted_answer_that_runs_on_into_the_next_chunk_is_refused() -> TestResult {
    let chunks = [Script::new(BASE, Heard::RunsOn("en", OPENING, SPELT)); 2];
    let kept = run_once(&Recogniser::new(&chunks, terms()?)).await?;
    assert_eq!(texts(&kept), [OPENING, MISSPELT, OPENING, SPELT]);
    Ok(())
}

/// The end of a run over a part of the recording is a seam too, though the run
/// has no next chunk: the part goes into a transcript that has text there, and
/// a run over the whole recording can take the stored answer. The same answer
/// is kept where the recording itself ends.
#[tokio::test]
async fn the_edge_of_a_run_over_a_part_is_a_seam() -> TestResult {
    let runs_on = Script::new(BASE, Heard::RunsOn("en", OPENING, SPELT));
    let first_window = recording(&Recogniser::new(&[runs_on], None))?.range();
    for (chunks, expected) in [(vec![runs_on; 2], MISSPELT), (vec![runs_on], SPELT)] {
        let recogniser = Recogniser::new(&chunks, terms()?);
        let (kept, _) = run_over(
            &recogniser,
            &Checkpoints::default(),
            DIGEST,
            &Stop(AtomicBool::new(false)),
            first_window,
        )
        .await??;
        assert_eq!(texts(&kept), [OPENING, expected]);
    }
    Ok(())
}

/// An answer that a prompt cannot improve is not asked for again: one that
/// looped, whatever the second setting made of it, and one without words, which
/// the terms could only fill with words nobody said.
#[tokio::test]
async fn a_loop_or_silence_is_not_prompted() -> TestResult {
    let looped = Script {
        after_a_loop: Heard::NoSetting,
        ..Script::new(Heard::Loops("en", OPENING, MISSPELT), PROMPTED)
    };
    let recogniser = Recogniser::new(&[looped], terms()?);
    let with = run_once(&recogniser).await?;
    assert_eq!(recogniser.asked()?, [Asked::First(0), Asked::AfterALoop(0)]);
    let without = run_once(&Recogniser::new(&[looped], None)).await?;
    assert_eq!(with.segments, without.segments);
    assert_eq!(with.unplaced, without.unplaced);

    let silent = Recogniser::new(&[Script::new(Heard::Nothing, PROMPTED)], terms()?);
    let kept = run_once(&silent).await?;
    assert_eq!(silent.asked()?, [Asked::First(0)]);
    assert_eq!(kept.segments, []);
    Ok(())
}

/// The checkpoint holds the answer that was kept, prompted or not, so a resume
/// gives the same transcript and asks the recognizer nothing.
#[tokio::test]
async fn the_checkpoint_stores_the_kept_answer_and_a_resume_asks_nothing() -> TestResult {
    let chunks = [
        Script::new(BASE, PROMPTED),
        Script::new(BASE, Heard::Loses("en", SPELT)),
    ];
    let checkpoints = Checkpoints::default();
    let (first, _) = run(&Recogniser::new(&chunks, terms()?), &checkpoints).await??;
    assert_eq!(stored(&checkpoints, 0)?, answer(PROMPTED)?);
    assert_eq!(stored(&checkpoints, 1)?, answer(BASE)?);

    let resumed = Recogniser::new(&chunks, terms()?);
    let (second, used) = run(&resumed, &checkpoints).await??;
    assert_eq!(used.reused, 2);
    assert_eq!(resumed.asked()?, []);
    assert_eq!(second, first);
    Ok(())
}

/// A cancellation in the prompted decoding ends the run, and one that arrives
/// before it is asked is seen. Neither stores the half-finished chunk, so a
/// resume asks for that chunk from the start and for no finished one.
#[tokio::test]
async fn a_cancellation_during_the_prompted_decoding_ends_the_run() -> TestResult {
    let finished = Script::new(BASE, PROMPTED);
    let cancelled = Script::new(BASE, Heard::Fails(SpeechRecognitionError::Cancelled));
    let checkpoints = Checkpoints::default();
    let recogniser = Recogniser::new(&[finished, cancelled], terms()?);
    let Err(failure) = run(&recogniser, &checkpoints).await? else {
        return Err("a cancelled run gave a transcript".into());
    };
    assert_eq!(failure.failure.reason, AsrFailureReason::Cancelled);
    assert!(stored(&checkpoints, 0)?.is_some());
    assert_eq!(stored(&checkpoints, 1)?, None);

    let resumed = Recogniser::new(&[finished, finished], terms()?);
    let (kept, used) = run(&resumed, &checkpoints).await??;
    assert_eq!(used.reused, 1);
    assert_eq!(
        resumed.asked()?,
        [Asked::First(1), Asked::Prompted(1, Some("en"))]
    );
    let in_one_go = run_once(&Recogniser::new(&[finished, finished], terms()?)).await?;
    assert_eq!(kept, in_one_go);

    let stop = Arc::new(Stop(AtomicBool::new(false)));
    let mut stopped = Recogniser::new(&[finished], terms()?);
    stopped.stop_after_the_first = Some(Arc::clone(&stop));
    let Err(failure) = run_with(&stopped, &Checkpoints::default(), DIGEST, &stop).await? else {
        return Err("a cancelled run gave a transcript".into());
    };
    assert_eq!(failure.failure.reason, AsrFailureReason::Cancelled);
    assert_eq!(stopped.asked()?, [Asked::First(0)]);
    Ok(())
}

/// A chunk stored under another recognition key is not taken. With terms the
/// key has a new label ([`crate::recognition_key`]), so no run takes a chunk
/// that the prompt alone had answered.
#[tokio::test]
async fn a_chunk_stored_under_another_key_is_recognised_again() -> TestResult {
    let chunks = [Script::new(BASE, PROMPTED)];
    let checkpoints = Checkpoints::default();
    let never = Stop(AtomicBool::new(false));
    let before = Recogniser::new(&chunks, terms()?);
    run_with(&before, &checkpoints, OTHER_DIGEST, &never).await??;

    let after = Recogniser::new(&chunks, terms()?);
    let (_, used) = run(&after, &checkpoints).await??;
    assert_eq!(used.reused, 0);
    assert_eq!(
        after.asked()?,
        [Asked::First(0), Asked::Prompted(0, Some("en"))]
    );
    Ok(())
}

/// Five chunks in English around one heard as Turkish by an unsure recognizer,
/// which the run decodes again in its own language (#539).
fn heard_as_another(told_and_prompted: Heard) -> [Script; 6] {
    let mut chunks = [Script::new(BASE, PROMPTED); 6];
    chunks[2] = Script {
        told: BASE,
        told_and_prompted,
        ..Script::new(Heard::Says("tr", TURKISH, TURKISH), Heard::NoSetting)
    };
    chunks
}

/// A chunk decoded again in the run's language follows the same rule: first
/// without the prompt, then with it, in that language.
#[tokio::test]
async fn a_chunk_decoded_again_in_the_runs_language_follows_the_same_rule() -> TestResult {
    let cases = [
        (PROMPTED, SPELT),
        (Heard::Loses("en", SPELT), MISSPELT),
        (Heard::Fails(SpeechRecognitionError::Io), MISSPELT),
    ];
    for (told_and_prompted, expected) in cases {
        let recogniser = Recogniser::new(&heard_as_another(told_and_prompted), terms()?);
        let checkpoints = Checkpoints::default();
        let (kept, _) = run(&recogniser, &checkpoints).await??;
        let about_it: Vec<Asked> = recogniser
            .asked()?
            .into_iter()
            .filter(|asked| {
                matches!(
                    asked,
                    Asked::First(2) | Asked::Reading(2) | Asked::Told(2, _) | Asked::Prompted(2, _)
                )
            })
            .collect();
        assert_eq!(
            about_it,
            [
                Asked::First(2),
                Asked::Prompted(2, Some("tr")),
                Asked::Reading(2),
                Asked::Told(2, "en"),
                Asked::Prompted(2, Some("en")),
            ],
            "{told_and_prompted:?}"
        );
        assert_eq!(
            texts(&kept)[4..6],
            [OPENING, expected],
            "{told_and_prompted:?}"
        );

        let resumed = Recogniser::new(&heard_as_another(told_and_prompted), terms()?);
        let (again, _) = run(&resumed, &checkpoints).await??;
        assert_eq!(resumed.asked()?, [], "{told_and_prompted:?}");
        assert_eq!(again, kept, "{told_and_prompted:?}");
    }
    Ok(())
}
