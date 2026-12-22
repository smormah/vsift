//! Decoding profile `r0-v3` (story Q23, #539): a run has one language, and a
//! chunk heard as another is decoded again in it when the recognizer was unsure
//! or a person gave the language.
//!
//! Each chunk of the recording is scripted: what it is first heard as, how sure
//! the recognizer is, and what it answers when told a language. The recognizer
//! counts how often it is asked for each.

use std::{
    collections::BTreeMap,
    future::Future,
    num::{NonZeroU16, NonZeroU32},
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering},
    },
};

use vsift_domain::{
    AsrChunkRecord, AsrDecodingProfile, AsrModel, AsrModelProfile, AsrProvider, AsrProviderBuild,
    ChunkCheckpoint, ChunkPlan, ChunkTime, CueText, DetectionProbability, DetectionReading,
    GivenLanguage, LanguageChoice, LanguageReading, LanguageSource, LanguageTag, MediaTime,
    PlannedChunk, ProviderChunkOutput, ProviderSegment, ProviderToken, ProviderTokenKind,
    RecognitionKey, SessionId, Sha256Hex, SourceId, SourceSegment, SourceSegmentId, SpokenLanguage,
    TimeRange, TranscriptProvenance, TranscriptRevision,
};

use super::{
    AsrCancellation, AsrFailureReason, AsrRevisionRequest, AsrRunFailure, AsrTranscription,
    CheckpointScope, CheckpointUse, DecodingPass, RecognizerIdentity, RevisionSplice, RunObserver,
    RunSoFar, SpeechAudioError, SpeechAudioSource, SpeechPcm, SpeechRecognitionError,
    SpeechRecognizer, TranscribeRangeRequest, build_asr_revision, retranscription_range,
    transcribe_range_checkpointed,
};
use crate::job::{CheckpointRead, CheckpointStoreError, ChunkCheckpoints};

type TestResult = Result<(), Box<dyn std::error::Error>>;
type Built<T> = Result<T, Box<dyn std::error::Error>>;

const DIGEST: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const SECOND: u64 = 1_000_000;
/// Windows of 30 s, five of them shared with the next.
const STRIDE_SECONDS: u64 = 25;

/// What a chunk answers when it is asked in a named language.
#[derive(Clone, Debug)]
enum Told {
    /// Words over the first half of the chunk alone.
    FirstHalf(&'static str),
    /// Words over both halves.
    Whole(&'static str),
    /// The same short sentence again and again, whatever the setting.
    Loop,
    Fails(SpeechRecognitionError),
}

/// One scripted chunk. Its first answer has words over both halves, or, for
/// [`UNPLACEABLE`], starts after the audio ends, so that the chunk is unusable.
#[derive(Clone, Debug)]
struct Said {
    heard: &'static str,
    words: &'static str,
    /// `None` when the recognizer cannot tell.
    sure: Option<u32>,
    told: Told,
}

fn english(words: &'static str) -> Said {
    Said {
        heard: "en",
        words,
        sure: Some(980_000),
        told: Told::Fails(SpeechRecognitionError::Io),
    }
}

fn turkish(sure: Option<u32>, told: Told) -> Said {
    Said {
        heard: "tr",
        words: "bugün size yeni raporu göstermek istiyorum çünkü geçen hafta her şey değişti",
        sure,
        told,
    }
}

const UNPLACEABLE: &str = "words after the end";

const MISHEARD: &str =
    "and today we will show you the new report because everything changed last week";

/// Six chunks in English, the third heard as another language.
fn recording(third: Said) -> Vec<Said> {
    vec![
        english("so this is the first part of what we were asked to look at"),
        english("then there are the numbers from the north that you all know about"),
        third,
        english("before that we had only the old one and it was not very good"),
        english("which is why they have asked us to do it again in the spring"),
        english("and that is all from me so thank you for being here with us"),
    ]
}

struct Recogniser {
    chunks: Vec<Said>,
    given: Option<SpokenLanguage>,
    firsts: AtomicUsize,
    readings: AtomicUsize,
    tolds: AtomicUsize,
}

impl Recogniser {
    const fn new(chunks: Vec<Said>, given: Option<SpokenLanguage>) -> Self {
        Self {
            chunks,
            given,
            firsts: AtomicUsize::new(0),
            readings: AtomicUsize::new(0),
            tolds: AtomicUsize::new(0),
        }
    }

    /// First answers, probabilities and answers in a named language asked for.
    fn asked(&self) -> (usize, usize, usize) {
        (
            self.firsts.load(Ordering::SeqCst),
            self.readings.load(Ordering::SeqCst),
            self.tolds.load(Ordering::SeqCst),
        )
    }

    fn said(&self, chunk: &PlannedChunk) -> Result<&Said, SpeechRecognitionError> {
        usize::try_from(chunk.index())
            .ok()
            .and_then(|index| self.chunks.get(index))
            .ok_or(SpeechRecognitionError::Io)
    }
}

impl SpeechRecognizer for Recogniser {
    fn identity(
        &self,
    ) -> impl Future<Output = Result<RecognizerIdentity, SpeechRecognitionError>> + Send {
        std::future::ready(identity(self.given).map_err(|_| SpeechRecognitionError::Io))
    }

    fn recognize(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
    ) -> impl Future<Output = Result<ProviderChunkOutput, SpeechRecognitionError>> + Send {
        self.firsts.fetch_add(1, Ordering::SeqCst);
        std::future::ready(self.said(chunk).and_then(|said| {
            if said.words == UNPLACEABLE {
                let end = chunk.window().duration_micros() / 1_000;
                return answer(said.heard, &[(end + 1_000, end + 3_000, said.words)]);
            }
            answer(said.heard, &halves(said.words))
        }))
    }

    fn language_reading(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
        heard: SpokenLanguage,
    ) -> impl Future<Output = Result<DetectionReading, SpeechRecognitionError>> + Send {
        self.readings.fetch_add(1, Ordering::SeqCst);
        std::future::ready(self.said(chunk).and_then(|said| {
            if heard.code() != said.heard {
                return Err(SpeechRecognitionError::Io);
            }
            Ok(said
                .sure
                .and_then(DetectionProbability::from_millionths)
                .map_or(DetectionReading::Unreadable, DetectionReading::Read))
        }))
    }

    fn recognize_in(
        &self,
        chunk: &PlannedChunk,
        _pcm: &SpeechPcm,
        language: SpokenLanguage,
        _pass: DecodingPass,
    ) -> impl Future<Output = Result<Option<ProviderChunkOutput>, SpeechRecognitionError>> + Send
    {
        self.tolds.fetch_add(1, Ordering::SeqCst);
        std::future::ready(self.said(chunk).and_then(|said| {
            let segments = match said.told {
                Told::FirstHalf(words) => vec![(6_000, 12_000, words)],
                Told::Whole(words) => halves(words),
                Told::Loop => (6..12)
                    .map(|second| (second * 1_000, second * 1_000 + 1_000, "thank you so much"))
                    .collect(),
                Told::Fails(error) => return Err(error),
            };
            answer(language.code(), &segments).map(Some)
        }))
    }
}

/// `words` over 6 to 12 s of the chunk and its last three over 14 to 22 s: away
/// from what the neighbouring chunks hear too.
fn halves(words: &'static str) -> Vec<(u64, u64, &'static str)> {
    let cut = words
        .rmatch_indices(' ')
        .nth(2)
        .map_or(words.len(), |(cut, _)| cut);
    let (first, last) = words.split_at(cut);
    vec![(6_000, 12_000, first), (14_000, 22_000, last.trim_start())]
}

fn answer(
    language: &str,
    segments: &[(u64, u64, &str)],
) -> Result<ProviderChunkOutput, SpeechRecognitionError> {
    let time = |ms| ChunkTime::from_millis(ms).ok_or(SpeechRecognitionError::Io);
    Ok(ProviderChunkOutput {
        language: LanguageTag::parse(language).ok(),
        segments: segments
            .iter()
            .map(|(start, end, words)| {
                Ok(ProviderSegment {
                    start: time(*start)?,
                    end: time(*end)?,
                    text: Some(
                        CueText::new((*words).to_owned(), (*words).to_owned())
                            .map_err(|_| SpeechRecognitionError::Io)?,
                    ),
                    tokens: vec![ProviderToken {
                        kind: ProviderTokenKind::Text,
                        probability: 0.8,
                    }],
                })
            })
            .collect::<Result<_, _>>()?,
    })
}

fn identity(given: Option<SpokenLanguage>) -> Built<RecognizerIdentity> {
    Ok(RecognizerIdentity {
        provider: AsrProviderBuild::new(AsrProvider::WhisperCpp, Sha256Hex::parse(DIGEST)?),
        model: AsrModel::new(AsrModelProfile::Base, Sha256Hex::parse(DIGEST)?),
        decoding: AsrDecodingProfile::CURRENT,
        threads: NonZeroU16::new(4).ok_or("zero")?,
        prompt_terms: None,
        given_language: given.map(|language| GivenLanguage {
            language,
            source: LanguageSource::Given,
        }),
    })
}

struct Audio;

impl SpeechAudioSource for Audio {
    fn speech_pcm(
        &self,
        chunk: &PlannedChunk,
    ) -> impl Future<Output = Result<SpeechPcm, SpeechAudioError>> + Send {
        std::future::ready(
            usize::try_from(chunk.window().duration_micros() / 1_000 * 16)
                .map_err(|_| SpeechAudioError::ResourceLimit)
                .map(|count| SpeechPcm {
                    actual_start: chunk.window().start(),
                    samples: vec![3_000; count],
                }),
        )
    }
}

struct Never;

impl AsrCancellation for Never {
    fn is_cancelled(&self) -> bool {
        false
    }
}

/// Checkpoints in memory, by chunk index.
#[derive(Default)]
struct Checkpoints(Mutex<BTreeMap<u32, ChunkCheckpoint>>);

impl ChunkCheckpoints for Checkpoints {
    fn load(&self, index: u32) -> CheckpointRead {
        self.0
            .lock()
            .ok()
            .and_then(|stored| stored.get(&index).cloned())
            .map_or(CheckpointRead::Absent, |checkpoint| {
                CheckpointRead::Found(Box::new(checkpoint))
            })
    }

    fn store(&self, checkpoint: &ChunkCheckpoint) -> Result<(), CheckpointStoreError> {
        if let Ok(mut stored) = self.0.lock() {
            stored.insert(checkpoint.index(), checkpoint.clone());
        }
        Ok(())
    }

    fn discard(&self, index: u32) {
        if let Ok(mut stored) = self.0.lock() {
            stored.remove(&index);
        }
    }
}

/// What a run that publishes as it goes could show after each step: how many
/// chunks, and which of them are marked.
#[derive(Default)]
struct Watcher {
    publishes: bool,
    steps: Mutex<Vec<(usize, Vec<usize>)>>,
}

impl Watcher {
    fn publishing() -> Self {
        Self {
            publishes: true,
            steps: Mutex::default(),
        }
    }

    fn steps(&self) -> Built<Vec<(usize, Vec<usize>)>> {
        Ok(self.steps.lock().map_err(|_| "poisoned")?.clone())
    }
}

impl RunObserver for Watcher {
    fn chunk_finished(&self, run: &RunSoFar<'_>) {
        if let Ok(mut steps) = self.steps.lock() {
            steps.push((run.finished(), marked(&run.gathered.records)));
        }
    }

    fn publishes_as_it_goes(&self) -> bool {
        self.publishes
    }
}

/// The positions of the chunks a reader is told to check.
fn marked(records: &[AsrChunkRecord]) -> Vec<usize> {
    records
        .iter()
        .enumerate()
        .filter(|(_, record)| {
            record
                .language()
                .is_some_and(|language| language.reading() == LanguageReading::Suspected)
        })
        .map(|(position, _)| position)
        .collect()
}

async fn run(
    recogniser: &Recogniser,
    checkpoints: &Checkpoints,
    watcher: &Watcher,
) -> Built<Result<(AsrTranscription, CheckpointUse), AsrRunFailure>> {
    let chunks = u64::try_from(recogniser.chunks.len())?;
    let source = SourceSegment::whole_file(
        SourceSegmentId::parse("sgm_0123456789abcdef")?,
        MediaTime::from_micros((chunks * STRIDE_SECONDS + 5) * SECOND),
    )?;
    run_over(&source, source.range(), recogniser, checkpoints, watcher).await
}

/// [`run`] over `range` alone; the recording's script is the range's chunks.
async fn run_over(
    source: &SourceSegment,
    range: TimeRange,
    recogniser: &Recogniser,
    checkpoints: &Checkpoints,
    watcher: &Watcher,
) -> Built<Result<(AsrTranscription, CheckpointUse), AsrRunFailure>> {
    let expected = identity(recogniser.given)?;
    let key = RecognitionKey::new(Sha256Hex::parse(DIGEST)?);
    Ok(transcribe_range_checkpointed(
        TranscribeRangeRequest {
            source_segment: source,
            range,
            plan: ChunkPlan::R0,
            audio_stream: 1,
            expected: &expected,
        },
        CheckpointScope {
            checkpoints,
            key: &key,
            progress: &crate::NoProgress,
            observer: watcher,
            stopwatch: &crate::StoppedStopwatch,
            seed: None,
            gate: None,
        },
        &Audio,
        recogniser,
        &Never,
    )
    .await)
}

async fn run_once(recogniser: &Recogniser) -> Built<AsrTranscription> {
    Ok(
        run(recogniser, &Checkpoints::default(), &Watcher::default())
            .await??
            .0,
    )
}

fn joined(transcription: &AsrTranscription) -> String {
    transcription
        .segments
        .iter()
        .map(|segment| segment.segment.text().text())
        .collect::<Vec<_>>()
        .join(" ")
}

fn stretch(from_seconds: u64, to_seconds: u64) -> Built<TimeRange> {
    Ok(TimeRange::new(
        MediaTime::from_micros(from_seconds * SECOND),
        MediaTime::from_micros(to_seconds * SECOND),
    )?)
}

/// #539: speech in the recording's language, written in another one because the
/// recognizer guessed.
#[tokio::test]
async fn a_misheard_chunk_is_written_in_the_runs_language_and_marked() -> TestResult {
    let recogniser = Recogniser::new(
        recording(turkish(Some(539_012), Told::Whole(MISHEARD))),
        None,
    );
    let kept = run_once(&recogniser).await?;
    assert_eq!(recogniser.asked(), (6, 1, 1));
    let text = joined(&kept);
    assert!(text.contains(MISHEARD), "{text}");
    assert!(!text.contains("raporu"), "{text}");
    assert_eq!(
        kept.language.as_ref().map(LanguageTag::as_str),
        Some("en"),
        "the run has one language"
    );
    assert_eq!(marked(kept.run.chunks()), [2]);
    let record = kept.run.chunks()[2].language().ok_or("no language")?;
    assert_eq!(record.heard().code(), "tr");
    assert_eq!(
        record.probability().map(DetectionProbability::millionths),
        Some(539_012)
    );
    assert_eq!(kept.unplaced, []);
    Ok(())
}

/// Speech the recognizer is sure of stays in its own language, and a recognizer
/// that cannot tell changes nothing. Both are marked, and the run then has no
/// one language.
#[tokio::test]
async fn a_chunk_that_is_not_unsure_keeps_its_language_and_is_marked() -> TestResult {
    for sure in [Some(700_000), Some(990_000), None] {
        let recogniser = Recogniser::new(recording(turkish(sure, Told::Whole(MISHEARD))), None);
        let kept = run_once(&recogniser).await?;
        assert_eq!(recogniser.asked(), (6, 1, 0), "{sure:?}");
        assert!(joined(&kept).contains("raporu"), "{sure:?}");
        assert_eq!(kept.language, None, "{sure:?}");
        assert_eq!(marked(kept.run.chunks()), [2], "{sure:?}");
    }
    Ok(())
}

/// Words that only the first answer had are gone from the text, so the run
/// must say where: without that, a search would answer "not said" there.
#[tokio::test]
async fn where_only_the_first_answer_had_words_is_listed() -> TestResult {
    let recogniser = Recogniser::new(
        recording(turkish(Some(539_012), Told::FirstHalf(MISHEARD))),
        None,
    );
    let kept = run_once(&recogniser).await?;
    assert!(!joined(&kept).contains("değişti"));
    assert_eq!(kept.unplaced, [stretch(64, 72)?]);
    Ok(())
}

/// An answer that cannot be used leaves the first one, marked.
#[tokio::test]
async fn a_second_answer_that_loops_or_fails_leaves_the_first() -> TestResult {
    for told in [Told::Loop, Told::Fails(SpeechRecognitionError::Deadline)] {
        let recogniser = Recogniser::new(recording(turkish(Some(539_012), told.clone())), None);
        let kept = run_once(&recogniser).await?;
        assert!(joined(&kept).contains("raporu"), "{told:?}");
        assert_eq!(marked(kept.run.chunks()), [2], "{told:?}");
        let record = kept.run.chunks()[2].language().ok_or("no language")?;
        assert!(!record.was_decoded_again(), "{told:?}");
    }
    let cancelled = Recogniser::new(
        recording(turkish(
            Some(539_012),
            Told::Fails(SpeechRecognitionError::Cancelled),
        )),
        None,
    );
    let Err(failure) = run(&cancelled, &Checkpoints::default(), &Watcher::default()).await? else {
        return Err("a cancelled run must end".into());
    };
    assert_eq!(failure.failure.reason, AsrFailureReason::Cancelled);
    Ok(())
}

/// With a given language every such chunk is decoded again, and marked, however
/// sure the recognizer was of the other one.
#[tokio::test]
async fn a_given_language_is_used_for_every_chunk_heard_as_another() -> TestResult {
    for sure in [Some(539_012), Some(884_763), None] {
        let recogniser = Recogniser::new(
            recording(turkish(sure, Told::Whole(MISHEARD))),
            Some(SpokenLanguage::ENGLISH),
        );
        let kept = run_once(&recogniser).await?;
        assert_eq!(recogniser.asked(), (6, 1, 1), "{sure:?}");
        assert!(joined(&kept).contains(MISHEARD), "{sure:?}");
        assert_eq!(marked(kept.run.chunks()), [2], "{sure:?}");
        assert_eq!(
            kept.run.given_language(),
            Some(GivenLanguage {
                language: SpokenLanguage::ENGLISH,
                source: LanguageSource::Given,
            })
        );
        assert_eq!(kept.language.as_ref().map(LanguageTag::as_str), Some("en"));
    }
    Ok(())
}

/// When text appears never changes what it says: the run that publishes as it
/// goes asks earlier, and ends with the same answer.
#[tokio::test]
async fn a_run_that_publishes_as_it_goes_ends_with_the_same_transcript() -> TestResult {
    for third in [
        turkish(Some(539_012), Told::Whole(MISHEARD)),
        turkish(Some(539_012), Told::FirstHalf(MISHEARD)),
        turkish(Some(990_000), Told::Whole(MISHEARD)),
        turkish(None, Told::Whole(MISHEARD)),
    ] {
        let at_the_end = Watcher::default();
        let as_it_goes = Watcher::publishing();
        let (sealed, _) = run(
            &Recogniser::new(recording(third.clone()), None),
            &Checkpoints::default(),
            &at_the_end,
        )
        .await??;
        let (published, _) = run(
            &Recogniser::new(recording(third.clone()), None),
            &Checkpoints::default(),
            &as_it_goes,
        )
        .await??;
        assert_eq!(sealed, published, "{third:?}");
        // The fourth chunk judges the first two together; the third is asked
        // about first, and then goes on with the fourth.
        let finished: Vec<usize> = at_the_end
            .steps()?
            .iter()
            .map(|(finished, _)| *finished)
            .collect();
        assert_eq!(
            finished.get(..2),
            Some(&[2, 4][..]),
            "judged with the fourth"
        );
        assert_eq!(
            as_it_goes.steps()?.first().map(|(finished, _)| *finished),
            Some(1),
            "a sure chunk does not wait"
        );
    }
    Ok(())
}

/// Known limit L-316: text shown before its language can be judged may be
/// marked later. It never loses a mark.
#[tokio::test]
async fn text_published_early_may_gain_a_mark_and_never_loses_one() -> TestResult {
    let mut chunks = recording(english(
        "now for the part in the middle that we did not like",
    ));
    chunks[0] = turkish(Some(990_000), Told::Whole(MISHEARD));
    let watcher = Watcher::publishing();
    let (kept, _) = run(
        &Recogniser::new(chunks, None),
        &Checkpoints::default(),
        &watcher,
    )
    .await??;
    let steps = watcher.steps()?;
    assert_eq!(steps.first(), Some(&(1, vec![])));
    assert_eq!(marked(kept.run.chunks()), [0]);
    for pair in steps.windows(2) {
        assert!(pair[0].1.iter().all(|mark| pair[1].1.contains(mark)));
    }
    Ok(())
}

/// A resumed run reads every answer back, the second one included, and comes
/// to the same verdicts without asking the recognizer anything.
#[tokio::test]
async fn a_resume_reaches_the_same_transcript_and_asks_nothing_again() -> TestResult {
    let third = turkish(Some(539_012), Told::FirstHalf(MISHEARD));
    let checkpoints = Checkpoints::default();
    let first = Recogniser::new(recording(third.clone()), None);
    let (first_run, _) = run(&first, &checkpoints, &Watcher::default()).await??;
    let resumed = Recogniser::new(recording(third.clone()), None);
    let (second_run, used) = run(&resumed, &checkpoints, &Watcher::publishing()).await??;
    assert_eq!(used.reused, 6);
    assert_eq!(resumed.asked(), (0, 0, 0));
    assert_eq!(second_run, first_run);

    // One that stopped before the last chunks hears only those.
    checkpoints.discard(4);
    checkpoints.discard(5);
    let rest = Recogniser::new(recording(third), None);
    let (third_run, used) = run(&rest, &checkpoints, &Watcher::default()).await??;
    assert_eq!(used.reused, 4);
    assert_eq!(rest.asked(), (2, 0, 0));
    assert_eq!(third_run, first_run);
    Ok(())
}

/// The six-chunk recording in English, transcribed over and over: each run says
/// what a person says of the language, over the whole or over a part.
struct Session {
    source: SourceSegment,
    newest: Option<TranscriptRevision>,
    runs: u32,
}

impl Session {
    fn new() -> Built<Self> {
        Ok(Self {
            source: SourceSegment::whole_file(
                SourceSegmentId::parse("sgm_0123456789abcdef")?,
                MediaTime::from_micros(155 * SECOND),
            )?,
            newest: None,
            runs: 0,
        })
    }

    /// The language a run over `asked` (seconds; `None` for the whole) has when
    /// the person says `choice`, and where it comes from.
    fn given(
        &self,
        asked: Option<(u64, u64)>,
        choice: LanguageChoice,
    ) -> Built<Option<GivenLanguage>> {
        Ok(choice.over(self.newest.as_ref(), self.range(asked)?))
    }

    fn range(&self, asked: Option<(u64, u64)>) -> Built<TimeRange> {
        let asked = asked.map(|(from, to)| stretch(from, to)).transpose()?;
        Ok(retranscription_range(
            self.newest.as_ref(),
            asked,
            self.source.range(),
        ))
    }

    /// Runs over `asked` and makes the result the newest revision.
    async fn transcribe(
        &mut self,
        asked: Option<(u64, u64)>,
        choice: LanguageChoice,
    ) -> Built<Option<GivenLanguage>> {
        self.transcribe_as(asked, choice, vec![Self::said(); 6])
            .await
    }

    fn said() -> Said {
        Said {
            heard: "en",
            words: "so we go on with the part that they had asked about",
            sure: Some(980_000),
            told: Told::Whole(
                "и мы продолжаем ту часть о которой нас спрашивали на прошлой неделе",
            ),
        }
    }

    /// [`Self::transcribe`] with what each chunk of the run answers.
    async fn transcribe_as(
        &mut self,
        asked: Option<(u64, u64)>,
        choice: LanguageChoice,
        chunks: Vec<Said>,
    ) -> Built<Option<GivenLanguage>> {
        let given = self.given(asked, choice)?;
        let range = self.range(asked)?;
        let recogniser = Recogniser::new(chunks, given.map(|given| given.language));
        let (transcription, _) = run_over(
            &self.source,
            range,
            &recogniser,
            &Checkpoints::default(),
            &Watcher::default(),
        )
        .await??;
        self.runs += 1;
        let revision = build_asr_revision(AsrRevisionRequest {
            session_id: &SessionId::parse("ses_0123456789abcdef")?,
            source_id: &SourceId::from_sha256(DIGEST)?,
            source_segment: &self.source,
            number: NonZeroU32::new(self.runs).ok_or("zero")?,
            transcription,
            splice: self.newest.as_ref().map(|base| RevisionSplice {
                base,
                replaced_range: range,
            }),
        })?;
        self.newest = Some(revision);
        Ok(given)
    }
}

/// `job start --first` transcribes a window and then the whole recording on top
/// of it. Given a language, both runs are given it; given none, the whole run
/// finds its own. A later run that says nothing keeps a given language and says
/// that it did, and `auto` drops it.
#[tokio::test]
async fn a_given_language_carries_over_and_says_so_and_auto_drops_it() -> TestResult {
    let english = LanguageChoice::Given(SpokenLanguage::ENGLISH);
    let code = |given: Option<GivenLanguage>| given.map(|given| (given.code(), given.source));
    let mut session = Session::new()?;
    session
        .transcribe(Some((50, 80)), LanguageChoice::Unsaid)
        .await?;
    assert_eq!(session.given(None, LanguageChoice::Unsaid)?, None);

    for _ in 0..2 {
        let first = session.transcribe(None, english).await?;
        assert_eq!(code(first), Some(("en", LanguageSource::Given)));
    }
    let kept = session.transcribe(None, LanguageChoice::Unsaid).await?;
    assert_eq!(code(kept), Some(("en", LanguageSource::Inherited)));
    let again = session.given(None, LanguageChoice::Unsaid)?;
    assert_eq!(code(again), Some(("en", LanguageSource::Inherited)));

    assert_eq!(
        session.transcribe(None, LanguageChoice::Detected).await?,
        None
    );
    assert_eq!(session.given(None, LanguageChoice::Unsaid)?, None);
    Ok(())
}

/// A language given for a part holds for that part and no further: one answer
/// named as Russian must not make Russian of the recording.
#[tokio::test]
async fn a_language_given_for_a_part_stays_with_the_part() -> TestResult {
    let unsaid = LanguageChoice::Unsaid;
    let english = LanguageChoice::Given(SpokenLanguage::ENGLISH);
    let russian = LanguageChoice::parse("ru").ok_or("not a language")?;
    let part = Some((50, 80));
    let code = |given: Option<GivenLanguage>| given.map(GivenLanguage::code);

    let mut session = Session::new()?;
    session.transcribe(None, english).await?;
    assert_eq!(code(session.given(part, unsaid)?), Some("en"));
    session.transcribe(part, russian).await?;
    assert_eq!(code(session.given(None, unsaid)?), Some("en"), "the whole");
    assert_eq!(code(session.given(part, unsaid)?), Some("ru"), "the part");
    assert_eq!(code(session.given(Some((65, 70)), unsaid)?), Some("ru"));
    assert_eq!(code(session.given(Some((100, 140)), unsaid)?), Some("en"));

    // The same part again, where the first request was widened to whole
    // segments: the simplest repeat keeps the language.
    let mut session = Session::new()?;
    session.transcribe(None, english).await?;
    let widened = Some((60, 80));
    assert_eq!(session.range(widened)?, stretch(56, 80)?);
    session.transcribe(widened, russian).await?;
    assert_eq!(code(session.given(widened, unsaid)?), Some("ru"));

    let mut session = Session::new()?;
    session.transcribe(None, unsaid).await?;
    session.transcribe(part, russian).await?;
    assert_eq!(
        session.given(None, unsaid)?,
        None,
        "the whole was given none"
    );

    let mut session = Session::new()?;
    session.transcribe(part, russian).await?;
    assert_eq!(
        session.given(None, unsaid)?,
        None,
        "nothing covers the whole"
    );
    Ok(())
}

/// A revision does not say which of the runs it carries text of is newer, so
/// where two that cover the range were given different languages, none is
/// inherited and the run finds its own.
#[tokio::test]
async fn earlier_runs_that_disagree_give_nothing() -> TestResult {
    let unsaid = LanguageChoice::Unsaid;
    let english = LanguageChoice::Given(SpokenLanguage::ENGLISH);
    let russian = LanguageChoice::parse("ru").ok_or("not a language")?;
    for (second, wanted) in [(russian, None), (english, Some("en")), (unsaid, None)] {
        let mut session = Session::new()?;
        session.transcribe(Some((0, 100)), english).await?;
        session.transcribe(Some((50, 155)), second).await?;
        session
            .transcribe(Some((125, 155)), LanguageChoice::Detected)
            .await?;
        assert_eq!(
            session
                .given(Some((66, 72)), unsaid)?
                .map(GivenLanguage::code),
            wanted,
            "{second:?}"
        );
    }
    Ok(())
}

/// The case the agreement is for: a run with `auto` could not read a stretch,
/// so the first run's text is still there, and listed first. Following it would
/// bring back a language the person has dropped.
#[tokio::test]
async fn a_dropped_language_does_not_come_back_through_text_that_was_kept() -> TestResult {
    let mut session = Session::new()?;
    session
        .transcribe(None, LanguageChoice::Given(SpokenLanguage::ENGLISH))
        .await?;
    let mut chunks = vec![Session::said(); 6];
    chunks[0].words = UNPLACEABLE;
    session
        .transcribe_as(None, LanguageChoice::Detected, chunks)
        .await?;
    let russian = LanguageChoice::parse("ru").ok_or("not a language")?;
    session.transcribe(Some((50, 80)), russian).await?;

    let newest = session.newest.as_ref().ok_or("no revision")?;
    let given: Vec<_> = newest
        .inherited()
        .iter()
        .map(|inherited| match inherited.provenance() {
            TranscriptProvenance::LocalAsr(run) => run.given_language().map(GivenLanguage::code),
            TranscriptProvenance::Imported { .. } => None,
        })
        .collect();
    assert_eq!(given, [Some("en"), None], "both runs' text is still there");
    assert_eq!(session.given(None, LanguageChoice::Unsaid)?, None);
    Ok(())
}
