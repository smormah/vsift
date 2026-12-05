//! Weighted admission to a session root and how long a caller waits for it
//! (P11, ADR 0021 section 5a; verification X-07).
//!
//! A root has an immutable capacity in weight units (4 for a desktop root,
//! 1 to 64 for a worker workspace). Every stage that occupies the machine
//! reserves the weight of what it runs, not one unit per process: a whisper.cpp
//! recognition takes its recognizer threads, a visual `FFmpeg` pass the two
//! threads it is given, and a source copy or one evidence extraction one
//! unit. The policy here is pure: the reservation itself is an OS-lock
//! adapter, and waiting is the caller's side effect.

use std::{
    num::{NonZeroU16, NonZeroUsize},
    time::Duration,
};

use crate::Jitter;

/// Weight of copying a source into a session or of one evidence extraction
/// (a frame, a crop, an audio clip, a probe): one unit.
pub const SINGLE_STAGE_WEIGHT: NonZeroU16 = NonZeroU16::MIN;

/// Weight of one visual-candidate window: its `FFmpeg` pass runs two
/// decoder threads (`-threads 2`), so it reserves two units.
pub const VISUAL_WINDOW_WEIGHT: NonZeroU16 = match NonZeroU16::new(2) {
    Some(weight) => weight,
    None => NonZeroU16::MIN,
};

/// Most recognizer threads a whisper.cpp run asks for. More gives little on
/// the pinned base model and would starve the rest of the machine.
pub const MAX_RECOGNIZER_THREADS: NonZeroU16 = match NonZeroU16::new(8) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

/// Recognizer threads assumed when the machine's parallelism is unknown.
const UNKNOWN_PARALLELISM_THREADS: NonZeroU16 = match NonZeroU16::new(4) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

/// Inference threads of an OCR reading on a machine of fewer than
/// [`SCREEN_TEXT_THREADS_WIDE`] threads, or of unknown parallelism: two, so a
/// reading and a frame extraction fit a desktop root together.
pub const SCREEN_TEXT_THREADS_NARROW: NonZeroU16 = match NonZeroU16::new(2) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

/// Inference threads of an OCR reading on a machine of at least this many
/// threads, where the root leaves room: four. `vsift ocr` measured 21 to 24%
/// faster at four threads than at two on a six-core machine, and no slower on
/// four threads over two physical cores (ADR 0030, the 0.4.1 note). More than
/// four is not measured, so it is never the default.
pub const SCREEN_TEXT_THREADS_WIDE: NonZeroU16 = match NonZeroU16::new(4) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

/// The default inference threads, and so the admission weight of every
/// read, of an `ocr` or `clocks` call on a root of `capacity` (0.4.1, Q8):
/// [`SCREEN_TEXT_THREADS_WIDE`] when the machine has at least that many
/// threads, else [`SCREEN_TEXT_THREADS_NARROW`]. On a root of three units or
/// more it leaves one unit free ([`leaving_one_free`]), so an evidence call
/// (`frame get`, a crop, a clip) running beside the reading is admitted, as it
/// was beside the two-thread default before; a smaller root gets at most its
/// whole capacity, so the default always fits the root it runs in. A caller
/// who wants every unit for the reading asks for it with `--threads`.
///
/// Unlike a recognizer's threads the count is not part of what is read:
/// the OCR engine build is the runner's and models' digests, and readings
/// were byte-identical at one, two and four threads on every system measured.
#[must_use]
pub fn screen_text_threads(parallelism: Option<NonZeroUsize>, capacity: NonZeroU16) -> NonZeroU16 {
    let wide = parallelism
        .is_some_and(|threads| threads.get() >= usize::from(SCREEN_TEXT_THREADS_WIDE.get()));
    let threads = if wide {
        SCREEN_TEXT_THREADS_WIDE
    } else {
        SCREEN_TEXT_THREADS_NARROW
    };
    let room = if capacity.get() >= 3 {
        leaving_one_free(capacity)
    } else {
        capacity
    };
    threads.min(room)
}

/// The recognizer threads, and so the admission weight, of one whisper.cpp
/// run on a root of `capacity`: the machine's parallelism (four when it is
/// unknown), at most [`MAX_RECOGNIZER_THREADS`] and at most the root's
/// capacity, so a recognition always fits the root it runs in.
///
/// The count is recorded in the run's provenance, so it takes part in the
/// revision's identity: the same audio recognised on a root of smaller
/// capacity is a different run (known limit L-023).
#[must_use]
pub fn recognizer_threads(parallelism: Option<NonZeroUsize>, capacity: NonZeroU16) -> NonZeroU16 {
    let machine = parallelism
        .and_then(|threads| u16::try_from(threads.get()).ok())
        .and_then(NonZeroU16::new)
        .unwrap_or(match parallelism {
            // More than 65,535 threads: the cap below applies anyway.
            Some(_) => MAX_RECOGNIZER_THREADS,
            None => UNKNOWN_PARALLELISM_THREADS,
        });
    machine.min(MAX_RECOGNIZER_THREADS).min(capacity)
}

/// The share of a root's admission `capacity` a background recognition takes
/// (ADR 0033, D4): one unit less than the whole, when that leaves it at least
/// one, so evidence calls (`frame get`, crops, audio clips) are admitted while
/// it runs. A root of one unit has nothing to spare and gives it all.
///
/// The share caps the recognizer's threads ([`recognizer_threads`]), which
/// are part of the run's provenance: a background revision is not the same
/// revision as a foreground one on the same root.
#[must_use]
pub const fn leaving_one_free(capacity: NonZeroU16) -> NonZeroU16 {
    match NonZeroU16::new(capacity.get() - 1) {
        Some(share) => share,
        None => capacity,
    }
}

/// The share of the root's admission capacity a recognition takes (ADR 0033,
/// D4).
///
/// The share caps whisper.cpp's threads, which are part of the recognition
/// key and so of the job's identity: a job is resumed with the share it was
/// recorded with, or the resume would be another job (RV-1 finding 2).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RecognitionShare {
    /// All of it, as before 0.3.0: interactive and quick runs.
    #[default]
    Whole,
    /// One unit less, when that leaves at least one, so that evidence calls
    /// are admitted while it runs: a watched (background) run. The recognizer
    /// runs with fewer threads, which its provenance records.
    LeavingOneFree,
}

impl RecognitionShare {
    /// Every share, in declaration order.
    pub const ALL: [Self; 2] = [Self::Whole, Self::LeavingOneFree];

    /// The stable identifier a job record keeps.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Whole => "whole",
            Self::LeavingOneFree => "leaving_one_free",
        }
    }

    /// The share named by `identifier`, if any.
    #[must_use]
    pub fn parse(identifier: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|share| share.identifier() == identifier)
    }

    /// The part of `capacity` the recognition takes.
    #[must_use]
    pub const fn of(self, capacity: NonZeroU16) -> NonZeroU16 {
        match self {
            Self::Whole => capacity,
            Self::LeavingOneFree => leaving_one_free(capacity),
        }
    }
}

/// The longest admission wait a caller may ask for: 60 s.
pub const MAX_ADMISSION_WAIT: Duration = Duration::from_secs(60);
/// First polling ceiling of a bounded wait.
const POLL_BASE: Duration = Duration::from_millis(50);
/// Largest polling ceiling of a bounded wait.
const POLL_CAP: Duration = Duration::from_secs(1);
/// Shortest pause between polls, so a small jitter sample never spins.
const POLL_FLOOR: Duration = Duration::from_millis(10);
/// The retry hint a caller receives when admission stays busy: the same two
/// seconds as every other `BUSY` hint.
pub const ADMISSION_RETRY_AFTER: Duration = Duration::from_secs(2);

/// How long a bounded admission wait may last: more than zero and at most
/// [`MAX_ADMISSION_WAIT`].
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct AdmissionBudget(Duration);

impl AdmissionBudget {
    /// The longest budget.
    pub const MAX: Self = Self(MAX_ADMISSION_WAIT);

    /// A budget of `wait`.
    ///
    /// # Errors
    ///
    /// [`AdmissionBudgetError`] for zero or more than 60 s.
    pub fn new(wait: Duration) -> Result<Self, AdmissionBudgetError> {
        if wait.is_zero() || wait > MAX_ADMISSION_WAIT {
            return Err(AdmissionBudgetError);
        }
        Ok(Self(wait))
    }

    /// The budget.
    #[must_use]
    pub const fn duration(self) -> Duration {
        self.0
    }
}

/// An admission budget of zero or more than 60 s.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct AdmissionBudgetError;

impl std::fmt::Display for AdmissionBudgetError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("the admission wait must be more than zero and at most 60 s")
    }
}

impl std::error::Error for AdmissionBudgetError {}

/// What a caller does when the root's capacity is taken.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum AdmissionWait {
    /// Do not wait: contention is reported at once, and the operation's own
    /// bounded retries (at most two, P10) apply. Interactive commands keep
    /// this, so an agent is never left waiting silently.
    #[default]
    Immediate,
    /// Poll with a full-jitter backoff until capacity frees or the budget
    /// is spent, then report `BUSY` with a retry hint (job commands, P11).
    Bounded(AdmissionBudget),
    /// Queued work (ADR 0033 section 6): poll every [`QUEUED_ADMISSION_POLL`]
    /// for as long as it takes, since nobody waits for it, and yield the
    /// capacity at every chunk boundary to anyone who waits for it.
    Queued,
}

/// How often queued work asks for capacity again while it waits.
pub const QUEUED_ADMISSION_POLL: Duration = Duration::from_millis(500);

/// How long an ordinary caller waits for queued work to give back the
/// capacity it holds (ADR 0033 section 6): queued work yields at its next
/// chunk boundary, and a chunk takes well under this on any machine `VSift`
/// supports. Past it, the caller is answered `BUSY` as before.
pub const QUEUED_YIELD_WAIT: Duration = Duration::from_secs(120);

/// How often an ordinary caller that waits for queued work to give back the
/// capacity looks at it again.
pub const QUEUED_YIELD_POLL: Duration = Duration::from_millis(50);

/// What follows one busy admission attempt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AdmissionDecision {
    /// Sleep this long, then try again.
    PollAfter(Duration),
    /// Stop: report `BUSY` and suggest retrying after this long.
    Busy {
        /// The retry hint.
        retry_after: Duration,
    },
}

impl AdmissionWait {
    /// Decides what follows the busy attempt number `polls` (0 for the
    /// first) after `waited` has already been spent waiting.
    ///
    /// A bounded wait sleeps a full-jitter delay, uniform below
    /// `min(1 s, 50 ms * 2^polls)` and at least 10 ms, and never past its
    /// budget: the last poll lands on the budget's edge, and once the
    /// budget is spent the answer is `Busy`. The total wait is therefore at
    /// most the budget whatever the jitter.
    #[must_use]
    pub fn decide(self, polls: u32, waited: Duration, jitter: Jitter) -> AdmissionDecision {
        let busy = AdmissionDecision::Busy {
            retry_after: ADMISSION_RETRY_AFTER,
        };
        let budget = match self {
            Self::Bounded(budget) => budget,
            Self::Queued => return AdmissionDecision::PollAfter(QUEUED_ADMISSION_POLL),
            Self::Immediate => return busy,
        };
        let Some(remaining) = budget
            .duration()
            .checked_sub(waited)
            .filter(|remaining| !remaining.is_zero())
        else {
            return busy;
        };
        let factor = 1_u32.checked_shl(polls).unwrap_or(u32::MAX);
        let ceiling = POLL_BASE
            .checked_mul(factor)
            .map_or(POLL_CAP, |ceiling| ceiling.min(POLL_CAP));
        let delay = jitter.scale(ceiling).max(POLL_FLOOR).min(remaining);
        AdmissionDecision::PollAfter(delay)
    }
}

#[cfg(test)]
mod tests {
    use std::{
        num::{NonZeroU16, NonZeroUsize},
        time::Duration,
    };

    use super::{
        ADMISSION_RETRY_AFTER, AdmissionBudget, AdmissionBudgetError, AdmissionDecision,
        AdmissionWait, MAX_ADMISSION_WAIT, MAX_RECOGNIZER_THREADS, leaving_one_free,
        recognizer_threads, screen_text_threads,
    };
    use crate::Jitter;

    /// D4 (ADR 0033): a background recognition leaves one unit free, except
    /// on a root of one unit, which has nothing to spare.
    #[test]
    fn a_background_share_leaves_one_unit_free() -> Result<(), &'static str> {
        let units = |count| NonZeroU16::new(count).ok_or("zero");
        assert_eq!(leaving_one_free(units(1)?), units(1)?);
        assert_eq!(leaving_one_free(units(2)?), units(1)?);
        assert_eq!(leaving_one_free(units(4)?), units(3)?);
        // The threads follow the share: four on a machine of eight threads and
        // a root of four units, three in the background.
        let eight = NonZeroUsize::new(8).ok_or("zero")?;
        assert_eq!(recognizer_threads(Some(eight), units(4)?), units(4)?);
        assert_eq!(
            recognizer_threads(Some(eight), leaving_one_free(units(4)?)),
            units(3)?
        );
        Ok(())
    }
    #[test]
    fn recognizer_threads_are_capped_by_capacity() -> Result<(), Box<dyn std::error::Error>> {
        let capacity = |value| NonZeroU16::new(value).ok_or("zero");
        let cores = |value| NonZeroUsize::new(value).ok_or("zero");
        for (parallelism, root, expected) in [
            (Some(cores(32)?), capacity(64)?, 8),
            (Some(cores(32)?), capacity(4)?, 4),
            (Some(cores(2)?), capacity(4)?, 2),
            (Some(cores(6)?), capacity(64)?, 6),
            (Some(cores(16)?), capacity(1)?, 1),
            (None, capacity(64)?, 4),
            (None, capacity(3)?, 3),
            (Some(cores(1_000_000)?), capacity(64)?, 8),
        ] {
            assert_eq!(
                recognizer_threads(parallelism, root).get(),
                expected,
                "{parallelism:?} {root}"
            );
            assert!(recognizer_threads(parallelism, root) <= root);
            assert!(recognizer_threads(parallelism, root) <= MAX_RECOGNIZER_THREADS);
        }
        Ok(())
    }

    /// Q8 (0.4.1): four threads where the machine has four or more, else
    /// two; one unit left free on a root of three units or more, and never
    /// more than the root's capacity.
    #[test]
    fn screen_text_threads_follow_the_machine_and_leave_a_unit_free() -> Result<(), &'static str> {
        let capacity = |value| NonZeroU16::new(value).ok_or("zero");
        let cores = |value| NonZeroUsize::new(value).ok_or("zero");
        for (parallelism, root, expected) in [
            // A desktop root: one unit stays free for evidence calls.
            (Some(cores(6)?), capacity(4)?, 3),
            (Some(cores(4)?), capacity(4)?, 3),
            (Some(cores(3)?), capacity(4)?, 2),
            (Some(cores(1)?), capacity(4)?, 2),
            (None, capacity(4)?, 2),
            // A wide worker root: four, the most measured.
            (Some(cores(32)?), capacity(64)?, 4),
            (Some(cores(8)?), capacity(5)?, 4),
            (Some(cores(2)?), capacity(64)?, 2),
            // Small roots: never more than the capacity.
            (Some(cores(8)?), capacity(3)?, 2),
            (Some(cores(8)?), capacity(2)?, 2),
            (Some(cores(8)?), capacity(1)?, 1),
            (None, capacity(1)?, 1),
        ] {
            let threads = screen_text_threads(parallelism, root);
            assert_eq!(threads.get(), expected, "{parallelism:?} {root}");
            assert!(threads <= root);
            if root.get() >= 3 {
                assert!(threads < root, "no unit left free on {root}");
            }
        }
        Ok(())
    }

    #[test]
    fn a_budget_is_more_than_zero_and_at_most_a_minute() {
        assert_eq!(
            AdmissionBudget::new(Duration::ZERO),
            Err(AdmissionBudgetError)
        );
        assert_eq!(
            AdmissionBudget::new(MAX_ADMISSION_WAIT + Duration::from_millis(1)),
            Err(AdmissionBudgetError)
        );
        assert_eq!(
            AdmissionBudget::new(MAX_ADMISSION_WAIT),
            Ok(AdmissionBudget::MAX)
        );
    }

    #[test]
    fn an_immediate_wait_is_busy_at_once() {
        assert_eq!(
            AdmissionWait::Immediate.decide(0, Duration::ZERO, Jitter::FULL),
            AdmissionDecision::Busy {
                retry_after: ADMISSION_RETRY_AFTER
            }
        );
    }

    /// Whatever the jitter, a bounded wait sums to at most its budget, its
    /// last poll lands on the budget's edge, and it then answers busy.
    #[test]
    fn admission_wait_is_bounded_then_busy() -> Result<(), Box<dyn std::error::Error>> {
        for budget_ms in [1, 15, 250, 3_000, 60_000] {
            let budget = AdmissionBudget::new(Duration::from_millis(budget_ms))?;
            for jitter in [
                Jitter::NONE,
                Jitter::from_bits(1 << 31),
                Jitter::FULL,
                Jitter::from_bits(0x1234_5678),
            ] {
                let wait = AdmissionWait::Bounded(budget);
                let mut waited = Duration::ZERO;
                let mut polls = 0_u32;
                loop {
                    match wait.decide(polls, waited, jitter) {
                        AdmissionDecision::PollAfter(delay) => {
                            assert!(!delay.is_zero());
                            assert!(delay <= Duration::from_secs(1));
                            waited += delay;
                            polls += 1;
                            assert!(polls < 10_000, "the wait never ended");
                        }
                        AdmissionDecision::Busy { retry_after } => {
                            assert_eq!(retry_after, ADMISSION_RETRY_AFTER);
                            break;
                        }
                    }
                }
                assert_eq!(waited, budget.duration(), "{budget_ms} ms {jitter:?}");
            }
        }
        Ok(())
    }

    #[test]
    fn the_polling_ceiling_doubles_to_a_second() -> Result<(), Box<dyn std::error::Error>> {
        let wait = AdmissionWait::Bounded(AdmissionBudget::MAX);
        let delays: Vec<Duration> = (0..8)
            .map(
                |polls| match wait.decide(polls, Duration::ZERO, Jitter::FULL) {
                    AdmissionDecision::PollAfter(delay) => Ok(delay),
                    AdmissionDecision::Busy { .. } => Err("busy before the budget"),
                },
            )
            .collect::<Result<_, _>>()?;
        assert_eq!(
            delays,
            [49, 99, 199, 399, 799, 999, 999, 999]
                .map(Duration::from_millis)
                .to_vec()
        );
        assert_eq!(
            wait.decide(0, Duration::ZERO, Jitter::NONE),
            AdmissionDecision::PollAfter(Duration::from_millis(10))
        );
        Ok(())
    }
}
