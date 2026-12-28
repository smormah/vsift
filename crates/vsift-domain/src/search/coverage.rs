//! What a transcript search could and could not see.
//!
//! A search can only find words that a transcript holds. An agent that is not
//! told which parts of the video were never transcribed would read "no hit" as
//! "not said", so every search reports, for the range it searched, which parts
//! a transcript covers, which it does not, and where local recognition found no
//! speech at all. Search looks at transcript text only; on-screen text is out
//! of its scope.
//!
//! `transcript get` uses the same rule (#373): the application's transcript read
//! gives a read the coverage of the range it reads by [`SearchCoverage::of`], so
//! a read and a search over one range name the same gaps. The type keeps the
//! name it was written under; it is not search's alone.
//!
//! Coverage is derived from the revision's own provenance:
//!
//! - **Supplied transcript:** `VSift` cannot know which parts of the video a
//!   supplied file was meant to cover, so the file is taken to cover the whole
//!   source and the basis says its completeness is not verified.
//! - **Local ASR:** every chunk window of the run was examined. A window whose
//!   audio was transcribed, or found silent, or had no audio at all, is
//!   covered; a part of the video no run examined is not. Silent and audio-less
//!   windows that no transcribed window overlaps are reported as no speech. A
//!   window whose recognised output was unusable
//!   ([`AsrChunkOutcome::Unusable`]) is examined but **not covered**, and is not
//!   no speech either: the recognizer may have been given speech it could not
//!   place, so a word said there cannot be found (#353). The parts of it that a
//!   neighbouring window, which overlaps it by five seconds, transcribed are
//!   covered by that window.
//! - **Spliced revision:** the revision's own run covers the range it replaced;
//!   outside that range, each revision whose segments it carries contributes
//!   its own coverage by the same rules. A run whose segments were all replaced
//!   is no longer recorded in the revision, so what only it examined counts as
//!   not covered: the report can understate coverage, never overstate it.
//!
//! **The rule that keeps it so, in one sentence (#353):** a revision covers an
//! instant only where it holds a segment there or a run it still records read
//! that audio, and an earlier run's window is never counted inside a range a
//! later run replaced (the later run's own windows are counted there) nor
//! inside a part the superseded revision did not itself cover
//! ([`TranscriptRevision::carried_untranscribed`], recorded by a spliced
//! revision wherever a window or file it carries would be counted over such a
//! part, because a revision keeps the provenance only of the runs whose text it
//! carries). So a part some run could not read stays untranscribed through
//! every later retranscription, however far from it, until a run reads it; and
//! the text a revision keeps there ([`crate::EarlierTextRule`]) is covered by
//! that text and nothing else of the part is.
//!
//! **Words that no segment holds (#359).** A window a run transcribed covers
//! what it read, but not a stretch where the recogniser wrote words that were
//! rejected and are in no segment ([`TranscriptRevision::unplaced`]): the run
//! read the audio and has nothing to show for those words, so an agent that
//! searched for them would read "no hit" as "not said". Such a stretch is
//! covered only by a segment of the revision (its own words, or text it kept)
//! or by a window the run found silent, and otherwise is listed as
//! untranscribed. Stretches shorter than the merge's tolerance are never
//! recorded ([`crate::SEAM_COVERAGE_TOLERANCE_MICROS`]), so a recording whose
//! rejected segments left only noise is covered whole, as it was. A later
//! retranscription keeps such a stretch untranscribed where the revision it
//! supersedes did, by the same record as a part some run could not read
//! ([`TranscriptRevision::carried_untranscribed`]). Since decoding profile
//! `r0-v2` (#678) such a stretch can also be a suspected loop that a chunk's
//! second decoding dropped without writing words there, and other words that
//! went with it: a gap, not a flagged stretch, because nothing is left there to
//! quote.
//!
//! **Where a run wrote no words over sound (story Q19).** A chunk can stop
//! writing words partway through and say nothing: the recogniser's own early
//! ending, with no segment rejected and so nothing unplaced. The revision
//! records the stretch after the chunk's last words, in the part only it
//! heard, where its audio is not silent ([`TranscriptRevision::wordless`]).
//! Such a stretch is **neither transcribed nor untranscribed**: it is listed
//! on its own ([`SearchCoverage::wordless`]), because it may well be a pause
//! (the silence test passes room noise), so it does not make coverage
//! incomplete, and because a word said there cannot be found, so it is not
//! counted as transcribed either. A segment of the revision or a window the
//! run found silent covers it, as for unplaced words. Since story Q19 the
//! transcribed, untranscribed and wordless parts split the searched range,
//! with the no-speech parts inside the transcribed ones. A spliced revision
//! keeps a wordless stretch of the revision it supersedes only as an
//! untranscribed part (see [`carried_untranscribed_for`]): it marks more
//! untranscribed and never less.
//!
//! No-speech ranges never contain a segment of the revision.
//!
//! **Repetition the recogniser may have invented (#678).** Coverage also
//! carries the reading rule for recogniser loops
//! ([`super::repetition`]): the segments a reader should check against the
//! audio before quoting, and their time within the searched range. That time
//! is not a gap: it stays transcribed, and [`SearchCoverage::is_complete`]
//! does not change for it.
//!
//! **Words the person's terms may have prompted (ADR 0040).** Coverage also
//! carries the terms' reading rule: for each local-recognition segment whose
//! run was prompted with the person's terms, which of the two flags of
//! [`crate::PromptFlags`] apply. Like the repetition flag it is computed here,
//! when the transcript is read, so `transcript get`, `search` and the
//! library's read cannot disagree, and nothing is stored.
//!
//! **Text that may be in the wrong language (story Q23).** Coverage also
//! carries the segments of the chunks whose language their run doubted, and
//! their time. This verdict is not worked out here: the run made it once and
//! recorded it with the chunk ([`ChunkLanguage`]), so every read of a
//! revision looks up the same answer. Like suspected repetition it is not a
//! gap.

use std::collections::{BTreeMap, BTreeSet};

use super::repetition::suspected_repetition;
use crate::{
    AsrChunkOutcome, AsrRun, ChunkLanguage, InheritedRevision, LanguageDoubt, PromptFlags,
    RevisionState, SegmentOrigin, TimeRange, TranscriptProvenance, TranscriptRevision,
    TranscriptSegment, TranscriptSegmentId,
    spans::{Span, join_nearest, merged, span, subtract, to_range, to_ranges},
};

/// Where the words of a searched revision came from, which says how far its
/// coverage can be trusted.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CoverageBasis {
    /// A supplied `SubRip` or `WebVTT` file. It is taken to cover the whole
    /// source, but `VSift` has not verified that it is complete.
    SuppliedTranscript,
    /// Local speech recognition only; coverage is what the runs examined.
    LocalAsr,
    /// Local speech recognition of part of the source, spliced into a revision
    /// that still carries supplied text elsewhere, whose completeness is not
    /// verified.
    Mixed,
}

impl CoverageBasis {
    /// Every basis, in declaration order.
    pub const ALL: [Self; 3] = [Self::SuppliedTranscript, Self::LocalAsr, Self::Mixed];

    /// Stable identifier written to the coverage `basis` field.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::SuppliedTranscript => "supplied_transcript",
            Self::LocalAsr => "local_asr",
            Self::Mixed => "mixed",
        }
    }
}

/// The coverage of one search: the searched range split into transcribed and
/// untranscribed parts, with the no-speech parts of the transcribed ones.
///
/// Every list is in start order, merged (no two ranges overlap or touch) and
/// clipped to the searched range.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SearchCoverage {
    basis: CoverageBasis,
    searched: Option<TimeRange>,
    transcribed: Vec<TimeRange>,
    untranscribed: Vec<TimeRange>,
    no_speech: Vec<TimeRange>,
    wordless: Vec<TimeRange>,
    pending: Vec<TimeRange>,
    repetition_suspected: Vec<TimeRange>,
    repeated_segments: BTreeSet<TranscriptSegmentId>,
    prompt_flagged: BTreeMap<TranscriptSegmentId, PromptFlags>,
    language_suspected: Vec<TimeRange>,
    language_segments: BTreeMap<TranscriptSegmentId, LanguageDoubt>,
}

impl SearchCoverage {
    /// The coverage of `revision` within `window`, or within its whole source
    /// segment without a window.
    ///
    /// The searched range is the window clipped to the source segment; a
    /// window wholly outside the source searches nothing and has no ranges.
    #[must_use]
    pub fn of(revision: &TranscriptRevision, window: Option<TimeRange>) -> Self {
        let source = span(revision.source_segment().range());
        let searched = match window {
            None => Some(source),
            Some(window) => intersection(span(window), source),
        };
        let (basis, transcribed, no_speech, wordless) = revision_coverage(revision, source);
        let Some(searched_span) = searched else {
            return Self {
                basis,
                searched: None,
                transcribed: Vec::new(),
                untranscribed: Vec::new(),
                no_speech: Vec::new(),
                wordless: Vec::new(),
                pending: Vec::new(),
                repetition_suspected: Vec::new(),
                repeated_segments: BTreeSet::new(),
                prompt_flagged: BTreeMap::new(),
                language_suspected: Vec::new(),
                language_segments: BTreeMap::new(),
            };
        };
        // An open or stopped revision's own run counts only before the time it
        // is published until (ADR 0033): from there on only the revision's
        // segments cover anything (a stopped revision's earlier text kept past
        // it, an open one's last segments where they overhang it), and what an
        // open revision has not covered there is pending.
        // A stopped revision's cut ends with the range its run replaced: after
        // it the text it carries counts as it always did. An open one carries
        // nothing after the time it is published until, so its cut runs to the
        // end of the source.
        let cut_end = match (revision.state(), revision.replaced_range()) {
            (RevisionState::Stopped, Some(replaced)) => replaced.end().as_micros(),
            _ => source.1,
        };
        let cut = revision
            .published_until()
            .and_then(|until| intersection((until.as_micros(), cut_end), searched_span))
            .map_or_else(Vec::new, |cut| vec![cut]);
        let segments_in_cut = subtract(
            &cut,
            &subtract(
                &cut,
                &merged(
                    revision
                        .segments()
                        .iter()
                        .map(|segment| span(segment.range()))
                        .collect(),
                ),
            ),
        );
        let transcribed = merged(
            subtract(&clip(&transcribed, searched_span), &cut)
                .into_iter()
                .chain(segments_in_cut)
                .collect(),
        );
        // A wordless stretch is never published past the time an open or
        // stopped revision is published until, so the cut does not hold one;
        // it is taken out of the cut anyway, so that the parts stay apart.
        let wordless = subtract(
            &subtract(&clip(&wordless, searched_span), &cut),
            &transcribed,
        );
        let untranscribed = subtract(&subtract(&[searched_span], &transcribed), &wordless);
        let no_speech = subtract(&clip(&no_speech, searched_span), &cut);
        let pending = if revision.state() == RevisionState::Open {
            subtract(&cut, &transcribed)
        } else {
            Vec::new()
        };
        let repetition = suspected_repetition(revision);
        let language = language_suspected(revision);
        Self {
            basis,
            searched: to_range(searched_span),
            transcribed: to_ranges(&transcribed),
            untranscribed: to_ranges(&untranscribed),
            no_speech: to_ranges(&no_speech),
            wordless: to_ranges(&wordless),
            pending: to_ranges(&pending),
            repetition_suspected: to_ranges(&clip(&repetition.spans, searched_span)),
            repeated_segments: repetition.segments,
            prompt_flagged: prompt_flagged(revision),
            language_suspected: to_ranges(&clip(&language.spans, searched_span)),
            language_segments: language.segments,
        }
    }

    /// The part of the untranscribed ranges that an open revision will still
    /// publish (ADR 0033): what of the searched range from the time it is
    /// published until no segment covers. Empty for a sealed or stopped
    /// revision. A pending part is untranscribed too: a word said there cannot
    /// be found yet.
    #[must_use]
    pub fn pending(&self) -> &[TimeRange] {
        &self.pending
    }

    /// Where the revision's words came from.
    #[must_use]
    pub const fn basis(&self) -> CoverageBasis {
        self.basis
    }

    /// The part of the source that was searched, `None` when the requested
    /// range lies wholly outside the source.
    #[must_use]
    pub const fn searched(&self) -> Option<TimeRange> {
        self.searched
    }

    /// Parts of the searched range a transcript covers.
    #[must_use]
    pub fn transcribed(&self) -> &[TimeRange] {
        &self.transcribed
    }

    /// Parts of the searched range no transcript covers; a word said there
    /// cannot be found.
    #[must_use]
    pub fn untranscribed(&self) -> &[TimeRange] {
        &self.untranscribed
    }

    /// Transcribed parts where local recognition found no audible signal or
    /// no audio at all.
    #[must_use]
    pub fn no_speech(&self) -> &[TimeRange] {
        &self.no_speech
    }

    /// Parts of the searched range where a run wrote no words over audio that
    /// is not silent (story Q19, [`TranscriptRevision::wordless`]). Neither
    /// transcribed nor untranscribed: a word said there cannot be found, but
    /// it may well be a pause. In start order, merged and clipped to the
    /// searched range; with [`Self::transcribed`] and [`Self::untranscribed`]
    /// it splits the searched range.
    #[must_use]
    pub fn wordless(&self) -> &[TimeRange] {
        &self.wordless
    }

    /// Whether every part of the searched range is transcribed, or wordless.
    ///
    /// A stretch of suspected repetition does not make coverage incomplete:
    /// it is transcribed, and its words are read and found
    /// ([`Self::repetition_suspected`]). Nor does a wordless stretch
    /// ([`Self::wordless`]): it may be a pause, and saying "incomplete" over
    /// every pause on a clean recording would teach a reader to ignore it.
    /// It is listed instead.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.untranscribed.is_empty()
    }

    /// Parts of the searched range where the recogniser wrote the same words
    /// again and again (#678): three or more consecutive local-recognition
    /// segments with the same words, or a segment that loops on its own
    /// words. On noisy audio that often means words that were never said, so
    /// a reader should listen before quoting them. In start order, merged and
    /// clipped to the searched range; empty for a supplied transcript. The
    /// time is still transcribed and the words are still found.
    #[must_use]
    pub fn repetition_suspected(&self) -> &[TimeRange] {
        &self.repetition_suspected
    }

    /// Whether `segment`, of the revision this coverage was computed for, is
    /// one the rule of [`Self::repetition_suspected`] flags. Exact: a segment
    /// that only overlaps a flagged stretch is not flagged.
    #[must_use]
    pub fn is_repetition_suspected(&self, segment: &TranscriptSegment) -> bool {
        self.repeated_segments.contains(segment.id())
    }

    /// The flags of ADR 0040 that `segment`, of the revision this coverage
    /// was computed for, carries: none unless the run that wrote it was
    /// prompted with the person's terms.
    #[must_use]
    pub fn prompt_flags(&self, segment: &TranscriptSegment) -> PromptFlags {
        self.prompt_flagged
            .get(segment.id())
            .copied()
            .unwrap_or(PromptFlags::NONE)
    }

    /// Parts of the searched range whose words may be in the wrong language
    /// (story Q23): the run heard them in another language than the
    /// recording's, or wrote them in one, so they may be a translation or
    /// invented. One range for each unbroken run of such segments, in start
    /// order, merged and clipped to the searched range; empty for a supplied
    /// transcript. The time is still transcribed and the words are still
    /// found.
    #[must_use]
    pub fn language_suspected(&self) -> &[TimeRange] {
        &self.language_suspected
    }

    /// The doubt of the run that wrote `segment`, of the revision this coverage
    /// was computed for, about its language, if it had one.
    #[must_use]
    pub fn language_doubt(&self, segment: &TranscriptSegment) -> Option<LanguageDoubt> {
        self.language_segments.get(segment.id()).copied()
    }

    /// Whether any segment of the revision carries a flag of ADR 0040.
    #[must_use]
    pub fn any_prompt_flags(&self) -> bool {
        !self.prompt_flagged.is_empty()
    }
}

/// The flagged segments of `revision`: each local-recognition segment is read
/// under the terms of the run that wrote it (a carried segment under its own
/// run's), and kept only when a flag applies.
fn prompt_flagged(revision: &TranscriptRevision) -> BTreeMap<TranscriptSegmentId, PromptFlags> {
    revision
        .segments()
        .iter()
        .filter_map(|segment| {
            let flags = prompt_flags_of(revision, segment);
            flags.any().then(|| (segment.id().clone(), flags))
        })
        .collect()
}

/// The flags of ADR 0040 that `segment` of `revision` carries: none unless it
/// was recognised locally by a run prompted with the person's terms, read
/// under that run's terms (a carried segment under its own run's). The rule a
/// [`SearchCoverage`] applies to every segment, for a reader that presents
/// single segments of a revision (search across kept bundles).
#[must_use]
pub fn prompt_flags_of(revision: &TranscriptRevision, segment: &TranscriptSegment) -> PromptFlags {
    if !matches!(segment.origin(), SegmentOrigin::Asr { .. }) {
        return PromptFlags::NONE;
    }
    match revision.segment_provenance(segment) {
        TranscriptProvenance::LocalAsr(run) => {
            run.prompt_terms().map_or(PromptFlags::NONE, |terms| {
                terms.flags_for(segment.text().text())
            })
        }
        TranscriptProvenance::Imported { .. } => PromptFlags::NONE,
    }
}

/// The segments whose language their run doubted, and the time they span.
#[derive(Default)]
struct SuspectedLanguage {
    segments: BTreeMap<TranscriptSegmentId, LanguageDoubt>,
    spans: Vec<Span>,
}

fn language_suspected(revision: &TranscriptRevision) -> SuspectedLanguage {
    let mut suspected = SuspectedLanguage::default();
    let mut stretch: Option<Span> = None;
    for segment in revision.segments() {
        match language_doubt_of(revision, segment) {
            Some(doubt) => {
                suspected.segments.insert(segment.id().clone(), doubt);
                let (start, end) = span(segment.range());
                stretch =
                    Some(stretch.map_or((start, end), |(from, to)| (from.min(start), to.max(end))));
            }
            None => suspected.spans.extend(stretch.take()),
        }
    }
    suspected.spans.extend(stretch);
    suspected.spans = merged(suspected.spans);
    suspected
}

/// The doubt of the run that wrote `segment` of `revision` about its language
/// (story Q23), read from the run's own chunk record (a carried segment's from
/// its own run's). `None` for a supplied cue, and for a run recorded before the
/// verdict existed: neither was checked.
#[must_use]
pub fn language_doubt_of(
    revision: &TranscriptRevision,
    segment: &TranscriptSegment,
) -> Option<LanguageDoubt> {
    let SegmentOrigin::Asr { chunk, .. } = segment.origin() else {
        return None;
    };
    let TranscriptProvenance::LocalAsr(run) = revision.segment_provenance(segment) else {
        return None;
    };
    usize::try_from(chunk)
        .ok()
        .and_then(|chunk| run.chunks().get(chunk))
        .and_then(|record| record.language())
        .and_then(ChunkLanguage::doubt)
}

fn intersection((start, end): Span, (other_start, other_end): Span) -> Option<Span> {
    let (start, end) = (start.max(other_start), end.min(other_end));
    (start < end).then_some((start, end))
}

fn clip(spans: &[Span], bounds: Span) -> Vec<Span> {
    spans
        .iter()
        .filter_map(|&candidate| intersection(candidate, bounds))
        .collect()
}

/// The windows of `run`'s chunks, split into those it transcribed, those it
/// found silent or without audio, and those whose recognised output was
/// unusable.
struct RunWindows {
    transcribed: Vec<Span>,
    quiet: Vec<Span>,
    unusable: Vec<Span>,
}

impl RunWindows {
    /// Every window the run examined, whatever came of it. An earlier
    /// revision's coverage is never counted inside these: the run replaced
    /// what that revision said there.
    fn examined(&self) -> Vec<Span> {
        merged(
            self.transcribed
                .iter()
                .chain(&self.quiet)
                .chain(&self.unusable)
                .copied()
                .collect(),
        )
    }

    /// The windows the run covers: what it transcribed or found quiet.
    fn covered(&self) -> Vec<Span> {
        merged(
            self.transcribed
                .iter()
                .chain(&self.quiet)
                .copied()
                .collect(),
        )
    }
}

fn run_windows(run: &AsrRun) -> RunWindows {
    let mut windows = RunWindows {
        transcribed: Vec::new(),
        quiet: Vec::new(),
        unusable: Vec::new(),
    };
    for record in run.chunks() {
        let window = span(record.chunk().window());
        match record.outcome() {
            AsrChunkOutcome::Transcribed { .. } => windows.transcribed.push(window),
            AsrChunkOutcome::Silent { .. } | AsrChunkOutcome::NoAudio => {
                windows.quiet.push(window);
            }
            // Examined (an earlier revision's coverage is not counted there)
            // and not covered: an unusable answer, a chunk a stopped run never
            // reached, and one an open revision has not published yet.
            AsrChunkOutcome::Unusable { .. }
            | AsrChunkOutcome::NotReached
            | AsrChunkOutcome::Pending => windows.unusable.push(window),
        }
    }
    windows.transcribed = merged(windows.transcribed);
    windows.quiet = merged(windows.quiet);
    windows.unusable = merged(windows.unusable);
    windows
}

/// The basis, transcribed spans, no-speech spans and wordless spans of a
/// whole revision, before clipping to a searched range.
fn revision_coverage(
    revision: &TranscriptRevision,
    source: Span,
) -> (CoverageBasis, Vec<Span>, Vec<Span>, Vec<Span>) {
    let run = match revision.provenance() {
        TranscriptProvenance::Imported { .. } => {
            return (
                CoverageBasis::SuppliedTranscript,
                vec![source],
                Vec::new(),
                Vec::new(),
            );
        }
        TranscriptProvenance::LocalAsr(run) => run,
    };
    let own = run_windows(run);
    let own_covered = own.covered();
    let segments: Vec<Span> = revision
        .segments()
        .iter()
        .map(|segment| span(segment.range()))
        .collect();
    // What the revision holds: the windows its run read, and every segment it
    // has, its own, carried, or kept where its run could not read (#353).
    let mut covered = own.covered();
    covered.extend(segments.iter().copied());
    // Where the run wrote words that no segment holds (#359) it read the audio
    // and has nothing to show for it, so the window it read does not cover that
    // stretch, unless a segment of the revision does, or a window the run found
    // silent (the words are then the recogniser's, over audio with no signal).
    let heard_or_written = merged(
        own.quiet
            .iter()
            .chain(&segments)
            .copied()
            .collect::<Vec<Span>>(),
    );
    let unplaced = subtract(
        &merged(revision.unplaced().iter().copied().map(span).collect()),
        &heard_or_written,
    );
    // Where a chunk wrote nothing over sound (story Q19) the same holds, and
    // what is unplaced there is reported as unplaced, which says more.
    let wordless = subtract(
        &subtract(
            &merged(revision.wordless().iter().copied().map(span).collect()),
            &heard_or_written,
        ),
        &unplaced,
    );
    // What an earlier revision covers is counted only outside the windows this
    // run examined, an unusable one included (the run replaced what the
    // earlier revision said there, so its windows no longer back anything
    // inside them), and outside the parts the superseded revision itself did
    // not cover: a window of a run that revision no longer holds, or an
    // imported file's whole source, says nothing about a part that revision
    // left untranscribed, and the revision may no longer carry the run that
    // left it.
    let not_counted = merged(
        own.examined()
            .into_iter()
            .chain(revision.carried_untranscribed().iter().copied().map(span))
            .collect(),
    );
    let mut heard = own.transcribed;
    let mut quiet = own.quiet;
    let mut supplied = false;
    for inherited in revision.inherited() {
        covered.extend(subtract(
            &claims(inherited.provenance(), source),
            &not_counted,
        ));
        match inherited.provenance() {
            TranscriptProvenance::Imported { .. } => supplied = true,
            TranscriptProvenance::LocalAsr(inherited_run) => {
                let earlier = run_windows(inherited_run);
                heard.extend(subtract(&earlier.transcribed, &not_counted));
                quiet.extend(subtract(&earlier.quiet, &not_counted));
            }
        }
    }
    let speech = merged(heard.into_iter().chain(segments).collect());
    let no_speech = subtract(&merged(quiet), &speech);
    let basis = if supplied {
        CoverageBasis::Mixed
    } else {
        CoverageBasis::LocalAsr
    };
    let not_transcribed = merged(
        unplaced
            .into_iter()
            .chain(wordless.iter().copied())
            .collect(),
    );
    let transcribed = subtract(&merged(covered), &not_transcribed);
    // A wordless stretch is only what this revision's covered parts would
    // otherwise count: a part no run read is untranscribed, not wordless.
    let wordless = subtract(&wordless, &subtract(&wordless, &own_covered));
    (basis, transcribed, no_speech, wordless)
}

/// What an inherited revision's provenance claims to cover of `source`: a
/// supplied file the whole of it, a run the windows it read.
fn claims(provenance: &TranscriptProvenance, source: Span) -> Vec<Span> {
    match provenance {
        TranscriptProvenance::Imported { .. } => vec![source],
        TranscriptProvenance::LocalAsr(run) => run_windows(run).covered(),
    }
}

/// What a revision that supersedes `base` over `replaced`, carrying text from
/// `inherited`, must record as untranscribed (#353): the parts outside
/// `replaced` that a search of `base` lists as untranscribed **and that the
/// inherited provenance would otherwise be counted over**, at most `limit` of
/// them.
///
/// Only those parts are recorded because only they change what a search says: the
/// record is a mask over what the inherited runs and files claim, so a part none
/// of them claims (one no run examined, in a chain that began with a range) needs
/// no mask and is not recorded, and a chain that never left a part unread, or
/// words that no segment holds (#359), records nothing and is written as it
/// always was. Where there would be more
/// than `limit` parts, the nearest on each side of `replaced` are joined, never
/// across it, which marks more untranscribed and never less.
pub(crate) fn carried_untranscribed_for(
    base: &TranscriptRevision,
    replaced: TimeRange,
    inherited: &[InheritedRevision],
    limit: usize,
) -> Vec<TimeRange> {
    let source = span(base.source_segment().range());
    let replaced = span(replaced);
    // The superseded revision's wordless stretches (story Q19) are kept as
    // untranscribed parts: this revision records no wordless stretch of a run
    // it does not hold, and marking them untranscribed says more, never less.
    let coverage = SearchCoverage::of(base, None);
    let untranscribed: Vec<Span> = merged(
        coverage
            .untranscribed()
            .iter()
            .chain(coverage.wordless())
            .copied()
            .map(span)
            .collect(),
    );
    let claimed = merged(
        inherited
            .iter()
            .flat_map(|entry| claims(entry.provenance(), source))
            .collect(),
    );
    let outside = subtract(&untranscribed, &[replaced]);
    let masked = subtract(&outside, &subtract(&outside, &claimed));
    to_ranges(&join_nearest(masked, limit, Some(replaced)))
}
