//! A chunk's wordless tail (story Q19, the coverage rule; #359).
//!
//! whisper.cpp can stop writing words partway through a chunk and never say
//! so: a single timestamp ending, its no-speech gate on a later pass, or a
//! tail pass that opens a segment and never closes it. Nothing is rejected
//! then, so nothing is listed as unplaced, and before this rule the chunk's
//! window covered the stretch as transcribed. A word said there could not be
//! found, and a search over it called the range complete.
//!
//! The rule: the stretch from a chunk's last written words (its last accepted
//! segment, or its last unplaced stretch, whichever ends later) to the end of
//! the part of the recording that only this chunk hears is the chunk's
//! **wordless tail** when its audio there is not silent
//! ([`crate::is_silent_pcm`]) and it is longer than
//! [`WORDLESS_TAIL_MIN_MICROS`]. Such a stretch is never counted as
//! transcribed. It may be a pause: the -50 dBFS silence test passes room
//! noise, a radio hiss or breathing, so in practice the length is the trigger.
//! That is why a wordless tail on its own does not make an answer `partial`,
//! while words known to be lost (unplaced) do.
//!
//! **Two steps, because a chunk's answer is shared.** Where the part only a
//! chunk hears ends depends on the run: at the next window's start, or, for
//! the run's last chunk, at the end of its audio. The same window can be a
//! run's last chunk and another run's middle one, and a stored answer is
//! reused across both (ADR 0033, D5). So what a chunk's audio says is judged
//! once and kept with its checkpoint, independent of the run
//! ([`audible_tail`]): the audible parts of the stretch after its last words,
//! split where a next window would start. Each run then picks the parts that
//! only this chunk hears in it ([`crate::ValidatedChunk::with_wordless_tail`]).

use crate::{
    MediaTime, PlannedChunk, SPEECH_SAMPLE_RATE, TimeRange, ValidatedChunk, is_silent_pcm,
};

/// The shortest wordless tail that is reported: a stretch after a chunk's
/// last written words, in the part only that chunk hears, that is not silent
/// and is longer than this is never counted as transcribed.
///
/// Why one second: on the real-media campaign's reports (story Q19, the
/// planner's ruling of 2026-12-16) no length separates a lost stretch from a
/// pause, because long pauses dominate the pause time listed whatever the
/// threshold; one second catches twice as much of the lost time as two
/// seconds for about one more range an hour. Below it the merge's own
/// tolerance ([`crate::SEAM_COVERAGE_TOLERANCE_MICROS`], half a second)
/// takes over. ADR 0017's note of 2026-12-16 has the figures, and L-301 in
/// `docs/planning/known-limits.md` what it over-reports and still misses.
pub const WORDLESS_TAIL_MIN_MICROS: u64 = 1_000_000;

const MICROS_PER_SECOND: u64 = 1_000_000;

/// The audible parts of the stretch after `validated`'s last written words,
/// to the end of its decoded audio, split where a next window would start:
/// the overlap `overlap_us` before the chunk's window ends. At most two
/// ranges, in order: the part before that point and the part after it, each
/// only when its samples are not silent. No length rule applies here; it is
/// [`crate::ValidatedChunk::with_wordless_tail`]'s, once the run's own next
/// chunk is known.
///
/// The stretch starts where the chunk's last words end: its last accepted
/// segment, or its last unplaced stretch (words it wrote that no segment
/// holds, already reported), whichever ends later, or its audio's start when
/// it wrote neither. `samples` is the chunk's decoded 16 kHz mono PCM, whose
/// first sample is at `pcm_start`.
#[must_use]
pub fn audible_tail(
    validated: &ValidatedChunk,
    overlap_us: u64,
    pcm_start: MediaTime,
    samples: &[i16],
) -> Vec<TimeRange> {
    let audio = validated.audio();
    let words_end = validated
        .segments()
        .iter()
        .map(|segment| segment.range().end())
        .chain(validated.unplaced().iter().map(|stretch| stretch.end()))
        .max()
        .unwrap_or(audio.start())
        .max(audio.start());
    let window = validated.chunk().window();
    let split = MediaTime::from_micros(
        window
            .end()
            .as_micros()
            .saturating_sub(overlap_us)
            .max(window.start().as_micros()),
    )
    .clamp(words_end, audio.end().max(words_end));
    [(words_end, split), (split, audio.end())]
        .into_iter()
        .filter_map(|(start, end)| TimeRange::new(start, end).ok())
        .filter(|piece| is_audible(*piece, pcm_start, samples))
        .collect()
}

/// The wordless tail a run reports for a chunk whose audible tail is
/// `audible` ([`audible_tail`]), when `next` is the run's next planned chunk
/// (`None` for its last), or `None`: the audible part that only this chunk
/// hears, and only when longer than [`WORDLESS_TAIL_MIN_MICROS`].
///
/// With a next chunk, that is the part before the split, cut at the next
/// window's start: what comes after is heard by the next chunk too. For the
/// run's last chunk it runs from the first audible part to the end of the
/// last: the two parts meet at the split, so together they are one stretch.
pub(crate) fn heard_alone(audible: &[TimeRange], next: Option<&PlannedChunk>) -> Option<TimeRange> {
    let tail = match next {
        Some(next) => {
            let until = next.window().start();
            let first = audible.iter().find(|piece| piece.start() < until)?;
            TimeRange::new(first.start(), first.end().min(until)).ok()?
        }
        None => TimeRange::new(audible.first()?.start(), audible.last()?.end()).ok()?,
    };
    (tail.duration_micros() > WORDLESS_TAIL_MIN_MICROS).then_some(tail)
}

/// Whether the samples of `piece` are not silent.
fn is_audible(piece: TimeRange, pcm_start: MediaTime, samples: &[i16]) -> bool {
    let Some(from) = sample_index(pcm_start, piece.start(), Rounding::Down) else {
        return false;
    };
    let Some(to) = sample_index(pcm_start, piece.end(), Rounding::Up) else {
        return false;
    };
    samples
        .get(from..to.min(samples.len()))
        .is_some_and(|heard| !heard.is_empty() && !is_silent_pcm(heard))
}

#[derive(Clone, Copy)]
enum Rounding {
    Down,
    Up,
}

/// The index of the sample at `at`, for PCM whose first sample is at
/// `pcm_start`; `None` before it.
fn sample_index(pcm_start: MediaTime, at: MediaTime, rounding: Rounding) -> Option<usize> {
    let offset = at.as_micros().checked_sub(pcm_start.as_micros())?;
    let scaled = offset.checked_mul(u64::from(SPEECH_SAMPLE_RATE))?;
    let index = match rounding {
        Rounding::Down => scaled / MICROS_PER_SECOND,
        Rounding::Up => scaled.div_ceil(MICROS_PER_SECOND),
    };
    usize::try_from(index).ok()
}
