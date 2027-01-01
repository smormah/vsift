//! One language for a run, and what happens to a chunk heard as another
//! (decoding profile `r0-v3`, story Q23, #539).
//!
//! The recogniser names the language of each 30-second chunk by itself. On
//! accented speech it is sometimes wrong, and then it writes that chunk in the
//! language it named: on RM03 it wrote Turkish over English speech, with
//! nothing to tell a reader. So every chunk is first decoded as before, and
//! then **judged** against the language of the run:
//!
//! - **The run's language** is the one a person gave, or else the one most
//!   chunks were heard as ([`RunLanguage`] says which chunks count).
//! - **A chunk heard as another language is decoded again in the run's**, when
//!   a person gave it, or when the recogniser was unsure
//!   ([`LANGUAGE_UNSURE_BELOW`]). The new answer replaces the first unless it
//!   loops ([`ValidatedChunk::in_place_of`]).
//! - **What the run made of a chunk's language is recorded once**
//!   ([`ChunkLanguage`]) and read from there. A reader is told to listen when
//!   the language is in doubt ([`LanguageReading::Suspected`]).
//!
//! **Nothing published is ever rewritten** (ADR 0033). A chunk is judged from
//! the chunks before it and, for the first ones, from the first
//! [`LANGUAGE_JUDGED_AFTER_CHUNKS`]; no later chunk changes the verdict on it.
//! Text of those first chunks that cannot change may be published before the
//! verdict, which can then only add a flag, never take one back.
//!
//! The rules read only what each chunk's **first** answer said, never an answer
//! that was decoded again, so a resumed run, which reads the first answers from
//! its checkpoints, reaches the same verdicts.

use std::fmt;

use super::{
    ChunkLoops, ValidatedChunk,
    loop_retry::{only_in_the_first, spoken_spans},
    normalized_words,
};
use crate::{
    LanguageTag, TimeRange, TranscriptProvenance, TranscriptRevision,
    spans::{merged, span, to_ranges},
};

/// Fewest words of a chunk's first answer for the chunk to have a say in the
/// run's language, and to be decoded again because of that language.
///
/// Why 10. It is the least the word rule below was measured on, and it keeps
/// out the one or two words the recogniser makes up over music or noise: a
/// recording that opens with music would otherwise get its language from them.
/// It holds for a language a person gave too: asked for English over five
/// clips of noise, `base` wrote 6 words where it wrote 3 by itself, and 3 again
/// with this minimum (measured on 2026-12-22, story Q23).
///
/// Chinese, Japanese, Thai and other text written without spaces is counted by
/// its letters instead, three to a word.
pub const LANGUAGE_MIN_WORDS: usize = 10;

/// Letters of a script written without spaces that count as one word, for the
/// rules about a run's language and for the words a prompted answer may lack
/// ([`super::MOST_WORDS_WITHOUT_AN_ANCHOR`]) only. White space would make half a minute of
/// such speech a handful of words, too few to have a say.
///
/// Why 3. It is a cautious choice, not a measurement (known limit L-314): a
/// chunk then needs 30 letters, a few seconds of speech, and the phrases the
/// recogniser makes up over noise are shorter.
pub(super) const LETTERS_PER_UNSPACED_WORD: usize = 3;

/// Fewest chunks heard as one language for it to be the run's; it also needs
/// more than half of the chunks that count.
pub const LANGUAGE_MIN_VOTES: usize = 3;

/// The chunks that are heard before the first one is judged. Every later chunk
/// is judged as soon as it is heard.
pub const LANGUAGE_JUDGED_AFTER_CHUNKS: usize = 4;

/// Below this probability the recogniser was unsure of the language it named,
/// so a chunk heard as another language than the run's is decoded again.
///
/// Why 0.70. Measured on RM01, RM03, RM06 and RM11 on 2026-12-18: the chunks
/// heard wrongly were at 0.539, 0.574 and 0.586, RM03's other chunks at 0.634
/// and above, and clean English at 0.95 and above. It is a small set, with one
/// recording's wrong chunks (known limit L-314).
pub const LANGUAGE_UNSURE_BELOW: DetectionProbability = DetectionProbability(700_000);

/// The languages whisper.cpp v1.9.5 can be asked for, by its own codes.
const SPOKEN: [&str; 100] = [
    "en", "zh", "de", "es", "ru", "ko", "fr", "ja", "pt", "tr", "pl", "ca", "nl", "ar", "sv", "it",
    "id", "hi", "fi", "vi", "he", "uk", "el", "ms", "cs", "ro", "da", "hu", "ta", "no", "th", "ur",
    "hr", "bg", "lt", "la", "mi", "ml", "cy", "sk", "te", "fa", "lv", "bn", "sr", "az", "sl", "kn",
    "et", "mk", "br", "eu", "is", "hy", "ne", "mn", "bs", "kk", "sq", "sw", "gl", "mr", "pa", "si",
    "km", "sn", "yo", "so", "af", "oc", "ka", "be", "tg", "sd", "gu", "am", "yi", "lo", "uz", "fo",
    "ht", "ps", "tk", "nn", "mt", "sa", "lb", "my", "bo", "tl", "mg", "as", "tt", "haw", "ln",
    "ha", "ba", "jw", "su", "yue",
];

/// A language the recogniser can be asked for: one of a closed table, so
/// nothing a person or a tool wrote reaches the recogniser's arguments.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct SpokenLanguage(&'static str);

impl SpokenLanguage {
    /// English.
    pub const ENGLISH: Self = Self("en");

    /// The language `code` names, in the recogniser's own lower-case codes, or
    /// `None` when it is not one of them.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        SPOKEN.into_iter().find(|known| *known == code).map(Self)
    }

    /// The recogniser's code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        self.0
    }

    /// Every language, in the recogniser's order.
    pub fn all() -> impl Iterator<Item = Self> {
        SPOKEN.into_iter().map(Self)
    }

    /// The language `tag` names, as a chunk's answer does
    /// ([`crate::ValidatedChunk::language`]); `None` for one the recogniser
    /// cannot be told.
    #[must_use]
    pub fn of_tag(tag: &LanguageTag) -> Option<Self> {
        Self::parse(tag.as_str())
    }
}

impl fmt::Display for SpokenLanguage {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}

/// What a person said about a recording's language when they asked for a
/// transcription.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub enum LanguageChoice {
    /// Nothing: a language a person gave earlier for the revision this one
    /// supersedes still holds, and otherwise the run finds its own. Only a
    /// language that was *given* carries over, never one that was heard:
    /// hearing is what a run can get wrong.
    #[default]
    Unsaid,
    /// The run finds its own, whatever was given before (`auto`).
    Detected,
    /// This one.
    Given(SpokenLanguage),
}

impl LanguageChoice {
    /// The code of [`Self::Detected`].
    const DETECTED: &str = "auto";

    /// Reads a person's word for it: one of the recogniser's codes, or `auto`.
    #[must_use]
    pub fn parse(code: &str) -> Option<Self> {
        if code == Self::DETECTED {
            Some(Self::Detected)
        } else {
            SpokenLanguage::parse(code).map(Self::Given)
        }
    }

    /// What was said, or `None` when nothing was.
    #[must_use]
    pub const fn code(self) -> Option<&'static str> {
        match self {
            Self::Unsaid => None,
            Self::Detected => Some(Self::DETECTED),
            Self::Given(language) => Some(language.code()),
        }
    }

    /// The language given for a run that rewrites `range` over `base`.
    ///
    /// With nothing said, a language given for an earlier run still holds, but
    /// only inside what it was given for: a part named as Russian must not make
    /// Russian of the whole recording. So the run inherits from the base's own
    /// run when that covers all of `range`, and otherwise from the earlier runs
    /// whose text the base still carries and that cover all of it. A revision
    /// does not record which of those is newer, so when they do not agree
    /// nothing is inherited, and the run finds its own language.
    #[must_use]
    pub fn over(
        self,
        base: Option<&TranscriptRevision>,
        range: TimeRange,
    ) -> Option<GivenLanguage> {
        match self {
            Self::Given(language) => Some(GivenLanguage {
                language,
                source: LanguageSource::Given,
            }),
            Self::Detected => None,
            Self::Unsaid => given_over(base?, range).map(|language| GivenLanguage {
                language,
                source: LanguageSource::Inherited,
            }),
        }
    }
}

/// The language a person gave for what `base` holds over all of `range`
/// ([`LanguageChoice::over`]).
fn given_over(base: &TranscriptRevision, range: TimeRange) -> Option<SpokenLanguage> {
    let given = |provenance: &TranscriptProvenance| match provenance {
        TranscriptProvenance::LocalAsr(run) => run
            .covered_range()
            .filter(|covered| covered.start() <= range.start() && range.end() <= covered.end())
            .map(|_| run.given_language().map(|given| given.language)),
        TranscriptProvenance::Imported { .. } => None,
    };
    if let Some(own) = given(base.provenance()) {
        return own;
    }
    let mut earlier = base
        .inherited()
        .iter()
        .filter_map(|inherited| given(inherited.provenance()));
    let language = earlier.next()??;
    earlier
        .all(|other| other == Some(language))
        .then_some(language)
}

/// Where the language a person gave for a run comes from. The person's terms
/// do not carry over from one run to the next, so a reader could not guess that
/// a language does: it is recorded and shown.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub enum LanguageSource {
    /// The person gave it for this run.
    Given,
    /// The person gave it for an earlier run that covered all of this one's
    /// range, and said nothing of a language for this one.
    Inherited,
}

impl LanguageSource {
    /// Every source.
    pub const ALL: [Self; 2] = [Self::Given, Self::Inherited];

    /// The name it is stored and published under.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::Given => "given",
            Self::Inherited => "inherited",
        }
    }

    /// The source stored as `identifier`.
    #[must_use]
    pub fn parse(identifier: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|source| source.identifier() == identifier)
    }
}

/// The language a person gave for a run, and whether for this one.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct GivenLanguage {
    /// The language.
    pub language: SpokenLanguage,
    /// Where it comes from. It changes nothing in what is recognised, so no
    /// key or identity holds it.
    pub source: LanguageSource,
}

impl GivenLanguage {
    /// The language's code.
    #[must_use]
    pub const fn code(self) -> &'static str {
        self.language.code()
    }
}

/// How sure the recogniser was of the language it named, in millionths: what
/// its log line holds, exactly, so that a stored value reads back the same.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub struct DetectionProbability(u32);

impl DetectionProbability {
    /// A probability of `value` millionths, or `None` above one.
    #[must_use]
    pub const fn from_millionths(value: u32) -> Option<Self> {
        if value <= 1_000_000 {
            Some(Self(value))
        } else {
            None
        }
    }

    /// The probability in millionths.
    #[must_use]
    pub const fn millionths(self) -> u32 {
        self.0
    }
}

/// What came of asking the recogniser how sure it was of a chunk's language.
///
/// That it could not be read is an answer too, and is kept: a resumed run that
/// asked again and read a value could decode a chunk again whose text was
/// already published.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DetectionReading {
    /// The recogniser gave no value that could be trusted.
    Unreadable,
    /// The value it gave.
    Read(DetectionProbability),
}

impl DetectionReading {
    fn is_unsure(self) -> bool {
        matches!(self, Self::Read(value) if value < LANGUAGE_UNSURE_BELOW)
    }
}

/// What a chunk's first answer says about the run's language.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FirstHearing {
    language: Option<SpokenLanguage>,
    words: usize,
    looped: bool,
}

impl FirstHearing {
    /// A chunk that gave no words: silent, without audio, or unusable.
    pub const NOTHING: Self = Self {
        language: None,
        words: 0,
        looped: false,
    };

    /// Reads the first answer a chunk kept (after the second decoding of a
    /// loop, if it had one).
    #[must_use]
    pub fn of(answer: &ValidatedChunk) -> Self {
        Self {
            language: answer.language().and_then(SpokenLanguage::of_tag),
            words: answer
                .segments()
                .iter()
                .map(|segment| words_in_any_script(segment.text().text()))
                .sum(),
            looped: ChunkLoops::of(answer).calls_for_a_retry(),
        }
    }

    /// The language to ask the recogniser about before the chunk can be judged,
    /// so that a run that publishes as it goes need not hold the text back:
    /// `None` when the text cannot change anyway.
    #[must_use]
    pub fn worth_asking_early(&self) -> Option<SpokenLanguage> {
        self.language.filter(|_| self.words >= LANGUAGE_MIN_WORDS)
    }

    /// The language this chunk counts for: only with enough words, and never
    /// when they are a recogniser loop.
    fn vote(&self) -> Option<SpokenLanguage> {
        self.language
            .filter(|_| self.words >= LANGUAGE_MIN_WORDS && !self.looped)
    }
}

/// The words of `text`, for the rules about a run's language: as everywhere
/// else, except that in a word between white space the letters of a script
/// written without spaces count as one word for every
/// [`LETTERS_PER_UNSPACED_WORD`], at least one, beside one for any others.
fn words_in_any_script(text: &str) -> usize {
    normalized_words(text)
        .iter()
        .map(|word| {
            let letters = word.chars().count();
            let unspaced = word.chars().filter(|&letter| is_unspaced(letter)).count();
            let others = usize::from(letters > unspaced);
            match unspaced {
                0 => others,
                _ => others + (unspaced / LETTERS_PER_UNSPACED_WORD).max(1),
            }
        })
        .sum()
}

/// Whether `letter` is of a script written without spaces between words: Han,
/// kana, Thai, Lao, Khmer or Burmese.
pub(super) fn is_unspaced(letter: char) -> bool {
    Script::Japanese.holds(letter)
        || Script::Thai.holds(letter)
        || matches!(
            u32::from(letter),
            0x0E80..=0x0EFF
                | 0x1000..=0x109F
                | 0x1780..=0x17FF
                | 0x31F0..=0x31FF
                | 0xF900..=0xFAFF
                | 0xFF66..=0xFF9F
        )
}

/// What happens next to a chunk whose first answer is known.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LanguageStep {
    /// The chunk is judged and its first answer stands.
    Stands,
    /// Its text cannot change any more, but it is not judged yet: more of the
    /// first chunks have to be heard. Its text may be published.
    TextStands,
    /// It must wait for more of the first chunks. A run that publishes as it
    /// goes may ask how sure the recogniser was, if it has not: a sure answer
    /// cannot change, so its text can be published now.
    Waits,
    /// How sure the recogniser was of the language decides, and has not been
    /// read.
    NeedsProbability,
    /// It is decoded again in this language.
    DecodeAgain(SpokenLanguage),
}

/// The language of a run, as its chunks are heard in plan order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RunLanguage {
    given: Option<SpokenLanguage>,
    planned: usize,
    heard: Vec<FirstHearing>,
}

impl RunLanguage {
    /// A run of `planned` chunks, in the language a person gave, if any.
    #[must_use]
    pub const fn new(given: Option<SpokenLanguage>, planned: usize) -> Self {
        Self {
            given,
            planned,
            heard: Vec::new(),
        }
    }

    /// Records the first answer of the next chunk.
    pub fn hear(&mut self, hearing: FirstHearing) {
        self.heard.push(hearing);
    }

    /// The language the chunk at `position` was first heard as.
    #[must_use]
    pub fn heard_as(&self, position: usize) -> Option<SpokenLanguage> {
        self.heard.get(position)?.language
    }

    /// Whether the chunk at `position` cannot be judged as soon as it is heard
    /// itself: later chunks have a say.
    #[must_use]
    pub fn waits_for_later_chunks(&self, position: usize) -> bool {
        self.given.is_none()
            && position.saturating_add(1) < LANGUAGE_JUDGED_AFTER_CHUNKS.min(self.planned)
    }

    /// The first answers a chunk is judged by, or `None` before they are all
    /// known. With a given language a chunk is judged by its own.
    fn judged_by(&self, position: usize) -> Option<&[FirstHearing]> {
        let needed = position.saturating_add(1);
        let needed = match self.given {
            Some(_) => needed,
            None => needed.max(LANGUAGE_JUDGED_AFTER_CHUNKS.min(self.planned)),
        };
        self.heard.get(..needed)
    }

    /// Whether the chunk at `position` can be judged now.
    #[must_use]
    pub fn is_judged(&self, position: usize) -> bool {
        self.judged_by(position).is_some()
    }

    /// The run's language where the chunk at `position` is judged: the given
    /// one, or the one with at least [`LANGUAGE_MIN_VOTES`] votes and more than
    /// half of them. `None` before the chunk can be judged, and when no language
    /// has that many.
    #[must_use]
    pub fn language_at(&self, position: usize) -> Option<SpokenLanguage> {
        if self.given.is_some() {
            return self.given;
        }
        let votes: Vec<SpokenLanguage> = self
            .judged_by(position)?
            .iter()
            .filter_map(FirstHearing::vote)
            .collect();
        votes.iter().copied().find(|language| {
            let count = votes.iter().filter(|vote| *vote == language).count();
            count >= LANGUAGE_MIN_VOTES && count.saturating_mul(2) > votes.len()
        })
    }

    /// What happens next to the chunk at `position`, given how sure the
    /// recogniser was of its language, once that has been asked.
    ///
    /// A chunk heard as another language than the run's is decoded again when
    /// it has [`LANGUAGE_MIN_WORDS`] words: always under a given language,
    /// because the person named it, and otherwise only when the recogniser was
    /// unsure, so that a stretch really spoken in another language stays in it.
    #[must_use]
    pub fn step(&self, position: usize, reading: Option<DetectionReading>) -> LanguageStep {
        let Some(hearing) = self.heard.get(position) else {
            return LanguageStep::Waits;
        };
        let Some(heard) = hearing.language.filter(|_| hearing.words > 0) else {
            return LanguageStep::Stands;
        };
        if !self.is_judged(position) {
            let may_change = hearing.words >= LANGUAGE_MIN_WORDS
                && reading.is_none_or(DetectionReading::is_unsure);
            return if may_change {
                LanguageStep::Waits
            } else {
                LanguageStep::TextStands
            };
        }
        match (self.wanted_instead_of(heard, position), reading) {
            (Some(_), None) => LanguageStep::NeedsProbability,
            (Some(language), Some(reading)) if self.given.is_some() || reading.is_unsure() => {
                LanguageStep::DecodeAgain(language)
            }
            (None, _) | (Some(_), Some(_)) => LanguageStep::Stands,
        }
    }

    /// The run's language, when the chunk at `position` was heard as another
    /// one and may be decoded again for it: the case in which how sure the
    /// recogniser was matters.
    fn wanted_instead_of(&self, heard: SpokenLanguage, position: usize) -> Option<SpokenLanguage> {
        let words = self.heard.get(position)?.words;
        self.language_at(position)
            .filter(|language| *language != heard)
            .filter(|_| words >= LANGUAGE_MIN_WORDS)
    }

    /// What is recorded of the language of the chunk at `position`, whose text
    /// is `kept`: its first answer, or the one it was decoded again as when
    /// `again` names that language. `None` when the recogniser named no
    /// language, or the chunk has no words.
    ///
    /// The reading is [`LanguageReading::Suspected`] when
    ///
    /// - **the chunk was heard as another language than the run's**. With no
    ///   language for the run, any chunk that counted for another one is enough:
    ///   nothing says which of the two is right. A chunk that was decoded again
    ///   is suspected too, because a stretch really spoken in another language
    ///   may have been heard unsurely, and is then a translation. That holds
    ///   under a given language too;
    /// - or **its words do not read as the language it was written in**
    ///   (`reads_as`).
    ///
    /// Before the chunk is judged only the second can be said.
    #[must_use]
    pub fn record(
        &self,
        position: usize,
        reading: Option<DetectionReading>,
        again: Option<SpokenLanguage>,
        kept: &ValidatedChunk,
    ) -> Option<ChunkLanguage> {
        let hearing = self.heard.get(position)?;
        let heard = hearing.language.filter(|_| hearing.words > 0)?;
        let written = again.unwrap_or(heard);
        let elsewhere = self.heard_elsewhere(position, heard);
        let probability = match reading {
            // Only where every run asks: a run that publishes as it goes may
            // have asked earlier, and must record the same.
            Some(DetectionReading::Read(value))
                if self.wanted_instead_of(heard, position).is_some() =>
            {
                Some(value)
            }
            _ => None,
        };
        let texts = kept.segments().iter().map(|segment| segment.text().text());
        Some(ChunkLanguage {
            written,
            heard,
            probability,
            reading: if elsewhere || !reads_as(written, texts) {
                LanguageReading::Suspected
            } else {
                LanguageReading::AsWritten
            },
        })
    }

    fn heard_elsewhere(&self, position: usize, heard: SpokenLanguage) -> bool {
        let Some(judged_by) = self.judged_by(position) else {
            return false;
        };
        match self.language_at(position) {
            Some(language) => language != heard,
            None => judged_by
                .iter()
                .filter_map(FirstHearing::vote)
                .any(|vote| vote != heard),
        }
    }
}

/// Whether a reader is told to check a chunk's language against the audio.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LanguageReading {
    /// Nothing speaks against the language the text is written in.
    AsWritten,
    /// The text may not be in the language that was spoken: listen before
    /// quoting it.
    Suspected,
}

/// What a reader is told of a segment whose language is in doubt
/// ([`LanguageReading::Suspected`]).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LanguageDoubt {
    /// The language the segment's chunk was first heard as. The text may be in
    /// another one, written when the chunk was decoded again.
    pub heard: SpokenLanguage,
}

/// What a run recorded of one transcribed chunk's language.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChunkLanguage {
    written: SpokenLanguage,
    heard: SpokenLanguage,
    probability: Option<DetectionProbability>,
    reading: LanguageReading,
}

impl ChunkLanguage {
    /// Rebuilds a chunk's language from a stored revision. A run records it
    /// with [`RunLanguage::record`].
    #[must_use]
    pub const fn new(
        written: SpokenLanguage,
        heard: SpokenLanguage,
        probability: Option<DetectionProbability>,
        reading: LanguageReading,
    ) -> Self {
        Self {
            written,
            heard,
            probability,
            reading,
        }
    }

    /// The language the chunk's text is written in: what the recogniser was
    /// told, or decided, when it wrote it.
    #[must_use]
    pub const fn written(&self) -> SpokenLanguage {
        self.written
    }

    /// The language the chunk was first heard as.
    #[must_use]
    pub const fn heard(&self) -> SpokenLanguage {
        self.heard
    }

    /// How sure the recogniser was of [`Self::heard`]: recorded only for a
    /// chunk heard as another language than the run's, when it could be read.
    #[must_use]
    pub const fn probability(&self) -> Option<DetectionProbability> {
        self.probability
    }

    /// Whether a reader is told to check it.
    #[must_use]
    pub const fn reading(&self) -> LanguageReading {
        self.reading
    }

    /// What a reader is told, when the chunk's language is in doubt.
    #[must_use]
    pub const fn doubt(&self) -> Option<LanguageDoubt> {
        match self.reading {
            LanguageReading::Suspected => Some(LanguageDoubt { heard: self.heard }),
            LanguageReading::AsWritten => None,
        }
    }

    /// Whether the chunk was decoded again, and that answer kept.
    #[must_use]
    pub fn was_decoded_again(&self) -> bool {
        self.written != self.heard
    }
}

impl ValidatedChunk {
    /// This answer, the chunk decoded again in the run's language, in place of
    /// `first`; `None` when `first` must stay.
    ///
    /// It never replaces `first` when it holds a suspected loop, and what only
    /// `first` had is not lost silently: every stretch where `first` had words
    /// and this answer has none, and everything `first` had already recorded as
    /// written but not placed, is recorded as [`Self::unplaced`], so it reads as
    /// untranscribed. When such a stretch cannot be recorded, `first` stays.
    #[must_use]
    pub fn in_place_of(self, first: &Self, source: TimeRange) -> Option<Self> {
        if ChunkLoops::of(&self).calls_for_a_retry() {
            return None;
        }
        let mut lost = only_in_the_first(&spoken_spans(first), &self);
        lost.extend(first.unplaced().iter().copied().map(span));
        let lost = to_ranges(&merged(lost));
        self.with_dropped_loop(&lost, source)
    }
}

/// Fewest letters for the script rule of [`reads_as`] to speak.
const SCRIPT_MIN_LETTERS: usize = 20;

/// Whether `texts`, one chunk's words, read as `language`. It errs towards yes:
/// a short text, and a language no rule is written for, read as anything.
///
/// - **The script, for every language with one script of its own:** more than
///   half of the letters are in another. It catches Russian written in Cyrillic
///   in a chunk the recogniser called English.
/// - **The words, for English only so far:** of ten words or more, fewer than
///   15 in 100 are among English's most common ones, or 10 in 100 or more hold
///   a letter outside a to z. Measured on 2026-12-18 on RM01, RM03, RM06 and
///   RM11: none of 146 English chunks met either (the lowest share of common
///   words was 22 in 100), and RM03's Turkish met both, at 7 to 8 and 31 to 36.
fn reads_as<'t>(language: SpokenLanguage, texts: impl Iterator<Item = &'t str>) -> bool {
    let mut letters = 0_usize;
    let mut elsewhere = 0_usize;
    let mut words = 0_usize;
    let mut common = 0_usize;
    let mut foreign = 0_usize;
    let script = Script::of_language(language);
    for text in texts {
        for letter in text.chars().filter(|letter| letter.is_alphabetic()) {
            letters += 1;
            if script.is_some_and(|script| !script.holds(letter)) {
                elsewhere += 1;
            }
        }
        for word in text
            .split(|letter: char| !(letter.is_alphabetic() || matches!(letter, '\'' | '\u{2019}')))
        {
            let word = word.trim_matches(['\'', '\u{2019}']);
            if word.is_empty() {
                continue;
            }
            let word = word.to_lowercase().replace('\u{2019}', "'");
            words += 1;
            if ENGLISH_COMMON_WORDS.contains(&word.as_str()) {
                common += 1;
            }
            if !word
                .chars()
                .all(|letter| letter.is_ascii_lowercase() || letter == '\'')
            {
                foreign += 1;
            }
        }
    }
    let another_script = letters >= SCRIPT_MIN_LETTERS && elsewhere * 2 > letters;
    let not_english = language == SpokenLanguage::ENGLISH
        && words >= LANGUAGE_MIN_WORDS
        && (common * 100 < words * 15 || foreign * 100 >= words * 10);
    !(another_script || not_english)
}

/// English's most common words, function words above all: the list the measured
/// share above was counted with, so changing it asks for a new measurement.
/// Compiled for `VSift` from ordinary grammar (articles, pronouns, prepositions,
/// auxiliaries, conjunctions and their contractions) and a few words of speech.
const ENGLISH_COMMON_WORDS: [&str; 160] = [
    "a",
    "about",
    "above",
    "after",
    "again",
    "against",
    "all",
    "also",
    "am",
    "an",
    "and",
    "any",
    "are",
    "aren't",
    "as",
    "at",
    "be",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "but",
    "by",
    "can",
    "can't",
    "could",
    "did",
    "do",
    "does",
    "doing",
    "don't",
    "down",
    "during",
    "each",
    "few",
    "for",
    "from",
    "further",
    "get",
    "going",
    "gonna",
    "got",
    "had",
    "has",
    "have",
    "having",
    "he",
    "he's",
    "her",
    "here",
    "hers",
    "herself",
    "him",
    "himself",
    "his",
    "how",
    "i",
    "i'll",
    "i'm",
    "i've",
    "if",
    "in",
    "into",
    "is",
    "isn't",
    "it",
    "it's",
    "its",
    "itself",
    "just",
    "let",
    "let's",
    "me",
    "more",
    "most",
    "my",
    "myself",
    "no",
    "nor",
    "not",
    "now",
    "of",
    "off",
    "oh",
    "ok",
    "okay",
    "on",
    "once",
    "only",
    "or",
    "other",
    "our",
    "ours",
    "ourselves",
    "out",
    "over",
    "own",
    "same",
    "she",
    "she's",
    "should",
    "so",
    "some",
    "such",
    "than",
    "that",
    "that's",
    "the",
    "their",
    "theirs",
    "them",
    "themselves",
    "then",
    "there",
    "there's",
    "these",
    "they",
    "they're",
    "this",
    "those",
    "through",
    "to",
    "too",
    "uh",
    "um",
    "under",
    "until",
    "up",
    "very",
    "was",
    "wasn't",
    "we",
    "we'll",
    "we're",
    "we've",
    "were",
    "what",
    "what's",
    "when",
    "where",
    "which",
    "while",
    "who",
    "whom",
    "why",
    "will",
    "with",
    "won't",
    "would",
    "yeah",
    "yes",
    "you",
    "you're",
    "your",
    "yours",
    "yourself",
    "yourselves",
];

/// A script that tells one group of languages from another.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Script {
    Latin,
    Cyrillic,
    Greek,
    Arabic,
    Hebrew,
    Devanagari,
    Japanese,
    Han,
    Hangul,
    Thai,
}

impl Script {
    /// The one script `language` is written in, or `None` where it has several
    /// in use or none of these: then the rule says nothing.
    fn of_language(language: SpokenLanguage) -> Option<Self> {
        Some(match language.code() {
            "ru" | "uk" | "bg" | "mk" | "be" | "ba" | "tg" => Self::Cyrillic,
            "el" => Self::Greek,
            "ar" | "fa" | "ur" | "ps" => Self::Arabic,
            "he" | "yi" => Self::Hebrew,
            "hi" | "mr" | "ne" | "sa" => Self::Devanagari,
            "ja" => Self::Japanese,
            "zh" | "yue" => Self::Han,
            "ko" => Self::Hangul,
            "th" => Self::Thai,
            // Several scripts in use, or one no rule is written for.
            "sr" | "bs" | "az" | "kk" | "mn" | "uz" | "tt" | "tk" | "sd" | "pa" | "ta" | "ml"
            | "te" | "bn" | "kn" | "hy" | "si" | "km" | "ka" | "gu" | "am" | "lo" | "my" | "bo"
            | "as" | "su" | "jw" | "ms" | "ha" | "so" => return None,
            _ => Self::Latin,
        })
    }

    fn holds(self, letter: char) -> bool {
        let code = u32::from(letter);
        let within = |ranges: &[(u32, u32)]| {
            ranges
                .iter()
                .any(|(from, to)| (*from..=*to).contains(&code))
        };
        match self {
            Self::Latin => within(&[(0x0041, 0x02AF), (0x1E00, 0x1EFF), (0x2C60, 0x2C7F)]),
            Self::Cyrillic => within(&[(0x0400, 0x052F), (0x1C80, 0x1C8F), (0x2DE0, 0x2DFF)]),
            Self::Greek => within(&[(0x0370, 0x03FF), (0x1F00, 0x1FFF)]),
            Self::Arabic => within(&[(0x0600, 0x077F), (0x08A0, 0x08FF), (0xFB50, 0xFEFF)]),
            Self::Hebrew => within(&[(0x0590, 0x05FF), (0xFB1D, 0xFB4F)]),
            Self::Devanagari => within(&[(0x0900, 0x097F)]),
            Self::Japanese => {
                within(&[(0x3005, 0x3007), (0x3040, 0x30FF)]) || Self::Han.holds(letter)
            }
            Self::Han => within(&[(0x3005, 0x3007), (0x3400, 0x9FFF), (0x2_0000, 0x3_FFFF)]),
            Self::Hangul => within(&[(0x1100, 0x11FF), (0x3130, 0x318F), (0xAC00, 0xD7FF)]),
            Self::Thai => within(&[(0x0E00, 0x0E7F)]),
        }
    }
}
