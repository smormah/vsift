//! `transcript retranscribe` through the engine library (P07 increment 3b).
//!
//! A host-supplied recognizer and verifier stand in for whisper.cpp, and a
//! passing media-tool verifier for the reviewed fixture, so these tests count
//! exactly when recognition and verification run. Everything decided before
//! audio is decoded runs everywhere: `ingest` and `transcript get` never call
//! the recognizer (D1), dependencies and the model are checked before any
//! work, an unpinned model is refused (D5), and a failed verification writes
//! nothing. The opt-in tests decode real speech with `FFmpeg`, so they need
//! `ffmpeg` and `ffprobe` on `PATH`; two of them change the session's source
//! copy while the run uses it (issue #148):
//!
//! `cargo test -p vsift --locked --test engine_retranscribe -- --ignored`

use std::{
    env,
    error::Error,
    ffi::OsStr,
    fs::{self, OpenOptions},
    future::Future,
    io::{Seek, SeekFrom, Write},
    num::NonZeroU16,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicU64, AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use vsift::{
    AsrChunkOutcome, AsrDecodingProfile, AsrFailure, AsrFailureReason, AsrModel, AsrModelProfile,
    AsrProvider, AsrProviderBuild, AsrStage, Cancellation, ChunkTime, CueText, Engine,
    EngineConfig, EngineError, EnginePorts, FailureCode, HostIsolation, IngestRequest,
    LanguageChoice, LanguageTag, LocalAsrVerification, LocalAsrVerificationFailure,
    LocalAsrVerifier, ManagedRootLocation, MediaToolVerification, MediaToolVerifier, OperationId,
    PlannedChunk, ProgressObserver, PromptTerms, ProviderChunkOutput, ProviderSegment,
    ProviderToken, ProviderTokenKind, RecognizerIdentity, RetranscribeRange, RetranscribeRequest,
    RuntimeDependency, SegmentRejectionCount, SegmentRejectionKind, SessionId, SessionRootLocation,
    Sha256Hex, SpeechPcm, SpeechRecognitionError, SpeechRecognizer, SpokenLanguage,
    TranscriptProvenance, TranscriptQuery, TranscriptWarningKind, TranscriptWarnings,
    UserConfigurationLocation,
};

type TestResult = Result<(), Box<dyn Error>>;
type Built<T> = Result<T, Box<dyn Error>>;

const OWNED_PREFIX: &str = "vsift-engine-retranscribe-test-";
const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const PLACEHOLDER_SOURCE: &[u8] = b"\0\0\0\x18ftypisomengine-retranscribe-source";
const SECOND: u64 = 1_000_000;

static NEXT_ROOT: AtomicU64 = AtomicU64::new(0);

struct OwnedRoot(PathBuf);

impl OwnedRoot {
    fn new() -> Built<Self> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let sequence = NEXT_ROOT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "{OWNED_PREFIX}{}-{stamp}-{sequence}",
            std::process::id()
        ));
        fs::create_dir(&path)?;
        Ok(Self(path))
    }

    fn path(&self, child: &str) -> PathBuf {
        self.0.join(child)
    }
}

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

/// What the fake recognizer answers for each chunk.
#[derive(Clone, Copy)]
enum Speech {
    /// One segment from 0.5 s to 3 s of every chunk.
    Words,
    /// Nothing at all.
    Nothing,
    /// The words of [`Speech::Words`], and a second segment from 10 s to
    /// 10.5 s: past the end of a short clip's decoded audio, in the padding of
    /// the recogniser's window, so it is rejected as starting after the audio.
    WordsAndPadding,
}

/// A recognizer double that counts every call.
#[derive(Clone)]
struct CountingRecognizer {
    profile: AsrModelProfile,
    speech: Speech,
    identities: Arc<AtomicUsize>,
    recognitions: Arc<AtomicUsize>,
}

impl CountingRecognizer {
    fn new(profile: AsrModelProfile, speech: Speech) -> Self {
        Self {
            profile,
            speech,
            identities: Arc::new(AtomicUsize::new(0)),
            recognitions: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn calls(&self) -> (usize, usize) {
        (
            self.identities.load(Ordering::SeqCst),
            self.recognitions.load(Ordering::SeqCst),
        )
    }
}

impl SpeechRecognizer for CountingRecognizer {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(self.answer_identity())
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        std::future::ready(self.answer(chunk))
    }
}

impl CountingRecognizer {
    fn answer_identity(&self) -> Result<RecognizerIdentity, SpeechRecognitionError> {
        self.identities.fetch_add(1, Ordering::SeqCst);
        let digest = Sha256Hex::parse(DIGEST).map_err(|_| SpeechRecognitionError::Io)?;
        Ok(RecognizerIdentity {
            provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, digest.clone()),
            model: AsrModel::new(self.profile, digest),
            decoding: AsrDecodingProfile::R0V1,
            threads: NonZeroU16::MIN,
            prompt_terms: None,
            given_language: None,
        })
    }

    fn answer(&self, chunk: &PlannedChunk) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
        self.recognitions.fetch_add(1, Ordering::SeqCst);
        let words = format!("words heard in chunk {}", chunk.index());
        let segments = match self.speech {
            Speech::Nothing => Vec::new(),
            Speech::Words => vec![provider_segment(500, 3_000, &words)?],
            Speech::WordsAndPadding => vec![
                provider_segment(500, 3_000, &words)?,
                provider_segment(10_000, 10_500, "words in the padding")?,
            ],
        };
        Ok(ProviderChunkOutput {
            language: LanguageTag::parse("en").ok(),
            segments,
        })
    }
}

/// One recogniser segment of `words` from `start_ms` to `end_ms` of its chunk.
fn provider_segment(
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
            probability: 0.9,
        }],
    })
}

#[derive(Clone)]
struct CountingAsrVerifier {
    result: LocalAsrVerification,
    calls: Arc<AtomicUsize>,
}

impl CountingAsrVerifier {
    fn returning(result: LocalAsrVerification) -> Self {
        Self {
            result,
            calls: Arc::new(AtomicUsize::new(0)),
        }
    }

    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl LocalAsrVerifier for CountingAsrVerifier {
    fn verify(&self) -> impl Future<Output = LocalAsrVerification> + Send {
        self.calls.fetch_add(1, Ordering::SeqCst);
        std::future::ready(self.result)
    }
}

#[derive(Clone)]
struct PassingMediaTools;

impl MediaToolVerifier for PassingMediaTools {
    fn verify(&self) -> impl Future<Output = MediaToolVerification> + Send {
        std::future::ready(MediaToolVerification::Verified)
    }
}

struct Harness {
    recognizer: CountingRecognizer,
    verifier: CountingAsrVerifier,
    // Last: fields drop in order, and on Windows a folder something still
    // holds open cannot be removed (#423).
    root: OwnedRoot,
}

impl Harness {
    fn new(recognizer: CountingRecognizer, verifier: CountingAsrVerifier) -> Built<Self> {
        Ok(Self {
            recognizer,
            verifier,
            root: OwnedRoot::new()?,
        })
    }

    fn passing(profile: AsrModelProfile, speech: Speech) -> Built<Self> {
        Self::new(
            CountingRecognizer::new(profile, speech),
            CountingAsrVerifier::returning(LocalAsrVerification::Verified),
        )
    }

    fn engine(&self) -> Engine {
        self.engine_with(
            EnginePorts::system()
                .with_media_tool_verifier(PassingMediaTools)
                .with_speech_recognizer(self.recognizer.clone(), self.verifier.clone()),
        )
    }

    fn engine_with(&self, ports: EnginePorts) -> Engine {
        Engine::new(
            EngineConfig {
                session_root: SessionRootLocation::Explicit(self.root.path("sessions")),
                user_configuration: UserConfigurationLocation::Explicit(self.root.path("config")),
                managed_root: ManagedRootLocation::Explicit(self.root.path("managed")),
                host_isolation: HostIsolation::ProcessOnly,
            },
            ports,
        )
    }

    fn write(&self, name: &str, content: &[u8]) -> Built<PathBuf> {
        let path = self.root.path(name);
        fs::write(&path, content)?;
        Ok(path)
    }

    /// Plain files registered as the media tools: resolvable, never runnable.
    fn stand_in_tools(&self, engine: &Engine) -> TestResult {
        let ffmpeg = self.write("ffmpeg-stand-in.exe", b"not a program")?;
        let ffprobe = self.write("ffprobe-stand-in.exe", b"not a program")?;
        engine.configure_executable(RuntimeDependency::Ffmpeg, &ffmpeg)?;
        engine.configure_executable(RuntimeDependency::Ffprobe, &ffprobe)?;
        Ok(())
    }

    async fn plain_session(&self, engine: &Engine, source: PathBuf) -> Built<SessionId> {
        Ok(engine
            .ingest(IngestRequest {
                source,
                transcript: None,
                cancellation: Cancellation::new(),
                durability: vsift::DurabilityRequirement::Ephemeral,
            })
            .await?
            .session
            .session_id)
    }
}

fn request(session: &SessionId, range: Option<(u64, u64)>) -> RetranscribeRequest {
    RetranscribeRequest {
        session: session.clone(),
        range: range.map(|(from_micros, to_micros)| RetranscribeRange {
            from_micros,
            to_micros,
        }),
        operation_id: None,
        cancellation: Cancellation::new(),
        progress: ProgressObserver::none(),
        admission: vsift::AdmissionWait::Immediate,
        publication: vsift::RetranscribePublication::AtTheSeal,
        share: vsift::RecognitionShare::Whole,
        seed: None,
        terms: None,
        language: vsift::LanguageChoice::Unsaid,
    }
}

fn read(session: &SessionId, revision: Option<vsift::TranscriptRevisionId>) -> TranscriptQuery {
    TranscriptQuery {
        session: session.clone(),
        revision,
        from_micros: 0,
        to_micros: 60 * SECOND,
        limit: Some(100),
        cursor: None,
        since: None,
    }
}

/// D1: plain ingest and transcript reads never resolve, identify or run a recognizer.
#[tokio::test]
async fn ingest_and_transcript_get_never_call_the_recognizer() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let engine = harness.engine();
    let source = harness.write("placeholder.mp4", PLACEHOLDER_SOURCE)?;
    let session = harness.plain_session(&engine, source).await?;
    let missing = engine.transcript(read(&session, None));
    assert!(matches!(missing, Err(EngineError::TranscriptUnavailable)));
    assert_eq!(
        missing.err().map(|error| error.failure_code()),
        Some(FailureCode::InvalidArgument)
    );
    assert_eq!(harness.recognizer.calls(), (0, 0));
    assert_eq!(harness.verifier.calls(), 0);
    Ok(())
}

/// D5: an unpinned model is refused before any session access or verification.
#[tokio::test]
async fn unpinned_models_are_refused_before_any_work() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Unreviewed, Speech::Words)?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let session = SessionId::parse("ses_0123456789abcdef")?;
    let error = engine
        .retranscribe(request(&session, None))
        .await
        .err()
        .ok_or("an unpinned model ran")?;
    assert!(matches!(error, EngineError::LocalAsrModelNotPinned));
    assert_eq!(error.failure_code(), FailureCode::MissingCapability);
    assert_eq!(harness.recognizer.calls(), (1, 0));
    assert_eq!(harness.verifier.calls(), 0);
    assert!(!harness.root.path("sessions").exists());
    Ok(())
}

/// D6: the quantized base profile is pinned, so the run goes past the model
/// check (here to the missing session root) instead of being refused.
#[tokio::test]
async fn the_quantized_pinned_profile_is_not_refused() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::BaseQ5_1, Speech::Words)?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let session = SessionId::parse("ses_0123456789abcdef")?;
    let error = engine
        .retranscribe(request(&session, None))
        .await
        .err()
        .ok_or("a run without a session root succeeded")?;
    assert!(!matches!(error, EngineError::LocalAsrModelNotPinned));
    assert!(matches!(error, EngineError::SessionRoot(_)), "{error:?}");
    Ok(())
}

/// Missing whisper.cpp or model, a model file `VSift` cannot identify as
/// pinned, and malformed ranges all fail before anything runs.
#[tokio::test]
async fn missing_dependencies_and_bad_ranges_fail_before_any_work() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let session = SessionId::parse("ses_0123456789abcdef")?;

    let whisper_only = harness.engine_with(EnginePorts::system());
    harness.stand_in_tools(&whisper_only)?;
    let whisper = harness.write("whisper-cli-stand-in.exe", b"not a program")?;
    whisper_only.configure_executable(RuntimeDependency::Whisper, &whisper)?;
    let no_model = whisper_only
        .retranscribe(request(&session, None))
        .await
        .err()
        .ok_or("ran without a model")?;
    assert!(matches!(no_model, EngineError::ModelNotSelected));
    assert_eq!(no_model.failure_code(), FailureCode::MissingCapability);

    let model = harness.write("not-the-base-model.bin", b"ggml model stand-in")?;
    // An unreviewed model is refused by `setup configure-model` since 0.4.0 (Q1); the
    // record an older release wrote for one is seeded directly.
    vsift_infrastructure::UserDependencyConfigStore::at(harness.root.path("config"))?
        .configure_model(&model)?;
    let unpinned = whisper_only
        .retranscribe(request(&session, None))
        .await
        .err()
        .ok_or("ran an unpinned model")?;
    assert!(matches!(unpinned, EngineError::LocalAsrModelNotPinned));

    let engine = harness.engine();
    for (from, to) in [(5, 5), (7, 3)] {
        let invalid = engine
            .retranscribe(request(&session, Some((from, to))))
            .await
            .err()
            .ok_or("an empty range ran")?;
        assert!(matches!(invalid, EngineError::InvalidTimeRange));
        assert_eq!(invalid.failure_code(), FailureCode::InvalidArgument);
    }
    assert_eq!(harness.recognizer.calls(), (0, 0));
    assert!(!harness.root.path("sessions").exists());
    Ok(())
}

/// ADR 0040 section 3: only whisper.cpp is prompted, so terms with a host's
/// recognizer are refused before any session is read or any audio is
/// recognised, and the refusal names no term.
#[tokio::test]
async fn terms_with_a_hosts_recognizer_are_refused_before_any_work() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let session = SessionId::parse("ses_0123456789abcdef")?;
    let error = engine
        .retranscribe(RetranscribeRequest {
            terms: Some(PromptTerms::parse_list("Lexeme Forms, SQL")?),
            ..request(&session, None)
        })
        .await
        .err()
        .ok_or("a host's recognizer ran with terms")?;
    assert!(matches!(error, EngineError::TermsNeedWhisper));
    assert_eq!(error.failure_code(), FailureCode::InvalidArgument);
    let said = error.to_string();
    assert!(!said.contains("Lexeme") && !said.contains("SQL"), "{said}");
    assert_eq!(harness.recognizer.calls().1, 0);
    assert_eq!(harness.verifier.calls(), 0);
    assert!(!harness.root.path("sessions").exists());
    Ok(())
}

/// Story Q23: only whisper.cpp can be asked for a language, so one given with a
/// host's recognizer is refused before any work.
#[tokio::test]
async fn a_language_with_a_hosts_recognizer_is_refused_before_any_work() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let session = SessionId::parse("ses_0123456789abcdef")?;
    let error = engine
        .retranscribe(RetranscribeRequest {
            language: LanguageChoice::Given(SpokenLanguage::ENGLISH),
            ..request(&session, None)
        })
        .await
        .err()
        .ok_or("a host's recognizer ran with a language")?;
    assert!(matches!(error, EngineError::LanguageNeedsWhisper));
    assert_eq!(error.failure_code(), FailureCode::InvalidArgument);
    assert_eq!(harness.recognizer.calls().1, 0);
    assert_eq!(harness.verifier.calls(), 0);
    assert!(!harness.root.path("sessions").exists());
    Ok(())
}

/// Story Q23: a language binds the request digest as the terms do.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn the_same_operation_id_with_a_language_is_a_conflict() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let engine = harness.engine();
    let session = harness
        .plain_session(&engine, fixture("F05-speech.mp4"))
        .await?;
    let operation = OperationId::parse("op_8888888888888888")?;
    engine
        .retranscribe(RetranscribeRequest {
            operation_id: Some(operation.clone()),
            ..request(&session, None)
        })
        .await?;
    let calls = harness.recognizer.calls();
    let conflict = engine
        .retranscribe(RetranscribeRequest {
            operation_id: Some(operation),
            language: LanguageChoice::Given(SpokenLanguage::ENGLISH),
            ..request(&session, None)
        })
        .await
        .err()
        .ok_or("the same operation id ran in another language")?;
    assert!(matches!(conflict, EngineError::IdempotencyConflict { .. }));
    assert_eq!(harness.recognizer.calls(), calls, "nothing ran again");
    Ok(())
}

/// ADR 0040 section 4: the terms bind the request digest, so an operation id
/// used for a run without terms is a conflict when it comes back with terms,
/// answered before the recognizer is even selected.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn the_same_operation_id_with_terms_is_a_conflict() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let engine = harness.engine();
    let session = harness
        .plain_session(&engine, fixture("F05-speech.mp4"))
        .await?;
    let operation = OperationId::parse("op_7777777777777777")?;
    engine
        .retranscribe(RetranscribeRequest {
            operation_id: Some(operation.clone()),
            ..request(&session, None)
        })
        .await?;
    let calls = harness.recognizer.calls();
    let conflict = engine
        .retranscribe(RetranscribeRequest {
            operation_id: Some(operation),
            terms: Some(PromptTerms::parse_list("Lexeme Forms")?),
            ..request(&session, None)
        })
        .await
        .err()
        .ok_or("the same operation id ran with other terms")?;
    assert!(matches!(conflict, EngineError::IdempotencyConflict { .. }));
    assert_eq!(conflict.failure_code(), FailureCode::IdempotencyConflict);
    assert!(!conflict.to_string().contains("Lexeme"));
    assert_eq!(harness.recognizer.calls(), calls, "nothing ran again");
    Ok(())
}

/// A failed local-ASR preflight is typed, runs no recognition and writes nothing.
#[tokio::test]
async fn a_failed_verification_writes_nothing() -> TestResult {
    let harness = Harness::new(
        CountingRecognizer::new(AsrModelProfile::Base, Speech::Words),
        CountingAsrVerifier::returning(LocalAsrVerification::Failed(
            LocalAsrVerificationFailure::UnexpectedTranscript,
        )),
    )?;
    let engine = harness.engine();
    harness.stand_in_tools(&engine)?;
    let source = harness.write("placeholder.mp4", PLACEHOLDER_SOURCE)?;
    let session = harness.plain_session(&engine, source).await?;
    let before = engine.session_status(&session)?;
    let error = engine
        .retranscribe(request(&session, None))
        .await
        .err()
        .ok_or("verification did not stop the run")?;
    assert!(matches!(
        error,
        EngineError::LocalAsrVerificationFailed(LocalAsrVerificationFailure::UnexpectedTranscript)
    ));
    assert_eq!(error.failure_code(), FailureCode::MissingCapability);
    assert_eq!(harness.verifier.calls(), 1);
    assert_eq!(harness.recognizer.calls().1, 0);
    let after = engine.session_status(&session)?;
    assert_eq!(after.generation(), before.generation());
    assert_eq!(after.artifact_count(), 0);
    // A missing session fails before verification runs.
    let unknown = engine
        .retranscribe(request(&SessionId::parse("ses_fedcba9876543210")?, None))
        .await
        .err()
        .ok_or("a missing session ran")?;
    assert_ne!(unknown.failure_code(), FailureCode::MissingCapability);
    assert_eq!(harness.verifier.calls(), 1);
    Ok(())
}

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/corpus/generated")
        .join(name)
}

/// D3/T-06: a whole-source run, then a bounded one, gives a complete spliced
/// revision that becomes the default read while the first stays readable;
/// the verification pass is recorded once.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn bounded_retranscription_splices_and_keeps_earlier_revisions() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let engine = harness.engine();
    let session = harness
        .plain_session(&engine, fixture("F05-speech.mp4"))
        .await?;
    let first = engine.retranscribe(request(&session, None)).await?;
    let first = first.revision().clone();
    assert_eq!(first.number(), 1);
    assert_eq!(first.supersedes(), None);
    assert_eq!(first.segments().len(), 1);
    assert_eq!(harness.verifier.calls(), 1);

    let outcome = engine
        .retranscribe(request(&session, Some((SECOND, 2 * SECOND))))
        .await?;
    let second = outcome.revision();
    assert_eq!(second.number(), 2);
    assert_eq!(second.supersedes(), Some(first.id()));
    // 1-2 s cuts the first revision's 0.5-3 s segment, so all of it is replaced.
    assert_eq!(
        second
            .replaced_range()
            .map(|range| (range.start().as_micros(), range.end().as_micros())),
        Some((500_000, 3 * SECOND))
    );
    assert_eq!(harness.verifier.calls(), 1, "the pass was not reused");

    let newest = engine.transcript(read(&session, None))?;
    assert_eq!(newest.revision().id(), second.id());
    let older = engine.transcript(read(&session, Some(first.id().clone())))?;
    assert_eq!(older.revision(), &first);
    assert_eq!(older.segments()[0].id(), first.segments()[0].id());
    let unknown = engine.transcript(read(
        &session,
        Some(vsift::TranscriptRevisionId::parse("trv_2222222222222222")?),
    ));
    assert!(matches!(
        unknown,
        Err(EngineError::TranscriptRevisionNotFound)
    ));

    // A range past the end of the video is refused, not clamped.
    let beyond = engine
        .retranscribe(request(&session, Some((19 * SECOND, 90 * SECOND))))
        .await
        .err()
        .ok_or("a range beyond the source ran")?;
    assert!(matches!(beyond, EngineError::RangeOutsideSource));
    assert_eq!(engine.session_status(&session)?.artifact_count(), 2);
    Ok(())
}

/// A run that hears nothing is recorded as a revision without segments.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_run_that_hears_no_speech_is_recorded() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Nothing)?;
    let engine = harness.engine();
    let session = harness
        .plain_session(&engine, fixture("F01-speech.mp4"))
        .await?;
    let outcome = engine.retranscribe(request(&session, None)).await?;
    assert_eq!(outcome.revision().segments(), []);
    assert!(
        outcome
            .revision()
            .warnings()
            .as_slice()
            .iter()
            .any(|warning| warning.kind() == TranscriptWarningKind::NoSpeechRecognised)
    );
    let read_back = engine.transcript(read(&session, None))?;
    assert_eq!(read_back.segments(), []);
    Ok(())
}

/// Story Q19, S6: a host names the breakdown of rejected segments through the
/// engine crate alone. Both values are re-exported by `vsift`, so a host that
/// depends only on `vsift` and `vsift-contract` can write them in a signature
/// and match every kind.
#[test]
fn the_breakdown_of_rejected_segments_is_named_through_the_engine() -> TestResult {
    let first = std::num::NonZeroU32::MIN;
    let second = first.checked_add(1).ok_or("chunk ordinal overflow")?;
    let mut warnings = TranscriptWarnings::default();
    warnings.record_rejection(SegmentRejectionKind::OutsideSource, second);
    warnings.record_rejection(SegmentRejectionKind::EmptyRange, first);
    warnings.record_rejection(SegmentRejectionKind::OutsideSource, second);
    let breakdown: &[SegmentRejectionCount] = warnings.rejected_segments();
    let read: Vec<_> = breakdown
        .iter()
        .map(|entry| {
            (
                entry.chunk_ordinal().get(),
                entry.kind(),
                entry.count().get(),
            )
        })
        .collect();
    assert_eq!(
        read,
        [
            (1, SegmentRejectionKind::EmptyRange, 1),
            (2, SegmentRejectionKind::OutsideSource, 2),
        ]
    );
    let identifiers: Vec<&str> = SegmentRejectionKind::ALL
        .iter()
        .map(|kind| match kind {
            SegmentRejectionKind::EmptyRange => "empty_range",
            SegmentRejectionKind::StartsAfterAudio => "starts_after_audio",
            SegmentRejectionKind::EndPastBound => "end_past_bound",
            SegmentRejectionKind::OutsideSource => "outside_source",
        })
        .collect();
    let published: Vec<&str> = SegmentRejectionKind::ALL
        .iter()
        .map(|kind| kind.identifier())
        .collect();
    assert_eq!(identifiers, published);
    Ok(())
}

/// Story Q19, S6, through the engine and a real decode: a segment the
/// recogniser places in the padding past a 6 s clip's audio is rejected, and
/// the committed revision, and the same revision read back, record it under
/// its kind and its chunk while the other segment is kept.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_rejected_segment_is_read_back_with_its_kind_and_chunk() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::WordsAndPadding)?;
    let engine = harness.engine();
    let session = harness
        .plain_session(&engine, fixture("F01-speech.mp4"))
        .await?;
    let outcome = engine.retranscribe(request(&session, None)).await?;
    let revision = outcome.revision();
    assert_eq!(revision.segments().len(), 1);
    let expected = [SegmentRejectionCount::new(
        std::num::NonZeroU32::MIN,
        SegmentRejectionKind::StartsAfterAudio,
        std::num::NonZeroU32::MIN,
    )];
    assert_eq!(revision.warnings().rejected_segments(), expected);
    assert!(
        revision
            .warnings()
            .as_slice()
            .iter()
            .any(
                |warning| warning.kind() == TranscriptWarningKind::ProviderSegmentsRejected
                    && warning.count() == 1
            )
    );
    let read_back = engine.transcript(read(&session, None))?;
    assert_eq!(
        read_back.revision().warnings().rejected_segments(),
        expected
    );
    Ok(())
}

/// The outcomes of the chunks of a local-ASR revision's own run.
fn chunk_outcomes(revision: &vsift::TranscriptRevision) -> Built<Vec<AsrChunkOutcome>> {
    let TranscriptProvenance::LocalAsr(run) = revision.provenance() else {
        return Err("the revision is not a local-ASR one".into());
    };
    Ok(run
        .chunks()
        .iter()
        .map(vsift::AsrChunkRecord::outcome)
        .collect())
}

/// #322 and #332, through the engine and a real decode. A requested range
/// shorter than 100 ms is recorded as a gap and is neither decoded nor given
/// to the recognizer, although the audio there is audible (the middle of
/// F01's speech). The run is not a failure: it commits a revision with no
/// segment and the warnings of a run that heard nothing. From 100 ms on the
/// range is decoded and recognised as before.
///
/// Two things failed here before. The recognizer was called for ranges under
/// 100 ms (the reviewed whisper.cpp reads past its buffer for under 201
/// samples). And a range of 31 microseconds or less was answered with one
/// whole filter frame of audio (up to 65,536 samples of the source), because
/// `FFmpeg` takes so short a length for no limit: on this clip the four
/// seconds after the range were recognised, and the chunk was recorded as
/// transcribed with four seconds of audio for a window of microseconds.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_range_under_a_tenth_of_a_second_is_recorded_and_never_decoded_or_recognised()
-> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Nothing)?;
    let engine = harness.engine();
    let session = harness
        .plain_session(&engine, fixture("F01-speech.mp4"))
        .await?;
    let start = 2 * SECOND;

    // The lengths the media tool mishandled (1, 31), its first good ones (32,
    // 62, 63), 200 samples (the most whisper.cpp v1.9.2 reads past), 50 ms,
    // and the last microsecond under the floor.
    let mut number = 0_u32;
    for length in [1_u64, 31, 32, 62, 63, 12_500, 50_000, 99_999] {
        number += 1;
        let outcome = engine
            .retranscribe(request(&session, Some((start, start + length))))
            .await?;
        let revision = outcome.revision();
        assert_eq!(revision.number(), number, "{length}");
        assert_eq!(harness.recognizer.calls().1, 0, "{length}");
        assert!(revision.segments().is_empty(), "{length}");
        let outcomes = chunk_outcomes(revision)?;
        assert_eq!(outcomes, [AsrChunkOutcome::NoAudio], "{length}");
        let warnings: Vec<_> = revision
            .warnings()
            .as_slice()
            .iter()
            .map(|warning| (warning.kind(), warning.count()))
            .collect();
        assert_eq!(
            warnings,
            [
                (TranscriptWarningKind::SilentChunksSkipped, 1),
                (TranscriptWarningKind::NoSpeechRecognised, 1),
            ],
            "{length}"
        );
    }
    assert_eq!(engine.transcript(read(&session, None))?.segments(), []);

    // The other side of the floor: a range of exactly 100 ms is decoded, to
    // its own length within a sample. Whether it is then recognised depends on
    // that one sample (1,600 are, 1,599 are a gap), so it is not asserted.
    let outcome = engine
        .retranscribe(request(&session, Some((start, start + 100_000))))
        .await?;
    let outcomes = chunk_outcomes(outcome.revision())?;
    let [AsrChunkOutcome::Transcribed { audio } | AsrChunkOutcome::Silent { audio }] =
        outcomes.as_slice()
    else {
        return Err(format!("100 ms: the chunk was recorded as {outcomes:?}").into());
    };
    assert!(
        (99_937..=100_063).contains(&audio.duration_micros()),
        "{audio:?}"
    );
    let at_the_floor = harness.recognizer.calls().1;

    // Well over it, 150 ms and half a second are recognised as before.
    for (calls, length) in [(1_usize, 150_000_u64), (2, SECOND / 2)] {
        let outcome = engine
            .retranscribe(request(&session, Some((start, start + length))))
            .await?;
        let outcomes = chunk_outcomes(outcome.revision())?;
        let [AsrChunkOutcome::Transcribed { audio }] = outcomes.as_slice() else {
            return Err(format!("{length}: the chunk was recorded as {outcomes:?}").into());
        };
        assert!(
            audio.duration_micros().abs_diff(length) <= 63,
            "{length}: {audio:?}"
        );
        assert_eq!(
            harness.recognizer.calls().1,
            at_the_floor + calls,
            "{length}"
        );
    }
    Ok(())
}

/// A recognizer that stands in for a shutdown arriving while the run
/// identifies it: identifying cancels the run's cancellation, the way a
/// worker host's shutdown lands while a recognition hashes its model.
#[derive(Clone)]
struct StoppedWhileIdentifying {
    inner: CountingRecognizer,
    stop: Cancellation,
}

impl SpeechRecognizer for StoppedWhileIdentifying {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        self.stop.cancel();
        std::future::ready(self.inner.answer_identity())
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        std::future::ready(self.inner.answer(chunk))
    }
}

/// #404: a recognition stopped before its first provider call is cancelled.
///
/// The stop arrives while the run identifies its recognizer, before the
/// source is probed. The probe is then refused before its provider starts,
/// and that refusal was reported as a probe that could not run: the run
/// failed with `MISSING_CAPABILITY`, which a worker host records for good,
/// as the hosted Windows journeys saw on `0.2.1`. It is the cancellation. Runs
/// everywhere: the stand-in tools are never started.
#[tokio::test]
async fn a_recognition_stopped_before_its_first_provider_call_is_cancelled() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let stop = Cancellation::new();
    let recognizer = StoppedWhileIdentifying {
        inner: harness.recognizer.clone(),
        stop: stop.clone(),
    };
    let engine = harness.engine_with(
        EnginePorts::system()
            .with_media_tool_verifier(PassingMediaTools)
            .with_speech_recognizer(recognizer, harness.verifier.clone()),
    );
    harness.stand_in_tools(&engine)?;
    let source = harness.write("placeholder.mp4", PLACEHOLDER_SOURCE)?;
    let session = harness.plain_session(&engine, source).await?;
    let before = engine.session_status(&session)?;
    let mut stopped = request(&session, None);
    stopped.cancellation = stop;
    let error = engine
        .retranscribe(stopped)
        .await
        .err()
        .ok_or("a stopped recognition ran")?;
    assert_eq!(error.failure_code(), FailureCode::Cancelled, "{error:?}");
    assert_eq!(harness.recognizer.calls().1, 0);
    let after = engine.session_status(&session)?;
    assert_eq!(after.generation(), before.generation());
    Ok(())
}

/// A video without audio is a typed invalid argument; nothing is committed.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_video_without_audio_is_refused() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let engine = harness.engine();
    let session = harness.plain_session(&engine, fixture("F10.mp4")).await?;
    let error = engine
        .retranscribe(request(&session, None))
        .await
        .err()
        .ok_or("a silent video was transcribed")?;
    assert!(matches!(error, EngineError::NoAudioStream));
    assert_eq!(error.failure_code(), FailureCode::InvalidArgument);
    assert_eq!(harness.recognizer.calls().1, 0);
    assert_eq!(engine.session_status(&session)?.artifact_count(), 0);
    Ok(())
}

/// How [`TamperingRecognizer`] changes the session's source copy while it
/// recognises the first chunk.
#[derive(Clone, Copy)]
enum Tamper {
    /// Same-length bytes overwritten in place, modification time put back.
    RewriteInPlace,
    /// One byte appended.
    Grow,
}

/// A recognizer that changes the committed source copy during chunk 0, the
/// way a same-user actor could between two provider calls.
#[derive(Clone)]
struct TamperingRecognizer {
    inner: CountingRecognizer,
    copy: PathBuf,
    tamper: Tamper,
}

impl TamperingRecognizer {
    fn change_copy(&self) -> std::io::Result<()> {
        let modified = fs::metadata(&self.copy)?.modified()?;
        {
            let mut file = OpenOptions::new().write(true).open(&self.copy)?;
            match self.tamper {
                Tamper::RewriteInPlace => {
                    file.seek(SeekFrom::Start(64))?;
                    file.write_all(b"TAMPERED")?;
                }
                Tamper::Grow => {
                    file.seek(SeekFrom::End(0))?;
                    file.write_all(&[0])?;
                }
            }
            file.sync_all()?;
        }
        OpenOptions::new()
            .write(true)
            .open(&self.copy)?
            .set_modified(modified)
    }
}

impl SpeechRecognizer for TamperingRecognizer {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(self.inner.answer_identity())
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        let changed = if chunk.index() == 0 {
            self.change_copy().map_err(|_| SpeechRecognitionError::Io)
        } else {
            Ok(())
        };
        std::future::ready(changed.and_then(|()| self.inner.answer(chunk)))
    }
}

/// The session's committed source copy: the one `source-*.media` file under
/// the harness's session root.
fn committed_copy(directory: &Path) -> Built<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![directory.to_path_buf()];
    while let Some(next) = pending.pop() {
        for entry in fs::read_dir(next)? {
            let entry = entry?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if entry.file_type()?.is_dir() {
                pending.push(entry.path());
            } else if name.starts_with("source-") && name.ends_with(".media") {
                found.push(entry.path());
            }
        }
    }
    match found.as_slice() {
        [copy] => Ok(copy.clone()),
        _ => Err(format!("expected one committed source copy, found {}", found.len()).into()),
    }
}

/// Ingests `source`, then retranscribes it with a recognizer that applies
/// `tamper` to the committed copy during the first chunk; returns the failure.
async fn tampered_run(
    harness: &Harness,
    source: PathBuf,
    tamper: Tamper,
) -> Built<(EngineError, Engine, SessionId)> {
    let session = harness.plain_session(&harness.engine(), source).await?;
    let recognizer = TamperingRecognizer {
        inner: harness.recognizer.clone(),
        copy: committed_copy(&harness.root.path("sessions"))?,
        tamper,
    };
    let engine = harness.engine_with(
        EnginePorts::system()
            .with_media_tool_verifier(PassingMediaTools)
            .with_speech_recognizer(recognizer, harness.verifier.clone()),
    );
    let error = engine
        .retranscribe(request(&session, None))
        .await
        .err()
        .ok_or("a run over a changed source copy committed")?;
    Ok((error, engine, session))
}

/// Issue #148 (a): bytes rewritten during the run, with size and modification
/// time put back, fail the closing full verification; nothing is committed.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_source_copy_rewritten_during_the_run_commits_nothing() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let (error, engine, session) =
        tampered_run(&harness, fixture("F05-speech.mp4"), Tamper::RewriteInPlace).await?;
    assert_eq!(error.failure_code(), FailureCode::IntegrityFailure);
    assert_eq!(harness.recognizer.calls().1, 1, "F05 is one chunk");
    assert_eq!(engine.session_status(&session)?.artifact_count(), 0);
    Ok(())
}

/// Builds a clip of several R0 chunks by looping a committed speech fixture.
fn looped_clip(harness: &Harness) -> Built<PathBuf> {
    let clip = harness.root.path("looped.mp4");
    let status = Command::new("ffmpeg")
        .args(["-v", "error", "-n", "-stream_loop", "3", "-i"])
        .arg(fixture("F05-speech.mp4"))
        .args(["-c", "copy"])
        .arg(&clip)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err("ffmpeg could not build the looped clip".into());
    }
    Ok(clip)
}

/// Issue #148 (b): a copy whose size changed after one chunk fails the next
/// chunk's identity check before `FFmpeg` reads it; nothing is committed.
#[tokio::test]
#[ignore = "requires FFmpeg and FFprobe on PATH"]
async fn a_source_copy_resized_between_chunks_fails_the_next_decode() -> TestResult {
    let harness = Harness::passing(AsrModelProfile::Base, Speech::Words)?;
    let clip = looped_clip(&harness)?;
    let (error, engine, session) = tampered_run(&harness, clip, Tamper::Grow).await?;
    assert!(matches!(
        error,
        EngineError::LocalAsrFailed(AsrFailure {
            stage: AsrStage::AudioExtraction,
            reason: AsrFailureReason::Io,
        })
    ));
    assert_eq!(error.failure_code(), FailureCode::StorageIo);
    assert_eq!(
        harness.recognizer.calls().1,
        1,
        "the second chunk was not refused before recognition"
    );
    assert_eq!(engine.session_status(&session)?.artifact_count(), 0);
    Ok(())
}
