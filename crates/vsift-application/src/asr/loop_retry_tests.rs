//! Decoding profiles `r0-v2` (#678) and `r0-v3` (story Q25): a chunk whose
//! first answer the reading rule flags as a loop is decoded once more, and once
//! more again, with the recognizer's guard on, when its loop still stands; the
//! run keeps what the domain's rules say ([`vsift_domain::ChunkLoops`]).
//!
//! The source is 20 s: one chunk. The recognizer is scripted per decoding, and
//! counts how often it is asked for each.

use std::{
    collections::BTreeMap,
    future::Future,
    num::NonZeroU16,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use vsift_domain::{
    AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider, AsrProviderBuild,
    CheckpointOutcome, ChunkCheckpoint, ChunkPlan, ChunkTime, CueText, LanguageTag, MediaTime,
    PlannedChunk, ProviderChunkOutput, ProviderSegment, ProviderToken, ProviderTokenKind,
    RecognitionKey, Sha256Hex, SourceSegment, SourceSegmentId, TimeRange,
};

use super::{
    AsrCancellation, AsrFailureReason, AsrStage, AsrTranscription, CheckpointScope,
    RecognizerIdentity, SpeechAudioError, SpeechAudioSource, SpeechPcm, SpeechRecognitionError,
    SpeechRecognizer, TranscribeRangeRequest, transcribe_range, transcribe_range_checkpointed,
};
use crate::job::{CheckpointRead, CheckpointStoreError, ChunkCheckpoints};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const SECOND: u64 = 1_000_000;
const SOURCE_SECONDS: u64 = 20;
const LOOPED: &str = "we are going to win this";
const AFTER_THE_LOOP: &str = "so please sit down";
const OVER_THE_LOOP: &str = "we are going to win this state in november";

/// What one decoding of the chunk answers, chunk-relative.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Shape {
    /// Two sentences: nothing flagged.
    Speech,
    /// A sentence, then [`LOOPED`] four times a second apart over 10 to 14 s.
    Loop,
    /// The sentence, then [`OVER_THE_LOOP`] once over 10 to 14 s.
    TextOverTheLoop,
    /// The sentence alone: the loop is gone, and nothing replaces it.
    NothingOverTheLoop,
    /// No segment at all.
    Nothing,
    /// One new sentence over 16 to 18 s: nothing at the opening or the loop.
    OnlyAfterTheLoop,
    /// One segment that starts after the audio ends: the rules refuse the
    /// answer as a whole.
    Unplaceable,
}

/// What a further decoding does, the second or the guarded one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Second {
    /// The recognizer has no such setting (a host's, by default).
    NoSetting,
    Answers(Shape),
    Fails(SpeechRecognitionError),
}

struct Recogniser {
    first: Shape,
    second: Second,
    guarded: Second,
    firsts: AtomicUsize,
    seconds: AtomicUsize,
    guardeds: AtomicUsize,
}

impl Recogniser {
    const fn new(first: Shape, second: Second) -> Self {
        Self::with_guard(first, second, Second::NoSetting)
    }

    const fn with_guard(first: Shape, second: Second, guarded: Second) -> Self {
        Self {
            first,
            second,
            guarded,
            firsts: AtomicUsize::new(0),
            seconds: AtomicUsize::new(0),
            guardeds: AtomicUsize::new(0),
        }
    }

    fn asked(&self) -> (usize, usize) {
        (
            self.firsts.load(Ordering::SeqCst),
            self.seconds.load(Ordering::SeqCst),
        )
    }

    fn asked_guarded(&self) -> usize {
        self.guardeds.load(Ordering::SeqCst)
    }
}

impl Second {
    fn answer(self) -> Result<Option<ProviderChunkOutput>, SpeechRecognitionError> {
        match self {
            Self::NoSetting => Ok(None),
            Self::Answers(shape) => answer(shape).map(Some),
            Self::Fails(error) => Err(error),
        }
    }
}

impl SpeechRecognizer for Recogniser {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(identity().map_err(|_| SpeechRecognitionError::Io))
    }

    fn recognize(
        &self,
        _chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        self.firsts.fetch_add(1, Ordering::SeqCst);
        std::future::ready(answer(self.first))
    }

    fn recognize_again(
        &self,
        _chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        self.seconds.fetch_add(1, Ordering::SeqCst);
        std::future::ready(self.second.answer())
    }

    fn recognize_guarded(
        &self,
        _chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        self.guardeds.fetch_add(1, Ordering::SeqCst);
        std::future::ready(self.guarded.answer())
    }
}

fn segment(
    start_ms: u64,
    end_ms: u64,
    words: &str,
) -> Result<ProviderSegment, SpeechRecognitionError> {
    Ok(ProviderSegment {
        start: ChunkTime::from_millis(start_ms).ok_or(SpeechRecognitionError::Io)?,
        end: ChunkTime::from_millis(end_ms).ok_or(SpeechRecognitionError::Io)?,
        text: Some(
            CueText::new(words.to_owned(), words.to_owned())
                .map_err(|_| SpeechRecognitionError::Io)?,
        ),
        tokens: vec![ProviderToken {
            kind: ProviderTokenKind::Text,
            probability: 0.8,
        }],
    })
}

fn answer(shape: Shape) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let opening = (0, 4_000, "thank you all for coming out tonight");
    let segments: Vec<(u64, u64, &str)> = match shape {
        Shape::Speech => vec![opening, (10_000, 14_000, "and that is why we are here")],
        Shape::Loop => vec![
            opening,
            (10_000, 11_000, LOOPED),
            (11_000, 12_000, LOOPED),
            (12_000, 13_000, LOOPED),
            (13_000, 14_000, LOOPED),
        ],
        Shape::TextOverTheLoop => vec![opening, (10_000, 14_000, OVER_THE_LOOP)],
        Shape::NothingOverTheLoop => vec![opening],
        Shape::Nothing => vec![],
        Shape::OnlyAfterTheLoop => vec![(16_000, 18_000, AFTER_THE_LOOP)],
        Shape::Unplaceable => vec![(25_000, 26_000, "after the end")],
    };
    Ok(ProviderChunkOutput {
        language: LanguageTag::parse("en").ok(),
        segments: segments
            .into_iter()
            .map(|(start, end, words)| segment(start, end, words))
            .collect::<Result<_, _>>()?,
    })
}

fn identity() -> Built<RecognizerIdentity> {
    Ok(RecognizerIdentity {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(DIGEST)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(DIGEST)?),
        decoding: AsrDecodingProfile::CURRENT,
        threads: NonZeroU16::new(4).ok_or("zero")?,
    })
}

fn source() -> Built<SourceSegment> {
    Ok(SourceSegment::whole_file(
        SourceSegmentId::parse("sgm_0123456789abcdef")?,
        MediaTime::from_micros(SOURCE_SECONDS * SECOND),
    )?)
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

struct Never;

impl AsrCancellation for Never {
    fn is_cancelled(&self) -> bool {
        false
    }
}

async fn run(recogniser: &Recogniser) -> Built<Result<AsrTranscription, super::AsrFailure>> {
    let source = source()?;
    let expected = identity()?;
    Ok(transcribe_range(
        TranscribeRangeRequest {
            source_segment: &source,
            range: source.range(),
            plan: ChunkPlan::R0,
            audio_stream: 1,
            expected: &expected,
        },
        &Audio,
        recogniser,
        &Never,
    )
    .await)
}

fn stretch(from_seconds: u64, to_seconds: u64) -> Built<TimeRange> {
    Ok(TimeRange::new(
        MediaTime::from_micros(from_seconds * SECOND),
        MediaTime::from_micros(to_seconds * SECOND),
    )?)
}

fn texts(transcription: &AsrTranscription) -> Vec<String> {
    transcription
        .segments
        .iter()
        .map(|segment| segment.segment.text().text().to_owned())
        .collect()
}

/// The words a run keeps when the first answer stands.
async fn first_answer_alone(first: Shape) -> Built<Vec<String>> {
    Ok(texts(
        &run(&Recogniser::new(first, Second::NoSetting)).await??,
    ))
}

#[tokio::test]
async fn a_chunk_that_is_not_flagged_is_decoded_once() -> TestResult {
    let recogniser = Recogniser::new(Shape::Speech, Second::Answers(Shape::TextOverTheLoop));
    let kept = run(&recogniser).await??;
    assert_eq!(recogniser.asked(), (1, 0));
    assert_eq!(recogniser.asked_guarded(), 0);
    assert_eq!(texts(&kept), first_answer_alone(Shape::Speech).await?);
    Ok(())
}

/// New unflagged words over the loop are not kept (the planner's ruling of
/// 2026-12-06): they can be wrong-language nonsense that reads as complete,
/// so the first answer stands and its loop is still flagged when read.
#[tokio::test]
async fn new_text_over_the_loop_leaves_the_first_answer_standing() -> TestResult {
    let recogniser = Recogniser::new(Shape::Loop, Second::Answers(Shape::TextOverTheLoop));
    let kept = run(&recogniser).await??;
    assert_eq!(recogniser.asked(), (1, 1));
    assert_eq!(texts(&kept), first_answer_alone(Shape::Loop).await?);
    assert!(!texts(&kept).iter().any(|text| text == OVER_THE_LOOP));
    assert_eq!(kept.unplaced, []);
    Ok(())
}

#[tokio::test]
async fn a_second_answer_that_only_drops_the_loop_is_kept_with_the_loop_as_a_gap() -> TestResult {
    let recogniser = Recogniser::new(Shape::Loop, Second::Answers(Shape::NothingOverTheLoop));
    let kept = run(&recogniser).await??;
    assert_eq!(recogniser.asked(), (1, 1));
    assert_eq!(texts(&kept), ["thank you all for coming out tonight"]);
    // The loop's stretch, and only it, is recorded as words no segment holds.
    assert_eq!(kept.unplaced, [stretch(10, 14)?]);
    // The loop is settled, so no second opinion on it is asked for.
    assert_eq!(recogniser.asked_guarded(), 0);
    Ok(())
}

/// Words the first answer wrote beside its loop, which the kept second answer
/// does not have, are lost as much as the loop's: the stretch is a gap too,
/// whether the second answer is empty or has words only after the loop. Under
/// `r0-v2` only 10 to 14 s was listed, and 0 to 4 s counted as transcribed with
/// nothing there.
#[tokio::test]
async fn words_a_kept_second_answer_lost_beside_the_loop_are_a_gap_too() -> TestResult {
    let cases: [(Shape, &[&str]); 2] = [
        (Shape::Nothing, &[]),
        (Shape::OnlyAfterTheLoop, &[AFTER_THE_LOOP]),
    ];
    for (second, words) in cases {
        let recogniser = Recogniser::new(Shape::Loop, Second::Answers(second));
        let kept = run(&recogniser).await??;
        assert_eq!(texts(&kept), words, "{second:?}");
        assert_eq!(
            kept.unplaced,
            [stretch(0, 4)?, stretch(10, 14)?],
            "{second:?}"
        );
    }
    Ok(())
}

/// The loop still stands after the second decoding, whatever that one did, and
/// the guarded decoding writes nothing over it: the loop's segments go, the
/// first answer's other words stay, and the loop's stretch is a gap.
#[tokio::test]
async fn a_loop_the_guarded_decoding_does_not_hear_is_dropped_and_the_rest_stays() -> TestResult {
    for second in [
        Second::Answers(Shape::Loop),
        Second::Answers(Shape::TextOverTheLoop),
        Second::Answers(Shape::Unplaceable),
        Second::Fails(SpeechRecognitionError::Deadline),
        Second::NoSetting,
    ] {
        for guarded in [Shape::Nothing, Shape::NothingOverTheLoop] {
            let recogniser = Recogniser::with_guard(Shape::Loop, second, Second::Answers(guarded));
            let kept = run(&recogniser).await??;
            assert_eq!(recogniser.asked(), (1, 1), "{second:?}");
            assert_eq!(recogniser.asked_guarded(), 1, "{second:?}");
            // The opening is the first answer's, also when the guarded
            // decoding wrote nothing at all.
            assert_eq!(texts(&kept), ["thank you all for coming out tonight"]);
            assert_eq!(kept.unplaced, [stretch(10, 14)?]);
        }
    }
    Ok(())
}

/// Anything but silence over the loop leaves the first answer standing,
/// flagged, and nothing the guarded decoding wrote is ever kept.
#[tokio::test]
async fn a_loop_the_guarded_decoding_hears_or_cannot_judge_stays() -> TestResult {
    for guarded in [
        Second::Answers(Shape::Loop),
        Second::Answers(Shape::TextOverTheLoop),
        Second::Answers(Shape::Unplaceable),
        Second::Fails(SpeechRecognitionError::Deadline),
        Second::Fails(SpeechRecognitionError::ProviderFailed),
        Second::NoSetting,
    ] {
        let recogniser = Recogniser::with_guard(Shape::Loop, Second::Answers(Shape::Loop), guarded);
        let kept = run(&recogniser).await??;
        assert_eq!(recogniser.asked_guarded(), 1, "{guarded:?}");
        assert_eq!(
            texts(&kept),
            first_answer_alone(Shape::Loop).await?,
            "{guarded:?}"
        );
        assert_eq!(kept.unplaced, [], "{guarded:?}");
    }
    Ok(())
}

#[tokio::test]
async fn a_cancellation_during_the_guarded_decoding_ends_the_run() -> TestResult {
    let recogniser = Recogniser::with_guard(
        Shape::Loop,
        Second::Answers(Shape::Loop),
        Second::Fails(SpeechRecognitionError::Cancelled),
    );
    let Err(failure) = run(&recogniser).await? else {
        return Err("a cancelled guarded decoding must end the run".into());
    };
    assert_eq!(failure.stage, AsrStage::Recognition);
    assert_eq!(failure.reason, AsrFailureReason::Cancelled);
    Ok(())
}

#[tokio::test]
async fn the_same_loop_again_leaves_the_first_answer_standing() -> TestResult {
    let recogniser = Recogniser::new(Shape::Loop, Second::Answers(Shape::Loop));
    let kept = run(&recogniser).await??;
    assert_eq!(recogniser.asked(), (1, 1));
    assert_eq!(texts(&kept), first_answer_alone(Shape::Loop).await?);
    assert_eq!(kept.unplaced, []);
    Ok(())
}

#[tokio::test]
async fn a_second_answer_the_rules_refuse_leaves_the_first_standing() -> TestResult {
    let recogniser = Recogniser::new(Shape::Loop, Second::Answers(Shape::Unplaceable));
    let kept = run(&recogniser).await??;
    assert_eq!(recogniser.asked(), (1, 1));
    assert_eq!(texts(&kept), first_answer_alone(Shape::Loop).await?);
    assert_eq!(
        kept.warnings,
        run(&Recogniser::new(Shape::Loop, Second::NoSetting))
            .await??
            .warnings
    );
    Ok(())
}

#[tokio::test]
async fn a_failed_second_decoding_leaves_the_first_answer_standing() -> TestResult {
    for error in [
        SpeechRecognitionError::Deadline,
        SpeechRecognitionError::ProviderFailed,
        SpeechRecognitionError::AbnormalTermination,
        SpeechRecognitionError::UnparseableOutput,
    ] {
        let recogniser = Recogniser::new(Shape::Loop, Second::Fails(error));
        let kept = run(&recogniser).await??;
        assert_eq!(recogniser.asked(), (1, 1), "{error}");
        assert_eq!(
            texts(&kept),
            first_answer_alone(Shape::Loop).await?,
            "{error}"
        );
    }
    Ok(())
}

#[tokio::test]
async fn a_recogniser_without_a_second_setting_keeps_its_first_answer() -> TestResult {
    let recogniser = Recogniser::new(Shape::Loop, Second::NoSetting);
    let kept = run(&recogniser).await??;
    assert_eq!(recogniser.asked(), (1, 1));
    assert!(texts(&kept).iter().any(|text| text == LOOPED));
    Ok(())
}

#[tokio::test]
async fn a_cancellation_during_the_second_decoding_ends_the_run() -> TestResult {
    let recogniser = Recogniser::new(
        Shape::Loop,
        Second::Fails(SpeechRecognitionError::Cancelled),
    );
    let Err(failure) = run(&recogniser).await? else {
        return Err("a cancelled second decoding must end the run".into());
    };
    assert_eq!(failure.stage, AsrStage::Recognition);
    assert_eq!(failure.reason, AsrFailureReason::Cancelled);
    Ok(())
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
            .map_or(CheckpointRead::Absent, CheckpointRead::Found)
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

/// The kept answer is what the checkpoint stores, so a resume reuses it and
/// asks the recognizer nothing: no third decoding, and no second one again.
#[tokio::test]
async fn the_checkpoint_stores_the_kept_answer_and_a_resume_decodes_nothing() -> TestResult {
    let source = source()?;
    let expected = identity()?;
    let request = TranscribeRangeRequest {
        source_segment: &source,
        range: source.range(),
        plan: ChunkPlan::R0,
        audio_stream: 1,
        expected: &expected,
    };
    let checkpoints = Checkpoints::default();
    let key = RecognitionKey::new(Sha256Hex::parse(DIGEST)?);
    let scope = CheckpointScope {
        checkpoints: &checkpoints,
        key: &key,
        progress: &crate::NoProgress,
        observer: &crate::NoObserver,
        stopwatch: &crate::StoppedStopwatch,
        seed: None,
        gate: None,
    };
    let recogniser = Recogniser::new(Shape::Loop, Second::Answers(Shape::TextOverTheLoop));
    let (first_run, _) =
        transcribe_range_checkpointed(request, scope, &Audio, &recogniser, &Never).await?;
    assert_eq!(recogniser.asked(), (1, 1));
    let stored = checkpoints.load(0);
    let CheckpointRead::Found(stored) = stored else {
        return Err("the chunk's checkpoint was not stored".into());
    };
    let CheckpointOutcome::Recognised {
        output,
        dropped_loop,
        ..
    } = stored.outcome()
    else {
        return Err("the stored outcome is not a recognised answer".into());
    };
    assert_eq!(*output, answer(Shape::Loop)?);
    assert_eq!(*dropped_loop, []);

    let resumed = Recogniser::new(Shape::Loop, Second::Answers(Shape::TextOverTheLoop));
    let (second_run, used) =
        transcribe_range_checkpointed(request, scope, &Audio, &resumed, &Never).await?;
    assert_eq!(used.reused, 1);
    assert_eq!(resumed.asked(), (0, 0));
    assert_eq!(second_run, first_run);
    Ok(())
}

/// One way a loop is dropped: what the further decodings answer, the answer the
/// checkpoint then holds, the words the run keeps and the gap it records.
struct ResumeCase<'a> {
    second: Second,
    guarded: Second,
    stored: Shape,
    words: &'a [&'a str],
    gap: &'a [TimeRange],
}

/// A resumed run is the unbroken one: the checkpoint holds the kept answer's
/// raw output and its gap, and reading it back drops the same segments and
/// records the same gap without asking the recognizer anything.
#[tokio::test]
async fn a_resume_drops_the_same_loop_and_keeps_the_same_gap() -> TestResult {
    let opening = "thank you all for coming out tonight";
    let beside_and_loop = [stretch(0, 4)?, stretch(10, 14)?];
    let the_loop = [stretch(10, 14)?];
    let cases = [
        // The second answer is kept, with the loop as the gap.
        ResumeCase {
            second: Second::Answers(Shape::NothingOverTheLoop),
            guarded: Second::NoSetting,
            stored: Shape::NothingOverTheLoop,
            words: &[opening],
            gap: &the_loop,
        },
        // The second answer is kept and lost the opening as well.
        ResumeCase {
            second: Second::Answers(Shape::Nothing),
            guarded: Second::NoSetting,
            stored: Shape::Nothing,
            words: &[],
            gap: &beside_and_loop,
        },
        // The first answer is kept: it is stored with its loop still in it.
        ResumeCase {
            second: Second::Answers(Shape::Loop),
            guarded: Second::Answers(Shape::Nothing),
            stored: Shape::Loop,
            words: &[opening],
            gap: &the_loop,
        },
    ];
    for ResumeCase {
        second,
        guarded,
        stored: stored_shape,
        words,
        gap,
    } in cases
    {
        let source = source()?;
        let expected = identity()?;
        let request = TranscribeRangeRequest {
            source_segment: &source,
            range: source.range(),
            plan: ChunkPlan::R0,
            audio_stream: 1,
            expected: &expected,
        };
        let checkpoints = Checkpoints::default();
        let key = RecognitionKey::new(Sha256Hex::parse(DIGEST)?);
        let scope = CheckpointScope {
            checkpoints: &checkpoints,
            key: &key,
            progress: &crate::NoProgress,
            observer: &crate::NoObserver,
            stopwatch: &crate::StoppedStopwatch,
            seed: None,
            gate: None,
        };
        let recogniser = Recogniser::with_guard(Shape::Loop, second, guarded);
        let (first_run, _) =
            transcribe_range_checkpointed(request, scope, &Audio, &recogniser, &Never).await?;
        assert_eq!(texts(&first_run), words, "{stored_shape:?}");
        assert_eq!(first_run.unplaced, gap, "{stored_shape:?}");
        let CheckpointRead::Found(stored) = checkpoints.load(0) else {
            return Err("the chunk's checkpoint was not stored".into());
        };
        let CheckpointOutcome::Recognised {
            output,
            dropped_loop,
            ..
        } = stored.outcome()
        else {
            return Err("the stored outcome is not a recognised answer".into());
        };
        assert_eq!(*output, answer(stored_shape)?);
        assert_eq!(*dropped_loop, gap);

        let resumed = Recogniser::with_guard(Shape::Loop, second, guarded);
        let (second_run, used) =
            transcribe_range_checkpointed(request, scope, &Audio, &resumed, &Never).await?;
        assert_eq!(used.reused, 1);
        assert_eq!(resumed.asked(), (0, 0));
        assert_eq!(resumed.asked_guarded(), 0);
        assert_eq!(second_run, first_run, "{stored_shape:?}");
    }
    Ok(())
}
