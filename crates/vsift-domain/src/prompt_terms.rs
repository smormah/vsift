//! The person's terms for the speech prompt (ADR 0040), and the reading rule
//! that flags what the prompt may have written.
//!
//! A person who knows the names in a recording can give them as terms; the
//! recogniser is prompted with them, so their spellings become likelier. The
//! same prompt can make the recogniser write a term nobody said, most of all
//! over noise with no speech in it (ADR 0040, the measurement of 2026-12-16).
//! So the terms are a bounded, validated value, recorded with the run that
//! used them, and every segment that holds one of them, or is made mostly of
//! their words, is **flagged** when it is read.
//!
//! **The flags never change a word.** No segment is removed, shortened or
//! altered: a flag tells a reader, and a search hit, that the words may come
//! from the prompt rather than from the audio. Like the repetition flag, they
//! are computed when a transcript is read and never stored.

use std::{collections::BTreeSet, fmt};

use crate::search::normalise_search_text;

/// Most terms one prompt may hold.
pub const MAX_PROMPT_TERMS: usize = 32;

/// Most bytes of UTF-8 one term may hold.
pub const MAX_PROMPT_TERM_BYTES: usize = 64;

/// Most bytes of UTF-8 the whole prompt (the terms joined by
/// [`PROMPT_SEPARATOR`]) may hold.
///
/// Why 200. whisper.cpp v1.9.5 keeps only the last 223 tokens of a prompt and
/// cuts its start silently. Its tokenizer takes the longest vocabulary entry
/// at each position and every single byte is a vocabulary entry, so a prompt
/// never has more tokens than bytes: 200 bytes always fits whole, without the
/// model to count with (ADR 0040, section 2).
pub const MAX_PROMPT_BYTES: usize = 200;

/// What joins the terms into the prompt, and what separates them in a list.
pub const PROMPT_SEPARATOR: &str = ", ";

/// Fewest normalised words a segment needs before the echo rule applies.
pub const PROMPT_ECHO_MIN_WORDS: usize = 2;

/// Share of a segment's normalised words, in percent, that must be words of
/// the terms for the echo rule to flag it.
///
/// Why 80. It is the rule the measurement used: over noise with no speech,
/// every one of the 32 terms the prompt made up lay in a segment at or above
/// it, and ordinary sentences that merely contain a term stay below it.
pub const PROMPT_ECHO_PERCENT: usize = 80;

/// The person's terms, validated and normalised: the only way terms reach a
/// recogniser.
///
/// Each term is trimmed, 1 to [`MAX_PROMPT_TERM_BYTES`] bytes, holds a letter
/// or a digit and holds no control character and no comma. A term whose
/// normalised words repeat an earlier one's is dropped, so the person's order
/// is kept and no term is said twice. There is at least one term, at most
/// [`MAX_PROMPT_TERMS`], and the prompt is at most [`MAX_PROMPT_BYTES`].
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct PromptTerms(Vec<String>);

impl PromptTerms {
    /// Parses a list of terms separated by commas, as `--terms` takes it.
    ///
    /// # Errors
    ///
    /// Returns [`PromptTermsError`] for the first rule the list breaks.
    pub fn parse_list(list: &str) -> Result<Self, PromptTermsError> {
        if list.chars().any(char::is_control) {
            return Err(PromptTermsError::ControlCharacter);
        }
        Self::build(list.split(','), false)
    }

    /// Validates terms given one by one, as a request or a tool argument
    /// gives them. A term holding a comma is refused, because the prompt and
    /// the list form both separate terms with commas.
    ///
    /// # Errors
    ///
    /// Returns [`PromptTermsError`] for the first rule the terms break.
    pub fn from_terms<I, S>(terms: I) -> Result<Self, PromptTermsError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let terms: Vec<S> = terms.into_iter().collect();
        if terms.iter().any(|term| term.as_ref().contains(',')) {
            return Err(PromptTermsError::Comma);
        }
        Self::build(terms.iter().map(AsRef::as_ref), true)
    }

    fn build<'a>(
        pieces: impl Iterator<Item = &'a str>,
        each_required: bool,
    ) -> Result<Self, PromptTermsError> {
        let mut terms: Vec<String> = Vec::new();
        let mut seen: BTreeSet<String> = BTreeSet::new();
        for piece in pieces {
            let term = piece.trim();
            if term.is_empty() {
                if each_required {
                    return Err(PromptTermsError::EmptyTerm);
                }
                continue;
            }
            if term.chars().any(char::is_control) {
                return Err(PromptTermsError::ControlCharacter);
            }
            if term.len() > MAX_PROMPT_TERM_BYTES {
                return Err(PromptTermsError::TermTooLong);
            }
            let words = normalise_search_text(term);
            if words.is_empty() {
                return Err(PromptTermsError::NoLetterOrDigit);
            }
            if seen.insert(words.concat()) {
                terms.push(term.to_owned());
            }
        }
        if terms.is_empty() {
            return Err(PromptTermsError::Empty);
        }
        if terms.len() > MAX_PROMPT_TERMS {
            return Err(PromptTermsError::TooManyTerms);
        }
        let joined = terms.join(PROMPT_SEPARATOR);
        if joined.len() > MAX_PROMPT_BYTES {
            return Err(PromptTermsError::PromptTooLong);
        }
        Ok(Self(terms))
    }

    /// The terms, in the person's order.
    #[must_use]
    pub fn terms(&self) -> &[String] {
        &self.0
    }

    /// How many terms there are.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Always false: a value holds at least one term.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The prompt the recogniser is given: the terms joined by
    /// [`PROMPT_SEPARATOR`]. At most [`MAX_PROMPT_BYTES`] bytes.
    #[must_use]
    pub fn prompt(&self) -> String {
        self.0.join(PROMPT_SEPARATOR)
    }

    /// Which of the flags apply to a segment with `text`, under these terms.
    #[must_use]
    pub fn flags_for(&self, text: &str) -> PromptFlags {
        let words = normalise_search_text(text);
        let targets: Vec<String> = self
            .0
            .iter()
            .map(|term| normalise_search_text(term).concat())
            .collect();
        let holds_term = targets.iter().any(|target| holds(&words, target));
        let vocabulary: BTreeSet<String> = self
            .0
            .iter()
            .flat_map(|term| normalise_search_text(term))
            .collect();
        let echo = words.len() >= PROMPT_ECHO_MIN_WORDS && {
            let inside = words
                .iter()
                .filter(|word| vocabulary.contains(word.as_str()))
                .count();
            inside.saturating_mul(100) >= words.len().saturating_mul(PROMPT_ECHO_PERCENT)
        };
        PromptFlags { holds_term, echo }
    }
}

/// Whether a run of consecutive `words`, joined without spaces, equals
/// `target` (the matching rule of the T-04 term scoring: "watch list" holds
/// "watchlist").
fn holds(words: &[String], target: &str) -> bool {
    if target.is_empty() {
        return false;
    }
    (0..words.len()).any(|start| {
        let mut joined = String::new();
        for word in &words[start..] {
            joined.push_str(word);
            if joined.len() >= target.len() {
                return joined == target;
            }
        }
        false
    })
}

/// Why a list of terms was refused. The remediation names the rule and the
/// counts, never a term.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PromptTermsError {
    /// No term was given.
    Empty,
    /// A term given on its own is empty after trimming.
    EmptyTerm,
    /// A term has no letter or digit.
    NoLetterOrDigit,
    /// A term holds a control character (a line break, a terminal escape).
    ControlCharacter,
    /// A term given on its own holds a comma.
    Comma,
    /// A term is longer than [`MAX_PROMPT_TERM_BYTES`].
    TermTooLong,
    /// There are more than [`MAX_PROMPT_TERMS`] terms.
    TooManyTerms,
    /// The prompt is longer than [`MAX_PROMPT_BYTES`].
    PromptTooLong,
}

impl PromptTermsError {
    /// Every refusal, in declaration order.
    pub const ALL: [Self; 8] = [
        Self::Empty,
        Self::EmptyTerm,
        Self::NoLetterOrDigit,
        Self::ControlCharacter,
        Self::Comma,
        Self::TermTooLong,
        Self::TooManyTerms,
        Self::PromptTooLong,
    ];

    /// Stable reason identifier used in public remediation.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Empty => "no_terms",
            Self::EmptyTerm => "empty_term",
            Self::NoLetterOrDigit => "term_without_letter_or_digit",
            Self::ControlCharacter => "control_character",
            Self::Comma => "comma_in_term",
            Self::TermTooLong => "term_too_long",
            Self::TooManyTerms => "too_many_terms",
            Self::PromptTooLong => "prompt_too_long",
        }
    }
}

impl fmt::Display for PromptTermsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::Empty => "no term was given",
            Self::EmptyTerm => "a term is empty",
            Self::NoLetterOrDigit => "a term has no letter or digit",
            Self::ControlCharacter => "a term holds a control character",
            Self::Comma => "a term holds a comma, which separates terms",
            Self::TermTooLong => "a term is longer than 64 bytes",
            Self::TooManyTerms => "there are more than 32 terms",
            Self::PromptTooLong => {
                "the terms joined by a comma and a space are longer than 200 bytes"
            }
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for PromptTermsError {}

/// Which reading-rule flags of ADR 0040 a segment carries.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub struct PromptFlags {
    holds_term: bool,
    echo: bool,
}

/// One flag of [`PromptFlags`], by its public name.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum PromptFlag {
    /// The segment's words hold one of its run's terms.
    HoldsPromptedTerm,
    /// The segment has at least [`PROMPT_ECHO_MIN_WORDS`] words and at least
    /// [`PROMPT_ECHO_PERCENT`] percent of them are words of its run's terms.
    PromptEcho,
}

impl PromptFlag {
    /// The flag's identifier in public output.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::HoldsPromptedTerm => "holds_prompted_term",
            Self::PromptEcho => "prompt_echo",
        }
    }
}

impl PromptFlags {
    /// No flag.
    pub const NONE: Self = Self {
        holds_term: false,
        echo: false,
    };

    /// Whether any flag applies.
    #[must_use]
    pub const fn any(self) -> bool {
        self.holds_term || self.echo
    }

    /// Whether the segment holds one of its run's terms.
    #[must_use]
    pub const fn holds_term(self) -> bool {
        self.holds_term
    }

    /// Whether the segment is made mostly of its run's terms' words.
    #[must_use]
    pub const fn echo(self) -> bool {
        self.echo
    }

    /// The flags that apply, in a fixed order.
    #[must_use]
    pub fn flags(self) -> Vec<PromptFlag> {
        let mut flags = Vec::new();
        if self.holds_term {
            flags.push(PromptFlag::HoldsPromptedTerm);
        }
        if self.echo {
            flags.push(PromptFlag::PromptEcho);
        }
        flags
    }
}

#[cfg(test)]
mod tests;
