//! Reading in rounds, over a fake stream and an engine that reads a known clock:
//! what `clocks` does between the index and the frames (ADR 0029 decision 12).

use std::{
    future::{Future, ready},
    path::PathBuf,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

use vsift_application::{
    EngineLine, EngineReading, EvidenceControl, EvidenceMediaError, EvidenceStop, ExtractedFrame,
    FrameExtractor, ScreenTextExtension, ScreenTextImage, ScreenTextReadError, ScreenTextReader,
    ScreenTextReuse, ScreenTextStop, VideoStreamFacts, merge_screen_text,
};
use vsift_domain::{
    FrameDimensions, FrameListing, LineOrigin, ListedFrame, ListingTail, MediaTime, ProviderLabel,
    ReadTarget, ScreenTextIndex, ScreenTextProvider, ScreenTextReading, SessionId, Sha256Hex,
    SourceId, TimeBase, TimeRange, analyse_clocks,
};

use super::{RoundsStart, read_rounds};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

const SECOND: u64 = 1_000_000;
/// Ten frames a second for five minutes.
const FRAMES: i64 = 3_000;
const PERIOD: u64 = 10 * SECOND;
/// The clock shows 14:00:25 at the start of the video, so it turns over at
/// 35 s, 95 s and so on.
const START_SECOND: u64 = 14 * 3_600 + 25;

fn frame_time(pts: i64) -> MediaTime {
    MediaTime::from_micros(u64::try_from(pts).unwrap_or(0) * SECOND / 10)
}

struct FakeVideo {
    facts: VideoStreamFacts,
}

impl FakeVideo {
    fn new() -> Built<Self> {
        Ok(Self {
            facts: VideoStreamFacts {
                stream_index: 0,
                time_base: TimeBase::new(1, 10)?,
                displayed: FrameDimensions::new(1920, 1080)?,
                duration: MediaTime::from_micros(300 * SECOND),
            },
        })
    }

    fn listing(&self, requested: TimeRange) -> Result<FrameListing, EvidenceMediaError> {
        let duration = self.facts.duration;
        let (end, tail) = if requested.end() >= duration {
            (duration, ListingTail::EndOfStream)
        } else {
            (requested.end(), ListingTail::MoreMayFollow)
        };
        let covered =
            TimeRange::new(requested.start(), end).map_err(|_| EvidenceMediaError::Invalid)?;
        let frames = (0..FRAMES)
            .map(|pts| ListedFrame {
                pts,
                time: frame_time(pts),
            })
            .filter(|frame| frame.time >= covered.start() && frame.time < covered.end())
            .collect();
        FrameListing::new(covered, frames, tail).map_err(|_| EvidenceMediaError::Invalid)
    }
}

impl FrameExtractor for FakeVideo {
    fn stream(&self) -> VideoStreamFacts {
        self.facts
    }

    fn max_frames_per_run(&self) -> usize {
        8
    }

    fn list_frames(
        &self,
        requested: TimeRange,
    ) -> impl Future<Output = Result<FrameListing, EvidenceMediaError>> + Send {
        ready(self.listing(requested))
    }

    fn frames(
        &self,
        pts: &[i64],
    ) -> impl Future<Output = Result<Vec<ExtractedFrame>, EvidenceMediaError>> + Send {
        ready(Ok(pts
            .iter()
            .map(|pts| ExtractedFrame {
                pts: *pts,
                time: frame_time(*pts),
                png: pts.to_string().into_bytes(),
            })
            .collect()))
    }

    fn crop(
        &self,
        _pts: i64,
        _rect: vsift_domain::CropRect,
    ) -> impl Future<Output = Result<ExtractedFrame, EvidenceMediaError>> + Send {
        ready(Err(EvidenceMediaError::Invalid))
    }
}

/// An engine that reads the clock off each frame, whose "image" is its number.
struct ClockReader {
    images: AtomicUsize,
}

impl ClockReader {
    fn provider() -> Result<ScreenTextProvider, ScreenTextReadError> {
        let digest = |fill: char| {
            Sha256Hex::parse(fill.to_string().repeat(64))
                .map_err(|_| ScreenTextReadError::ProviderFailed)
        };
        Ok(ScreenTextProvider {
            runner_sha256: digest('a')?,
            runner_version: ProviderLabel::parse("0.1.0")
                .map_err(|_| ScreenTextReadError::ProviderFailed)?,
            runtime_version: ProviderLabel::parse("1.31.0")
                .map_err(|_| ScreenTextReadError::ProviderFailed)?,
            detector_sha256: digest('d')?,
            recognizer_sha256: digest('e')?,
        })
    }

    fn reading(image: &ScreenTextImage<'_>) -> EngineReading {
        let pts: u64 = String::from_utf8_lossy(image.png).parse().unwrap_or(0);
        let shown = START_SECOND + pts / 10;
        EngineReading::Lines {
            lines: vec![EngineLine {
                x: 1800,
                y: 1040,
                width: 60,
                height: 14,
                text: format!("{:02}:{:02}", shown / 3_600, shown / 60 % 60),
                confidence_basis_points: 9_500,
                origin: LineOrigin::Recognised,
            }],
            truncated: false,
            same_as_previous: false,
            lines_similar: 0,
        }
    }
}

impl ScreenTextReader for ClockReader {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<ScreenTextProvider, ScreenTextReadError>> + Send {
        ready(Self::provider())
    }

    fn max_images_per_run(&self) -> usize {
        8
    }

    fn read(
        &self,
        _build: &ScreenTextProvider,
        images: &[ScreenTextImage<'_>],
        _reading: ScreenTextReading,
    ) -> impl Future<Output = Result<Vec<EngineReading>, ScreenTextReadError>> + Send {
        self.images.fetch_add(images.len(), Ordering::SeqCst);
        ready(Ok(images.iter().map(Self::reading).collect()))
    }
}

/// A reader that notes how each run is asked to read.
struct Asked(Mutex<Vec<ScreenTextReading>>);

impl ScreenTextReader for Asked {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<ScreenTextProvider, ScreenTextReadError>> + Send {
        ready(ClockReader::provider())
    }

    fn max_images_per_run(&self) -> usize {
        8
    }

    fn read(
        &self,
        _build: &ScreenTextProvider,
        images: &[ScreenTextImage<'_>],
        reading: ScreenTextReading,
    ) -> impl Future<Output = Result<Vec<EngineReading>, ScreenTextReadError>> + Send {
        ready(
            self.0
                .lock()
                .map(|mut asked| {
                    asked.push(reading);
                    images.iter().map(ClockReader::reading).collect()
                })
                .map_err(|_| ScreenTextReadError::ProviderFailed),
        )
    }
}

struct Running;

impl EvidenceControl for Running {
    fn stop(&self) -> Option<EvidenceStop> {
        None
    }
}

fn grid() -> Vec<ReadTarget> {
    (0..30)
        .map(|step| ReadTarget {
            time: MediaTime::from_micros(step * PERIOD),
            candidate: None,
        })
        .collect()
}

fn search_targets(index: &ScreenTextIndex) -> Vec<ReadTarget> {
    analyse_clocks(index, MediaTime::from_micros(300 * SECOND))
        .next_reads()
        .into_iter()
        .map(|time| ReadTarget {
            time,
            candidate: None,
        })
        .collect()
}

struct Call {
    session: SessionId,
    source: SourceId,
}

impl Call {
    fn new() -> Built<Self> {
        Ok(Self {
            session: SessionId::parse("ses_0123456789abcdef")?,
            source: SourceId::parse(format!("src_sha256_{}", "a".repeat(64)))?,
        })
    }

    fn start(&self, max_frames: u16) -> RoundsStart<'_> {
        RoundsStart {
            session_id: &self.session,
            source_id: &self.source,
            previous: None,
            reading: ScreenTextReading::Complete,
            max_frames,
            revisions_left: 64,
            period: PERIOD,
        }
    }
}

fn committed(extension: &ScreenTextExtension) -> Built<ScreenTextIndex> {
    merge_screen_text(None, extension, PERIOD)?.ok_or_else(|| "nothing to commit".into())
}

/// One call reads the grid, then narrows, each round seeing the one before.
#[tokio::test]
async fn rounds_narrow_a_rollover_and_end_in_one_commit() -> TestResult {
    let call = Call::new()?;
    let reader = ClockReader {
        images: AtomicUsize::new(0),
    };
    let mut plans = 0;
    let extension = read_rounds(
        call.start(200),
        &FakeVideo::new()?,
        &reader,
        &Running,
        &mut |held: Option<&ScreenTextIndex>| {
            plans += 1;
            held.map_or_else(grid, search_targets)
        },
    )
    .await?;
    assert_eq!(extension.stop, None);
    assert!(plans > 2, "a search takes more than one round: {plans}");
    let index = committed(&extension)?;
    assert_eq!(index.revision().get(), 1, "the rounds are one revision");
    let analysis = analyse_clocks(&index, MediaTime::from_micros(300 * SECOND));
    let [clock] = analysis.clocks.as_slice() else {
        return Err("no single clock".into());
    };
    let offset = clock.tightest_offset().ok_or("no offset")?;
    let truth = i64::try_from(START_SECOND * SECOND)?;
    assert!(offset.contains(truth), "{offset:?}");
    assert!(offset.width() <= 1_000_000, "{offset:?}");
    assert_eq!(analysis.next_reads(), Vec::new(), "the search has ended");
    Ok(())
}

#[tokio::test]
async fn the_budget_holds_across_rounds_and_a_later_call_continues() -> TestResult {
    let call = Call::new()?;
    let reader = ClockReader {
        images: AtomicUsize::new(0),
    };
    let extension = read_rounds(
        call.start(32),
        &FakeVideo::new()?,
        &reader,
        &Running,
        &mut |held: Option<&ScreenTextIndex>| held.map_or_else(grid, search_targets),
    )
    .await?;
    assert_eq!(reader.images.load(Ordering::SeqCst), 32);
    let first = committed(&extension)?;
    let mut start = call.start(40);
    start.previous = Some(&first);
    let later = read_rounds(
        start,
        &FakeVideo::new()?,
        &reader,
        &Running,
        &mut |held: Option<&ScreenTextIndex>| held.map_or_else(Vec::new, search_targets),
    )
    .await?;
    let second = merge_screen_text(Some(&first), &later, PERIOD)?.ok_or("nothing to commit")?;
    let analysis = analyse_clocks(&second, MediaTime::from_micros(300 * SECOND));
    assert_eq!(
        analysis.next_reads(),
        Vec::new(),
        "the later call finished it"
    );
    Ok(())
}

/// A target that lands on a frame an earlier round of the same call read joins
/// it, or the index would not know it was attempted.
#[tokio::test]
async fn a_later_round_can_join_a_frame_an_earlier_one_read() -> TestResult {
    let call = Call::new()?;
    let reader = ClockReader {
        images: AtomicUsize::new(0),
    };
    let on_a_frame = ReadTarget {
        time: MediaTime::from_micros(1_100_000),
        candidate: None,
    };
    let just_before = ReadTarget {
        time: MediaTime::from_micros(1_050_000),
        candidate: None,
    };
    let mut round = 0;
    let extension = read_rounds(
        call.start(40),
        &FakeVideo::new()?,
        &reader,
        &Running,
        &mut |_: Option<&ScreenTextIndex>| {
            round += 1;
            match round {
                1 => vec![on_a_frame.clone()],
                2 => vec![just_before.clone()],
                _ => Vec::new(),
            }
        },
    )
    .await?;
    let index = committed(&extension)?;
    assert_eq!(index.frames().len(), 1);
    assert!(index.attempted(&on_a_frame));
    assert!(index.attempted(&just_before));
    Ok(())
}

/// `ocr` plans once, and an empty plan still answers: its path is unchanged.
#[tokio::test]
async fn a_single_plan_reads_once_and_an_empty_one_still_answers() -> TestResult {
    let call = Call::new()?;
    let reader = ClockReader {
        images: AtomicUsize::new(0),
    };
    let mut once = Some(grid());
    let extension = read_rounds(
        call.start(40),
        &FakeVideo::new()?,
        &reader,
        &Running,
        &mut |_: Option<&ScreenTextIndex>| once.take().unwrap_or_default(),
    )
    .await?;
    assert_eq!(extension.frames.len(), 30);
    assert_eq!(extension.stop, None);

    let mut none = Some(Vec::new());
    let empty = read_rounds(
        call.start(40),
        &FakeVideo::new()?,
        &reader,
        &Running,
        &mut |_: Option<&ScreenTextIndex>| none.take().unwrap_or_default(),
    )
    .await?;
    assert_eq!(empty.frames.len(), 0);
    assert_eq!(empty.stop, None::<ScreenTextStop>);
    Ok(())
}

/// An engine that recognises `Menu` once a call and reuses it on every later
/// frame. The frame at `broken` also has a line outside its picture, so its
/// reading fails `VSift`'s own check.
struct MenuReader {
    first: Mutex<Option<i64>>,
    broken: Option<i64>,
}

impl MenuReader {
    const fn new(broken: Option<i64>) -> Self {
        Self {
            first: Mutex::new(None),
            broken,
        }
    }

    fn reading(&self, pts: i64) -> Result<EngineReading, ScreenTextReadError> {
        let mut first = self
            .first
            .lock()
            .map_err(|_| ScreenTextReadError::ProviderFailed)?;
        let recognised = *first.get_or_insert(pts);
        let line = |x: u32, origin: LineOrigin| EngineLine {
            x,
            y: 10,
            width: 60,
            height: 14,
            text: String::from("Menu"),
            confidence_basis_points: 9_500,
            origin,
        };
        let mut lines = vec![line(
            10,
            if recognised == pts {
                LineOrigin::Recognised
            } else {
                LineOrigin::Identical { pts: recognised }
            },
        )];
        if self.broken == Some(pts) {
            lines.push(line(5_000, LineOrigin::Recognised));
        }
        Ok(EngineReading::Lines {
            lines,
            truncated: false,
            same_as_previous: false,
            lines_similar: 0,
        })
    }
}

impl ScreenTextReader for MenuReader {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<ScreenTextProvider, ScreenTextReadError>> + Send {
        ready(ClockReader::provider())
    }

    fn max_images_per_run(&self) -> usize {
        8
    }

    fn read(
        &self,
        _build: &ScreenTextProvider,
        images: &[ScreenTextImage<'_>],
        _reading: ScreenTextReading,
    ) -> impl Future<Output = Result<Vec<EngineReading>, ScreenTextReadError>> + Send {
        ready(images.iter().map(|image| self.reading(image.pts)).collect())
    }
}

fn at_seconds(seconds: &[u64]) -> Vec<ReadTarget> {
    seconds
        .iter()
        .map(|second| ReadTarget {
            time: MediaTime::from_micros(second * SECOND),
            candidate: None,
        })
        .collect()
}

/// A frame left out in one round is not read as failed in a later one, and a
/// round that kept nothing ends the call: the next round would leave the same
/// frames out again.
#[tokio::test]
async fn frames_left_out_end_the_rounds_and_stay_pending() -> TestResult {
    let call = Call::new()?;
    let mut rounds = 0;
    let extension = read_rounds(
        call.start(40),
        &FakeVideo::new()?,
        &MenuReader::new(Some(0)),
        &Running,
        &mut |_: Option<&ScreenTextIndex>| {
            rounds += 1;
            match rounds {
                1 => at_seconds(&[0, 10]),
                _ => at_seconds(&[10, 20]),
            }
        },
    )
    .await?;
    assert_eq!(rounds, 2);
    assert_eq!(extension.stop, None);
    assert_eq!(extension.left_out, vec![100, 100, 200]);
    let index = committed(&extension)?;
    assert_eq!(index.frames().len(), 1, "only the frame that failed");
    assert!(!index.attempted(&ReadTarget {
        time: MediaTime::from_micros(10 * SECOND),
        candidate: None,
    }));
    Ok(())
}

const OWNED_PREFIX: &str = "vsift-ocr-race-test-";

/// A folder of its own in the system's temporary folder, removed on drop.
struct OwnedRoot(PathBuf);

impl OwnedRoot {
    fn new() -> Built<Self> {
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path =
            std::env::temp_dir().join(format!("{OWNED_PREFIX}{}-{stamp}", std::process::id()));
        std::fs::create_dir(&path)?;
        Ok(Self(path))
    }
}

impl Drop for OwnedRoot {
    fn drop(&mut self) {
        let owned = self.0.file_name().and_then(|name| name.to_str());
        if owned.is_some_and(|name| name.starts_with(OWNED_PREFIX)) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

/// Two calls read at once, and the other commits first, with the frame this
/// one's lines were recognised on as failed. This one's commit finds the newer
/// revision, leaves its dependent frames out, and counts none of them; the call
/// after it reads them.
#[tokio::test]
async fn a_commit_after_another_writers_leaves_out_what_lost_its_origin() -> TestResult {
    let root = OwnedRoot::new()?;
    let engine = crate::Engine::new(
        crate::EngineConfig {
            session_root: crate::SessionRootLocation::Explicit(root.0.join("sessions")),
            user_configuration: crate::UserConfigurationLocation::Explicit(root.0.join("config")),
            managed_root: crate::ManagedRootLocation::Explicit(root.0.join("managed")),
            host_isolation: crate::HostIsolation::ProcessOnly,
        },
        crate::EnginePorts::system(),
    );
    let stand_in = root.0.join("stand-in.mp4");
    std::fs::write(&stand_in, b"\0\0\0\x18ftypisomocr-race")?;
    let session = engine
        .ingest(crate::IngestRequest {
            source: stand_in,
            transcript: None,
            cancellation: crate::Cancellation::new(),
            durability: crate::DurabilityRequirement::Ephemeral,
        })
        .await?
        .session
        .session_id;
    let (store, now) = engine.existing_store()?;
    let store = store.ok_or("no store")?;
    let (none, before) = store.read_screen_text_index(&session, now)?;
    assert_eq!(none, None);
    let source = before.source_id().clone();
    let start = |previous| RoundsStart {
        session_id: &session,
        source_id: &source,
        previous,
        reading: ScreenTextReading::Complete,
        max_frames: 40,
        revisions_left: 64,
        period: PERIOD,
    };
    let video = FakeVideo::new()?;
    let plan = at_seconds(&[0, 10, 20]);
    let once = |plan: Vec<ReadTarget>| {
        let mut plan = Some(plan);
        move |_: Option<&ScreenTextIndex>| plan.take().unwrap_or_default()
    };
    let theirs = read_rounds(
        start(None),
        &video,
        &MenuReader::new(Some(0)),
        &Running,
        &mut once(at_seconds(&[0])),
    )
    .await?;
    let mut ours = read_rounds(
        start(None),
        &video,
        &MenuReader::new(None),
        &Running,
        &mut once(plan.clone()),
    )
    .await?;
    assert_eq!(ours.frames.len(), 3);
    engine.commit_screen_text(&store, &session, None, before.clone(), &theirs, PERIOD)?;
    let index = engine
        .commit_screen_text(&store, &session, None, before, &ours, PERIOD)?
        .ok_or("no index")?;
    assert_eq!(index.frames().len(), 1);
    ours.keep_committed(Some(&index));
    assert_eq!(ours.reuse(), ScreenTextReuse::default());

    let (newest, status) = store.read_screen_text_index(&session, now)?;
    assert_eq!(newest.as_ref(), Some(&index));
    let next = read_rounds(
        start(Some(&index)),
        &video,
        &MenuReader::new(None),
        &Running,
        &mut once(plan.clone()),
    )
    .await?;
    assert_eq!(next.left_out, Vec::<i64>::new());
    let index = engine
        .commit_screen_text(&store, &session, newest, status, &next, PERIOD)?
        .ok_or("no index")?;
    assert!(plan.iter().all(|target| index.attempted(target)));
    let origins: Vec<i64> = index
        .frames()
        .iter()
        .flat_map(|frame| {
            frame
                .lines()
                .iter()
                .map(|line| index.read_on(frame, line).pts)
        })
        .collect();
    assert_eq!(origins, vec![100, 100]);
    Ok(())
}

/// Every run of a call is asked for the call's own reading, and the result says
/// which it was.
#[tokio::test]
async fn every_round_reads_as_the_call_was_asked() -> TestResult {
    let call = Call::new()?;
    for reading in ScreenTextReading::ALL {
        let reader = Asked(Mutex::new(Vec::new()));
        let extension = read_rounds(
            RoundsStart {
                reading,
                ..call.start(200)
            },
            &FakeVideo::new()?,
            &reader,
            &Running,
            &mut |held: Option<&ScreenTextIndex>| {
                at_seconds(if held.is_none() { &[0, 10] } else { &[20] })
            },
        )
        .await?;
        assert_eq!(extension.reading, reading);
        assert_eq!(extension.frames.len(), 3);
        let asked = reader.0.lock().map_err(|_| "poisoned")?;
        assert_eq!(*asked, vec![reading; 2]);
    }
    Ok(())
}
