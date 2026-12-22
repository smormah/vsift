//! Reused readings (story Q22): every line keeps the frame it was recognised on,
//! and a frame whose line lost that frame is left out and stays pending.

use std::{
    collections::BTreeMap,
    future::{Future, ready},
    sync::Mutex,
};

use vsift_domain::{
    DEFAULT_READ_PERIOD_MICROS, LineOrigin, MediaTime, ReadTarget, ScreenTextCoverage,
    ScreenTextFailure, ScreenTextFrame, ScreenTextIndex, ScreenTextOutcome, ScreenTextProfile,
    ScreenTextProvider, ScreenTextReading,
};

use super::super::{
    EngineLine, EngineReading, ReadScreenTextRequest, ScreenTextExtension, ScreenTextImage,
    ScreenTextReadError, ScreenTextReader, ScreenTextReuse, ScreenTextStop, merge_screen_text,
    read_screen_text_within, verify_screen_text_identities,
};
use super::{Built, FakeVideo, Scripted, TestResult, held_index, ids, running, whole_plan};

/// An engine that reuses as the runner adapter does: every frame shows `Menu`
/// and a line of its own, a line seen on an earlier image keeps that image's
/// reading, and what it saw last is kept from batch to batch. One value is one
/// `ocr` call's reader, so a new call starts with nothing to reuse.
#[derive(Default)]
struct Reusing {
    seen: Mutex<BTreeMap<String, i64>>,
    /// The second line of a frame, when it is not its own `frame <pts>`.
    second: BTreeMap<i64, &'static str>,
    /// Frames with a line outside their picture, whose reading `VSift` refuses.
    broken: Vec<i64>,
    /// Frames without text that repeat the frame before them.
    blank: Vec<i64>,
    /// Frames whose second line looks like that of the frame named, though it
    /// is not the same: a quick reading takes that frame's text.
    looks_like: BTreeMap<i64, i64>,
    /// Drops the line it took by similarity, as the runner does with one that
    /// has no text or a low score, and only counts it.
    drops_similar: bool,
    /// Counts no similar line, though it writes one, as no engine may.
    miscounts: bool,
    /// Answers a complete reading as it answers a quick one, as no engine may.
    always_quick: bool,
    /// An origin to claim for one frame's `Menu`, whatever was seen.
    claimed: Option<(i64, i64)>,
    fail_batch: Option<(usize, ScreenTextReadError)>,
    batches: Mutex<usize>,
}

impl Reusing {
    fn line(&self, pts: i64, text: String, y: u32) -> Result<EngineLine, ScreenTextReadError> {
        let mut seen = self
            .seen
            .lock()
            .map_err(|_| ScreenTextReadError::ProviderFailed)?;
        let first = *seen.entry(text.clone()).or_insert(pts);
        let origin = match self.claimed {
            Some((frame, claimed)) if frame == pts && text == "Menu" => {
                LineOrigin::Identical { pts: claimed }
            }
            _ if first == pts => LineOrigin::Recognised,
            _ => LineOrigin::Identical { pts: first },
        };
        Ok(EngineLine {
            x: 10,
            y,
            width: 200,
            height: 20,
            text,
            confidence_basis_points: 9_900,
            origin,
        })
    }

    fn reading(
        &self,
        pts: i64,
        asked: ScreenTextReading,
    ) -> Result<EngineReading, ScreenTextReadError> {
        if self.blank.contains(&pts) {
            return Ok(EngineReading::Lines {
                lines: Vec::new(),
                truncated: false,
                same_as_previous: true,
                lines_similar: 0,
            });
        }
        let second = self
            .second
            .get(&pts)
            .map_or_else(|| format!("frame {pts}"), |text| (*text).to_owned());
        let quick = asked == ScreenTextReading::Quick || self.always_quick;
        let similar = quick && self.looks_like.contains_key(&pts);
        let second = match self.looks_like.get(&pts) {
            Some(shown) if quick => EngineLine {
                x: 10,
                y: 40,
                width: 200,
                height: 20,
                text: format!("frame {shown}"),
                confidence_basis_points: 9_900,
                origin: LineOrigin::Similar { pts: *shown },
            },
            _ => self.line(pts, second, 40)?,
        };
        let mut lines = vec![self.line(pts, String::from("Menu"), 10)?];
        if !(similar && self.drops_similar) {
            lines.push(second);
        }
        if self.broken.contains(&pts) {
            let mut outside = self.line(pts, format!("outside {pts}"), 80)?;
            outside.x = 600;
            lines.push(outside);
        }
        Ok(EngineReading::Lines {
            lines,
            truncated: false,
            same_as_previous: false,
            lines_similar: usize::from(similar && !self.miscounts),
        })
    }

    fn readings(
        &self,
        images: &[ScreenTextImage<'_>],
        asked: ScreenTextReading,
    ) -> Result<Vec<EngineReading>, ScreenTextReadError> {
        let mut batches = self
            .batches
            .lock()
            .map_err(|_| ScreenTextReadError::ProviderFailed)?;
        *batches += 1;
        if let Some((failing, error)) = self.fail_batch
            && failing == *batches
        {
            return Err(error);
        }
        images
            .iter()
            .map(|image| self.reading(image.pts, asked))
            .collect()
    }
}

impl ScreenTextReader for Reusing {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<ScreenTextProvider, ScreenTextReadError>> + Send {
        ready(Scripted::new('1').provider())
    }

    fn max_images_per_run(&self) -> usize {
        4
    }

    fn read(
        &self,
        _build: &ScreenTextProvider,
        images: &[ScreenTextImage<'_>],
        reading: ScreenTextReading,
    ) -> impl Future<Output = Result<Vec<EngineReading>, ScreenTextReadError>> + Send {
        ready(self.readings(images, reading))
    }
}

async fn call(
    plan: &[ReadTarget],
    previous: Option<&ScreenTextIndex>,
    engine: &Reusing,
    left_out: &[i64],
) -> Built<ScreenTextExtension> {
    call_reading(
        ScreenTextReading::Complete,
        plan,
        previous,
        engine,
        left_out,
    )
    .await
}

async fn quick(
    plan: &[ReadTarget],
    previous: Option<&ScreenTextIndex>,
    engine: &Reusing,
) -> Built<ScreenTextExtension> {
    call_reading(ScreenTextReading::Quick, plan, previous, engine, &[]).await
}

async fn call_reading(
    reading: ScreenTextReading,
    plan: &[ReadTarget],
    previous: Option<&ScreenTextIndex>,
    engine: &Reusing,
    left_out: &[i64],
) -> Built<ScreenTextExtension> {
    let (session, source) = ids()?;
    Ok(read_screen_text_within(
        ReadScreenTextRequest {
            session_id: &session,
            source_id: &source,
            profile: ScreenTextProfile::PpOcrV5LatinV1,
            previous,
            plan,
            reading,
            max_frames: 40,
            revisions_left: 64,
            left_out,
        },
        &FakeVideo::new()?,
        engine,
        &running(),
    )
    .await?)
}

fn merged(
    previous: Option<&ScreenTextIndex>,
    extension: &ScreenTextExtension,
) -> Built<ScreenTextIndex> {
    merge_screen_text(previous, extension, DEFAULT_READ_PERIOD_MICROS)?
        .ok_or_else(|| "nothing to commit".into())
}

fn targets(seconds: &[u64]) -> Vec<ReadTarget> {
    seconds
        .iter()
        .map(|second| ReadTarget {
            time: MediaTime::from_micros(second * super::SECOND),
            candidate: None,
        })
        .collect()
}

/// Every frame's timestamp and, for each of its lines, the frame it was read on.
fn read_on(index: &ScreenTextIndex) -> Vec<(i64, Vec<i64>)> {
    index
        .frames()
        .iter()
        .map(|frame| {
            let origins = frame
                .lines()
                .iter()
                .map(|line| index.read_on(frame, line).pts)
                .collect();
            (frame.frame.pts, origins)
        })
        .collect()
}

fn frame_pts(frames: &[ScreenTextFrame]) -> Vec<i64> {
    frames.iter().map(|frame| frame.frame.pts).collect()
}

/// `Menu` is on all six frames, read in two batches: it is recognised once and
/// every later line names that first frame, never the one it was carried from.
#[tokio::test]
async fn a_line_keeps_its_first_frame_over_batches() -> TestResult {
    let extension = call(&whole_plan(&[])?, None, &Reusing::default(), &[]).await?;
    assert_eq!(
        extension.reuse(),
        ScreenTextReuse {
            frames_reused: 0,
            lines_recognised: 7,
            lines_reused: 5,
            lines_reused_similar: 0,
        }
    );
    assert_eq!(
        read_on(&merged(None, &extension)?),
        vec![
            (0, vec![0, 0]),
            (100, vec![0, 100]),
            (200, vec![0, 200]),
            (300, vec![0, 300]),
            (400, vec![0, 400]),
            (500, vec![0, 500]),
        ]
    );
    Ok(())
}

/// One call reads in rounds, and a later round can read earlier frames: their
/// line was then recognised on a frame later in the video.
#[tokio::test]
async fn an_origin_can_be_later_in_the_video() -> TestResult {
    let engine = Reusing::default();
    let first = merged(None, &call(&targets(&[30]), None, &engine, &[]).await?)?;
    let second = call(&targets(&[10, 20]), Some(&first), &engine, &[]).await?;
    assert_eq!(
        read_on(&merged(Some(&first), &second)?),
        vec![
            (100, vec![300, 100]),
            (200, vec![300, 200]),
            (300, vec![300, 300])
        ]
    );
    Ok(())
}

/// An engine that reuses nothing (the runner before 0.2.0) counts no reuse.
#[tokio::test]
async fn an_engine_without_reuse_counts_none() -> TestResult {
    let extension = super::read(
        &whole_plan(&[])?,
        None,
        &FakeVideo::new()?,
        &Scripted::new('1'),
        40,
    )
    .await?;
    assert_eq!(
        extension.reuse(),
        ScreenTextReuse {
            frames_reused: 0,
            lines_recognised: 6,
            lines_reused: 0,
            lines_reused_similar: 0,
        }
    );
    Ok(())
}

/// A frame without text can repeat the one before it, which no line would show.
#[tokio::test]
async fn a_repeated_frame_without_text_is_counted() -> TestResult {
    let engine = Reusing {
        blank: vec![100, 200],
        ..Reusing::default()
    };
    let extension = call(&targets(&[0, 10, 20]), None, &engine, &[]).await?;
    assert_eq!(extension.frames.len(), 3);
    assert_eq!(
        extension.reuse(),
        ScreenTextReuse {
            frames_reused: 2,
            lines_recognised: 2,
            lines_reused: 0,
            lines_reused_similar: 0,
        }
    );
    Ok(())
}

/// The frame at 0 s fails `VSift`'s own check after its `Menu` was reused by every
/// later frame. Only that frame is recorded; the others stay pending with no
/// stop, are in no count, and the next call reads them and leaves none out.
#[tokio::test]
async fn frames_whose_origin_failed_stay_pending_and_the_next_call_reads_them() -> TestResult {
    let plan = whole_plan(&[])?;
    let engine = Reusing {
        broken: vec![0],
        ..Reusing::default()
    };
    let extension = call(&plan, None, &engine, &[]).await?;
    assert_eq!(extension.stop, None);
    assert_eq!(frame_pts(&extension.frames), vec![0]);
    assert_eq!(extension.left_out, vec![100, 200, 300, 400, 500]);
    assert_eq!(extension.reuse(), ScreenTextReuse::default());
    let index = merged(None, &extension)?;
    let coverage = ScreenTextCoverage::of(&plan, Some(&index));
    assert_eq!((coverage.failed, coverage.pending), (1, 5));

    let next = call(&plan, Some(&index), &Reusing::default(), &[]).await?;
    assert_eq!(frame_pts(&next.frames), vec![100, 200, 300, 400, 500]);
    assert_eq!(next.left_out, Vec::<i64>::new());
    let index = merged(Some(&index), &next)?;
    let coverage = ScreenTextCoverage::of(&plan, Some(&index));
    assert_eq!((coverage.read, coverage.pending), (5, 0));
    Ok(())
}

/// 10 s is left out for its `Menu`, recognised on the broken frame at 0 s. 20 s
/// has only lines recognised on 10 s, so it is left out too, and so is 30 s in a
/// later round of the call. None is recorded as failed, which would keep it
/// from ever being read again.
#[tokio::test]
async fn a_frame_that_depends_on_a_left_out_frame_is_left_out_too() -> TestResult {
    let engine = Reusing {
        broken: vec![0],
        second: BTreeMap::from([(100, "Total"), (200, "Total"), (300, "Total")]),
        // Its `Menu` names 10 s as well, so 10 s is the only frame it depends on.
        claimed: Some((200, 100)),
        ..Reusing::default()
    };
    let first = call(&targets(&[0, 10, 20]), None, &engine, &[]).await?;
    assert_eq!(frame_pts(&first.frames), vec![0]);
    assert_eq!(first.left_out, vec![100, 200]);

    let index = merged(None, &first)?;
    let engine = Reusing {
        seen: Mutex::new(BTreeMap::from([(String::from("Total"), 100)])),
        second: BTreeMap::from([(300, "Total")]),
        ..Reusing::default()
    };
    let later = call(&targets(&[30]), Some(&index), &engine, &first.left_out).await?;
    assert_eq!(later.frames, Vec::new());
    assert_eq!(later.left_out, vec![300]);
    Ok(())
}

/// Another call recorded 0 s as failed while this one was reading, and the first
/// record is kept. The frames that reused its `Menu` are then left out of the
/// commit and of every count, and the next call reads them.
#[tokio::test]
async fn another_writers_failed_origin_leaves_the_frames_pending() -> TestResult {
    let plan = whole_plan(&[])?;
    let other = Scripted::new('1');
    *other.odd.lock().map_err(|_| "poisoned")? = Some((String::from("0"), EngineReading::Rejected));
    let theirs = super::read(&targets(&[0]), None, &FakeVideo::new()?, &other, 40).await?;
    let theirs = merged(None, &theirs)?;

    let mut ours = call(&plan, None, &Reusing::default(), &[]).await?;
    assert_eq!(ours.frames.len(), 6);
    // Of ours only the unresolved target at 60 s is added: the frame at 0 s is
    // theirs, and the rest named it.
    let committed = merged(Some(&theirs), &ours)?;
    assert_eq!(committed.frames(), theirs.frames());
    ours.keep_committed(Some(&committed));
    assert_eq!(frame_pts(&ours.frames), vec![0]);
    assert_eq!(ours.reuse(), ScreenTextReuse::default());
    assert_eq!(
        ScreenTextCoverage::of(&plan, Some(&committed)),
        ScreenTextCoverage {
            planned: 7,
            failed: 1,
            unresolved: 1,
            pending: 5,
            ..ScreenTextCoverage::default()
        }
    );

    let next = call(&plan, Some(&committed), &Reusing::default(), &[]).await?;
    assert_eq!(frame_pts(&next.frames), vec![100, 200, 300, 400, 500]);
    let index = merged(Some(&committed), &next)?;
    assert_eq!(ScreenTextCoverage::of(&plan, Some(&index)).pending, 0);
    Ok(())
}

/// A frame dropped at the commit may itself be an origin: the frame that names
/// it goes as well, and one that names neither is kept.
#[tokio::test]
async fn a_chain_of_origins_is_dropped_as_a_whole_at_the_commit() -> TestResult {
    let other = Scripted::new('1');
    *other.odd.lock().map_err(|_| "poisoned")? = Some((String::from("0"), EngineReading::Rejected));
    let theirs = super::read(&targets(&[0]), None, &FakeVideo::new()?, &other, 40).await?;
    let theirs = merged(None, &theirs)?;
    let engine = Reusing {
        second: BTreeMap::from([(100, "Total"), (200, "Total")]),
        claimed: Some((200, 100)),
        ..Reusing::default()
    };
    let mut ours = call(&targets(&[0, 10, 20]), None, &engine, &[]).await?;
    let own = super::read(
        &targets(&[30]),
        None,
        &FakeVideo::new()?,
        &Scripted::new('1'),
        40,
    )
    .await?;
    ours.frames.extend(own.frames);
    let committed = merged(Some(&theirs), &ours)?;
    assert_eq!(frame_pts(committed.frames()), vec![0, 300]);
    ours.keep_committed(Some(&committed));
    assert_eq!(
        ours.reuse(),
        ScreenTextReuse {
            frames_reused: 0,
            // The one at 30 s: the index holds 0 s as they recorded it, failed.
            lines_recognised: 1,
            lines_reused: 0,
            lines_reused_similar: 0,
        }
    );
    Ok(())
}

/// Another call read the same first frame well: its record is kept, holds the
/// same text, and every line of ours that names the frame stays valid.
#[tokio::test]
async fn another_writers_good_origin_keeps_every_frame() -> TestResult {
    let theirs = merged(
        None,
        &call(&targets(&[0]), None, &Reusing::default(), &[]).await?,
    )?;
    let ours = call(&whole_plan(&[])?, None, &Reusing::default(), &[]).await?;
    let committed = merged(Some(&theirs), &ours)?;
    assert_eq!(committed.frames().len(), 6);
    assert_eq!(read_on(&committed), read_on(&merged(None, &ours)?));
    Ok(())
}

/// This call read 10 s and 20 s as repeats of the frame before, without text.
/// Another call had committed 10 s with a line it recognised there, so that line
/// is counted as recognised and the frame no longer as reused; 20 s, which only
/// this call read, still is.
#[tokio::test]
async fn a_repeated_frame_another_writer_read_differently_is_not_counted_as_reused() -> TestResult {
    let theirs = super::read(
        &targets(&[10]),
        None,
        &FakeVideo::new()?,
        &Scripted::new('1'),
        40,
    )
    .await?;
    let theirs = merged(None, &theirs)?;
    let engine = Reusing {
        blank: vec![100, 200],
        ..Reusing::default()
    };
    let mut ours = call(&targets(&[0, 10, 20]), None, &engine, &[]).await?;
    assert_eq!(ours.reuse().frames_reused, 2);
    let committed = merged(Some(&theirs), &ours)?;
    ours.keep_committed(Some(&committed));
    assert_eq!(frame_pts(&ours.frames), vec![0, 100, 200]);
    assert_eq!(
        ours.reuse(),
        ScreenTextReuse {
            frames_reused: 1,
            lines_recognised: 3,
            lines_reused: 0,
            lines_reused_similar: 0,
        }
    );
    Ok(())
}

/// A call stopped by its deadline between two batches, and one that fills the
/// index, commit only lines whose origin frame is committed with them.
#[tokio::test]
async fn a_stopped_call_commits_every_origin_it_names() -> TestResult {
    let engine = Reusing {
        fail_batch: Some((2, ScreenTextReadError::Deadline)),
        ..Reusing::default()
    };
    let stopped = call(&whole_plan(&[])?, None, &engine, &[]).await?;
    assert_eq!(stopped.stop, Some(ScreenTextStop::Deadline));
    assert_eq!(
        read_on(&merged(None, &stopped)?),
        vec![
            (0, vec![0, 0]),
            (100, vec![0, 100]),
            (200, vec![0, 200]),
            (300, vec![0, 300]),
        ]
    );

    let nearly = held_index(
        &Scripted::new('1'),
        vsift_domain::MAX_SCREEN_TEXT_FRAMES - 2,
        0,
    )?;
    let full = call(&whole_plan(&[])?, Some(&nearly), &Reusing::default(), &[]).await?;
    assert_eq!(full.stop, Some(ScreenTextStop::IndexFull));
    let index = merged(Some(&nearly), &full)?;
    assert_eq!(index.frames().len(), vsift_domain::MAX_SCREEN_TEXT_FRAMES);
    assert_eq!(
        read_on(&index).into_iter().take(2).collect::<Vec<_>>(),
        vec![(0, vec![0, 0]), (100, vec![0, 100])]
    );
    Ok(())
}

/// An engine that names the frame itself, or one the call never read, gave a
/// wrong answer: that frame's reading fails and the others are kept.
#[tokio::test]
async fn a_reading_with_an_impossible_origin_fails_its_frame() -> TestResult {
    for claimed in [100, 555] {
        let engine = Reusing {
            claimed: Some((100, claimed)),
            ..Reusing::default()
        };
        let extension = call(&targets(&[0, 10, 20]), None, &engine, &[]).await?;
        assert_eq!(extension.left_out, Vec::<i64>::new(), "{claimed}");
        let failed: Vec<i64> = extension
            .frames
            .iter()
            .filter(|frame| {
                frame.outcome == ScreenTextOutcome::Failed(ScreenTextFailure::EngineFailed)
            })
            .map(|frame| frame.frame.pts)
            .collect();
        assert_eq!(failed, vec![100], "{claimed}");
        assert_eq!(merged(None, &extension)?.frames().len(), 3, "{claimed}");
    }
    Ok(())
}

/// The second line's text on each frame.
fn second_texts(index: &ScreenTextIndex) -> Vec<(i64, String)> {
    index
        .frames()
        .iter()
        .filter_map(|frame| {
            let line = frame.lines().get(1)?;
            Some((frame.frame.pts, line.text.as_str().to_owned()))
        })
        .collect()
}

/// 10 s shows a line that changed a little since 0 s, and a quick reading does
/// not see it. The index says so, and a complete reading reads only that frame
/// again and replaces its text, under line identities of its own.
#[tokio::test]
async fn a_complete_reading_replaces_only_the_frames_read_quickly() -> TestResult {
    let plan = targets(&[0, 10, 20]);
    let engine = || Reusing {
        looks_like: BTreeMap::from([(100, 0)]),
        ..Reusing::default()
    };
    let first = quick(&plan, None, &engine()).await?;
    assert_eq!(
        first.reuse(),
        ScreenTextReuse {
            frames_reused: 0,
            lines_recognised: 3,
            lines_reused: 2,
            lines_reused_similar: 1,
        }
    );
    let quickly = merged(None, &first)?;
    verify_screen_text_identities(&quickly)?;
    let coverage = ScreenTextCoverage::of(&plan, Some(&quickly));
    assert_eq!((coverage.read, coverage.read_quickly), (3, 1));
    assert!(coverage.is_complete(), "to a quick reading");
    let coverage = coverage.seen_by(ScreenTextReading::Complete);
    assert_eq!((coverage.read, coverage.pending), (2, 1));

    let again = quick(&plan, Some(&quickly), &engine()).await?;
    assert_eq!(again.frames, Vec::new(), "a quick reading is not repeated");

    let complete = call(&plan, Some(&quickly), &engine(), &[]).await?;
    assert_eq!(frame_pts(&complete.frames), vec![100]);
    let index = merged(Some(&quickly), &complete)?;
    verify_screen_text_identities(&index)?;
    assert_eq!(index.revision().get(), 2);
    assert_eq!(
        second_texts(&quickly).get(1),
        Some(&(100, String::from("frame 0")))
    );
    assert_eq!(
        second_texts(&index).get(1),
        Some(&(100, String::from("frame 100")))
    );
    let coverage = ScreenTextCoverage::of(&plan, Some(&index));
    assert_eq!((coverage.read, coverage.read_quickly), (3, 0));
    let line = |index: &ScreenTextIndex| {
        index
            .frame_at_pts(100)
            .and_then(|frame| frame.lines().get(1).map(|line| line.id.clone()))
    };
    assert_ne!(line(&quickly), line(&index), "one identity, one text");
    assert_eq!(
        index.frame_at_pts(100).map(|frame| frame.targets.len()),
        Some(1)
    );
    Ok(())
}

/// A quick reading never replaces a complete one, not even one that another
/// call committed while it was reading.
#[tokio::test]
async fn a_quick_reading_never_replaces_a_complete_one() -> TestResult {
    let plan = targets(&[0, 10]);
    let engine = Reusing {
        looks_like: BTreeMap::from([(100, 0)]),
        ..Reusing::default()
    };
    let theirs = merged(None, &call(&plan, None, &Reusing::default(), &[]).await?)?;
    let mut ours = quick(&plan, None, &engine).await?;
    assert_eq!(ours.reuse().lines_reused_similar, 1);
    assert_eq!(
        merge_screen_text(Some(&theirs), &ours, DEFAULT_READ_PERIOD_MICROS)?,
        None
    );
    ours.keep_committed(Some(&theirs));
    assert_eq!(ours.reuse().lines_reused_similar, 0);
    Ok(())
}

/// A complete reading is refused a line taken by similarity: the frame is
/// recorded as failed, never with a text that may be wrong.
#[tokio::test]
async fn a_similar_line_is_refused_to_a_complete_reading() -> TestResult {
    let engine = Reusing {
        looks_like: BTreeMap::from([(100, 0)]),
        always_quick: true,
        ..Reusing::default()
    };
    let extension = call(&targets(&[0, 10]), None, &engine, &[]).await?;
    assert_eq!(
        extension.frames.last().map(|frame| frame.outcome.clone()),
        Some(ScreenTextOutcome::Failed(ScreenTextFailure::EngineFailed))
    );
    Ok(())
}

/// So is a line the engine did not count as one, also to a quick reading: a
/// count that misses one would leave the frame without its mark.
#[tokio::test]
async fn a_similar_line_that_was_not_counted_is_refused() -> TestResult {
    let engine = Reusing {
        looks_like: BTreeMap::from([(100, 0)]),
        miscounts: true,
        ..Reusing::default()
    };
    let extension = quick(&targets(&[0, 10]), None, &engine).await?;
    assert_eq!(
        extension.frames.last().map(|frame| frame.outcome.clone()),
        Some(ScreenTextOutcome::Failed(ScreenTextFailure::EngineFailed))
    );
    Ok(())
}

/// The line that looked like that of 0 s was dropped, so 10 s holds no similar
/// line, though its text may be new. The frame is one read quickly all the same,
/// with line identities of its own, and a complete reading reads it again.
#[tokio::test]
async fn a_frame_whose_similar_line_was_dropped_is_read_again_completely() -> TestResult {
    let plan = targets(&[0, 10]);
    let engine = || Reusing {
        looks_like: BTreeMap::from([(100, 0)]),
        drops_similar: true,
        ..Reusing::default()
    };
    let quickly = merged(None, &quick(&plan, None, &engine()).await?)?;
    verify_screen_text_identities(&quickly)?;
    let frame = quickly.frame_at_pts(100).ok_or("no frame")?;
    assert_eq!(frame.lines().len(), 1);
    assert!(frame.lines().iter().all(|line| !line.origin.is_similar()));
    assert!(frame.read_quickly());
    let coverage = ScreenTextCoverage::of(&plan, Some(&quickly));
    assert_eq!((coverage.read, coverage.read_quickly), (2, 1));

    let complete = call(&plan, Some(&quickly), &engine(), &[]).await?;
    assert_eq!(frame_pts(&complete.frames), vec![100]);
    let index = merged(Some(&quickly), &complete)?;
    verify_screen_text_identities(&index)?;
    assert_eq!(
        second_texts(&index).get(1),
        Some(&(100, String::from("frame 100")))
    );
    let first_line = |index: &ScreenTextIndex| {
        index
            .frame_at_pts(100)
            .and_then(|frame| frame.lines().first().map(|line| line.id.clone()))
    };
    assert_ne!(first_line(&quickly), first_line(&index));
    Ok(())
}

/// A complete call that its deadline stops leaves the frames it did not reach
/// with their quick readings, and the next complete call reads only those.
#[tokio::test]
async fn a_stopped_complete_reading_keeps_the_quick_ones_for_the_next_call() -> TestResult {
    let plan = targets(&[0, 10, 20, 30, 40, 50]);
    let quick_engine = Reusing {
        looks_like: (1..6).map(|frame| (frame * 100, 0)).collect(),
        ..Reusing::default()
    };
    let quickly = merged(None, &quick(&plan, None, &quick_engine).await?)?;
    let quick_reads = |index: &ScreenTextIndex| {
        let coverage = ScreenTextCoverage::of(&plan, Some(index));
        (coverage.read, coverage.read_quickly)
    };
    assert_eq!(quick_reads(&quickly), (6, 5));

    let stopping = Reusing {
        fail_batch: Some((2, ScreenTextReadError::Deadline)),
        ..Reusing::default()
    };
    let stopped = call(&plan, Some(&quickly), &stopping, &[]).await?;
    assert_eq!(stopped.stop, Some(ScreenTextStop::Deadline));
    assert_eq!(frame_pts(&stopped.frames), vec![100, 200, 300, 400]);
    let index = merged(Some(&quickly), &stopped)?;
    verify_screen_text_identities(&index)?;
    assert_eq!(quick_reads(&index), (6, 1));
    assert_eq!(index.frame_at_pts(500), quickly.frame_at_pts(500));

    let next = call(&plan, Some(&index), &Reusing::default(), &[]).await?;
    assert_eq!(frame_pts(&next.frames), vec![500]);
    let index = merged(Some(&index), &next)?;
    assert_eq!(quick_reads(&index), (6, 0));
    Ok(())
}

/// The complete reading of 10 s fails after 20 s took a line recognised there.
/// The failure is recorded, and 20 s goes back to pending: its line names a
/// frame without text now.
#[tokio::test]
async fn a_failed_complete_reading_replaces_the_quick_one_and_frees_its_dependents() -> TestResult {
    let plan = targets(&[0, 10, 20]);
    let first = merged(
        None,
        &call(&targets(&[0]), None, &Reusing::default(), &[]).await?,
    )?;
    let engine = Reusing {
        looks_like: BTreeMap::from([(100, 0)]),
        ..Reusing::default()
    };
    let quickly = merged(Some(&first), &quick(&plan, Some(&first), &engine).await?)?;
    assert_eq!(
        read_on(&quickly),
        vec![(0, vec![0, 0]), (100, vec![100, 0]), (200, vec![100, 200])]
    );

    let failing = Reusing {
        broken: vec![100],
        ..Reusing::default()
    };
    let complete = call(&plan, Some(&quickly), &failing, &[]).await?;
    assert_eq!(frame_pts(&complete.frames), vec![100]);
    let index = merged(Some(&quickly), &complete)?;
    assert_eq!(frame_pts(index.frames()), vec![0, 100]);
    let coverage = ScreenTextCoverage::of(&plan, Some(&index));
    assert_eq!(
        (coverage.read, coverage.failed, coverage.pending),
        (1, 1, 1)
    );
    let next = call(&plan, Some(&index), &Reusing::default(), &[]).await?;
    assert_eq!(frame_pts(&next.frames), vec![200]);
    Ok(())
}
