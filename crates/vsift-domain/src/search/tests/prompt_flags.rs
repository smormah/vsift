//! The read-time flags of ADR 0040: a segment of a run prompted with the
//! person's terms is marked when it holds one of them or reads like the prompt
//! itself; a run without terms marks nothing.

use super::TestResult;
use super::repetition::{each_second, recognised_by, whole_run};
use crate::{PromptFlag, PromptFlags, PromptTerms, SearchCoverage, TranscriptSegment};

fn flags_by_ordinal(
    revision: &crate::TranscriptRevision,
    coverage: &SearchCoverage,
) -> Vec<(u32, Vec<PromptFlag>)> {
    revision
        .segments()
        .iter()
        .map(|segment: &TranscriptSegment| {
            (segment.ordinal(), coverage.prompt_flags(segment).flags())
        })
        .collect()
}

const TEXTS: [&str; 4] = [
    "We opened the watch list before lunch.",
    "Then we went through the figures together.",
    "Lexeme Forms, SQL, watch list.",
    "Nothing else came up.",
];

/// Without terms the run is read as it always was: no segment is marked.
#[test]
fn a_run_without_terms_marks_nothing() -> TestResult {
    let revision = recognised_by(whole_run()?, &each_second(1, &TEXTS))?;
    let coverage = SearchCoverage::of(&revision, None);
    assert!(!coverage.any_prompt_flags());
    for segment in revision.segments() {
        assert_eq!(coverage.prompt_flags(segment), PromptFlags::NONE);
    }
    Ok(())
}

/// A prompted run marks the segment that holds a term, and the segment that
/// is mostly the prompt's own words as an echo too; ordinary speech is left
/// alone.
#[test]
fn a_prompted_run_marks_terms_and_echoes() -> TestResult {
    let terms = PromptTerms::parse_list("Lexeme Forms, SQL, watch list")?;
    let run = whole_run()?.with_prompt_terms(Some(terms));
    let revision = recognised_by(run, &each_second(1, &TEXTS))?;
    let coverage = SearchCoverage::of(&revision, None);
    assert!(coverage.any_prompt_flags());
    assert_eq!(
        flags_by_ordinal(&revision, &coverage),
        [
            (1, vec![PromptFlag::HoldsPromptedTerm]),
            (2, Vec::new()),
            (
                3,
                vec![PromptFlag::HoldsPromptedTerm, PromptFlag::PromptEcho]
            ),
            (4, Vec::new()),
        ]
    );
    Ok(())
}

/// The flags are read, never stored: the same revision read without its
/// run's terms would carry none, and the coverage of the read is unchanged.
#[test]
fn the_flags_change_nothing_else_about_the_read() -> TestResult {
    let terms = PromptTerms::parse_list("Lexeme Forms, SQL, watch list")?;
    let prompted = recognised_by(
        whole_run()?.with_prompt_terms(Some(terms)),
        &each_second(1, &TEXTS),
    )?;
    let plain = recognised_by(whole_run()?, &each_second(1, &TEXTS))?;
    let prompted_coverage = SearchCoverage::of(&prompted, None);
    let plain_coverage = SearchCoverage::of(&plain, None);
    assert_eq!(
        prompted_coverage.transcribed(),
        plain_coverage.transcribed()
    );
    assert_eq!(
        prompted_coverage.is_complete(),
        plain_coverage.is_complete()
    );
    assert_eq!(
        prompted_coverage.repetition_suspected(),
        plain_coverage.repetition_suspected()
    );
    Ok(())
}
