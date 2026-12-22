//! Reading on-screen text off a session's frames (OCR, ADR 0030).
//!
//! [`read_screen_text_within`] resolves a plan's pending read targets to exact
//! displayed frames, extracts them through the media port, has the OCR engine
//! read them through [`ScreenTextReader`], and returns the frames read and the
//! targets that resolved to no frame. [`merge_screen_text`] folds those into the
//! next revision of the session's index. Nothing here commits: the caller does,
//! and a call that stops early still returns what it read.
//!
//! Engine output is untrusted (SEC-28): a line whose region leaves the frame or
//! whose text is empty, too long or holds control characters is not repaired;
//! the frame's reading is recorded as [`ScreenTextFailure::EngineFailed`].
//!
//! A quick reading ([`ScreenTextReading::Quick`]) lets the engine take the reading
//! of a line that only looks unchanged. A frame on which that happened, also when
//! the engine then dropped the line, stays unread to a complete reading, which
//! reads it again; its reading then replaces the quick one.

use std::{collections::BTreeSet, error::Error, fmt, future::Future, num::NonZeroU32};

use vsift_domain::{
    Confidence, ConfidenceOrigin, FrameDimensions, FrameRef, FrameSelection, FrameSelectionError,
    FrameTolerance, LineOrigin, ListedFrame, MAX_SCREEN_TEXT_FRAMES, MAX_SCREEN_TEXT_LINES,
    MAX_SCREEN_TEXT_LINES_PER_FRAME, MediaTime, ReadTarget, ScreenText, ScreenTextError,
    ScreenTextFailure, ScreenTextFrame, ScreenTextIndex, ScreenTextIndexId, ScreenTextIndexParts,
    ScreenTextLine, ScreenTextLineId, ScreenTextOutcome, ScreenTextProvider, ScreenTextReading,
    ScreenTextScope, TextRegion, TimeRange, VISUAL_WINDOW_MICROS, VisualCandidateId,
    VisualCoverageGap, VisualIndex, plan_reads_in_analysed_windows, select_frame,
};

use crate::{
    EvidenceControl, EvidenceMediaError, EvidenceStop, FrameExtractor, VideoStreamFacts,
    transcript::derived_identity,
};

/// The longest stretch one frame listing covers when several targets share it.
pub const MAX_SHARED_LISTING_MICROS: u64 = 20_000_000;
/// Most frames one call reads.
pub const MAX_SCREEN_TEXT_FRAMES_PER_CALL: u16 = 200;
/// Frames one call reads unless the caller chooses.
pub const DEFAULT_SCREEN_TEXT_FRAMES_PER_CALL: u16 = 40;

/// One frame image handed to the engine.
#[derive(Clone, Copy, Debug)]
pub struct ScreenTextImage<'a> {
    /// The frame's 8-bit RGB PNG, as the media port extracted it.
    pub png: &'a [u8],
    /// Its displayed dimensions.
    pub dimensions: FrameDimensions,
    /// The frame's timestamp, by which a later reading that is reused names it.
    pub pts: i64,
}

/// One line as the engine reported it, before it is checked.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EngineLine {
    /// Left edge in the frame's pixels.
    pub x: u32,
    /// Top edge.
    pub y: u32,
    /// Width.
    pub width: u32,
    /// Height.
    pub height: u32,
    /// The text read.
    pub text: String,
    /// The engine's score in basis points (0 to 10,000).
    pub confidence_basis_points: u16,
    /// Whether it was recognised on this image or took the reading of another
    /// image handed over earlier in the call.
    pub origin: LineOrigin,
}

/// What the engine reported for one image.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EngineReading {
    /// The image was read.
    Lines {
        /// The lines, in reading order.
        lines: Vec<EngineLine>,
        /// True when the image held more lines than the engine reported.
        truncated: bool,
        /// True when the image's pixels equal those of the image before it, so
        /// the engine took that image's whole reading. An image without text
        /// can be reused too, which no line would show.
        same_as_previous: bool,
        /// How many lines of the image took a reading by similarity, those the
        /// engine then dropped included: they are not in `lines`, though their
        /// text may be new.
        lines_similar: usize,
    },
    /// The engine refused the image.
    Rejected,
    /// The engine ran but could not read this image.
    Failed,
}

/// Why the engine could not read a batch at all.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScreenTextReadError {
    /// The engine is not configured or cannot be started.
    Unavailable,
    /// Admission capacity was unavailable for the engine's threads.
    Busy,
    /// Its runtime or a model could not be loaded.
    ModelUnavailable,
    /// The run exceeded its deadline.
    Deadline,
    /// The caller cancelled.
    Cancelled,
    /// The run's output exceeded its bounds.
    ResourceLimit,
    /// The engine ended with a failure of its own.
    ProviderFailed,
    /// The engine's output did not follow its protocol.
    UnparseableOutput,
    /// The engine was killed by the system or crashed.
    AbnormalTermination,
    /// The private folder the images are handed over in could not be used.
    Workspace,
    /// The run was by another engine build than the one that identified itself
    /// for the call: the runner's executable, runtime or models changed.
    BuildChanged,
}

impl ScreenTextReadError {
    /// Every failure.
    pub const ALL: [Self; 11] = [
        Self::Unavailable,
        Self::Busy,
        Self::ModelUnavailable,
        Self::Deadline,
        Self::Cancelled,
        Self::ResourceLimit,
        Self::ProviderFailed,
        Self::UnparseableOutput,
        Self::AbnormalTermination,
        Self::Workspace,
        Self::BuildChanged,
    ];

    /// Stable identifier, as public results name it.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Unavailable => "engine_unavailable",
            Self::Busy => "busy",
            Self::ModelUnavailable => "model_unavailable",
            Self::Deadline => "deadline",
            Self::Cancelled => "cancelled",
            Self::ResourceLimit => "resource_limit",
            Self::ProviderFailed => "provider_failed",
            Self::UnparseableOutput => "unparseable_output",
            Self::AbnormalTermination => "abnormal_termination",
            Self::Workspace => "workspace",
            Self::BuildChanged => "build_changed",
        }
    }
}

impl fmt::Display for ScreenTextReadError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::Unavailable => "the OCR engine is not available",
            Self::Busy => "admission for the OCR engine is busy",
            Self::ModelUnavailable => "the OCR engine could not load its runtime or models",
            Self::Deadline => "the OCR engine exceeded its deadline",
            Self::Cancelled => "the OCR run was cancelled",
            Self::ResourceLimit => "the OCR engine's output exceeded its bounds",
            Self::ProviderFailed => "the OCR engine failed",
            Self::UnparseableOutput => "the OCR engine's output did not follow its protocol",
            Self::AbnormalTermination => "the OCR engine ended abnormally",
            Self::Workspace => "the OCR hand-over folder could not be used",
            Self::BuildChanged => "the OCR engine's files changed during the call",
        })
    }
}

impl Error for ScreenTextReadError {}

/// Port: the OCR engine.
pub trait ScreenTextReader: Send + Sync {
    /// The engine build that reads: its runner, runtime and models.
    fn identity(
        &self,
    ) -> impl Future<Output = Result<ScreenTextProvider, ScreenTextReadError>> + Send;

    /// Most images one [`Self::read`] call takes.
    fn max_images_per_run(&self) -> usize;

    /// How the engine reads when `asked`, once [`Self::identity`] has answered:
    /// an engine that cannot read quickly reads completely.
    fn reads_as(&self, asked: ScreenTextReading) -> ScreenTextReading {
        asked
    }

    /// Reads `images` with `build`, the build [`Self::identity`] reported,
    /// answering one reading per image in order. A run by any other build is
    /// [`ScreenTextReadError::BuildChanged`], so an index only ever holds text
    /// its own build read (ADR 0030 decision 7).
    ///
    /// Only under [`ScreenTextReading::Quick`] may a line take a reading by
    /// similarity ([`LineOrigin::Similar`]); an engine that cannot do that reads
    /// every line, which is always allowed.
    fn read(
        &self,
        build: &ScreenTextProvider,
        images: &[ScreenTextImage<'_>],
        reading: ScreenTextReading,
    ) -> impl Future<Output = Result<Vec<EngineReading>, ScreenTextReadError>> + Send;
}

/// Why reading stopped before every pending target of the plan was attempted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScreenTextStop {
    /// The call's frame budget was used.
    FrameLimit,
    /// The call's deadline passed.
    Deadline,
    /// The caller cancelled.
    Cancelled,
    /// The engine failed on a batch; the frames before it are kept.
    Engine(ScreenTextReadError),
    /// The media tools failed on a batch; the frames before it are kept.
    Media(EvidenceMediaError),
    /// The index, or the session's budget of index revisions, has no room for
    /// more frames: the call read what fitted, or nothing at all.
    IndexFull,
}

impl ScreenTextStop {
    /// Stable identifier, as public results name it.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::FrameLimit => "frame_limit",
            Self::Deadline => "deadline_exceeded",
            Self::Cancelled => "cancelled",
            Self::Engine(_) => "engine_failed",
            Self::Media(_) => "media_failed",
            Self::IndexFull => "index_full",
        }
    }
}

/// Why a call could not read anything it could keep.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ScreenTextBuildError {
    /// The engine could not report its identity.
    Engine(ScreenTextReadError),
    /// The session holds as many index revisions as it may: nothing was run.
    IndexFull,
    /// The previous index belongs to another session, source, stream or profile.
    ScopeMismatch,
    /// An identity could not be derived, or a revision would break a bound.
    Index(ScreenTextError),
}

impl fmt::Display for ScreenTextBuildError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Engine(error) => error.fmt(formatter),
            Self::IndexFull => {
                formatter.write_str("the session holds as many screen-text revisions as it may")
            }
            Self::ScopeMismatch => formatter.write_str(
                "the previous screen-text index does not describe this session's stream",
            ),
            Self::Index(error) => error.fmt(formatter),
        }
    }
}

impl Error for ScreenTextBuildError {}

/// How much of what a call read was recognised, and how much was reused from
/// another frame of the same call. It counts the lines kept; one the engine
/// dropped for its low confidence is in neither.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ScreenTextReuse {
    /// Frames whose pixels equal the frame's read just before, whose whole reading they took.
    pub frames_reused: usize,
    /// Lines recognised on their own frame.
    pub lines_recognised: usize,
    /// Lines that took the exact reading of another frame's same line image.
    pub lines_reused: usize,
    /// Lines that took another frame's reading because they looked unchanged,
    /// which may be wrong; only a quick reading has any.
    pub lines_reused_similar: usize,
}

/// What one call read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScreenTextExtension {
    /// The index scope the engine build reads in.
    pub scope: ScreenTextScope,
    /// How the call reads: a complete reading replaces a quick one in the index.
    pub reading: ScreenTextReading,
    /// How the engine read when asked for that ([`ScreenTextReader::reads_as`]).
    pub read_as: ScreenTextReading,
    /// The frames read (or failed) this call, in timestamp order.
    pub frames: Vec<ScreenTextFrame>,
    /// Targets that resolved to frames the continued index already holds, by timestamp.
    pub joined: Vec<(i64, Vec<ReadTarget>)>,
    /// Targets that resolved to no frame.
    pub unresolved: Vec<ReadTarget>,
    /// Why the call stopped early, if it did.
    pub stop: Option<ScreenTextStop>,
    /// The timestamps of those of [`Self::frames`] whose pixels equal the image
    /// read just before, whose whole reading they took.
    pub repeated: Vec<i64>,
    /// The timestamps of frames read and left out, because a line's reading came
    /// from a frame that gave no text, or that was itself left out. Their targets
    /// stay pending; a later round of the call may name one as an origin.
    pub left_out: Vec<i64>,
}

impl ScreenTextExtension {
    /// How much of [`Self::frames`] was recognised and how much reused; a failed
    /// frame adds nothing.
    #[must_use]
    pub fn reuse(&self) -> ScreenTextReuse {
        let lines = || self.frames.iter().flat_map(ScreenTextFrame::lines);
        let took =
            |origin: fn(LineOrigin) -> bool| lines().filter(|line| origin(line.origin)).count();
        ScreenTextReuse {
            frames_reused: self
                .frames
                .iter()
                .filter(|frame| {
                    matches!(frame.outcome, ScreenTextOutcome::Read { .. })
                        && self.repeated.contains(&frame.frame.pts)
                })
                .count(),
            lines_recognised: took(|origin| matches!(origin, LineOrigin::Recognised)),
            lines_reused: took(|origin| matches!(origin, LineOrigin::Identical { .. })),
            lines_reused_similar: took(LineOrigin::is_similar),
        }
    }

    /// Leaves only the frames `committed` holds, each as it holds it.
    ///
    /// [`merge_screen_text`] leaves a frame out when a line's origin gave no
    /// text, so it was not read as far as the caller can tell; and it keeps the
    /// record another writer committed first, whose lines are the ones to count.
    /// Where that record's reading differs from this call's, the frame no longer
    /// counts as [`Self::repeated`] either.
    pub fn keep_committed(&mut self, committed: Option<&ScreenTextIndex>) {
        let committed = committed.filter(|index| *index.scope() == self.scope);
        let repeated = &mut self.repeated;
        self.frames.retain_mut(|frame| {
            let held = committed.and_then(|index| index.frame_at_pts(frame.frame.pts));
            if let Some(held) = held {
                // Only the reading: the index may have joined more targets to the frame.
                if held.outcome != frame.outcome {
                    repeated.retain(|pts| *pts != frame.frame.pts);
                }
                frame.clone_from(held);
            }
            held.is_some()
        });
    }
}

/// A request to read a plan's pending targets.
#[derive(Clone, Copy, Debug)]
pub struct ReadScreenTextRequest<'a> {
    /// The session, source and stream, and the profile; the provider is the engine's own.
    pub session_id: &'a vsift_domain::SessionId,
    /// The session's source.
    pub source_id: &'a vsift_domain::SourceId,
    /// The profile the engine reads with.
    pub profile: vsift_domain::ScreenTextProfile,
    /// The session's newest index, if any.
    pub previous: Option<&'a ScreenTextIndex>,
    /// Every target of the plan, in time order.
    pub plan: &'a [ReadTarget],
    /// How the call reads.
    pub reading: ScreenTextReading,
    /// Most frames this call reads.
    pub max_frames: u16,
    /// How many more index revisions the session may hold; with none the call
    /// fails as [`ScreenTextBuildError::IndexFull`] before the engine runs at all.
    pub revisions_left: usize,
    /// Frames earlier rounds of the same call read and left out
    /// ([`ScreenTextExtension::left_out`]), which the engine may still name.
    pub left_out: &'a [i64],
}

/// How many more frames the continued index (or a new one) can take: the frame
/// bound, and the line bound as if every new frame held the most lines a frame
/// may. The budget is clipped to this before anything is read, so a full index
/// costs no runner work and a commit never fails on these bounds (RV-2 finding 5).
/// A frame that a complete reading reads again takes no more room, but is counted
/// as if it did, which can only stop a nearly full index a little early.
#[must_use]
pub fn frames_with_room(continued: Option<&ScreenTextIndex>) -> usize {
    let (frames, lines) = continued.map_or((0, 0), |index| {
        (
            index.frames().len(),
            index
                .frames()
                .iter()
                .map(|frame| frame.lines().len())
                .sum::<usize>(),
        )
    });
    let by_frames = MAX_SCREEN_TEXT_FRAMES.saturating_sub(frames);
    let by_lines = MAX_SCREEN_TEXT_LINES.saturating_sub(lines) / MAX_SCREEN_TEXT_LINES_PER_FRAME;
    by_frames.min(by_lines)
}

/// Derives the identity of revision `number` of an index of `scope`.
///
/// # Errors
///
/// [`ScreenTextError::InvalidFrames`] only if the derived value were not canonical.
pub fn screen_text_index_id(
    scope: &ScreenTextScope,
    number: NonZeroU32,
) -> Result<ScreenTextIndexId, ScreenTextError> {
    ScreenTextIndexId::parse(scope_identity(
        "sti_",
        "vsift.screen-text-index.v1",
        scope,
        &[&number.get().to_string()],
    ))
    .map_err(|_| ScreenTextError::InvalidFrames)
}

/// Derives the identity of the `ordinal`-th line (from 1) read off the frame at `pts`.
///
/// # Errors
///
/// [`ScreenTextError::DuplicateLine`] only if the derived value were not canonical.
pub fn screen_text_line_id(
    scope: &ScreenTextScope,
    pts: i64,
    ordinal: usize,
) -> Result<ScreenTextLineId, ScreenTextError> {
    ScreenTextLineId::parse(scope_identity(
        "stl_",
        "vsift.screen-text-line.v1",
        scope,
        &[&pts.to_string(), &ordinal.to_string()],
    ))
    .map_err(|_| ScreenTextError::DuplicateLine)
}

/// [`screen_text_line_id`] for a line of a frame that was read quickly
/// ([`ScreenTextFrame::read_quickly`]).
///
/// A complete reading may later replace that frame's lines, so they have
/// identities of their own: one identity never names two texts.
///
/// # Errors
///
/// As [`screen_text_line_id`].
pub fn quick_screen_text_line_id(
    scope: &ScreenTextScope,
    pts: i64,
    ordinal: usize,
) -> Result<ScreenTextLineId, ScreenTextError> {
    ScreenTextLineId::parse(scope_identity(
        "stl_",
        "vsift.screen-text-line.v1",
        scope,
        &[
            &pts.to_string(),
            &ordinal.to_string(),
            ScreenTextReading::Quick.identifier(),
        ],
    ))
    .map_err(|_| ScreenTextError::DuplicateLine)
}

fn scope_identity(prefix: &str, domain: &str, scope: &ScreenTextScope, tail: &[&str]) -> String {
    let stream = scope.stream_index.to_string();
    let mut parts = vec![
        scope.session_id.as_str(),
        scope.source_id.as_str(),
        stream.as_str(),
        scope.profile.identifier(),
        scope.provider.runner_sha256.as_str(),
        scope.provider.runner_version.as_str(),
        scope.provider.runtime_version.as_str(),
        scope.provider.detector_sha256.as_str(),
        scope.provider.recognizer_sha256.as_str(),
    ];
    parts.extend_from_slice(tail);
    derived_identity(prefix, domain, &parts)
}

/// Checks that every identity in `index` is the one its content derives.
///
/// # Errors
///
/// [`ScreenTextError::InvalidFrames`] for the revision identity and
/// [`ScreenTextError::DuplicateLine`] for a line identity.
pub fn verify_screen_text_identities(index: &ScreenTextIndex) -> Result<(), ScreenTextError> {
    if screen_text_index_id(index.scope(), index.revision())? != *index.id() {
        return Err(ScreenTextError::InvalidFrames);
    }
    for frame in index.frames() {
        let identity = line_identity(frame.read_quickly());
        for (ordinal, line) in frame.lines().iter().enumerate() {
            if identity(index.scope(), frame.frame.pts, ordinal + 1)? != line.id {
                return Err(ScreenTextError::DuplicateLine);
            }
        }
    }
    Ok(())
}

/// How the lines of a frame are identified, by whether it was read quickly.
fn line_identity(
    read_quickly: bool,
) -> fn(&ScreenTextScope, i64, usize) -> Result<ScreenTextLineId, ScreenTextError> {
    if read_quickly {
        quick_screen_text_line_id
    } else {
        screen_text_line_id
    }
}

/// The index `provider` continues: `previous` when the same engine build read it.
#[must_use]
pub fn continued_index<'a>(
    previous: Option<&'a ScreenTextIndex>,
    provider: &ScreenTextProvider,
) -> Option<&'a ScreenTextIndex> {
    previous.filter(|index| index.scope().provider == *provider)
}

/// The targets of `plan` that `reading` has still to read, given `continued`
/// (see [`continued_index`]): those it has not attempted, and to a complete
/// reading also those whose frame was read quickly.
#[must_use]
pub fn pending_targets<'a>(
    plan: &'a [ReadTarget],
    continued: Option<&ScreenTextIndex>,
    reading: ScreenTextReading,
) -> Vec<&'a ReadTarget> {
    plan.iter()
        .filter(|target| continued.is_none_or(|index| !index.settles(target, reading)))
        .collect()
}

/// Reads the plan's pending targets, at most `max_frames` new frames, in time order.
///
/// The budget is clipped to the room the index has left ([`frames_with_room`]):
/// a call with no room stops as [`ScreenTextStop::IndexFull`] with nothing read
/// and no batch run, and one that fills the index stops so too.
///
/// # Errors
///
/// [`ScreenTextBuildError::IndexFull`] when the session has no index revision
/// left ([`ReadScreenTextRequest::revisions_left`]), before the engine runs;
/// [`ScreenTextBuildError::Engine`] when the engine cannot report its identity,
/// [`ScreenTextBuildError::ScopeMismatch`] for a previous index of another stream
/// or session, and [`ScreenTextBuildError::Index`] when an identity cannot be derived.
#[allow(
    clippy::too_many_lines,
    reason = "the order of resolution, budget and reading is the contract; keep it in one place"
)]
pub async fn read_screen_text_within<X: FrameExtractor, R: ScreenTextReader, C: EvidenceControl>(
    request: ReadScreenTextRequest<'_>,
    extractor: &X,
    reader: &R,
    control: &C,
) -> Result<ScreenTextExtension, ScreenTextBuildError> {
    let stream = extractor.stream();
    if request.revisions_left == 0 {
        // The session-wide budget does not depend on the build: no runner work.
        return Err(ScreenTextBuildError::IndexFull);
    }
    let provider = reader
        .identity()
        .await
        .map_err(ScreenTextBuildError::Engine)?;
    let scope = ScreenTextScope {
        session_id: request.session_id.clone(),
        source_id: request.source_id.clone(),
        stream_index: stream.stream_index,
        profile: request.profile,
        provider: provider.clone(),
    };
    if let Some(previous) = request.previous
        && (previous.scope().session_id != scope.session_id
            || previous.scope().source_id != scope.source_id
            || previous.scope().stream_index != scope.stream_index
            || previous.scope().profile != scope.profile)
    {
        return Err(ScreenTextBuildError::ScopeMismatch);
    }
    let continued = continued_index(request.previous, &provider);
    let pending = pending_targets(request.plan, continued, request.reading);
    let mut extension = ScreenTextExtension {
        scope,
        reading: request.reading,
        read_as: reader.reads_as(request.reading),
        frames: Vec::new(),
        joined: Vec::new(),
        unresolved: Vec::new(),
        stop: None,
        repeated: Vec::new(),
        left_out: Vec::new(),
    };
    let asked = usize::from(request.max_frames.clamp(1, MAX_SCREEN_TEXT_FRAMES_PER_CALL));
    let room = frames_with_room(continued);
    let budget = asked.min(room);
    let full_stop = if room < asked {
        ScreenTextStop::IndexFull
    } else {
        ScreenTextStop::FrameLimit
    };
    if budget == 0 {
        if !pending.is_empty() {
            extension.stop = Some(ScreenTextStop::IndexFull);
        }
        return Ok(extension);
    }
    let mut resolved: Vec<(ListedFrame, Vec<ReadTarget>)> = Vec::new();
    // Resolve targets in time order; targets close together share one listing.
    let mut remaining = pending.as_slice();
    while let Some(first) = remaining.first() {
        if resolved.len() >= budget {
            break;
        }
        if let Some(stop) = stopped(control) {
            extension.stop = Some(stop);
            break;
        }
        let group_end = remaining
            .iter()
            .position(|target| {
                target.time.as_micros() - first.time.as_micros() > MAX_SHARED_LISTING_MICROS
            })
            .unwrap_or(remaining.len());
        let whole = remaining;
        let (group, rest) = remaining.split_at(group_end);
        let Some(last) = group.last() else { break };
        if first.time >= stream.duration {
            extension
                .unresolved
                .extend(group.iter().map(|target| (*target).clone()));
            remaining = rest;
            continue;
        }
        let reach = FrameTolerance::DEFAULT.as_micros().saturating_add(1);
        let Ok(listed) = TimeRange::new(
            first.time,
            MediaTime::from_micros(last.time.as_micros().saturating_add(reach)),
        ) else {
            extension
                .unresolved
                .extend(group.iter().map(|target| (*target).clone()));
            remaining = rest;
            continue;
        };
        let listing = match extractor.list_frames(listed).await {
            Ok(listing) => listing,
            Err(error) => {
                extension.stop = Some(media_stop(error));
                break;
            }
        };
        remaining = rest;
        for (position, target) in group.iter().enumerate() {
            let tolerance = if target.candidate.is_some() {
                FrameTolerance::EXACT
            } else {
                FrameTolerance::DEFAULT
            };
            let selected =
                match select_frame(&listing, target.time, FrameSelection::AtOrAfter, tolerance) {
                    Ok(selected) => selected,
                    // A dense listing is cut at its frame bound, and a target at
                    // or near the cut is one the listing cannot decide: frames
                    // may well be displayed there, so it is not "unresolved".
                    // The group is split and listed again from this target.
                    Err(FrameSelectionError::OutsideListing) => {
                        if position == 0 {
                            // Nothing was decided, so listing again from here
                            // would give the same answer: stop, with every
                            // target left pending.
                            extension.stop =
                                Some(ScreenTextStop::Media(EvidenceMediaError::ResourceLimit));
                        } else {
                            remaining = whole.get(position..).unwrap_or_default();
                        }
                        break;
                    }
                    Err(_) => {
                        extension.unresolved.push((*target).clone());
                        continue;
                    }
                };
            let pts = selected.frame.pts;
            let held = continued.and_then(|index| index.frame_at_pts(pts));
            if held.is_some_and(|frame| !replaced_by(request.reading, frame)) {
                match extension.joined.iter_mut().find(|(held, _)| *held == pts) {
                    Some((_, targets)) => targets.push((*target).clone()),
                    None => extension.joined.push((pts, vec![(*target).clone()])),
                }
            } else {
                match resolved.iter_mut().find(|(frame, _)| frame.pts == pts) {
                    Some((_, targets)) => targets.push((*target).clone()),
                    None => resolved.push((selected.frame, vec![(*target).clone()])),
                }
            }
        }
        if extension.stop.is_some() {
            break;
        }
    }
    resolved.sort_by_key(|(frame, _)| frame.pts);
    if resolved.len() > budget || (extension.stop.is_none() && !remaining.is_empty()) {
        // Frames past the budget stay pending: their targets were not attempted.
        resolved.truncate(budget);
        extension.stop = extension.stop.or(Some(full_stop));
    }
    let batch_size = extractor
        .max_frames_per_run()
        .min(reader.max_images_per_run())
        .max(1);
    for batch in resolved.chunks(batch_size) {
        if let Some(stop) = stopped(control) {
            extension.stop = Some(stop);
            break;
        }
        let pts: Vec<i64> = batch.iter().map(|(frame, _)| frame.pts).collect();
        let images = match extractor.frames(&pts).await {
            Ok(images) if images.len() == batch.len() => images,
            Ok(_) => {
                extension.stop = Some(ScreenTextStop::Media(EvidenceMediaError::FrameNotFound));
                break;
            }
            Err(error) => {
                extension.stop = Some(media_stop(error));
                break;
            }
        };
        let handed: Vec<ScreenTextImage<'_>> = images
            .iter()
            .zip(&pts)
            .map(|(image, pts)| ScreenTextImage {
                png: &image.png,
                dimensions: stream.displayed,
                pts: *pts,
            })
            .collect();
        let readings = match reader.read(&provider, &handed, request.reading).await {
            Ok(readings) if readings.len() == batch.len() => readings,
            Ok(_) => {
                extension.stop = Some(ScreenTextStop::Engine(
                    ScreenTextReadError::UnparseableOutput,
                ));
                break;
            }
            Err(ScreenTextReadError::Cancelled) => {
                extension.stop = Some(ScreenTextStop::Cancelled);
                break;
            }
            Err(ScreenTextReadError::Deadline) => {
                extension.stop = Some(ScreenTextStop::Deadline);
                break;
            }
            Err(error) => {
                extension.stop = Some(ScreenTextStop::Engine(error));
                break;
            }
        };
        for ((listed, targets), reading) in batch.iter().zip(readings) {
            let frame = frame_ref(&stream, *listed);
            let same_as_previous = matches!(
                &reading,
                EngineReading::Lines {
                    same_as_previous: true,
                    ..
                }
            );
            let left_out =
                |pts: &i64| extension.left_out.contains(pts) || request.left_out.contains(pts);
            // This call's own reading of a frame comes first: it may replace
            // the one the index holds.
            let held = |pts: i64| {
                extension
                    .frames
                    .iter()
                    .find(|read| read.frame.pts == pts)
                    .or_else(|| continued.and_then(|index| index.frame_at_pts(pts)))
            };
            let outcome = match origins(&reading, frame.pts, request.reading, left_out, held) {
                Origins::Held => checked_outcome(&extension.scope, &frame, reading)?,
                Origins::Unknown => ScreenTextOutcome::Failed(ScreenTextFailure::EngineFailed),
                // The reading is sound, but it could not say where it came
                // from. The frame stays pending: the next call recognises it
                // afresh, because a frame that failed is not read again.
                Origins::WithoutText => {
                    extension.left_out.push(frame.pts);
                    continue;
                }
            };
            if same_as_previous && matches!(outcome, ScreenTextOutcome::Read { .. }) {
                extension.repeated.push(frame.pts);
            }
            extension.frames.push(ScreenTextFrame {
                frame,
                targets: targets.clone(),
                outcome,
            });
        }
    }
    Ok(extension)
}

const fn frame_ref(stream: &VideoStreamFacts, frame: ListedFrame) -> FrameRef {
    FrameRef {
        stream_index: stream.stream_index,
        time_base: stream.time_base,
        pts: frame.pts,
        time: frame.time,
        dimensions: stream.displayed,
    }
}

fn stopped<C: EvidenceControl>(control: &C) -> Option<ScreenTextStop> {
    control.stop().map(|stop| match stop {
        EvidenceStop::DeadlineExceeded => ScreenTextStop::Deadline,
        EvidenceStop::Cancelled => ScreenTextStop::Cancelled,
    })
}

const fn media_stop(error: EvidenceMediaError) -> ScreenTextStop {
    match error {
        EvidenceMediaError::Cancelled => ScreenTextStop::Cancelled,
        EvidenceMediaError::Deadline => ScreenTextStop::Deadline,
        other => ScreenTextStop::Media(other),
    }
}

/// Whether a call of `reading` reads `held` again and replaces it: only a
/// complete one does, and only a frame that was read quickly.
fn replaced_by(reading: ScreenTextReading, held: &ScreenTextFrame) -> bool {
    reading == ScreenTextReading::Complete && held.read_quickly()
}

/// Drops every frame with a line whose origin is not a held frame with text, so
/// that it stays pending and is read afresh. Another writer may have recorded a
/// frame of this call as failed first, and its record is kept. A dropped frame
/// may itself be an origin, so this repeats until nothing more is dropped. The
/// frames of a revision hold every origin they name, so a frame of the revision
/// before can only go when a complete reading of its origin gave no text.
fn drop_without_origin(frames: &mut Vec<ScreenTextFrame>) {
    loop {
        let with_text: BTreeSet<i64> = frames
            .iter()
            .filter(|frame| frame.has_text())
            .map(|frame| frame.frame.pts)
            .collect();
        let before = frames.len();
        frames.retain(|frame| {
            frame
                .lines()
                .iter()
                .filter_map(|line| line.origin.other_frame())
                .all(|pts| with_text.contains(&pts))
        });
        if frames.len() == before {
            return;
        }
    }
}

/// What the frames a reading's lines are said to come from are.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Origins {
    /// Each is another frame with text that the index will hold, or there are none.
    Held,
    /// One is the frame itself, or a frame this session has not read, or a
    /// complete reading took one by similarity, or more were taken so than the
    /// engine counted: its answer is wrong.
    Unknown,
    /// One is a frame that gave no text the index keeps: its reading failed, or
    /// it was left out.
    WithoutText,
}

/// Looks up every origin of `reading`, the reading of the frame at `pts`: `held`
/// finds a frame the index holds or this call has read, and `left_out` says
/// whether the call read a frame and left it out.
fn origins<'a>(
    reading: &EngineReading,
    pts: i64,
    asked: ScreenTextReading,
    left_out: impl Fn(&i64) -> bool,
    held: impl Fn(i64) -> Option<&'a ScreenTextFrame>,
) -> Origins {
    let EngineReading::Lines {
        lines,
        lines_similar,
        ..
    } = reading
    else {
        return Origins::Held;
    };
    let kept_similar = lines.iter().filter(|line| line.origin.is_similar()).count();
    if kept_similar > *lines_similar || (asked == ScreenTextReading::Complete && *lines_similar > 0)
    {
        return Origins::Unknown;
    }
    let mut without_text = false;
    for origin in lines.iter().filter_map(|line| line.origin.other_frame()) {
        if origin == pts {
            return Origins::Unknown;
        }
        match held(origin) {
            Some(frame) => without_text |= !frame.has_text(),
            None if left_out(&origin) => without_text = true,
            None => return Origins::Unknown,
        }
    }
    if without_text {
        Origins::WithoutText
    } else {
        Origins::Held
    }
}

/// The engine's reading of one frame, checked: any line that is not valid makes
/// the whole reading a failure, never a repaired line.
fn checked_outcome(
    scope: &ScreenTextScope,
    frame: &FrameRef,
    reading: EngineReading,
) -> Result<ScreenTextOutcome, ScreenTextBuildError> {
    let (lines, truncated, reading) = match reading {
        EngineReading::Lines {
            lines,
            truncated,
            lines_similar,
            ..
        } => (
            lines,
            truncated,
            if lines_similar > 0 {
                ScreenTextReading::Quick
            } else {
                ScreenTextReading::Complete
            },
        ),
        EngineReading::Rejected => {
            return Ok(ScreenTextOutcome::Failed(ScreenTextFailure::ImageRejected));
        }
        EngineReading::Failed => {
            return Ok(ScreenTextOutcome::Failed(ScreenTextFailure::EngineFailed));
        }
    };
    if lines.len() > MAX_SCREEN_TEXT_LINES_PER_FRAME {
        return Ok(ScreenTextOutcome::Failed(ScreenTextFailure::EngineFailed));
    }
    let identity = line_identity(reading == ScreenTextReading::Quick);
    let mut checked = Vec::with_capacity(lines.len());
    for (ordinal, line) in lines.into_iter().enumerate() {
        let region = TextRegion::new(line.x, line.y, line.width, line.height, frame.dimensions);
        let text = ScreenText::parse(line.text);
        let confidence = Confidence::provider_score(
            line.confidence_basis_points,
            ConfidenceOrigin::ProviderUncalibrated,
        );
        let (Ok(region), Ok(text), Ok(confidence)) = (region, text, confidence) else {
            return Ok(ScreenTextOutcome::Failed(ScreenTextFailure::EngineFailed));
        };
        let id = identity(scope, frame.pts, ordinal + 1).map_err(ScreenTextBuildError::Index)?;
        checked.push(ScreenTextLine {
            id,
            region,
            text,
            confidence,
            origin: line.origin,
        });
    }
    Ok(ScreenTextOutcome::Read {
        lines: checked,
        truncated,
        reading,
    })
}

/// The plan of a range taken from the windows a visual index already holds.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AnalysedWindowsPlan {
    /// The range clipped to the video.
    pub range: TimeRange,
    /// Every candidate of the range and the periodic reads in recorded windows.
    pub plan: Vec<ReadTarget>,
    /// Periodic reads left out until their windows are analysed.
    pub awaiting_analysis: usize,
    /// The visual index's gaps in the range.
    pub gaps: Vec<VisualCoverageGap>,
}

/// Plans `requested` from `visual` without analysing anything: candidates and
/// periodic reads only inside windows the index has recorded (analysed or
/// undecodable), the periodic reads of the other windows counted as awaiting
/// analysis (ADR 0033's background `prepare` job reads text after its visual
/// stream has analysed the windows, and must never start that analysis
/// itself). The engine calls it once per session.
///
/// # Errors
///
/// [`AnalysedPlanError::RangeOutsideSource`] when nothing of the range lies in
/// the video, and [`AnalysedPlanError::Period`] for a period outside its bounds.
pub fn plan_analysed_windows(
    visual: &VisualIndex,
    requested: TimeRange,
    period_micros: u64,
) -> Result<AnalysedWindowsPlan, AnalysedPlanError> {
    let range = crate::clip_to_source(requested, visual.duration())
        .map_err(|_| AnalysedPlanError::RangeOutsideSource)?;
    let candidates: Vec<(VisualCandidateId, MediaTime)> = visual
        .candidates_in(range)
        .map(|candidate| (candidate.id().clone(), candidate.representative()))
        .collect();
    let recorded = |time: MediaTime| {
        u32::try_from(time.as_micros() / VISUAL_WINDOW_MICROS)
            .is_ok_and(|ordinal| visual.window(ordinal).is_some())
    };
    let (plan, awaiting_analysis) =
        plan_reads_in_analysed_windows(range, &candidates, period_micros, recorded)
            .map_err(|_| AnalysedPlanError::Period)?;
    Ok(AnalysedWindowsPlan {
        range,
        plan,
        awaiting_analysis,
        gaps: visual.coverage_gaps(range),
    })
}

/// Why a range could not be planned from the analysed windows.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AnalysedPlanError {
    /// Nothing of the range lies inside the video.
    RangeOutsideSource,
    /// The period is outside one second to ten minutes.
    Period,
}

impl fmt::Display for AnalysedPlanError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::RangeOutsideSource => "the range lies outside the video",
            Self::Period => "the read period is outside one second to ten minutes",
        })
    }
}

impl Error for AnalysedPlanError {}

/// The next revision: the continued index's frames with this call's frames,
/// joined targets and unresolved targets added, or `None` when nothing changed.
/// A frame of a complete reading replaces the same frame read quickly, whatever
/// it gave; the targets of both are kept.
///
/// `previous` read by another engine build is not continued: the revision starts a
/// new index of the extension's engine.
///
/// # Errors
///
/// [`ScreenTextBuildError::ScopeMismatch`] when the continued index describes another
/// scope, and [`ScreenTextBuildError::Index`] when the revision would break a bound.
pub fn merge_screen_text(
    previous: Option<&ScreenTextIndex>,
    extension: &ScreenTextExtension,
    period_micros: u64,
) -> Result<Option<ScreenTextIndex>, ScreenTextBuildError> {
    let scope = &extension.scope;
    let base = continued_index(previous, &scope.provider);
    if base.is_some_and(|index| index.scope() != scope) {
        return Err(ScreenTextBuildError::ScopeMismatch);
    }
    let mut frames: Vec<ScreenTextFrame> = base
        .map(|index| index.frames().to_vec())
        .unwrap_or_default();
    let mut unresolved: Vec<ReadTarget> = base
        .map(|index| index.unresolved().to_vec())
        .unwrap_or_default();
    let mut changed = base.is_some_and(|index| index.period_micros() != period_micros);
    let added = extension
        .joined
        .iter()
        .map(|(pts, targets)| (*pts, targets.as_slice(), None))
        .chain(
            extension
                .frames
                .iter()
                .map(|frame| (frame.frame.pts, frame.targets.as_slice(), Some(frame))),
        );
    for (pts, targets, frame) in added {
        match frames.binary_search_by_key(&pts, |held| held.frame.pts) {
            Ok(at) => {
                if let Some(held) = frames.get_mut(at) {
                    if let Some(frame) = frame
                        && replaced_by(extension.reading, held)
                    {
                        held.outcome = frame.outcome.clone();
                        changed = true;
                    }
                    for target in targets {
                        if !held.targets.contains(target) {
                            held.targets.push(target.clone());
                            changed = true;
                        }
                    }
                }
            }
            Err(at) => {
                if let Some(frame) = frame {
                    frames.insert(at, frame.clone());
                }
            }
        }
    }
    drop_without_origin(&mut frames);
    // A frame of the revision before is dropped only when another was replaced,
    // which is a change already; otherwise any more frames are new ones.
    changed |= frames.len() > base.map_or(0, |index| index.frames().len());
    for target in &extension.unresolved {
        if !unresolved.contains(target) {
            unresolved.push(target.clone());
            changed = true;
        }
    }
    if !changed && base.is_some() {
        return Ok(None);
    }
    if base.is_none() && frames.is_empty() && unresolved.is_empty() {
        return Ok(None);
    }
    let number = base
        .map_or(Some(NonZeroU32::MIN), |index| {
            index.revision().checked_add(1)
        })
        .ok_or(ScreenTextBuildError::Index(ScreenTextError::TooLarge))?;
    let id = screen_text_index_id(scope, number).map_err(ScreenTextBuildError::Index)?;
    ScreenTextIndex::new(ScreenTextIndexParts {
        id,
        revision: number,
        scope: scope.clone(),
        period_micros,
        frames,
        unresolved,
    })
    .map(Some)
    .map_err(ScreenTextBuildError::Index)
}

#[cfg(test)]
mod tests;
