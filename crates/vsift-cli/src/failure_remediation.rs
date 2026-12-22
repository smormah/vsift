//! Every error a person can reach has a remediation, or a written reason why
//! not (Q24, after `0.4.1`; gap 14 and A1's finding 4 of run 3).
//!
//! `CommandFailure::from(EngineError)` is where a typed engine error gets its
//! fixed-prose remediation. An error with none answers with its code and a
//! generic sentence and leaves a person or an assistant guessing, which is how
//! `INVALID_SOURCE` for a file that is not a video, and `INVALID_ARGUMENT` for
//! `session clean` without `--expired`, went out empty.
//!
//! [`expectation`] matches every [`EngineError`] variant with no wildcard, so
//! a variant added later does not compile until someone decides here whether
//! it has a remediation or why it has none. [`samples`] builds one value of
//! each variant that can be built from this crate's dependencies, and the test
//! holds each value to its expectation. A variant whose payload cannot be
//! built here is [`Expectation::Unsampled`], with the reason; the others that
//! are known to have no remediation are [`Expectation::Empty`], each with its
//! reason. Both lists are reported to the planner as follow-ups, and neither
//! is an excuse for a new gap: a new empty answer needs a reason that says why
//! the caller cannot be told more.

use vsift::{
    EngineError, ExecutableRejection, FailureCode, JobId, JobState, OpenSessionError,
    PendingTranscription, RuntimeDependency, SessionId, SourceProbeError, WorkerFailure,
};

use super::CommandFailure;

/// What a variant is held to.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Expectation {
    /// The conversion gives a remediation.
    Remediation,
    /// The conversion gives none, for the reason written here: either the
    /// caller already holds the information (its own number is out of
    /// range), or the command that meets the error adds the text itself, or
    /// nothing a caller can do is known yet. Each is a candidate follow-up.
    Empty(&'static str),
    /// A value of the variant is not built here: its payload type is not
    /// constructible from this crate's dependencies. Its remediation is
    /// pinned where the payload is built.
    Unsampled(&'static str),
}

const OWN_ARGUMENT: &str = "the caller's own number or choice is out of range, and the command's \
    help states the range";
const NEEDS_COMMAND_TEXT: &str = "the command that meets it adds the text (evidence, candidates, \
    changes or speakers); the base conversion has none";
const INTERNAL: &str = "an internal invariant, which nothing a caller can do would change";
const PAYLOAD: &str = "its payload cannot be built from the command line crate";

const CAUSES: &str = "its answer depends on the cause, and each cause is sampled below by its own \
    value";
const PINNED_ELSEWHERE: &str = "pinned by its own module's tests, where its payload can be built";

/// The expectation of each variant. No wildcard: a new variant is a compile
/// error here until it is decided.
#[allow(
    clippy::too_many_lines,
    reason = "One exhaustive match is what makes a new variant a compile error"
)]
const fn expectation(error: &EngineError) -> Expectation {
    use Expectation::{Empty, Remediation, Unsampled};
    match error {
        EngineError::MediaToolUnavailable(_)
        | EngineError::TranscriptUnavailable
        | EngineError::TranscriptPending { .. }
        | EngineError::UnrestrictedCleanRejected
        | EngineError::ModelNotSelected
        | EngineError::ManagedInstallBusy
        | EngineError::ManagedStorageUnavailable
        | EngineError::ArtifactDirectoryNotAbsolute
        | EngineError::LocalAsrToolUnavailable(_)
        | EngineError::LocalAsrModelUnavailable
        | EngineError::LocalAsrModelNotPinned
        | EngineError::ModelNotReviewed
        | EngineError::NoAudioStream
        | EngineError::TranscriptRevisionNotFound
        | EngineError::DiarizerUnavailable
        | EngineError::SpeakerRecordNotFound
        | EngineError::VisualToolUnavailable(_)
        | EngineError::NoVideoStream
        | EngineError::UnsupportedVideoStream
        | EngineError::CandidateCursorWithoutIndex
        | EngineError::JobBusy { .. }
        | EngineError::TranscriptionRunning { .. }
        | EngineError::RevisionLeftOpen { .. }
        | EngineError::SpeakersRevisionOpen { .. }
        | EngineError::IdempotencyConflict { .. }
        | EngineError::JobCancelled { .. }
        | EngineError::RetranscriptionSuperseded { .. }
        | EngineError::JobNotResumable { .. }
        | EngineError::JobInterrupted { .. }
        | EngineError::JobSessionNotOpen { .. }
        | EngineError::JobRecordedWithAnotherRecognizer { .. }
        | EngineError::JobNotFound
        | EngineError::SessionNotPublished(_)
        | EngineError::WorkspaceNotDurable
        | EngineError::AdmissionExceedsCapacity { .. }
        | EngineError::AdmissionBusy { .. }
        | EngineError::Worker(_)
        | EngineError::TermsNeedWhisper
        | EngineError::LanguageNeedsWhisper => Remediation,
        EngineError::InvalidTimeRange
        | EngineError::InvalidPageLimit
        | EngineError::RangeOutsideSource
        | EngineError::InvalidSpeakerCount
        | EngineError::InvalidSpeakerLabel
        | EngineError::InvalidSpeakerName => Empty(OWN_ARGUMENT),
        EngineError::SessionIndexInconsistent
        | EngineError::ReviewedPolicyInvalid
        | EngineError::Clock(_)
        | EngineError::Identifier(_)
        | EngineError::TranscriptAssembly(_)
        | EngineError::JobInvariant => Empty(INTERNAL),
        EngineError::EvidenceNotFound
        | EngineError::EvidenceKindMismatch
        | EngineError::CropOutsideParent
        | EngineError::NavigationRangeTooLong
        | EngineError::AudioRangeTooShort
        | EngineError::CandidateNotFound
        | EngineError::EvidenceBudgetExhausted
        | EngineError::EvidenceAssembly => Empty(NEEDS_COMMAND_TEXT),
        EngineError::Storage(_) => {
            Empty("a storage fault: the code says what class it is, and no caller action is known")
        }
        EngineError::WorkingDirectoryUnavailable => {
            Empty("the working directory is the host's, and a caller cannot change it")
        }
        EngineError::DependencyNotSelected(_) => Empty(
            "reached through a command that names the tool it needs; the base conversion has \
             no text",
        ),
        EngineError::Executable(_) => Empty(
            "a path the caller gave is not an absolute regular file; the setup command's help \
             says what it takes",
        ),
        EngineError::RetranscriptionPublishedDiffers { .. } => Empty(
            "an integrity failure of the published transcript; the code says so and no caller \
             action is known",
        ),
        EngineError::OpenSession(_)
        | EngineError::TranscriptSource(_)
        | EngineError::SourceProbe(_) => Unsampled(CAUSES),
        EngineError::Watch(_)
        | EngineError::WatchFailedAfterKeep(_)
        | EngineError::SpeakerLabels(_) => Unsampled(PINNED_ELSEWHERE),
        EngineError::SessionRoot(_)
        | EngineError::TranscriptRejected(_)
        | EngineError::TranscriptQuery(_)
        | EngineError::UserConfiguration(_)
        | EngineError::SavedPlanRejected(_)
        | EngineError::PlanAcceptance(_)
        | EngineError::ManagedLifecycle(_)
        | EngineError::MediaToolVerificationFailed(_)
        | EngineError::LocalAsrVerificationFailed(_)
        | EngineError::LocalAsrFailed(_)
        | EngineError::LocalAsrOutputUnusable { .. }
        | EngineError::SearchQueryRejected(_)
        | EngineError::CandidateQuery(_)
        | EngineError::ScreenChangeQuery(_)
        | EngineError::VisualAnalysisStopped(_)
        | EngineError::Ocr(_)
        | EngineError::BundleSearch(_)
        | EngineError::Clocks(_)
        | EngineError::VisualIndexBuild(_)
        | EngineError::FrameNotSelected(_)
        | EngineError::InvalidNavigation(_)
        | EngineError::EvidenceMedia(_)
        | EngineError::IsolationUnavailable(_) => Unsampled(PAYLOAD),
    }
}

/// One value of each variant that can be built here, and every cause of the
/// variants whose remediation depends on it.
fn samples() -> Result<Vec<EngineError>, Box<dyn std::error::Error>> {
    let session = SessionId::parse("ses_0123456789abcdef0123456789abcdef")?;
    let job = JobId::parse("job_0123456789abcdef0123456789abcdef")?;
    let mut samples = vec![
        EngineError::WorkingDirectoryUnavailable,
        EngineError::MediaToolUnavailable(RuntimeDependency::Ffmpeg),
        EngineError::TranscriptUnavailable,
        EngineError::InvalidTimeRange,
        EngineError::InvalidPageLimit,
        EngineError::UnrestrictedCleanRejected,
        EngineError::TermsNeedWhisper,
        EngineError::LanguageNeedsWhisper,
        EngineError::SessionIndexInconsistent,
        EngineError::DependencyNotSelected(RuntimeDependency::Ffmpeg),
        EngineError::ModelNotSelected,
        EngineError::Executable(ExecutableRejection::NotAbsolute),
        EngineError::ReviewedPolicyInvalid,
        EngineError::ManagedInstallBusy,
        EngineError::ManagedStorageUnavailable,
        EngineError::ArtifactDirectoryNotAbsolute,
        EngineError::LocalAsrToolUnavailable(RuntimeDependency::Whisper),
        EngineError::LocalAsrModelUnavailable,
        EngineError::LocalAsrModelNotPinned,
        EngineError::ModelNotReviewed,
        EngineError::NoAudioStream,
        EngineError::RangeOutsideSource,
        EngineError::TranscriptRevisionNotFound,
        EngineError::DiarizerUnavailable,
        EngineError::InvalidSpeakerCount,
        EngineError::InvalidSpeakerLabel,
        EngineError::InvalidSpeakerName,
        EngineError::SpeakerRecordNotFound,
        EngineError::VisualToolUnavailable(RuntimeDependency::Ffmpeg),
        EngineError::NoVideoStream,
        EngineError::UnsupportedVideoStream,
        EngineError::CandidateCursorWithoutIndex,
        EngineError::EvidenceNotFound,
        EngineError::EvidenceKindMismatch,
        EngineError::CropOutsideParent,
        EngineError::NavigationRangeTooLong,
        EngineError::AudioRangeTooShort,
        EngineError::CandidateNotFound,
        EngineError::EvidenceBudgetExhausted,
        EngineError::EvidenceAssembly,
        EngineError::JobNotFound,
        EngineError::JobInvariant,
        EngineError::WorkspaceNotDurable,
        EngineError::AdmissionExceedsCapacity {
            weight: 2,
            capacity: 1,
        },
        EngineError::AdmissionBusy { retry_after_ms: 1 },
        EngineError::Worker(WorkerFailure::Busy),
        EngineError::JobBusy { job: job.clone() },
        EngineError::IdempotencyConflict { job: job.clone() },
        EngineError::JobCancelled { job: job.clone() },
        EngineError::RetranscriptionSuperseded { job: job.clone() },
        EngineError::RetranscriptionPublishedDiffers { job: job.clone() },
        EngineError::JobNotResumable {
            job: job.clone(),
            state: JobState::Queued,
        },
        EngineError::SourceProbe(SourceProbeError::InvalidSource),
        EngineError::OpenSession(OpenSessionError::InvalidSource),
        EngineError::OpenSession(OpenSessionError::SourceProbe(
            SourceProbeError::InvalidSource,
        )),
    ];
    for progress in [
        PendingTranscription::Running,
        PendingTranscription::Queued,
        PendingTranscription::Interrupted,
    ] {
        samples.push(EngineError::TranscriptPending {
            session: session.clone(),
            job: job.clone(),
            progress,
        });
    }
    for build in [
        |session: SessionId, job: JobId| EngineError::TranscriptionRunning { session, job },
        |session: SessionId, job: JobId| EngineError::RevisionLeftOpen { session, job },
        |session: SessionId, job: JobId| EngineError::SpeakersRevisionOpen { session, job },
        |session: SessionId, job: JobId| EngineError::JobInterrupted { session, job },
        |session: SessionId, job: JobId| EngineError::JobSessionNotOpen { session, job },
        |session: SessionId, job: JobId| EngineError::JobRecordedWithAnotherRecognizer {
            session,
            job,
        },
    ] {
        samples.push(build(session.clone(), job.clone()));
    }
    Ok(samples)
}

/// Every sampled error has what its expectation says, and the three variants
/// whose sampled values hide their cause are held through their causes.
#[test]
fn every_reachable_error_has_a_remediation_or_a_written_reason()
-> Result<(), Box<dyn std::error::Error>> {
    let mut problems = Vec::new();
    for error in samples()? {
        let described = format!("{error:?}");
        let summary = CommandFailure::from(error.clone())
            .summary()
            .map(str::to_owned);
        match (expectation(&error), summary) {
            (Expectation::Remediation, Some(text)) if !text.trim().is_empty() => {}
            (Expectation::Remediation, _) => {
                problems.push(format!("{described}: expected a remediation, has none"));
            }
            (Expectation::Empty(_), Some(_)) => problems.push(format!(
                "{described}: has a remediation now; move it out of the empty list"
            )),
            (Expectation::Empty(_) | Expectation::Unsampled(_), _) => {}
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// The causes that give `INVALID_SOURCE` for a file that cannot be opened as a
/// video all say which formats are opened (gap 14 of A1's run 3), and the codes stay.
#[test]
fn every_cause_of_an_unopenable_video_says_what_vsift_opens() {
    for error in [
        EngineError::OpenSession(OpenSessionError::InvalidSource),
        EngineError::OpenSession(OpenSessionError::SourceProbe(
            SourceProbeError::InvalidSource,
        )),
        EngineError::SourceProbe(SourceProbeError::InvalidSource),
        EngineError::UnsupportedVideoStream,
    ] {
        let failure = CommandFailure::from(error);
        assert_eq!(failure.code, FailureCode::InvalidSource);
        assert_eq!(
            failure.summary(),
            Some(vsift_contract::SOURCE_NOT_A_VIDEO_REMEDIATION)
        );
    }
}

/// Every exception to "has a remediation" says why, so the list a report
/// hands the planner is made of reasons and not of blanks.
#[test]
fn every_exception_gives_its_reason() -> Result<(), Box<dyn std::error::Error>> {
    for error in samples()? {
        if let Expectation::Empty(reason) | Expectation::Unsampled(reason) = expectation(&error) {
            assert!(reason.trim().len() > 20, "{error:?}: {reason:?}");
        }
    }
    Ok(())
}
