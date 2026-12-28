//! Stored shapes of a job: its record (`job.json`), an operation binding
//! (`jobs/by-operation/<op>.json`), its root index entry, its chunk
//! checkpoints (`chunks/<ordinal>.json`) and, for a `prepare` job, its
//! progress record (`progress.json`, ADR 0033), each strictly versioned (ADR
//! 0020 section 4).
//!
//! Every shape is decoded with unknown fields rejected and every value
//! validated; a newer schema version is reported as such. A job record whose
//! identity does not derive from its own keys is an integrity failure, so a
//! record copied from another job cannot answer for it. A checkpoint that
//! fails any check is unusable and is redone, never repaired (S-08).

use serde::{Deserialize, Serialize};
use vsift_application::{
    JobCommit, JobRecord, JobRequest, PrepareProgress, RequestDigest, SessionStorageError,
    StreamProgress, job_id as derive_job_id,
};
use vsift_domain::{
    AttemptFailure, CheckpointOutcome, ChunkCheckpoint, ChunkTime, CueText, DecodedAgain,
    DetectionProbability, DetectionReading, FailureCode, JobId, JobKind, JobMode, JobState,
    LanguageCheck, LanguageChoice, LanguageTag, MAX_JOB_ATTEMPTS, MAX_PLANNED_CHUNKS,
    MAX_PROVIDER_SEGMENTS, MAX_PROVIDER_TOKENS, MediaProgress, MediaTime, OperationId,
    OperationKey, PrepareStream, ProgressStage, ProgressUpdate, PromptTerms, ProviderChunkOutput,
    ProviderOutputError, ProviderSegment, ProviderToken, ProviderTokenKind, RecognitionKey,
    RecognitionShare, ReplacingAnswer, SessionId, Sha256Hex, SpokenLanguage, StorageGeneration,
    TimeRange, TranscriptRevisionId,
};

use super::{MetadataVersion, STORAGE_SCHEMA_VERSION, sha256_hex, stored::parse_versioned_json};

/// Largest chunk checkpoint file.
pub(super) const MAX_CHECKPOINT_BYTES: u64 = 256 * 1024;
/// Most operation ids one job record lists.
const MAX_OPERATION_IDS: usize = vsift_application::MAX_JOB_OPERATION_IDS;

/// A half-open microsecond range as stored.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredRange {
    from_us: u64,
    to_us: u64,
}

impl StoredRange {
    const fn of(range: TimeRange) -> Self {
        Self {
            from_us: range.start().as_micros(),
            to_us: range.end().as_micros(),
        }
    }

    fn range(self) -> Option<TimeRange> {
        TimeRange::new(
            MediaTime::from_micros(self.from_us),
            MediaTime::from_micros(self.to_us),
        )
        .ok()
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredJobRequest {
    range: Option<StoredRange>,
    /// The mode of a `prepare` job (ADR 0033); absent for every other kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    mode: Option<String>,
    /// The share a retranscription recognises with when it is not the whole
    /// (ADR 0033, D4: a watched run's `leaving_one_free`); absent otherwise,
    /// so every record written before it reads as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    share: Option<String>,
    /// The window a `prepare` job transcribes first (ADR 0033, D5); absent
    /// without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    first: Option<StoredRange>,
    /// The person's terms the job's recognition is prompted with (ADR 0040),
    /// in the order given; absent without terms, so every other record is
    /// written as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    terms: Option<Vec<String>>,
    /// What the person said of the recording's language (story Q23): one of
    /// the recogniser's codes, or `auto` when they asked for it to be found
    /// afresh; absent when they said nothing, so every other record is written
    /// as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language: Option<String>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredFailure {
    chunk: Option<u32>,
    code: String,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredCommit {
    operation_id: String,
    observed_generation: u64,
    revision_id: String,
}

/// `job.json` v1.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredJob {
    schema_version: u16,
    job_id: String,
    session_id: String,
    kind: String,
    request_digest: String,
    operation_key: String,
    recognition_key: String,
    request: StoredJobRequest,
    /// Added in P10 PR 3; absent from records written before it (P10 PR 2
    /// builds reject records that have it, and sessions are disposable).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    planned_chunks: Option<u32>,
    operation_ids: Vec<String>,
    state: String,
    epoch: u32,
    attempt: u32,
    failures: Vec<StoredFailure>,
    commit: Option<StoredCommit>,
    created_at_unix_seconds: u64,
    updated_at_unix_seconds: u64,
}

impl MetadataVersion for StoredJob {
    fn schema_version(&self) -> u16 {
        self.schema_version
    }
}

/// Encodes a job record.
///
/// # Errors
///
/// [`SessionStorageError::Io`] only if serialisation failed.
pub(super) fn encode_job(record: &JobRecord) -> Result<Vec<u8>, SessionStorageError> {
    let stored = StoredJob {
        schema_version: STORAGE_SCHEMA_VERSION,
        job_id: record.job_id.as_str().to_owned(),
        session_id: record.session_id.as_str().to_owned(),
        kind: record.request.kind().identifier().to_owned(),
        request_digest: record.request_digest.as_str().to_owned(),
        operation_key: record.operation_key.as_str().to_owned(),
        recognition_key: record.recognition_key.as_str().to_owned(),
        request: StoredJobRequest {
            range: record.request.range().map(StoredRange::of),
            mode: record
                .request
                .mode()
                .map(|mode| mode.identifier().to_owned()),
            share: record
                .request
                .share()
                .filter(|share| *share != RecognitionShare::Whole)
                .map(|share| share.identifier().to_owned()),
            first: record.request.first().map(StoredRange::of),
            terms: record.request.terms().map(|terms| terms.terms().to_vec()),
            language: record.request.language().code().map(str::to_owned),
        },
        planned_chunks: record.planned_chunks,
        operation_ids: record
            .operation_ids
            .iter()
            .map(|id| id.as_str().to_owned())
            .collect(),
        state: record.state.identifier().to_owned(),
        epoch: record.epoch,
        attempt: record.attempt,
        failures: record
            .failures
            .iter()
            .map(|failure| StoredFailure {
                chunk: failure.chunk,
                code: failure.code.identifier().to_owned(),
            })
            .collect(),
        commit: record.commit.as_ref().map(|commit| StoredCommit {
            operation_id: commit.operation_id.as_str().to_owned(),
            observed_generation: commit.observed_generation.value(),
            revision_id: commit.revision_id.as_str().to_owned(),
        }),
        created_at_unix_seconds: record.created_at_unix_seconds,
        updated_at_unix_seconds: record.updated_at_unix_seconds,
    };
    serde_json::to_vec(&stored).map_err(|_| SessionStorageError::Io)
}

fn parse_code(identifier: &str) -> Option<FailureCode> {
    FailureCode::ALL
        .into_iter()
        .find(|code| code.identifier() == identifier)
}

/// Decodes the record of `job_id` in `session_id`.
///
/// # Errors
///
/// [`SessionStorageError::UnsupportedVersion`] for a newer record and
/// [`SessionStorageError::IntegrityFailure`] for anything else that is not a
/// valid record of exactly this job.
pub(super) fn decode_job(
    bytes: &[u8],
    job_id: &JobId,
    session_id: &SessionId,
) -> Result<JobRecord, SessionStorageError> {
    let stored: StoredJob = parse_versioned_json(bytes)?;
    validate_job(stored, job_id, session_id).ok_or(SessionStorageError::IntegrityFailure)
}

/// The stored terms of a job, held to the rules they were accepted under: a
/// list that would be refused, trimmed or merged today is damage.
fn stored_prompt_terms(stored: &[String]) -> Option<PromptTerms> {
    let terms = PromptTerms::from_terms(stored).ok()?;
    (terms.terms() == stored).then_some(terms)
}

/// What a stored job was asked for; `None` when a member does not belong to
/// its kind or does not parse.
fn validate_request(
    kind: JobKind,
    stored: StoredJobRequest,
    planned_chunks: Option<u32>,
) -> Option<JobRequest> {
    let terms = match &stored.terms {
        Some(stored_terms) => Some(stored_prompt_terms(stored_terms)?),
        None => None,
    };
    let language = match stored.language.as_deref() {
        Some(code) => LanguageChoice::parse(code)?,
        None => LanguageChoice::Unsaid,
    };
    Some(match (kind, stored.mode) {
        (JobKind::Retranscribe, None) if stored.first.is_none() => {
            JobRequest::Retranscribe {
                range: match stored.range {
                    Some(range) => Some(range.range()?),
                    None => None,
                },
                // Only a share other than the whole is written.
                share: match stored.share.as_deref() {
                    None => RecognitionShare::Whole,
                    Some(identifier) => RecognitionShare::parse(identifier)
                        .filter(|share| *share != RecognitionShare::Whole)?,
                },
                terms,
                language,
            }
        }
        // A `prepare` job prepares the whole session and plans no chunks.
        (JobKind::Prepare, Some(mode))
            if stored.range.is_none() && stored.share.is_none() && planned_chunks.is_none() =>
        {
            JobRequest::Prepare {
                mode: JobMode::parse(&mode)?,
                first: match stored.first {
                    // A first window longer than the bound is damage, not a
                    // window to drop.
                    Some(first) => Some(Some(first.range()?).filter(|first| {
                        first.duration_micros() <= vsift_domain::MAX_FIRST_WINDOW_MICROS
                    })?),
                    None => None,
                },
                terms,
                language,
            }
        }
        _ => return None,
    })
}

fn validate_job(stored: StoredJob, job_id: &JobId, session_id: &SessionId) -> Option<JobRecord> {
    if stored.job_id != job_id.as_str() || stored.session_id != session_id.as_str() {
        return None;
    }
    let kind = JobKind::parse(&stored.kind)?;
    let request = validate_request(kind, stored.request, stored.planned_chunks)?;
    let operation_key = OperationKey::parse(stored.operation_key).ok()?;
    // The identity must derive from the record's own keys.
    if derive_job_id(session_id, &operation_key).ok()? != *job_id {
        return None;
    }
    if stored.operation_ids.len() > MAX_OPERATION_IDS
        || stored.attempt > MAX_JOB_ATTEMPTS
        || stored.failures.len() > vsift_application::MAX_RECORDED_FAILURES
        || stored.created_at_unix_seconds > stored.updated_at_unix_seconds
        || stored.planned_chunks.is_some_and(|planned| {
            planned == 0
                || usize::try_from(planned).map_or(true, |planned| planned > MAX_PLANNED_CHUNKS)
        })
    {
        return None;
    }
    let mut operation_ids = Vec::with_capacity(stored.operation_ids.len());
    for id in stored.operation_ids {
        let id = OperationId::parse(id).ok()?;
        if operation_ids.contains(&id) {
            return None;
        }
        operation_ids.push(id);
    }
    let state = JobState::parse(&stored.state)?;
    let mut failures = Vec::with_capacity(stored.failures.len());
    for failure in stored.failures {
        failures.push(AttemptFailure {
            chunk: failure.chunk,
            code: parse_code(&failure.code)?,
        });
    }
    let commit = match stored.commit {
        Some(commit) => Some(JobCommit {
            operation_id: OperationId::parse(commit.operation_id).ok()?,
            observed_generation: StorageGeneration::from_value(commit.observed_generation),
            revision_id: TranscriptRevisionId::parse(commit.revision_id).ok()?,
        }),
        None => None,
    };
    // Only a committing or succeeded job records the publication it made.
    if commit.is_some() != matches!(state, JobState::Committing | JobState::Succeeded) {
        return None;
    }
    Some(JobRecord {
        job_id: job_id.clone(),
        session_id: session_id.clone(),
        request_digest: RequestDigest::new(Sha256Hex::parse(stored.request_digest).ok()?),
        operation_key,
        recognition_key: RecognitionKey::new(Sha256Hex::parse(stored.recognition_key).ok()?),
        request,
        planned_chunks: stored.planned_chunks,
        operation_ids,
        state,
        epoch: stored.epoch,
        attempt: stored.attempt,
        failures,
        commit,
        created_at_unix_seconds: stored.created_at_unix_seconds,
        updated_at_unix_seconds: stored.updated_at_unix_seconds,
    })
}

/// `jobs/by-operation/<op>.json` v1: the job an operation id is bound to.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredBinding {
    schema_version: u16,
    operation_id: String,
    job_id: String,
}

impl MetadataVersion for StoredBinding {
    fn schema_version(&self) -> u16 {
        self.schema_version
    }
}

impl StoredBinding {
    pub(super) fn new(operation_id: &OperationId, job_id: &JobId) -> Self {
        Self {
            schema_version: STORAGE_SCHEMA_VERSION,
            operation_id: operation_id.as_str().to_owned(),
            job_id: job_id.as_str().to_owned(),
        }
    }

    /// The bound job, if the binding is exactly for `operation_id`.
    pub(super) fn job(&self, operation_id: &OperationId) -> Option<JobId> {
        (self.operation_id == operation_id.as_str())
            .then(|| JobId::parse(self.job_id.as_str()).ok())
            .flatten()
    }
}

/// `job-index/<bucket>/<job_id>.json` v1: the session a job belongs to.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StoredJobIndex {
    schema_version: u16,
    session_id: String,
}

impl MetadataVersion for StoredJobIndex {
    fn schema_version(&self) -> u16 {
        self.schema_version
    }
}

impl StoredJobIndex {
    pub(super) fn new(session_id: &SessionId) -> Self {
        Self {
            schema_version: STORAGE_SCHEMA_VERSION,
            session_id: session_id.as_str().to_owned(),
        }
    }

    pub(super) fn session(&self) -> Option<SessionId> {
        SessionId::parse(self.session_id.as_str()).ok()
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredToken {
    kind: String,
    /// The probability's IEEE 754 bits: a decimal round trip could change
    /// the last digit, and with it the resumed revision.
    probability_bits: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredSegment {
    start_us: u64,
    end_us: u64,
    text: Option<String>,
    /// The provider's original text, only when it differs from `text`.
    original: Option<String>,
    tokens: Vec<StoredToken>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredOutput {
    language: Option<String>,
    segments: Vec<StoredSegment>,
    /// The stretches where the chunk's first decoding wrote a suspected loop, or
    /// since story Q25 other words beside it, which this output, the second
    /// decoding, left with no words (decoding profile `r0-v2`, #678). Written only when there is one, so every other
    /// checkpoint is written as before; inside the payload, so its digest
    /// guards it like the output. A release before `0.4.1` reads a checkpoint
    /// that has it as damaged and recognises the chunk again, which it would
    /// do anyway: the decoding profile is part of the recognition key.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dropped_loop: Vec<StoredRange>,
    /// The audible parts of the stretch after the chunk's last words (story
    /// Q19), judged from its audio when it was recognised: none, one or two.
    /// **Always written, and required on reading**, unlike `dropped_loop`: an
    /// empty list says the chunk was judged and has none, and a checkpoint
    /// without the member was written before the judgement existed, so it is
    /// read as damaged and the chunk is recognised again, rather than reused
    /// as if its tail had been judged. A release before it reads the member as
    /// damage too and recognises the chunk again. Inside the payload, so its
    /// digest guards it.
    audible_tail: Vec<StoredRange>,
    /// What was asked about the chunk's language after this answer (decoding
    /// profile `r0-v3`, story Q23); absent when nothing was. Inside the
    /// payload, so its digest guards it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    language_check: Option<StoredLanguageCheck>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredLanguageCheck {
    /// Millionths; `null` when the recognizer could not tell.
    probability_millionths: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    again: Option<StoredDecodedAgain>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredDecodedAgain {
    language: String,
    /// `null` when no answer in that language could replace the first one. It
    /// is an output like the first, and holds no language check of its own.
    answer: Option<Box<StoredOutput>>,
}

/// `chunks/<ordinal>.json` v1.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredCheckpoint {
    schema_version: u16,
    recognition_key: String,
    ordinal: u32,
    planned_range: StoredRange,
    outcome: String,
    audio: Option<StoredRange>,
    payload_sha256: Option<String>,
    payload: Option<String>,
}

impl MetadataVersion for StoredCheckpoint {
    fn schema_version(&self) -> u16 {
        self.schema_version
    }
}

/// The 1-based ordinal a chunk's checkpoint is stored under.
pub(super) fn checkpoint_ordinal(index: u32) -> Option<u32> {
    index.checked_add(1)
}

/// The checkpoint file name of `ordinal`.
pub(super) fn checkpoint_name(ordinal: u32) -> String {
    format!("{ordinal:05}.json")
}

fn token_kind(kind: ProviderTokenKind) -> &'static str {
    match kind {
        ProviderTokenKind::Text => "text",
        ProviderTokenKind::Special => "special",
    }
}

impl StoredOutput {
    fn of(
        output: &ProviderChunkOutput,
        dropped_loop: &[TimeRange],
        audible_tail: &[TimeRange],
    ) -> Self {
        Self {
            dropped_loop: dropped_loop.iter().copied().map(StoredRange::of).collect(),
            audible_tail: audible_tail.iter().copied().map(StoredRange::of).collect(),
            language_check: None,
            language: output.language.as_ref().map(|tag| tag.as_str().to_owned()),
            segments: output
                .segments
                .iter()
                .map(|segment| StoredSegment {
                    start_us: segment.start.as_micros(),
                    end_us: segment.end.as_micros(),
                    text: segment.text.as_ref().map(|text| text.text().to_owned()),
                    original: segment
                        .text
                        .as_ref()
                        .and_then(|text| text.original().map(str::to_owned)),
                    tokens: segment
                        .tokens
                        .iter()
                        .map(|token| StoredToken {
                            kind: token_kind(token.kind).to_owned(),
                            probability_bits: token.probability.to_bits(),
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

impl StoredLanguageCheck {
    fn of(check: &LanguageCheck) -> Self {
        Self {
            probability_millionths: match check.reading {
                DetectionReading::Read(value) => Some(value.millionths()),
                DetectionReading::Unreadable => None,
            },
            again: check.again.as_ref().map(|again| StoredDecodedAgain {
                language: again.language.code().to_owned(),
                answer: again.answer.as_ref().map(|answer| {
                    Box::new(StoredOutput::of(
                        &answer.output,
                        &answer.dropped_loop,
                        &answer.audible_tail,
                    ))
                }),
            }),
        }
    }

    /// The check, or `None` for one no run writes: a value above one, a
    /// language the recogniser does not have, or an answer with a check of its
    /// own.
    fn check(self) -> Option<LanguageCheck> {
        let reading = match self.probability_millionths {
            Some(value) => DetectionReading::Read(DetectionProbability::from_millionths(value)?),
            None => DetectionReading::Unreadable,
        };
        let again = match self.again {
            Some(again) => Some(DecodedAgain {
                language: SpokenLanguage::parse(&again.language)?,
                answer: match again.answer {
                    Some(stored) if stored.language_check.is_none() => {
                        let (output, dropped_loop, audible_tail) = stored.output()?;
                        Some(ReplacingAnswer {
                            output,
                            dropped_loop,
                            audible_tail,
                        })
                    }
                    Some(_) => return None,
                    None => None,
                },
            }),
            None => None,
        };
        Some(LanguageCheck { reading, again })
    }
}

/// Encodes a checkpoint; `None` only if serialisation failed.
pub(super) fn encode_checkpoint(checkpoint: &ChunkCheckpoint) -> Option<Vec<u8>> {
    let (outcome, audio, payload) = match checkpoint.outcome() {
        CheckpointOutcome::NoAudio => ("no_audio", None, None),
        CheckpointOutcome::Silent { audio } => ("silent", Some(StoredRange::of(*audio)), None),
        // The reason travels as the payload, under its own digest like any
        // other, so a damaged one is an unusable checkpoint and is redone.
        CheckpointOutcome::Unusable { audio, error } => (
            "unusable",
            Some(StoredRange::of(*audio)),
            Some(error.identifier().to_owned()),
        ),
        CheckpointOutcome::Recognised {
            audio,
            output,
            dropped_loop,
            audible_tail,
        } => {
            let mut stored = StoredOutput::of(output, dropped_loop, audible_tail);
            stored.language_check = checkpoint.language_check().map(StoredLanguageCheck::of);
            let payload = serde_json::to_string(&stored).ok()?;
            ("recognised", Some(StoredRange::of(*audio)), Some(payload))
        }
    };
    let stored = StoredCheckpoint {
        schema_version: STORAGE_SCHEMA_VERSION,
        recognition_key: checkpoint.key().as_str().to_owned(),
        ordinal: checkpoint_ordinal(checkpoint.index())?,
        planned_range: StoredRange::of(checkpoint.window()),
        outcome: outcome.to_owned(),
        audio,
        payload_sha256: payload.as_deref().map(|text| sha256_hex(text.as_bytes())),
        payload,
    };
    serde_json::to_vec(&stored).ok()
}

/// Decodes the checkpoint stored as `ordinal`, or `None` when it is not a
/// valid checkpoint v1 of that ordinal: truncated, forged, a payload that
/// does not match its digest, out of bounds, or a newer version.
pub(super) fn decode_checkpoint(bytes: &[u8], ordinal: u32) -> Option<ChunkCheckpoint> {
    let stored: StoredCheckpoint = parse_versioned_json(bytes).ok()?;
    if stored.ordinal != ordinal || ordinal == 0 {
        return None;
    }
    let key = RecognitionKey::new(Sha256Hex::parse(stored.recognition_key).ok()?);
    let window = stored.planned_range.range()?;
    let mut language_check = None;
    let outcome = match (stored.outcome.as_str(), stored.audio, stored.payload) {
        ("no_audio", None, None) if stored.payload_sha256.is_none() => CheckpointOutcome::NoAudio,
        ("silent", Some(audio), None) if stored.payload_sha256.is_none() => {
            CheckpointOutcome::Silent {
                audio: audio.range()?,
            }
        }
        ("recognised", Some(audio), Some(payload)) => {
            if stored.payload_sha256.as_deref() != Some(sha256_hex(payload.as_bytes()).as_str()) {
                return None;
            }
            let mut stored: StoredOutput = serde_json::from_str(&payload).ok()?;
            language_check = match stored.language_check.take() {
                Some(check) => Some(check.check()?),
                None => None,
            };
            let (output, dropped_loop, audible_tail) = stored.output()?;
            CheckpointOutcome::Recognised {
                audio: audio.range()?,
                output,
                dropped_loop,
                audible_tail,
            }
        }
        ("unusable", Some(audio), Some(payload)) => {
            if stored.payload_sha256.as_deref() != Some(sha256_hex(payload.as_bytes()).as_str()) {
                return None;
            }
            CheckpointOutcome::Unusable {
                audio: audio.range()?,
                error: ProviderOutputError::parse(&payload)?,
            }
        }
        _ => return None,
    };
    Some(
        ChunkCheckpoint::from_parts(key, ordinal - 1, window, outcome)
            .with_language_check(language_check),
    )
}

impl StoredOutput {
    /// The raw output, the dropped loop's stretches and the audible tail of a
    /// `recognised` payload, or `None` for one that is not valid. The gap of a
    /// dropped loop is cut from the first answer's segments, at most once more for
    /// each segment of the answer that replaced it, so more stretches than twice
    /// [`MAX_PROVIDER_SEGMENTS`] is damage, and an audible tail has at most two
    /// parts.
    fn output(self) -> Option<(ProviderChunkOutput, Vec<TimeRange>, Vec<TimeRange>)> {
        let stored = self;
        if stored.segments.len() > MAX_PROVIDER_SEGMENTS
            || stored.dropped_loop.len() > 2 * MAX_PROVIDER_SEGMENTS
            || stored.audible_tail.len() > 2
        {
            return None;
        }
        let audible_tail = stored
            .audible_tail
            .into_iter()
            .map(StoredRange::range)
            .collect::<Option<Vec<TimeRange>>>()?;
        let dropped_loop = stored
            .dropped_loop
            .into_iter()
            .map(StoredRange::range)
            .collect::<Option<Vec<TimeRange>>>()?;
        let language = match stored.language {
            Some(tag) => Some(LanguageTag::parse(tag).ok()?),
            None => None,
        };
        let mut segments = Vec::with_capacity(stored.segments.len());
        for segment in stored.segments {
            if segment.tokens.len() > MAX_PROVIDER_TOKENS {
                return None;
            }
            let text = match (segment.text, segment.original) {
                (Some(text), original) => {
                    let original = original.unwrap_or_else(|| text.clone());
                    Some(CueText::new(text, original).ok()?)
                }
                (None, None) => None,
                (None, Some(_)) => return None,
            };
            let mut tokens = Vec::with_capacity(segment.tokens.len());
            for token in segment.tokens {
                tokens.push(ProviderToken {
                    kind: match token.kind.as_str() {
                        "text" => ProviderTokenKind::Text,
                        "special" => ProviderTokenKind::Special,
                        _ => return None,
                    },
                    probability: f64::from_bits(token.probability_bits),
                });
            }
            segments.push(ProviderSegment {
                start: ChunkTime::from_micros(segment.start_us),
                end: ChunkTime::from_micros(segment.end_us),
                text,
                tokens,
            });
        }
        Some((
            ProviderChunkOutput { language, segments },
            dropped_loop,
            audible_tail,
        ))
    }
}

/// Decodes a job record (`job.json` v1) of `job_id` in `session_id`, exactly
/// as the store reads one back.
///
/// Public for the `job_record` fuzz target (ADR 0016 decision 6, issue
/// #180): the record is private storage, read only after ownership and link
/// checks, but it is still untrusted input to its decoder.
///
/// # Errors
///
/// [`SessionStorageError::UnsupportedVersion`] for a newer record and
/// [`SessionStorageError::IntegrityFailure`] for anything else that is not a
/// valid record of exactly this job.
pub fn decode_job_record(
    bytes: &[u8],
    job_id: &JobId,
    session_id: &SessionId,
) -> Result<JobRecord, SessionStorageError> {
    decode_job(bytes, job_id, session_id)
}

/// Encodes a job record exactly as the store writes one.
///
/// # Errors
///
/// [`SessionStorageError::Io`] only if serialisation failed.
pub fn encode_job_record(record: &JobRecord) -> Result<Vec<u8>, SessionStorageError> {
    encode_job(record)
}

/// Decodes the chunk checkpoint stored as the 1-based `ordinal`
/// (`chunks/<ordinal>.json` v1), exactly as a resumed run reads one; `None`
/// is a checkpoint the run discards and redoes.
///
/// Public for the `chunk_checkpoint` fuzz target (issue #180).
#[must_use]
pub fn decode_chunk_checkpoint(bytes: &[u8], ordinal: u32) -> Option<ChunkCheckpoint> {
    decode_checkpoint(bytes, ordinal)
}

/// Encodes a chunk checkpoint exactly as a run stores one; `None` only if
/// serialisation failed.
#[must_use]
pub fn encode_chunk_checkpoint(checkpoint: &ChunkCheckpoint) -> Option<Vec<u8>> {
    encode_checkpoint(checkpoint)
}

#[cfg(test)]
mod tests {
    use vsift_domain::{
        CheckpointOutcome, ChunkCheckpoint, ChunkTime, CueText, DecodedAgain, DetectionProbability,
        DetectionReading, LanguageCheck, LanguageTag, MediaTime, PlannedChunk, ProviderChunkOutput,
        ProviderOutputError, ProviderSegment, ProviderToken, ProviderTokenKind, RecognitionKey,
        ReplacingAnswer, Sha256Hex, SourceSegmentId, SpokenLanguage, TimeRange,
    };

    use super::{StoredDecodedAgain, StoredLanguageCheck, decode_checkpoint, encode_checkpoint};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn recognised() -> Result<ChunkCheckpoint, Box<dyn std::error::Error>> {
        let window = TimeRange::new(
            MediaTime::from_micros(0),
            MediaTime::from_micros(30_000_000),
        )?;
        let chunk = PlannedChunk::new(SourceSegmentId::parse("sgm_0123456789abcdef")?, 0, window);
        Ok(ChunkCheckpoint::new(
            RecognitionKey::new(Sha256Hex::parse("a".repeat(64))?),
            &chunk,
            CheckpointOutcome::Recognised {
                audio: window,
                output: ProviderChunkOutput {
                    language: LanguageTag::parse("en").ok(),
                    segments: vec![
                        ProviderSegment {
                            start: ChunkTime::from_micros(1_000_000),
                            end: ChunkTime::from_micros(2_000_000),
                            text: Some(CueText::new(
                                "plain words".to_owned(),
                                "<i>plain</i> words".to_owned(),
                            )?),
                            tokens: vec![
                                ProviderToken {
                                    kind: ProviderTokenKind::Text,
                                    probability: 0.1 + 0.2,
                                },
                                ProviderToken {
                                    kind: ProviderTokenKind::Special,
                                    probability: f64::MIN_POSITIVE,
                                },
                            ],
                        },
                        ProviderSegment {
                            start: ChunkTime::from_micros(2_000_000),
                            end: ChunkTime::from_micros(2_500_000),
                            text: None,
                            tokens: Vec::new(),
                        },
                    ],
                },
                dropped_loop: Vec::new(),
                audible_tail: Vec::new(),
            },
        ))
    }

    /// The raw output survives exactly, probabilities bit for bit.
    #[test]
    fn a_checkpoint_round_trips_exactly() -> TestResult {
        let checkpoint = recognised()?;
        let bytes = encode_checkpoint(&checkpoint).ok_or("not encoded")?;
        assert_eq!(decode_checkpoint(&bytes, 1), Some(checkpoint));
        assert_eq!(decode_checkpoint(&bytes, 2), None);
        Ok(())
    }

    /// #678: the stretches of a dropped loop round-trip inside the payload,
    /// under its digest, and an empty list is not written, so every other
    /// checkpoint is stored as before.
    #[test]
    fn a_dropped_loop_round_trips_under_the_payload_digest() -> TestResult {
        let plain = recognised()?;
        let plain_bytes = encode_checkpoint(&plain).ok_or("not encoded")?;
        assert!(!String::from_utf8(plain_bytes)?.contains("dropped_loop"));
        let CheckpointOutcome::Recognised { audio, output, .. } = plain.outcome().clone() else {
            return Err("not recognised".into());
        };
        let dropped_loop = vec![
            TimeRange::new(
                MediaTime::from_micros(4_000_000),
                MediaTime::from_micros(9_000_000),
            )?,
            TimeRange::new(
                MediaTime::from_micros(12_000_000),
                MediaTime::from_micros(14_000_000),
            )?,
        ];
        let window = TimeRange::new(
            MediaTime::from_micros(0),
            MediaTime::from_micros(30_000_000),
        )?;
        let chunk = PlannedChunk::new(SourceSegmentId::parse("sgm_0123456789abcdef")?, 0, window);
        let checkpoint = ChunkCheckpoint::new(
            RecognitionKey::new(Sha256Hex::parse("a".repeat(64))?),
            &chunk,
            CheckpointOutcome::Recognised {
                audio,
                output,
                dropped_loop,
                audible_tail: Vec::new(),
            },
        );
        let bytes = encode_checkpoint(&checkpoint).ok_or("not encoded")?;
        assert_eq!(decode_checkpoint(&bytes, 1), Some(checkpoint));
        // A stretch changed without its digest is damage, not a shorter gap.
        let text = String::from_utf8(bytes)?;
        let forged = text.replacen("12000000", "13000000", 1);
        assert_ne!(forged, text);
        assert_eq!(decode_checkpoint(forged.as_bytes(), 1), None);
        Ok(())
    }

    /// Story Q23: what was asked about a chunk's language round-trips with the
    /// second answer, under the payload's digest; a chunk nothing was asked
    /// about is stored as before; and a check no run writes is damage.
    #[test]
    fn a_language_check_round_trips_under_the_payload_digest() -> TestResult {
        let plain = recognised()?;
        let plain_bytes = encode_checkpoint(&plain).ok_or("not encoded")?;
        assert!(!String::from_utf8(plain_bytes)?.contains("language_check"));
        let CheckpointOutcome::Recognised { output, .. } = plain.outcome().clone() else {
            return Err("not recognised".into());
        };
        let lost = TimeRange::new(
            MediaTime::from_micros(4_000_000),
            MediaTime::from_micros(9_000_000),
        )?;
        let sure = DetectionProbability::from_millionths(539_012).ok_or("above one")?;
        let again = |answer| {
            Some(DecodedAgain {
                language: SpokenLanguage::ENGLISH,
                answer,
            })
        };
        for check in [
            LanguageCheck {
                reading: DetectionReading::Unreadable,
                again: None,
            },
            LanguageCheck {
                reading: DetectionReading::Read(sure),
                again: again(None),
            },
            LanguageCheck {
                reading: DetectionReading::Read(sure),
                again: again(Some(ReplacingAnswer {
                    output,
                    dropped_loop: vec![lost],
                    audible_tail: vec![lost],
                })),
            },
        ] {
            let checkpoint = plain.clone().with_language_check(Some(check));
            let bytes = encode_checkpoint(&checkpoint).ok_or("not encoded")?;
            assert_eq!(decode_checkpoint(&bytes, 1), Some(checkpoint));
            let text = String::from_utf8(bytes)?;
            if text.contains("539012") {
                let forged = text.replacen("539012", "939012", 1);
                assert_eq!(decode_checkpoint(forged.as_bytes(), 1), None);
            }
        }
        for damaged in [
            StoredLanguageCheck {
                probability_millionths: Some(1_000_001),
                again: None,
            },
            StoredLanguageCheck {
                probability_millionths: None,
                again: Some(StoredDecodedAgain {
                    language: "xx".to_owned(),
                    answer: None,
                }),
            },
        ] {
            assert_eq!(damaged.check(), None);
        }
        Ok(())
    }

    /// #353: the verdict that a chunk's answer was unusable, with its reason,
    /// round-trips for every reason, and a damaged one is an unusable
    /// checkpoint (discarded and redone), never taken for a verdict.
    #[test]
    fn an_unusable_verdict_round_trips_and_a_damaged_one_is_refused() -> TestResult {
        let window = TimeRange::new(
            MediaTime::from_micros(25_000_000),
            MediaTime::from_micros(55_000_000),
        )?;
        let chunk = PlannedChunk::new(SourceSegmentId::parse("sgm_0123456789abcdef")?, 1, window);
        for error in ProviderOutputError::ALL {
            let checkpoint = ChunkCheckpoint::new(
                RecognitionKey::new(Sha256Hex::parse("a".repeat(64))?),
                &chunk,
                CheckpointOutcome::Unusable {
                    audio: window,
                    error,
                },
            );
            let bytes = encode_checkpoint(&checkpoint).ok_or("not encoded")?;
            assert_eq!(decode_checkpoint(&bytes, 2), Some(checkpoint), "{error:?}");
        }
        let bytes = encode_checkpoint(&ChunkCheckpoint::new(
            RecognitionKey::new(Sha256Hex::parse("a".repeat(64))?),
            &chunk,
            CheckpointOutcome::Unusable {
                audio: window,
                error: ProviderOutputError::TooManyRejectedSegments,
            },
        ))
        .ok_or("not encoded")?;
        let text = String::from_utf8(bytes)?;
        // A reason that was changed after it was stored, or that names no
        // reason; a payload that does not match its digest; a verdict stored
        // as another kind.
        for (label, damaged) in [
            (
                "another reason",
                text.replace("too_many_rejected_segments", "too_many_tokens"),
            ),
            (
                "no reason",
                text.replace("too_many_rejected_segments", "malformed_output"),
            ),
            (
                "wrong digest",
                text.replace("\"payload_sha256\":\"", "\"payload_sha256\":\"0"),
            ),
            (
                "wrong kind",
                text.replace("\"outcome\":\"unusable\"", "\"outcome\":\"silent\""),
            ),
        ] {
            assert_eq!(decode_checkpoint(damaged.as_bytes(), 2), None, "{label}");
        }
        Ok(())
    }

    /// S-08: truncated, forged (payload without its digest), unknown
    /// fields and future versions are unusable.
    #[test]
    fn damaged_forged_or_future_checkpoints_are_unusable() -> TestResult {
        let bytes = encode_checkpoint(&recognised()?).ok_or("not encoded")?;
        let text = String::from_utf8(bytes.clone())?;
        let truncated = &bytes[..bytes.len() / 2];
        let forged = text.replace("plain words", "other words");
        let future = text.replace("\"schema_version\":1", "\"schema_version\":2");
        let unknown = text.replacen('{', "{\"extra\":1,", 1);
        let wrong_kind = text.replace("\"outcome\":\"recognised\"", "\"outcome\":\"silent\"");
        for (label, damaged) in [
            ("truncated", truncated.to_vec()),
            ("forged", forged.into_bytes()),
            ("future", future.into_bytes()),
            ("unknown field", unknown.into_bytes()),
            ("wrong kind", wrong_kind.into_bytes()),
            ("empty", Vec::new()),
        ] {
            assert_eq!(decode_checkpoint(&damaged, 1), None, "{label}");
        }
        Ok(())
    }
}

/// Largest progress record of a `prepare` job.
pub(super) const MAX_PROGRESS_BYTES: u64 = 16 * 1024;

/// What the progress record calls itself.
const PROGRESS_FORMAT: &str = "vsift.job_progress";

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredMedia {
    from_us: u64,
    done_until_us: u64,
    to_us: Option<u64>,
    elapsed_us: u64,
    fresh_media_us: u64,
    fresh_elapsed_us: u64,
    fresh_chunks: u32,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredUpdate {
    stage: String,
    completed: u64,
    total: Option<u64>,
    media: Option<StoredMedia>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredStream {
    stream: String,
    job_id: Option<String>,
    phase: String,
    update: Option<StoredUpdate>,
}

/// `progress.json` v1: where a `prepare` job's streams are, as its runner
/// last recorded it (ADR 0033). Advisory, and read strictly: a record that
/// fails any check is read as none.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredProgress {
    schema_version: u16,
    format: String,
    streams: Vec<StoredStream>,
    recorded_at_unix_seconds: u64,
}

impl MetadataVersion for StoredProgress {
    fn schema_version(&self) -> u16 {
        self.schema_version
    }
}

/// Encodes a progress record.
///
/// # Errors
///
/// [`SessionStorageError::Io`] only if serialisation failed.
pub(super) fn encode_progress(progress: &PrepareProgress) -> Result<Vec<u8>, SessionStorageError> {
    let stored = StoredProgress {
        schema_version: STORAGE_SCHEMA_VERSION,
        format: PROGRESS_FORMAT.to_owned(),
        streams: progress
            .streams
            .iter()
            .map(|stream| StoredStream {
                stream: stream.stream.identifier().to_owned(),
                job_id: stream.job.as_ref().map(|job| job.as_str().to_owned()),
                phase: stream.phase.identifier().to_owned(),
                update: stream.update.map(|update| StoredUpdate {
                    stage: update.stage.identifier().to_owned(),
                    completed: update.completed,
                    total: update.total,
                    media: update.media.map(|media| StoredMedia {
                        from_us: media.from_us,
                        done_until_us: media.done_until_us,
                        to_us: media.to_us,
                        elapsed_us: media.elapsed_us,
                        fresh_media_us: media.fresh_media_us,
                        fresh_elapsed_us: media.fresh_elapsed_us,
                        fresh_chunks: media.fresh_chunks,
                    }),
                }),
            })
            .collect(),
        recorded_at_unix_seconds: progress.recorded_at_unix_seconds,
    };
    serde_json::to_vec(&stored).map_err(|_| SessionStorageError::Io)
}

/// Decodes a progress record.
///
/// # Errors
///
/// [`SessionStorageError::UnsupportedVersion`] for a newer record and
/// [`SessionStorageError::IntegrityFailure`] for anything else that is not a
/// valid record.
pub(super) fn decode_progress(bytes: &[u8]) -> Result<PrepareProgress, SessionStorageError> {
    let stored: StoredProgress = parse_versioned_json(bytes)?;
    validate_progress(stored).ok_or(SessionStorageError::IntegrityFailure)
}

fn validate_progress(stored: StoredProgress) -> Option<PrepareProgress> {
    if stored.format != PROGRESS_FORMAT || stored.streams.len() > PrepareStream::ALL.len() {
        return None;
    }
    let mut streams: Vec<StreamProgress> = Vec::with_capacity(stored.streams.len());
    for stream in stored.streams {
        let kind = PrepareStream::parse(&stream.stream)?;
        if streams.iter().any(|seen| seen.stream == kind) {
            return None;
        }
        let job = match stream.job_id {
            Some(job) => Some(JobId::parse(job).ok()?),
            None => None,
        };
        let update = match stream.update {
            Some(update) => Some(validate_update(update)?),
            None => None,
        };
        streams.push(StreamProgress {
            stream: kind,
            job,
            phase: vsift_application::StreamPhase::parse(&stream.phase)?,
            update,
        });
    }
    Some(PrepareProgress {
        streams,
        recorded_at_unix_seconds: stored.recorded_at_unix_seconds,
    })
}

fn validate_update(update: StoredUpdate) -> Option<ProgressUpdate> {
    let stage = ProgressStage::ALL
        .into_iter()
        .find(|stage| stage.identifier() == update.stage)?;
    if update.total.is_some_and(|total| update.completed > total) {
        return None;
    }
    let media = match update.media {
        Some(media) => {
            let ends_in_order = media
                .to_us
                .is_none_or(|to| to >= media.from_us && media.done_until_us <= to);
            if media.done_until_us < media.from_us
                || !ends_in_order
                || media.fresh_media_us > media.done_until_us - media.from_us
                || media.fresh_elapsed_us > media.elapsed_us
            {
                return None;
            }
            Some(MediaProgress {
                from_us: media.from_us,
                done_until_us: media.done_until_us,
                to_us: media.to_us,
                elapsed_us: media.elapsed_us,
                fresh_media_us: media.fresh_media_us,
                fresh_elapsed_us: media.fresh_elapsed_us,
                fresh_chunks: media.fresh_chunks,
            })
        }
        None => None,
    };
    Some(ProgressUpdate {
        stage,
        completed: update.completed,
        total: update.total,
        media,
    })
}

/// Largest record of the names a `watch` run claimed.
pub(super) const MAX_WATCH_CLAIM_BYTES: u64 = 16 * 1024;

/// What the claim record calls itself.
const WATCH_CLAIM_FORMAT: &str = "vsift.watch_claim";

/// `watch-outputs.json` v1: the folder and the three names a `watch` run
/// claimed, beside the `prepare` job it runs (ADR 0037 section 8, the
/// planner's call 2 of 2026-10-29). Nothing else: a rerun compares it with
/// its own names, and never reads the person's folder to decide. Read
/// strictly; a record that fails any check is never a claim.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct StoredWatchClaim {
    schema_version: u16,
    format: String,
    folder: String,
    transcript: String,
    subtitles: String,
    screen_changes: String,
}

impl MetadataVersion for StoredWatchClaim {
    fn schema_version(&self) -> u16 {
        self.schema_version
    }
}

/// Encodes the names a `watch` run claimed.
///
/// # Errors
///
/// [`SessionStorageError::IntegrityFailure`] when the outputs do not share
/// one absolute folder or a path is not Unicode text, and
/// [`SessionStorageError::Io`] if serialisation failed.
pub(super) fn encode_watch_claim(
    claimed: &vsift_application::ClaimedOutputs,
) -> Result<Vec<u8>, SessionStorageError> {
    let folder = claimed
        .transcript
        .parent()
        .filter(|folder| folder.is_absolute())
        .ok_or(SessionStorageError::IntegrityFailure)?;
    let name = |path: &std::path::Path| {
        (path.parent() == Some(folder))
            .then(|| path.file_name().and_then(|name| name.to_str()))
            .flatten()
            .map(str::to_owned)
            .ok_or(SessionStorageError::IntegrityFailure)
    };
    let stored = StoredWatchClaim {
        schema_version: STORAGE_SCHEMA_VERSION,
        format: WATCH_CLAIM_FORMAT.to_owned(),
        folder: folder
            .to_str()
            .ok_or(SessionStorageError::IntegrityFailure)?
            .to_owned(),
        transcript: name(&claimed.transcript)?,
        subtitles: name(&claimed.subtitles)?,
        screen_changes: name(&claimed.folder)?,
    };
    serde_json::to_vec(&stored).map_err(|_| SessionStorageError::Io)
}

/// Decodes the names a `watch` run claimed.
///
/// # Errors
///
/// [`SessionStorageError::UnsupportedVersion`] for a newer record and
/// [`SessionStorageError::IntegrityFailure`] for anything else that is not a
/// valid record: an unknown format, a folder that is not absolute, or a name
/// that is not one plain component.
pub(super) fn decode_watch_claim(
    bytes: &[u8],
) -> Result<vsift_application::ClaimedOutputs, SessionStorageError> {
    let stored: StoredWatchClaim = parse_versioned_json(bytes)?;
    let folder = std::path::PathBuf::from(&stored.folder);
    let plain = |name: &str| {
        let mut components = std::path::Path::new(name).components();
        matches!(
            (components.next(), components.next()),
            (Some(std::path::Component::Normal(_)), None)
        )
    };
    if stored.format != WATCH_CLAIM_FORMAT
        || !folder.is_absolute()
        || ![
            &stored.transcript,
            &stored.subtitles,
            &stored.screen_changes,
        ]
        .into_iter()
        .all(|name| plain(name))
    {
        return Err(SessionStorageError::IntegrityFailure);
    }
    Ok(vsift_application::ClaimedOutputs {
        transcript: folder.join(&stored.transcript),
        subtitles: folder.join(&stored.subtitles),
        folder: folder.join(&stored.screen_changes),
    })
}
