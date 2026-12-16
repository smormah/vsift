//! `--terms`, the person's terms for the recogniser's prompt (ADR 0040).
//!
//! The option is read as plain text and checked here, after the parser, so a
//! refusal is this command's own `INVALID_ARGUMENT` with fixed prose: it names
//! the rule that was broken and the bound, never a term. The parser's own
//! messages quote the value they reject, and the terms are the person's data.

use vsift::{
    FailureCode, MAX_PROMPT_BYTES, MAX_PROMPT_TERM_BYTES, MAX_PROMPT_TERMS, PromptTerms,
    PromptTermsError,
};

use crate::CommandFailure;

/// The terms of `--terms`, or `None` when the option was not given.
///
/// # Errors
///
/// `INVALID_ARGUMENT` with a remediation naming the rule the list broke.
pub(crate) fn parse_terms(list: Option<&str>) -> Result<Option<PromptTerms>, CommandFailure> {
    list.map(PromptTerms::parse_list)
        .transpose()
        .map_err(terms_failure)
}

/// The failure for a list of terms the domain refused.
pub(crate) fn terms_failure(error: PromptTermsError) -> CommandFailure {
    CommandFailure::with_remediation(FailureCode::InvalidArgument, terms_remediation(error))
}

/// Fixed prose for each reason a list is refused (`--terms`, and MCP's
/// `terms`): the reason's identifier and the rule, never the list's content.
pub(crate) fn terms_remediation(error: PromptTermsError) -> String {
    let rule = match error {
        PromptTermsError::Empty => "Give at least one term".to_owned(),
        PromptTermsError::EmptyTerm => "Leave no term empty".to_owned(),
        PromptTermsError::NoLetterOrDigit => "Give each term a letter or a digit".to_owned(),
        PromptTermsError::ControlCharacter => {
            "Leave control characters, such as line breaks and tabs, out of the terms".to_owned()
        }
        PromptTermsError::Comma => "Leave commas out of each term".to_owned(),
        PromptTermsError::TermTooLong => {
            format!("Keep each term within {MAX_PROMPT_TERM_BYTES} bytes")
        }
        PromptTermsError::TooManyTerms => format!("Give at most {MAX_PROMPT_TERMS} terms"),
        PromptTermsError::PromptTooLong => format!(
            "Keep the terms within {MAX_PROMPT_BYTES} bytes in all, joined by a comma and a space"
        ),
    };
    format!(
        "The terms were refused ({}). {rule}: separate terms with commas, such as --terms \"Lexeme Forms, Wikidata, SQL\", and quote the list.",
        error.identifier()
    )
}

#[cfg(test)]
mod tests {
    use vsift::PromptTermsError;

    use super::{parse_terms, terms_remediation};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn no_option_is_no_terms_and_a_list_is_parsed() -> TestResult {
        assert_eq!(parse_terms(None).map_err(|_| "refused")?, None);
        let terms = parse_terms(Some(" Lexeme Forms , SQL ")).map_err(|_| "refused")?;
        assert_eq!(
            terms.as_ref().map(vsift::PromptTerms::terms),
            Some(["Lexeme Forms".to_owned(), "SQL".to_owned()].as_slice())
        );
        Ok(())
    }

    /// A refusal names its reason and never repeats the list.
    #[test]
    fn a_refusal_names_its_reason_and_never_the_terms() -> TestResult {
        for error in PromptTermsError::ALL {
            let text = terms_remediation(error);
            assert!(text.contains(error.identifier()), "{text}");
        }
        let secret = "Projectsecretname";
        let long = secret.repeat(5);
        let failure = parse_terms(Some(&long)).err().ok_or("accepted")?;
        let summary = failure.summary().ok_or("no remediation")?;
        assert!(!summary.contains(secret), "{summary}");
        assert!(summary.contains("term_too_long"), "{summary}");
        Ok(())
    }
}
