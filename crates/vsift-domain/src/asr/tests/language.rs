//! Decoding profile `r0-v3` (story Q23): which language a run has, which of its
//! chunks are decoded again in it, and what a reader is told.

use std::collections::BTreeSet;

use super::{Built, SECOND, TestResult, asr_revision, chunk, provider_segment, range};
use crate::{
    AsrChunkOutcome, AsrRun, AsrRunParts, ChunkLanguage, DetectionProbability, DetectionReading,
    FirstHearing, GivenLanguage, LANGUAGE_MIN_WORDS, LANGUAGE_UNSURE_BELOW, LanguageChoice,
    LanguageDoubt, LanguageReading, LanguageSource, LanguageStep, LanguageTag, ProviderChunkOutput,
    RunLanguage, SpokenLanguage, TranscriptProvenance, TranscriptRevision, ValidatedChunk,
    validate_chunk_output,
};

const ENGLISH: &str =
    "so this is the part of the report that we were asked to look at before the meeting";
const NINE_WORDS: &str = "this is the part that we were asked about";
const TURKISH: &str =
    "bugün size yeni raporu göstermek istiyorum çünkü geçen hafta çok şey değişti arkadaşlar";
const RUSSIAN: &str =
    "сегодня мы посмотрим новый отчёт потому что на прошлой неделе всё изменилось";
const LOOPED: &str = "we are going to win this";

fn language(code: &str) -> Built<SpokenLanguage> {
    Ok(SpokenLanguage::parse(code).ok_or("not a language")?)
}

fn read(millionths: u32) -> Built<DetectionReading> {
    Ok(DetectionReading::Read(
        DetectionProbability::from_millionths(millionths).ok_or("not a probability")?,
    ))
}

/// One chunk's answer in `code` from `(start ms, end ms, words)` segments.
fn answer(code: &str, segments: &[(u64, u64, &str)]) -> Built<ValidatedChunk> {
    Ok(validate_chunk_output(
        &chunk(0, 0, 30 * SECOND)?,
        range(0, 30 * SECOND)?,
        range(0, 60 * SECOND)?,
        ProviderChunkOutput {
            language: Some(LanguageTag::parse(code)?),
            segments: segments
                .iter()
                .map(|(start, end, words)| provider_segment(*start, *end, words))
                .collect::<Built<_>>()?,
        },
    )?)
}

/// An answer that is one segment of `words`, or none when there are none.
fn said(code: &str, words: &str) -> Built<ValidatedChunk> {
    if words.is_empty() {
        return answer(code, &[]);
    }
    answer(code, &[(1_000, 9_000, words)])
}

/// A run of `planned` chunks whose first answers are `(language, words)`.
fn run_of(
    given: Option<SpokenLanguage>,
    planned: usize,
    heard: &[(&str, &str)],
) -> Built<RunLanguage> {
    let mut run = RunLanguage::new(given, planned);
    for (code, words) in heard {
        run.hear(FirstHearing::of(&said(code, words)?));
    }
    Ok(run)
}

#[test]
fn the_languages_are_a_closed_table() -> TestResult {
    let codes: BTreeSet<&str> = SpokenLanguage::all().map(SpokenLanguage::code).collect();
    assert_eq!(codes.len(), 100);
    for code in codes {
        assert_eq!(language(code)?.code(), code);
    }
    for wrong in ["", "auto", "EN", "english", "xx", "en-GB", " en", "-l"] {
        assert_eq!(SpokenLanguage::parse(wrong), None, "{wrong}");
    }
    Ok(())
}

/// Chunks as heard (language, words), and the language the run then has.
type MajorityCase = (
    &'static [(&'static str, &'static str)],
    Option<SpokenLanguage>,
);

#[test]
fn a_run_has_the_language_of_most_of_at_least_three_chunks() -> TestResult {
    let english = Some(SpokenLanguage::ENGLISH);
    let cases: [MajorityCase; 6] = [
        (
            &[
                ("en", ENGLISH),
                ("en", ENGLISH),
                ("tr", TURKISH),
                ("en", ENGLISH),
            ],
            english,
        ),
        // Two votes are not enough, however one-sided.
        (
            &[
                ("en", ENGLISH),
                ("en", ENGLISH),
                ("en", NINE_WORDS),
                ("nn", ""),
            ],
            None,
        ),
        // Nor is half.
        (
            &[
                ("en", ENGLISH),
                ("tr", TURKISH),
                ("en", ENGLISH),
                ("tr", TURKISH),
                ("en", ENGLISH),
                ("tr", TURKISH),
            ],
            None,
        ),
        // Few words have no say, so music at the opening sets nothing.
        (
            &[
                ("nn", "la la"),
                ("nn", "la la"),
                ("nn", "la la"),
                ("en", ENGLISH),
                ("en", ENGLISH),
                ("en", ENGLISH),
            ],
            english,
        ),
        (
            &[("en", ENGLISH), ("en", ENGLISH), ("en", ENGLISH)],
            english,
        ),
        (&[("en", ENGLISH)], None),
    ];
    for (heard, wanted) in cases {
        let run = run_of(None, heard.len(), heard)?;
        assert_eq!(run.language_at(heard.len() - 1), wanted, "{heard:?}");
    }
    Ok(())
}

/// Words the recogniser repeats to itself are not evidence of a language.
#[test]
fn a_loop_has_no_say() -> TestResult {
    let looped = answer(
        "en",
        &[
            (1_000, 2_000, LOOPED),
            (2_000, 3_000, LOOPED),
            (3_000, 4_000, LOOPED),
            (4_000, 5_000, LOOPED),
        ],
    )?;
    let mut run = run_of(None, 4, &[("en", ENGLISH), ("en", ENGLISH)])?;
    run.hear(FirstHearing::of(&looped));
    run.hear(FirstHearing::NOTHING);
    assert_eq!(run.language_at(3), None);
    Ok(())
}

/// The first chunks wait for one another; a chunk whose text cannot change does
/// not hold it back; every later chunk is judged by itself and those before it.
#[test]
fn the_first_chunks_wait_and_later_ones_do_not() -> TestResult {
    let mut run = run_of(None, 6, &[("en", ENGLISH), ("en", NINE_WORDS)])?;
    assert_eq!(run.step(0, None), LanguageStep::Waits);
    assert_eq!(run.step(0, Some(read(690_000)?)), LanguageStep::Waits);
    assert_eq!(run.step(0, Some(read(700_000)?)), LanguageStep::TextStands);
    assert_eq!(run.step(1, None), LanguageStep::TextStands);
    assert_eq!(run.step(2, None), LanguageStep::Waits, "not heard yet");
    for _ in 0..3 {
        run.hear(FirstHearing::of(&said("en", ENGLISH)?));
    }
    for position in 0..5 {
        assert_eq!(run.step(position, None), LanguageStep::Stands);
    }
    // A run of two chunks is judged once both are heard.
    let short = run_of(None, 2, &[("en", ENGLISH), ("en", ENGLISH)])?;
    assert_eq!(short.step(0, None), LanguageStep::Stands);
    Ok(())
}

/// RM03's shape (#539): one chunk heard unsurely as another language.
#[test]
fn an_unsure_chunk_in_another_language_is_decoded_again_and_a_sure_one_is_not() -> TestResult {
    let english = SpokenLanguage::ENGLISH;
    let run = run_of(
        None,
        5,
        &[
            ("en", ENGLISH),
            ("en", ENGLISH),
            ("tr", TURKISH),
            ("en", ENGLISH),
            ("tr", "çok güzel"),
        ],
    )?;
    assert_eq!(run.step(2, None), LanguageStep::NeedsProbability);
    assert_eq!(
        run.step(2, Some(read(539_012)?)),
        LanguageStep::DecodeAgain(english)
    );
    assert_eq!(
        run.step(2, Some(read(LANGUAGE_UNSURE_BELOW.millionths())?)),
        LanguageStep::Stands
    );
    assert_eq!(
        run.step(2, Some(DetectionReading::Unreadable)),
        LanguageStep::Stands
    );
    assert_eq!(run.step(4, None), LanguageStep::Stands, "two words");
    Ok(())
}

/// The person named the language, so how sure the recogniser was of another
/// changes nothing but the record. A few words are left alone, because over
/// noise a second decoding invents more of them.
#[test]
fn a_given_language_decides_at_once_and_needs_ten_words() -> TestResult {
    let english = SpokenLanguage::ENGLISH;
    let run = run_of(
        Some(english),
        9,
        &[("tr", TURKISH), ("tr", "çok güzel"), ("en", ENGLISH)],
    )?;
    assert!(!run.waits_for_later_chunks(0));
    assert_eq!(run.step(0, None), LanguageStep::NeedsProbability);
    for reading in [read(100_000)?, read(990_000)?, DetectionReading::Unreadable] {
        assert_eq!(
            run.step(0, Some(reading)),
            LanguageStep::DecodeAgain(english)
        );
    }
    assert_eq!(run.step(1, None), LanguageStep::Stands);
    assert_eq!(run.step(2, None), LanguageStep::Stands);
    assert_eq!(LANGUAGE_MIN_WORDS, 10);
    Ok(())
}

fn recorded(
    run: &RunLanguage,
    position: usize,
    reading: Option<DetectionReading>,
    again: Option<SpokenLanguage>,
    kept: &ValidatedChunk,
) -> Built<ChunkLanguage> {
    Ok(run
        .record(position, reading, again, kept)
        .ok_or("nothing recorded")?)
}

#[test]
fn what_is_recorded_names_both_languages_and_marks_the_doubtful() -> TestResult {
    let english = SpokenLanguage::ENGLISH;
    let heard = [
        ("en", ENGLISH),
        ("en", ENGLISH),
        ("tr", TURKISH),
        ("en", ENGLISH),
    ];
    let run = run_of(None, 4, &heard)?;
    let plain = recorded(&run, 0, None, None, &said("en", ENGLISH)?)?;
    assert_eq!(plain.reading(), LanguageReading::AsWritten);
    assert_eq!(plain.probability(), None);
    assert!(!plain.was_decoded_again());

    // Decoded again by the gate: always for a reader to check.
    let unsure = Some(read(539_012)?);
    let again = recorded(&run, 2, unsure, Some(english), &said("en", ENGLISH)?)?;
    assert_eq!(again.written(), english);
    assert_eq!(again.heard(), language("tr")?);
    assert_eq!(
        again.probability().map(DetectionProbability::millionths),
        Some(539_012)
    );
    assert!(again.was_decoded_again());
    assert_eq!(again.reading(), LanguageReading::Suspected);

    // Really spoken in another language: kept, and still for a reader to check.
    let stayed = recorded(&run, 2, Some(read(950_000)?), None, &said("tr", TURKISH)?)?;
    assert_eq!(stayed.written(), language("tr")?);
    assert_eq!(stayed.reading(), LanguageReading::Suspected);

    // With no language for the run, whatever another chunk contradicts.
    let mixed = run_of(None, 2, &[("en", ENGLISH), ("tr", TURKISH)])?;
    for position in 0..2 {
        assert_eq!(
            recorded(&mixed, position, None, None, &said("en", ENGLISH)?)?.reading(),
            LanguageReading::Suspected
        );
    }
    Ok(())
}

/// Under a given language too a chunk decoded again is always in doubt: speech
/// really in another language is often heard unsurely (RM09's Russian at 0.507
/// to 0.695, run 51069287748), and its new text is then a translation. The
/// reader is told which language was heard first.
#[test]
fn a_given_language_marks_every_chunk_decoded_again() -> TestResult {
    let english = SpokenLanguage::ENGLISH;
    let run = run_of(Some(english), 1, &[("tr", TURKISH)])?;
    let turkish = language("tr")?;
    for reading in [
        read(100_000)?,
        read(539_012)?,
        read(990_000)?,
        DetectionReading::Unreadable,
    ] {
        let again = recorded(&run, 0, Some(reading), Some(english), &said("en", ENGLISH)?)?;
        assert_eq!(again.doubt(), Some(LanguageDoubt { heard: turkish }));
        let stayed = recorded(&run, 0, Some(reading), None, &said("tr", TURKISH)?)?;
        assert_eq!(stayed.doubt(), Some(LanguageDoubt { heard: turkish }));
    }
    let run = run_of(Some(english), 1, &[("en", ENGLISH)])?;
    let plain = recorded(&run, 0, None, None, &said("en", ENGLISH)?)?;
    assert_eq!(plain.doubt(), None);
    Ok(())
}

/// A chunk whose words are in a language it was not called: the run agreed on
/// one, and the text still is not in it.
#[test]
fn text_that_does_not_read_as_its_language_is_marked() -> TestResult {
    let cases = [
        ("en", ENGLISH, LanguageReading::AsWritten),
        ("en", TURKISH, LanguageReading::Suspected),
        ("en", RUSSIAN, LanguageReading::Suspected),
        // Turkish with its letters flattened: too few of English's words.
        (
            "en",
            "bugun size yeni raporu gostermek istiyorum cunku gecen hafta cok sey degisti",
            LanguageReading::Suspected,
        ),
        // Names in an English sentence, and few words of any kind.
        (
            "en",
            "with us today are Anna Keller, Thomas Berg, Maria Lopez and Jonas Weber",
            LanguageReading::AsWritten,
        ),
        ("en", "çok güzel", LanguageReading::AsWritten),
        // No word rule is written for these, and the script fits.
        ("tr", TURKISH, LanguageReading::AsWritten),
        ("tr", ENGLISH, LanguageReading::AsWritten),
        ("ru", RUSSIAN, LanguageReading::AsWritten),
        ("ru", ENGLISH, LanguageReading::Suspected),
        // Written in more than one script: no rule speaks.
        ("sr", ENGLISH, LanguageReading::AsWritten),
        ("sr", RUSSIAN, LanguageReading::AsWritten),
    ];
    for (code, words, wanted) in cases {
        let run = run_of(None, 1, &[(code, words)])?;
        let recorded = recorded(&run, 0, None, None, &said(code, words)?)?;
        assert_eq!(recorded.reading(), wanted, "{code}: {words}");
    }
    Ok(())
}

/// Where only the first answer had words, the kept one says so (the maintainer
/// must never lose speech in silence).
#[test]
fn what_only_the_first_answer_had_is_recorded_as_not_placed() -> TestResult {
    let source = range(0, 60 * SECOND)?;
    let first = answer("tr", &[(1_000, 9_000, TURKISH), (12_000, 20_000, TURKISH)])?;
    let kept = said("en", ENGLISH)?
        .in_place_of(&first, source)
        .ok_or("not kept")?;
    assert_eq!(kept.unplaced(), [range(12 * SECOND, 20 * SECOND)?]);

    // What the first answer had already lost is not forgotten.
    let lost = range(22 * SECOND, 25 * SECOND)?;
    let first = first.with_dropped_loop(&[lost], source).ok_or("limits")?;
    let kept = said("en", ENGLISH)?
        .in_place_of(&first, source)
        .ok_or("not kept")?;
    assert_eq!(kept.unplaced(), [range(12 * SECOND, 20 * SECOND)?, lost]);
    Ok(())
}

#[test]
fn an_answer_that_loops_never_takes_the_first_ones_place() -> TestResult {
    let looped = answer(
        "en",
        &[
            (1_000, 2_000, LOOPED),
            (2_000, 3_000, LOOPED),
            (3_000, 4_000, LOOPED),
        ],
    )?;
    let first = said("tr", TURKISH)?;
    assert_eq!(looped.in_place_of(&first, range(0, 60 * SECOND)?), None);
    Ok(())
}

/// A revision whose run, given `given`, heard its one chunk with words as
/// Turkish.
fn heard_as_turkish(given: Option<GivenLanguage>) -> Built<TranscriptRevision> {
    let turkish = language("tr")?;
    let mut parts = asr_revision(Vec::new())?;
    let TranscriptProvenance::LocalAsr(run) = parts.provenance else {
        return Err("not a run".into());
    };
    let chunks = run
        .chunks()
        .iter()
        .map(|record| match record.outcome() {
            AsrChunkOutcome::Transcribed { .. } => record.clone().with_language(Some(
                ChunkLanguage::new(turkish, turkish, None, LanguageReading::AsWritten),
            )),
            _ => record.clone(),
        })
        .collect();
    let run = AsrRun::new(AsrRunParts {
        provider: run.provider().clone(),
        model: run.model().clone(),
        decoding: run.decoding(),
        plan: run.plan(),
        threads: run.threads(),
        audio_stream: run.audio_stream(),
        chunks,
    })?;
    parts.provenance = TranscriptProvenance::LocalAsr(run.with_given_language(given));
    Ok(TranscriptRevision::new(parts)?)
}

/// `job start --first` transcribes a window and then the whole recording on
/// top of it, both with what the person said. Given a language, both runs are
/// given it; given none, the whole run finds its own, whatever the window was
/// heard as. A later run that says nothing inherits a given language and says
/// that it did, and `auto` drops it.
#[test]
fn only_a_given_language_carries_over_and_says_so() -> TestResult {
    let over = |choice: LanguageChoice, base: Option<&TranscriptRevision>| {
        choice.over(base).map(|given| (given.code(), given.source))
    };
    let on = |choice: LanguageChoice, base: Option<&TranscriptRevision>| {
        heard_as_turkish(choice.over(base))
    };
    let english = LanguageChoice::Given(SpokenLanguage::ENGLISH);
    let given = on(english, None)?;
    assert_eq!(
        over(english, Some(&given)),
        Some(("en", LanguageSource::Given))
    );

    let unsaid = on(LanguageChoice::Unsaid, None)?;
    assert_eq!(over(LanguageChoice::Unsaid, Some(&unsaid)), None);

    let inherited = on(LanguageChoice::Unsaid, Some(&given))?;
    for base in [&given, &inherited] {
        assert_eq!(
            over(LanguageChoice::Unsaid, Some(base)),
            Some(("en", LanguageSource::Inherited))
        );
        assert_eq!(over(LanguageChoice::Detected, Some(base)), None);
    }
    Ok(())
}
