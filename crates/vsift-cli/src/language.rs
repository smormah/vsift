//! `--language`, the language a person says a recording is in (story Q23).
//!
//! Read as plain text and checked here, after the parser, for the reason
//! `--terms` is: the refusal is this command's own `INVALID_ARGUMENT` in fixed
//! prose, and never repeats what was typed.

use vsift::{FailureCode, LanguageChoice};

use crate::CommandFailure;

/// What a refused code is answered with.
const LANGUAGE_REMEDIATION: &str = "The language was refused: give one of the speech recognizer's codes in small letters, mostly the two letters of ISO 639-1, such as --language en, de, fr or tr, or auto to let it find the language itself. Leave --language out when the recording is in more than one language.";

/// The choice `--language` makes, or [`LanguageChoice::Unsaid`] when the
/// option was not given.
///
/// # Errors
///
/// `INVALID_ARGUMENT` for a code the recognizer does not have.
pub(crate) fn parse_language(code: Option<&str>) -> Result<LanguageChoice, CommandFailure> {
    code.map_or(Ok(LanguageChoice::Unsaid), |code| {
        LanguageChoice::parse(code).ok_or_else(|| {
            CommandFailure::with_remediation(
                FailureCode::InvalidArgument,
                LANGUAGE_REMEDIATION.to_owned(),
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use vsift::{LanguageChoice, SpokenLanguage};

    use super::parse_language;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn no_option_says_nothing_and_a_code_or_auto_is_a_choice() -> TestResult {
        assert_eq!(
            parse_language(None).map_err(|_| "refused")?,
            LanguageChoice::Unsaid
        );
        assert_eq!(
            parse_language(Some("auto")).map_err(|_| "refused")?,
            LanguageChoice::Detected
        );
        assert_eq!(
            parse_language(Some("en")).map_err(|_| "refused")?,
            LanguageChoice::Given(SpokenLanguage::ENGLISH)
        );
        Ok(())
    }

    /// Anything else is refused, and the refusal never repeats it.
    #[test]
    fn another_word_is_refused_and_never_repeated() -> TestResult {
        for wrong in ["", "EN", "english", "xx", "en-GB", "-l"] {
            let failure = parse_language(Some(wrong)).err().ok_or("accepted")?;
            let summary = failure.summary().ok_or("no remediation")?;
            assert!(summary.contains("--language en"), "{summary}");
        }
        let failure = parse_language(Some("qwertyuiop")).err().ok_or("accepted")?;
        assert!(
            !failure
                .summary()
                .ok_or("no remediation")?
                .contains("qwerty")
        );
        Ok(())
    }
}
