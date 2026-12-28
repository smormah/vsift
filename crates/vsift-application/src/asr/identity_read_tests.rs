//! The identity read after an answer runs beside the next chunk (story Q21)
//! and still comes before that answer is kept (#361).
//!
//! The source is 70 s: three chunks of plan R0. The recognizer's identity read
//! yields once before it answers, as a read that hashes a model file does, and
//! the recognizer notes, whenever it is asked about a chunk, how many reads
//! were still open, which checkpoints were stored and how many chunks the
//! run's observer had been told of.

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
    AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider, AsrProviderBuild, ChunkCheckpoint,
    ChunkPlan, ChunkTime, CueText, LanguageTag, MediaTime, PlannedChunk, ProviderChunkOutput,
    ProviderSegment, ProviderToken, ProviderTokenKind, RecognitionKey, Sha256Hex, SourceSegment,
    SourceSegmentId,
};

use super::{
    AsrCancellation, AsrFailure, AsrFailureReason, AsrRunFailure, AsrStage, AsrTranscription,
    CheckpointScope, CheckpointUse, RecognizerIdentity, RunObserver, RunSoFar, SpeechAudioError,
    SpeechAudioSource, SpeechPcm, SpeechRecognitionError, SpeechRecognizer, TranscribeRangeRequest,
    transcribe_range_checkpointed,
};
use crate::job::{CheckpointRead, CheckpointStoreError, ChunkCheckpoints};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OTHER_DIGEST: &str = "fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210";
const SECOND: u64 = 1_000_000;

fn identity(model: &str) -> Built<RecognizerIdentity> {
    Ok(RecognizerIdentity {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(DIGEST)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(model)?),
        decoding: AsrDecodingProfile::CURRENT,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        prompt_terms: None,
        given_language: None,
    })
}

/// Checkpoints in memory, by chunk index.
#[derive(Default)]
struct Checkpoints(Mutex<BTreeMap<u32, ChunkCheckpoint>>);

impl Checkpoints {
    fn stored(&self) -> Vec<u32> {
        self.0
            .lock()
            .map(|stored| stored.keys().copied().collect())
            .unwrap_or_default()
    }
}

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

/// How many chunks the run's observer has been told of.
#[derive(Default)]
struct Observed(AtomicUsize);

impl RunObserver for Observed {
    fn publishes_as_it_goes(&self) -> bool {
        true
    }

    fn chunk_finished(&self, run: &RunSoFar<'_>) {
        self.0.store(run.finished(), Ordering::SeqCst);
    }
}

/// What the run had done when the recognizer was asked about a chunk.
#[derive(Debug, Eq, PartialEq)]
struct Asked {
    chunk: u32,
    reads_open: usize,
    stored: Vec<u32>,
    observed: usize,
}

struct Recogniser<'a> {
    /// What its identity reads give, in turn; the last repeats.
    identities: Mutex<Vec<RecognizerIdentity>>,
    reads_open: AtomicUsize,
    asked: Mutex<Vec<Asked>>,
    /// The chunk it fails, if any.
    fails: Option<u32>,
    checkpoints: &'a Checkpoints,
    observed: &'a Observed,
}

impl<'a> Recogniser<'a> {
    fn new(
        identities: Vec<RecognizerIdentity>,
        checkpoints: &'a Checkpoints,
        observed: &'a Observed,
    ) -> Self {
        Self {
            identities: Mutex::new(identities),
            reads_open: AtomicUsize::new(0),
            asked: Mutex::new(Vec::new()),
            fails: None,
            checkpoints,
            observed,
        }
    }

    fn next_identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        let mut identities = self
            .identities
            .lock()
            .map_err(|_| SpeechRecognitionError::Io)?;
        if identities.len() > 1 {
            Ok(identities.remove(0))
        } else {
            identities
                .first()
                .cloned()
                .ok_or(SpeechRecognitionError::Io)
        }
    }

    fn asked(&self) -> Built<Vec<Asked>> {
        Ok(self
            .asked
            .lock()
            .map_err(|_| "the recognizer's record is poisoned")?
            .drain(..)
            .collect())
    }
}

impl SpeechRecognizer for Recogniser<'_> {
    async fn identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        self.reads_open.fetch_add(1, Ordering::SeqCst);
        tokio::task::yield_now().await;
        let read = self.next_identity();
        self.reads_open.fetch_sub(1, Ordering::SeqCst);
        read
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        if let Ok(mut asked) = self.asked.lock() {
            asked.push(Asked {
                chunk: chunk.index(),
                reads_open: self.reads_open.load(Ordering::SeqCst),
                stored: self.checkpoints.stored(),
                observed: self.observed.0.load(Ordering::SeqCst),
            });
        }
        std::future::ready(if self.fails == Some(chunk.index()) {
            Err(SpeechRecognitionError::ProviderFailed)
        } else {
            answer(chunk)
        })
    }
}

/// One segment, two seconds long, inside the chunk's own part of the window.
fn answer(chunk: &PlannedChunk) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let words = format!("words of chunk {}", chunk.index());
    let start = if chunk.index() == 0 { 10_000 } else { 6_000 };
    Ok(ProviderChunkOutput {
        language: LanguageTag::parse("en").ok(),
        segments: vec![ProviderSegment {
            start: ChunkTime::from_millis(start).ok_or(SpeechRecognitionError::Io)?,
            end: ChunkTime::from_millis(start + 2_000).ok_or(SpeechRecognitionError::Io)?,
            text: Some(CueText::new(words.clone(), words).map_err(|_| SpeechRecognitionError::Io)?),
            tokens: vec![ProviderToken {
                kind: ProviderTokenKind::Text,
                probability: 0.8,
            }],
        }],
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

struct Never;

impl AsrCancellation for Never {
    fn is_cancelled(&self) -> bool {
        false
    }
}

async fn run(
    recogniser: &Recogniser<'_>,
) -> Built<Result<(AsrTranscription, CheckpointUse), AsrRunFailure>> {
    let source = SourceSegment::whole_file(
        SourceSegmentId::parse("sgm_0123456789abcdef")?,
        MediaTime::from_micros(70 * SECOND),
    )?;
    let expected = identity(DIGEST)?;
    let key = RecognitionKey::new(Sha256Hex::parse(DIGEST)?);
    let request = TranscribeRangeRequest {
        source_segment: &source,
        range: source.range(),
        plan: ChunkPlan::R0,
        audio_stream: 1,
        expected: &expected,
    };
    let scope = CheckpointScope {
        checkpoints: recogniser.checkpoints,
        key: &key,
        progress: &crate::NoProgress,
        observer: recogniser.observed,
        stopwatch: &crate::StoppedStopwatch,
        seed: None,
        gate: None,
    };
    Ok(transcribe_range_checkpointed(request, scope, &Audio, recogniser, &Never).await)
}

/// The read after each answer is still open when the next chunk is asked, and
/// the answer it follows is neither checkpointed nor told to the observer
/// until that read has finished.
#[tokio::test]
async fn the_next_chunk_is_recognised_while_the_last_answer_waits_for_its_identity_read()
-> TestResult {
    let checkpoints = Checkpoints::default();
    let observed = Observed::default();
    let recogniser = Recogniser::new(vec![identity(DIGEST)?], &checkpoints, &observed);
    let (transcription, _) = run(&recogniser).await??;
    assert_eq!(
        recogniser.asked()?,
        [
            Asked {
                chunk: 0,
                reads_open: 0,
                stored: vec![],
                observed: 0,
            },
            Asked {
                chunk: 1,
                reads_open: 1,
                stored: vec![],
                observed: 0,
            },
            Asked {
                chunk: 2,
                reads_open: 1,
                stored: vec![0],
                observed: 1,
            },
        ]
    );
    assert_eq!(checkpoints.stored(), [0, 1, 2]);
    assert_eq!(observed.0.load(Ordering::SeqCst), 3);
    assert_eq!(transcription.segments.len(), 3);
    Ok(())
}

/// A model swapped after the first answer is found by the read that runs
/// beside the second chunk: the run fails, and neither answer is kept.
#[tokio::test]
async fn a_swap_found_beside_the_next_chunk_keeps_no_answer() -> TestResult {
    let checkpoints = Checkpoints::default();
    let observed = Observed::default();
    let recogniser = Recogniser::new(
        vec![identity(DIGEST)?, identity(OTHER_DIGEST)?],
        &checkpoints,
        &observed,
    );
    let Err(failure) = run(&recogniser).await? else {
        return Err("a swapped model must fail the run".into());
    };
    assert_eq!(
        failure.failure,
        AsrFailure {
            stage: AsrStage::RecognizerIdentity,
            reason: AsrFailureReason::ModelChanged,
        }
    );
    let chunks: Vec<u32> = recogniser
        .asked()?
        .into_iter()
        .map(|asked| asked.chunk)
        .collect();
    assert_eq!(chunks, [0, 1]);
    assert_eq!(checkpoints.stored(), Vec::<u32>::new());
    assert_eq!(observed.0.load(Ordering::SeqCst), 0);
    Ok(())
}

/// A chunk that fails while the read after the chunk before it is open still
/// leaves that earlier answer checkpointed, so a resume does not ask for it
/// again.
#[tokio::test]
async fn an_answer_is_kept_before_the_failure_of_the_chunk_beside_its_read() -> TestResult {
    let checkpoints = Checkpoints::default();
    let observed = Observed::default();
    let mut recogniser = Recogniser::new(vec![identity(DIGEST)?], &checkpoints, &observed);
    recogniser.fails = Some(1);
    let Err(failure) = run(&recogniser).await? else {
        return Err("a failing recognizer must fail the run".into());
    };
    assert_eq!(
        failure,
        AsrRunFailure {
            failure: AsrFailure {
                stage: AsrStage::Recognition,
                reason: AsrFailureReason::ProviderFailed,
            },
            chunk: Some(1),
        }
    );
    assert_eq!(checkpoints.stored(), [0]);
    assert_eq!(observed.0.load(Ordering::SeqCst), 1);
    Ok(())
}
