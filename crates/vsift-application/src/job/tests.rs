//! Jobs over an in-memory store (P10 PR 2): keys, checkpointed recognition,
//! resume, exactly-once commit, the retry table and cancellation (X-01,
//! X-02, X-03, X-06 serialisation, X-09).

use std::{
    collections::{BTreeMap, BTreeSet, VecDeque},
    future::Future,
    num::NonZeroU16,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
    },
    time::Duration,
};

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use vsift_domain::{
    AdmissionBudget, AdmissionWait, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider,
    AsrProviderBuild, ChunkCheckpoint, ChunkPlan, ChunkTime, CueText, FailureCode, Jitter, JobId,
    JobState, LanguageTag, MediaTime, OperationId, PlannedChunk, ProgressStage, ProgressUpdate,
    PromptTerms, ProviderChunkOutput, ProviderSegment, ProviderToken, ProviderTokenKind, SessionId,
    Sha256Hex, SourceId, SourceSegment, SourceSegmentId, StorageGeneration, TimeRange,
    TranscriptRevision, TranscriptRevisionId,
};

use super::{
    CancelOutcome, CancelRequest, CheckpointRead, CheckpointStoreError, ChunkCheckpoints,
    CommitGuard, CommitLedger, DemandOutcome, JobChange, JobLiveness, JobOwner, JobRecord,
    JobRequest, JobRunError, JobSpec, JobStore, JobStoreError, JobView, RecognitionScope,
    RetranscriptionOutcome, RetranscriptionPorts, RetranscriptionRun, RetryTimer, RevisionStore,
    SessionHead, cancel_job, commit_operation_id, job_id, job_status, recognition_key,
    retranscribe_operation_key, retranscribe_request_digest, run_retranscription,
};
use crate::{
    AsrCancellation, AsrFailureReason, AsrStage, CheckpointScope, NoProgress, ProgressSink,
    RecognizerIdentity, SessionStorageError, SpeechAudioError, SpeechAudioSource, SpeechPcm,
    SpeechRecognitionError, SpeechRecognizer, TranscribeRangeRequest, transcribe_range,
    transcribe_range_checkpointed,
};

mod prepare;

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const SESSION: &str = "ses_0123456789abcdef";
const SECOND: u64 = 1_000_000;
const NOW: u64 = 1_790_000_000;

fn session() -> Built<SessionId> {
    Ok(SessionId::parse(SESSION)?)
}

fn source_id() -> Built<SourceId> {
    Ok(SourceId::from_sha256(DIGEST)?)
}

fn identity() -> Built<RecognizerIdentity> {
    Ok(RecognizerIdentity {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(DIGEST)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(DIGEST)?),
        decoding: AsrDecodingProfile::R0V1,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        prompt_terms: None,
        given_language: None,
    })
}

fn segment() -> Built<SourceSegment> {
    Ok(SourceSegment::whole_file(
        SourceSegmentId::parse("sgm_0123456789abcdef")?,
        MediaTime::from_micros(120 * SECOND),
    )?)
}

fn range(start: u64, end: u64) -> Built<TimeRange> {
    Ok(TimeRange::new(
        MediaTime::from_micros(start),
        MediaTime::from_micros(end),
    )?)
}

fn operation(text: &str) -> Built<OperationId> {
    Ok(OperationId::parse(text)?)
}

// ---------------------------------------------------------------- keys

#[test]
fn keys_are_deterministic_and_separate_what_they_should() -> TestResult {
    let session = session()?;
    let other_session = SessionId::parse("ses_fedcba9876543210")?;
    let whole =
        retranscribe_request_digest(&session, None, None, vsift_domain::LanguageChoice::Unsaid)?;
    assert_eq!(
        whole,
        retranscribe_request_digest(&session, None, None, vsift_domain::LanguageChoice::Unsaid)?
    );
    assert_ne!(
        whole,
        retranscribe_request_digest(
            &session,
            Some(range(0, SECOND)?),
            None,
            vsift_domain::LanguageChoice::Unsaid
        )?
    );
    assert_ne!(
        whole,
        retranscribe_request_digest(
            &other_session,
            None,
            None,
            vsift_domain::LanguageChoice::Unsaid
        )?
    );
    assert_ne!(
        retranscribe_request_digest(
            &session,
            Some(range(0, SECOND)?),
            None,
            vsift_domain::LanguageChoice::Unsaid
        )?,
        retranscribe_request_digest(
            &session,
            Some(range(0, 2 * SECOND)?),
            None,
            vsift_domain::LanguageChoice::Unsaid
        )?
    );

    let source = source_id()?;
    let recognizer = identity()?;
    let scope = RecognitionScope {
        session_id: &session,
        source_id: &source,
        audio_stream: 1,
        replaced_range: range(0, 70 * SECOND)?,
        plan: ChunkPlan::R0,
        recognizer: &recognizer,
        verification: None,
    };
    let key = recognition_key(&scope)?;
    assert_eq!(key, recognition_key(&scope)?);
    for changed in [
        RecognitionScope {
            audio_stream: 2,
            ..scope
        },
        RecognitionScope {
            replaced_range: range(0, 60 * SECOND)?,
            ..scope
        },
        RecognitionScope {
            session_id: &other_session,
            ..scope
        },
    ] {
        assert_ne!(recognition_key(&changed)?, key);
    }
    let fingerprint = crate::MediaToolFingerprint::from_digest([7; 32]);
    assert_ne!(
        recognition_key(&RecognitionScope {
            verification: Some(&fingerprint),
            ..scope
        })?,
        key
    );

    // The base revision is in the operation key, not the recognition key.
    let base = TranscriptRevisionId::parse("trv_0123456789abcdef")?;
    let without = retranscribe_operation_key(&key, None)?;
    let with = retranscribe_operation_key(&key, Some(&base))?;
    assert_ne!(without, with);
    assert!(with.as_str().starts_with("opk_sha256_"));

    let job = job_id(&session, &with)?;
    assert_eq!(job, job_id(&session, &with)?);
    assert_ne!(job, job_id(&session, &without)?);
    assert_ne!(job, job_id(&other_session, &with)?);
    assert_eq!(job.as_str().len(), "job_".len() + 32);

    let first = commit_operation_id(&job, 0, 1)?;
    assert_eq!(first, commit_operation_id(&job, 0, 1)?);
    assert_ne!(first, commit_operation_id(&job, 0, 2)?);
    assert_ne!(first, commit_operation_id(&job, 1, 1)?);
    assert_eq!(first.as_str().len(), "op_".len() + 32);
    Ok(())
}

/// ADR 0040 section 4: the person's terms add one line to the request digest
/// and to the recognition and seed keys, and only when given. A request without
/// terms keeps the digest it had before terms existed (pinned here); the same
/// terms give the same keys, and other terms, or none, give other keys.
#[test]
fn terms_bind_the_keys_only_when_given() -> TestResult {
    let session = session()?;
    let terms = PromptTerms::parse_list("Lexeme Forms, SQL")?;
    let other_terms = PromptTerms::parse_list("Lexeme Forms")?;
    let plain =
        retranscribe_request_digest(&session, None, None, vsift_domain::LanguageChoice::Unsaid)?;
    assert_eq!(
        plain.as_str(),
        "59baa6f19d4e24c8ea8cd1b14ab65ffedff3bbb8835f9d1026c44efaabc6c292"
    );
    let prompted = retranscribe_request_digest(
        &session,
        None,
        Some(&terms),
        vsift_domain::LanguageChoice::Unsaid,
    )?;
    assert_eq!(
        prompted.as_str(),
        "fd9c9cdfb1c8c71c5ee6f23770655197761803cac52d892b99df18a98133daf2"
    );
    assert_ne!(
        retranscribe_request_digest(
            &session,
            None,
            Some(&other_terms),
            vsift_domain::LanguageChoice::Unsaid
        )?,
        prompted
    );

    let source = source_id()?;
    let plain_recognizer = identity()?;
    let prompted_recognizer = RecognizerIdentity {
        prompt_terms: Some(terms.clone()),
        given_language: None,
        ..identity()?
    };
    let other_recognizer = RecognizerIdentity {
        prompt_terms: Some(other_terms),
        given_language: None,
        ..identity()?
    };
    let scope = |recognizer| -> Built<RecognitionScope<'_>> {
        Ok(RecognitionScope {
            session_id: &session,
            source_id: &source,
            audio_stream: 1,
            replaced_range: range(0, 70 * SECOND)?,
            plan: ChunkPlan::R0,
            recognizer,
            verification: None,
        })
    };
    let plain_scope = scope(&plain_recognizer)?;
    let prompted_scope = scope(&prompted_recognizer)?;
    let other_scope = scope(&other_recognizer)?;
    let same_terms = RecognizerIdentity {
        prompt_terms: Some(terms),
        given_language: None,
        ..identity()?
    };
    assert_eq!(
        recognition_key(&scope(&same_terms)?)?,
        recognition_key(&prompted_scope)?
    );
    assert_ne!(
        recognition_key(&prompted_scope)?,
        recognition_key(&plain_scope)?
    );
    assert_ne!(
        recognition_key(&prompted_scope)?,
        recognition_key(&other_scope)?
    );
    assert_ne!(
        crate::seed_key(&prompted_scope)?,
        crate::seed_key(&plain_scope)?
    );
    assert_ne!(
        crate::seed_key(&prompted_scope)?,
        crate::seed_key(&other_scope)?
    );
    Ok(())
}

/// L-328: `0.5.0-rc.1` stored the chunks of a run with terms as the prompt alone
/// had answered them, some with speech missing, under keys whose terms' line
/// began `terms=`. The line has a label of its own now, so those chunks are
/// recognised again. The pins are the keys of this build; the refused ones are
/// what the same scope gave under the old label.
#[test]
fn a_chunk_the_prompt_alone_answered_has_another_key() -> TestResult {
    let session = session()?;
    let source = source_id()?;
    let recognizer = RecognizerIdentity {
        prompt_terms: Some(PromptTerms::parse_list("Lexeme Forms, SQL")?),
        given_language: None,
        ..identity()?
    };
    let scope = RecognitionScope {
        session_id: &session,
        source_id: &source,
        audio_stream: 1,
        replaced_range: range(0, 70 * SECOND)?,
        plan: ChunkPlan::R0,
        recognizer: &recognizer,
        verification: None,
    };
    let recognition = recognition_key(&scope)?;
    let seed = crate::seed_key(&scope)?;
    assert_eq!(
        recognition.as_str(),
        "78b96930b791d17eee9aafccfa582eed4c561ab1cdf376a19660f1b85308d522"
    );
    assert_ne!(
        recognition.as_str(),
        "b47ff174a951209bb04432465b7fa71da223156d2adc2c93340231bbaeb6561d"
    );
    assert_eq!(
        seed.as_str(),
        "2c5b59c91a65848a719e2829fab2035c1d43699d3058143b7ffd5ea6d6cd2b17"
    );
    assert_ne!(
        seed.as_str(),
        "967274472ea432770c7f6405c1aa7c17eef8fefe4bf98118656365b21d21b683"
    );
    Ok(())
}

/// Story Q23: a language binds the request digests as it was asked for, and the
/// recognition and seed keys as it is used: where it comes from (given for this
/// run, or inherited) changes nothing that is recognised. A term that reads
/// like a language never makes the same key.
#[test]
fn a_language_binds_the_keys_only_when_given() -> TestResult {
    use vsift_domain::{GivenLanguage, LanguageChoice, LanguageSource, SpokenLanguage};

    let session = session()?;
    let english = LanguageChoice::Given(SpokenLanguage::ENGLISH);
    let turkish = LanguageChoice::Given(SpokenLanguage::parse("tr").ok_or("no language")?);
    let choices = [
        LanguageChoice::Unsaid,
        LanguageChoice::Detected,
        english,
        turkish,
    ];
    let mut digests = std::collections::BTreeSet::new();
    for choice in choices {
        digests.insert(
            retranscribe_request_digest(&session, None, None, choice)?
                .as_str()
                .to_owned(),
        );
        digests.insert(
            crate::prepare_spec(
                &session,
                vsift_domain::JobMode::Watched,
                None,
                None,
                None,
                choice,
            )?
            .request_digest
            .as_str()
            .to_owned(),
        );
    }
    for term in ["en", "language=en"] {
        digests.insert(
            retranscribe_request_digest(
                &session,
                None,
                Some(&PromptTerms::parse_list(term)?),
                LanguageChoice::Unsaid,
            )?
            .as_str()
            .to_owned(),
        );
    }
    assert_eq!(digests.len(), 2 * choices.len() + 2);

    let source = source_id()?;
    let keys = |given: Option<GivenLanguage>| -> Built<(String, String)> {
        let recognizer = RecognizerIdentity {
            given_language: given,
            ..identity()?
        };
        let scope = RecognitionScope {
            session_id: &session,
            source_id: &source,
            audio_stream: 1,
            replaced_range: range(0, 70 * SECOND)?,
            plan: ChunkPlan::R0,
            recognizer: &recognizer,
            verification: None,
        };
        Ok((
            recognition_key(&scope)?.as_str().to_owned(),
            crate::seed_key(&scope)?.as_str().to_owned(),
        ))
    };
    let of = |language, source| Some(GivenLanguage { language, source });
    let given = keys(of(SpokenLanguage::ENGLISH, LanguageSource::Given))?;
    assert_eq!(
        given,
        keys(of(SpokenLanguage::ENGLISH, LanguageSource::Inherited))?
    );
    for other in [None, turkish.over(None, range(0, 70 * SECOND)?)] {
        let other = keys(other)?;
        assert_ne!(given.0, other.0);
        assert_ne!(given.1, other.1);
    }
    Ok(())
}

// ---------------------------------------------------------------- fakes

/// Speech in every chunk, except those listed as silent or without audio.
#[derive(Default)]
struct FakeAudio {
    silent: Vec<u32>,
    empty: Vec<u32>,
    calls: AtomicUsize,
}

impl SpeechAudioSource for FakeAudio {
    fn speech_pcm(
        &self,
        chunk: &PlannedChunk,
    ) -> impl Future<Output = Result<SpeechPcm, SpeechAudioError>> + Send {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let samples = usize::try_from(chunk.window().duration_micros() / 1_000 * 16).unwrap_or(0);
        let answer = if self.empty.contains(&chunk.index()) {
            Err(SpeechAudioError::NoAudio)
        } else {
            let level = if self.silent.contains(&chunk.index()) {
                0
            } else {
                3_000
            };
            Ok(SpeechPcm {
                actual_start: chunk.window().start(),
                samples: vec![level; samples],
            })
        };
        std::future::ready(answer)
    }
}

/// What the recognizer does at one chunk.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Fault {
    /// Fails with this error.
    Fails(SpeechRecognitionError),
    /// Sets the shared flag (a cancellation or an interruption) first.
    Raises,
    /// Sets the shared flag, then fails with this error: a provider that
    /// died of the same console interrupt that cancelled the caller.
    RaisesAndFails(SpeechRecognitionError),
    /// Answers with segments that start after the chunk's audio ends, so
    /// nothing in the answer can be placed and the chunk is unusable (#353).
    Garbage,
    /// Answers with its one segment ending two seconds past the chunk's
    /// audio, as whisper.cpp ended the first five seconds of F02 and F04 at
    /// 7.000 s (#274).
    Overruns,
    /// The model file is replaced while this chunk is recognised: the
    /// recognizer answers it, and every chunk after it, as the other model
    /// does ([`SwappedModel`]) until [`FakeRecognizer::restore_model`] (#361).
    SwapsModel,
}

/// How the model that was swapped in answers (#361).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum SwappedModel {
    /// Usable text that is not the original model's.
    #[default]
    OtherWords,
    /// Answers the rules refuse as a whole, so each chunk's verdict is
    /// unusable.
    Garbage,
}

/// A deterministic recognizer: chunk `i` always says the same words.
#[derive(Default)]
struct FakeRecognizer {
    faults: Mutex<BTreeMap<u32, Fault>>,
    flag: Arc<AtomicBool>,
    calls: AtomicUsize,
    /// Whether the other model is in place, and how it answers.
    swapped: Mutex<Option<SwappedModel>>,
    swapped_model: SwappedModel,
}

impl FakeRecognizer {
    fn fault_at(&self, chunk: u32, fault: Fault) {
        if let Ok(mut faults) = self.faults.lock() {
            faults.insert(chunk, fault);
        }
    }

    fn clear(&self) {
        if let Ok(mut faults) = self.faults.lock() {
            faults.clear();
        }
    }

    /// Puts the original model back.
    fn restore_model(&self) {
        if let Ok(mut swapped) = self.swapped.lock() {
            *swapped = None;
        }
    }

    fn swapped(&self) -> Option<SwappedModel> {
        self.swapped.lock().ok().and_then(|swapped| *swapped)
    }
}

/// The identity of the model swapped in during a run (#361).
fn other_identity() -> Built<RecognizerIdentity> {
    Ok(RecognizerIdentity {
        model: AsrModel::new(
            AsrModelProfile::Base,
            Sha256Hex::parse("fedcba9876543210fedcba9876543210fedcba9876543210fedcba9876543210")?,
        ),
        ..identity()?
    })
}

/// What the swapped-in model says for a chunk: the original's segment with
/// other words.
fn other_words(chunk: &PlannedChunk) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let mut output = words(chunk)?;
    let text = format!("the other model's words of chunk {}", chunk.index());
    for segment in &mut output.segments {
        segment.text =
            Some(CueText::new(text.clone(), text.clone()).map_err(|_| SpeechRecognitionError::Io)?);
    }
    Ok(output)
}

/// One segment per chunk: 10 s into the first chunk and 6 s (past the 5 s
/// overlap) into later ones, or a third of the way into a shorter window;
/// two seconds long, or a third of the window.
fn words(chunk: &PlannedChunk) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let text = format!("words of chunk {}", chunk.index());
    let text = CueText::new(text.clone(), text).map_err(|_| SpeechRecognitionError::Io)?;
    let third = chunk.window().duration_micros() / 3_000;
    let start = if chunk.index() == 0 { 10_000 } else { 6_000 }.min(third);
    let length = 2_000.min(third);
    Ok(ProviderChunkOutput {
        language: LanguageTag::parse("en").ok(),
        segments: vec![ProviderSegment {
            start: ChunkTime::from_millis(start).ok_or(SpeechRecognitionError::Io)?,
            end: ChunkTime::from_millis(start + length).ok_or(SpeechRecognitionError::Io)?,
            text: Some(text),
            tokens: vec![ProviderToken {
                kind: ProviderTokenKind::Text,
                // Not exactly representable in decimal, so a lossy store
                // would change the confidence.
                probability: 0.1 + f64::from(chunk.index()) / 7.0,
            }],
        }],
    })
}

/// An answer the domain's rules refuse as a whole: one segment that starts a
/// second after the chunk's audio ends.
fn garbage(chunk: &PlannedChunk) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let mut output = words(chunk)?;
    let past = chunk.window().duration_micros() / 1_000 + 1_000;
    for segment in &mut output.segments {
        segment.start = ChunkTime::from_millis(past).ok_or(SpeechRecognitionError::Io)?;
        segment.end = ChunkTime::from_millis(past + 2_000).ok_or(SpeechRecognitionError::Io)?;
    }
    Ok(output)
}

/// The answer of a recogniser that ran on past a range cut mid-speech: its one
/// segment starts inside the chunk's audio and ends two seconds after it.
fn overrun(chunk: &PlannedChunk) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let mut output = words(chunk)?;
    let past = chunk.window().duration_micros() / 1_000 + 2_000;
    for segment in &mut output.segments {
        segment.end = ChunkTime::from_millis(past).ok_or(SpeechRecognitionError::Io)?;
    }
    Ok(output)
}

impl SpeechRecognizer for FakeRecognizer {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        let current = if self.swapped().is_some() {
            other_identity()
        } else {
            identity()
        };
        std::future::ready(current.map_err(|_| SpeechRecognitionError::Io))
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let fault = self
            .faults
            .lock()
            .ok()
            .and_then(|faults| faults.get(&chunk.index()).copied());
        if fault == Some(Fault::SwapsModel)
            && let Ok(mut swapped) = self.swapped.lock()
        {
            *swapped = Some(self.swapped_model);
        }
        let answer = match (self.swapped(), fault) {
            (Some(SwappedModel::OtherWords), _) => other_words(chunk),
            (Some(SwappedModel::Garbage), _) => garbage(chunk),
            (None, fault) => match fault {
                Some(Fault::Fails(error)) => Err(error),
                Some(Fault::Raises) => {
                    self.flag.store(true, Ordering::SeqCst);
                    words(chunk)
                }
                Some(Fault::RaisesAndFails(error)) => {
                    self.flag.store(true, Ordering::SeqCst);
                    Err(error)
                }
                Some(Fault::Garbage) => garbage(chunk),
                Some(Fault::Overruns) => overrun(chunk),
                Some(Fault::SwapsModel) | None => words(chunk),
            },
        };
        std::future::ready(answer)
    }
}

struct Flag(Arc<AtomicBool>);

impl AsrCancellation for Flag {
    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Never waits; records every backoff.
#[derive(Default)]
struct InstantTimer {
    sleeps: Mutex<Vec<Duration>>,
}

impl InstantTimer {
    fn sleeps(&self) -> Vec<Duration> {
        self.sleeps
            .lock()
            .map(|sleeps| sleeps.clone())
            .unwrap_or_default()
    }
}

impl RetryTimer for InstantTimer {
    fn jitter(&self) -> Jitter {
        Jitter::from_bits(1 << 31)
    }

    fn sleep(&self, delay: Duration) -> impl Future<Output = ()> + Send {
        if let Ok(mut sleeps) = self.sleeps.lock() {
            sleeps.push(delay);
        }
        std::future::ready(())
    }
}

#[derive(Default)]
struct CountingGuard(usize);

impl CommitGuard for CountingGuard {
    fn verify(&mut self) -> Result<(), SessionStorageError> {
        self.0 += 1;
        Ok(())
    }
}

/// A publish the in-memory store is told to answer differently.
#[derive(Clone, Copy, Debug)]
enum PublishFault {
    /// Returns this error without committing.
    Refuses(SessionStorageError),
    /// Commits, then reports an I/O failure (the pointer moved, the
    /// acknowledgement was lost).
    CommitsThenFails,
    /// Another writer commits a plain generation first (a renewal).
    RenewedFirst,
}

#[derive(Default)]
struct Shared {
    jobs: BTreeMap<String, JobRecord>,
    owners: BTreeSet<String>,
    by_operation: BTreeMap<String, JobId>,
    checkpoints: BTreeMap<(String, u32), ChunkCheckpoint>,
    chain: Vec<(u64, String)>,
    revisions: Vec<TranscriptRevision>,
    publish_faults: VecDeque<PublishFault>,
    busy_admissions: u32,
    admitted_weights: Vec<u16>,
    /// Queued admissions (ADR 0033 section 6), and the answers of
    /// `others_waiting`, in order (nobody waits once they run out).
    queued_admissions: usize,
    others_waiting: VecDeque<bool>,
    /// How often `others_waiting` was asked.
    waiting_asked: usize,
    /// What each `demand_capacity` and `queued_work_holds` call finds, in
    /// order: whether queued work holds the capacity (it does not once they
    /// run out).
    queued_holds: VecDeque<bool>,
    /// Demands taken.
    demands: usize,
    /// How many demands, from the first, are not recorded although queued work
    /// holds the capacity.
    unrecorded_demands: u32,
    publishes: usize,
    /// The open revision (ADR 0033): every part as published, in order, and
    /// the job that publishes it.
    parts: Vec<TranscriptRevision>,
    open_job: Option<JobId>,
    /// Every part ever published, sealed or not, with its part number.
    part_history: Vec<(u32, TranscriptRevision)>,
    /// The run's permit takes the root's whole capacity (Fable review C-3):
    /// a part commit that asks for a unit of its own is refused `Busy`.
    whole_share: bool,
    /// Part commits that asked for a unit of their own.
    ordinary_parts: usize,
    /// The merge rules version the open revision reports, when not this
    /// build's: as if an earlier `VSift` had published it.
    open_merge_rules: Option<u32>,
    /// The progress record of each `prepare` job, by job id.
    progress: BTreeMap<String, crate::PrepareProgress>,
}

impl Shared {
    fn generation(&self) -> u64 {
        u64::try_from(self.chain.len()).unwrap_or(u64::MAX)
    }
}

#[derive(Clone, Default)]
struct MemoryStore(Arc<Mutex<Shared>>);

impl MemoryStore {
    fn lock(&self) -> Result<MutexGuard<'_, Shared>, SessionStorageError> {
        self.0.lock().map_err(|_| SessionStorageError::Io)
    }

    fn with<T>(&self, action: impl FnOnce(&mut Shared) -> T) -> Built<T> {
        let mut shared = self.0.lock().map_err(|_| "poisoned")?;
        Ok(action(&mut shared))
    }

    fn view(shared: &Shared, record: &JobRecord) -> JobView {
        JobView {
            record: record.clone(),
            liveness: if shared.owners.contains(record.job_id.as_str()) {
                JobLiveness::Owned
            } else {
                JobLiveness::Unowned
            },
            checkpoints: shared
                .checkpoints
                .keys()
                .filter(|(job, _)| job == record.job_id.as_str())
                .count(),
        }
    }
}

struct MemoryOwner {
    shared: Arc<Mutex<Shared>>,
    record: JobRecord,
}

impl Drop for MemoryOwner {
    fn drop(&mut self) {
        if let Ok(mut shared) = self.shared.lock() {
            shared.owners.remove(self.record.job_id.as_str());
        }
    }
}

impl MemoryOwner {
    fn job(&self) -> String {
        self.record.job_id.as_str().to_owned()
    }
}

impl ChunkCheckpoints for MemoryOwner {
    fn load(&self, index: u32) -> CheckpointRead {
        match self.shared.lock() {
            Ok(shared) => shared
                .checkpoints
                .get(&(self.job(), index))
                .cloned()
                .map_or(CheckpointRead::Absent, |checkpoint| {
                    CheckpointRead::Found(Box::new(checkpoint))
                }),
            Err(_) => CheckpointRead::Absent,
        }
    }

    fn store(&self, checkpoint: &ChunkCheckpoint) -> Result<(), CheckpointStoreError> {
        let mut shared = self
            .shared
            .lock()
            .map_err(|_| CheckpointStoreError::Storage(SessionStorageError::Io))?;
        shared
            .checkpoints
            .insert((self.job(), checkpoint.index()), checkpoint.clone());
        Ok(())
    }

    fn discard(&self, index: u32) {
        if let Ok(mut shared) = self.shared.lock() {
            shared.checkpoints.remove(&(self.job(), index));
        }
    }
}

impl JobOwner for MemoryOwner {
    fn record(&self) -> &JobRecord {
        &self.record
    }

    fn apply(&mut self, change: &JobChange, now: u64) -> Result<(), JobStoreError> {
        let mut shared = self.shared.lock().map_err(|_| SessionStorageError::Io)?;
        let job = self.job();
        let stored = shared.jobs.get(&job).ok_or(JobStoreError::NotFound)?;
        if stored.epoch != self.record.epoch || stored.attempt != self.record.attempt {
            return Err(JobStoreError::StaleOwner);
        }
        let next = stored.changed(change, now)?;
        if change.discards_checkpoints() {
            shared.checkpoints.retain(|(owner, _), _| *owner != job);
        }
        shared.jobs.insert(job, next.clone());
        self.record = next;
        Ok(())
    }

    fn bind_operation(
        &mut self,
        operation_id: &OperationId,
        now: u64,
    ) -> Result<(), JobStoreError> {
        let mut shared = self.shared.lock().map_err(|_| SessionStorageError::Io)?;
        shared
            .by_operation
            .insert(operation_id.as_str().to_owned(), self.record.job_id.clone());
        let job = self.job();
        if let Some(stored) = shared.jobs.get_mut(&job)
            && !stored.operation_ids.contains(operation_id)
        {
            stored.operation_ids.push(operation_id.clone());
            stored.updated_at_unix_seconds = now;
            self.record = stored.clone();
        }
        Ok(())
    }

    fn cancel_requested(&self) -> bool {
        self.shared.lock().is_ok_and(|shared| {
            shared
                .jobs
                .get(&self.job())
                .is_some_and(|record| record.state == JobState::Cancelling)
        })
    }
}

impl JobStore for MemoryStore {
    type Owner = MemoryOwner;

    fn job(
        &self,
        _session_id: &SessionId,
        job_id: &JobId,
    ) -> Result<Option<JobView>, JobStoreError> {
        let shared = self.lock()?;
        Ok(shared
            .jobs
            .get(job_id.as_str())
            .map(|record| Self::view(&shared, record)))
    }

    fn job_session(&self, job_id: &JobId) -> Result<Option<SessionId>, JobStoreError> {
        let shared = self.lock()?;
        Ok(shared
            .jobs
            .get(job_id.as_str())
            .map(|record| record.session_id.clone()))
    }

    fn job_for_operation(
        &self,
        _session_id: &SessionId,
        operation_id: &OperationId,
    ) -> Result<Option<JobId>, JobStoreError> {
        Ok(self
            .lock()?
            .by_operation
            .get(operation_id.as_str())
            .cloned())
    }

    fn session_jobs(&self, _session_id: &SessionId) -> Result<Vec<JobView>, JobStoreError> {
        let shared = self.lock()?;
        Ok(shared
            .jobs
            .values()
            .map(|record| Self::view(&shared, record))
            .collect())
    }

    fn open_or_create(
        &self,
        spec: &JobSpec,
        now: u64,
    ) -> Result<(Self::Owner, bool), JobStoreError> {
        let mut shared = self.lock()?;
        let key = spec.job_id.as_str().to_owned();
        if shared.owners.contains(&key) {
            return Err(JobStoreError::Storage(SessionStorageError::Busy));
        }
        let created = !shared.jobs.contains_key(&key);
        if created {
            shared
                .jobs
                .insert(key.clone(), JobRecord::queued(spec, now));
        }
        let record = shared
            .jobs
            .get(&key)
            .cloned()
            .ok_or(JobStoreError::NotFound)?;
        shared.owners.insert(key);
        Ok((
            MemoryOwner {
                shared: Arc::clone(&self.0),
                record,
            },
            created,
        ))
    }

    fn acquire(
        &self,
        _session_id: &SessionId,
        job_id: &JobId,
    ) -> Result<Self::Owner, JobStoreError> {
        let mut shared = self.lock()?;
        let key = job_id.as_str().to_owned();
        if shared.owners.contains(&key) {
            return Err(JobStoreError::Storage(SessionStorageError::Busy));
        }
        let record = shared
            .jobs
            .get(&key)
            .cloned()
            .ok_or(JobStoreError::NotFound)?;
        shared.owners.insert(key);
        Ok(MemoryOwner {
            shared: Arc::clone(&self.0),
            record,
        })
    }

    fn request_cancel(
        &self,
        _session_id: &SessionId,
        job_id: &JobId,
        now: u64,
    ) -> Result<CancelRequest, JobStoreError> {
        let mut shared = self.lock()?;
        let live = shared.owners.contains(job_id.as_str());
        let record = shared
            .jobs
            .get_mut(job_id.as_str())
            .ok_or(JobStoreError::NotFound)?;
        if record.state.is_terminal() {
            return Ok(CancelRequest::Terminal(record.state));
        }
        if !live {
            return Ok(CancelRequest::NotLive);
        }
        match record.state {
            JobState::Committing => Ok(CancelRequest::TooLate),
            JobState::Cancelling => Ok(CancelRequest::AlreadyRequested),
            _ => {
                *record = record.changed(&JobChange::RequestCancel, now)?;
                Ok(CancelRequest::Requested)
            }
        }
    }
}

impl crate::JobProgressLog for MemoryStore {
    fn record_progress(
        &self,
        _session_id: &SessionId,
        job_id: &JobId,
        progress: &crate::PrepareProgress,
    ) -> Result<(), SessionStorageError> {
        self.lock()?
            .progress
            .insert(job_id.as_str().to_owned(), progress.clone());
        Ok(())
    }

    fn read_progress(
        &self,
        _session_id: &SessionId,
        job_id: &JobId,
    ) -> Result<Option<crate::PrepareProgress>, SessionStorageError> {
        Ok(self.lock()?.progress.get(job_id.as_str()).cloned())
    }
}

impl CommitLedger for MemoryStore {
    fn committed_generation(
        &self,
        _session_id: &SessionId,
        operation_id: &OperationId,
        above: StorageGeneration,
    ) -> Result<Option<StorageGeneration>, SessionStorageError> {
        Ok(self
            .lock()?
            .chain
            .iter()
            .find(|(generation, operation)| {
                *generation > above.value() && operation == operation_id.as_str()
            })
            .map(|(generation, _)| StorageGeneration::from_value(*generation)))
    }
}

impl RevisionStore for MemoryStore {
    type Permit = ();
    type Demand = ();

    fn admit(&self, weight: NonZeroU16) -> Result<Self::Permit, SessionStorageError> {
        let mut shared = self.lock()?;
        shared.admitted_weights.push(weight.get());
        if shared.busy_admissions > 0 {
            shared.busy_admissions -= 1;
            return Err(SessionStorageError::Busy);
        }
        Ok(())
    }

    fn admit_queued(&self, weight: NonZeroU16) -> Result<Self::Permit, SessionStorageError> {
        let mut shared = self.lock()?;
        shared.admitted_weights.push(weight.get());
        shared.queued_admissions += 1;
        Ok(())
    }

    fn others_waiting(&self) -> bool {
        self.lock().is_ok_and(|mut shared| {
            shared.waiting_asked += 1;
            shared.others_waiting.pop_front().unwrap_or(false)
        })
    }

    fn demand_capacity(&self) -> DemandOutcome<Self::Demand> {
        let Ok(mut shared) = self.lock() else {
            return DemandOutcome::NotHeld;
        };
        if !shared.queued_holds.pop_front().unwrap_or(false) {
            return DemandOutcome::NotHeld;
        }
        if shared.unrecorded_demands > 0 {
            shared.unrecorded_demands -= 1;
            return DemandOutcome::NotRecorded;
        }
        shared.demands += 1;
        DemandOutcome::Recorded(())
    }

    fn queued_work_holds(&self) -> bool {
        self.lock()
            .is_ok_and(|mut shared| shared.queued_holds.pop_front().unwrap_or(false))
    }

    fn head(&self, _session_id: &SessionId, _now: u64) -> Result<SessionHead, SessionStorageError> {
        let shared = self.lock()?;
        Ok(SessionHead {
            generation: StorageGeneration::from_value(shared.generation()),
            newest: shared.parts.last().or(shared.revisions.last()).cloned(),
        })
    }

    fn open_revision(
        &self,
        _session_id: &SessionId,
        _now: u64,
    ) -> Result<Option<crate::PublishedOpenRevision>, SessionStorageError> {
        let shared = self.lock()?;
        let (Some(revision), Some(job_id)) = (shared.parts.last(), shared.open_job.clone()) else {
            return Ok(None);
        };
        Ok(Some(crate::PublishedOpenRevision {
            revision: revision.clone(),
            parts: std::num::NonZeroU32::new(u32::try_from(shared.parts.len()).unwrap_or(u32::MAX))
                .ok_or(SessionStorageError::Io)?,
            merge_rules: shared
                .open_merge_rules
                .unwrap_or(vsift_domain::MERGE_RULES_VERSION),
            job_id,
        }))
    }

    fn publish_part(
        &self,
        _session_id: &SessionId,
        operation_id: &OperationId,
        expected: StorageGeneration,
        open: &TranscriptRevision,
        job: &JobId,
        part: std::num::NonZeroU32,
        first: usize,
        _now: u64,
        admission: crate::CommitAdmission<'_, Self::Permit>,
    ) -> Result<StorageGeneration, SessionStorageError> {
        let mut shared = self.lock()?;
        if matches!(admission, crate::CommitAdmission::Ordinary) {
            shared.ordinary_parts += 1;
            if shared.whole_share {
                return Err(SessionStorageError::Busy);
            }
        }
        if shared.generation() != expected.value() {
            return Err(SessionStorageError::StateConflict);
        }
        let follows = match shared.parts.last() {
            Some(last) => {
                shared.open_job.as_ref() == Some(job)
                    && last.id() == open.id()
                    && usize::try_from(part.get()).ok() == Some(shared.parts.len() + 1)
                    && last.segments().len() == first
                    && open.segments().get(..first) == Some(last.segments())
            }
            None => part.get() == 1 && first == 0,
        };
        if !follows {
            return Err(SessionStorageError::IntegrityFailure);
        }
        let generation = shared.generation() + 1;
        shared
            .chain
            .push((generation, operation_id.as_str().to_owned()));
        shared.parts.push(open.clone());
        shared.part_history.push((part.get(), open.clone()));
        shared.open_job = Some(job.clone());
        Ok(StorageGeneration::from_value(generation))
    }

    fn revision(
        &self,
        _session_id: &SessionId,
        revision_id: &TranscriptRevisionId,
        _now: u64,
    ) -> Result<Option<TranscriptRevision>, SessionStorageError> {
        Ok(self
            .lock()?
            .revisions
            .iter()
            .find(|revision| revision.id() == revision_id)
            .cloned())
    }

    fn publish_revision(
        &self,
        _session_id: &SessionId,
        operation_id: &OperationId,
        expected: StorageGeneration,
        revision: &TranscriptRevision,
        _now: u64,
    ) -> Result<StorageGeneration, SessionStorageError> {
        let mut shared = self.lock()?;
        shared.publishes += 1;
        let fault = shared.publish_faults.pop_front();
        match fault {
            Some(PublishFault::Refuses(error)) => return Err(error),
            Some(PublishFault::RenewedFirst) => {
                let generation = shared.generation() + 1;
                shared
                    .chain
                    .push((generation, "op_renewal0000000000".to_owned()));
            }
            Some(PublishFault::CommitsThenFails) | None => {}
        }
        if shared.generation() != expected.value() {
            return Err(SessionStorageError::StateConflict);
        }
        // An open revision is sealed by its own identity only (ADR 0033).
        match shared.parts.last() {
            Some(open) if open.id() != revision.id() => {
                return Err(SessionStorageError::StateConflict);
            }
            Some(_) => {
                shared.parts.clear();
                shared.open_job = None;
            }
            None => {}
        }
        let generation = shared.generation() + 1;
        shared
            .chain
            .push((generation, operation_id.as_str().to_owned()));
        shared.revisions.push(revision.clone());
        if matches!(fault, Some(PublishFault::CommitsThenFails)) {
            return Err(SessionStorageError::Io);
        }
        Ok(StorageGeneration::from_value(generation))
    }
}

// ---------------------------------------------------------------- harness

/// One session with the fakes; resolves a request the way the engine does.
struct Harness {
    store: MemoryStore,
    audio: FakeAudio,
    recognizer: FakeRecognizer,
    timer: InstantTimer,
    source: SourceSegment,
    source_id: SourceId,
    identity: RecognizerIdentity,
    admission: AdmissionWait,
    /// Whether runs publish as they go (ADR 0033).
    as_it_goes: bool,
}

/// A request resolved against the session's current head.
struct Resolved {
    spec: JobSpec,
    replaced: TimeRange,
    base: Option<TranscriptRevision>,
    observed: StorageGeneration,
    requested: Option<TimeRange>,
}

fn classify(error: &JobRunError) -> FailureCode {
    match error {
        JobRunError::Busy { .. }
        | JobRunError::Superseded { .. }
        | JobRunError::AdmissionBusy { .. }
        | JobRunError::Storage(SessionStorageError::Busy) => FailureCode::Busy,
        JobRunError::IdempotencyConflict { .. } => FailureCode::IdempotencyConflict,
        JobRunError::NotResumable { .. } => FailureCode::InvalidArgument,
        JobRunError::Cancelled { .. } => FailureCode::Cancelled,
        JobRunError::Asr { failure, .. } => match failure.failure.reason {
            AsrFailureReason::Cancelled => FailureCode::Cancelled,
            AsrFailureReason::Deadline => FailureCode::DeadlineExceeded,
            AsrFailureReason::Busy => FailureCode::Busy,
            _ => FailureCode::MissingCapability,
        },
        JobRunError::Storage(_) | JobRunError::Job(_) => FailureCode::StorageIo,
        JobRunError::Assembly(_) | JobRunError::Key(_) => FailureCode::Internal,
        JobRunError::PublishedDiffers { .. } => FailureCode::IntegrityFailure,
    }
}

impl Harness {
    fn new() -> Built<Self> {
        Ok(Self {
            store: MemoryStore::default(),
            audio: FakeAudio::default(),
            recognizer: FakeRecognizer::default(),
            timer: InstantTimer::default(),
            source: segment()?,
            source_id: source_id()?,
            identity: identity()?,
            admission: AdmissionWait::Immediate,
            as_it_goes: false,
        })
    }

    /// A harness whose runs publish as they go, a part after every chunk.
    fn publishing() -> Built<Self> {
        Ok(Self {
            as_it_goes: true,
            ..Self::new()?
        })
    }

    /// With an interval of zero on a stopwatch that never moves, every chunk
    /// is due.
    fn publication(&self) -> crate::Publication {
        if self.as_it_goes {
            crate::Publication::AsItGoes {
                interval: Duration::ZERO,
            }
        } else {
            crate::Publication::AtTheSeal
        }
    }

    fn resolve(&self, requested: Option<TimeRange>) -> Built<Resolved> {
        let session = session()?;
        let mut head = self.store.head(&session, NOW)?;
        // As the engine does: an open revision is not a base, the revision it
        // supersedes is (ADR 0033).
        if let Some(open) = head
            .newest
            .take_if(|newest| newest.state() == vsift_domain::RevisionState::Open)
        {
            head.newest = match open.supersedes() {
                Some(base) => self.store.revision(&session, base, NOW)?,
                None => None,
            };
        }
        let replaced =
            crate::retranscription_range(head.newest.as_ref(), requested, self.source.range());
        let key = recognition_key(&RecognitionScope {
            session_id: &session,
            source_id: &self.source_id,
            audio_stream: 1,
            replaced_range: replaced,
            plan: ChunkPlan::R0,
            recognizer: &self.identity,
            verification: None,
        })?;
        let operation_key =
            retranscribe_operation_key(&key, head.newest.as_ref().map(TranscriptRevision::id))?;
        Ok(Resolved {
            spec: JobSpec {
                job_id: job_id(&session, &operation_key)?,
                session_id: session.clone(),
                request_digest: retranscribe_request_digest(
                    &session,
                    requested,
                    None,
                    vsift_domain::LanguageChoice::Unsaid,
                )?,
                operation_key,
                recognition_key: key,
                request: JobRequest::Retranscribe {
                    range: requested,
                    share: vsift_domain::RecognitionShare::Whole,
                    terms: None,
                    language: vsift_domain::LanguageChoice::Unsaid,
                },
                planned_chunks: None,
            },
            replaced,
            base: head.newest,
            observed: head.generation,
            requested,
        })
    }

    async fn run(
        &self,
        resolved: &Resolved,
        operation_id: Option<&OperationId>,
    ) -> Result<RetranscriptionOutcome, JobRunError> {
        let flag = Flag(Arc::clone(&self.recognizer.flag));
        let mut guard = CountingGuard::default();
        run_retranscription(
            RetranscriptionRun {
                spec: &resolved.spec,
                operation_id,
                transcribe: TranscribeRangeRequest {
                    source_segment: &self.source,
                    range: resolved.replaced,
                    plan: ChunkPlan::R0,
                    audio_stream: 1,
                    expected: &self.identity,
                },
                source_id: &self.source_id,
                requested: resolved.requested,
                base: resolved.base.as_ref(),
                observed: resolved.observed,
                now: NOW,
                admission: self.admission,
                weight: self.identity.threads,
            },
            RetranscriptionPorts {
                store: &self.store,
                audio: &self.audio,
                recognizer: &self.recognizer,
                cancellation: &flag,
                timer: &self.timer,
                classify,
                progress: &NoProgress,
                publication: self.publication(),
                stopwatch: &crate::StoppedStopwatch,
                seed: None,
            },
            &mut guard,
        )
        .await
    }

    async fn request(
        &self,
        requested: Option<TimeRange>,
        operation_id: Option<&OperationId>,
    ) -> Built<Result<RetranscriptionOutcome, JobRunError>> {
        let resolved = self.resolve(requested)?;
        Ok(self.run(&resolved, operation_id).await)
    }

    fn record(&self, job: &JobId) -> Built<JobRecord> {
        self.store
            .with(|shared| shared.jobs.get(job.as_str()).cloned())?
            .ok_or_else(|| "no such job".into())
    }

    fn checkpoints(&self, job: &JobId) -> Built<usize> {
        self.store.with(|shared| {
            shared
                .checkpoints
                .keys()
                .filter(|(owner, _)| owner == job.as_str())
                .count()
        })
    }

    fn publishes(&self) -> Built<usize> {
        self.store.with(|shared| shared.publishes)
    }

    fn generation(&self) -> Built<u64> {
        self.store.with(|shared| shared.generation())
    }

    fn part_history(&self) -> Built<Vec<(u32, TranscriptRevision)>> {
        self.store.with(|shared| shared.part_history.clone())
    }

    fn newest(&self) -> Built<Option<TranscriptRevision>> {
        Ok(self.store.head(&session()?, NOW)?.newest)
    }
}

// ---------------------------------------------------------------- publication (ADR 0033)

/// Every published part is a prefix of the next and of the sealed revision,
/// and the parts are numbered 1, 2, ... with no gap.
fn assert_parts_grow_into(
    parts: &[(u32, TranscriptRevision)],
    sealed: &TranscriptRevision,
) -> TestResult {
    let mut before: Option<&TranscriptRevision> = None;
    for (index, (number, part)) in parts.iter().enumerate() {
        assert_eq!(usize::try_from(*number)?, index + 1);
        assert_eq!(part.state(), vsift_domain::RevisionState::Open);
        assert_eq!(part.id(), sealed.id());
        let count = part.segments().len();
        assert_eq!(sealed.segments().get(..count), Some(part.segments()));
        if let Some(before) = before {
            assert_eq!(
                part.segments().get(..before.segments().len()),
                Some(before.segments())
            );
            assert!(part.published_until() >= before.published_until());
        }
        before = Some(part);
    }
    Ok(())
}

/// ADR 0033: a run that publishes as it goes commits parts while it runs, each
/// a prefix of the next, and seals exactly the revision a run that publishes
/// only at its seal makes: the same identity, segments and provenance.
#[tokio::test]
async fn a_run_published_as_it_goes_seals_the_revision_a_sealed_run_makes() -> TestResult {
    let reference = Harness::new()?;
    let sealed_once = reference.request(None, None).await??.revision;
    assert_eq!(reference.part_history()?.len(), 0);

    let harness = Harness::publishing()?;
    let outcome = harness.request(None, None).await??;
    assert_eq!(outcome.revision, sealed_once);
    let parts = harness.part_history()?;
    // Five chunks: a part after each of the first four at most (the last
    // chunk is published by the seal), and at least one.
    assert!(
        !parts.is_empty() && parts.len() <= 4,
        "{} parts",
        parts.len()
    );
    assert_parts_grow_into(&parts, &outcome.revision)?;
    assert!(
        parts.iter().any(|(_, part)| !part.segments().is_empty()),
        "no part published a segment"
    );
    // Sealed: the parts are retired, and the newest revision is the sealed one.
    assert_eq!(harness.newest()?, Some(outcome.revision.clone()));
    assert_eq!(
        outcome.revision.state(),
        vsift_domain::RevisionState::Sealed
    );
    assert_eq!(harness.store.open_revision(&session()?, NOW)?, None);
    Ok(())
}

/// Fable review C-3: a run whose permit takes the root's whole capacity
/// (a foreground `transcript retranscribe` or `job resume` on a default root
/// with four or more cores) publishes its parts as it goes, because each part
/// is committed under the run's own permit and asks for no unit of its own.
/// Before the fix every part asked for one, was refused `Busy` by the run's
/// own reservation, and the refusal was swallowed: the revision appeared only
/// at the seal.
#[tokio::test]
async fn a_whole_share_run_publishes_its_parts_under_its_own_permit() -> TestResult {
    let harness = Harness::publishing()?;
    harness.store.with(|shared| shared.whole_share = true)?;
    let outcome = harness.request(None, None).await??;
    let parts = harness.part_history()?;
    assert!(!parts.is_empty(), "no part was published before the seal");
    assert_parts_grow_into(&parts, &outcome.revision)?;
    assert_eq!(
        harness.store.with(|shared| shared.ordinary_parts)?,
        0,
        "a part asked for a unit beside the run's permit"
    );
    Ok(())
}

/// ADR 0033, D1: a job cancelled after it published parts keeps every
/// published segment: its revision is sealed as stopped, and the job is
/// cancelled.
#[tokio::test]
async fn a_cancel_after_published_parts_seals_a_stopped_revision() -> TestResult {
    let harness = Harness::publishing()?;
    let resolved = harness.resolve(None)?;
    let job = resolved.spec.job_id.clone();
    let store = harness.store.clone();
    let requester = session()?;
    let cancelling = {
        let job = job.clone();
        move || -> Result<CancelRequest, JobStoreError> {
            store.request_cancel(&requester, &job, NOW)
        }
    };
    // Chunk 3 raises the flag; the watcher then files `job cancel`.
    harness.recognizer.fault_at(3, Fault::Raises);
    let (filing, watcher) = CancelFiling::watch(&harness.recognizer.flag, cancelling);
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let mut guard = CountingGuard::default();
    let outcome = run_retranscription(
        RetranscriptionRun {
            spec: &resolved.spec,
            operation_id: None,
            transcribe: TranscribeRangeRequest {
                source_segment: &harness.source,
                range: resolved.replaced,
                plan: ChunkPlan::R0,
                audio_stream: 1,
                expected: &harness.identity,
            },
            source_id: &harness.source_id,
            requested: None,
            base: None,
            observed: resolved.observed,
            now: NOW,
            admission: AdmissionWait::Immediate,
            weight: harness.identity.threads,
        },
        RetranscriptionPorts {
            store: &SlowStore(&harness.store, filing),
            audio: &harness.audio,
            recognizer: &harness.recognizer,
            cancellation: &never,
            timer: &harness.timer,
            classify,
            progress: &NoProgress,
            publication: harness.publication(),
            stopwatch: &crate::StoppedStopwatch,
            seed: None,
        },
        &mut guard,
    )
    .await;
    let filed = watcher.join().map_err(|_| "watcher panicked")??;
    assert_eq!(filed, CancelRequest::Requested);
    assert_eq!(outcome, Err(JobRunError::Cancelled { job: job.clone() }));
    assert_eq!(harness.record(&job)?.state, JobState::Cancelled);
    let parts = harness.part_history()?;
    let last = parts
        .last()
        .map(|(_, part)| part.clone())
        .ok_or("no part")?;
    let stopped = harness.newest()?.ok_or("no revision")?;
    assert_eq!(stopped.state(), vsift_domain::RevisionState::Stopped);
    assert_eq!(stopped.id(), last.id());
    assert_eq!(stopped.published_until(), last.published_until());
    assert_parts_grow_into(&parts, &stopped)?;
    assert_eq!(harness.store.open_revision(&session()?, NOW)?, None);
    Ok(())
}

/// ADR 0033: a run interrupted after it published parts leaves its revision
/// open; resuming the job continues the same revision, from the next part
/// number, and seals what an uninterrupted run seals.
#[tokio::test]
async fn an_interrupted_run_stays_open_and_its_resume_continues_the_revision() -> TestResult {
    let reference = Harness::new()?;
    let sealed_once = reference.request(None, None).await??.revision;

    let harness = Harness::publishing()?;
    harness
        .recognizer
        .fault_at(3, Fault::Fails(SpeechRecognitionError::Io));
    let resolved = harness.resolve(None)?;
    let first = harness.run(&resolved, None).await;
    assert!(first.is_err(), "{first:?}");
    let job = resolved.spec.job_id.clone();
    assert_eq!(harness.record(&job)?.state, JobState::Interrupted);
    let open = harness.newest()?.ok_or("no revision")?;
    assert_eq!(open.state(), vsift_domain::RevisionState::Open);
    let published = harness.part_history()?.len();
    assert!(published > 0);

    harness.recognizer.clear();
    let resumed = harness.resolve(None)?;
    assert_eq!(
        resumed.spec.job_id, job,
        "the same request names the same job"
    );
    let outcome = harness.run(&resumed, None).await?;
    assert_eq!(outcome.revision, sealed_once);
    let parts = harness.part_history()?;
    assert!(parts.len() >= published);
    assert_parts_grow_into(&parts, &outcome.revision)?;
    Ok(())
}

/// ADR 0033: what a run seals must begin with what it published. A run
/// resumed over parts published under other merge rules cannot know that it
/// settles them the same way, so it publishes nothing more, and at its end it
/// **fails loudly** (`PublishedDiffers`, an integrity failure) and seals what
/// was published as stopped, instead of sealing a revision silently. The
/// settled cut (L-256) relies on this net: a cut that ever settled what the
/// seal changes would fail here, not rewrite published text.
#[tokio::test]
async fn a_resume_over_parts_published_under_other_merge_rules_fails_loudly() -> TestResult {
    // An older release's parts after an upgrade, and a newer one's after a rollback.
    for published_under in [
        vsift_domain::MERGE_RULES_VERSION - 1,
        vsift_domain::MERGE_RULES_VERSION + 1,
    ] {
        let harness = Harness::publishing()?;
        harness
            .recognizer
            .fault_at(3, Fault::Fails(SpeechRecognitionError::Io));
        let resolved = harness.resolve(None)?;
        let first = harness.run(&resolved, None).await;
        assert!(first.is_err(), "{first:?}");
        let job = resolved.spec.job_id.clone();
        let open = harness.newest()?.ok_or("no revision")?;
        assert_eq!(open.state(), vsift_domain::RevisionState::Open);
        assert!(!open.segments().is_empty(), "nothing was published");

        harness.store.with(|shared| {
            shared.open_merge_rules = Some(published_under);
        })?;
        harness.recognizer.clear();
        let resumed = harness.resolve(None)?;
        let outcome = harness.run(&resumed, None).await;
        assert_eq!(
            outcome,
            Err(JobRunError::PublishedDiffers { job: job.clone() })
        );
        assert_eq!(harness.record(&job)?.state, JobState::Failed);
        let sealed = harness.newest()?.ok_or("no revision")?;
        assert_eq!(sealed.state(), vsift_domain::RevisionState::Stopped);
        assert_eq!(
            sealed.segments().get(..open.segments().len()),
            Some(open.segments())
        );
    }
    Ok(())
}

// ---------------------------------------------------------------- checkpoints

/// Records every progress report.
#[derive(Default)]
struct RecordedProgress(Mutex<Vec<ProgressUpdate>>);

impl ProgressSink for RecordedProgress {
    fn report(&self, update: ProgressUpdate) {
        if let Ok(mut reports) = self.0.lock() {
            reports.push(update);
        }
    }
}

impl RecordedProgress {
    /// The reports so far, emptied.
    fn take(&self) -> Built<Vec<(u64, Option<u64>)>> {
        let mut reports = self.0.lock().map_err(|_| "progress lock poisoned")?;
        Ok(reports
            .drain(..)
            .map(|update| {
                assert_eq!(update.stage, ProgressStage::RecognisingSpeech);
                (update.completed, update.total)
            })
            .collect())
    }
}

/// Checkpoints are written per chunk; a second run over all of them decodes
/// and recognises nothing and returns the same transcription. Both report
/// their progress chunk by chunk (P11): 0 of 3 once planned, then each
/// chunk, reused or not.
#[tokio::test]
async fn a_run_over_its_own_checkpoints_decodes_and_recognises_nothing() -> TestResult {
    let harness = Harness::new()?;
    let resolved = harness.resolve(None)?;
    let (owner, _) = harness.store.open_or_create(&resolved.spec, NOW)?;
    let request = TranscribeRangeRequest {
        source_segment: &harness.source,
        range: range(0, 70 * SECOND)?,
        plan: ChunkPlan::R0,
        audio_stream: 1,
        expected: &harness.identity,
    };
    let progress = RecordedProgress::default();
    let scope = CheckpointScope {
        checkpoints: &owner,
        key: &resolved.spec.recognition_key,
        progress: &progress,
        observer: &crate::NoObserver,
        stopwatch: &crate::StoppedStopwatch,
        seed: None,
        gate: None,
    };
    let every_chunk = [(0, Some(3)), (1, Some(3)), (2, Some(3)), (3, Some(3))];
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let (first, used) =
        transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
            .await?;
    assert_eq!(used.reused, 0);
    assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 3);
    assert_eq!(progress.take()?, every_chunk);
    let decoded = harness.audio.calls.load(Ordering::SeqCst);
    let recognised = harness.recognizer.calls.load(Ordering::SeqCst);

    let (second, used) =
        transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
            .await?;
    assert_eq!(used.reused, 3);
    assert_eq!(used.discarded, 0);
    assert_eq!(second, first);
    assert_eq!(harness.audio.calls.load(Ordering::SeqCst), decoded);
    assert_eq!(harness.recognizer.calls.load(Ordering::SeqCst), recognised);
    assert_eq!(progress.take()?, every_chunk);

    // Without checkpoints the same range gives the same transcription.
    let plain = transcribe_range(request, &harness.audio, &harness.recognizer, &never).await?;
    assert_eq!(plain, first);
    Ok(())
}

/// A stopwatch that moves ten seconds every time it is read.
#[derive(Default)]
struct TickingStopwatch(AtomicU64);

impl crate::Stopwatch for TickingStopwatch {
    fn elapsed(&self) -> Duration {
        Duration::from_secs(self.0.fetch_add(10, Ordering::SeqCst))
    }
}

/// ADR 0033, D8: a run reports where its chunks reach in media time, and its
/// speed counts only the chunks it recognised; chunks taken from checkpoints
/// advance the position and leave the speed and the estimate alone.
#[tokio::test]
async fn progress_reports_media_time_and_a_speed_of_fresh_chunks_only() -> TestResult {
    let harness = Harness::new()?;
    let resolved = harness.resolve(None)?;
    let (owner, _) = harness.store.open_or_create(&resolved.spec, NOW)?;
    let request = TranscribeRangeRequest {
        source_segment: &harness.source,
        range: range(0, 70 * SECOND)?,
        plan: ChunkPlan::R0,
        audio_stream: 1,
        expected: &harness.identity,
    };
    let progress = RecordedProgress::default();
    let stopwatch = TickingStopwatch::default();
    let scope = CheckpointScope {
        checkpoints: &owner,
        key: &resolved.spec.recognition_key,
        progress: &progress,
        observer: &crate::NoObserver,
        stopwatch: &stopwatch,
        seed: None,
        gate: None,
    };
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let media = |progress: &RecordedProgress| -> Built<Vec<vsift_domain::MediaProgress>> {
        let mut reports = progress.0.lock().map_err(|_| "progress lock poisoned")?;
        Ok(reports
            .drain(..)
            .filter_map(|update| update.media)
            .collect())
    };
    transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
        .await?;
    let fresh = media(&progress)?;
    // Before any chunk, then after each: the windows end at 30, 55 and 70 s.
    let reached: Vec<u64> = fresh.iter().map(|media| media.done_until_us).collect();
    assert_eq!(reached, [0, 30 * SECOND, 55 * SECOND, 70 * SECOND]);
    let last = fresh.last().ok_or("no progress")?;
    assert_eq!(last.to_us, Some(70 * SECOND));
    assert_eq!(last.fresh_chunks, 3);
    assert_eq!(last.fresh_media_us, 70 * SECOND);
    assert!(last.fresh_elapsed_us > 0);
    assert!(last.speed_millis().is_some());
    assert_eq!(last.percent(), Some(100));
    let after_two = fresh.get(2).ok_or("no second chunk")?;
    assert_eq!(after_two.fresh_chunks, 2);
    assert!(after_two.estimate_remaining_us().is_some());

    // A second run over the same checkpoints recognises nothing: the position
    // still reaches the end, and there is no speed to report.
    transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
        .await?;
    let reused = media(&progress)?;
    let last = reused.last().ok_or("no progress")?;
    assert_eq!(last.done_until_us, 70 * SECOND);
    assert_eq!(last.fresh_chunks, 0);
    assert_eq!(last.speed_millis(), None);
    assert_eq!(last.estimate_remaining_us(), None);
    Ok(())
}

/// A recognizer that, like a real one, hears only the chunk's audio: its
/// answer depends on the window, never on the chunk's place in a plan.
#[derive(Default)]
struct WindowRecognizer {
    calls: AtomicUsize,
}

impl SpeechRecognizer for WindowRecognizer {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(identity().map_err(|_| SpeechRecognitionError::Io))
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let start_ms = chunk.window().start().as_micros() / 1_000;
        let answer = (|| {
            let text = format!("words heard from {start_ms} ms");
            let text = CueText::new(text.clone(), text).map_err(|_| SpeechRecognitionError::Io)?;
            let third = chunk.window().duration_micros() / 3_000;
            let start = if start_ms == 0 { 10_000 } else { 6_000 }.min(third);
            let length = 2_000.min(third);
            Ok(ProviderChunkOutput {
                language: LanguageTag::parse("en").ok(),
                segments: vec![ProviderSegment {
                    start: ChunkTime::from_millis(start).ok_or(SpeechRecognitionError::Io)?,
                    end: ChunkTime::from_millis(start + length)
                        .ok_or(SpeechRecognitionError::Io)?,
                    text: Some(text),
                    tokens: vec![ProviderToken {
                        kind: ProviderTokenKind::Text,
                        #[allow(
                            clippy::cast_precision_loss,
                            reason = "a start of at most minutes, in seconds, is exact in an f64"
                        )]
                        probability: 0.1 + (start_ms / 1_000) as f64 / 700.0,
                    }],
                }],
            })
        })();
        std::future::ready(answer)
    }
}

/// A seed held in memory, as the engine's is.
#[derive(Default)]
struct MemorySeed(
    Mutex<
        Vec<(
            vsift_domain::RecognitionKey,
            TimeRange,
            vsift_domain::CheckpointOutcome,
        )>,
    >,
);

impl crate::ChunkSeed for MemorySeed {
    fn keep(
        &self,
        key: &vsift_domain::RecognitionKey,
        window: TimeRange,
        outcome: &vsift_domain::CheckpointOutcome,
    ) {
        if let Ok(mut answers) = self.0.lock() {
            answers.push((key.clone(), window, outcome.clone()));
        }
    }

    fn find(
        &self,
        key: &vsift_domain::RecognitionKey,
        window: TimeRange,
    ) -> Option<vsift_domain::CheckpointOutcome> {
        self.0.lock().ok().and_then(|answers| {
            answers
                .iter()
                .find(|(kept, kept_window, _)| kept == key && *kept_window == window)
                .map(|(_, _, outcome)| outcome.clone())
        })
    }
}

/// D5: a whole run takes the answers a first-window run of the same
/// recognition kept, for the chunks of the same window, and recognises only
/// the others; what it makes is what it makes recognising every chunk itself.
/// A run under another seed key takes nothing.
#[tokio::test]
async fn a_whole_run_takes_the_first_windows_answers_and_makes_the_same_transcript() -> TestResult {
    let harness = Harness::new()?;
    let source_end = harness.source.range().end();
    let window = vsift_domain::align_to_chunk_grid(
        range(25 * SECOND, 85 * SECOND)?,
        ChunkPlan::R0,
        source_end,
    )
    .ok_or("no grid range")?;
    assert_eq!(window, range(25 * SECOND, 105 * SECOND)?);
    let seed = MemorySeed::default();
    let seed_key = crate::seed_key(&RecognitionScope {
        session_id: &session()?,
        source_id: &harness.source_id,
        audio_stream: 1,
        replaced_range: window,
        plan: ChunkPlan::R0,
        recognizer: &harness.identity,
        verification: None,
    })?;
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let recognizer = WindowRecognizer::default();
    let request = |range: TimeRange| TranscribeRangeRequest {
        source_segment: &harness.source,
        range,
        plan: ChunkPlan::R0,
        audio_stream: 1,
        expected: &harness.identity,
    };

    // The first window: three chunks recognised and kept in the seed.
    let first = harness.resolve(Some(window))?;
    let (first_owner, _) = harness.store.open_or_create(&first.spec, NOW)?;
    let scope = |owner, key| CheckpointScope {
        checkpoints: owner,
        key,
        progress: &NoProgress,
        observer: &crate::NoObserver,
        stopwatch: &crate::StoppedStopwatch,
        seed: Some(crate::SeedPort {
            seed: &seed,
            key: &seed_key,
        }),
        gate: None,
    };
    transcribe_range_checkpointed(
        request(window),
        scope(&first_owner, &first.spec.recognition_key),
        &harness.audio,
        &recognizer,
        &never,
    )
    .await?;
    assert_eq!(recognizer.calls.load(Ordering::SeqCst), 3);

    // The whole run recognises only the two chunks outside the window.
    let whole = harness.resolve(None)?;
    let (whole_owner, _) = harness.store.open_or_create(&whole.spec, NOW)?;
    let before = recognizer.calls.load(Ordering::SeqCst);
    let (seeded, used) = transcribe_range_checkpointed(
        request(whole.replaced),
        scope(&whole_owner, &whole.spec.recognition_key),
        &harness.audio,
        &recognizer,
        &never,
    )
    .await?;
    assert_eq!(recognizer.calls.load(Ordering::SeqCst) - before, 2);
    assert_eq!(used.reused, 3);
    // The answers it took are its own checkpoints now: a resume needs no seed.
    assert_eq!(harness.checkpoints(&whole.spec.job_id)?, 5);

    // It is what the whole run makes recognising every chunk itself.
    let plain =
        transcribe_range(request(whole.replaced), &harness.audio, &recognizer, &never).await?;
    assert_eq!(seeded, plain);

    // Under another seed key (another recognizer, say) nothing is taken.
    let other_key = vsift_domain::RecognitionKey::new(Sha256Hex::parse(DIGEST)?);
    assert!(crate::ChunkSeed::find(&seed, &other_key, range(25 * SECOND, 55 * SECOND)?).is_none());
    Ok(())
}

/// S-08 at the use-case level: a checkpoint of another run, one whose audio
/// cannot be the chunk's and one whose output the domain rejects are all
/// removed and redone, never used.
#[tokio::test]
async fn foreign_or_invalid_checkpoints_are_discarded_and_redone() -> TestResult {
    let harness = Harness::new()?;
    let resolved = harness.resolve(None)?;
    let (owner, _) = harness.store.open_or_create(&resolved.spec, NOW)?;
    let request = TranscribeRangeRequest {
        source_segment: &harness.source,
        range: range(0, 70 * SECOND)?,
        plan: ChunkPlan::R0,
        audio_stream: 1,
        expected: &harness.identity,
    };
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let scope = CheckpointScope {
        checkpoints: &owner,
        key: &resolved.spec.recognition_key,
        progress: &NoProgress,
        observer: &crate::NoObserver,
        stopwatch: &crate::StoppedStopwatch,
        seed: None,
        gate: None,
    };
    let (control, _) =
        transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
            .await?;

    let chunks = vsift_domain::plan_chunks(harness.source.id(), request.range, ChunkPlan::R0)?;
    let foreign = vsift_domain::RecognitionKey::new(Sha256Hex::parse("f".repeat(64))?);
    let mut forged = words(&chunks[2]).map_err(|_| "no words")?;
    forged.segments[0].tokens[0].probability = 7.0;
    for checkpoint in [
        ChunkCheckpoint::new(
            foreign,
            &chunks[0],
            vsift_domain::CheckpointOutcome::NoAudio,
        ),
        ChunkCheckpoint::new(
            resolved.spec.recognition_key.clone(),
            &chunks[1],
            vsift_domain::CheckpointOutcome::Silent {
                audio: range(90 * SECOND, 95 * SECOND)?,
            },
        ),
        ChunkCheckpoint::new(
            resolved.spec.recognition_key.clone(),
            &chunks[2],
            vsift_domain::CheckpointOutcome::Recognised {
                audio: chunks[2].window(),
                output: forged,
                dropped_loop: Vec::new(),
                audible_tail: Vec::new(),
            },
        ),
    ] {
        owner.store(&checkpoint)?;
    }
    let recognised = harness.recognizer.calls.load(Ordering::SeqCst);
    let (redone, used) =
        transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
            .await?;
    assert_eq!(used.reused, 0);
    assert_eq!(used.discarded, 3);
    assert_eq!(redone, control);
    assert_eq!(
        harness.recognizer.calls.load(Ordering::SeqCst),
        recognised + 3
    );
    // The redone chunks were stored again, as this run's.
    for index in 0..3 {
        assert!(matches!(
            owner.load(index),
            CheckpointRead::Found(checkpoint)
                if checkpoint.key() == &resolved.spec.recognition_key
        ));
    }
    Ok(())
}

/// #332: the floor is judged before anything stored. A checkpoint that holds
/// recognised output, or a decoded range, for a window under 100 ms was stored
/// before the rule existed; a run that finds one does not reuse it. It is
/// discarded, the chunk is the gap the rule gives, and nothing is decoded or
/// recognised. The gap the rule itself stores is reused like any other.
#[tokio::test]
async fn a_checkpoint_stored_for_a_window_under_the_floor_is_not_reused_as_speech() -> TestResult {
    let harness = Harness::new()?;
    let resolved = harness.resolve(None)?;
    let (owner, _) = harness.store.open_or_create(&resolved.spec, NOW)?;
    let request = TranscribeRangeRequest {
        source_segment: &harness.source,
        range: range(2 * SECOND, 2 * SECOND + 50_000)?,
        plan: ChunkPlan::R0,
        audio_stream: 1,
        expected: &harness.identity,
    };
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let scope = CheckpointScope {
        checkpoints: &owner,
        key: &resolved.spec.recognition_key,
        progress: &NoProgress,
        observer: &crate::NoObserver,
        stopwatch: &crate::StoppedStopwatch,
        seed: None,
        gate: None,
    };
    let chunks = vsift_domain::plan_chunks(harness.source.id(), request.range, ChunkPlan::R0)?;
    let [chunk] = chunks.as_slice() else {
        return Err("a range of 50 ms is one chunk".into());
    };
    assert!(chunk.is_below_recognition_floor());

    for stored in [
        vsift_domain::CheckpointOutcome::Recognised {
            audio: chunk.window(),
            output: words(chunk).map_err(|_| "no words")?,
            dropped_loop: Vec::new(),
            audible_tail: Vec::new(),
        },
        vsift_domain::CheckpointOutcome::Silent {
            audio: chunk.window(),
        },
    ] {
        owner.store(&ChunkCheckpoint::new(
            resolved.spec.recognition_key.clone(),
            chunk,
            stored,
        ))?;
        let (transcription, used) = transcribe_range_checkpointed(
            request,
            scope,
            &harness.audio,
            &harness.recognizer,
            &never,
        )
        .await?;
        assert_eq!((used.reused, used.discarded), (0, 1));
        assert_eq!(
            transcription.segments,
            [] as [vsift_domain::MergedSegment; 0]
        );
        assert_eq!(
            transcription
                .run
                .chunks()
                .first()
                .map(vsift_domain::AsrChunkRecord::outcome),
            Some(vsift_domain::AsrChunkOutcome::NoAudio)
        );
        // What the run stored in its place is the gap, as this run's.
        let CheckpointRead::Found(replacement) = owner.load(chunk.index()) else {
            return Err("the gap was not stored".into());
        };
        assert_eq!(replacement.key(), &resolved.spec.recognition_key);
        assert!(matches!(
            replacement.outcome().clone(),
            vsift_domain::CheckpointOutcome::NoAudio
        ));
    }

    // The stored gap is the rule's own answer and is reused.
    let (again, used) =
        transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
            .await?;
    assert_eq!((used.reused, used.discarded), (1, 0));
    assert_eq!(again.segments, [] as [vsift_domain::MergedSegment; 0]);
    assert_eq!(harness.audio.calls.load(Ordering::SeqCst), 0);
    assert_eq!(harness.recognizer.calls.load(Ordering::SeqCst), 0);
    Ok(())
}

/// Silent and empty chunks are checkpointed too, and resumed as gaps.
#[tokio::test]
async fn silent_and_empty_chunks_resume_as_gaps() -> TestResult {
    let mut harness = Harness::new()?;
    harness.audio = FakeAudio {
        silent: vec![1],
        empty: vec![2],
        calls: AtomicUsize::new(0),
    };
    let first = harness.request(None, None).await??;
    let control = first.revision.clone();

    // A second session-free run of the same keys from scratch, interrupted
    // after chunk 0, then resumed, gives the same revision.
    let other = Harness {
        audio: FakeAudio {
            silent: vec![1],
            empty: vec![2],
            calls: AtomicUsize::new(0),
        },
        ..Harness::new()?
    };
    other.recognizer.fault_at(0, Fault::Raises);
    let interrupted = other.request(None, None).await?;
    assert!(interrupted.is_err());
    other.recognizer.clear();
    other.recognizer.flag.store(false, Ordering::SeqCst);
    let resumed = other.request(None, None).await??;
    assert_eq!(resumed.revision, control);
    assert!(resumed.report.resumed);
    Ok(())
}

// ---------------------------------------------------------------- resume

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 24,
        ..ProptestConfig::default()
    })]

    /// X-01: interrupting a run at any chunk and resuming it gives exactly
    /// the revision an uninterrupted run gives, reusing the chunks finished
    /// before the interruption.
    #[test]
    fn an_interrupted_run_resumes_to_the_same_revision(chunk in 0_u32..5, cancel in proptest::bool::ANY) {
        let result: Built<()> = tokio::runtime::Builder::new_current_thread()
            .build()
            .map_err(Into::into)
            .and_then(|runtime| runtime.block_on(async {
                let requested = Some(range(0, 115 * SECOND)?);
                let control = Harness::new()?.request(requested, None).await??;
                let harness = Harness::new()?;
                let fault = if cancel {
                    Fault::Raises
                } else {
                    Fault::Fails(SpeechRecognitionError::Deadline)
                };
                harness.recognizer.fault_at(chunk, fault);
                let failure = harness.request(requested, None).await?;
                if failure.is_ok() {
                    return Err("the interrupted run committed".into());
                }
                harness.recognizer.clear();
                harness.recognizer.flag.store(false, Ordering::SeqCst);
                let resolved = harness.resolve(requested)?;
                assert_eq!(harness.record(&resolved.spec.job_id)?.state, JobState::Interrupted);
                let recognised = harness.recognizer.calls.load(Ordering::SeqCst);
                let resumed = harness.run(&resolved, None).await?;
                assert_eq!(&resumed.revision, &control.revision);
                assert!(resumed.report.resumed || chunk == 0);
                // A cancellation lands after the chunk was stored; a failure
                // before.
                let finished = if cancel { chunk + 1 } else { chunk };
                assert_eq!(resumed.report.chunks_reused, finished);
                let redone = harness.recognizer.calls.load(Ordering::SeqCst) - recognised;
                assert_eq!(redone, usize::try_from(5 - finished)?);
                assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 0);
                Ok(())
            }));
        prop_assert_eq!(result.map_err(|error| error.to_string()), Ok(()));
    }
}

// ---------------------------------------------------------------- X-02 / X-03

/// X-02: a commit whose acknowledgement was lost is found in the chain; a
/// retry with the same operation id replays it without a new generation.
#[tokio::test]
async fn a_lost_acknowledgement_replays_without_a_new_generation() -> TestResult {
    let harness = Harness::new()?;
    let op = operation("op_aaaaaaaaaaaaaaaa")?;
    harness.store.with(|shared| {
        shared
            .publish_faults
            .push_back(PublishFault::CommitsThenFails);
    })?;
    let first = harness.request(None, Some(&op)).await??;
    assert!(!first.report.replayed);
    assert_eq!(first.report.operation_id, op);
    assert_eq!(harness.generation()?, 1);
    assert_eq!(
        harness.record(&first.report.job_id)?.state,
        JobState::Succeeded
    );

    let replayed = harness.request(None, Some(&op)).await??;
    assert!(replayed.report.replayed);
    assert_eq!(replayed.revision, first.revision);
    assert_eq!(replayed.report.job_id, first.report.job_id);
    assert_eq!(harness.generation()?, 1);
    assert_eq!(harness.publishes()?, 1);
    Ok(())
}

/// X-02: a crash between the pointer and the job record leaves the record
/// committing; the retry reconciles it from the chain and replays.
#[tokio::test]
async fn a_crash_after_the_pointer_is_reconciled_from_the_chain() -> TestResult {
    let harness = Harness::new()?;
    let op = operation("op_bbbbbbbbbbbbbbbb")?;
    let first = harness.request(None, Some(&op)).await??;
    let job = first.report.job_id.clone();
    // Put the record back to what a crash just after the pointer rename
    // leaves: committing, with the commit it was about to make.
    harness.store.with(|shared| {
        if let Some(record) = shared.jobs.get_mut(job.as_str()) {
            record.state = JobState::Committing;
        }
    })?;
    let replayed = harness.request(None, Some(&op)).await??;
    assert!(replayed.report.replayed);
    assert_eq!(replayed.revision, first.revision);
    assert_eq!(harness.record(&job)?.state, JobState::Succeeded);
    assert_eq!(harness.publishes()?, 1);

    // Without an operation id the request is a new one: the session's
    // newest revision is now the base, so it is a new job and revision.
    let again = harness.request(None, None).await??;
    assert!(!again.report.replayed);
    assert_ne!(again.report.job_id, job);
    assert_eq!(again.revision.number(), 2);
    Ok(())
}

/// X-03: the same operation id for a different range is a conflict and
/// changes nothing; a live owner makes an identical request busy.
#[tokio::test]
async fn an_operation_id_reused_for_another_request_conflicts() -> TestResult {
    let harness = Harness::new()?;
    let op = operation("op_cccccccccccccccc")?;
    let first = harness
        .request(Some(range(0, 40 * SECOND)?), Some(&op))
        .await??;
    let conflict = harness
        .request(Some(range(0, 50 * SECOND)?), Some(&op))
        .await?;
    assert_eq!(
        conflict,
        Err(JobRunError::IdempotencyConflict {
            job: first.report.job_id.clone()
        })
    );
    assert_eq!(harness.generation()?, 1);

    // A live owner of the same job: busy, naming the job.
    let resolved = harness.resolve(Some(range(0, 40 * SECOND)?))?;
    let held = harness.store.open_or_create(&resolved.spec, NOW)?;
    let busy = harness.run(&resolved, None).await;
    assert_eq!(
        busy,
        Err(JobRunError::Busy {
            job: resolved.spec.job_id.clone()
        })
    );
    drop(held);
    Ok(())
}

// ---------------------------------------------------------- X-07 admission

/// Counts the admission waits a run announces.
#[derive(Default)]
struct WaitRecorder(AtomicUsize);

impl ProgressSink for WaitRecorder {
    fn report(&self, _update: ProgressUpdate) {}

    fn admission_waiting(&self, weight: NonZeroU16) {
        assert_eq!(weight.get(), 4, "the recognizer's threads");
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

impl Harness {
    /// Runs the whole-range request with `admission` and `progress`.
    async fn run_admitted(
        &self,
        admission: AdmissionWait,
        progress: &dyn ProgressSink,
    ) -> Built<Result<RetranscriptionOutcome, JobRunError>> {
        let resolved = self.resolve(None)?;
        let flag = Flag(Arc::clone(&self.recognizer.flag));
        let mut guard = CountingGuard::default();
        Ok(run_retranscription(
            RetranscriptionRun {
                spec: &resolved.spec,
                operation_id: None,
                transcribe: TranscribeRangeRequest {
                    source_segment: &self.source,
                    range: resolved.replaced,
                    plan: ChunkPlan::R0,
                    audio_stream: 1,
                    expected: &self.identity,
                },
                source_id: &self.source_id,
                requested: None,
                base: None,
                observed: resolved.observed,
                now: NOW,
                admission,
                weight: self.identity.threads,
            },
            RetranscriptionPorts {
                store: &self.store,
                audio: &self.audio,
                recognizer: &self.recognizer,
                cancellation: &flag,
                timer: &self.timer,
                classify,
                progress,
                publication: crate::Publication::AtTheSeal,
                stopwatch: &crate::StoppedStopwatch,
                seed: None,
            },
            &mut guard,
        )
        .await)
    }
}

/// X-07: an attempt reserves the recognizer's threads, not one slot; a
/// bounded wait polls with jittered backoff, says once that it waits,
/// reports the time it waited and then runs.
#[tokio::test]
async fn a_bounded_admission_wait_polls_until_the_capacity_frees() -> TestResult {
    let harness = Harness::new()?;
    // Each round asks twice: the attempt, and the one more once no queued
    // work is found to hold the capacity (the window of ADR 0033 section 6).
    harness.store.with(|shared| shared.busy_admissions = 6)?;
    let waits = WaitRecorder::default();
    let budget = AdmissionBudget::new(Duration::from_secs(5))?;
    let committed = harness
        .run_admitted(AdmissionWait::Bounded(budget), &waits)
        .await??;
    assert_eq!(committed.revision.number(), 1);
    // Full jitter at one half: 25, 50 and 100 ms below 50, 100 and 200 ms.
    let polls = vec![
        Duration::from_millis(25),
        Duration::from_millis(50),
        Duration::from_millis(100),
    ];
    assert_eq!(harness.timer.sleeps(), polls);
    assert_eq!(committed.report.admission_wait, Duration::from_millis(175));
    assert_eq!(waits.0.load(Ordering::SeqCst), 1);
    assert_eq!(
        harness
            .store
            .with(|shared| shared.admitted_weights.clone())?,
        vec![4; 7]
    );
    Ok(())
}

/// Q21: an attempt reserves the run's admission weight, not its recognizer
/// threads. A recognition on a desktop root runs the machine's threads (six
/// on six cores) and reserves at most its share of the root's four units.
#[tokio::test]
async fn an_attempt_reserves_the_runs_weight_not_its_threads() -> TestResult {
    let harness = Harness::new()?;
    let resolved = harness.resolve(None)?;
    let weight = NonZeroU16::new(3).ok_or("zero")?;
    assert_ne!(weight, harness.identity.threads);
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let mut guard = CountingGuard::default();
    let committed = run_retranscription(
        RetranscriptionRun {
            spec: &resolved.spec,
            operation_id: None,
            transcribe: TranscribeRangeRequest {
                source_segment: &harness.source,
                range: resolved.replaced,
                plan: ChunkPlan::R0,
                audio_stream: 1,
                expected: &harness.identity,
            },
            source_id: &harness.source_id,
            requested: None,
            base: None,
            observed: resolved.observed,
            now: NOW,
            admission: AdmissionWait::Immediate,
            weight,
        },
        RetranscriptionPorts {
            store: &harness.store,
            audio: &harness.audio,
            recognizer: &harness.recognizer,
            cancellation: &never,
            timer: &harness.timer,
            classify,
            progress: &NoProgress,
            publication: crate::Publication::AtTheSeal,
            stopwatch: &crate::StoppedStopwatch,
            seed: None,
        },
        &mut guard,
    )
    .await?;
    assert_eq!(committed.revision.number(), 1);
    assert_eq!(
        harness
            .store
            .with(|shared| shared.admitted_weights.clone())?,
        vec![3]
    );
    Ok(())
}

/// ADR 0033 section 6: queued work takes capacity only while nobody waits for
/// it, gives it back at the next chunk boundary when someone does, takes it
/// back once nobody does, and commits what an ordinary run commits.
#[tokio::test]
async fn a_queued_run_yields_its_capacity_at_a_chunk_boundary() -> TestResult {
    let harness = Harness::new()?;
    // Someone waits when the run first asks, and again before its second
    // chunk, for two polls.
    harness.store.with(|shared| {
        shared.others_waiting = [true, false, true, true, false].into();
    })?;
    let waits = WaitRecorder::default();
    let queued = harness
        .run_admitted(AdmissionWait::Queued, &waits)
        .await??;
    let (admitted, asked) = harness
        .store
        .with(|shared| (shared.queued_admissions, shared.waiting_asked))?;
    // Taken once at the start and once after the yield.
    assert_eq!(admitted, 2);
    // Once at the start (twice: busy, then free), and before each of the
    // other chunks, with two polls inside the yield.
    assert!(asked >= 6, "asked {asked} times");
    assert_eq!(
        harness.timer.sleeps(),
        vec![vsift_domain::QUEUED_ADMISSION_POLL; 3]
    );
    // The same revision an ordinary run commits.
    let ordinary = Harness::new()?;
    let committed = ordinary
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await??;
    assert_eq!(queued.revision, committed.revision);
    Ok(())
}

/// Counts the waits for queued work a run announces, apart from the others.
#[derive(Default)]
struct QueuedWaitRecorder {
    queued: AtomicUsize,
    capacity: AtomicUsize,
}

impl ProgressSink for QueuedWaitRecorder {
    fn report(&self, _update: ProgressUpdate) {}

    fn admission_waiting(&self, _weight: NonZeroU16) {
        self.capacity.fetch_add(1, Ordering::SeqCst);
    }

    fn queued_work_waiting(&self, weight: NonZeroU16) {
        assert_eq!(weight.get(), 4, "the recognizer's threads");
        self.queued.fetch_add(1, Ordering::SeqCst);
    }
}

/// ADR 0033 section 6: an ordinary run that finds the capacity held by queued
/// work demands it, says once that it waits for queued work, polls on its own
/// timer until the capacity is given back, counts the wait and commits.
#[tokio::test]
async fn an_ordinary_run_says_it_waits_for_queued_work() -> TestResult {
    let harness = Harness::new()?;
    harness.store.with(|shared| {
        // Busy at first and for two polls; queued work holds it throughout.
        shared.busy_admissions = 3;
        shared.queued_holds = [true, true, true].into();
    })?;
    let waits = QueuedWaitRecorder::default();
    let committed = harness
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await??;
    assert_eq!(committed.revision.number(), 1);
    assert_eq!(
        harness.timer.sleeps(),
        vec![vsift_domain::QUEUED_YIELD_POLL; 3]
    );
    assert_eq!(
        committed.report.admission_wait,
        vsift_domain::QUEUED_YIELD_POLL * 3
    );
    assert_eq!(waits.queued.load(Ordering::SeqCst), 1);
    assert_eq!(waits.capacity.load(Ordering::SeqCst), 0);
    assert_eq!(harness.store.with(|shared| shared.demands)?, 1);
    Ok(())
}

/// ADR 0033 section 6, the window at the first look: the capacity is found
/// taken, and queued work gives it back before the run is told who held it
/// (the script: the first admission is busy, no queued work is found). The run
/// asks for the capacity once more and is admitted at once, with no wait and
/// no retry. Before the fix it was refused and left to the retry policy's
/// 100 ms backoff.
#[tokio::test]
async fn queued_work_that_yielded_before_the_first_look_admits_the_run_at_once() -> TestResult {
    let harness = Harness::new()?;
    harness.store.with(|shared| shared.busy_admissions = 1)?;
    let waits = QueuedWaitRecorder::default();
    let committed = harness
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await??;
    assert_eq!(committed.revision.number(), 1);
    assert_eq!(harness.timer.sleeps(), Vec::<Duration>::new());
    assert_eq!(committed.report.admission_wait, Duration::ZERO);
    assert_eq!(
        harness.store.with(|shared| shared.admitted_weights.len())?,
        2
    );
    assert_eq!(waits.queued.load(Ordering::SeqCst), 0);
    Ok(())
}

/// The same window inside the wait: queued work holds when the run first
/// asks and demands the capacity, a poll finds it taken, and queued work has
/// given it back by the time the run is told who holds it. The run asks once
/// more and is admitted after the one poll. Before the fix it was refused and
/// left to the retry policy's 100 ms backoff.
#[tokio::test]
async fn queued_work_that_yielded_after_a_poll_admits_the_run_at_once() -> TestResult {
    let harness = Harness::new()?;
    harness.store.with(|shared| {
        // The first admission and the poll's are busy, the one more is not.
        shared.busy_admissions = 2;
        // Queued work holds at the demand, and has gone at the look after the poll.
        shared.queued_holds = [true, false].into();
    })?;
    let waits = QueuedWaitRecorder::default();
    let committed = harness
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await??;
    assert_eq!(committed.revision.number(), 1);
    assert_eq!(
        harness.timer.sleeps(),
        vec![vsift_domain::QUEUED_YIELD_POLL]
    );
    assert_eq!(
        committed.report.admission_wait,
        vsift_domain::QUEUED_YIELD_POLL
    );
    assert_eq!(
        harness.store.with(|shared| shared.admitted_weights.len())?,
        3
    );
    assert_eq!(waits.queued.load(Ordering::SeqCst), 1);
    Ok(())
}

/// ADR 0033 section 6: the wait for queued work lasts at most
/// `QUEUED_YIELD_WAIT` over the whole run, its retries included, and is
/// announced once; then the run is refused as for any contention.
#[tokio::test]
async fn a_wait_for_queued_work_is_bounded_over_the_whole_run() -> TestResult {
    let harness = Harness::new()?;
    let polls =
        vsift_domain::QUEUED_YIELD_WAIT.as_millis() / vsift_domain::QUEUED_YIELD_POLL.as_millis();
    let polls = usize::try_from(polls)?;
    harness.store.with(|shared| {
        shared.busy_admissions = u32::MAX;
        shared.queued_holds = std::iter::repeat_n(true, polls * 2).collect();
    })?;
    let waits = QueuedWaitRecorder::default();
    let outcome = harness
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await?;
    assert_eq!(
        outcome,
        Err(JobRunError::Storage(SessionStorageError::Busy))
    );
    let sleeps = harness.timer.sleeps();
    let queued_polls = sleeps
        .iter()
        .filter(|sleep| **sleep == vsift_domain::QUEUED_YIELD_POLL)
        .count();
    assert_eq!(queued_polls, polls);
    // Then P10's two retries, which wait no more for queued work.
    assert_eq!(
        sleeps[polls..],
        [Duration::from_millis(100), Duration::from_millis(200)]
    );
    assert_eq!(waits.queued.load(Ordering::SeqCst), 1);
    assert_eq!(harness.store.with(|shared| shared.demands)?, 1);
    Ok(())
}

/// ADR 0033 section 6, the note of 2026-12-22: a demand that is not recorded
/// does not refuse the run. It says that it waits, asks again at each poll and,
/// once a demand is recorded, asks no more; it commits when the capacity is
/// given back. Before the correction it was refused at once.
#[tokio::test]
async fn a_demand_that_is_not_recorded_is_asked_for_again() -> TestResult {
    let harness = Harness::new()?;
    harness.store.with(|shared| {
        // Busy at first and for four polls; queued work holds it throughout.
        shared.busy_admissions = 5;
        shared.queued_holds = [true; 5].into();
        // The first demand and the first poll's meet the queued work's look.
        shared.unrecorded_demands = 2;
    })?;
    let waits = QueuedWaitRecorder::default();
    let committed = harness
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await??;
    assert_eq!(committed.revision.number(), 1);
    assert_eq!(
        harness.timer.sleeps(),
        vec![vsift_domain::QUEUED_YIELD_POLL; 5]
    );
    assert_eq!(waits.queued.load(Ordering::SeqCst), 1);
    assert_eq!(harness.store.with(|shared| shared.demands)?, 1);
    assert_eq!(harness.store.with(|shared| shared.queued_holds.len())?, 0);
    Ok(())
}

/// The window of `queued_work_that_yielded_after_a_poll_admits_the_run_at_once`
/// with a demand that was not recorded: queued work is found gone when the run
/// asks again, so it asks for the capacity once more and is admitted.
#[tokio::test]
async fn queued_work_gone_when_the_demand_is_asked_for_again_admits_the_run() -> TestResult {
    let harness = Harness::new()?;
    harness.store.with(|shared| {
        shared.busy_admissions = 2;
        shared.queued_holds = [true, false].into();
        shared.unrecorded_demands = 1;
    })?;
    let waits = QueuedWaitRecorder::default();
    let committed = harness
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await??;
    assert_eq!(committed.revision.number(), 1);
    assert_eq!(
        harness.timer.sleeps(),
        vec![vsift_domain::QUEUED_YIELD_POLL]
    );
    assert_eq!(harness.store.with(|shared| shared.demands)?, 0);
    Ok(())
}

/// A demand that is never recorded (its file cannot be opened, say) waits
/// within the same limit as any other, and is then refused as busy.
#[tokio::test]
async fn a_demand_that_is_never_recorded_waits_within_the_same_limit() -> TestResult {
    let harness = Harness::new()?;
    let polls =
        vsift_domain::QUEUED_YIELD_WAIT.as_millis() / vsift_domain::QUEUED_YIELD_POLL.as_millis();
    let polls = usize::try_from(polls)?;
    harness.store.with(|shared| {
        shared.busy_admissions = u32::MAX;
        shared.queued_holds = std::iter::repeat_n(true, polls * 2).collect();
        shared.unrecorded_demands = u32::MAX;
    })?;
    let waits = QueuedWaitRecorder::default();
    let outcome = harness
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await?;
    assert_eq!(
        outcome,
        Err(JobRunError::Storage(SessionStorageError::Busy))
    );
    let queued_polls = harness
        .timer
        .sleeps()
        .iter()
        .filter(|sleep| **sleep == vsift_domain::QUEUED_YIELD_POLL)
        .count();
    assert_eq!(queued_polls, polls);
    assert_eq!(waits.queued.load(Ordering::SeqCst), 1);
    assert_eq!(harness.store.with(|shared| shared.demands)?, 0);
    Ok(())
}

/// ADR 0033 section 6: capacity that is busy while no queued work holds it is
/// refused at once, as before, without a demand or a wait.
#[tokio::test]
async fn busy_capacity_without_queued_work_is_not_waited_for() -> TestResult {
    let harness = Harness::new()?;
    harness
        .store
        .with(|shared| shared.busy_admissions = u32::MAX)?;
    let waits = QueuedWaitRecorder::default();
    let outcome = harness
        .run_admitted(AdmissionWait::Immediate, &waits)
        .await?;
    assert_eq!(
        outcome,
        Err(JobRunError::Storage(SessionStorageError::Busy))
    );
    assert_eq!(waits.queued.load(Ordering::SeqCst), 0);
    assert_eq!(harness.store.with(|shared| shared.demands)?, 0);
    Ok(())
}

/// X-07: a bounded wait never waits longer than its budget; then it
/// answers busy with a retry hint, leaves the job resumable and is not
/// retried automatically (the budget is spent).
#[tokio::test]
async fn admission_wait_is_bounded_then_busy() -> TestResult {
    let harness = Harness::new()?;
    harness
        .store
        .with(|shared| shared.busy_admissions = u32::MAX)?;
    let budget = AdmissionBudget::new(Duration::from_millis(900))?;
    let resolved = harness.resolve(None)?;
    let outcome = harness
        .run_admitted(AdmissionWait::Bounded(budget), &NoProgress)
        .await?;
    assert_eq!(
        outcome,
        Err(JobRunError::AdmissionBusy {
            job: resolved.spec.job_id.clone(),
            retry_after: Duration::from_secs(2),
        })
    );
    let slept: Duration = harness.timer.sleeps().iter().sum();
    assert_eq!(slept, budget.duration());
    let record = harness.record(&resolved.spec.job_id)?;
    assert_eq!(record.state, JobState::Interrupted);
    Ok(())
}

/// An immediate wait keeps P10's behaviour: contention is retried at most
/// twice by the retry policy, never polled.
#[tokio::test]
async fn an_immediate_admission_keeps_the_bounded_retries() -> TestResult {
    let harness = Harness::new()?;
    harness
        .store
        .with(|shared| shared.busy_admissions = u32::MAX)?;
    let outcome = harness
        .run_admitted(AdmissionWait::Immediate, &NoProgress)
        .await?;
    assert_eq!(
        outcome,
        Err(JobRunError::Storage(SessionStorageError::Busy))
    );
    assert_eq!(
        harness.timer.sleeps(),
        vec![Duration::from_millis(100), Duration::from_millis(200)]
    );
    Ok(())
}

// ---------------------------------------------------------------- X-09 retries

/// X-09: busy admission and a busy writer are retried at most twice with
/// jittered backoff; a third busy leaves the job resumable.
#[tokio::test]
async fn busy_contention_is_retried_twice_then_left_resumable() -> TestResult {
    let harness = Harness::new()?;
    harness.store.with(|shared| {
        // The attempt and the one more it makes (ADR 0033 section 6) are both
        // busy, so the first attempt is refused and retried.
        shared.busy_admissions = 2;
        shared
            .publish_faults
            .push_back(PublishFault::Refuses(SessionStorageError::Busy));
    })?;
    let committed = harness.request(None, None).await??;
    assert_eq!(committed.revision.number(), 1);
    assert_eq!(
        harness.timer.sleeps(),
        vec![Duration::from_millis(100), Duration::from_millis(200)]
    );

    let other = Harness::new()?;
    other.store.with(|shared| {
        for _ in 0..3 {
            shared
                .publish_faults
                .push_back(PublishFault::Refuses(SessionStorageError::Busy));
        }
    })?;
    let resolved = other.resolve(None)?;
    let busy = other.run(&resolved, None).await;
    assert_eq!(busy, Err(JobRunError::Storage(SessionStorageError::Busy)));
    assert_eq!(other.timer.sleeps().len(), 2);
    let record = other.record(&resolved.spec.job_id)?;
    assert_eq!(record.state, JobState::Interrupted);
    assert_eq!(other.checkpoints(&resolved.spec.job_id)?, 5);
    // The next request resumes from every checkpoint and commits.
    let recognised = other.recognizer.calls.load(Ordering::SeqCst);
    let resumed = other.run(&resolved, None).await?;
    assert_eq!(resumed.report.chunks_reused, 5);
    assert_eq!(other.recognizer.calls.load(Ordering::SeqCst), recognised);
    Ok(())
}

/// X-09: a generation moved by a renewal is followed: the commit is retried
/// against the new head instead of failing after all the work.
#[tokio::test]
async fn a_renewal_during_the_run_is_followed_not_reported_busy() -> TestResult {
    let harness = Harness::new()?;
    harness
        .store
        .with(|shared| shared.publish_faults.push_back(PublishFault::RenewedFirst))?;
    let committed = harness.request(None, None).await??;
    assert_eq!(harness.generation()?, 2);
    assert_eq!(committed.revision.number(), 1);
    assert_eq!(harness.publishes()?, 2);
    Ok(())
}

/// A deterministic failure at one chunk poisons the job on its third
/// occurrence: it fails for good and cannot be resumed.
#[tokio::test]
async fn three_identical_failures_at_one_chunk_poison_the_job() -> TestResult {
    let harness = Harness::new()?;
    harness
        .recognizer
        .fault_at(1, Fault::Fails(SpeechRecognitionError::Deadline));
    let resolved = harness.resolve(None)?;
    for attempt in 1..=3 {
        let failure = harness.run(&resolved, None).await;
        assert!(
            matches!(failure, Err(JobRunError::Asr { failure, .. })
                if failure.chunk == Some(1) && failure.failure.stage == AsrStage::Recognition),
            "attempt {attempt}: {failure:?}"
        );
    }
    let record = harness.record(&resolved.spec.job_id)?;
    assert_eq!(record.state, JobState::Failed);
    assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 0);
    let refused = super::resumable_request(&harness.store, &session()?, &resolved.spec.job_id, NOW);
    assert_eq!(
        refused,
        Err(JobRunError::NotResumable {
            job: resolved.spec.job_id.clone(),
            state: JobState::Failed
        })
    );
    // Rerunning the same command restarts the job in a new epoch.
    harness.recognizer.clear();
    let restarted = harness.run(&resolved, None).await?;
    assert!(!restarted.report.resumed);
    assert_eq!(harness.record(&resolved.spec.job_id)?.epoch, 1);
    Ok(())
}

/// #353: a chunk whose answer is unusable is a recorded gap of the committed
/// revision. A run interrupted after it resumes from its checkpoints without
/// asking the recognizer about it again, and commits the revision an
/// uninterrupted run commits, the gap included.
#[tokio::test]
async fn an_unusable_chunk_resumes_as_a_gap_without_being_asked_again() -> TestResult {
    let control = {
        let harness = Harness::new()?;
        harness.recognizer.fault_at(1, Fault::Garbage);
        harness.request(None, None).await??
    };
    let outcomes: Vec<_> = {
        let vsift_domain::TranscriptProvenance::LocalAsr(run) = control.revision.provenance()
        else {
            return Err("not a local-ASR revision".into());
        };
        run.chunks()
            .iter()
            .map(vsift_domain::AsrChunkRecord::outcome)
            .collect()
    };
    assert!(matches!(
        outcomes.as_slice(),
        [
            vsift_domain::AsrChunkOutcome::Transcribed { .. },
            vsift_domain::AsrChunkOutcome::Unusable { .. },
            vsift_domain::AsrChunkOutcome::Transcribed { .. },
            vsift_domain::AsrChunkOutcome::Transcribed { .. },
            vsift_domain::AsrChunkOutcome::Transcribed { .. },
        ]
    ));
    assert_eq!(
        control
            .revision
            .warnings()
            .as_slice()
            .iter()
            .map(|warning| (warning.kind(), warning.count(), warning.first_cue()))
            .collect::<Vec<_>>(),
        [(
            vsift_domain::TranscriptWarningKind::ProviderChunksRejected,
            1,
            2
        )]
    );

    // The same run, interrupted at chunk 3 after chunks 0 to 2 were stored.
    let harness = Harness::new()?;
    harness.recognizer.fault_at(1, Fault::Garbage);
    harness
        .recognizer
        .fault_at(3, Fault::Fails(SpeechRecognitionError::Deadline));
    let resolved = harness.resolve(None)?;
    assert!(harness.run(&resolved, None).await.is_err());
    assert_eq!(
        harness.record(&resolved.spec.job_id)?.state,
        JobState::Interrupted
    );
    assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 3);
    // The recognizer would now hear chunk 1 as speech. It is not asked.
    harness.recognizer.clear();
    let recognised = harness.recognizer.calls.load(Ordering::SeqCst);
    let resumed = harness.run(&resolved, None).await?;
    assert_eq!(resumed.report.chunks_reused, 3);
    assert_eq!(resumed.report.checkpoints_discarded, 0);
    assert_eq!(
        harness.recognizer.calls.load(Ordering::SeqCst) - recognised,
        2
    );
    assert_eq!(resumed.revision, control.revision);
    assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 0);
    Ok(())
}

/// #274 on the job path that `transcript retranscribe` and a worker's
/// `retranscribe` step both take: the first five seconds of a clip are one
/// chunk, and the recogniser ends its only segment two seconds past that
/// chunk's audio. The job commits the segment cut at the range's end (marked
/// as cut, the provider's end kept) instead of failing as malformed output, and
/// a resume over the stored checkpoint validates the same answer the same way
/// without asking the recogniser again.
#[tokio::test]
async fn a_range_cut_mid_speech_commits_its_overrunning_segment_cut_at_the_range_end() -> TestResult
{
    let harness = Harness::new()?;
    harness.recognizer.fault_at(0, Fault::Overruns);
    let cut = range(0, 5 * SECOND)?;
    let resolved = harness.resolve(Some(cut))?;
    let committed = harness.run(&resolved, None).await?;
    assert_eq!(harness.recognizer.calls.load(Ordering::SeqCst), 1);
    let segments = committed.revision.segments();
    assert_eq!(segments.len(), 1);
    let segment = segments.first().ok_or("no segment")?;
    assert_eq!(segment.range().end(), cut.end());
    assert!(segment.range().start() < cut.end());
    assert!(matches!(
        segment.origin(),
        vsift_domain::SegmentOrigin::Asr {
            chunk: 0,
            provider_end,
            trimmed: vsift_domain::ProviderEndTrim::TrimmedToAudioEnd,
            ..
        } if provider_end == ChunkTime::from_micros(7 * SECOND)
    ));
    assert!(
        committed.revision.warnings().as_slice().iter().any(
            |warning| warning.kind() == vsift_domain::TranscriptWarningKind::ProviderEndTrimmed
        )
    );

    // The same chunk taken from its checkpoint is judged by the same rule.
    let harness = Harness::new()?;
    harness.recognizer.fault_at(0, Fault::Overruns);
    let resolved = harness.resolve(Some(cut))?;
    let (owner, _) = harness.store.open_or_create(&resolved.spec, NOW)?;
    let request = TranscribeRangeRequest {
        source_segment: &harness.source,
        range: cut,
        plan: ChunkPlan::R0,
        audio_stream: 1,
        expected: &harness.identity,
    };
    let scope = CheckpointScope {
        checkpoints: &owner,
        key: &resolved.spec.recognition_key,
        progress: &NoProgress,
        observer: &crate::NoObserver,
        stopwatch: &crate::StoppedStopwatch,
        seed: None,
        gate: None,
    };
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let (fresh, _) =
        transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
            .await?;
    let asked = harness.recognizer.calls.load(Ordering::SeqCst);
    let (resumed, used) =
        transcribe_range_checkpointed(request, scope, &harness.audio, &harness.recognizer, &never)
            .await?;
    assert_eq!(used.reused, 1);
    assert_eq!(used.discarded, 0);
    assert_eq!(harness.recognizer.calls.load(Ordering::SeqCst), asked);
    assert_eq!(resumed, fresh);
    assert_eq!(
        resumed
            .segments
            .iter()
            .map(|merged| merged.segment.range().end())
            .collect::<Vec<_>>(),
        [cut.end()]
    );
    Ok(())
}

/// Runs a whole-file job in which the model is swapped while chunk 1 is
/// recognised, and returns the harness, the job and the failure (#361).
async fn a_run_with_the_model_swapped_at_chunk_one(
    swapped_model: SwappedModel,
) -> Built<(Harness, Resolved, JobRunError)> {
    let mut harness = Harness::new()?;
    harness.recognizer.swapped_model = swapped_model;
    harness.recognizer.fault_at(1, Fault::SwapsModel);
    let resolved = harness.resolve(None)?;
    let failure = harness
        .run(&resolved, None)
        .await
        .err()
        .ok_or("a run whose model was swapped committed")?;
    Ok((harness, resolved, failure))
}

/// #361: the run stops at the first answer the swapped model gave, as
/// `model_changed`, leaves the job resumable and keeps only the checkpoint of
/// the chunk the original model answered.
fn assert_stopped_at_the_swap(
    harness: &Harness,
    resolved: &Resolved,
    failure: &JobRunError,
) -> TestResult {
    assert!(
        matches!(
            failure,
            JobRunError::Asr { failure, .. }
                if failure.failure.stage == AsrStage::RecognizerIdentity
                    && failure.failure.reason == AsrFailureReason::ModelChanged
        ),
        "{failure:?}"
    );
    assert_eq!(
        harness.record(&resolved.spec.job_id)?.state,
        JobState::Interrupted
    );
    assert_eq!(harness.recognizer.calls.load(Ordering::SeqCst), 2);
    assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 1);
    Ok(())
}

/// #361, the text: a model swapped during a run and put back before the
/// resume. Before, the run went on to its last chunk storing the other
/// model's words under the original model's recognition key, and the resume
/// committed them under the original model's provenance. Now the swap ends the
/// run at the answer it gave, that answer is not stored, and the resume
/// recognises the rest with the original model: the revision is the one an
/// undisturbed run commits.
#[tokio::test]
async fn a_model_swapped_and_put_back_lends_no_text_to_the_resumed_job() -> TestResult {
    let control = Harness::new()?.request(None, None).await??;
    let (harness, resolved, failure) =
        a_run_with_the_model_swapped_at_chunk_one(SwappedModel::OtherWords).await?;
    assert_stopped_at_the_swap(&harness, &resolved, &failure)?;

    harness.recognizer.clear();
    harness.recognizer.restore_model();
    let resumed = harness.run(&resolved, None).await?;
    assert_eq!(resumed.report.chunks_reused, 1);
    assert!(
        resumed
            .revision
            .segments()
            .iter()
            .all(|segment| !segment.text().text().contains("other model"))
    );
    assert_eq!(resumed.revision, control.revision);
    Ok(())
}

/// #361, the verdict (new in 0.2.1 with the `unusable` checkpoint): a swapped
/// model that answers with garbage. Before, its `unusable` verdicts were
/// stored under the original model's key, and the resume with the original
/// model put back failed the job on them. Now none is stored, and the resume
/// commits the undisturbed revision.
#[tokio::test]
async fn a_model_swapped_and_put_back_lends_no_unusable_verdict_to_the_resumed_job() -> TestResult {
    let control = Harness::new()?.request(None, None).await??;
    let (harness, resolved, failure) =
        a_run_with_the_model_swapped_at_chunk_one(SwappedModel::Garbage).await?;
    assert_stopped_at_the_swap(&harness, &resolved, &failure)?;

    harness.recognizer.clear();
    harness.recognizer.restore_model();
    let resumed = harness.run(&resolved, None).await?;
    assert_eq!(resumed.report.chunks_reused, 1);
    assert_eq!(resumed.revision, control.revision);
    assert_eq!(
        harness.record(&resolved.spec.job_id)?.state,
        JobState::Succeeded
    );
    Ok(())
}

/// #353: when most chunks are unusable the job fails at once and says so. It is
/// not left resumable, because a resume reads the same verdicts from its
/// checkpoints and can only fail again; before, it stayed resumable until the
/// poison rule's third failure. Nothing is committed, and the same request run
/// again starts the job anew.
#[tokio::test]
async fn most_chunks_unusable_end_the_job_at_the_first_failure() -> TestResult {
    let harness = Harness::new()?;
    for chunk in 0..3 {
        harness.recognizer.fault_at(chunk, Fault::Garbage);
    }
    let resolved = harness.resolve(None)?;
    let failure = harness.run(&resolved, None).await;
    let Err(JobRunError::Asr { failure, .. }) = failure else {
        return Err(format!("not a recognition failure: {failure:?}").into());
    };
    let AsrFailureReason::MalformedOutput(unusable) = failure.failure.reason else {
        return Err("not the unusable-chunks failure".into());
    };
    // Judged after the third of five chunks: three unusable of at most five.
    assert_eq!(
        (unusable.unusable, unusable.answered, unusable.planned),
        (3, 3, 5)
    );
    assert_eq!(unusable.first.index, 0);
    assert_eq!(unusable.first.window, range(0, 30 * SECOND)?);
    assert_eq!(failure.chunk, Some(0));
    assert_eq!(failure.failure.stage, AsrStage::OutputValidation);

    let record = harness.record(&resolved.spec.job_id)?;
    assert_eq!(record.state, JobState::Failed);
    assert_eq!(record.attempt, 1);
    assert_eq!(
        record.failures,
        [vsift_domain::AttemptFailure {
            chunk: Some(0),
            code: FailureCode::MissingCapability,
        }]
    );
    assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 0);
    assert_eq!(harness.publishes()?, 0);
    let refused = super::resumable_request(&harness.store, &session()?, &resolved.spec.job_id, NOW);
    assert_eq!(
        refused,
        Err(JobRunError::NotResumable {
            job: resolved.spec.job_id.clone(),
            state: JobState::Failed
        })
    );
    // `job status` therefore says it failed, not that it can be resumed.
    let resumability = super::Resumability::of(JobState::Failed, JobLiveness::Unowned, true, 1);
    assert!(!resumability.resumable());

    // The same request, run again, starts a new epoch from nothing.
    harness.recognizer.clear();
    let restarted = harness.run(&resolved, None).await?;
    assert!(!restarted.report.resumed);
    assert_eq!(harness.record(&resolved.spec.job_id)?.epoch, 1);
    Ok(())
}

/// A failure that can be resumed stays resumable: only the failure that can
/// only repeat ends the job at once.
#[tokio::test]
async fn an_unusable_chunk_that_does_not_end_the_run_leaves_a_later_failure_resumable() -> TestResult
{
    let harness = Harness::new()?;
    harness.recognizer.fault_at(0, Fault::Garbage);
    harness
        .recognizer
        .fault_at(2, Fault::Fails(SpeechRecognitionError::Deadline));
    let resolved = harness.resolve(None)?;
    assert!(harness.run(&resolved, None).await.is_err());
    let record = harness.record(&resolved.spec.job_id)?;
    assert_eq!(record.state, JobState::Interrupted);
    assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 2);
    Ok(())
}

/// A provider that fails after the caller cancelled (on Windows a console
/// Ctrl-C reaches the provider too) is recorded as the cancellation: the
/// job stays interrupted and resumable, the failure never counts towards
/// poisoning its chunk, and the caller is told `CANCELLED`.
#[tokio::test]
async fn a_failure_after_the_callers_cancellation_is_the_cancellation() -> TestResult {
    let harness = Harness::new()?;
    harness
        .recognizer
        .fault_at(1, Fault::RaisesAndFails(SpeechRecognitionError::Io));
    let resolved = harness.resolve(None)?;
    for attempt in 1..=3 {
        harness.recognizer.flag.store(false, Ordering::SeqCst);
        let failure = harness.run(&resolved, None).await;
        assert!(
            matches!(&failure, Err(JobRunError::Asr { failure, .. })
                if failure.chunk == Some(1)
                    && failure.failure.reason == AsrFailureReason::Cancelled),
            "attempt {attempt}: {failure:?}"
        );
        let record = harness.record(&resolved.spec.job_id)?;
        assert_eq!(record.state, JobState::Interrupted, "attempt {attempt}");
        assert!(
            record
                .failures
                .iter()
                .all(|failure| failure.code == FailureCode::Cancelled)
        );
    }
    assert_eq!(harness.publishes()?, 0);
    assert_eq!(harness.checkpoints(&resolved.spec.job_id)?, 1);

    harness.recognizer.clear();
    harness.recognizer.flag.store(false, Ordering::SeqCst);
    let resumed = harness.run(&resolved, None).await?;
    assert!(resumed.report.resumed);
    assert_eq!(resumed.report.chunks_reused, 1);
    Ok(())
}

// ---------------------------------------------------------------- rebase

/// Another revision committed during the run: re-widening the request over
/// it gives the same range, so the result is spliced onto the new newest
/// revision; a different range fails the job as superseded.
#[tokio::test]
async fn a_superseded_base_is_respliced_or_the_job_fails() -> TestResult {
    let harness = Harness::new()?;
    let first = harness.request(None, None).await??.revision;
    // The request resolves against revision 1...
    let resolved = harness.resolve(Some(range(90 * SECOND, 100 * SECOND)?))?;
    // ...then another run commits revision 2 over a range elsewhere.
    let second = harness
        .request(Some(range(10 * SECOND, 12 * SECOND)?), None)
        .await??
        .revision;
    assert_eq!(second.supersedes(), Some(first.id()));
    let spliced = harness.run(&resolved, None).await?;
    assert_eq!(spliced.revision.number(), 3);
    assert_eq!(spliced.revision.supersedes(), Some(second.id()));

    // A request whose widened range changes under the new newest revision:
    // it resolves to the whole 10-12 s segment of revision 1, then revision 2
    // replaces 9-12 s with a segment ending at 11 s, which the request no
    // longer cuts.
    let harness = Harness::new()?;
    harness.request(None, None).await??;
    let resolved = harness.resolve(Some(range(11 * SECOND, 11 * SECOND + 1)?))?;
    assert_eq!(resolved.replaced, range(10 * SECOND, 12 * SECOND)?);
    harness
        .request(Some(range(9 * SECOND, 10 * SECOND + SECOND / 2)?), None)
        .await??;
    let replaced_before = resolved.replaced;
    let now = crate::retranscription_range(
        harness.store.head(&session()?, NOW)?.newest.as_ref(),
        resolved.requested,
        harness.source.range(),
    );
    if now == replaced_before {
        return Err("the second revision did not change the widened range".into());
    }
    let superseded = harness.run(&resolved, None).await;
    assert_eq!(
        superseded,
        Err(JobRunError::Superseded {
            job: resolved.spec.job_id.clone()
        })
    );
    assert_eq!(
        harness.record(&resolved.spec.job_id)?.state,
        JobState::Failed
    );
    Ok(())
}

// ---------------------------------------------------------------- cancellation

/// X-06 ordering: a cancellation requested through the job while it runs
/// wins before the commit: no generation, the job is cancelled and its
/// checkpoints are gone. A repeated cancel is idempotent.
#[tokio::test]
async fn a_cancel_requested_during_the_run_wins_before_the_commit() -> TestResult {
    let harness = Harness::new()?;
    let resolved = harness.resolve(None)?;
    let job = resolved.spec.job_id.clone();
    // The recognizer asks for cancellation through the store while chunk 1
    // runs, as `job cancel` from another process would.
    let store = harness.store.clone();
    let requester = session()?;
    let cancelling = {
        let job = job.clone();
        move || -> Result<CancelRequest, JobStoreError> {
            store.request_cancel(&requester, &job, NOW)
        }
    };
    harness.recognizer.fault_at(1, Fault::Raises);
    // The flag the recognizer raises is not the caller's here: the run must
    // stop because of the job request alone.
    let (filing, watcher) = CancelFiling::watch(&harness.recognizer.flag, cancelling);
    let never = Flag(Arc::new(AtomicBool::new(false)));
    let mut guard = CountingGuard::default();
    // The slow store waits at chunk 2 until the request has reached the record.
    let outcome = run_retranscription(
        RetranscriptionRun {
            spec: &resolved.spec,
            operation_id: None,
            transcribe: TranscribeRangeRequest {
                source_segment: &harness.source,
                range: resolved.replaced,
                plan: ChunkPlan::R0,
                audio_stream: 1,
                expected: &harness.identity,
            },
            source_id: &harness.source_id,
            requested: None,
            base: None,
            observed: resolved.observed,
            now: NOW,
            admission: AdmissionWait::Immediate,
            weight: harness.identity.threads,
        },
        RetranscriptionPorts {
            store: &SlowStore(&harness.store, filing),
            audio: &harness.audio,
            recognizer: &harness.recognizer,
            cancellation: &never,
            timer: &harness.timer,
            classify,
            progress: &NoProgress,
            publication: crate::Publication::AtTheSeal,
            stopwatch: &crate::StoppedStopwatch,
            seed: None,
        },
        &mut guard,
    )
    .await;
    let filed = watcher.join().map_err(|_| "watcher panicked")??;
    assert_eq!(filed, CancelRequest::Requested);
    assert_eq!(outcome, Err(JobRunError::Cancelled { job: job.clone() }));
    assert_eq!(harness.generation()?, 0);
    assert_eq!(harness.record(&job)?.state, JobState::Cancelled);
    assert_eq!(harness.checkpoints(&job)?, 0);
    assert_eq!(
        cancel_job(&harness.store, &session()?, &job, NOW)?,
        CancelOutcome::AlreadyEnded(JobState::Cancelled)
    );
    Ok(())
}

/// The `job cancel` a watcher thread files, as another process would, once
/// the recognizer raises its flag, and the signal that it has been filed.
#[derive(Clone)]
struct CancelFiling {
    raised: Arc<AtomicBool>,
    filed: Arc<AtomicBool>,
}

impl CancelFiling {
    /// Starts the watcher. It says it has filed only after the request has
    /// returned, so a run that waits for that signal sees the request in the
    /// record. It says so whether the request succeeded or failed, so a wait
    /// for it always ends.
    fn watch(
        raised: &Arc<AtomicBool>,
        cancelling: impl FnOnce() -> Result<CancelRequest, JobStoreError> + Send + 'static,
    ) -> (
        Self,
        std::thread::JoinHandle<Result<CancelRequest, JobStoreError>>,
    ) {
        let filing = Self {
            raised: Arc::clone(raised),
            filed: Arc::new(AtomicBool::new(false)),
        };
        let watcher = filing.clone();
        let handle = std::thread::spawn(move || {
            while !watcher.raised.load(Ordering::SeqCst) {
                std::thread::yield_now();
            }
            let filed = cancelling();
            watcher.filed.store(true, Ordering::SeqCst);
            filed
        });
        (filing, handle)
    }

    /// Holds the run until the cancel of a raised flag has been filed.
    /// Before the flag is raised there is nothing to wait for. The wait has
    /// no fixed bound on purpose: on a loaded machine the watcher thread may
    /// not be scheduled for a long time, and a run that went on without the
    /// cancel would end before it was filed.
    fn settle(&self) {
        while self.raised.load(Ordering::SeqCst) && !self.filed.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
    }
}

/// A store that waits, at each checkpoint read after the first two, until
/// the cancel the recognizer's flag asked for has reached the record, so the
/// test is deterministic.
struct SlowStore<'a>(&'a MemoryStore, CancelFiling);

impl JobStore for SlowStore<'_> {
    type Owner = SlowOwner;

    fn job(
        &self,
        session_id: &SessionId,
        job_id: &JobId,
    ) -> Result<Option<JobView>, JobStoreError> {
        self.0.job(session_id, job_id)
    }

    fn job_session(&self, job_id: &JobId) -> Result<Option<SessionId>, JobStoreError> {
        self.0.job_session(job_id)
    }

    fn job_for_operation(
        &self,
        session_id: &SessionId,
        operation_id: &OperationId,
    ) -> Result<Option<JobId>, JobStoreError> {
        self.0.job_for_operation(session_id, operation_id)
    }

    fn session_jobs(&self, session_id: &SessionId) -> Result<Vec<JobView>, JobStoreError> {
        self.0.session_jobs(session_id)
    }

    fn open_or_create(
        &self,
        spec: &JobSpec,
        now: u64,
    ) -> Result<(Self::Owner, bool), JobStoreError> {
        self.0
            .open_or_create(spec, now)
            .map(|(owner, created)| (SlowOwner(owner, self.1.clone()), created))
    }

    fn acquire(
        &self,
        session_id: &SessionId,
        job_id: &JobId,
    ) -> Result<Self::Owner, JobStoreError> {
        self.0
            .acquire(session_id, job_id)
            .map(|owner| SlowOwner(owner, self.1.clone()))
    }

    fn request_cancel(
        &self,
        session_id: &SessionId,
        job_id: &JobId,
        now: u64,
    ) -> Result<CancelRequest, JobStoreError> {
        self.0.request_cancel(session_id, job_id, now)
    }
}

impl CommitLedger for SlowStore<'_> {
    fn committed_generation(
        &self,
        session_id: &SessionId,
        operation_id: &OperationId,
        above: StorageGeneration,
    ) -> Result<Option<StorageGeneration>, SessionStorageError> {
        self.0.committed_generation(session_id, operation_id, above)
    }
}

impl RevisionStore for SlowStore<'_> {
    type Permit = ();
    type Demand = ();

    fn admit(&self, weight: NonZeroU16) -> Result<Self::Permit, SessionStorageError> {
        self.0.admit(weight)
    }

    fn admit_queued(&self, weight: NonZeroU16) -> Result<Self::Permit, SessionStorageError> {
        self.0.admit_queued(weight)
    }

    fn others_waiting(&self) -> bool {
        self.0.others_waiting()
    }

    fn demand_capacity(&self) -> DemandOutcome<Self::Demand> {
        self.0.demand_capacity()
    }

    fn queued_work_holds(&self) -> bool {
        self.0.queued_work_holds()
    }

    fn head(&self, session_id: &SessionId, now: u64) -> Result<SessionHead, SessionStorageError> {
        self.0.head(session_id, now)
    }

    fn revision(
        &self,
        session_id: &SessionId,
        revision_id: &TranscriptRevisionId,
        now: u64,
    ) -> Result<Option<TranscriptRevision>, SessionStorageError> {
        self.0.revision(session_id, revision_id, now)
    }

    fn open_revision(
        &self,
        session_id: &SessionId,
        now: u64,
    ) -> Result<Option<crate::PublishedOpenRevision>, SessionStorageError> {
        self.0.open_revision(session_id, now)
    }

    fn publish_part(
        &self,
        session_id: &SessionId,
        operation_id: &OperationId,
        expected: StorageGeneration,
        open: &TranscriptRevision,
        job: &JobId,
        part: std::num::NonZeroU32,
        first: usize,
        now: u64,
        admission: crate::CommitAdmission<'_, Self::Permit>,
    ) -> Result<StorageGeneration, SessionStorageError> {
        self.0.publish_part(
            session_id,
            operation_id,
            expected,
            open,
            job,
            part,
            first,
            now,
            admission,
        )
    }

    fn publish_revision(
        &self,
        session_id: &SessionId,
        operation_id: &OperationId,
        expected: StorageGeneration,
        revision: &TranscriptRevision,
        now: u64,
    ) -> Result<StorageGeneration, SessionStorageError> {
        self.0
            .publish_revision(session_id, operation_id, expected, revision, now)
    }
}

struct SlowOwner(MemoryOwner, CancelFiling);

impl ChunkCheckpoints for SlowOwner {
    fn load(&self, index: u32) -> CheckpointRead {
        if index > 1 {
            self.1.settle();
        }
        self.0.load(index)
    }

    fn store(&self, checkpoint: &ChunkCheckpoint) -> Result<(), CheckpointStoreError> {
        self.0.store(checkpoint)
    }

    fn discard(&self, index: u32) {
        self.0.discard(index);
    }
}

impl JobOwner for SlowOwner {
    fn record(&self) -> &JobRecord {
        self.0.record()
    }

    fn apply(&mut self, change: &JobChange, now: u64) -> Result<(), JobStoreError> {
        self.0.apply(change, now)
    }

    fn bind_operation(
        &mut self,
        operation_id: &OperationId,
        now: u64,
    ) -> Result<(), JobStoreError> {
        self.0.bind_operation(operation_id, now)
    }

    fn cancel_requested(&self) -> bool {
        self.0.cancel_requested()
    }
}

/// Cancelling a live committing job is too late; cancelling an interrupted
/// one cancels it and removes its checkpoints; a job whose commit landed
/// reports too late even though its record said committing.
#[tokio::test]
async fn cancellation_is_serialised_with_the_commit() -> TestResult {
    let harness = Harness::new()?;
    let session = session()?;
    harness
        .recognizer
        .fault_at(2, Fault::Fails(SpeechRecognitionError::Deadline));
    let resolved = harness.resolve(None)?;
    assert!(harness.run(&resolved, None).await.is_err());
    let job = resolved.spec.job_id.clone();
    assert_eq!(harness.checkpoints(&job)?, 2);

    // Live and committing: too late.
    {
        let mut owner = harness.store.acquire(&session, &job)?;
        owner.apply(&JobChange::Start, NOW)?;
        owner.apply(
            &JobChange::Commit(super::JobCommit {
                operation_id: operation("op_dddddddddddddddd")?,
                observed_generation: StorageGeneration::INITIAL,
                revision_id: TranscriptRevisionId::parse("trv_0123456789abcdef")?,
            }),
            NOW,
        )?;
        assert_eq!(
            cancel_job(&harness.store, &session, &job, NOW)?,
            CancelOutcome::TooLate(JobState::Committing)
        );
        // The owner ends without committing (process exit).
    }
    // Unowned committing, commit not in the chain: interrupted, then cancelled.
    assert_eq!(
        job_status(&harness.store, &session, &job, NOW)?
            .record
            .state,
        JobState::Interrupted
    );
    assert_eq!(
        cancel_job(&harness.store, &session, &job, NOW)?,
        CancelOutcome::Cancelled
    );
    assert_eq!(harness.checkpoints(&job)?, 0);
    assert_eq!(
        cancel_job(&harness.store, &session, &job, NOW)?,
        CancelOutcome::AlreadyEnded(JobState::Cancelled)
    );

    // A job whose commit landed: cancel reconciles it and reports too late.
    let other = Harness::new()?;
    let committed = other.request(None, None).await??;
    let landed = committed.report.job_id.clone();
    other.store.with(|shared| {
        if let Some(record) = shared.jobs.get_mut(landed.as_str()) {
            record.state = JobState::Committing;
        }
    })?;
    assert_eq!(
        cancel_job(&other.store, &session, &landed, NOW)?,
        CancelOutcome::TooLate(JobState::Succeeded)
    );
    assert_eq!(other.record(&landed)?.state, JobState::Succeeded);
    Ok(())
}

/// X-05: a stale owner (whose attempt is no longer the job's) cannot change
/// the job, so a stale attempt cannot commit.
#[test]
fn a_stale_attempt_cannot_change_the_job() -> TestResult {
    let harness = Harness::new()?;
    let resolved = harness.resolve(None)?;
    let (mut stale, _) = harness.store.open_or_create(&resolved.spec, NOW)?;
    stale.apply(&JobChange::Start, NOW)?;
    let snapshot = stale.record().clone();
    drop(stale);
    // A newer attempt takes over.
    let mut current = harness.store.acquire(&session()?, &resolved.spec.job_id)?;
    current.apply(&JobChange::Interrupt(None), NOW)?;
    current.apply(&JobChange::Start, NOW)?;
    drop(current);
    let mut revived = MemoryOwner {
        shared: Arc::clone(&harness.store.0),
        record: snapshot,
    };
    let commit = JobChange::Commit(super::JobCommit {
        operation_id: operation("op_eeeeeeeeeeeeeeee")?,
        observed_generation: StorageGeneration::INITIAL,
        revision_id: TranscriptRevisionId::parse("trv_0123456789abcdef")?,
    });
    assert_eq!(revived.apply(&commit, NOW), Err(JobStoreError::StaleOwner));
    Ok(())
}

/// The record's change rules: attempts are bounded, restart starts a new
/// epoch from nothing, and illegal changes are refused.
#[test]
fn record_changes_follow_the_state_graph() -> TestResult {
    let harness = Harness::new()?;
    let spec = harness.resolve(None)?.spec;
    let queued = JobRecord::queued(&spec, NOW);
    assert!(matches!(
        queued.changed(&JobChange::Succeed, NOW),
        Err(JobStoreError::Transition(_))
    ));
    assert!(matches!(
        queued.changed(&JobChange::Restart, NOW),
        Err(JobStoreError::Transition(_))
    ));
    let mut record = queued.changed(&JobChange::Start, NOW)?;
    assert_eq!(record.attempt, 1);
    for _ in 1..vsift_domain::MAX_JOB_ATTEMPTS {
        record = record.changed(&JobChange::Interrupt(None), NOW)?;
        record = record.changed(&JobChange::Start, NOW)?;
    }
    assert_eq!(record.attempt, vsift_domain::MAX_JOB_ATTEMPTS);
    let interrupted = record.changed(&JobChange::Interrupt(None), NOW)?;
    assert_eq!(
        interrupted.changed(&JobChange::Start, NOW),
        Err(JobStoreError::Storage(
            SessionStorageError::CapacityExhausted
        ))
    );
    let failed = record.changed(
        &JobChange::Fail(Some(vsift_domain::AttemptFailure {
            chunk: Some(2),
            code: FailureCode::DeadlineExceeded,
        })),
        NOW,
    )?;
    let restarted = failed.changed(&JobChange::Restart, NOW)?;
    assert_eq!(restarted.state, JobState::Queued);
    assert_eq!(restarted.epoch, 1);
    assert_eq!(restarted.attempt, 0);
    assert_eq!(restarted.failures, [] as [vsift_domain::AttemptFailure; 0]);
    Ok(())
}
