//! Supplied-transcript import and bounded transcript retrieval.
//!
//! Infrastructure parses sidecar bytes and probes the source; this module turns
//! those observations into an identified [`TranscriptRevision`] through the
//! domain's alignment rules, and pages a committed revision for retrieval.
//! Identities are derived from content with SHA-256 so the same session,
//! sidecar and offset always produce the same revision and segment identities,
//! which lets a later index consumer upsert rather than duplicate them.

use std::{error::Error, fmt, future::Future, num::NonZeroU32};

use sha2::{Digest, Sha256};
use vsift_domain::{
    Confidence, CursorError, CursorToken, MediaTime, PageLimit, ParsedTranscript, PromptTerms,
    QueryDigest, SearchCoverage, SegmentOrigin, SessionId, SidecarIdentity, SourceId,
    SourceSegment, SourceSegmentId, TimeAnchor, TimeRange, TranscriptImportError, TranscriptOffset,
    TranscriptProvenance, TranscriptRevision, TranscriptRevisionError, TranscriptRevisionId,
    TranscriptRevisionParts, TranscriptSegment, TranscriptSegmentId, TranscriptSegmentParts,
    align_imported_cues,
};

use crate::session::{SourcePathFault, SpecialFileKind};

const IDENTITY_HEX_LENGTH: usize = 32;
const HEX: &[u8; 16] = b"0123456789abcdef";

/// A supplied transcript that an adapter has read and parsed, with the
/// identity of the exact bytes it parsed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SuppliedTranscript {
    /// Ordered, syntactically valid cues.
    pub transcript: ParsedTranscript,
    /// Digest and size of the parsed bytes.
    pub sidecar: SidecarIdentity,
}

/// Why a supplied transcript file could not be used.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SuppliedTranscriptError {
    /// The file was read but its content was rejected by the import policy.
    Rejected(TranscriptImportError),
    /// The path is not an absolute, local, directly named file.
    InvalidPath,
    /// The path names something other than a regular file.
    NotRegularFile,
    /// The file could not be read.
    Io,
    /// The path could not be opened and the operating system said why: no file
    /// is there, it is a folder, or reading it is not allowed (#369). Reported
    /// as the code `Io` always gave (`STORAGE_IO`), with a remediation that
    /// says what happened.
    SourcePath(SourcePathFault),
    /// The transcript's own final path component is a symbolic link, which is
    /// not followed (#265). Reported as the code 0.1.0 gave (`STORAGE_IO`).
    SymbolicLink,
    /// The path names a named pipe, a device or a socket, refused from its
    /// directory entry before anything opened it (#264); reported with the
    /// code each kind had before ([`SpecialFileKind`]).
    SpecialFile(SpecialFileKind),
}

impl fmt::Display for SuppliedTranscriptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(error) => error.fmt(formatter),
            Self::InvalidPath => formatter.write_str("supplied transcript path is invalid"),
            Self::NotRegularFile => {
                formatter.write_str("supplied transcript is not a regular file")
            }
            Self::Io => formatter.write_str("supplied transcript could not be read"),
            Self::SourcePath(fault) => {
                write!(formatter, "supplied transcript: {fault}")
            }
            Self::SymbolicLink => {
                formatter.write_str("supplied transcript is a link, which is not followed")
            }
            Self::SpecialFile(kind) => write!(formatter, "supplied transcript: {kind}"),
        }
    }
}

impl Error for SuppliedTranscriptError {}

/// A supplied transcript and the explicit offset to align it with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptImportRequest {
    /// Parsed sidecar.
    pub supplied: SuppliedTranscript,
    /// Explicit shift from sidecar time to source time.
    pub offset: TranscriptOffset,
}

/// Why the probed source duration is unavailable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceProbeError {
    /// The provider could not describe the source as supported media.
    InvalidSource,
    /// Admission capacity was unavailable.
    Busy,
    /// The probe exceeded its deadline.
    Deadline,
    /// The probe was cancelled.
    Cancelled,
    /// The provider's output exceeded a bound.
    ResourceLimit,
    /// The provider could not be started or its output could not be read.
    Io,
}

impl fmt::Display for SourceProbeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::InvalidSource => "source media could not be probed",
            Self::Busy => "source probe admission is busy",
            Self::Deadline => "source probe exceeded its deadline",
            Self::Cancelled => "source probe was cancelled",
            Self::ResourceLimit => "source probe output exceeded its bound",
            Self::Io => "source probe could not run",
        })
    }
}

impl Error for SourceProbeError {}

/// What one probe of a held source snapshot reports to ingest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProbedSource {
    /// The positive normalized duration. It bounds which supplied cues can
    /// be cited: a cue beyond the end of the media cannot refer to anything
    /// in it.
    pub duration: MediaTime,
    /// The container's recording-time tags that parsed, as anchors (time
    /// anchoring, ADR 0029); not yet judged for plausibility.
    pub clock_tags: Vec<TimeAnchor>,
}

/// Port that probes a held source snapshot once, through the restricted
/// media adapter.
pub trait SourceProbe<S>: Send + Sync {
    /// Probes `source`: its duration and its recording-time tags.
    fn probe_source(
        &self,
        source: &S,
    ) -> impl Future<Output = Result<ProbedSource, SourceProbeError>> + Send;
}

/// A probe for an ingest whose media tools are not set up: it never runs a
/// provider and always answers [`SourceProbeError::Io`], so a plain ingest
/// stores no container anchors and still succeeds.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoSourceProbe;

impl<S: Sync> SourceProbe<S> for NoSourceProbe {
    fn probe_source(
        &self,
        _source: &S,
    ) -> impl Future<Output = Result<ProbedSource, SourceProbeError>> + Send {
        std::future::ready(Err(SourceProbeError::Io))
    }
}

/// Why an imported revision could not be built.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptBuildError {
    /// The alignment policy rejected the import.
    Rejected(TranscriptImportError),
    /// The assembled revision violated an invariant; this is an internal fault.
    Invalid(TranscriptRevisionError),
}

impl fmt::Display for TranscriptBuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rejected(error) => error.fmt(formatter),
            Self::Invalid(error) => error.fmt(formatter),
        }
    }
}

impl Error for TranscriptBuildError {}

/// Inputs that identify and place one imported revision.
#[derive(Clone, Copy, Debug)]
pub struct ImportedRevisionRequest<'a> {
    /// Session that will hold the revision.
    pub session_id: &'a SessionId,
    /// Source the revision describes.
    pub source_id: &'a SourceId,
    /// Probed normalized source duration.
    pub source_duration: MediaTime,
    /// Parsed sidecar and its identity.
    pub supplied: &'a SuppliedTranscript,
    /// Explicit offset.
    pub offset: TranscriptOffset,
    /// Revision number within the session.
    pub number: NonZeroU32,
}

/// Returns the single closed source segment of a finite file.
///
/// The identity depends only on the source bytes and the segment index, so
/// every session over the same file names the segment identically.
///
/// # Errors
///
/// Returns [`TranscriptRevisionError::EmptySourceSegment`] for a zero duration.
pub fn whole_file_source_segment(
    source_id: &SourceId,
    duration: MediaTime,
) -> Result<SourceSegment, TranscriptRevisionError> {
    let id = SourceSegmentId::parse(derived_identity(
        "sgm_",
        "vsift.source-segment.v1",
        &[source_id.as_str(), "0"],
    ))
    .map_err(|_| TranscriptRevisionError::InvalidIdentity)?;
    SourceSegment::whole_file(id, duration)
}

/// Aligns a supplied transcript and assembles its identified revision.
///
/// Every segment carries unknown confidence with origin `unavailable`,
/// because a supplied file states no score.
///
/// # Errors
///
/// Returns [`TranscriptBuildError::Rejected`] when the alignment policy leaves
/// nothing to import, and [`TranscriptBuildError::Invalid`] on an internal fault.
pub fn build_imported_revision(
    request: ImportedRevisionRequest<'_>,
) -> Result<TranscriptRevision, TranscriptBuildError> {
    let source_segment = whole_file_source_segment(request.source_id, request.source_duration)
        .map_err(TranscriptBuildError::Invalid)?;
    let transcript = &request.supplied.transcript;
    let (aligned, warnings) = align_imported_cues(transcript, request.offset, &source_segment)
        .map_err(TranscriptBuildError::Rejected)?;
    let revision_id = TranscriptRevisionId::parse(derived_identity(
        "trv_",
        "vsift.transcript-revision.v1",
        &[
            request.session_id.as_str(),
            &request.number.get().to_string(),
            request.supplied.sidecar.sha256(),
            transcript.format().identifier(),
            &request.offset.as_micros().to_string(),
        ],
    ))
    .map_err(|_| TranscriptBuildError::Invalid(TranscriptRevisionError::InvalidIdentity))?;
    let mut segments = Vec::with_capacity(aligned.len());
    for (index, aligned) in aligned.into_iter().enumerate() {
        let ordinal = u32::try_from(index + 1)
            .ok()
            .and_then(NonZeroU32::new)
            .ok_or(TranscriptBuildError::Invalid(
                TranscriptRevisionError::TooManySegments,
            ))?;
        segments.push(TranscriptSegment::new(TranscriptSegmentParts {
            id: transcript_segment_id(&revision_id, ordinal.get())
                .map_err(TranscriptBuildError::Invalid)?,
            ordinal,
            range: aligned.range,
            text: aligned.cue.text,
            speaker: aligned.cue.speaker,
            confidence: Confidence::unknown(),
            origin: SegmentOrigin::ImportedCue {
                cue: aligned.cue.source,
                timing: aligned.cue.timing,
            },
        }));
    }
    TranscriptRevision::new(TranscriptRevisionParts {
        id: revision_id,
        number: request.number,
        source_id: request.source_id.clone(),
        source_segment,
        provenance: TranscriptProvenance::Imported {
            format: transcript.format(),
            sidecar: request.supplied.sidecar.clone(),
            offset: request.offset,
        },
        supersedes: None,
        replaced_range: None,
        inherited: Vec::new(),
        carried_untranscribed: Vec::new(),
        unplaced: Vec::new(),
        wordless: Vec::new(),
        language: transcript.language().cloned(),
        segments,
        warnings,
    })
    .map_err(TranscriptBuildError::Invalid)
}

/// Derives the identity of the segment at `ordinal` in `revision`.
///
/// # Errors
///
/// Returns [`TranscriptRevisionError::InvalidIdentity`] if the derived value
/// is not canonical, which would indicate an internal fault.
pub fn transcript_segment_id(
    revision: &TranscriptRevisionId,
    ordinal: u32,
) -> Result<TranscriptSegmentId, TranscriptRevisionError> {
    TranscriptSegmentId::parse(derived_identity(
        "tsg_",
        "vsift.transcript-segment.v1",
        &[revision.as_str(), &ordinal.to_string()],
    ))
    .map_err(|_| TranscriptRevisionError::InvalidIdentity)
}

/// A bounded request for transcript segments in a source range.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptPageRequest {
    /// Half-open source range; segments intersecting it are returned.
    pub range: TimeRange,
    /// Maximum segments on this page.
    pub limit: PageLimit,
    /// Opaque continuation token from the previous page of the same query.
    pub cursor: Option<String>,
}

/// One bounded page of transcript segments with the coverage of the range
/// that was read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TranscriptPage<'a> {
    /// Segments in ordinal order.
    pub segments: Vec<&'a TranscriptSegment>,
    /// Token for the next page, absent on the last page.
    pub next_cursor: Option<CursorToken>,
    /// What the requested range's transcript covers and does not (#373): the
    /// coverage of the whole range, the same on every page of one request,
    /// computed by the rule a search uses ([`SearchCoverage::of`]). An empty
    /// page over a part nobody transcribed is a gap, not a silence, and this
    /// is how a host tells the two apart.
    pub coverage: SearchCoverage,
}

/// Why a transcript page request was rejected.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TranscriptQueryError {
    /// The cursor is malformed, expired, or belongs to another query, session
    /// or revision.
    Cursor(CursorError),
}

impl fmt::Display for TranscriptQueryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Cursor(error) => error.fmt(formatter),
        }
    }
}

impl Error for TranscriptQueryError {}

/// Returns one page of `revision` for `request`.
///
/// A cursor is bound to the session, the revision number (its immutable
/// snapshot), a digest of the revision identity and range, and an expiry. A
/// cursor from any other query, session or revision is rejected rather than
/// silently restarting, as the public paging contract requires.
///
/// # Errors
///
/// Returns [`TranscriptQueryError::Cursor`] for a rejected cursor.
pub fn page_transcript<'a>(
    session_id: &SessionId,
    revision: &'a TranscriptRevision,
    request: &TranscriptPageRequest,
    cursor_expires_at_micros: u64,
    now_micros: u64,
) -> Result<TranscriptPage<'a>, TranscriptQueryError> {
    let digest = transcript_query_digest(revision.id(), request.range)
        .map_err(TranscriptQueryError::Cursor)?;
    let snapshot = u64::from(revision.number());
    let after = match &request.cursor {
        None => None,
        Some(encoded) => {
            let token = CursorToken::parse(encoded).map_err(TranscriptQueryError::Cursor)?;
            token
                .validate_scope(session_id, snapshot, &digest, now_micros)
                .map_err(TranscriptQueryError::Cursor)?;
            Some(parse_ordinal(token.last_item_key(), revision)?)
        }
    };
    let slice = revision.page(request.range, after, request.limit);
    let next_cursor = match (slice.has_more, slice.segments.last()) {
        (true, Some(last)) => Some(
            CursorToken::new(
                session_id.clone(),
                snapshot,
                digest,
                last.ordinal().to_string(),
                cursor_expires_at_micros,
            )
            .map_err(TranscriptQueryError::Cursor)?,
        ),
        _ => None,
    };
    Ok(TranscriptPage {
        segments: slice.segments,
        next_cursor,
        coverage: SearchCoverage::of(revision, Some(request.range)),
    })
}

fn parse_ordinal(key: &str, revision: &TranscriptRevision) -> Result<u32, TranscriptQueryError> {
    let canonical = !key.starts_with('0') && key.bytes().all(|byte| byte.is_ascii_digit());
    let ordinal = key
        .parse::<u32>()
        .ok()
        .filter(|ordinal| canonical && *ordinal >= 1)
        .ok_or(TranscriptQueryError::Cursor(
            CursorError::InvalidLastItemKey,
        ))?;
    if usize::try_from(ordinal).map_or(true, |ordinal| ordinal > revision.segments().len()) {
        return Err(TranscriptQueryError::Cursor(
            CursorError::InvalidLastItemKey,
        ));
    }
    Ok(ordinal)
}

/// Digest of the canonical transcript query: revision identity and range.
///
/// The page size is deliberately excluded, so a caller may change it between
/// pages without invalidating its cursor.
///
/// # Errors
///
/// Returns [`CursorError::InvalidQueryDigest`] only if the digest were not
/// canonical, which would be an internal fault.
pub fn transcript_query_digest(
    revision: &TranscriptRevisionId,
    range: TimeRange,
) -> Result<QueryDigest, CursorError> {
    QueryDigest::parse(sha256_hex(
        format!(
            "vsift.transcript.get.v1
{}
{}
{}",
            revision.as_str(),
            range.start().as_micros(),
            range.end().as_micros()
        )
        .as_bytes(),
    ))
}

pub(crate) fn derived_identity(prefix: &str, domain: &str, parts: &[&str]) -> String {
    let mut material = String::from(domain);
    for part in parts {
        material.push('\n');
        material.push_str(part);
    }
    let digest = sha256_hex(material.as_bytes());
    // A truncated SHA-256 keeps identities within the public 16..64 suffix
    // bound; an empty suffix (impossible for a 64-digit digest) fails parsing.
    format!(
        "{prefix}{}",
        digest.get(..IDENTITY_HEX_LENGTH).unwrap_or_default()
    )
}

/// The line a key or identity adds for a run prompted with `terms` (ADR 0040
/// section 4): `terms=` and the SHA-256 of the prompt the recogniser is given.
/// Keys of runs without terms add nothing, so they keep the values they had
/// before terms existed.
fn prompt_terms_line(terms: &PromptTerms) -> String {
    format!("terms={}", sha256_hex(terms.prompt().as_bytes()))
}

/// The lines a key or identity adds for what a person gave for a run: the
/// terms' ([`prompt_terms_line`]), then `language=` and the code they named
/// (story Q23). Each is there only when it was given, and
/// names itself, so a run with neither keeps its keys and no two differ
/// silently.
pub(crate) fn person_lines(
    terms: Option<&PromptTerms>,
    language: Option<&'static str>,
) -> Vec<String> {
    let language = language.map(|code| format!("language={code}"));
    terms
        .map(prompt_terms_line)
        .into_iter()
        .chain(language)
        .collect()
}

/// [`person_lines`] for the keys that let one run take another's chunks: the
/// recognition key and the seed key.
///
/// The terms' line has a label of its own, `terms-over-unprompted=`. Under
/// `terms=`, `0.5.0-rc.1` stored chunks that the prompt alone had answered,
/// some with speech missing (L-328), and no run may take one of those. The
/// request digests and the revision identity name what was asked for, which is
/// the same, and keep theirs.
pub(crate) fn recognition_lines(
    terms: Option<&PromptTerms>,
    language: Option<&'static str>,
) -> Vec<String> {
    terms
        .map(|terms| {
            format!(
                "terms-over-unprompted={}",
                sha256_hex(terms.prompt().as_bytes())
            )
        })
        .into_iter()
        .chain(person_lines(None, language))
        .collect()
}

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push(char::from(HEX[usize::from(byte >> 4)]));
        text.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    text
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU32;

    use vsift_domain::{
        CueSource, CueText, CueTiming, CursorError, CursorToken, ImportedCue, MediaTime, PageLimit,
        ParsedTranscript, SearchCoverage, SessionId, SidecarIdentity, SourceId, TimeRange,
        TranscriptFormat, TranscriptOffset, TranscriptRevision, TranscriptWarnings,
    };

    use super::{
        ImportedRevisionRequest, SuppliedTranscript, TranscriptPageRequest, TranscriptQueryError,
        build_imported_revision, page_transcript,
    };

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    const EXPIRES: u64 = 2_000_000_000_000_000;
    const NOW: u64 = 1_000_000_000_000_000;

    fn supplied(count: u32) -> Result<SuppliedTranscript, Box<dyn std::error::Error>> {
        let mut cues = Vec::new();
        for ordinal in 1..=count {
            let start = u64::from(ordinal) * 1_000_000;
            cues.push(ImportedCue {
                source: CueSource::new(
                    NonZeroU32::new(ordinal).ok_or("zero")?,
                    NonZeroU32::new(ordinal * 4).ok_or("zero")?,
                ),
                timing: CueTiming::new(start, start + 900_000)?,
                text: CueText::new(format!("cue {ordinal}"), format!("cue {ordinal}"))?,
                speaker: None,
            });
        }
        Ok(SuppliedTranscript {
            transcript: ParsedTranscript::new(
                TranscriptFormat::WebVtt,
                None,
                cues,
                TranscriptWarnings::default(),
            )?,
            sidecar: SidecarIdentity::new(DIGEST, 100)?,
        })
    }

    fn session(suffix: &str) -> Result<SessionId, Box<dyn std::error::Error>> {
        Ok(SessionId::parse(format!("ses_{suffix}"))?)
    }

    fn revision(
        session_id: &SessionId,
        offset: i64,
    ) -> Result<TranscriptRevision, Box<dyn std::error::Error>> {
        let supplied = supplied(8)?;
        Ok(build_imported_revision(ImportedRevisionRequest {
            session_id,
            source_id: &SourceId::from_sha256(DIGEST)?,
            source_duration: MediaTime::from_micros(60_000_000),
            supplied: &supplied,
            offset: TranscriptOffset::from_micros(offset)?,
            number: NonZeroU32::MIN,
        })?)
    }

    fn range(from: u64, to: u64) -> Result<TimeRange, Box<dyn std::error::Error>> {
        Ok(TimeRange::new(
            MediaTime::from_micros(from),
            MediaTime::from_micros(to),
        )?)
    }

    #[test]
    fn identities_are_derived_from_session_sidecar_and_offset() -> TestResult {
        let session_a = session("0123456789abcdef")?;
        let first = revision(&session_a, 0)?;
        let again = revision(&session_a, 0)?;
        let shifted = revision(&session_a, 1)?;
        let other_session = revision(&session("fedcba9876543210")?, 0)?;

        assert_eq!(first, again);
        assert!(first.id().as_str().starts_with("trv_"));
        assert!(first.segments()[0].id().as_str().starts_with("tsg_"));
        assert!(first.source_segment().id().as_str().starts_with("sgm_"));
        assert_ne!(first.id(), shifted.id());
        assert_ne!(first.id(), other_session.id());
        // The source segment is a property of the source bytes alone.
        assert_eq!(
            first.source_segment().id(),
            other_session.source_segment().id()
        );
        assert_ne!(first.segments()[0].id(), first.segments()[1].id());
        Ok(())
    }

    /// Imports keep the identities they had before local ASR generalised the
    /// revision; these values were produced at `9dad79e` from the same inputs.
    #[test]
    fn import_identities_are_unchanged_by_local_asr() -> TestResult {
        let supplied = supplied(3)?;
        let revision = build_imported_revision(ImportedRevisionRequest {
            session_id: &session("0123456789abcdef")?,
            source_id: &SourceId::from_sha256(DIGEST)?,
            source_duration: MediaTime::from_micros(60_000_000),
            supplied: &supplied,
            offset: TranscriptOffset::from_micros(-250_000)?,
            number: NonZeroU32::new(2).ok_or("zero")?,
        })?;
        assert_eq!(
            revision.id().as_str(),
            "trv_ea4a6b5614be9356a5daafc1890b41d9"
        );
        assert_eq!(
            revision.source_segment().id().as_str(),
            "sgm_02f1ec5104b39a416aa8182970f01c81"
        );
        let segments: Vec<&str> = revision
            .segments()
            .iter()
            .map(|segment| segment.id().as_str())
            .collect();
        assert_eq!(
            segments,
            [
                "tsg_68a55109af1c26447a71653ebf333eb5",
                "tsg_75678973319a6b1132c1176788ae52dd",
                "tsg_49c33566f7c37a138f67ce1941e7f561",
            ]
        );
        Ok(())
    }

    /// #373: a page states the coverage of the whole requested range, clipped to
    /// the source, and it is the same on every page of one request: the first
    /// page of a range does not look more complete than the last. A host gets it
    /// from the read, never from the presentation.
    #[test]
    fn every_page_states_the_coverage_of_the_whole_requested_range() -> TestResult {
        let session_id = session("0123456789abcdef")?;
        let revision = revision(&session_id, 0)?;
        // The source lasts 60 s; the range runs past it.
        let requested = range(2_500_000, 90_000_000)?;
        let mut request = TranscriptPageRequest {
            range: requested,
            limit: PageLimit::new(2)?,
            cursor: None,
        };
        let expected = SearchCoverage::of(&revision, Some(requested));
        assert_eq!(expected.searched(), Some(range(2_500_000, 60_000_000)?));
        let mut pages = 0;
        loop {
            let page = page_transcript(&session_id, &revision, &request, EXPIRES, NOW)?;
            assert_eq!(page.coverage, expected);
            assert!(page.coverage.is_complete());
            pages += 1;
            match page.next_cursor {
                Some(cursor) => request.cursor = Some(cursor.encode()),
                None => break,
            }
        }
        assert!(pages > 1, "the range spans several pages");
        Ok(())
    }

    /// C-03: pages have no gaps or repeats and cursors are scoped to their query.
    #[test]
    fn cursor_pages_cover_the_range_exactly_once() -> TestResult {
        let session_id = session("0123456789abcdef")?;
        let revision = revision(&session_id, 0)?;
        let mut request = TranscriptPageRequest {
            range: range(2_500_000, 7_000_000)?,
            limit: PageLimit::new(2)?,
            cursor: None,
        };
        let mut seen = Vec::new();
        loop {
            let page = page_transcript(&session_id, &revision, &request, EXPIRES, NOW)?;
            seen.extend(page.segments.iter().map(|segment| segment.ordinal()));
            match page.next_cursor {
                Some(cursor) => request.cursor = Some(cursor.encode()),
                None => break,
            }
        }
        // Cues 2..=6 start at 2..6 s and last 0.9 s; 2 ends at 2.9 s > 2.5 s.
        assert_eq!(seen, [2, 3, 4, 5, 6]);

        let single = page_transcript(
            &session_id,
            &revision,
            &TranscriptPageRequest {
                range: range(0, 60_000_000)?,
                limit: PageLimit::new(100)?,
                cursor: None,
            },
            EXPIRES,
            NOW,
        )?;
        assert_eq!(single.segments.len(), 8);
        assert!(single.next_cursor.is_none());
        Ok(())
    }

    #[test]
    fn cursors_from_another_query_session_revision_or_time_are_rejected() -> TestResult {
        let session_id = session("0123456789abcdef")?;
        let revision = revision(&session_id, 0)?;
        let request = TranscriptPageRequest {
            range: range(0, 60_000_000)?,
            limit: PageLimit::new(1)?,
            cursor: None,
        };
        let first = page_transcript(&session_id, &revision, &request, EXPIRES, NOW)?;
        let cursor = first.next_cursor.ok_or("expected a cursor")?.encode();
        let continued = |range: TimeRange, session_id: &SessionId, now: u64| {
            page_transcript(
                session_id,
                &revision,
                &TranscriptPageRequest {
                    range,
                    limit: PageLimit::new(1).unwrap_or(PageLimit::DEFAULT),
                    cursor: Some(cursor.clone()),
                },
                EXPIRES,
                now,
            )
            .map(|page| page.segments.len())
        };

        assert_eq!(continued(range(0, 60_000_000)?, &session_id, NOW), Ok(1));
        assert_eq!(
            continued(range(0, 30_000_000)?, &session_id, NOW),
            Err(TranscriptQueryError::Cursor(CursorError::WrongQuery))
        );
        assert_eq!(
            continued(range(0, 60_000_000)?, &session("fedcba9876543210")?, NOW),
            Err(TranscriptQueryError::Cursor(CursorError::WrongSession))
        );
        assert_eq!(
            continued(range(0, 60_000_000)?, &session_id, EXPIRES),
            Err(TranscriptQueryError::Cursor(CursorError::Expired))
        );

        let forged = CursorToken::parse(&cursor)?;
        for key in ["9", "0", "01", "abc"] {
            let token = CursorToken::new(
                session_id.clone(),
                1,
                super::transcript_query_digest(revision.id(), range(0, 60_000_000)?)?,
                key,
                EXPIRES,
            )?;
            assert_ne!(token, forged);
            let result = page_transcript(
                &session_id,
                &revision,
                &TranscriptPageRequest {
                    range: range(0, 60_000_000)?,
                    limit: PageLimit::DEFAULT,
                    cursor: Some(token.encode()),
                },
                EXPIRES,
                NOW,
            );
            assert_eq!(
                result.map(|page| page.segments.len()),
                Err(TranscriptQueryError::Cursor(
                    CursorError::InvalidLastItemKey
                )),
                "{key}"
            );
        }
        let other_revision = CursorToken::new(
            session_id.clone(),
            2,
            super::transcript_query_digest(revision.id(), range(0, 60_000_000)?)?,
            "1",
            EXPIRES,
        )?;
        assert_eq!(
            page_transcript(
                &session_id,
                &revision,
                &TranscriptPageRequest {
                    range: range(0, 60_000_000)?,
                    limit: PageLimit::DEFAULT,
                    cursor: Some(other_revision.encode()),
                },
                EXPIRES,
                NOW,
            )
            .map(|page| page.segments.len()),
            Err(TranscriptQueryError::Cursor(CursorError::WrongGeneration))
        );
        Ok(())
    }
}
