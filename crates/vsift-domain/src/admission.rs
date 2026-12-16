//! Weighted admission to a session root and how long a caller waits for it
//! (P11, ADR 0021 section 5a; verification X-07).
//!
//! A root has an immutable capacity in weight units (4 for a desktop root,
//! 1 to 64 for a worker workspace). Every stage that occupies the machine
//! reserves the weight of what it runs, not one unit per process: a whisper.cpp
//! recognition takes its recognizer threads, capped at its share of the root
//! ([`recognizer_allotment`]), a visual `FFmpeg` pass the two threads it is
//! given, and a source copy or one evidence extraction one unit. The policy
//! here is pure: the reservation itself is an OS-lock adapter, and waiting is
//! the caller's side effect.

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
/// the pinned models and would starve the rest of the machine.
pub const MAX_RECOGNIZER_THREADS: NonZeroU16 = match NonZeroU16::new(8) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

/// Recognizer threads assumed when the machine's parallelism is unknown.
const UNKNOWN_PARALLELISM_THREADS: NonZeroU16 = match NonZeroU16::new(4) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

/// Inference threads of an OCR reading that names none: two, so a reading
/// and a frame extraction fit a desktop root together.
///
/// Q8 (0.4.0) measured more and kept two. Three and four threads were slower
/// than two on hosted four-thread runners of two physical cores, and four was
/// 21 to 24% faster only on a six-core machine. A machine's physical cores are
/// not known without platform code, so the default does not follow the machine
/// (ADR 0030, the note of 2026-12-05; known limit L-271).
pub const SCREEN_TEXT_THREADS: NonZeroU16 = match NonZeroU16::new(2) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

/// The default inference threads, and so the admission weight of every
/// read, of an `ocr` or `clocks` call on a root of `capacity`:
/// [`SCREEN_TEXT_THREADS`], or the root's whole capacity when it is smaller,
/// so the default always fits the root it runs in. Before 0.4.0 a root of one
/// unit refused every `ocr` call that named no threads.
///
/// Unlike a recognizer's threads the count is not part of what is read:
/// the OCR engine build is the runner's and models' digests, and readings
/// were byte-identical at one, two, three and four threads on every system
/// measured.
#[must_use]
pub fn screen_text_threads(capacity: NonZeroU16) -> NonZeroU16 {
    SCREEN_TEXT_THREADS.min(capacity)
}

/// The threads the machine offers one recognizer: its parallelism (four when
/// it is unknown), at most [`MAX_RECOGNIZER_THREADS`].
///
/// This is the one place that decides what a machine's "cores" are for
/// speech recognition. `parallelism` is what the standard library reports,
/// which counts logical processors, and that is the right count: on a hosted
/// runner of two cores with two threads each, `small` transcribed 14 to 17%
/// faster with four threads than with two, and three gained 1 to 3% (Q21,
/// 2026-12-16).
#[must_use]
pub fn machine_threads(parallelism: Option<NonZeroUsize>) -> NonZeroU16 {
    let machine = parallelism
        .and_then(|threads| u16::try_from(threads.get()).ok())
        .and_then(NonZeroU16::new)
        .unwrap_or(match parallelism {
            // More than 65,535 threads: the cap below applies anyway.
            Some(_) => MAX_RECOGNIZER_THREADS,
            None => UNKNOWN_PARALLELISM_THREADS,
        });
    machine.min(MAX_RECOGNIZER_THREADS)
}

/// The threads, and so the admission weight, of one speaker-label run on a
/// root of `capacity`: [`machine_threads`], at most the root's capacity, so
/// the run always fits the root it runs in.
///
/// A whisper.cpp recognition no longer uses this rule: its threads follow the
/// machine ([`recognizer_allotment`]).
#[must_use]
pub fn recognizer_threads(parallelism: Option<NonZeroUsize>, capacity: NonZeroU16) -> NonZeroU16 {
    machine_threads(parallelism).min(capacity)
}

/// The fewest machine threads from which a background recognition leaves one
/// free (see [`recognizer_allotment`]).
pub const THREADS_TO_SPARE_ONE: NonZeroU16 = match NonZeroU16::new(4) {
    Some(threads) => threads,
    None => NonZeroU16::MIN,
};

/// Who set a root's admission capacity, which decides whether that capacity
/// also bounds a recognizer's threads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapacityOrigin {
    /// The fixed capacity every desktop root gets (four units). It counts
    /// what may run at once and says nothing about the machine, so a
    /// recognition's threads follow the machine, not the units.
    DesktopDefault,
    /// A worker workspace's `--admission-slots`: the operator's bound on how
    /// much of the machine the root may use, so a recognition never runs
    /// more threads than its share of the slots.
    OperatorSlots,
}

/// The threads one whisper.cpp recognition runs and the admission weight it
/// reserves of its root.
///
/// The two differ on a desktop root, whose four units say nothing about the
/// machine: on six cores a recognition runs six threads and reserves the
/// four units, so nothing else is admitted beside it, as before.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RecognizerAllotment {
    threads: NonZeroU16,
    weight: NonZeroU16,
}

impl RecognizerAllotment {
    /// The recognizer threads, recorded in the run's provenance and so part
    /// of the revision's identity (known limit L-023).
    #[must_use]
    pub const fn threads(self) -> NonZeroU16 {
        self.threads
    }

    /// The admission weight the recognition reserves: its threads, capped
    /// at its share of the root, so it always fits the root it runs in.
    #[must_use]
    pub const fn weight(self) -> NonZeroU16 {
        self.weight
    }
}

/// The threads and admission weight of one whisper.cpp recognition taking
/// `share` of a root of `capacity` set by `origin` (Q21, 2026-12-16).
///
/// - A whole recognition runs [`machine_threads`].
/// - A background one (ADR 0033, D4), whose share leaves a unit free, runs
///   one thread fewer on a machine of [`THREADS_TO_SPARE_ONE`] or more: the
///   free unit admits evidence calls (`frame get`, crops, audio clips), and
///   the free core lets them answer promptly. On a six-core machine a frame
///   took 0.21 to 0.27 s beside five recognizer threads and up to 1.2 s
///   beside six; the sixth thread gave the recognition 4%. A smaller machine
///   keeps the count it had before (its threads, at most its share), because
///   there one thread is a third to a half of the recognition's pace, and no
///   machine runs fewer threads than it did (the planner's ruling of
///   2026-12-16).
/// - On a root whose operator set the slots, the threads are also at most
///   the share of those slots.
///
/// The weight is the threads, capped at the share. Threads change no word
/// or timestamp of a recognition (measured on 76 chunks at three to six
/// threads), only its pace, and the count is still part of the run's
/// identity, because token probabilities move slightly with it.
#[must_use]
pub fn recognizer_allotment(
    parallelism: Option<NonZeroUsize>,
    capacity: NonZeroU16,
    share: RecognitionShare,
    origin: CapacityOrigin,
) -> RecognizerAllotment {
    let units = share.of(capacity);
    let machine = machine_threads(parallelism);
    let threads = if units == capacity {
        machine
    } else if machine >= THREADS_TO_SPARE_ONE {
        NonZeroU16::new(machine.get() - 1).unwrap_or(NonZeroU16::MIN)
    } else {
        machine.min(units)
    };
    let threads = match origin {
        CapacityOrigin::DesktopDefault => threads,
        CapacityOrigin::OperatorSlots => threads.min(units),
    };
    RecognizerAllotment {
        threads,
        weight: threads.min(units),
    }
}

/// The share of a root's admission `capacity` a background recognition takes
/// (ADR 0033, D4): one unit less than the whole, when that leaves it at least
/// one, so evidence calls (`frame get`, crops, audio clips) are admitted while
/// it runs. A root of one unit has nothing to spare and gives it all.
///
/// The share caps the recognition's admission weight, and its threads leave
/// one core free ([`recognizer_allotment`]). The threads are part of the run's
/// provenance: a background revision is not the same revision as a
/// foreground one on the same root.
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
/// The share decides whisper.cpp's threads ([`recognizer_allotment`]), which
/// are part of the recognition key and so of the job's identity: a job is
/// resumed with the share it was recorded with, or the resume would be
/// another job (RV-1 finding 2).
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RecognitionShare {
    /// All of it, as before 0.3.0: interactive and quick runs.
    #[default]
    Whole,
    /// One unit less, when that leaves at least one, so that evidence calls
    /// are admitted while it runs: a watched (background) run. The recognizer
    /// runs one thread fewer, which its provenance records.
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
        AdmissionWait, CapacityOrigin, MAX_ADMISSION_WAIT, MAX_RECOGNIZER_THREADS,
        RecognitionShare, leaving_one_free, machine_threads, recognizer_allotment,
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
        // The weight follows the share: a recognition on a machine of eight
        // threads and a desktop root of four units reserves four, three in the
        // background.
        let eight = NonZeroUsize::new(8).ok_or("zero")?;
        let capacity = units(4)?;
        let desktop = |share| {
            recognizer_allotment(Some(eight), capacity, share, CapacityOrigin::DesktopDefault)
                .weight()
        };
        assert_eq!(desktop(RecognitionShare::Whole), units(4)?);
        assert_eq!(desktop(RecognitionShare::LeavingOneFree), units(3)?);
        Ok(())
    }

    /// Q21 (2026-12-16): a recognition's threads follow the machine, one fewer
    /// in the background, and only an operator's slots bound them; its weight
    /// is its threads capped at its share of the root.
    #[test]
    fn a_recognition_runs_the_machines_threads_and_reserves_at_most_its_share()
    -> Result<(), Box<dyn std::error::Error>> {
        use CapacityOrigin::{DesktopDefault, OperatorSlots};
        use RecognitionShare::{LeavingOneFree, Whole};
        let units = |value| NonZeroU16::new(value).ok_or("zero");
        let cores = |value| NonZeroUsize::new(value).ok_or("zero");
        // (machine, root capacity, share, origin, threads, weight)
        let cases = [
            // LOKI: six cores, a desktop root of four units.
            (Some(cores(6)?), 4, Whole, DesktopDefault, 6, 4),
            (Some(cores(6)?), 4, LeavingOneFree, DesktopDefault, 5, 3),
            // Four threads: as before.
            (Some(cores(4)?), 4, Whole, DesktopDefault, 4, 4),
            (Some(cores(4)?), 4, LeavingOneFree, DesktopDefault, 3, 3),
            // Below four threads a background run keeps the count of 0.4.x:
            // the machine's threads, at most its share.
            (Some(cores(3)?), 4, Whole, DesktopDefault, 3, 3),
            (Some(cores(3)?), 4, LeavingOneFree, DesktopDefault, 3, 3),
            (Some(cores(2)?), 4, Whole, DesktopDefault, 2, 2),
            (Some(cores(2)?), 4, LeavingOneFree, DesktopDefault, 2, 2),
            (Some(cores(1)?), 4, LeavingOneFree, DesktopDefault, 1, 1),
            (Some(cores(3)?), 2, LeavingOneFree, OperatorSlots, 1, 1),
            // Large machines: at most eight threads.
            (Some(cores(32)?), 4, Whole, DesktopDefault, 8, 4),
            (Some(cores(32)?), 4, LeavingOneFree, DesktopDefault, 7, 3),
            (Some(cores(1_000_000)?), 4, Whole, DesktopDefault, 8, 4),
            // Unknown parallelism: four.
            (None, 4, Whole, DesktopDefault, 4, 4),
            (None, 4, LeavingOneFree, DesktopDefault, 3, 3),
            // A root of one unit has nothing to spare: the whole machine.
            (Some(cores(6)?), 1, LeavingOneFree, OperatorSlots, 1, 1),
            (Some(cores(6)?), 1, LeavingOneFree, DesktopDefault, 6, 1),
            // An operator's slots bound the threads.
            (Some(cores(16)?), 2, Whole, OperatorSlots, 2, 2),
            (Some(cores(16)?), 4, LeavingOneFree, OperatorSlots, 3, 3),
            (Some(cores(16)?), 64, Whole, OperatorSlots, 8, 8),
            (Some(cores(16)?), 64, LeavingOneFree, OperatorSlots, 7, 7),
            (Some(cores(6)?), 64, Whole, OperatorSlots, 6, 6),
        ];
        for (machine, capacity, share, origin, threads, weight) in cases {
            let root = units(capacity)?;
            let allotment = recognizer_allotment(machine, root, share, origin);
            let case = format!("{machine:?} {capacity} {share:?} {origin:?}");
            assert_eq!(allotment.threads().get(), threads, "threads, {case}");
            assert_eq!(allotment.weight().get(), weight, "weight, {case}");
            assert!(allotment.weight() <= share.of(root), "{case}");
            assert!(allotment.weight() <= allotment.threads(), "{case}");
            assert!(allotment.threads() <= MAX_RECOGNIZER_THREADS, "{case}");
        }
        Ok(())
    }

    /// The machine's threads: its parallelism, four when unknown, at most
    /// eight.
    #[test]
    fn machine_threads_are_the_parallelism_up_to_eight() -> Result<(), &'static str> {
        let cores = |value| NonZeroUsize::new(value).ok_or("zero");
        assert_eq!(machine_threads(Some(cores(6)?)).get(), 6);
        assert_eq!(machine_threads(Some(cores(9)?)).get(), 8);
        assert_eq!(machine_threads(None).get(), 4);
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

    /// Q8 (0.4.0): two threads, and never more than the root's capacity.
    #[test]
    fn screen_text_threads_are_two_and_fit_the_root() -> Result<(), &'static str> {
        let capacity = |value| NonZeroU16::new(value).ok_or("zero");
        for (root, expected) in [
            (capacity(64)?, 2),
            (capacity(4)?, 2),
            (capacity(2)?, 2),
            (capacity(1)?, 1),
        ] {
            let threads = screen_text_threads(root);
            assert_eq!(threads.get(), expected, "{root}");
            assert!(threads <= root);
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
