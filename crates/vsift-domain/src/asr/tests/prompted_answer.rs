//! Which answer a chunk keeps in a run with the person's terms (ADR 0040, the
//! note of 2026-12-30; L-328): the prompted one never where it lost or
//! replaced speech.
//!
//! The quoted chunks are the two answers whisper.cpp gave on 2026-12-30 for two
//! public recordings, cut to what each case needs: "Introduction to Wikidata
//! Lexeme Forms", Lucas Werkmeister, CC BY-SA 4.0 (RM07 of the real-media set),
//! and "After the lifting of the block: Case study of Turkey", Basak and
//! Khutuck, CC BY-SA 3.0 (RM03).

use super::{Built, SECOND, TestResult, chunk, output, provider_segment, range};
use crate::{
    LanguageTag,
    asr::{
        ANCHOR_WORDS, MAX_COMPARED_WORDS, MOST_WORDS_WITHOUT_AN_ANCHOR, ProviderSegment,
        ValidatedChunk, merge_chunks, validate_chunk_output,
    },
};

/// What two chunks share, as the plan has it.
const OVERLAP: u64 = 5 * SECOND;

/// A chunk's answer in `language`, its sentences spread evenly over 28 s.
fn answer_in(language: &str, sentences: &[&str]) -> Built<ValidatedChunk> {
    let planned = chunk(0, 0, 30 * SECOND)?;
    let each = 28_000 / u64::try_from(sentences.len().max(1))?;
    let segments = sentences
        .iter()
        .zip(0_u64..)
        .map(|(words, at)| provider_segment(at * each, (at + 1) * each, words))
        .collect::<Built<Vec<ProviderSegment>>>()?;
    let mut output = output(segments);
    output.language = Some(LanguageTag::parse(language)?);
    Ok(validate_chunk_output(
        &planned,
        range(0, 30 * SECOND)?,
        range(0, 60 * SECOND)?,
        output,
    )?)
}

fn answer(sentences: &[&str]) -> Built<ValidatedChunk> {
    answer_in("en", sentences)
}

/// Whether the prompted answer takes the base's place.
fn is_kept(base: &[&str], prompted: &[&str]) -> Built<bool> {
    Ok(answer(prompted)?
        .prompted_in_place_of(&answer(base)?, range(0, 30 * SECOND)?, OVERLAP)
        .is_some())
}

/// `count` different words, none of them in any other test text.
fn words(from: usize, count: usize) -> String {
    (from..from + count)
        .map(|number| format!("word{number}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// RM07 at 5:00: the prompted answer begins 21 s late, and its one segment
/// claims the whole time.
#[test]
fn a_chunk_that_lost_its_first_twenty_seconds_keeps_the_base() -> TestResult {
    assert!(!is_kept(
        &[
            "Anyway, here we can see a lot of languages that are already supported by the tool.",
            "So if I wanted to create an English verb or a German verb or a lot of other languages,",
            "then I could do that. And in some of these languages there are a lot more forms than others.",
            "So we saw English nouns are pretty simple, just two forms, singular and plural. English verbs are",
            "also fairly simple, present, third-present, singular, simple, past, present, particle,",
        ],
        &["English verbs are also fairly simple, past participle, past participle."],
    )?);
    Ok(())
}

/// RM07 at 9:10: the recording's last chunk begins 21 s late.
#[test]
fn a_loss_at_the_start_of_the_last_chunk_keeps_the_base() -> TestResult {
    assert!(!is_kept(
        &[
            "you look at the templates hopefully soon and I will see are there any problems",
            "with it is there anything that needs to be corrected or something and if not",
            "then I'll add it to the tool and if you make any changes to the existing",
            "templates ideally ping me as well so that I'll see it sooner and yeah I think",
            "that's all I had to say I hope I didn't forget anything important but if you have",
            "questions you can also reach out to me yeah have a nice day bye",
        ],
        &[
            "I hope I didn't forget anything important, but if you have questions, you can also reach out to me.",
            "Have a nice day, bye!",
        ],
    )?);
    Ok(())
}

/// RM07 at 3:45 with `base`: the whole answer is the prompt.
#[test]
fn an_echo_of_the_prompt_keeps_the_base() -> TestResult {
    assert!(!is_kept(
        &[
            "shouldn't and in this case we could edit the",
            "lexeme again this is where we were already but I can also enter something else here because",
            "I noticed earlier that by athlon is actually still missing as a word so I can just type",
            "in the plural here now by athlon's and then create that and then we have a brand new lexeme",
        ],
        &["Lexeme Forms, Lexeme Forms,"],
    )?);
    Ok(())
}

/// RM07 at 3:20 with one term: a sentence the speaker says 20 s later stands
/// in place of this one, and is about as long.
#[test]
fn other_words_in_place_of_the_speech_keep_the_base() -> TestResult {
    let base = [
        "you really sure that you want to create this lexeme from scratch?",
        "It looks like it already exists, and we don't want to have duplicate lexemes.",
        "So if you're sure that it should still exist, you can click this checkbox down here.",
    ];
    let prompted = [
        "We can still create lexemes that look like duplicates, but most of the time we probably shouldn't.",
        "In this case, we could edit the lexemes we want.",
        "If you're sure that they should still exist, you can click this checkbox down here.",
    ];
    // Not a matter of length: the prompted answer has more words.
    let count = |sentences: &[&str]| {
        sentences
            .iter()
            .map(|sentence| sentence.split_whitespace().count())
            .sum::<usize>()
    };
    assert!(count(&prompted) >= count(&base));
    assert!(!is_kept(&base, &prompted)?);
    Ok(())
}

/// RM03 at 6:40: nine words, the smallest loss seen, are over the limit.
#[test]
fn a_loss_of_nine_words_keeps_the_base() -> TestResult {
    assert!(!is_kept(
        &[
            "but we are still catching up with the Arabic Wikipedia.",
            "We are still behind of them.",
            "The new article count decreased a bit.",
            "We lost about 12,000 articles that could have been written,",
        ],
        &[
            "The new article count decreased a bit. We lost about 12,000 articles that could have been written,",
        ],
    )?);
    Ok(())
}

#[test]
fn terms_spelt_as_the_person_gave_them_are_kept() -> TestResult {
    let base = [
        "So this is the page about lexime forms on wiki data and you can",
        "read all of it there before we look at the triathlon and by athlon words",
        "that somebody else has already entered in dog bunny for us",
    ];
    let prompted = [
        "So this is the page about Lexeme Forms on Wikidata, and you can",
        "read all of it there before we look at the triathlon and biathlon words",
        "that somebody else has already entered in Dagbani for us.",
    ];
    let kept =
        answer(&prompted)?.prompted_in_place_of(&answer(&base)?, range(0, 30 * SECOND)?, OVERLAP);
    assert_eq!(kept, Some(answer(&prompted)?));
    // The same words, whatever the times and the segments they lie in.
    assert!(is_kept(&base, &[&base.join(" ")])?);
    Ok(())
}

/// At the start, in the middle and at the end, the limit is the same.
#[test]
fn seven_words_may_be_missing_and_eight_may_not() -> TestResult {
    assert_eq!(MOST_WORDS_WITHOUT_AN_ANCHOR, 7);
    let (opening, closing) = (words(100, 10), words(200, 10));
    for (missing, kept) in [(7, true), (8, false)] {
        let lost = words(0, missing);
        for (place, base, prompted) in [
            (
                "start",
                vec![lost.as_str(), opening.as_str(), closing.as_str()],
                vec![opening.as_str(), closing.as_str()],
            ),
            (
                "middle",
                vec![opening.as_str(), lost.as_str(), closing.as_str()],
                vec![opening.as_str(), closing.as_str()],
            ),
            (
                "end",
                vec![opening.as_str(), closing.as_str(), lost.as_str()],
                vec![opening.as_str(), closing.as_str()],
            ),
        ] {
            assert_eq!(is_kept(&base, &prompted)?, kept, "{missing} at the {place}");
            // Other words in their place change nothing.
            let other = words(300, 12);
            let replaced: Vec<&str> = base
                .iter()
                .map(|part| if *part == lost { other.as_str() } else { *part })
                .collect();
            assert_eq!(is_kept(&base, &replaced)?, kept, "{missing} at the {place}");
        }
    }
    Ok(())
}

/// Without an anchor the base stands, however few its words: up to seven words
/// may be missing beside speech that both answers have, never all there is.
#[test]
fn an_answer_that_shares_no_speech_with_the_base_never_takes_its_place() -> TestResult {
    assert!(!is_kept(
        &["alpha bravo charlie delta echo"],
        &["one two three four five"]
    )?);
    let seven = "alpha bravo charlie delta echo foxtrot golf";
    assert!(is_kept(
        &[seven],
        &["one two charlie delta echo three four"]
    )?);
    assert!(!is_kept(
        &[seven],
        &["one two charlie delta three four five"]
    )?);
    // Three words are an anchor of their own; two can never be one.
    assert!(is_kept(&["open the page"], &["Open the page."])?);
    assert!(!is_kept(&["open the page"], &["Open the Lexeme page."])?);
    for two in ["thank you", "lexime forms"] {
        assert!(!answer(&[two])?.can_be_improved_by_a_prompt(), "{two}");
        assert!(!is_kept(&[two], &[two])?, "{two}");
        assert!(!is_kept(&[two], &["Lexeme Forms"])?, "{two}");
    }
    Ok(())
}

/// One and two matching words inside a replaced sentence are chance; three are
/// the same speech.
#[test]
fn chance_matches_do_not_split_a_loss() -> TestResult {
    assert_eq!(ANCHOR_WORDS, 3);
    let (opening, closing) = (words(100, 10), words(200, 10));
    let lost = "alpha bravo charlie delta echo foxtrot golf hotel india juliet";
    let base = [opening.as_str(), lost, closing.as_str()];
    for (between, kept) in [
        ("one two three echo four five six", false),
        ("one two three echo foxtrot four five six", false),
        ("bravo one two echo foxtrot three four india", false),
        ("one two three echo foxtrot golf four five six", true),
    ] {
        assert_eq!(
            is_kept(&base, &[opening.as_str(), between, closing.as_str()])?,
            kept,
            "{between}"
        );
    }
    Ok(())
}

/// The base's words elsewhere in the prompted answer do not count: the order is
/// part of the speech. A phrase said twice is matched wherever it fits.
#[test]
fn anchors_keep_the_order_of_the_speech() -> TestResult {
    let (one, two, three) = (words(0, 9), words(100, 9), words(200, 9));
    assert!(!is_kept(&[&one, &two, &three], &[&two, &one, &three])?);
    let refrain = "and then we go on";
    let base = [refrain, one.as_str(), refrain, two.as_str(), refrain];
    assert!(is_kept(&base, &base)?);
    // The first refrain is gone and the later ones are not taken for it twice.
    assert!(is_kept(&base, &[&one, refrain, &two, refrain])?);
    assert!(!is_kept(&base, &[refrain, &two, refrain])?);
    Ok(())
}

#[test]
fn an_answer_without_words_never_takes_a_place_or_gives_one() -> TestResult {
    let speech = words(0, 9);
    assert!(!is_kept(&[&speech], &[])?);
    assert!(!is_kept(&[&speech], &["..."])?);
    // Words that only the prompt brings are more likely invented than heard.
    assert!(!is_kept(&[], &["Lexeme Forms, Lexeme Forms,"])?);
    assert!(!answer(&[])?.can_be_improved_by_a_prompt());
    assert!(!answer(&["..."])?.can_be_improved_by_a_prompt());
    assert!(answer(&[&speech])?.can_be_improved_by_a_prompt());
    Ok(())
}

#[test]
fn a_loop_on_either_side_keeps_the_base() -> TestResult {
    let speech = words(0, 9);
    let looped = [
        speech.as_str(),
        "yeah yeah yeah yeah yeah yeah yeah yeah yeah yeah",
    ];
    assert!(!answer(&looped)?.can_be_improved_by_a_prompt());
    assert!(!is_kept(&looped, &[&speech])?);
    assert!(!is_kept(&[&speech], &looped)?);
    Ok(())
}

/// A gap says that the recogniser wrote words which no segment holds. The
/// prompted answer does not know of it, so in the base's place it would hide it.
#[test]
fn a_recorded_gap_keeps_the_base() -> TestResult {
    let speech = words(0, 9);
    let base = answer(&[&speech])?
        .with_dropped_loop(&[range(20 * SECOND, 24 * SECOND)?], range(0, 60 * SECOND)?)
        .ok_or("the gap was not recorded")?;
    assert!(!base.can_be_improved_by_a_prompt());
    assert_eq!(
        answer(&[&speech])?.prompted_in_place_of(&base, range(0, 30 * SECOND)?, OVERLAP),
        None
    );
    Ok(())
}

#[test]
fn another_language_keeps_the_base() -> TestResult {
    let speech = words(0, 9);
    let base = answer_in("en", &[&speech])?;
    assert!(
        answer_in("tr", &[&speech])?
            .prompted_in_place_of(&base, range(0, 30 * SECOND)?, OVERLAP)
            .is_none()
    );
    assert!(
        answer_in("en", &[&speech])?
            .prompted_in_place_of(&base, range(0, 30 * SECOND)?, OVERLAP)
            .is_some()
    );
    Ok(())
}

/// Between white space this chunk is three "words", so a rule that counted
/// them would take any answer for it. Its letters count, three to a word.
#[test]
fn text_without_spaces_is_compared_by_its_letters() -> TestResult {
    let base = [
        "今日は新しい報告書について説明します",
        "先週すべてが変わったからです",
        "最後に質問の時間があります",
    ];
    let kept = |prompted: &[&str]| -> Built<bool> {
        Ok(answer_in("ja", prompted)?
            .prompted_in_place_of(&answer_in("ja", &base)?, range(0, 30 * SECOND)?, OVERLAP)
            .is_some())
    };
    assert!(kept(&base)?);
    // One name respelt.
    assert!(kept(&[
        "今日は新しいレポートについて説明します",
        base[1],
        base[2]
    ])?);
    assert!(!kept(&["レクシーム"])?);
    assert!(!kept(&[base[2]])?);
    Ok(())
}

/// The letters are aligned one by one. In fixed groups of three, a letter added
/// near the start would shift every group after it, and nothing would match.
#[test]
fn a_letter_added_to_text_without_spaces_does_not_shift_the_rest() -> TestResult {
    let kept = |base: &str, prompted: &str| -> Built<bool> {
        Ok(answer_in("ja", &[prompted])?
            .prompted_in_place_of(&answer_in("ja", &[base])?, range(0, 30 * SECOND)?, OVERLAP)
            .is_some())
    };
    let base = "今日は新しい報告書について皆さんに説明します";
    assert!(kept(
        base,
        "今日はね新しい報告書について皆さんに説明します"
    )?);
    assert!(!kept(base, "明後日まで会議室が使えないのでご注意ください")?);
    // Nine letters are an anchor and eight are not; 21 may be missing, not 22.
    let eight = "新しい報告書につ";
    assert_eq!(eight.chars().count(), 8);
    assert!(!kept(eight, eight)?);
    let anchor = "新しい報告書につい";
    assert!(kept(anchor, anchor)?);
    let lost = "明後日まで会議室が使えないのでご注意くださ";
    assert_eq!(lost.chars().count(), 21);
    assert!(kept(&format!("{lost}{anchor}"), anchor)?);
    assert!(!kept(&format!("{lost}い{anchor}"), anchor)?);
    Ok(())
}

/// The comparison is bounded: an answer longer than any half minute of speech
/// is not compared, and the base stands.
#[test]
fn an_answer_too_long_to_compare_keeps_the_base() -> TestResult {
    let sentences: Vec<String> = (0..4)
        .map(|part| words(part * MAX_COMPARED_WORDS / 4, MAX_COMPARED_WORDS / 4))
        .collect();
    let mut longest: Vec<&str> = sentences.iter().map(String::as_str).collect();
    assert!(is_kept(&longest, &longest)?);
    longest.push("more");
    assert!(!is_kept(&longest, &longest)?);
    Ok(())
}

/// The chunk of `window` in a recording of 80 s, answered with one segment for
/// each `(start, end, words)`, in milliseconds from the window's start.
fn timed(window: (u64, u64), segments: &[(u64, u64, &str)]) -> Built<ValidatedChunk> {
    let index = u32::try_from(window.0 / 25)?;
    let window = (window.0 * SECOND, window.1 * SECOND);
    let segments = segments
        .iter()
        .map(|(start, end, words)| provider_segment(*start, *end, words))
        .collect::<Built<Vec<ProviderSegment>>>()?;
    Ok(validate_chunk_output(
        &chunk(index, window.0, window.1)?,
        range(window.0, window.1)?,
        range(0, 80 * SECOND)?,
        output(segments),
    )?)
}

/// Whether the prompted answer takes the base's place in the recording of 80 s.
fn is_kept_in_the_recording(base: &ValidatedChunk, prompted: ValidatedChunk) -> Built<bool> {
    Ok(prompted
        .prompted_in_place_of(base, range(0, 80 * SECOND)?, OVERLAP)
        .is_some())
}

/// The first chunk's words end at 24.8 s, before the overlap. With the same
/// words the prompted answer runs on to 29.9 s, and the merge would give it the
/// time in which only the second chunk wrote words: all of them would go,
/// though neither chunk lacks one.
#[test]
fn new_time_at_a_seam_keeps_the_base_and_the_neighbours_words() -> TestResult {
    let (early, late, only_there) = (words(0, 40), words(100, 12), words(200, 10));
    let first = |end| timed((0, 30), &[(0, 18_000, &early), (18_000, end, &late)]);
    let second = timed(
        (25, 55),
        &[(0, 4_000, &only_there), (4_000, 29_000, "after")],
    )?;
    let there = |first: ValidatedChunk| {
        merge_chunks(&[first.into_parts().0, second.clone().into_parts().0])
            .segments
            .iter()
            .any(|kept| kept.segment.text().text() == only_there)
    };
    let base = first(24_800)?;
    assert!(there(base.clone()));
    assert!(!there(first(29_900)?));
    assert!(!is_kept_in_the_recording(&base, first(29_900)?)?);
    // Up to the merge's own tolerance the neighbour's words stand.
    assert!(is_kept_in_the_recording(&base, first(25_500)?)?);
    assert!(!is_kept_in_the_recording(&base, first(25_501)?)?);
    assert!(there(first(25_500)?));
    Ok(())
}

#[test]
fn the_same_time_at_a_seam_is_accepted_and_so_is_new_time_away_from_one() -> TestResult {
    let (one, two) = (words(0, 12), words(100, 12));
    let both = format!("{one} {two}");
    let base = timed((25, 55), &[(1_000, 10_000, &one), (14_000, 28_000, &two)])?;
    // One segment instead of two: the pause from 10 to 14 s is far from a seam.
    let coarser = timed((25, 55), &[(1_000, 28_000, &both)])?;
    assert!(is_kept_in_the_recording(&base, coarser)?);
    // The first five seconds are a seam as well as the last five.
    let earlier = timed((25, 55), &[(0, 10_000, &one), (14_000, 28_000, &two)])?;
    assert!(!is_kept_in_the_recording(&base, earlier)?);
    let later = timed((25, 55), &[(1_000, 10_000, &one), (14_000, 29_000, &two)])?;
    assert!(!is_kept_in_the_recording(&base, later)?);
    Ok(())
}

/// At the recording's own edges no other chunk hears the time.
#[test]
fn the_edges_of_the_recording_are_not_seams() -> TestResult {
    let speech = words(0, 12);
    let at = |window, start, end| timed(window, &[(start, end, &speech)]);
    assert!(is_kept_in_the_recording(
        &at((0, 30), 3_000, 20_000)?,
        at((0, 30), 0, 20_000)?
    )?);
    assert!(is_kept_in_the_recording(
        &at((50, 80), 10_000, 26_000)?,
        at((50, 80), 10_000, 30_000)?
    )?);
    // The other edge of each is one.
    assert!(!is_kept_in_the_recording(
        &at((0, 30), 3_000, 20_000)?,
        at((0, 30), 3_000, 30_000)?
    )?);
    assert!(!is_kept_in_the_recording(
        &at((50, 80), 10_000, 26_000)?,
        at((50, 80), 0, 26_000)?
    )?);
    Ok(())
}
