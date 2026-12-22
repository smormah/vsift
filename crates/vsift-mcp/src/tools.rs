//! The tool catalogue (ADR 0039 section 3): each tool's name, the one CLI
//! command it runs, its description for an assistant, its input schema, and
//! how its typed arguments become that command's argument list.
//!
//! Arguments are built, never parsed: each parameter maps to one flag, written
//! as `--name=value` so that a value starting with `-` stays a value, and the
//! positionals follow `--` (section 2). No client text ever becomes a command
//! or flag name.

use std::{ffi::OsString, path::Path, time::Duration};

use serde::Deserialize;
use serde_json::{Map, Value, json};
use vsift_contract::CommandName;

/// The largest draft `handoff_check` passes on: the CLI's own limit for a
/// draft report (128 KiB of UTF-8), so a larger one is refused before any
/// command runs.
pub(crate) const MAX_DRAFT_BYTES: usize = 128 * 1024;

/// How the report `handoff_check` writes for the CLI opens its one block: the
/// fence and info string `handoff check` looks for.
const DRAFT_REPORT_OPEN: &[u8] = b"```vsift-handoff\n";

/// How that report closes its block.
const DRAFT_REPORT_CLOSE: &[u8] = b"\n```\n";

/// The report `handoff check` reads for `draft` (#703): the draft as compact
/// JSON, the one fenced `vsift-handoff` block of a report that holds nothing
/// else, so the command checks it as it checks a person's report and stays
/// the only checker. Compact JSON is one line that starts with `{` (serde
/// escapes every line break inside a string), so nothing in the draft can
/// close the fence. The bound is the draft's own, serialised, as the tool's
/// description states; the fence's few bytes beyond it meet the command's own
/// limit and its own refusal.
fn draft_report(draft: Map<String, Value>) -> Result<Vec<u8>, Refusal> {
    let json = serde_json::to_vec(&Value::Object(draft)).map_err(|_| Refusal::Schema)?;
    if json.len() > MAX_DRAFT_BYTES {
        return Err(Refusal::DraftTooLarge);
    }
    let mut report =
        Vec::with_capacity(DRAFT_REPORT_OPEN.len() + json.len() + DRAFT_REPORT_CLOSE.len());
    report.extend_from_slice(DRAFT_REPORT_OPEN);
    report.extend_from_slice(&json);
    report.extend_from_slice(DRAFT_REPORT_CLOSE);
    Ok(report)
}

/// The longest range one `speakers` call labels: 60 minutes of the recording,
/// in microseconds. Diarization takes about a twelfth of the range on a hosted
/// runner (`docs/planning/speaker-labels-evaluation.md` section 6.4), so an
/// hour holds the assistant for about 5 to 8 minutes; the CLI's own cap of two
/// hours stays the person's (the planner's ruling on Q3b, 2026-12-05).
pub(crate) const MAX_SPEAKER_RANGE_MICROS: u64 = 60 * 60 * 1_000_000;

/// One tool of MCP contract 1. The set is closed: adding a tool is an
/// additive change of the contract, and removing or renaming one is
/// contract 2 (ADR 0039 section 9).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolName {
    /// `ingest <path>`: opens a local recording as a disposable session.
    OpenRecording,
    /// `job start <session> --mode watched|queued`: answers at once.
    StartTranscription,
    /// `job status <job>`.
    JobStatus,
    /// `transcript get <session>`.
    TranscriptGet,
    /// `search <session>`.
    Search,
    /// `frame get <session>`, with the frame attached as an image.
    FrameGet,
    /// `ocr <session>`: the one `explicit` tool (decision D3).
    Ocr,
    /// `ocr search <session>`.
    OcrSearch,
    /// `transcript speakers <session>` over at most 60 minutes.
    Speakers,
    /// `transcript name-speaker <session>`: the second `explicit` tool, gated
    /// by its description as `ocr` is.
    NameSpeaker,
    /// `handoff skeleton <session>`.
    HandoffSkeleton,
    /// `handoff check --session <session>`, the draft on standard input as
    /// the one block of a report.
    HandoffCheck,
    /// `session status <session>`.
    SessionStatus,
    /// `session close <session>`: the only deletion the server exposes.
    SessionClose,
}

impl ToolName {
    /// Every tool, in the order `tools/list` answers them.
    pub const ALL: [Self; 14] = [
        Self::OpenRecording,
        Self::StartTranscription,
        Self::JobStatus,
        Self::TranscriptGet,
        Self::Search,
        Self::FrameGet,
        Self::Ocr,
        Self::OcrSearch,
        Self::Speakers,
        Self::NameSpeaker,
        Self::HandoffSkeleton,
        Self::HandoffCheck,
        Self::SessionStatus,
        Self::SessionClose,
    ];

    /// The tool's public name, as clients call it.
    #[must_use]
    pub const fn identifier(self) -> &'static str {
        match self {
            Self::OpenRecording => "open_recording",
            Self::StartTranscription => "start_transcription",
            Self::JobStatus => "job_status",
            Self::TranscriptGet => "transcript_get",
            Self::Search => "search",
            Self::FrameGet => "frame_get",
            Self::Ocr => "ocr",
            Self::OcrSearch => "ocr_search",
            Self::Speakers => "speakers",
            Self::NameSpeaker => "name_speaker",
            Self::HandoffSkeleton => "handoff_skeleton",
            Self::HandoffCheck => "handoff_check",
            Self::SessionStatus => "session_status",
            Self::SessionClose => "session_close",
        }
    }

    /// The tool named `name`, if the catalogue has one.
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|tool| tool.identifier() == name)
    }

    /// The one CLI command the tool runs. The skill's command policy is held
    /// against this (ADR 0039 section 7).
    #[must_use]
    pub const fn command(self) -> CommandName {
        match self {
            Self::OpenRecording => CommandName::Ingest,
            Self::StartTranscription => CommandName::JobStart,
            Self::JobStatus => CommandName::JobStatus,
            Self::TranscriptGet => CommandName::TranscriptGet,
            Self::Search => CommandName::Search,
            Self::FrameGet => CommandName::FrameGet,
            Self::Ocr => CommandName::Ocr,
            Self::OcrSearch => CommandName::OcrSearch,
            Self::Speakers => CommandName::TranscriptSpeakers,
            Self::NameSpeaker => CommandName::TranscriptNameSpeaker,
            Self::HandoffSkeleton => CommandName::HandoffSkeleton,
            Self::HandoffCheck => CommandName::HandoffCheck,
            Self::SessionStatus => CommandName::SessionStatus,
            Self::SessionClose => CommandName::SessionClose,
        }
    }

    /// Whether the tool only reads (an annotation; clients treat it as a hint).
    #[must_use]
    pub const fn read_only(self) -> bool {
        matches!(
            self,
            Self::JobStatus
                | Self::TranscriptGet
                | Self::Search
                | Self::OcrSearch
                | Self::HandoffSkeleton
                | Self::HandoffCheck
                | Self::SessionStatus
        )
    }

    /// Whether the tool may make a change that is not additive: only
    /// `session_close`, which stops the session's running work and ends the
    /// session the assistant opened for good (ADR 0039 section 7, amended
    /// 2026-12-14: it deletes nothing; the files go at `session clean`).
    #[must_use]
    pub const fn destructive(self) -> bool {
        matches!(self, Self::SessionClose)
    }

    /// How long the command may take before the server ends it: the command's
    /// own bound plus a margin. `start_transcription` waits for its runner's
    /// 10 s handshake at most (ADR 0039 section 2).
    pub(crate) const fn deadline(self) -> Duration {
        match self {
            // A long recording's copy into the session.
            Self::OpenRecording => Duration::from_hours(1),
            Self::StartTranscription => Duration::from_secs(30),
            // At most 200 frames read by the OCR runner.
            Self::Ocr => Duration::from_mins(30),
            // The CLI's own diarization deadline for the longest range this
            // tool takes (10 minutes plus twice the range: 130 minutes), plus
            // a margin, so the CLI's deadline is the one that ends it.
            Self::Speakers => Duration::from_mins(135),
            Self::FrameGet => Duration::from_mins(5),
            Self::JobStatus
            | Self::TranscriptGet
            | Self::Search
            | Self::OcrSearch
            | Self::NameSpeaker
            | Self::HandoffSkeleton
            | Self::HandoffCheck
            | Self::SessionStatus
            | Self::SessionClose => Duration::from_mins(2),
        }
    }

    /// Whether the answer's frames are attached as images (section 5).
    pub(crate) const fn attaches_frames(self) -> bool {
        matches!(self, Self::FrameGet)
    }

    /// Whether the answer attaches the skill's check image (#711): the
    /// skeleton is where an assistant states its image access.
    pub(crate) const fn attaches_check_image(self) -> bool {
        matches!(self, Self::HandoffSkeleton)
    }

    /// Whether a valid answer hands back the block it checked, for the
    /// assistant to end its reply with.
    pub(crate) const fn returns_checked_block(self) -> bool {
        matches!(self, Self::HandoffCheck)
    }

    /// The description an assistant reads: when to use the tool, what it
    /// costs, and its limits.
    #[must_use]
    #[allow(
        clippy::too_many_lines,
        reason = "one exhaustive match keeps every tool's published description in one place"
    )]
    pub const fn description(self) -> &'static str {
        match self {
            Self::OpenRecording => {
                "Open a local recording (a screen recording, walkthrough or demo) that the person named, \
                 as a disposable VSift session. Give the absolute path exactly as the person gave it; a \
                 relative path is refused. Optionally give a subtitle file (.srt or .vtt) they supplied. \
                 Call it once per investigation; the answer's data.session_id is the session every \
                 other tool takes. Copying a long recording can take a while. Then call \
                 start_transcription."
            }
            Self::StartTranscription => {
                "Start transcribing the whole recording in the background. It answers at once with the \
                 prepare job's id (data.job.job_id); it never waits for the transcript. While it runs, \
                 read and search what is already transcribed with transcript_get and search (the \
                 answer is partial and says what is still pending), and follow its progress with \
                 job_status. In the default watched mode the transcript runs first and is published in \
                 parts as it goes; until its first part is published a read answers BUSY (not available \
                 yet) naming the job: call job_status and read again once its transcript stream shows \
                 published_until_us. \
                 The video's visual index is built after the transcript. first_from_us and first_to_us (at most 30 minutes apart) transcribe \
                 the moment the person asked about first. mode queued waits its turn behind other \
                 recordings. terms (only words the person named) helps the recognizer spell them; \
                 parts that hold a term or read like the list are marked prompt_flags, to check \
                 against the audio. Call it once per session."
            }
            Self::JobStatus => {
                "How far a transcription job is: its state, how much of the recording is published \
                 (published_until_us), the speed and an estimate of the time left. data.streams lists \
                 the job's steps in the order they run (first, transcript, visual); a stream is \
                 not_started until the steps before it end. Read-only. Poll it at a modest \
                 pace; there are no progress notifications."
            }
            Self::TranscriptGet => {
                "Read transcript segments between from_us and to_us (microseconds of the recording), \
                 pages of 20 by default and 100 at most (limit); follow data.next_cursor as cursor. \
                 Run search first and read around its hits. While the transcription runs the answer is \
                 partial: pending_ranges are not yet transcribed and are not silence, and \
                 data.since.since_token (on the last page) passed as since returns only what was \
                 published after it. Before the transcript's first part is published the read answers \
                 BUSY, \"The transcript is not available yet.\", naming the job in affected_ids: that is \
                 waiting, not a failure; call job_status and read again, no sooner than retry_after_ms. \
                 view defaults \
                 to brief (each segment's ids, times and text); view full adds every field. Cite \
                 segments by their ids and times. A segment marked language_suspected, \
                 repetition_suspected or prompt_flags may be wrong: say so when you use it."
            }
            Self::Search => {
                "Search the transcript for literal words (at most 256 bytes; never a pattern). Whole \
                 words match first, then part of a hyphenated name or code (ZX finds ZX-5, match part), \
                 then part of a word (inves finds investigation: match word_start, inside_word, or \
                 inside_number for part of a number, last). A part-word hit is not the word asked for: \
                 quote the segment's own word. Pages of 20 by default and \
                 100 at most (limit), followed by cursor; an optional from_us and to_us range; since follows a \
                 transcription that is still running (the answer is then partial), and before its first \
                 part is published the search answers BUSY as transcript_get does. view defaults to brief. \
                 Read the hits' surroundings with transcript_get before citing them. Hits carry the \
                 same marks as transcript_get's segments."
            }
            Self::FrameGet => {
                "Get the exact video frame at at_us (microseconds; select at-or-after, the default, or \
                 displayed-at) or a visual candidate's own frame, with the frame attached as a PNG \
                 image at the video's own resolution. Look at the image before you cite it: in a \
                 handoff, set a visual citation's pixels_inspected to true only for a frame whose image \
                 you looked at; handoff_check rests on that declaration. A frame larger than the \
                 inline limit is not attached; the answer names its evidence id. Works while a \
                 transcription runs."
            }
            Self::Ocr => {
                "Read the text on screen with the optional OCR runner. Use it only when the person asked \
                 for on-screen text in this conversation: it costs minutes of CPU on a long recording. \
                 At most max_frames frames a call (1 to 200, default 40), over an optional from_us and \
                 to_us range; then use ocr_search. It fails with a remediation when the OCR runner is \
                 not installed; relay that to the person."
            }
            Self::OcrSearch => {
                "Search the on-screen text that ocr has read, for literal words, matched as search \
                 matches the transcript: whole words first, then part of a hyphenated name or code \
                 (match part), then part of a word (match word_start, inside_word, inside_number). \
                 Each hit cites its frame, time and region. read_on is the frame a hit's text was \
                 read on; with reuse similar or frames_similar above 0 it may be out of date: open the \
                 hit's frame (frame_get) before stating a number or a name. The answer is partial, and says how much was read, until ocr \
                 has read every planned frame: text on a frame not read cannot be found. After a \
                 quick reading it stays partial (frames_read_quickly): read again with reading complete \
                 only if the person needs exact text. Pages with limit and cursor. Read-only."
            }
            Self::Speakers => {
                "Label the transcript's segments by voice (S1, S2...) between from_us and to_us, at \
                 most 60 minutes apart, with the optional speaker-diarization engine. Use it only when \
                 the question is who said what. It costs about 5 to 8 seconds per minute of the range, \
                 several minutes for an hour. Label once, over the stretch the question needs (the whole \
                 recording if it is an hour or less). Give speakers \
                 only when the person said how many people speak. Labels are provisional (S2, by \
                 voice), never who the person is; transcript_get and search then show them, and a \
                 segment can have no confident speaker. A new call replaces the labels and names of an \
                 earlier call in every read, and labels of different calls are not linked. While the \
                 transcription still runs it is refused (BUSY): call job_status with the job in \
                 affected_ids and call again once that job has ended. It fails with a remediation when \
                 the engine is not installed; relay that to the person."
            }
            Self::NameSpeaker => {
                "Record the name the person gave for a speaker label (S1, S2...), or remove it with \
                 clear. Use it only for a name the person gave in this conversation for that label; \
                 never a name you inferred from a voice, the screen or the words. Reads then show it \
                 as the name with its label, named by the user, and search's speaker takes the name. \
                 Name speakers after the labelling call you will keep: a later speakers call replaces \
                 the labels, and the names recorded on them do not carry over. Writes only inside the \
                 session."
            }
            Self::HandoffSkeleton => {
                "Get a valid handoff report that states nothing yet, with the session's ids filled in, \
                 for the person's question (one line, at most 500 characters). Fill it in instead of \
                 writing the JSON from scratch, then check it with handoff_check. The answer also shows \
                 VSift's check image: if you can see it, set capabilities.image_access to verified and \
                 capabilities.image_check_code to exactly the characters it shows; if you cannot see \
                 it, leave image_access unavailable. Read-only."
            }
            Self::HandoffCheck => {
                "Check a draft handoff (draft: the handoff JSON object, as handoff_skeleton gives it in \
                 data.handoff, filled in; at most 128 KiB) against the handoff schema and the session: \
                 every cited segment and evidence id must exist in it, and a claim that rests on visual \
                 evidence needs a citation whose pixels_inspected is true. It checks the JSON as the \
                 report's vsift-handoff block, so a finding's line is that block's line; the prose you \
                 write around the block is not checked, so keep local paths, links and hidden characters \
                 out of it too. image_check_code is the code shown in the check image that \
                 handoff_skeleton attaches. Fix what it reports and check again. When the draft is \
                 valid, the answer gives the exact block it checked. If the draft says the session is \
                 closed, call session_close next. Then end your final message with that block, \
                 unchanged, after your own account of the findings, never a summary or a rewrite in \
                 its place; check again after any change. Read-only."
            }
            Self::SessionStatus => {
                "The session's state, its source, its transcript revisions and its jobs. Call it first \
                 after a context reset to find your place again. Read-only."
            }
            Self::SessionClose => {
                "Close the session you opened with open_recording. Do this only when the person asks \
                 you to; otherwise leave it open, so they can check the citations and ask more. Close \
                 it after handoff_check found your report valid. Closing stops any transcription still \
                 running in it and ends the session for good: no tool can read it again. Its files \
                 stay on the disk until the person runs vsift session clean; the recording itself is \
                 never touched. Close only your own session."
            }
        }
    }

    /// The tool's input schema, as `tools/list` publishes it. Frozen by the
    /// contract tests: a change here is a change of MCP contract 1.
    #[must_use]
    #[allow(
        clippy::too_many_lines,
        reason = "one exhaustive match keeps every tool's published schema in one place"
    )]
    pub fn input_schema(self) -> Map<String, Value> {
        let (properties, required) = match self {
            Self::OpenRecording => (
                json!({
                    "path": {"type": "string", "description": "Absolute path of the local recording the person named."},
                    "transcript": {"type": "string", "description": "Absolute path of a subtitle file (.srt or .vtt) the person supplied."},
                    "transcript_offset_us": {"type": "integer", "description": "Signed microseconds added to every subtitle time to reach the recording's time; needs transcript."}
                }),
                vec!["path"],
            ),
            Self::StartTranscription => (
                json!({
                    "session": session_property(),
                    "mode": {"type": "string", "enum": ["watched", "queued"], "default": "watched", "description": "watched runs now in the background; queued waits its turn behind other recordings."},
                    "first_from_us": {"type": "integer", "minimum": 0, "description": "Start of a moment to transcribe first; needs first_to_us."},
                    "first_to_us": {"type": "integer", "minimum": 0, "description": "End of that moment, at most 30 minutes after first_from_us."},
                    "terms": {"type": "array", "items": {"type": "string"}, "minItems": 1, "maxItems": 32, "description": "Names and words the person said the recording uses (product names, people, technical terms), each its own string, to spell them right. Give them only when the person named them and expects them to be said: a term never said can turn a nearby ordinary word into one of its words, unmarked. A whole term can also appear where nobody said it; such parts are marked prompt_flags. At most 32 terms, 64 bytes each, 200 bytes in all."},
                    "language": {"type": "string", "description": "The language spoken in the recording, a lower-case code such as en, de or pt, or auto. Give it only when the person said which language it is."}
                }),
                vec!["session"],
            ),
            Self::JobStatus => (
                json!({
                    "job": {"type": "string", "description": "A job id (job_...) that start_transcription or session_status gave."}
                }),
                vec!["job"],
            ),
            Self::TranscriptGet => (
                json!({
                    "session": session_property(),
                    "from_us": {"type": "integer", "minimum": 0, "description": "Inclusive start, in microseconds; may be left out with since."},
                    "to_us": {"type": "integer", "minimum": 0, "description": "Exclusive end, in microseconds; may be left out with since."},
                    "since": {"type": "string", "description": "data.since.since_token of an earlier answer: only what was published after it."},
                    "cursor": {"type": "string", "description": "data.next_cursor of the previous page."},
                    "limit": limit_property(),
                    "revision": {"type": "string", "description": "A transcript revision (trv_...) to read instead of the newest."},
                    "view": view_property()
                }),
                vec!["session"],
            ),
            Self::Search => (
                json!({
                    "session": session_property(),
                    "query": query_property(),
                    "from_us": {"type": "integer", "minimum": 0, "description": "Inclusive start of the range searched; needs to_us."},
                    "to_us": {"type": "integer", "minimum": 0, "description": "Exclusive end of the range searched; needs from_us."},
                    "since": {"type": "string", "description": "data.since.since_token of an earlier answer: only hits published after it."},
                    "cursor": {"type": "string", "description": "data.next_cursor of the previous page."},
                    "limit": limit_property(),
                    "revision": {"type": "string", "description": "A transcript revision (trv_...) to search instead of the newest."},
                    "speaker": {"type": "string", "description": "Only segments with this speaker label (S1, S2...) or with a name recorded with name_speaker; needs speakers to have run."},
                    "view": view_property()
                }),
                vec!["session", "query"],
            ),
            Self::FrameGet => (
                json!({
                    "session": session_property(),
                    "at_us": {"type": "integer", "minimum": 0, "description": "The time of the frame, in microseconds; or give candidate."},
                    "candidate": {"type": "string", "description": "A visual candidate id (vcd_...): its own frame."},
                    "select": {"type": "string", "enum": ["at-or-after", "displayed-at"], "description": "With at_us: the first frame at or after it (default), or the frame on screen at it."},
                    "tolerance_us": {"type": "integer", "minimum": 0, "maximum": 10_000_000, "description": "With at_us: how far the frame may lie from it; defaults to 1000000."}
                }),
                vec!["session"],
            ),
            Self::Ocr => (
                json!({
                    "session": session_property(),
                    "from_us": {"type": "integer", "minimum": 0, "description": "Inclusive start of the range read; needs to_us."},
                    "to_us": {"type": "integer", "minimum": 0, "description": "Exclusive end of the range read; needs from_us."},
                    "max_frames": {"type": "integer", "minimum": 1, "maximum": 200, "description": "Most frames this call reads; defaults to 40."},
                    "reading": {"type": "string", "enum": ["complete", "quick"], "default": "complete", "description": "complete reads every line. quick may miss a small change such as one digit: use it only when the person asked for a quicker look."}
                }),
                vec!["session"],
            ),
            Self::OcrSearch => (
                json!({
                    "session": session_property(),
                    "query": query_property(),
                    "from_us": {"type": "integer", "minimum": 0, "description": "Inclusive start of the range searched; needs to_us."},
                    "to_us": {"type": "integer", "minimum": 0, "description": "Exclusive end of the range searched; needs from_us."},
                    "cursor": {"type": "string", "description": "data.next_cursor of the previous page."},
                    "limit": limit_property()
                }),
                vec!["session", "query"],
            ),
            Self::Speakers => (
                json!({
                    "session": session_property(),
                    "from_us": {"type": "integer", "minimum": 0, "description": "Inclusive start of the range labelled, in microseconds."},
                    "to_us": {"type": "integer", "minimum": 0, "description": "Exclusive end of the range labelled: at most 60 minutes (3600000000) after from_us, and not past the recording's end."},
                    "speakers": {"type": "integer", "minimum": 1, "maximum": 16, "description": "How many people speak, only when the person said so; otherwise the engine counts."},
                    "revision": {"type": "string", "description": "A transcript revision (trv_...) to label instead of the newest."}
                }),
                vec!["session", "from_us", "to_us"],
            ),
            Self::NameSpeaker => (
                json!({
                    "session": session_property(),
                    "label": {"type": "string", "description": "The speaker label to name, such as S2."},
                    "name": {"type": "string", "description": "The name exactly as the person gave it, 1 to 128 bytes; give either name or clear."},
                    "clear": {"type": "boolean", "description": "true removes the label's name; give either name or clear."},
                    "revision": {"type": "string", "description": "A transcript revision (trv_...) whose newest speaker labels are named, instead of the newest revision."}
                }),
                vec!["session", "label"],
            ),
            Self::HandoffSkeleton => (
                json!({
                    "session": session_property(),
                    "question": {"type": "string", "description": "The person's question in your own words: one line, 1 to 500 characters."}
                }),
                vec!["session", "question"],
            ),
            Self::HandoffCheck => (
                json!({
                    "session": session_property(),
                    "draft": {"type": "object", "description": "The handoff JSON object: handoff_skeleton's data.handoff, filled in (at most 128 KiB serialised)."}
                }),
                vec!["session", "draft"],
            ),
            Self::SessionStatus | Self::SessionClose => {
                (json!({"session": session_property()}), vec!["session"])
            }
        };
        let mut schema = Map::new();
        schema.insert("type".to_owned(), Value::from("object"));
        schema.insert("properties".to_owned(), properties);
        schema.insert(
            "required".to_owned(),
            Value::from(
                required
                    .into_iter()
                    .map(Value::from)
                    .collect::<Vec<Value>>(),
            ),
        );
        schema.insert("additionalProperties".to_owned(), Value::Bool(false));
        schema
    }
}

fn session_property() -> Value {
    json!({"type": "string", "description": "The session id (ses_...) that open_recording gave."})
}

fn query_property() -> Value {
    json!({"type": "string", "description": "Literal words, at most 256 bytes; never a pattern."})
}

fn limit_property() -> Value {
    json!({"type": "integer", "minimum": 1, "maximum": 100, "description": "Items per page; defaults to 20."})
}

fn view_property() -> Value {
    json!({"type": "string", "enum": ["brief", "full"], "default": "brief", "description": "brief (the default here) keeps each item's ids, times and text; full adds every field."})
}

/// Why a call was refused before any command ran. Each is answered as a v1
/// `INVALID_ARGUMENT` failure with a fixed remediation; none repeats the value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Refusal {
    /// The arguments do not match the tool's input schema.
    Schema,
    /// A path is not absolute.
    RelativePath,
    /// A path starts with two separators: a network share, a device or a
    /// verbatim path.
    NotLocalPath,
    /// A value holds a NUL character, which no command argument can carry.
    NulCharacter,
    /// The draft is larger than the CLI accepts.
    DraftTooLarge,
    /// A `speakers` range is longer than one call labels.
    SpeakerRangeTooLong,
    /// A term of `start_transcription` holds a comma, which would split it
    /// into two terms on the command line (ADR 0040).
    CommaInTerm,
}

impl Refusal {
    /// Every refusal.
    pub(crate) const ALL: [Self; 7] = [
        Self::Schema,
        Self::RelativePath,
        Self::NotLocalPath,
        Self::NulCharacter,
        Self::DraftTooLarge,
        Self::SpeakerRangeTooLong,
        Self::CommaInTerm,
    ];

    /// The fixed remediation the failure carries.
    pub(crate) const fn remediation(self) -> &'static str {
        match self {
            Self::Schema => {
                "The arguments do not match this tool's input schema (tools/list): check the names, \
                 types and required members, then call it again."
            }
            Self::RelativePath => {
                "Give the absolute path of the file the person named. The server's working folder is \
                 chosen by the client, so a relative path is refused rather than resolved."
            }
            Self::NotLocalPath => {
                "This server opens only files on a local drive: a network share, a device path or a \
                 path that starts with two slashes or backslashes is refused. Copy the recording to a \
                 local drive and give that path, or have the person run the VSift CLI on it."
            }
            Self::NulCharacter => "A value holds a NUL character, which no argument can carry.",
            Self::DraftTooLarge => {
                "The draft is larger than 128 KiB; shorten it and check it again."
            }
            Self::SpeakerRangeTooLong => {
                "One speakers call labels at most 60 minutes of the recording: give from_us and to_us \
                 at most 3600000000 apart, around the moment the question is about. A person can label \
                 up to two hours at once with the VSift CLI."
            }
            Self::CommaInTerm => {
                "Give each of terms as its own string, with no comma inside it: [\"Lexeme Forms\", \"SQL\"]."
            }
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.remediation())
    }
}

impl std::error::Error for Refusal {}

/// One command to run: its argument list (without the operator options,
/// which the runner adds), its standard input, and the tool it answers for.
#[derive(Debug)]
pub(crate) struct Invocation {
    /// The tool that asked.
    pub(crate) tool: ToolName,
    /// The command words, `--json`, the flags, `--` and the positionals.
    pub(crate) arguments: CommandLine,
    /// The bytes for the command's standard input (`handoff_check`'s draft,
    /// as a report).
    pub(crate) input: Option<Vec<u8>>,
}

/// A command line in the shape section 2 fixes: the command's words, then
/// `--json` and the operator options, then `--name=value` flags, then `--`
/// and the positionals.
#[derive(Debug, Default)]
pub(crate) struct CommandLine {
    words: Vec<&'static str>,
    flags: Vec<OsString>,
    positionals: Vec<OsString>,
}

impl CommandLine {
    fn new(words: &[&'static str]) -> Self {
        Self {
            words: words.to_vec(),
            ..Self::default()
        }
    }

    fn flag(&mut self, name: &'static str, value: &str) -> Result<(), Refusal> {
        refuse_nul(value)?;
        self.flags.push(OsString::from(format!("--{name}={value}")));
        Ok(())
    }

    fn number(&mut self, name: &'static str, value: impl std::fmt::Display) {
        self.flags.push(OsString::from(format!("--{name}={value}")));
    }

    fn optional(&mut self, name: &'static str, value: Option<&str>) -> Result<(), Refusal> {
        value.map_or(Ok(()), |value| self.flag(name, value))
    }

    fn optional_number(&mut self, name: &'static str, value: Option<impl std::fmt::Display>) {
        if let Some(value) = value {
            self.number(name, value);
        }
    }

    fn path(&mut self, name: &'static str, value: &str) -> Result<(), Refusal> {
        absolute(value)?;
        let mut flag = OsString::from(format!("--{name}="));
        flag.push(value);
        self.flags.push(flag);
        Ok(())
    }

    fn switch(&mut self, name: &'static str) {
        self.flags.push(OsString::from(format!("--{name}")));
    }

    fn positional(&mut self, value: &str) -> Result<(), Refusal> {
        refuse_nul(value)?;
        self.positionals.push(OsString::from(value));
        Ok(())
    }

    /// The whole argument list, with `operator` (the caller's
    /// `--session-root` and `--host-isolation`) after `--json`.
    pub(crate) fn assemble(&self, operator: &[OsString]) -> Vec<OsString> {
        let mut arguments: Vec<OsString> = self.words.iter().map(OsString::from).collect();
        arguments.push(OsString::from("--json"));
        arguments.extend(operator.iter().cloned());
        arguments.extend(self.flags.iter().cloned());
        arguments.push(OsString::from("--"));
        arguments.extend(self.positionals.iter().cloned());
        arguments
    }
}

fn refuse_nul(value: &str) -> Result<(), Refusal> {
    if value.contains('\0') {
        Err(Refusal::NulCharacter)
    } else {
        Ok(())
    }
}

/// A path the server passes on: absolute, and local. A path that starts with
/// two separators (`\\host\share`, `\\?\UNC\...`, `\\.\device`, `\\?\C:\...`,
/// `//host/share`) is refused on every system: on Windows the first forms
/// reach the network (an SMB connection, which can hand the person's
/// credentials to that host) or a device, and none is a recording a person
/// names from a local folder. The CLI itself is unchanged, since there the
/// person typed the path (the planner's review of #662, condition 1).
fn absolute(value: &str) -> Result<(), Refusal> {
    refuse_nul(value)?;
    let separators = value
        .chars()
        .take(2)
        .filter(|character| matches!(character, '/' | '\\'))
        .count();
    if separators == 2 {
        return Err(Refusal::NotLocalPath);
    }
    if Path::new(value).is_absolute() {
        Ok(())
    } else {
        Err(Refusal::RelativePath)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenRecording {
    path: String,
    transcript: Option<String>,
    transcript_offset_us: Option<i64>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum TranscriptionMode {
    Watched,
    Queued,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StartTranscription {
    session: String,
    mode: Option<TranscriptionMode>,
    first_from_us: Option<u64>,
    first_to_us: Option<u64>,
    terms: Option<Vec<String>>,
    language: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JobStatus {
    job: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum View {
    Brief,
    Full,
}

impl View {
    const fn identifier(view: Option<Self>) -> &'static str {
        match view {
            // Brief is this server's default (decision D6).
            None | Some(Self::Brief) => "brief",
            Some(Self::Full) => "full",
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TranscriptGet {
    session: String,
    from_us: Option<u64>,
    to_us: Option<u64>,
    since: Option<String>,
    cursor: Option<String>,
    limit: Option<u16>,
    revision: Option<String>,
    view: Option<View>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    session: String,
    query: String,
    from_us: Option<u64>,
    to_us: Option<u64>,
    since: Option<String>,
    cursor: Option<String>,
    limit: Option<u16>,
    revision: Option<String>,
    speaker: Option<String>,
    view: Option<View>,
}

#[derive(Clone, Copy, Deserialize)]
enum Select {
    #[serde(rename = "at-or-after")]
    AtOrAfter,
    #[serde(rename = "displayed-at")]
    DisplayedAt,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FrameGet {
    session: String,
    at_us: Option<u64>,
    candidate: Option<String>,
    select: Option<Select>,
    tolerance_us: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ocr {
    session: String,
    from_us: Option<u64>,
    to_us: Option<u64>,
    max_frames: Option<u16>,
    reading: Option<Reading>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Reading {
    Complete,
    Quick,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OcrSearch {
    session: String,
    query: String,
    from_us: Option<u64>,
    to_us: Option<u64>,
    cursor: Option<String>,
    limit: Option<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LabelSpeakers {
    session: String,
    from_us: u64,
    to_us: u64,
    speakers: Option<u8>,
    revision: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NameSpeaker {
    session: String,
    label: String,
    name: Option<String>,
    clear: Option<bool>,
    revision: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HandoffSkeleton {
    session: String,
    question: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct HandoffCheck {
    session: String,
    draft: Map<String, Value>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SessionOnly {
    session: String,
}

fn decode<T: for<'de> Deserialize<'de>>(
    arguments: Option<Map<String, Value>>,
) -> Result<T, Refusal> {
    serde_json::from_value(Value::Object(arguments.unwrap_or_default()))
        .map_err(|_| Refusal::Schema)
}

/// The command `tool` runs for `arguments`, or why it is refused.
#[allow(
    clippy::too_many_lines,
    reason = "one exhaustive match keeps every tool's mapping onto its command in one place"
)]
pub(crate) fn invocation(
    tool: ToolName,
    arguments: Option<Map<String, Value>>,
) -> Result<Invocation, Refusal> {
    let mut input = None;
    let line = match tool {
        ToolName::OpenRecording => {
            let request: OpenRecording = decode(arguments)?;
            let mut line = CommandLine::new(&["ingest"]);
            if let Some(transcript) = &request.transcript {
                line.path("transcript", transcript)?;
            }
            line.optional_number("transcript-offset", request.transcript_offset_us);
            absolute(&request.path)?;
            line.positional(&request.path)?;
            line
        }
        ToolName::StartTranscription => {
            let request: StartTranscription = decode(arguments)?;
            let mut line = CommandLine::new(&["job", "start"]);
            line.number(
                "mode",
                match request.mode {
                    None | Some(TranscriptionMode::Watched) => "watched",
                    Some(TranscriptionMode::Queued) => "queued",
                },
            );
            match (request.first_from_us, request.first_to_us) {
                (Some(from), Some(to)) => line.number("first", format!("{from}:{to}")),
                (None, None) => {}
                _ => return Err(Refusal::Schema),
            }
            // The command checks the list (ADR 0040 section 2) and refuses it
            // without echoing a term; a comma inside a term is refused here,
            // because joined it would read as two terms.
            if let Some(terms) = &request.terms {
                // The schema's `minItems`: an empty list is no list.
                if terms.is_empty() {
                    return Err(Refusal::Schema);
                }
                if terms.iter().any(|term| term.contains(',')) {
                    return Err(Refusal::CommaInTerm);
                }
                line.flag("terms", &terms.join(", "))?;
            }
            // The command checks the code and refuses another word.
            if let Some(language) = &request.language {
                line.flag("language", language)?;
            }
            line.positional(&request.session)?;
            line
        }
        ToolName::JobStatus => {
            let request: JobStatus = decode(arguments)?;
            let mut line = CommandLine::new(&["job", "status"]);
            line.positional(&request.job)?;
            line
        }
        ToolName::TranscriptGet => {
            let request: TranscriptGet = decode(arguments)?;
            let mut line = CommandLine::new(&["transcript", "get"]);
            line.optional_number("from", request.from_us);
            line.optional_number("to", request.to_us);
            line.optional("since", request.since.as_deref())?;
            line.optional("cursor", request.cursor.as_deref())?;
            line.optional_number("limit", request.limit);
            line.optional("revision", request.revision.as_deref())?;
            line.number("view", View::identifier(request.view));
            line.positional(&request.session)?;
            line
        }
        ToolName::Search => {
            let request: Search = decode(arguments)?;
            let mut line = CommandLine::new(&["search"]);
            line.flag("query", &request.query)?;
            line.optional_number("from", request.from_us);
            line.optional_number("to", request.to_us);
            line.optional("since", request.since.as_deref())?;
            line.optional("cursor", request.cursor.as_deref())?;
            line.optional_number("limit", request.limit);
            line.optional("revision", request.revision.as_deref())?;
            line.optional("speaker", request.speaker.as_deref())?;
            line.number("view", View::identifier(request.view));
            line.positional(&request.session)?;
            line
        }
        ToolName::FrameGet => {
            let request: FrameGet = decode(arguments)?;
            let mut line = CommandLine::new(&["frame", "get"]);
            line.optional_number("at", request.at_us);
            line.optional("candidate", request.candidate.as_deref())?;
            if let Some(select) = request.select {
                line.number(
                    "select",
                    match select {
                        Select::AtOrAfter => "at-or-after",
                        Select::DisplayedAt => "displayed-at",
                    },
                );
            }
            line.optional_number("tolerance-us", request.tolerance_us);
            line.positional(&request.session)?;
            line
        }
        ToolName::Ocr => {
            let request: Ocr = decode(arguments)?;
            let mut line = CommandLine::new(&["ocr"]);
            line.optional_number("from", request.from_us);
            line.optional_number("to", request.to_us);
            line.optional_number("max-frames", request.max_frames);
            if let Some(reading) = request.reading {
                line.number(
                    "reading",
                    match reading {
                        Reading::Complete => "complete",
                        Reading::Quick => "quick",
                    },
                );
            }
            line.positional(&request.session)?;
            line
        }
        ToolName::OcrSearch => {
            let request: OcrSearch = decode(arguments)?;
            let mut line = CommandLine::new(&["ocr", "search"]);
            line.flag("query", &request.query)?;
            line.optional_number("from", request.from_us);
            line.optional_number("to", request.to_us);
            line.optional("cursor", request.cursor.as_deref())?;
            line.optional_number("limit", request.limit);
            line.positional(&request.session)?;
            line
        }
        ToolName::Speakers => {
            let request: LabelSpeakers = decode(arguments)?;
            // A reversed range passes on, for the CLI to refuse as it refuses
            // a person's; only the length is this server's own bound.
            if request.to_us.saturating_sub(request.from_us) > MAX_SPEAKER_RANGE_MICROS {
                return Err(Refusal::SpeakerRangeTooLong);
            }
            let mut line = CommandLine::new(&["transcript", "speakers"]);
            line.number("from", request.from_us);
            line.number("to", request.to_us);
            line.optional_number("speakers", request.speakers);
            line.optional("revision", request.revision.as_deref())?;
            line.positional(&request.session)?;
            line
        }
        ToolName::NameSpeaker => {
            let request: NameSpeaker = decode(arguments)?;
            let mut line = CommandLine::new(&["transcript", "name-speaker"]);
            line.flag("label", &request.label)?;
            // Exactly one of a name and `clear: true`, as the CLI requires.
            match (request.name.as_deref(), request.clear.unwrap_or(false)) {
                (Some(name), false) => line.flag("name", name)?,
                (None, true) => line.switch("clear"),
                (Some(_), true) | (None, false) => return Err(Refusal::Schema),
            }
            line.optional("revision", request.revision.as_deref())?;
            line.positional(&request.session)?;
            line
        }
        ToolName::HandoffSkeleton => {
            let request: HandoffSkeleton = decode(arguments)?;
            let mut line = CommandLine::new(&["handoff", "skeleton"]);
            line.flag("question", &request.question)?;
            line.positional(&request.session)?;
            line
        }
        ToolName::HandoffCheck => {
            let request: HandoffCheck = decode(arguments)?;
            let mut line = CommandLine::new(&["handoff", "check"]);
            line.flag("session", &request.session)?;
            input = Some(draft_report(request.draft)?);
            line
        }
        ToolName::SessionStatus | ToolName::SessionClose => {
            let request: SessionOnly = decode(arguments)?;
            let mut line = CommandLine::new(if tool == ToolName::SessionStatus {
                &["session", "status"]
            } else {
                &["session", "close"]
            });
            line.positional(&request.session)?;
            line
        }
    };
    Ok(Invocation {
        tool,
        arguments: line,
        input,
    })
}

#[cfg(test)]
mod tests;
