//! What a read says of text that may be in the wrong language (story Q23): it
//! looks up what the run recorded for each chunk and works nothing out.

use super::repetition::{recognised_by, whole_run};
use super::{Built, SECOND, TestResult, imported, range};
use crate::{
    AsrRun, AsrRunParts, ChunkLanguage, LanguageReading, SearchCoverage, SpokenLanguage,
    language_doubt_of,
};

/// One segment in each of the run's four chunks, and a second in the third.
const SAID: [(u64, u64, &str); 5] = [
    (SECOND, 3 * SECOND, "one"),
    (31 * SECOND, 33 * SECOND, "two"),
    (56 * SECOND, 58 * SECOND, "three"),
    (60 * SECOND, 62 * SECOND, "four"),
    (81 * SECOND, 83 * SECOND, "five"),
];

/// [`whole_run`] whose chunks at `doubted` have their language in doubt.
fn run_doubting(doubted: &[usize]) -> Built<AsrRun> {
    let run = whole_run()?;
    let turkish = SpokenLanguage::parse("tr").ok_or("no such language")?;
    Ok(AsrRun::new(AsrRunParts {
        provider: run.provider().clone(),
        model: run.model().clone(),
        decoding: run.decoding(),
        plan: run.plan(),
        threads: run.threads(),
        audio_stream: run.audio_stream(),
        chunks: run
            .chunks()
            .iter()
            .enumerate()
            .map(|(position, record)| {
                let language = if doubted.contains(&position) {
                    ChunkLanguage::new(turkish, turkish, None, LanguageReading::Suspected)
                } else {
                    ChunkLanguage::new(
                        SpokenLanguage::ENGLISH,
                        SpokenLanguage::ENGLISH,
                        None,
                        LanguageReading::AsWritten,
                    )
                };
                record.clone().with_language(Some(language))
            })
            .collect(),
    })?)
}

/// Each unbroken run of doubted segments is one range, which is no gap, and
/// each of its segments is marked.
#[test]
fn doubted_segments_are_marked_and_their_stretches_joined() -> TestResult {
    let revision = recognised_by(run_doubting(&[1, 2])?, &SAID)?;
    let coverage = SearchCoverage::of(&revision, None);
    assert_eq!(
        coverage.language_suspected(),
        [range(31 * SECOND, 62 * SECOND)?]
    );
    assert!(coverage.is_complete());
    assert_eq!(coverage.untranscribed(), []);
    let marked: Vec<bool> = revision
        .segments()
        .iter()
        .map(|segment| {
            assert_eq!(
                coverage.language_doubt(segment),
                language_doubt_of(&revision, segment)
            );
            coverage.language_doubt(segment).is_some()
        })
        .collect();
    assert_eq!(marked, [false, true, true, true, false]);

    let apart = recognised_by(run_doubting(&[0, 3])?, &SAID)?;
    assert_eq!(
        SearchCoverage::of(&apart, None).language_suspected(),
        [range(SECOND, 3 * SECOND)?, range(81 * SECOND, 83 * SECOND)?]
    );
    Ok(())
}

/// The ranges are clipped to the time that was read.
#[test]
fn the_stretches_are_clipped_to_the_read() -> TestResult {
    let revision = recognised_by(run_doubting(&[1, 2])?, &SAID)?;
    let window = range(32 * SECOND, 40 * SECOND)?;
    assert_eq!(
        SearchCoverage::of(&revision, Some(window)).language_suspected(),
        [window]
    );
    let clear = SearchCoverage::of(&revision, Some(range(70 * SECOND, 90 * SECOND)?));
    assert_eq!(clear.language_suspected(), []);
    Ok(())
}

/// A run recorded before the verdict existed made none, and a supplied
/// transcript never has one.
#[test]
fn a_run_without_verdicts_and_a_supplied_transcript_are_never_marked() -> TestResult {
    let earlier = recognised_by(whole_run()?, &SAID)?;
    for revision in [&earlier, &imported(10 * SECOND, &["one"])?] {
        let coverage = SearchCoverage::of(revision, None);
        assert_eq!(coverage.language_suspected(), []);
        for segment in revision.segments() {
            assert_eq!(coverage.language_doubt(segment), None);
        }
    }
    Ok(())
}
