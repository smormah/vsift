//! The terms' bounds and normalisation, and the two flag rules (ADR 0040).

use super::{
    MAX_PROMPT_BYTES, MAX_PROMPT_TERM_BYTES, MAX_PROMPT_TERMS, PromptFlag, PromptFlags,
    PromptTerms, PromptTermsError,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn a_list_is_split_on_commas_trimmed_and_kept_in_order() -> TestResult {
    let terms = PromptTerms::parse_list(" Lexeme Forms ,Wikidata,, SQL ,")?;
    assert_eq!(terms.terms(), ["Lexeme Forms", "Wikidata", "SQL"]);
    assert_eq!(terms.prompt(), "Lexeme Forms, Wikidata, SQL");
    assert_eq!(terms.len(), 3);
    assert!(!terms.is_empty());
    Ok(())
}

#[test]
fn a_repeated_term_is_dropped_by_its_normalised_words() -> TestResult {
    let terms = PromptTerms::parse_list("Watch list, watchlist, WATCH-LIST, SQL, sql")?;
    assert_eq!(terms.terms(), ["Watch list", "SQL"]);
    Ok(())
}

#[test]
fn terms_given_one_by_one_are_the_same_value_as_the_list() -> TestResult {
    assert_eq!(
        PromptTerms::from_terms(["Lexeme Forms", " Wikidata "])?,
        PromptTerms::parse_list("Lexeme Forms, Wikidata")?
    );
    Ok(())
}

#[test]
fn a_term_that_starts_with_a_hyphen_is_kept_as_given() -> TestResult {
    let terms = PromptTerms::parse_list("-dev, --help")?;
    assert_eq!(terms.prompt(), "-dev, --help");
    Ok(())
}

#[test]
fn every_rule_is_refused_with_its_own_reason() {
    let too_many = (0..=MAX_PROMPT_TERMS)
        .map(|index| format!("t{index}"))
        .collect::<Vec<_>>()
        .join(",");
    let long_term = "a".repeat(MAX_PROMPT_TERM_BYTES + 1);
    let long_prompt = (0..8)
        .map(|index| format!("{index}{}", "b".repeat(30)))
        .collect::<Vec<_>>()
        .join(",");
    let cases = [
        (PromptTerms::parse_list(""), PromptTermsError::Empty),
        (PromptTerms::parse_list(" , ,"), PromptTermsError::Empty),
        (
            PromptTerms::parse_list("ok, --"),
            PromptTermsError::NoLetterOrDigit,
        ),
        (
            PromptTerms::parse_list("a\nb"),
            PromptTermsError::ControlCharacter,
        ),
        (
            PromptTerms::parse_list("a\u{1b}[31m"),
            PromptTermsError::ControlCharacter,
        ),
        (
            PromptTerms::parse_list(&long_term),
            PromptTermsError::TermTooLong,
        ),
        (
            PromptTerms::parse_list(&too_many),
            PromptTermsError::TooManyTerms,
        ),
        (
            PromptTerms::parse_list(&long_prompt),
            PromptTermsError::PromptTooLong,
        ),
        (PromptTerms::from_terms(["a, b"]), PromptTermsError::Comma),
        (
            PromptTerms::from_terms(["a", " "]),
            PromptTermsError::EmptyTerm,
        ),
        (
            PromptTerms::from_terms(Vec::<String>::new()),
            PromptTermsError::Empty,
        ),
    ];
    for (result, expected) in cases {
        assert_eq!(result, Err(expected));
    }
}

#[test]
fn the_bounds_are_inclusive() -> TestResult {
    let exactly = (0..MAX_PROMPT_TERMS)
        .map(|index| format!("t{index}"))
        .collect::<Vec<_>>()
        .join(",");
    assert_eq!(PromptTerms::parse_list(&exactly)?.len(), MAX_PROMPT_TERMS);
    let term = "a".repeat(MAX_PROMPT_TERM_BYTES);
    assert_eq!(PromptTerms::parse_list(&term)?.prompt(), term);
    // Three 64-byte terms and one of 2 bytes: 64 * 3 + 2 + 3 separators of 2 bytes = 200.
    let prompt = format!(
        "1{a},2{a},3{a},zz",
        a = "c".repeat(MAX_PROMPT_TERM_BYTES - 1)
    );
    let terms = PromptTerms::parse_list(&prompt)?;
    assert_eq!(terms.prompt().len(), MAX_PROMPT_BYTES);
    Ok(())
}

#[test]
fn the_identifiers_are_distinct_and_the_messages_never_need_a_term() {
    let identifiers: std::collections::BTreeSet<&str> = PromptTermsError::ALL
        .iter()
        .map(|error| error.identifier())
        .collect();
    assert_eq!(identifiers.len(), PromptTermsError::ALL.len());
    for error in PromptTermsError::ALL {
        assert_ne!(error.to_string(), "");
    }
}

#[test]
fn a_segment_holding_a_term_is_flagged_whatever_its_spacing() -> TestResult {
    let terms = PromptTerms::parse_list("Lexeme Forms, watchlist")?;
    let flags = terms.flags_for("Then we open the lexeme forms tool and save it.");
    assert!(flags.holds_term());
    assert!(!flags.echo());
    assert_eq!(flags.flags(), [PromptFlag::HoldsPromptedTerm]);
    assert!(terms.flags_for("Add it to your watch list.").holds_term());
    assert!(
        !terms
            .flags_for("We watch the list of lexemes.")
            .holds_term()
    );
    Ok(())
}

#[test]
fn a_segment_made_mostly_of_prompt_words_is_an_echo() -> TestResult {
    let terms = PromptTerms::parse_list("Arvee Board, Kaydence Pay, Veeyo Mail")?;
    let echo = terms.flags_for("Arvee Board. Kaydence Pay, Veeyo mail.");
    assert!(echo.echo());
    assert!(echo.holds_term());
    assert_eq!(
        echo.flags(),
        [PromptFlag::HoldsPromptedTerm, PromptFlag::PromptEcho]
    );
    // Four of five words are prompt words: exactly 80 percent.
    assert!(terms.flags_for("board pay mail arvee today").echo());
    // Three of five: below.
    assert!(!terms.flags_for("board pay mail on monday").echo());
    // One word is never an echo, even a prompt word.
    assert!(!terms.flags_for("Board.").echo());
    Ok(())
}

#[test]
fn ordinary_speech_carries_no_flag() -> TestResult {
    let terms = PromptTerms::parse_list("Lexeme Forms, Wikidata")?;
    let flags = terms.flags_for("Everyone on the team reads the release notes on Monday.");
    assert_eq!(flags, PromptFlags::NONE);
    assert!(!flags.any());
    assert_eq!(flags.flags(), Vec::<PromptFlag>::new());
    Ok(())
}

#[test]
fn the_flag_identifiers_are_the_public_names() {
    assert_eq!(
        PromptFlag::HoldsPromptedTerm.identifier(),
        "holds_prompted_term"
    );
    assert_eq!(PromptFlag::PromptEcho.identifier(), "prompt_echo");
}
