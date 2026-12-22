//! Fuzz target bodies for the parsers of untrusted input (ADR 0016, decision 6).
//!
//! Every target is a plain function over bytes, so the libFuzzer entry points in
//! `fuzz_targets/` (nightly, scheduled CI) and the stable replay tests in
//! `tests/replay.rs` (every seed, on any toolchain) run exactly the same code.
//!
//! A target reaches its parser only through the crate's published API, the same
//! surface the infrastructure crate's own integration tests use. A parser may
//! reject any input; a finding is a panic inside the parser or a broken
//! invariant on an accepted result, which the target reports as a typed
//! [`Violation`] rather than by panicking itself.

#![forbid(unsafe_code)]

use std::{collections::BTreeSet, error::Error, fmt, io::Cursor};

// The bundle target runs only where a private folder can be made without a
// platform call (Unix), so what only it uses is imported there only.
#[cfg(unix)]
use std::cell::RefCell;

#[cfg(unix)]
use sha2::{Digest, Sha256};
use vsift_application::EngineReading;
use vsift_contract::{
    BatchLine, BundleName, HandoffCheckData, HandoffChecker, JsonLimits, MAX_BATCH_LINES,
    MAX_BUNDLE_NAME_BYTES, MAX_HANDOFF_FINDINGS, MAX_HANDOFF_REPORT_BYTES, MAX_INPUT_PATH_BYTES,
    MAX_INPUT_PATH_COMPONENTS, MAX_REQUEST_STEPS, RelativeInputPath, SavedSetupPlan, StepResult,
    StrictJsonError, WORK_REQUEST_LIMITS, WorkResult, WorkTarget, decode_batch_line,
    decode_strict_json, decode_work_request, validate_steps,
};
use vsift_domain::{
    AnchorSource, ArtifactId, CropRect, CursorToken, DownloadLimits, EvidenceId, FrameDimensions,
    JobId, LanguageTag, ListingTail, MAX_CUE_TEXT_BYTES, MAX_LISTED_FRAMES, MAX_MANAGED_KEY_BYTES,
    MAX_RECORD_ITEMS, MAX_RECORD_SELECTIONS, MAX_SCREEN_TEXT_CHARS, MAX_SCREEN_TEXT_FRAMES,
    MAX_SCREEN_TEXT_LINES, MAX_SCREEN_TEXT_LINES_PER_FRAME, MAX_SEARCH_QUERY_BYTES,
    MAX_SEARCH_TERMS, MAX_TRANSCRIPT_CUES, MAX_WINDOW_CANDIDATES, MIN_PART_WORD_CHARS,
    ManagedVersionKey, MediaStreamKind, MediaTime, OperationId, OperationKey, PlannedChunk,
    SearchMatch, SearchQuery, SessionId, Sha256Hex, SourceId, SourceSegmentId, SpeakerLabel,
    TimeRange, TranscriptFormat, TranscriptRevisionId, TranscriptSegmentId, VISUAL_FRAME_BYTES,
    VisualCandidate, VisualCandidateId, VisualChangePolicy, VisualHash, VisualIndexId,
    VisualIndexWindow, VisualSample, VisualWindow, VisualWindowOutcome, analyse_window,
    is_canonical_managed_key, normalise_search_parts, normalise_search_text,
    normalise_search_written, normalise_search_written_parts, validate_chunk_output,
};
use vsift_infrastructure::{
    ArchiveEntry, ArchiveEntryKind, ArchiveInventoryBounds, BatchFileError, BatchLine as FileLine,
    BatchLines, CgroupLimit, CgroupMembership, FrameListingWindow, MAX_ARCHIVE_ENTRIES,
    MAX_ARCHIVE_EXPANDED_BYTES, MAX_BZIP2_ARCHIVE_BYTES, MAX_CGROUP_DEPTH, MAX_DIAGNOSTIC_BYTES,
    MAX_GZIP_ARCHIVE_BYTES, MAX_LISTING_DIAGNOSTIC_BYTES, MAX_NET_DEV_BYTES, MAX_OS_RELEASE_BYTES,
    MAX_TAR_STREAM_BYTES, MAX_XZ_ARCHIVE_BYTES, MountDevice, NetworkInterfaces, RunnerImage,
    RunnerRun, SourceContainer, VisualSamplingWindow, WhisperOutputLimits, classify_mountinfo,
    classify_os_release, classify_root_mount, decode_chunk_checkpoint, decode_evidence_record,
    decode_job_record, decode_png_pixels, decode_request_record, decode_screen_text_index_record,
    decode_transcript_parts, decode_transcript_record, decode_visual_index_record,
    encode_chunk_checkpoint, encode_evidence_record, encode_job_record, encode_request_record,
    encode_screen_text_index_record, encode_transcript_part, encode_transcript_record,
    encode_visual_index_record, inspect_bzip2_tar_inventory, inspect_gzip_tar_inventory,
    inspect_tar_inventory, inspect_xz_tar_inventory, inspect_zip_inventory,
    inspect_zip_selected_files, is_safe_format_id, parse_ashowinfo_start, parse_cgroup_limit,
    parse_cpu_max, parse_ffprobe_metadata, parse_frame_listing, parse_frame_showinfo,
    parse_net_dev, parse_png_sequence, parse_proc_cgroup, parse_quick_runner_output,
    parse_runner_description, parse_runner_output_carried, parse_supplied_transcript,
    parse_visual_samples, parse_whisper_full_json, parse_ytdlp_info,
};
#[cfg(unix)]
use vsift_infrastructure::{BundleSourcePolicy, FilesystemSessionStore};

const UTF8_BOM: &[u8] = b"\xef\xbb\xbf";
const WEBVTT_SIGNATURE: &[u8] = b"WEBVTT";
/// Normalisation lowercases, which can turn one character into up to three
/// (only U+0130 grows beyond one) and never grows a character's UTF-8 form by
/// more than half; three times the input is a safe bound on the words' bytes.
const MAX_NORMALISED_GROWTH: usize = 3;
/// Window of the fixed chunk that whisper output is validated against: the
/// longest R0 chunk, so every in-bounds provider time is reachable.
const WHISPER_CHUNK_MICROS: u64 = 30_000_000;
const WHISPER_SOURCE_SEGMENT: &str = "sgm_0123456789abcdef";
/// Session every fuzzed visual-index record is decoded for; the seeds are
/// encoded for it.
pub const VISUAL_FUZZ_SESSION: &str = "ses_0123456789abcdef";
/// Session every fuzzed evidence record is decoded for: the session of the
/// frozen bundle example the seed copies.
pub const EVIDENCE_FUZZ_SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
/// Session every fuzzed screen-text record is decoded for: the session of the
/// frozen bundle example the seed copies.
pub const SCREEN_TEXT_FUZZ_SESSION: &str = "ses_0123456789abcdef";
/// The images every [`Target::OcrRunnerOutput`] run is parsed against: four
/// 1280x720 frames, as the recorded run under
/// `crates/vsift-infrastructure/tests/data/ocr_runner/` read them.
pub const OCR_FUZZ_IMAGES: [RunnerImage; 4] =
    [ocr_image(0), ocr_image(1), ocr_image(2), ocr_image(3)];
/// The frames of the carried lines a fuzzed runner run was handed (protocol 2's
/// `--carry`): none is an image of the run.
pub const OCR_FUZZ_CARRIED: [i64; 3] = [10, 11, 12];

const fn ocr_image(pts: i64) -> RunnerImage {
    RunnerImage {
        width: 1_280,
        height: 720,
        pts,
    }
}

/// The displayed frame every [`Target::CropRect`] outer rectangle is parsed
/// against: the 1440x900 frame of the domain's own crop tests.
pub const CROP_FRAME_WIDTH: u32 = 1_440;
/// See [`CROP_FRAME_WIDTH`].
pub const CROP_FRAME_HEIGHT: u32 = 900;
/// The visual-sampling window every input is parsed against: window 0 of a
/// 60 s source with its origin at zero, so every in-bounds timestamp is
/// reachable.
const VISUAL_WINDOW_MICROS: u64 = 60_000_000;
/// The frame listing every [`Target::FrameListing`] input is parsed against:
/// F01's stream (1/10240, origin zero) over `[0, 60 s)`, so every in-bounds
/// timestamp of a 20 fps listing is reachable.
const LISTING_TIME_BASE_DENOMINATOR: u32 = 10_240;
const LISTING_WINDOW_MICROS: u64 = 60_000_000;
/// What `FFmpeg` writes before an echoed metadata value at `-loglevel info`.
const ECHO_INDENT: &[u8] = b"    title           : ";

/// One fuzzed parser.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Target {
    /// `SubRip` import through `parse_supplied_transcript`.
    TranscriptSrt,
    /// `WebVTT` import through `parse_supplied_transcript`.
    TranscriptWebVtt,
    /// whisper.cpp `-ojf` output through `parse_whisper_full_json`, then the
    /// domain's chunk validation.
    WhisperFullJson,
    /// The stored transcript record (versions 1 and 2) through
    /// `decode_transcript_record`, as `bundle validate` reads it.
    TranscriptRecord,
    /// The parts of an open transcript revision (ADR 0033) through
    /// `decode_transcript_parts`, as a session read rebuilds the revision. The
    /// input is the parts in order, separated by the byte 0x1E (which a JSON
    /// text cannot hold unescaped).
    TranscriptPart,
    /// `FFprobe` metadata through `parse_ffprobe_metadata`, for both containers.
    FfprobeMetadata,
    /// yt-dlp's metadata through `parse_ytdlp_info`.
    YtdlpInfoJson,
    /// The `transcript get --cursor` continuation token through `CursorToken::parse`.
    TranscriptCursor,
    /// One visual window's `FFmpeg` output through `parse_visual_samples`, then
    /// the domain's window analysis. See [`visual_samples_input`] for the
    /// input layout.
    VisualSamples,
    /// The stored visual-index record through `decode_visual_index_record`,
    /// as a session read and `bundle validate` read it.
    VisualIndexRecord,
    /// The `search --query` text through `SearchQuery::parse`, then matched
    /// against segment text. The input is the query, a line feed, and the
    /// segment text.
    SearchQuery,
    /// Lines of on-screen text through `read_clock_face`, then the faces, one a
    /// frame in one place, through the clock model and its rollover search
    /// (ADR 0029). The input is the lines.
    ClockFace,
    /// `showinfo` and `ashowinfo` diagnostics through the single-frame and
    /// first-audio-sample parsers (`parse_frame_showinfo`,
    /// `parse_ashowinfo_start`). The input is the diagnostics.
    FrameShowinfo,
    /// A frame listing's `showinfo` diagnostics through `parse_frame_listing`,
    /// against a fixed 60 s window of F01's stream. The input is the diagnostics.
    FrameListing,
    /// An extraction run's standard output through `parse_png_sequence`. See
    /// [`png_sequence_input`] for the input layout.
    PngSequence,
    /// One stored evidence PNG through `decode_png_pixels`, which `changes`
    /// compares two frames with (ADR 0034). See [`png_pixels_input`] for the
    /// input layout.
    PngPixels,
    /// The stored evidence record through `decode_evidence_record`, as a
    /// session read and `bundle validate` read it (P09 PR 2).
    EvidenceRecord,
    /// The `crop --rect` text through `CropRect::parse`, then
    /// `CropRect::compose`. The input is an outer rectangle (parsed against a
    /// fixed 1440x900 frame), a line feed, and an inner rectangle (parsed
    /// against the outer one's size).
    CropRect,
    /// `/proc/self/mountinfo` text through `classify_mountinfo`, which decides
    /// whether a session root may claim OS-crash durability (P10, ADR 0020).
    /// The input is the table.
    Mountinfo,
    /// An `os-release` file through `classify_os_release`, which decides
    /// whether the host is the qualified Ubuntu 24.04 (P10 PR 4). The input
    /// is the file.
    OsRelease,
    /// A worker request (`job run --request`, P11) through
    /// `vsift_contract::decode_work_request`. The input is the document.
    JobRequest,
    /// One line of a `job batch` file (P11) through
    /// `vsift_contract::decode_batch_line`. The input is the line.
    JobBatchLine,
    /// A stored job record (`job.json` v1, P10) through `decode_job_record`,
    /// as the store reads it for a fixed job and session (issue #180).
    JobRecord,
    /// A stored chunk checkpoint (`chunks/<ordinal>.json` v1, P10) through
    /// `decode_chunk_checkpoint`, as a resumed run reads ordinal 1 (issue #180).
    ChunkCheckpoint,
    /// The strict worker attestation's kernel files (P11 PR 2, ADR 0021
    /// section 8): the same bytes through `parse_proc_cgroup`, `parse_cpu_max`,
    /// `parse_cgroup_limit` and `parse_net_dev`. The input is the file.
    HostAttestation,
    /// A stored worker request record (`worker-requests/<bucket>/<op>.json`
    /// v1, P11 PR 3) through `decode_request_record` for a fixed operation
    /// id, then each recorded step and result through the contract's
    /// `StepResult::decode_recorded` and `WorkResult::decode_recorded`, as
    /// a continuation and a replay read them. The input is the record.
    RequestRecord,
    /// A whole `job batch` request file (P11 PR 4) through the reader
    /// `BatchLines` (`vsift-infrastructure`'s `batch_file`): counted, then
    /// read one bounded line at a time, under the production limits and
    /// under small ones the fuzzer reaches quickly; every line handed out is
    /// then decoded as `job batch` decodes it. The input is the file.
    JobBatchFile,
    /// A draft report through `vsift_contract::HandoffChecker::check_report`
    /// (`vsift handoff check`, P13 PR 5): block extraction, letter case,
    /// the subset schema validator, the handoff rules and the report-text
    /// rules. The input is the draft, as the command reads it.
    HandoffCheck,
    /// A saved `setup plan --json` result handed back to `setup install`
    /// (P14 PR 4): the bounded strict decode of `vsift_contract`, then
    /// `SavedSetupPlan::validate_envelope`. The input is the file.
    SetupPlan,
    /// A retained bundle's `bundle.json` and artifacts through
    /// `FilesystemSessionStore::validate_bundle`, the check of `vsift bundle
    /// validate` (P14 PR 4). See [`bundle_manifest_input`] for the input layout.
    BundleManifest,
    /// A raw tar stream through `inspect_tar_inventory`, the bounded header
    /// review a managed archive passes before anything is extracted (P14
    /// PR 4). The input is the stream.
    TarInventory,
    /// A gzip stream through `inspect_gzip_tar_inventory` (P14 PR 4). The
    /// input is the compressed file.
    GzipTarInventory,
    /// An xz stream through `inspect_xz_tar_inventory` (P14 PR 4). The input
    /// is the compressed file.
    XzTarInventory,
    /// The public identifier types and keys that command-line values and
    /// stored records are parsed into, held to an independent statement of
    /// each grammar (P14 PR 4). The input is the text.
    Identifiers,
    /// The relative input path of a worker request and a retained bundle's
    /// name, held to an independent statement of their grammars (P14 PR 4,
    /// SEC-07). The input is the text.
    InputPath,
    /// A zip archive through `inspect_zip_inventory`, then the first regular
    /// entry through `inspect_zip_selected_files` with a digest it cannot
    /// have, which must never be accepted (ADR 0032). The input is the
    /// archive.
    ZipInventory,
    /// A bzip2 stream through `inspect_bzip2_tar_inventory` (ADR 0032). The
    /// input is the compressed file.
    Bzip2TarInventory,
    /// The OCR runner's standard output (0.3.0, ADR 0030) through
    /// `parse_runner_output_carried` and `parse_quick_runner_output` for [`OCR_FUZZ_IMAGES`] and
    /// [`OCR_FUZZ_CARRIED`] carried lines, and the same bytes through
    /// `parse_runner_description`. The input is the output.
    OcrRunnerOutput,
    /// The stored screen-text index record (0.3.0, ADR 0030) through
    /// `decode_screen_text_index_record`, as a session read and `bundle
    /// validate` read it. The input is the record.
    ScreenTextIndexRecord,
}

impl Target {
    /// Every target, in the order CI runs them.
    pub const ALL: [Self; 39] = [
        Self::TranscriptSrt,
        Self::TranscriptWebVtt,
        Self::WhisperFullJson,
        Self::TranscriptRecord,
        Self::FfprobeMetadata,
        Self::YtdlpInfoJson,
        Self::TranscriptCursor,
        Self::VisualSamples,
        Self::VisualIndexRecord,
        Self::SearchQuery,
        Self::ClockFace,
        Self::FrameShowinfo,
        Self::FrameListing,
        Self::PngSequence,
        Self::PngPixels,
        Self::EvidenceRecord,
        Self::CropRect,
        Self::Mountinfo,
        Self::OsRelease,
        Self::JobRequest,
        Self::JobBatchLine,
        Self::JobRecord,
        Self::ChunkCheckpoint,
        Self::HostAttestation,
        Self::RequestRecord,
        Self::JobBatchFile,
        Self::HandoffCheck,
        Self::SetupPlan,
        Self::BundleManifest,
        Self::TarInventory,
        Self::GzipTarInventory,
        Self::XzTarInventory,
        Self::Identifiers,
        Self::InputPath,
        Self::ZipInventory,
        Self::Bzip2TarInventory,
        Self::OcrRunnerOutput,
        Self::ScreenTextIndexRecord,
        Self::TranscriptPart,
    ];

    /// The target's `cargo fuzz` name, which is also its seed directory name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TranscriptSrt => "transcript_srt",
            Self::TranscriptWebVtt => "transcript_webvtt",
            Self::WhisperFullJson => "whisper_full_json",
            Self::TranscriptRecord => "transcript_record",
            Self::FfprobeMetadata => "ffprobe_metadata",
            Self::YtdlpInfoJson => "ytdlp_info_json",
            Self::TranscriptCursor => "transcript_cursor",
            Self::VisualSamples => "visual_samples",
            Self::VisualIndexRecord => "visual_index_record",
            Self::SearchQuery => "search_query",
            Self::ClockFace => "clock_face",
            Self::FrameShowinfo => "frame_showinfo",
            Self::FrameListing => "frame_listing",
            Self::PngSequence => "png_sequence",
            Self::PngPixels => "png_pixels",
            Self::EvidenceRecord => "evidence_record",
            Self::CropRect => "crop_rect",
            Self::Mountinfo => "mountinfo",
            Self::OsRelease => "os_release",
            Self::JobRequest => "job_request",
            Self::JobBatchLine => "job_batch_line",
            Self::JobRecord => "job_record",
            Self::ChunkCheckpoint => "chunk_checkpoint",
            Self::HostAttestation => "host_attestation",
            Self::RequestRecord => "request_record",
            Self::JobBatchFile => "job_batch_file",
            Self::HandoffCheck => "handoff_check",
            Self::SetupPlan => "setup_plan",
            Self::BundleManifest => "bundle_manifest",
            Self::TarInventory => "tar_inventory",
            Self::GzipTarInventory => "gzip_tar_inventory",
            Self::XzTarInventory => "xz_tar_inventory",
            Self::Identifiers => "identifiers",
            Self::InputPath => "input_path",
            Self::ZipInventory => "zip_inventory",
            Self::Bzip2TarInventory => "bzip2_tar_inventory",
            Self::OcrRunnerOutput => "ocr_runner_output",
            Self::ScreenTextIndexRecord => "screen_text_index_record",
            Self::TranscriptPart => "transcript_part",
        }
    }

    /// Runs the parser over `data` and checks the invariants of an accepted result.
    ///
    /// # Errors
    ///
    /// Returns the first [`Violation`]. A parser rejecting `data` is not a violation.
    pub fn check(self, data: &[u8]) -> Result<(), Violation> {
        match self {
            Self::TranscriptSrt => check_srt(data),
            Self::TranscriptWebVtt => check_webvtt(data),
            Self::WhisperFullJson => check_whisper_full_json(data),
            Self::TranscriptRecord => check_transcript_record(data),
            Self::FfprobeMetadata => check_ffprobe_metadata(data),
            Self::YtdlpInfoJson => check_ytdlp_info(data),
            Self::TranscriptCursor => check_transcript_cursor(data),
            Self::VisualSamples => check_visual_samples(data),
            Self::VisualIndexRecord => check_visual_index_record(data),
            Self::SearchQuery => check_search_query(data),
            Self::ClockFace => check_clock_face(data),
            Self::FrameShowinfo => check_frame_showinfo(data),
            Self::FrameListing => check_frame_listing(data),
            Self::PngSequence => check_png_sequence(data),
            Self::PngPixels => check_png_pixels(data),
            Self::EvidenceRecord => check_evidence_record(data),
            Self::CropRect => check_crop_rect(data),
            Self::Mountinfo => check_mountinfo(data),
            Self::OsRelease => check_os_release(data),
            Self::JobRequest => check_job_request(data),
            Self::JobBatchLine => check_job_batch_line(data),
            Self::JobRecord => check_job_record(data),
            Self::ChunkCheckpoint => check_chunk_checkpoint(data),
            Self::HostAttestation => check_host_attestation(data),
            Self::RequestRecord => check_request_record(data),
            Self::JobBatchFile => check_job_batch_file(data),
            Self::HandoffCheck => check_handoff_check(data),
            Self::SetupPlan => check_setup_plan(data),
            Self::BundleManifest => check_bundle_manifest(data),
            Self::TarInventory => check_tar_inventory(data),
            Self::GzipTarInventory => check_gzip_tar_inventory(data),
            Self::XzTarInventory => check_xz_tar_inventory(data),
            Self::Identifiers => check_identifiers(data),
            Self::InputPath => check_input_path(data),
            Self::ZipInventory => check_zip_inventory(data),
            Self::Bzip2TarInventory => check_bzip2_tar_inventory(data),
            Self::OcrRunnerOutput => check_ocr_runner_output(data),
            Self::ScreenTextIndexRecord => check_screen_text_index_record(data),
            Self::TranscriptPart => check_transcript_part(data),
        }
    }
}

/// An invariant an accepted parse result broke.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Violation {
    /// The harness's own fixed values were rejected; the target cannot run.
    HarnessSetup,
    /// A transcript was parsed as the other sidecar format.
    WrongTranscriptFormat,
    /// An accepted transcript has no cues or more than the cue bound.
    CueCountOutOfBounds,
    /// A cue does not end after it starts.
    CueNotPositive,
    /// A cue starts before its predecessor.
    CuesOutOfOrder,
    /// Cue or segment text is blank or longer than the cue-text bound.
    TextOutOfBounds,
    /// Plain cue text is longer, in total, than the sidecar it came from.
    TextLargerThanInput,
    /// Parsed whisper output exceeds its segment or token bound.
    WhisperOutputOutOfBounds,
    /// A validated whisper segment lies outside the chunk's source range, or
    /// validation produced more segments than the provider reported.
    ValidatedSegmentOutOfBounds,
    /// An accepted transcript record could not be encoded again.
    RecordNotReencodable,
    /// An accepted transcript record changed when encoded and decoded again.
    RecordRoundTripChanged,
    /// Parts were read back as a revision that is not open (ADR 0033).
    PartNotOpen,
    /// Accepted `FFprobe` metadata has a zero duration.
    ZeroDuration,
    /// Accepted `FFprobe` metadata repeats a stream index.
    DuplicateStreamIndex,
    /// A video stream lacks dimensions or another stream has them.
    DimensionsMismatch,
    /// A clock face or the clock model broke its own bounds (ADR 0029).
    ClockModelInvalid,
    /// Accepted metadata reports more recording-time tags than the probe
    /// names, one twice, the operator's source, or one away from the start.
    ClockTagsInvalid,
    /// Accepted yt-dlp metadata has no id, the wrong number of formats, or a
    /// format id that could leave the output folder or change a selection.
    YtdlpInfoInvalid,
    /// An accepted cursor did not decode to itself after encoding.
    CursorRoundTripChanged,
    /// Accepted visual samples do not match the decoded frames: another
    /// count, other pixels, unordered times or a time outside the window.
    VisualSamplesMismatch,
    /// The window analysis rejected accepted samples, or its result failed
    /// the index's own validation.
    VisualAnalysisInvalid,
    /// An accepted visual-index record could not be encoded again.
    VisualRecordNotReencodable,
    /// An accepted visual-index record changed in a round trip, or a window
    /// exceeds its candidate budget.
    VisualRecordRoundTripChanged,
    /// An accepted query is too long or has no words or too many, or a
    /// normalised word is empty, holds a character normalisation never keeps,
    /// or the words outgrow their text.
    SearchWordsOutOfBounds,
    /// Normalising a query's or text's normalised words again changed them.
    SearchNormalisationNotIdempotent,
    /// A match tier does not hold for the words it was decided on.
    SearchMatchInconsistent,
    /// Indented copies of the diagnostic lines, as `FFmpeg` echoes source
    /// metadata, changed what a diagnostics parser accepted (SEC-17).
    EchoedDiagnosticsChangedResult,
    /// An accepted frame listing holds too many frames, frames out of order,
    /// or frames or a covered range outside the listed window.
    ListingOutOfBounds,
    /// Accepted PNG images are not exactly the input, split into the
    /// expected number of images of the expected size.
    PngSequenceMismatch,
    /// Decoded pixels are not exactly three bytes per pixel, differ between
    /// two decodes of one input, or came from an image the PNG walker refuses.
    PngPixelsMismatch,
    /// An accepted evidence record could not be encoded again.
    EvidenceRecordNotReencodable,
    /// An accepted evidence record changed in a round trip, or holds more
    /// items or selections than its bound.
    EvidenceRecordRoundTripChanged,
    /// An accepted crop is outside its frame, has another canonical
    /// spelling, or composes to a rectangle that is not the inner one moved
    /// by the outer one's origin inside the frame.
    CropRectInvalid,
    /// The mount-table verdict depended on the device asked about in a way
    /// whole-table parsing forbids, or changed when the table was repeated.
    MountinfoInconsistent,
    /// The os-release verdict changed when a comment was appended or the
    /// file was repeated.
    OsReleaseInconsistent,
    /// An accepted job request broke its own bounds or step order, or
    /// decoded differently when decoded again or with whitespace appended.
    WorkRequestInconsistent,
    /// An accepted batch line was not the request its bytes decode to, or a
    /// blank line held more than whitespace.
    BatchLineInconsistent,
    /// An accepted job record could not be encoded again.
    JobRecordNotReencodable,
    /// An accepted job record changed in a round trip or names another job.
    JobRecordRoundTripChanged,
    /// An accepted checkpoint could not be encoded again.
    CheckpointNotReencodable,
    /// An accepted checkpoint changed in a round trip or is of another chunk.
    CheckpointRoundTripChanged,
    /// An accepted cgroup, limit or network file broke its bounds, did not
    /// read back from its canonical form, or changed its verdict when a line
    /// was added.
    HostAttestationInconsistent,
    /// An accepted request record could not be encoded again, changed in a
    /// round trip, or holds a recorded step or result that reads back but is
    /// not its own canonical form.
    RequestRecordInconsistent,
    /// The batch reader counted another number of lines than the file
    /// holds, refused a file within its limit or accepted one beyond it,
    /// handed out a line that is not the file's line of that number (or
    /// kept one over the bound, or refused one within it), numbered lines
    /// out of order, failed on an in-memory source, or read on after its end.
    BatchFileInconsistent,
    /// A handoff check changed when repeated, published a finding outside
    /// its grammar (a pointer or allowed value the draft could choose), or
    /// a verdict that disagrees with its errors or bounds.
    HandoffCheckInconsistent,
    /// An accepted saved setup plan exceeded the document budget, did not
    /// read back from its serialised form, or changed with whitespace added;
    /// or a size or nesting refusal was wrong about the bytes.
    SetupPlanInconsistent,
    /// A bundle check disagreed with itself, wrote to the bundle, or accepted
    /// a manifest whose facts are not the ones its bytes state.
    BundleInconsistent,
    /// An accepted archive inventory broke the stated archive rules: a path
    /// that is not portable, a duplicate, a link or special entry nothing
    /// reviewed, content on a directory, or more than the budget.
    ArchiveInventoryInconsistent,
    /// An identifier or key parser disagreed with the independent statement
    /// of its grammar, or did not read back its own canonical form.
    IdentifierInconsistent,
    /// The relative input path or bundle name parser disagreed with the
    /// independent statement of its grammar.
    InputPathInconsistent,
    /// An accepted runner output gave another number of readings than images,
    /// or a reading broke the runner's bounds (lines, text, score).
    OcrRunnerOutputInconsistent,
    /// An accepted screen-text record could not be encoded again, changed in a
    /// round trip, or broke an index bound.
    ScreenTextRecordInconsistent,
}

impl fmt::Display for Violation {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::HarnessSetup => "the harness's fixed values were rejected",
            Self::WrongTranscriptFormat => "the transcript was parsed as the other format",
            Self::CueCountOutOfBounds => "an accepted transcript has no cues or too many",
            Self::CueNotPositive => "a cue does not end after it starts",
            Self::CuesOutOfOrder => "a cue starts before its predecessor",
            Self::TextOutOfBounds => "text is blank or longer than the cue-text bound",
            Self::TextLargerThanInput => "cue text is larger than the sidecar",
            Self::WhisperOutputOutOfBounds => "parsed whisper output exceeds its bounds",
            Self::ValidatedSegmentOutOfBounds => "a validated segment is out of bounds",
            Self::RecordNotReencodable => "an accepted record could not be encoded again",
            Self::RecordRoundTripChanged => "an accepted record changed in a round trip",
            Self::PartNotOpen => "parts were read back as a revision that is not open",
            Self::ZeroDuration => "accepted metadata has a zero duration",
            Self::DuplicateStreamIndex => "accepted metadata repeats a stream index",
            Self::DimensionsMismatch => "stream dimensions do not match the stream kind",
            Self::ClockModelInvalid => "a clock face or the clock model broke its own bounds",
            Self::ClockTagsInvalid => "accepted metadata reports impossible recording-time tags",
            Self::YtdlpInfoInvalid => "accepted yt-dlp metadata broke its own rules",
            Self::CursorRoundTripChanged => "an accepted cursor changed in a round trip",
            Self::VisualSamplesMismatch => "accepted visual samples do not match the frames",
            Self::VisualAnalysisInvalid => "the window analysis of accepted samples is invalid",
            Self::VisualRecordNotReencodable => {
                "an accepted visual-index record could not be encoded again"
            }
            Self::VisualRecordRoundTripChanged => {
                "an accepted visual-index record changed in a round trip"
            }
            Self::SearchWordsOutOfBounds => "search words are empty, invalid or unbounded",
            Self::SearchNormalisationNotIdempotent => "normalising normalised words changed them",
            Self::SearchMatchInconsistent => "a search match does not hold for its words",
            Self::EchoedDiagnosticsChangedResult => {
                "echoed metadata lines changed a diagnostics parser's result"
            }
            Self::ListingOutOfBounds => "an accepted frame listing is out of bounds",
            Self::PngSequenceMismatch => "accepted PNG images do not match the output",
            Self::PngPixelsMismatch => "decoded pixels do not match the accepted image",
            Self::EvidenceRecordNotReencodable => {
                "an accepted evidence record could not be encoded again"
            }
            Self::EvidenceRecordRoundTripChanged => {
                "an accepted evidence record changed in a round trip or is unbounded"
            }
            Self::CropRectInvalid => "an accepted crop is outside its frame or not canonical",
            Self::MountinfoInconsistent => "the mount-table verdict is inconsistent",
            Self::OsReleaseInconsistent => "the os-release verdict is inconsistent",
            Self::WorkRequestInconsistent => "an accepted job request is inconsistent",
            Self::BatchLineInconsistent => "an accepted batch line is inconsistent",
            Self::JobRecordNotReencodable => "an accepted job record could not be encoded again",
            Self::JobRecordRoundTripChanged => "an accepted job record changed in a round trip",
            Self::CheckpointNotReencodable => "an accepted checkpoint could not be encoded again",
            Self::CheckpointRoundTripChanged => "an accepted checkpoint changed in a round trip",
            Self::HostAttestationInconsistent => {
                "an accepted kernel file broke its bounds or its canonical form"
            }
            Self::RequestRecordInconsistent => "an accepted request record is inconsistent",
            Self::BatchFileInconsistent => "the batch reader disagrees with the file's lines",
            Self::HandoffCheckInconsistent => {
                "a handoff check repeated differently or published a finding outside its grammar"
            }
            Self::SetupPlanInconsistent => {
                "a saved setup plan broke its budget or did not read back from its own form"
            }
            Self::BundleInconsistent => {
                "a bundle check was inconsistent, wrote to the bundle or accepted other facts than its bytes state"
            }
            Self::ArchiveInventoryInconsistent => {
                "an accepted archive inventory broke the archive rules"
            }
            Self::IdentifierInconsistent => {
                "an identifier parser disagrees with the statement of its grammar"
            }
            Self::InputPathInconsistent => {
                "an input path or bundle name parser disagrees with the statement of its grammar"
            }
            Self::OcrRunnerOutputInconsistent => {
                "an accepted OCR runner output broke its image count or its bounds"
            }
            Self::ScreenTextRecordInconsistent => {
                "an accepted screen-text record broke a bound or changed in a round trip"
            }
        })
    }
}

impl Error for Violation {}

/// libFuzzer entry: runs `target` and turns a [`Violation`] into a crash.
///
/// libFuzzer records an input only when the process crashes, so a broken
/// invariant must end the process. Aborting, rather than panicking, keeps the
/// harness within the repository's no-panic rule while giving libFuzzer the
/// same signal it receives from a panic inside a parser.
pub fn run(target: Target, data: &[u8]) {
    if let Err(violation) = target.check(data) {
        eprintln!("{}: {violation}", target.name());
        std::process::abort();
    }
}

fn without_bom(data: &[u8]) -> &[u8] {
    data.strip_prefix(UTF8_BOM).unwrap_or(data)
}

/// Feeds everything except `WebVTT`-signed input, so the fuzzer's effort stays
/// in the `SubRip` parser; the `WebVTT` target covers the rest.
fn check_srt(data: &[u8]) -> Result<(), Violation> {
    if without_bom(data).starts_with(WEBVTT_SIGNATURE) {
        return Ok(());
    }
    check_transcript(data, TranscriptFormat::Srt)
}

/// Adds the `WebVTT` signature when it is missing, so every input reaches the
/// `WebVTT` parser rather than being rejected as malformed `SubRip`.
fn check_webvtt(data: &[u8]) -> Result<(), Violation> {
    if without_bom(data).starts_with(WEBVTT_SIGNATURE) {
        return check_transcript(data, TranscriptFormat::WebVtt);
    }
    let mut signed = Vec::with_capacity(data.len().saturating_add(WEBVTT_SIGNATURE.len() + 1));
    signed.extend_from_slice(WEBVTT_SIGNATURE);
    signed.push(b'\n');
    signed.extend_from_slice(data);
    check_transcript(&signed, TranscriptFormat::WebVtt)
}

fn check_transcript(data: &[u8], expected: TranscriptFormat) -> Result<(), Violation> {
    let Ok(parsed) = parse_supplied_transcript(data) else {
        return Ok(());
    };
    if parsed.format() != expected {
        return Err(Violation::WrongTranscriptFormat);
    }
    let cues = parsed.cues();
    if cues.is_empty() || cues.len() > MAX_TRANSCRIPT_CUES {
        return Err(Violation::CueCountOutOfBounds);
    }
    let mut previous_start = 0_u64;
    let mut text_bytes = 0_usize;
    for cue in cues {
        let (start, end) = (cue.timing.start_micros(), cue.timing.end_micros());
        if end <= start {
            return Err(Violation::CueNotPositive);
        }
        if start < previous_start {
            return Err(Violation::CuesOutOfOrder);
        }
        previous_start = start;
        let text = cue.text.text();
        if text.trim().is_empty() || text.len() > MAX_CUE_TEXT_BYTES {
            return Err(Violation::TextOutOfBounds);
        }
        text_bytes = text_bytes.saturating_add(text.len());
    }
    // Markup removal and character references only ever shorten text.
    if text_bytes > data.len() {
        return Err(Violation::TextLargerThanInput);
    }
    Ok(())
}

fn check_whisper_full_json(data: &[u8]) -> Result<(), Violation> {
    let limits = WhisperOutputLimits::R0;
    let Ok(output) = parse_whisper_full_json(data, limits) else {
        return Ok(());
    };
    if output.segments.len() > limits.max_segments
        || output
            .segments
            .iter()
            .any(|segment| segment.tokens.len() > limits.max_tokens)
    {
        return Err(Violation::WhisperOutputOutOfBounds);
    }
    if output.segments.iter().any(|segment| {
        segment.text.as_ref().is_some_and(|text| {
            text.text().trim().is_empty() || text.text().len() > MAX_CUE_TEXT_BYTES
        })
    }) {
        return Err(Violation::TextOutOfBounds);
    }
    let window = TimeRange::new(
        MediaTime::from_micros(0),
        MediaTime::from_micros(WHISPER_CHUNK_MICROS),
    )
    .map_err(|_| Violation::HarnessSetup)?;
    let segment =
        SourceSegmentId::parse(WHISPER_SOURCE_SEGMENT).map_err(|_| Violation::HarnessSetup)?;
    let chunk = PlannedChunk::new(segment, 0, window);
    let reported = output.segments.len();
    let Ok(validated) = validate_chunk_output(&chunk, window, window, output) else {
        return Ok(());
    };
    if validated.segments().len() > reported
        || validated
            .segments()
            .iter()
            .any(|draft| draft.range().end() > window.end())
    {
        return Err(Violation::ValidatedSegmentOutOfBounds);
    }
    Ok(())
}

fn check_transcript_record(data: &[u8]) -> Result<(), Violation> {
    let Ok(revision) = decode_transcript_record(data) else {
        return Ok(());
    };
    let encoded =
        encode_transcript_record(&revision).map_err(|_| Violation::RecordNotReencodable)?;
    match decode_transcript_record(&encoded) {
        Ok(decoded) if decoded == revision => Ok(()),
        _ => Err(Violation::RecordRoundTripChanged),
    }
}

/// The separator of the parts in a [`Target::TranscriptPart`] input.
pub const TRANSCRIPT_PART_SEPARATOR: u8 = 0x1e;

fn check_transcript_part(data: &[u8]) -> Result<(), Violation> {
    let parts: Vec<&[u8]> = data
        .split(|byte| *byte == TRANSCRIPT_PART_SEPARATOR)
        .collect();
    let Ok(open) = decode_transcript_parts(&parts) else {
        return Ok(());
    };
    if open.revision.state() != vsift_domain::RevisionState::Open {
        return Err(Violation::PartNotOpen);
    }
    // The revision the parts make is one an encoder writes as a single part
    // and reads back unchanged.
    let whole = encode_transcript_part(
        &open.revision,
        &open.job_id,
        std::num::NonZeroU32::MIN,
        0,
        open.merge_rules,
    )
    .map_err(|_| Violation::RecordNotReencodable)?;
    match decode_transcript_parts(&[whole]) {
        Ok(read) if read.revision == open.revision && read.job_id == open.job_id => Ok(()),
        _ => Err(Violation::RecordRoundTripChanged),
    }
}

/// An accepted video names one format or a pair, each with an id that can
/// neither leave the output folder nor change phase 2's selection.
fn check_ytdlp_info(data: &[u8]) -> Result<(), Violation> {
    let Ok(video) = parse_ytdlp_info(data, DownloadLimits::DEFAULT) else {
        return Ok(());
    };
    if !matches!(video.formats.len(), 1 | 2)
        || video.video_id.is_empty()
        || !video
            .formats
            .iter()
            .all(|format| is_safe_format_id(&format.format_id))
    {
        return Err(Violation::YtdlpInfoInvalid);
    }
    Ok(())
}

fn check_ffprobe_metadata(data: &[u8]) -> Result<(), Violation> {
    for container in [SourceContainer::IsoMedia, SourceContainer::Matroska] {
        let Ok(description) = parse_ffprobe_metadata(data, container) else {
            continue;
        };
        if description.duration.as_micros() == 0 {
            return Err(Violation::ZeroDuration);
        }
        let mut indexes = BTreeSet::new();
        for stream in &description.streams {
            if !indexes.insert(stream.index) {
                return Err(Violation::DuplicateStreamIndex);
            }
            if (stream.kind == MediaStreamKind::Video) != stream.encoded_dimensions.is_some() {
                return Err(Violation::DimensionsMismatch);
            }
        }
        // Time anchoring (ADR 0029): at most the two named tags, never the
        // operator's source, each at the start of the timeline.
        if description.clock_tags.len() > 2
            || description.clock_tags.iter().any(|tag| {
                tag.source() == AnchorSource::Operator || tag.media_time().as_micros() != 0
            })
            || description
                .clock_tags
                .windows(2)
                .any(|pair| pair[0].source() == pair[1].source())
        {
            return Err(Violation::ClockTagsInvalid);
        }
    }
    Ok(())
}

fn check_transcript_cursor(data: &[u8]) -> Result<(), Violation> {
    let Ok(text) = std::str::from_utf8(data) else {
        return Ok(());
    };
    let Ok(token) = CursorToken::parse(text) else {
        return Ok(());
    };
    match CursorToken::parse(&token.encode()) {
        Ok(reparsed) if reparsed == token => Ok(()),
        _ => Err(Violation::CursorRoundTripChanged),
    }
}

/// Builds a [`Target::VisualSamples`] input: one byte with the number of
/// decoded frames, one byte from which each frame's uniform pixel value is
/// derived, then the diagnostics (`showinfo` text).
///
/// The fuzzer mutates the diagnostics freely while the frames stay cheap:
/// the target writes `count` frames of 9,216 bytes itself rather than
/// expecting megabytes of input.
#[must_use]
pub fn visual_samples_input(count: u8, pixel_seed: u8, stderr: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(stderr.len().saturating_add(2));
    data.push(count);
    data.push(pixel_seed);
    data.extend_from_slice(stderr);
    data
}

fn visual_frames(count: u8, pixel_seed: u8) -> Vec<u8> {
    let mut stdout = Vec::with_capacity(usize::from(count) * VISUAL_FRAME_BYTES);
    for frame in 0..count {
        stdout.extend(std::iter::repeat_n(
            pixel_seed.wrapping_add(frame.wrapping_mul(7)),
            VISUAL_FRAME_BYTES,
        ));
    }
    stdout
}

fn check_visual_samples(data: &[u8]) -> Result<(), Violation> {
    let [count, pixel_seed, stderr @ ..] = data else {
        return Ok(());
    };
    let stdout = visual_frames(*count, *pixel_seed);
    let end = MediaTime::from_micros(VISUAL_WINDOW_MICROS);
    let sampling = VisualSamplingWindow::new(0, 0, MediaTime::from_micros(0), end)
        .map_err(|_| Violation::HarnessSetup)?;
    let Ok(frames) = parse_visual_samples(&stdout, stderr, &sampling) else {
        return Ok(());
    };
    if frames.len() != usize::from(*count)
        || frames
            .iter()
            .zip(stdout.chunks(VISUAL_FRAME_BYTES))
            .any(|(frame, pixels)| frame.pixels.as_slice() != pixels || frame.time >= end)
        || frames.windows(2).any(|pair| match pair {
            [before, after] => before.time >= after.time,
            _ => false,
        })
    {
        return Err(Violation::VisualSamplesMismatch);
    }
    let window = VisualWindow::new(0, end).map_err(|_| Violation::HarnessSetup)?;
    let samples: Vec<VisualSample> = frames
        .iter()
        .map(|frame| VisualSample::from_gray(frame.time, &frame.pixels))
        .collect();
    let analysis = analyse_window(window, &samples, VisualChangePolicy::R0)
        .map_err(|_| Violation::VisualAnalysisInvalid)?;
    let mut candidates = Vec::with_capacity(analysis.candidates.len());
    for (position, draft) in analysis.candidates.into_iter().enumerate() {
        let id = VisualCandidateId::parse(format!("vcd_{position:032x}"))
            .map_err(|_| Violation::HarnessSetup)?;
        candidates.push(VisualCandidate::new(id, draft));
    }
    VisualIndexWindow::new(
        window,
        VisualWindowOutcome::Analysed {
            sample_count: analysis.sample_count,
            candidates,
            dropped_candidates: analysis.dropped_candidates,
            frameless_cells: analysis.frameless_cells,
        },
        VisualChangePolicy::R0,
    )
    .map_err(|_| Violation::VisualAnalysisInvalid)?;
    Ok(())
}

/// How many lines the images of a run took by similarity, by their own counts, or
/// `None` when an image wrote more such lines than it counted.
fn similar_lines(run: &RunnerRun) -> Option<usize> {
    let mut total = 0_usize;
    for reading in &run.readings {
        if let EngineReading::Lines {
            lines,
            lines_similar,
            ..
        } = reading
        {
            let written = lines.iter().filter(|line| line.origin.is_similar()).count();
            if written > *lines_similar {
                return None;
            }
            total = total.saturating_add(*lines_similar);
        }
    }
    Some(total)
}

fn check_ocr_runner_output(data: &[u8]) -> Result<(), Violation> {
    // The description parser must only accept or refuse, never panic.
    let _ = parse_runner_description(data);
    let complete = parse_runner_output_carried(data, &OCR_FUZZ_IMAGES, &OCR_FUZZ_CARRIED);
    let quick = parse_quick_runner_output(data, &OCR_FUZZ_IMAGES, &OCR_FUZZ_CARRIED);
    // A complete run takes no line by similarity, and a quick one takes all
    // that a complete one does, the same way.
    if let Ok(run) = &complete
        && (quick.as_ref() != Ok(run) || similar_lines(run) != Some(0))
    {
        return Err(Violation::OcrRunnerOutputInconsistent);
    }
    let Ok(run) = quick else {
        return Ok(());
    };
    // Lines to carry are those of one image, and only protocol 2 names them.
    if similar_lines(&run).is_none()
        || run.carry.len() > MAX_SCREEN_TEXT_LINES_PER_FRAME
        || (run.protocol < 2 && !run.carry.is_empty())
    {
        return Err(Violation::OcrRunnerOutputInconsistent);
    }
    let readings = run.readings;
    if readings.len() != OCR_FUZZ_IMAGES.len() {
        return Err(Violation::OcrRunnerOutputInconsistent);
    }
    for (at, reading) in readings.iter().enumerate() {
        // A line is recognised on its own image, or names an image before it
        // or the frame of a carried line.
        let known = |origin: i64| {
            OCR_FUZZ_CARRIED.contains(&origin)
                || OCR_FUZZ_IMAGES
                    .iter()
                    .take(at)
                    .any(|image| image.pts == origin)
        };
        if let EngineReading::Lines { lines, .. } = reading
            && (lines.len() > MAX_SCREEN_TEXT_LINES_PER_FRAME
                || lines.iter().any(|line| {
                    line.origin
                        .other_frame()
                        .is_some_and(|origin| !known(origin))
                        || line.confidence_basis_points > 10_000
                        || line.text.len() > MAX_SCREEN_TEXT_CHARS.saturating_mul(4)
                }))
        {
            return Err(Violation::OcrRunnerOutputInconsistent);
        }
    }
    Ok(())
}

fn check_screen_text_index_record(data: &[u8]) -> Result<(), Violation> {
    let session =
        SessionId::parse(SCREEN_TEXT_FUZZ_SESSION).map_err(|_| Violation::HarnessSetup)?;
    let Ok(index) = decode_screen_text_index_record(data, &session) else {
        return Ok(());
    };
    let lines: usize = index.frames().iter().map(|frame| frame.lines().len()).sum();
    if index.frames().len() > MAX_SCREEN_TEXT_FRAMES || lines > MAX_SCREEN_TEXT_LINES {
        return Err(Violation::ScreenTextRecordInconsistent);
    }
    let encoded = encode_screen_text_index_record(&index)
        .map_err(|_| Violation::ScreenTextRecordInconsistent)?;
    match decode_screen_text_index_record(&encoded, &session) {
        Ok(decoded) if decoded == index => Ok(()),
        _ => Err(Violation::ScreenTextRecordInconsistent),
    }
}

fn check_visual_index_record(data: &[u8]) -> Result<(), Violation> {
    let session = SessionId::parse(VISUAL_FUZZ_SESSION).map_err(|_| Violation::HarnessSetup)?;
    let Ok(index) = decode_visual_index_record(data, &session) else {
        return Ok(());
    };
    if index
        .windows()
        .iter()
        .any(|window| window.candidates().len() > MAX_WINDOW_CANDIDATES)
    {
        return Err(Violation::VisualRecordRoundTripChanged);
    }
    let encoded = encode_visual_index_record(&session, &index)
        .map_err(|_| Violation::VisualRecordNotReencodable)?;
    match decode_visual_index_record(&encoded, &session) {
        Ok(decoded) if decoded == index => Ok(()),
        _ => Err(Violation::VisualRecordRoundTripChanged),
    }
}

/// Words normalisation may keep: letters, digits and a decimal point.
fn is_search_word(word: &str) -> bool {
    !word.is_empty()
        && word
            .chars()
            .all(|character| character.is_alphanumeric() || character == '.')
}

/// Normalises `text`, checking the words are bounded, well formed and
/// unchanged by normalising them again.
fn checked_words(text: &str) -> Result<Vec<String>, Violation> {
    let words = normalise_search_text(text);
    let bytes: usize = words.iter().map(String::len).sum();
    if bytes > text.len().saturating_mul(MAX_NORMALISED_GROWTH)
        || !words.iter().all(|word| is_search_word(word))
    {
        return Err(Violation::SearchWordsOutOfBounds);
    }
    if normalise_search_text(&words.join(" ")) != words {
        return Err(Violation::SearchNormalisationNotIdempotent);
    }
    Ok(words)
}

fn check_clock_face(data: &[u8]) -> Result<(), Violation> {
    const SECONDS_PER_DAY: u32 = 86_400;
    let Ok(input) = std::str::from_utf8(data) else {
        return Ok(());
    };
    let Ok(dimensions) = vsift_domain::FrameDimensions::new(1920, 1080) else {
        return Err(Violation::HarnessSetup);
    };
    let Ok(region) = vsift_domain::TextRegion::new(1800, 1040, 60, 14, dimensions) else {
        return Err(Violation::HarnessSetup);
    };
    let mut reads = Vec::new();
    for (at, line) in input.lines().take(4_096).enumerate() {
        let Ok(face) = vsift_domain::read_clock_face(line) else {
            continue;
        };
        if face.second_of_day() >= SECONDS_PER_DAY {
            return Err(Violation::ClockModelInvalid);
        }
        if face.wraps() != face.reading().is_none() {
            return Err(Violation::ClockModelInvalid);
        }
        let (Ok(pts), Ok(step)) = (i64::try_from(at), u64::try_from(at)) else {
            return Ok(());
        };
        reads.push(vsift_domain::ClockRead {
            time: MediaTime::from_micros(step * 10_000_000),
            pts,
            region,
            face,
        });
    }
    let held = reads.len();
    let analysis = vsift_domain::analyse_reads(
        reads,
        vsift_domain::ClockRefusals::default(),
        MediaTime::from_micros(14_400_000_000),
    );
    let tracked: usize = analysis
        .clocks
        .iter()
        .map(vsift_domain::ScreenClock::read_count)
        .sum();
    if tracked > held {
        return Err(Violation::ClockModelInvalid);
    }
    for clock in &analysis.clocks {
        if clock
            .tightest_offset()
            .is_some_and(|offset| offset.width() <= 0)
        {
            return Err(Violation::ClockModelInvalid);
        }
    }
    let _ = analysis.next_reads();
    Ok(())
}

fn check_search_query(data: &[u8]) -> Result<(), Violation> {
    let Ok(input) = std::str::from_utf8(data) else {
        return Ok(());
    };
    let (query_text, text) = input.split_once('\n').unwrap_or((input, ""));
    let words = checked_words(text)?;
    let Ok(query) = SearchQuery::parse(query_text) else {
        return Ok(());
    };
    let terms = query.terms();
    if query_text.len() > MAX_SEARCH_QUERY_BYTES
        || terms.is_empty()
        || terms.len() > MAX_SEARCH_TERMS
        || checked_words(query_text)? != terms
    {
        return Err(Violation::SearchWordsOutOfBounds);
    }
    // The third tier reads every hyphen-joined word as its parts (ADR 0018's
    // note of 2026-12-03); a part is one of them, never a prefix or substring:
    // those are the part-word tiers after it (the note of 2026-12-15).
    let parts = normalise_search_parts(text);
    let phrase = terms.concat();
    let in_parts = (0..parts.len()).any(|start| {
        let mut joined = String::new();
        parts.iter().skip(start).any(|part| {
            joined.push_str(part);
            joined == phrase
        })
    });
    let every_part = terms
        .iter()
        .all(|term| words.contains(term) || parts.contains(term));
    let found = query.classify(text);
    let consistent = match found {
        // A phrase is a run of consecutive words, so it lies within them joined.
        Some(SearchMatch::Phrase) => words.concat().contains(&phrase),
        Some(SearchMatch::AllTerms) => terms.iter().all(|term| words.contains(term)),
        Some(SearchMatch::Part) => in_parts || every_part,
        // Every query word being a text word or part is at least a part
        // match; below that, the part-word tiers are what the written words
        // say (ADR 0018's note of 2026-12-15).
        Some(SearchMatch::WordStart | SearchMatch::InsideWord | SearchMatch::InsideNumber)
        | None => {
            !every_part && !in_parts && found == expected_part_word(&query, text, &words, &parts)
        }
    };
    if consistent {
        Ok(())
    } else {
        Err(Violation::SearchMatchInconsistent)
    }
}

/// An independent statement of the part-word tiers (ADR 0018's note of
/// 2026-12-15): every position of every written word is tried, a hyphen part
/// begins where the written parts say, and the query word found worst sets the
/// tier. The matcher instead searches the whole written text once per query
/// word and stops at the first word start.
fn expected_part_word(
    query: &SearchQuery,
    text: &str,
    words: &[String],
    parts: &[String],
) -> Option<SearchMatch> {
    let mut pieces = normalise_search_written_parts(text).into_iter();
    let located: Vec<(String, BTreeSet<usize>)> = normalise_search_written(text)
        .into_iter()
        .map(|word| {
            let mut starts = BTreeSet::new();
            let mut at = 0;
            while at < word.len() {
                let Some(piece) = pieces.next() else {
                    break;
                };
                starts.insert(at);
                at = at.saturating_add(piece.len());
            }
            (word, starts)
        })
        .collect();
    let mut worst = SearchMatch::WordStart;
    for (term, written) in query.terms().iter().zip(query.written_terms()) {
        let found = if words.contains(term) || parts.contains(term) {
            SearchMatch::WordStart
        } else if written.chars().count() < MIN_PART_WORD_CHARS {
            return None;
        } else {
            located
                .iter()
                .filter_map(|(word, starts)| best_occurrence(word, starts, written))
                .min()?
        };
        worst = worst.max(found);
    }
    Some(worst)
}

/// The best tier of `wanted` at any position of the written word `word`, whose
/// hyphen parts begin at `starts`.
fn best_occurrence(word: &str, starts: &BTreeSet<usize>, wanted: &str) -> Option<SearchMatch> {
    let bytes = word.as_bytes();
    let in_run = |at: usize| {
        bytes
            .get(at)
            .is_some_and(|byte| byte.is_ascii_digit() || *byte == b'.')
    };
    let cuts = |at: usize| {
        at.checked_sub(1)
            .is_some_and(|before| in_run(before) && in_run(at) && !starts.contains(&at))
    };
    word.char_indices()
        .map(|(start, _)| start)
        .filter(|&start| {
            word.get(start..)
                .is_some_and(|rest| rest.starts_with(wanted))
        })
        .map(|start| {
            let end = start.saturating_add(wanted.len());
            if cuts(start) || cuts(end) {
                SearchMatch::InsideNumber
            } else if starts.contains(&start) {
                SearchMatch::WordStart
            } else {
                SearchMatch::InsideWord
            }
        })
        .min()
}

/// `data` followed by an indented copy of each of its lines, the way `FFmpeg`
/// echoes a metadata value (`title`, chapter names) around the filter's own
/// lines. A diagnostics parser must give the same result for both.
fn with_echoed_lines(data: &[u8]) -> Vec<u8> {
    let mut echoed = Vec::with_capacity(data.len().saturating_mul(2).saturating_add(64));
    echoed.extend_from_slice(data);
    echoed.push(b'\n');
    for line in data.split(|byte| *byte == b'\n') {
        echoed.extend_from_slice(ECHO_INDENT);
        echoed.extend_from_slice(line);
        echoed.push(b'\n');
    }
    echoed
}

fn check_frame_showinfo(data: &[u8]) -> Result<(), Violation> {
    let frame = parse_frame_showinfo(data).ok();
    let audio = parse_ashowinfo_start(data).ok();
    let echoed = with_echoed_lines(data);
    if echoed.len() <= MAX_DIAGNOSTIC_BYTES
        && (parse_frame_showinfo(&echoed).ok() != frame
            || parse_ashowinfo_start(&echoed).ok() != audio)
    {
        return Err(Violation::EchoedDiagnosticsChangedResult);
    }
    Ok(())
}

fn check_frame_listing(data: &[u8]) -> Result<(), Violation> {
    let covered = TimeRange::new(
        MediaTime::from_micros(0),
        MediaTime::from_micros(LISTING_WINDOW_MICROS),
    )
    .map_err(|_| Violation::HarnessSetup)?;
    let window = FrameListingWindow::new(
        0,
        1,
        LISTING_TIME_BASE_DENOMINATOR,
        0,
        covered,
        ListingTail::EndOfStream,
    )
    .map_err(|_| Violation::HarnessSetup)?;
    let listing = parse_frame_listing(data, &window).ok();
    if let Some(listing) = &listing {
        let frames = listing.frames();
        let inside = listing.covered().start() == covered.start()
            && listing.covered().end() <= covered.end()
            && frames.iter().all(|frame| {
                frame.pts >= window.first_pts()
                    && frame.pts < window.end_pts()
                    && frame.time < listing.covered().end()
            });
        let ordered = frames.windows(2).all(|pair| match pair {
            [before, after] => before.pts < after.pts && before.time <= after.time,
            _ => true,
        });
        let truncated = listing.tail() == ListingTail::MoreMayFollow;
        if frames.len() > MAX_LISTED_FRAMES
            || !inside
            || !ordered
            || (truncated && listing.covered() == covered)
        {
            return Err(Violation::ListingOutOfBounds);
        }
    }
    let echoed = with_echoed_lines(data);
    if echoed.len() <= MAX_LISTING_DIAGNOSTIC_BYTES
        && parse_frame_listing(&echoed, &window).ok() != listing
    {
        return Err(Violation::EchoedDiagnosticsChangedResult);
    }
    Ok(())
}

/// Builds a [`Target::PngSequence`] input: one byte with the expected number
/// of images, the expected width and height as big-endian 16-bit integers,
/// then the standard output to split.
#[must_use]
pub fn png_sequence_input(expected: u8, width: u16, height: u16, stdout: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(stdout.len().saturating_add(5));
    data.push(expected);
    data.extend_from_slice(&width.to_be_bytes());
    data.extend_from_slice(&height.to_be_bytes());
    data.extend_from_slice(stdout);
    data
}

fn check_evidence_record(data: &[u8]) -> Result<(), Violation> {
    let session = SessionId::parse(EVIDENCE_FUZZ_SESSION).map_err(|_| Violation::HarnessSetup)?;
    let Ok(record) = decode_evidence_record(data, &session) else {
        return Ok(());
    };
    if record.items().len() > MAX_RECORD_ITEMS || record.selections().len() > MAX_RECORD_SELECTIONS
    {
        return Err(Violation::EvidenceRecordRoundTripChanged);
    }
    let encoded =
        encode_evidence_record(&record).map_err(|_| Violation::EvidenceRecordNotReencodable)?;
    match decode_evidence_record(&encoded, &session) {
        Ok(decoded) if decoded == record => Ok(()),
        _ => Err(Violation::EvidenceRecordRoundTripChanged),
    }
}

/// The canonical `x,y,width,height` spelling of a rectangle.
fn crop_text(rect: CropRect) -> String {
    format!(
        "{},{},{},{}",
        rect.x(),
        rect.y(),
        rect.width(),
        rect.height()
    )
}

fn check_crop_rect(data: &[u8]) -> Result<(), Violation> {
    let frame = FrameDimensions::new(CROP_FRAME_WIDTH, CROP_FRAME_HEIGHT)
        .map_err(|_| Violation::HarnessSetup)?;
    let Ok(text) = std::str::from_utf8(data) else {
        return Ok(());
    };
    let (outer_text, inner_text) = text.split_once('\n').unwrap_or((text, ""));
    let Ok(outer) = CropRect::parse(outer_text, frame) else {
        return Ok(());
    };
    let contained = |rect: CropRect, within: FrameDimensions| {
        u64::from(rect.x()) + u64::from(rect.width()) <= u64::from(within.width())
            && u64::from(rect.y()) + u64::from(rect.height()) <= u64::from(within.height())
    };
    if !contained(outer, frame) || crop_text(outer) != outer_text {
        return Err(Violation::CropRectInvalid);
    }
    let Ok(inner) = CropRect::parse(inner_text, outer.dimensions()) else {
        return Ok(());
    };
    if crop_text(inner) != inner_text {
        return Err(Violation::CropRectInvalid);
    }
    let composed = outer
        .compose(inner)
        .map_err(|_| Violation::CropRectInvalid)?;
    let moved = composed.x().checked_sub(outer.x()) == Some(inner.x())
        && composed.y().checked_sub(outer.y()) == Some(inner.y())
        && composed.dimensions() == inner.dimensions();
    if !moved || !contained(composed, frame) {
        return Err(Violation::CropRectInvalid);
    }
    Ok(())
}

/// The devices every mount table is classified for: the first disk's first
/// partition and the anonymous device of `/proc`.
const MOUNTINFO_DEVICES: [(u32, u32); 2] = [(8, 1), (0, 21)];

fn check_mountinfo(data: &[u8]) -> Result<(), Violation> {
    let verdicts = MOUNTINFO_DEVICES
        .map(|(major, minor)| classify_mountinfo(data, MountDevice::new(major, minor)));
    // The whole table is parsed whatever the device, so a table is accepted
    // or refused (with the same error) for every device alike.
    let [first, second] = verdicts;
    if first.is_ok() != second.is_ok() || (first.is_err() && first != second) {
        return Err(Violation::MountinfoInconsistent);
    }
    // The strict worker's root-mount reading (P11) parses the same table
    // with the same parser: it accepts and refuses exactly alike.
    if classify_root_mount(data).map(|_| ()) != first.map(|_| ()) {
        return Err(Violation::MountinfoInconsistent);
    }
    let Ok(first) = first else {
        return Ok(());
    };
    // Repeating a table's lines repeats its mounts: the verdict stays.
    if data.last() == Some(&b'\n') || data.is_empty() {
        let mut twice = data.to_vec();
        twice.extend_from_slice(data);
        let (major, minor) = MOUNTINFO_DEVICES[0];
        match classify_mountinfo(&twice, MountDevice::new(major, minor)) {
            Ok(repeated) if repeated == first => {}
            Err(_) if twice.len() > vsift_infrastructure::MAX_MOUNTINFO_BYTES => {}
            _ => return Err(Violation::MountinfoInconsistent),
        }
    }
    Ok(())
}

/// One `lo` line of `/proc/<pid>/net/dev`, with its sixteen counters.
const NET_DEV_LOOPBACK_LINE: &[u8] = b"    lo: 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\n";
/// One line of another interface.
const NET_DEV_OTHER_LINE: &[u8] = b"  eth9: 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0\n";

fn check_host_attestation(data: &[u8]) -> Result<(), Violation> {
    let inconsistent = Err(Violation::HostAttestationInconsistent);
    if let Ok(CgroupMembership::Unified(components)) = parse_proc_cgroup(data)
        && (components.len() > MAX_CGROUP_DEPTH
            || components
                .iter()
                .any(|component| component.is_empty() || component == "." || component == ".."))
    {
        return inconsistent;
    }
    // An accepted limit reads back from its canonical form.
    let canonical_limit = |limit: CgroupLimit| match limit {
        CgroupLimit::Unlimited => b"max\n".to_vec(),
        CgroupLimit::Finite(value) => format!("{value}\n").into_bytes(),
    };
    if let Ok(limit) = parse_cgroup_limit(data)
        && parse_cgroup_limit(&canonical_limit(limit)) != Ok(limit)
    {
        return inconsistent;
    }
    if let Ok(limit) = parse_cpu_max(data) {
        let mut canonical = canonical_limit(limit);
        canonical.pop();
        canonical.extend_from_slice(b" 100000\n");
        if parse_cpu_max(&canonical) != Ok(limit) {
            return inconsistent;
        }
    }
    // Adding an interface line decides the verdict as documented.
    if let Ok(verdict) = parse_net_dev(data)
        && data.last() == Some(&b'\n')
        && data.len() + NET_DEV_OTHER_LINE.len() <= MAX_NET_DEV_BYTES
    {
        let with = |line: &[u8]| {
            let mut extended = data.to_vec();
            extended.extend_from_slice(line);
            parse_net_dev(&extended)
        };
        let loopback = match verdict {
            NetworkInterfaces::None | NetworkInterfaces::LoopbackOnly => {
                NetworkInterfaces::LoopbackOnly
            }
            NetworkInterfaces::Other => NetworkInterfaces::Other,
        };
        if with(NET_DEV_LOOPBACK_LINE) != Ok(loopback)
            || with(NET_DEV_OTHER_LINE) != Ok(NetworkInterfaces::Other)
        {
            return inconsistent;
        }
    }
    Ok(())
}

fn check_os_release(data: &[u8]) -> Result<(), Violation> {
    let Ok(verdict) = classify_os_release(data) else {
        return Ok(());
    };
    // Only whole lines are appended or repeated, so the file must end with
    // one (or be empty); a result over the bound may be refused instead.
    if !(data.is_empty() || data.last() == Some(&b'\n')) {
        return Ok(());
    }
    let unchanged = |extended: &[u8]| match classify_os_release(extended) {
        Ok(again) => again == verdict,
        Err(_) => extended.len() > MAX_OS_RELEASE_BYTES,
    };
    // A comment and a blank line change nothing.
    let mut commented = data.to_vec();
    commented.extend_from_slice(b"# comment\n\n");
    // Repeating every assignment in order leaves the last value of each key.
    let mut twice = data.to_vec();
    twice.extend_from_slice(data);
    if unchanged(&commented) && unchanged(&twice) {
        Ok(())
    } else {
        Err(Violation::OsReleaseInconsistent)
    }
}

fn check_png_sequence(data: &[u8]) -> Result<(), Violation> {
    let [
        expected,
        width_high,
        width_low,
        height_high,
        height_low,
        stdout @ ..,
    ] = data
    else {
        return Ok(());
    };
    let width = u16::from_be_bytes([*width_high, *width_low]);
    let height = u16::from_be_bytes([*height_high, *height_low]);
    let Ok(dimensions) = FrameDimensions::new(u32::from(width), u32::from(height)) else {
        return Ok(());
    };
    let Ok(images) = parse_png_sequence(stdout, usize::from(*expected), dimensions) else {
        return Ok(());
    };
    let size = |image: &[u8]| {
        let field = |range: std::ops::Range<usize>| {
            image
                .get(range)
                .and_then(|bytes| <[u8; 4]>::try_from(bytes).ok())
                .map(u32::from_be_bytes)
        };
        (field(16..20), field(20..24))
    };
    if images.len() != usize::from(*expected)
        || images.concat() != stdout
        || images.iter().any(|image| {
            !image.starts_with(b"\x89PNG\r\n\x1a\n")
                || size(image) != (Some(u32::from(width)), Some(u32::from(height)))
        })
    {
        return Err(Violation::PngSequenceMismatch);
    }
    Ok(())
}

/// Builds a [`Target::PngPixels`] input: the expected width and height as
/// big-endian 16-bit integers, then one PNG.
#[must_use]
pub fn png_pixels_input(width: u16, height: u16, png: &[u8]) -> Vec<u8> {
    let mut data = Vec::with_capacity(png.len().saturating_add(4));
    data.extend_from_slice(&width.to_be_bytes());
    data.extend_from_slice(&height.to_be_bytes());
    data.extend_from_slice(png);
    data
}

fn check_png_pixels(data: &[u8]) -> Result<(), Violation> {
    let [width_high, width_low, height_high, height_low, png @ ..] = data else {
        return Ok(());
    };
    let width = u16::from_be_bytes([*width_high, *width_low]);
    let height = u16::from_be_bytes([*height_high, *height_low]);
    let Ok(dimensions) = FrameDimensions::new(u32::from(width), u32::from(height)) else {
        return Ok(());
    };
    let Ok(pixels) = decode_png_pixels(png, dimensions) else {
        return Ok(());
    };
    let expected = usize::from(width) * usize::from(height) * 3;
    if pixels.len() != expected
        || decode_png_pixels(png, dimensions).ok().as_ref() != Some(&pixels)
        || parse_png_sequence(png, 1, dimensions).is_err()
    {
        return Err(Violation::PngPixelsMismatch);
    }
    Ok(())
}

/// The session every fuzzed job record and checkpoint belongs to: that of
/// the committed example records the seeds copy.
pub const JOB_FUZZ_SESSION: &str = "ses_0123456789abcdef0123456789abcdef";
/// The job every fuzzed job record is decoded for: the example records' job.
pub const JOB_FUZZ_JOB: &str = "job_82001d205f5092aaaf15197d26ba34fd";

/// An accepted request keeps its own bounds and step order, decodes to the
/// same request again, and to the same request with trailing whitespace
/// (the digest is whitespace-insensitive) while that stays within the bound.
fn check_job_request(data: &[u8]) -> Result<(), Violation> {
    let Ok(request) = decode_work_request(data) else {
        return Ok(());
    };
    let consistent = data.len() <= WORK_REQUEST_LIMITS.max_bytes
        && request.steps().len() <= MAX_REQUEST_STEPS
        && validate_steps(request.target(), request.steps()).is_ok()
        && request.digest().as_str().len() == 64
        && request
            .digest()
            .as_str()
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        && paths_reparse(request.target())
        && decode_work_request(data).as_ref() == Ok(&request);
    if !consistent {
        return Err(Violation::WorkRequestInconsistent);
    }
    let mut padded = data.to_vec();
    padded.extend_from_slice(b" \n\t");
    if padded.len() <= WORK_REQUEST_LIMITS.max_bytes
        && decode_work_request(&padded).as_ref() != Ok(&request)
    {
        return Err(Violation::WorkRequestInconsistent);
    }
    Ok(())
}

/// Every path of an accepted target is itself a valid relative input path.
fn paths_reparse(target: &WorkTarget) -> bool {
    let reparses =
        |path: &RelativeInputPath| RelativeInputPath::parse(path.as_str()).as_ref() == Ok(path);
    match target {
        WorkTarget::Ingest {
            source, transcript, ..
        } => {
            reparses(source)
                && transcript
                    .as_ref()
                    .is_none_or(|transcript| reparses(transcript.path()))
        }
        WorkTarget::Session(_) => true,
    }
}

/// An accepted line is the request its bytes (without one trailing carriage
/// return) decode to; a blank line is only whitespace.
fn check_job_batch_line(data: &[u8]) -> Result<(), Violation> {
    let Ok(line) = decode_batch_line(data) else {
        return Ok(());
    };
    let body = data.strip_suffix(b"\r").unwrap_or(data);
    let consistent = !body.contains(&b'\n')
        && match line {
            BatchLine::Blank => body.iter().all(u8::is_ascii_whitespace),
            BatchLine::Request(request) => decode_work_request(body).as_ref() == Ok(&*request),
        };
    if consistent {
        Ok(())
    } else {
        Err(Violation::BatchLineInconsistent)
    }
}

/// Small limits under which the fuzzer reaches the line limit and the line
/// bound with short inputs; the production limits are checked as well.
const SMALL_BATCH_LINES: u32 = 4;
const SMALL_BATCH_LINE_BYTES: usize = 16;

/// The reader over the whole file under the production limits (each line
/// handed out then decoded as `job batch` decodes it) and under small ones.
fn check_job_batch_file(data: &[u8]) -> Result<(), Violation> {
    let production_lines = u32::try_from(MAX_BATCH_LINES).map_err(|_| Violation::HarnessSetup)?;
    check_batch_reader(
        data,
        production_lines,
        WORK_REQUEST_LIMITS.max_bytes,
        DecodeLines::AsBatchLines,
    )?;
    check_batch_reader(
        data,
        SMALL_BATCH_LINES,
        SMALL_BATCH_LINE_BYTES,
        DecodeLines::No,
    )
}

/// Whether [`check_batch_reader`] also decodes each line it is handed.
#[derive(Clone, Copy, Eq, PartialEq)]
enum DecodeLines {
    AsBatchLines,
    No,
}

/// Holds [`BatchLines`] to an independent model of the file's lines: the
/// bytes between line feeds, a final line without one counting and an empty
/// file having none.
fn check_batch_reader(
    data: &[u8],
    max_lines: u32,
    max_line_bytes: usize,
    decode: DecodeLines,
) -> Result<(), Violation> {
    let mut expected: Vec<&[u8]> = data.split(|byte| *byte == b'\n').collect();
    if expected.last().is_some_and(|last| last.is_empty()) {
        expected.pop();
    }
    let within_limit = u32::try_from(expected.len()).is_ok_and(|count| count <= max_lines);
    let mut reader = match BatchLines::scan(Cursor::new(data), max_lines, max_line_bytes) {
        Ok(reader) if within_limit => reader,
        Err(BatchFileError::TooManyLines) if !within_limit => return Ok(()),
        _ => return Err(Violation::BatchFileInconsistent),
    };
    if usize::try_from(reader.lines()).ok() != Some(expected.len()) {
        return Err(Violation::BatchFileInconsistent);
    }
    for (index, expected_line) in expected.iter().enumerate() {
        let number = u32::try_from(index + 1).map_err(|_| Violation::BatchFileInconsistent)?;
        match reader.next_line() {
            Ok(Some(FileLine::Line {
                number: read_number,
                bytes,
            })) if read_number == number
                && expected_line.len() <= max_line_bytes
                && bytes.as_slice() == *expected_line =>
            {
                if decode == DecodeLines::AsBatchLines {
                    // Only a panic matters here; `job_batch_line` checks
                    // what the decoder accepts.
                    let _ = decode_batch_line(&bytes);
                }
            }
            Ok(Some(FileLine::TooLong {
                number: read_number,
            })) if read_number == number && expected_line.len() > max_line_bytes => {}
            _ => return Err(Violation::BatchFileInconsistent),
        }
    }
    let ended = matches!(reader.next_line(), Ok(None)) && matches!(reader.next_line(), Ok(None));
    if ended && usize::try_from(reader.lines_read()).ok() == Some(expected.len()) {
        Ok(())
    } else {
        Err(Violation::BatchFileInconsistent)
    }
}

fn check_job_record(data: &[u8]) -> Result<(), Violation> {
    let session = SessionId::parse(JOB_FUZZ_SESSION).map_err(|_| Violation::HarnessSetup)?;
    let job = JobId::parse(JOB_FUZZ_JOB).map_err(|_| Violation::HarnessSetup)?;
    let Ok(record) = decode_job_record(data, &job, &session) else {
        return Ok(());
    };
    if record.job_id != job || record.session_id != session {
        return Err(Violation::JobRecordRoundTripChanged);
    }
    let encoded = encode_job_record(&record).map_err(|_| Violation::JobRecordNotReencodable)?;
    match decode_job_record(&encoded, &job, &session) {
        Ok(decoded) if decoded == record => Ok(()),
        _ => Err(Violation::JobRecordRoundTripChanged),
    }
}

/// The operation id every fuzzed request record is decoded for: the frozen
/// request's, which the seeds were written for.
pub const REQUEST_FUZZ_OPERATION: &str = "op_5b1e0c7a9d2f4e6b8a3c1d0e9f7a6b5c";

fn check_request_record(data: &[u8]) -> Result<(), Violation> {
    let operation =
        OperationId::parse(REQUEST_FUZZ_OPERATION).map_err(|_| Violation::HarnessSetup)?;
    let Ok(record) = decode_request_record(data, &operation) else {
        return Ok(());
    };
    let consistent = record.operation_id == operation
        && (record.result.is_none() || record.steps.is_empty())
        && encode_request_record(&record)
            .ok()
            .and_then(|encoded| decode_request_record(&encoded, &operation).ok())
            .is_some_and(|decoded| decoded == record);
    if !consistent {
        return Err(Violation::RequestRecordInconsistent);
    }
    // A recorded document that reads back is exactly its canonical bytes.
    for step in &record.steps {
        if let Ok(decoded) = StepResult::decode_recorded(step.as_bytes())
            && decoded.recorded_bytes().ok().as_deref() != Some(step.as_bytes())
        {
            return Err(Violation::RequestRecordInconsistent);
        }
    }
    if let Some(result) = &record.result
        && let Ok(decoded) = WorkResult::decode_recorded(result.document().as_bytes())
        && decoded.recorded_bytes().ok().as_deref() != Some(result.document().as_bytes())
    {
        return Err(Violation::RequestRecordInconsistent);
    }
    Ok(())
}

fn check_chunk_checkpoint(data: &[u8]) -> Result<(), Violation> {
    let Some(checkpoint) = decode_chunk_checkpoint(data, 1) else {
        return Ok(());
    };
    if checkpoint.index() != 0 || decode_chunk_checkpoint(data, 2).is_some() {
        return Err(Violation::CheckpointRoundTripChanged);
    }
    let encoded =
        encode_chunk_checkpoint(&checkpoint).ok_or(Violation::CheckpointNotReencodable)?;
    if decode_chunk_checkpoint(&encoded, 1) == Some(checkpoint) {
        Ok(())
    } else {
        Err(Violation::CheckpointRoundTripChanged)
    }
}

/// The command reads at most 128 KiB of UTF-8; anything else is refused
/// before the check. An accepted draft's check is deterministic, bounded,
/// its verdict is its errors, and every published finding keeps the
/// grammar that keeps the draft's text out of it: a pointer of schema
/// member names (lower-case words) and indices, allowed values of the
/// schema's own alphabet, and fixed prose.
fn check_handoff_check(data: &[u8]) -> Result<(), Violation> {
    if data.len() > MAX_HANDOFF_REPORT_BYTES {
        return Ok(());
    }
    let Ok(report) = std::str::from_utf8(data) else {
        return Ok(());
    };
    let checker = HandoffChecker::new().map_err(|_| Violation::HarnessSetup)?;
    let first = checker.check_report(report);
    if checker.check_report(report) != first {
        return Err(Violation::HandoffCheckInconsistent);
    }
    let valid = first.is_valid();
    let data = HandoffCheckData::new(first);
    let value = serde_json::to_value(&data).map_err(|_| Violation::HandoffCheckInconsistent)?;
    let findings = ["errors", "warnings", "case_notes"]
        .iter()
        .filter_map(|list| value[*list].as_array())
        .flatten();
    let mut consistent = value["valid"] == valid
        && value["errors"]
            .as_array()
            .is_some_and(|errors| errors.is_empty() == valid);
    for list in ["errors", "warnings", "case_notes"] {
        consistent &= value[list]
            .as_array()
            .is_some_and(|items| items.len() <= MAX_HANDOFF_FINDINGS);
    }
    for finding in findings {
        let pointer_ok = finding["pointer"].is_null()
            || finding["pointer"].as_str().is_some_and(|pointer| {
                pointer.split('/').skip(1).all(|segment| {
                    !segment.is_empty()
                        && (segment.bytes().all(|byte| byte.is_ascii_digit())
                            || segment
                                .bytes()
                                .all(|byte| byte.is_ascii_lowercase() || byte == b'_'))
                }) && (pointer.is_empty() || pointer.starts_with('/'))
            });
        let allowed_ok = finding["allowed"].is_null()
            || finding["allowed"].as_array().is_some_and(|allowed| {
                allowed.iter().all(|value| {
                    value.as_str().is_some_and(|text| {
                        text.len() <= 64
                            && text.bytes().all(|byte| {
                                byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
                            })
                    })
                })
            });
        consistent &= pointer_ok && allowed_ok;
    }
    if consistent {
        Ok(())
    } else {
        Err(Violation::HandoffCheckInconsistent)
    }
}

/// The most levels of objects and arrays outside strings, counted the way a
/// plain reader would: an opening bracket adds one, a closing one removes
/// one, and nothing inside a string counts.
fn json_depth(data: &[u8]) -> usize {
    let (mut depth, mut deepest) = (0_usize, 0_usize);
    let (mut in_string, mut escaped) = (false, false);
    for byte in data {
        if in_string {
            match (escaped, *byte) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                (false, _) => {}
            }
            continue;
        }
        match *byte {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth = depth.saturating_add(1);
                deepest = deepest.max(depth);
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    deepest
}

/// The depth of a parsed document, which an accepted plan must keep within
/// the budget however its bytes were spelled.
fn value_depth(value: &serde_json::Value) -> usize {
    match value {
        serde_json::Value::Array(items) => 1 + items.iter().map(value_depth).max().unwrap_or(0),
        serde_json::Value::Object(members) => {
            1 + members.values().map(value_depth).max().unwrap_or(0)
        }
        _ => 0,
    }
}

/// The saved plan `setup install --plan` reads: refused before parsing when
/// it is too large or too deep, otherwise decoded strictly. A refusal must
/// be right about the bytes; an accepted plan stays inside the budget, reads
/// back from its serialised form and does not change when whitespace is added.
fn check_setup_plan(data: &[u8]) -> Result<(), Violation> {
    let limits = JsonLimits::DOCUMENT;
    let within_size = data.len() <= limits.max_bytes;
    let within_depth = json_depth(data) <= limits.max_nesting;
    let plan = match decode_strict_json::<SavedSetupPlan>(data, limits) {
        Ok(plan) => plan,
        Err(refusal) => {
            let right = match refusal {
                StrictJsonError::TooLarge => !within_size,
                StrictJsonError::TooDeep => within_size && !within_depth,
                StrictJsonError::Malformed(_) => within_size && within_depth,
            };
            return if right {
                Ok(())
            } else {
                Err(Violation::SetupPlanInconsistent)
            };
        }
    };
    let parsed_depth = serde_json::from_slice::<serde_json::Value>(data)
        .map(|value| value_depth(&value))
        .map_err(|_| Violation::SetupPlanInconsistent)?;
    if !within_size || !within_depth || parsed_depth > limits.max_nesting {
        return Err(Violation::SetupPlanInconsistent);
    }
    let envelope = plan.validate_envelope();
    if plan.validate_envelope() != envelope {
        return Err(Violation::SetupPlanInconsistent);
    }
    // Only a plan the command would accept is read further.
    if envelope.is_ok() {
        let _ = plan.profile();
    }
    let encoded = serde_json::to_vec(&plan).map_err(|_| Violation::SetupPlanInconsistent)?;
    if encoded.len() <= limits.max_bytes
        && decode_strict_json::<SavedSetupPlan>(&encoded, limits)
            .ok()
            .as_ref()
            != Some(&plan)
    {
        return Err(Violation::SetupPlanInconsistent);
    }
    let mut padded = data.to_vec();
    padded.extend_from_slice(b" \n\t");
    if padded.len() <= limits.max_bytes
        && decode_strict_json::<SavedSetupPlan>(&padded, limits)
            .ok()
            .as_ref()
            != Some(&plan)
    {
        return Err(Violation::SetupPlanInconsistent);
    }
    Ok(())
}

/// Builds a [`Target::BundleManifest`] input: the manifest (`bundle.json`),
/// then, each after a NUL byte, the payload of artifact 0, artifact 1 and so
/// on. A JSON document holds no raw NUL, so the first one ends the manifest.
///
/// The target names each artifact it has a payload for by the payload's own
/// SHA-256 and rewrites that artifact's `name`, `sha256` and `bytes` in the
/// manifest, as the store would have written them, so the fuzzer mutates the
/// records without having to forge a digest.
#[must_use]
pub fn bundle_manifest_input(manifest: &[u8], payloads: &[&[u8]]) -> Vec<u8> {
    let mut data = manifest.to_vec();
    for payload in payloads {
        data.push(0);
        data.extend_from_slice(payload);
    }
    data
}

/// Lower-case hexadecimal digits of `bytes`.
#[cfg(unix)]
fn lower_hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 0x0f)]));
    }
    text
}

/// The file extension a stored artifact kind is committed under, as the
/// store names its files.
#[cfg(unix)]
fn artifact_extension(kind: &str) -> Option<&'static str> {
    match kind {
        "frame_png" => Some("png"),
        "audio_pcm" => Some("pcm"),
        "audio_wav" => Some("wav"),
        "transcript_record"
        | "visual_index_record"
        | "evidence_record"
        | "screen_text_index_record" => Some("json"),
        _ => None,
    }
}

/// Writes the payloads the manifest names under their digest names and
/// returns the manifest to write: the one given, or, when it is a JSON
/// object with an `artifacts` array, that with each artifact that has a
/// payload renamed and re-measured.
#[cfg(unix)]
fn materialise_artifacts<Write>(
    manifest: &[u8],
    payloads: &[&[u8]],
    mut write: Write,
) -> Result<Vec<u8>, Violation>
where
    Write: FnMut(&str, &[u8]) -> Result<(), Violation>,
{
    let Ok(mut document) = serde_json::from_slice::<serde_json::Value>(manifest) else {
        return Ok(manifest.to_vec());
    };
    let Some(artifacts) = document
        .get_mut("artifacts")
        .and_then(serde_json::Value::as_array_mut)
    else {
        return Ok(manifest.to_vec());
    };
    for (artifact, payload) in artifacts.iter_mut().zip(payloads) {
        let Some(extension) = artifact
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .and_then(artifact_extension)
        else {
            continue;
        };
        let digest = lower_hex(&Sha256::digest(payload));
        let name = format!("artifact-{digest}.{extension}");
        write(&name, payload)?;
        if let Some(record) = artifact.as_object_mut() {
            record.insert("name".to_owned(), serde_json::Value::from(name));
            record.insert("sha256".to_owned(), serde_json::Value::from(digest));
            record.insert("bytes".to_owned(), serde_json::Value::from(payload.len()));
        }
    }
    serde_json::to_vec(&document).map_err(|_| Violation::HarnessSetup)
}

/// What a passing bundle validation must report, read from the manifest it
/// was given: the facts an independent reader of the bytes finds.
#[cfg(unix)]
fn bundle_facts_hold(manifest: &[u8], status: &vsift_infrastructure::BundleStatus) -> bool {
    let Ok(document) = serde_json::from_slice::<serde_json::Value>(manifest) else {
        return false;
    };
    let artifacts = document
        .get("artifacts")
        .and_then(serde_json::Value::as_array);
    let listed_bytes: Option<u64> = artifacts.and_then(|items| {
        items.iter().try_fold(0_u64, |total, item| {
            total.checked_add(item.get("bytes")?.as_u64()?)
        })
    });
    document
        .get("session_id")
        .and_then(serde_json::Value::as_str)
        == Some(status.session_id().as_str())
        && document
            .get("source_id")
            .and_then(serde_json::Value::as_str)
            == Some(status.source_id().as_str())
        && document
            .get("source_bytes")
            .and_then(serde_json::Value::as_u64)
            == Some(status.source_bytes())
        && status.source_policy() == BundleSourcePolicy::EvidenceOnly
        && artifacts.map(Vec::len) == Some(status.artifact_count())
        && listed_bytes == Some(status.artifact_bytes())
        && status.manifest_sha256() == lower_hex(&Sha256::digest(manifest))
}

#[cfg(unix)]
mod bundle_directory {
    //! The private directory a bundle is written to for each run.

    use std::{
        collections::BTreeSet,
        fs,
        io::{self, Write},
        os::unix::fs::{DirBuilderExt, OpenOptionsExt},
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT: AtomicU64 = AtomicU64::new(0);

    /// A private folder holding one private `bundle` folder, which is removed
    /// when the value is dropped (a libFuzzer process that is killed leaves
    /// one behind, on a disposable runner).
    pub(super) struct Workspace {
        parent: PathBuf,
        bundle: PathBuf,
    }

    impl Workspace {
        pub(super) fn create() -> io::Result<Self> {
            let parent = std::env::temp_dir().join(format!(
                "vsift-fuzz-bundle-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let mut builder = fs::DirBuilder::new();
            builder.mode(0o700);
            builder.create(&parent)?;
            let bundle = parent.join("bundle");
            builder.create(&bundle)?;
            Ok(Self { parent, bundle })
        }

        pub(super) fn bundle(&self) -> &Path {
            &self.bundle
        }

        /// Empties the bundle folder.
        pub(super) fn clear(&self) -> io::Result<()> {
            for entry in fs::read_dir(&self.bundle)? {
                fs::remove_file(entry?.path())?;
            }
            Ok(())
        }

        /// Writes one private file of the bundle, replacing what was there.
        pub(super) fn write(&self, name: &str, bytes: &[u8]) -> io::Result<()> {
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .mode(0o600)
                .open(self.bundle.join(name))?;
            file.write_all(bytes)
        }

        /// The names in the bundle folder.
        pub(super) fn names(&self) -> io::Result<BTreeSet<String>> {
            let mut names = BTreeSet::new();
            for entry in fs::read_dir(&self.bundle)? {
                names.insert(entry?.file_name().to_string_lossy().into_owned());
            }
            Ok(names)
        }
    }

    impl Drop for Workspace {
        fn drop(&mut self) {
            // Best effort: the folder is a scratch folder of this process.
            let _ = fs::remove_dir_all(&self.parent);
        }
    }
}

#[cfg(unix)]
thread_local! {
    static BUNDLE_WORKSPACE: RefCell<Option<bundle_directory::Workspace>> =
        const { RefCell::new(None) };
}

/// A retained bundle that someone else may have written: its manifest and
/// artifacts through the check `vsift bundle validate` runs. The check must
/// answer the same twice, must not write to the bundle, and a passing
/// answer must state the facts the manifest's bytes state.
///
/// Only Unix can make the private folder the check requires without
/// platform calls this crate does not make, so elsewhere the target accepts
/// everything and runs nothing.
fn check_bundle_manifest(data: &[u8]) -> Result<(), Violation> {
    bundle_outcome(data).map(|_| ())
}

/// Why the bundle check refuses `data`, when it does: the typed refusal, for
/// a test that expected an acceptance. `None` when it accepts or cannot run.
#[must_use]
pub fn bundle_manifest_refusal(data: &[u8]) -> Option<String> {
    bundle_outcome(data).ok().flatten()
}

/// Whether the bundle check accepts `data` as the layout of
/// [`bundle_manifest_input`] describes it. Always false where the check
/// cannot run (not Unix), and when it fails for a reason of its own.
#[must_use]
pub fn bundle_manifest_is_accepted(data: &[u8]) -> bool {
    cfg!(unix) && bundle_outcome(data) == Ok(None)
}

/// Runs the bundle check: `Ok(None)` when it accepted the bundle, `Ok(Some)`
/// with the refusal when it did not.
#[cfg(unix)]
fn bundle_outcome(data: &[u8]) -> Result<Option<String>, Violation> {
    let mut sections = data.split(|byte| *byte == 0);
    let manifest = sections.next().unwrap_or_default();
    let payloads: Vec<&[u8]> = sections.collect();
    BUNDLE_WORKSPACE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            *slot =
                Some(bundle_directory::Workspace::create().map_err(|_| Violation::HarnessSetup)?);
        }
        let workspace = slot.as_ref().ok_or(Violation::HarnessSetup)?;
        workspace.clear().map_err(|_| Violation::HarnessSetup)?;
        let written = materialise_artifacts(manifest, &payloads, |name, bytes| {
            workspace
                .write(name, bytes)
                .map_err(|_| Violation::HarnessSetup)
        })?;
        workspace
            .write("bundle.json", &written)
            .map_err(|_| Violation::HarnessSetup)?;
        let before = workspace.names().map_err(|_| Violation::HarnessSetup)?;
        let first = FilesystemSessionStore::validate_bundle(workspace.bundle());
        let second = FilesystemSessionStore::validate_bundle(workspace.bundle());
        let after = workspace.names().map_err(|_| Violation::HarnessSetup)?;
        if first != second || before != after {
            return Err(Violation::BundleInconsistent);
        }
        match first {
            Ok(status) if !bundle_facts_hold(&written, &status) => {
                Err(Violation::BundleInconsistent)
            }
            Ok(_) => Ok(None),
            Err(refusal) => Ok(Some(format!("{refusal:?}"))),
        }
    })
}

#[cfg(not(unix))]
#[allow(
    clippy::unnecessary_wraps,
    reason = "Same signature as the Unix check, which can fail"
)]
fn bundle_outcome(_data: &[u8]) -> Result<Option<String>, Violation> {
    Ok(Some(String::from("the check runs only on Unix")))
}

/// A small budget the fuzzer reaches with short inputs, beside the
/// production one: entries, declared expanded bytes and tar stream bytes.
const SMALL_ARCHIVE_BUDGET: (usize, u64, u64) = (8, 4_096, 8_192);
/// The budget of the largest reviewed archive.
const PRODUCTION_ARCHIVE_BUDGET: (usize, u64, u64) = (
    MAX_ARCHIVE_ENTRIES,
    MAX_ARCHIVE_EXPANDED_BYTES,
    MAX_TAR_STREAM_BYTES,
);

/// What an accepted inventory must keep, stated without the checker's code:
/// at most the entries and bytes of its budget; every path printable ASCII
/// of at most 240 bytes with no backslash or colon, no empty, `.` or `..`
/// part, and no two paths equal when case is ignored; content only on
/// regular files; and, since no link was reviewed, no link and no special
/// entry.
fn check_inventory(
    entries: &[ArchiveEntry],
    max_entries: usize,
    max_bytes: u64,
) -> Result<(), Violation> {
    let broken = Err(Violation::ArchiveInventoryInconsistent);
    if entries.is_empty() || entries.len() > max_entries {
        return broken;
    }
    let mut names = BTreeSet::new();
    let mut total = 0_u64;
    for entry in entries {
        let directory = match &entry.kind {
            ArchiveEntryKind::Regular => false,
            ArchiveEntryKind::Directory => true,
            ArchiveEntryKind::SymbolicLink { .. } | ArchiveEntryKind::Other => return broken,
        };
        if directory && entry.bytes != 0 {
            return broken;
        }
        let name = if directory {
            entry.path.strip_suffix('/').unwrap_or(&entry.path)
        } else {
            entry.path.as_str()
        };
        let portable = !name.is_empty()
            && name.len() <= 240
            && name
                .bytes()
                .all(|byte| (0x20..=0x7e).contains(&byte) && byte != b'\\' && byte != b':')
            && name
                .split('/')
                .all(|part| !part.is_empty() && part != "." && part != "..");
        if !portable || !names.insert(name.to_ascii_lowercase()) {
            return broken;
        }
        total = match total.checked_add(entry.bytes) {
            Some(sum) => sum,
            None => return broken,
        };
    }
    if total > max_bytes {
        return broken;
    }
    Ok(())
}

/// A raw tar under both budgets: an accepted inventory keeps the archive
/// rules and fits its stream limit, and the answer is the same twice.
fn check_tar_inventory(data: &[u8]) -> Result<(), Violation> {
    // A plain tar's input is the stream, so the stream limit bounds it.
    for (entries, bytes, stream) in [SMALL_ARCHIVE_BUDGET, PRODUCTION_ARCHIVE_BUDGET] {
        let bounds =
            ArchiveInventoryBounds::new(entries, bytes).map_err(|_| Violation::HarnessSetup)?;
        let first = inspect_tar_inventory(Cursor::new(data), stream, bounds, &[]);
        if let Ok(found) = &first {
            check_inventory(found, entries, bytes)?;
            if u64::try_from(data.len()).is_ok_and(|length| length > stream) {
                return Err(Violation::ArchiveInventoryInconsistent);
            }
        }
        if inspect_tar_inventory(Cursor::new(data), stream, bounds, &[]) != first {
            return Err(Violation::ArchiveInventoryInconsistent);
        }
    }
    Ok(())
}

/// The compressed-input limit of the small budget: far above any seed.
const SMALL_COMPRESSED_BYTES: u64 = 65_536;

fn check_gzip_tar_inventory(data: &[u8]) -> Result<(), Violation> {
    let ceiling = |stream: u64| {
        if stream == SMALL_ARCHIVE_BUDGET.2 {
            SMALL_COMPRESSED_BYTES
        } else {
            MAX_GZIP_ARCHIVE_BYTES
        }
    };
    let input_bytes = u64::try_from(data.len()).unwrap_or(u64::MAX);
    for (entries, bytes, stream) in [SMALL_ARCHIVE_BUDGET, PRODUCTION_ARCHIVE_BUDGET] {
        let bounds =
            ArchiveInventoryBounds::new(entries, bytes).map_err(|_| Violation::HarnessSetup)?;
        let inspect =
            || inspect_gzip_tar_inventory(Cursor::new(data), ceiling(stream), stream, bounds, &[]);
        let first = inspect();
        if let Ok(found) = &first {
            check_inventory(found, entries, bytes)?;
            if input_bytes > ceiling(stream) {
                return Err(Violation::ArchiveInventoryInconsistent);
            }
        }
        if inspect() != first {
            return Err(Violation::ArchiveInventoryInconsistent);
        }
    }
    Ok(())
}

fn check_bzip2_tar_inventory(data: &[u8]) -> Result<(), Violation> {
    let ceiling = |stream: u64| {
        if stream == SMALL_ARCHIVE_BUDGET.2 {
            SMALL_COMPRESSED_BYTES
        } else {
            MAX_BZIP2_ARCHIVE_BYTES
        }
    };
    let input_bytes = u64::try_from(data.len()).unwrap_or(u64::MAX);
    for (entries, bytes, stream) in [SMALL_ARCHIVE_BUDGET, PRODUCTION_ARCHIVE_BUDGET] {
        let bounds =
            ArchiveInventoryBounds::new(entries, bytes).map_err(|_| Violation::HarnessSetup)?;
        let inspect =
            || inspect_bzip2_tar_inventory(Cursor::new(data), ceiling(stream), stream, bounds, &[]);
        let first = inspect();
        if let Ok(found) = &first {
            check_inventory(found, entries, bytes)?;
            if input_bytes > ceiling(stream) {
                return Err(Violation::ArchiveInventoryInconsistent);
            }
        }
        if inspect() != first {
            return Err(Violation::ArchiveInventoryInconsistent);
        }
    }
    Ok(())
}

/// A zip under both budgets: an accepted index keeps the archive rules and
/// the answer is the same twice; and a selection of its first regular file
/// with a digest no content has (all zeros) is never accepted, which drives
/// the bounded expansion of that entry.
fn check_zip_inventory(data: &[u8]) -> Result<(), Violation> {
    let Ok(archive_bytes) = u64::try_from(data.len()) else {
        return Ok(());
    };
    if archive_bytes == 0 {
        return Ok(());
    }
    for (entries, bytes, _) in [SMALL_ARCHIVE_BUDGET, PRODUCTION_ARCHIVE_BUDGET] {
        let bounds =
            ArchiveInventoryBounds::new(entries, bytes).map_err(|_| Violation::HarnessSetup)?;
        let inspect = || inspect_zip_inventory(Cursor::new(data), archive_bytes, bounds);
        let first = inspect();
        if let Ok(found) = &first {
            check_inventory(found, entries, bytes)?;
            if let Some(entry) = found
                .iter()
                .find(|entry| entry.kind == ArchiveEntryKind::Regular && entry.bytes > 0)
            {
                let impossible =
                    vsift_domain::ArtifactIntegrity::from_sha256_hex(entry.bytes, &"0".repeat(64))
                        .map_err(|_| Violation::HarnessSetup)?;
                let selected = [vsift_infrastructure::ReviewedArchiveFile {
                    path: &entry.path,
                    integrity: impossible,
                }];
                if inspect_zip_selected_files(Cursor::new(data), archive_bytes, bounds, &selected)
                    .is_ok()
                {
                    return Err(Violation::ArchiveInventoryInconsistent);
                }
            }
        }
        if inspect() != first {
            return Err(Violation::ArchiveInventoryInconsistent);
        }
    }
    Ok(())
}

fn check_xz_tar_inventory(data: &[u8]) -> Result<(), Violation> {
    let ceiling = |stream: u64| {
        if stream == SMALL_ARCHIVE_BUDGET.2 {
            SMALL_COMPRESSED_BYTES
        } else {
            MAX_XZ_ARCHIVE_BYTES
        }
    };
    let input_bytes = u64::try_from(data.len()).unwrap_or(u64::MAX);
    for (entries, bytes, stream) in [SMALL_ARCHIVE_BUDGET, PRODUCTION_ARCHIVE_BUDGET] {
        let bounds =
            ArchiveInventoryBounds::new(entries, bytes).map_err(|_| Violation::HarnessSetup)?;
        let inspect =
            || inspect_xz_tar_inventory(Cursor::new(data), ceiling(stream), stream, bounds, &[]);
        let first = inspect();
        if let Ok(found) = &first {
            check_inventory(found, entries, bytes)?;
            if input_bytes > ceiling(stream) {
                return Err(Violation::ArchiveInventoryInconsistent);
            }
        }
        if inspect() != first {
            return Err(Violation::ArchiveInventoryInconsistent);
        }
    }
    Ok(())
}

/// Lower-case ASCII letters and digits, the alphabet of an opaque suffix.
fn is_lower_alphanumeric(byte: u8) -> bool {
    byte.is_ascii_lowercase() || byte.is_ascii_digit()
}

/// The grammar of an opaque identifier: its prefix, then 16 to 64 lower-case
/// letters or digits.
fn opaque_grammar(text: &str, prefix: &str) -> bool {
    text.strip_prefix(prefix).is_some_and(|suffix| {
        (16..=64).contains(&suffix.len()) && suffix.bytes().all(is_lower_alphanumeric)
    })
}

/// The grammar of a digest: exactly `length` lower-case hexadecimal digits.
fn hex_grammar(text: &str, length: usize) -> bool {
    text.len() == length
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Parses `$text` as `$type`, requiring it to be accepted exactly when the
/// grammar says and, if accepted, to read back as the same text.
macro_rules! agrees_with_grammar {
    ($text:expr, $type:ty, $grammar:expr) => {
        match <$type>::parse($text) {
            Ok(identifier) if $grammar && identifier.as_str() == $text => {}
            Err(_) if !$grammar => {}
            _ => return Err(Violation::IdentifierInconsistent),
        }
    };
}

fn check_identifiers(data: &[u8]) -> Result<(), Violation> {
    let Ok(text) = std::str::from_utf8(data) else {
        return Ok(());
    };
    agrees_with_grammar!(text, SessionId, opaque_grammar(text, "ses_"));
    agrees_with_grammar!(text, JobId, opaque_grammar(text, "job_"));
    agrees_with_grammar!(text, OperationId, opaque_grammar(text, "op_"));
    agrees_with_grammar!(text, ArtifactId, opaque_grammar(text, "art_"));
    agrees_with_grammar!(text, EvidenceId, opaque_grammar(text, "evd_"));
    agrees_with_grammar!(text, SourceSegmentId, opaque_grammar(text, "sgm_"));
    agrees_with_grammar!(text, TranscriptRevisionId, opaque_grammar(text, "trv_"));
    agrees_with_grammar!(text, TranscriptSegmentId, opaque_grammar(text, "tsg_"));
    agrees_with_grammar!(text, VisualIndexId, opaque_grammar(text, "vix_"));
    agrees_with_grammar!(text, VisualCandidateId, opaque_grammar(text, "vcd_"));
    let digest_after = |prefix: &str| {
        text.strip_prefix(prefix)
            .is_some_and(|digest| hex_grammar(digest, 64))
    };
    agrees_with_grammar!(text, SourceId, digest_after("src_sha256_"));
    agrees_with_grammar!(text, OperationKey, digest_after("opk_sha256_"));
    agrees_with_grammar!(text, Sha256Hex, hex_grammar(text, 64));
    match VisualHash::parse_hex(text) {
        Ok(hash) if hex_grammar(text, 16) && hash.to_hex() == text => {}
        Err(_) if !hex_grammar(text, 16) => {}
        _ => return Err(Violation::IdentifierInconsistent),
    }
    // A managed version key is one safe path segment: 1 to 64 lower-case
    // letters, digits, '.', '_' or '-', first and last a letter or digit.
    let alphanumeric_ends = text.bytes().next().is_some_and(is_lower_alphanumeric)
        && text.bytes().last().is_some_and(is_lower_alphanumeric);
    let managed_key = !text.is_empty()
        && text.len() <= MAX_MANAGED_KEY_BYTES
        && alphanumeric_ends
        && text
            .bytes()
            .all(|byte| is_lower_alphanumeric(byte) || matches!(byte, b'.' | b'_' | b'-'));
    agrees_with_grammar!(text, ManagedVersionKey, managed_key);
    if is_canonical_managed_key(text) != managed_key {
        return Err(Violation::IdentifierInconsistent);
    }
    // A language tag: letters, digits and single inner hyphens, a letter
    // first, at most 35 bytes.
    let language_tag = !text.is_empty()
        && text.len() <= 35
        && text
            .bytes()
            .next()
            .is_some_and(|byte| byte.is_ascii_alphabetic())
        && text
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        && !text.ends_with('-')
        && !text.contains("--");
    agrees_with_grammar!(text, LanguageTag, language_tag);
    // A speaker label: not blank, at most 128 bytes, no control character.
    let speaker_label =
        !text.trim().is_empty() && text.len() <= 128 && !text.chars().any(char::is_control);
    agrees_with_grammar!(text, SpeakerLabel, speaker_label);
    // Identifiers of different kinds never parse from one text.
    let kinds = [
        SessionId::parse(text).is_ok(),
        JobId::parse(text).is_ok(),
        OperationId::parse(text).is_ok(),
        ArtifactId::parse(text).is_ok(),
        EvidenceId::parse(text).is_ok(),
        SourceSegmentId::parse(text).is_ok(),
        TranscriptRevisionId::parse(text).is_ok(),
        TranscriptSegmentId::parse(text).is_ok(),
        VisualIndexId::parse(text).is_ok(),
        VisualCandidateId::parse(text).is_ok(),
        SourceId::parse(text).is_ok(),
        OperationKey::parse(text).is_ok(),
    ];
    if kinds.iter().filter(|accepted| **accepted).count() > 1 {
        return Err(Violation::IdentifierInconsistent);
    }
    Ok(())
}

/// Device names Windows resolves in every directory.
const WINDOWS_DEVICE_NAMES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// Whether one path component is safe on every platform, stated from the
/// grammar's documentation: not empty, `.` or `..`; no control character and
/// none of `\ : < > " | ? *`; no trailing dot or space (Windows drops them);
/// and not a device name, with or without an extension, in any case, nor
/// `COM` or `LPT` with a superscript 1, 2 or 3.
fn safe_component(component: &str) -> bool {
    if component.is_empty() || component == "." || component == ".." {
        return false;
    }
    if component
        .chars()
        .any(|character| character.is_control() || "\\:<>\"|?*".contains(character))
    {
        return false;
    }
    if component.ends_with('.') || component.ends_with(' ') {
        return false;
    }
    let stem = component
        .split('.')
        .next()
        .unwrap_or(component)
        .trim_end_matches(' ')
        .to_ascii_lowercase();
    if WINDOWS_DEVICE_NAMES.contains(&stem.as_str()) {
        return false;
    }
    let characters: Vec<char> = stem.chars().collect();
    let superscript_device = |prefix: [char; 3]| {
        characters.len() == 4
            && characters.iter().take(3).eq(prefix.iter())
            && matches!(characters.get(3), Some('\u{b9}' | '\u{b2}' | '\u{b3}'))
    };
    !(superscript_device(['c', 'o', 'm']) || superscript_device(['l', 'p', 't']))
}

fn check_input_path(data: &[u8]) -> Result<(), Violation> {
    let Ok(text) = std::str::from_utf8(data) else {
        return Ok(());
    };
    let components: Vec<&str> = text.split('/').collect();
    let safe_path = !text.is_empty()
        && text.len() <= MAX_INPUT_PATH_BYTES
        && components.len() <= MAX_INPUT_PATH_COMPONENTS
        && components.iter().all(|component| safe_component(component));
    match RelativeInputPath::parse(text) {
        Ok(path)
            if safe_path
                && path.as_str() == text
                && path.components().eq(components.iter().copied()) => {}
        Err(_) if !safe_path => {}
        _ => return Err(Violation::InputPathInconsistent),
    }
    // A bundle name: one lower-case letter or digit, then up to 63 of
    // lower-case letters, digits, '_' and '-'.
    let bytes = text.as_bytes();
    let bundle_name = !bytes.is_empty()
        && bytes.len() <= MAX_BUNDLE_NAME_BYTES
        && bytes
            .first()
            .is_some_and(|byte| is_lower_alphanumeric(*byte))
        && bytes
            .iter()
            .all(|byte| is_lower_alphanumeric(*byte) || matches!(byte, b'_' | b'-'));
    match BundleName::parse(text) {
        Ok(name) if bundle_name && name.as_str() == text => Ok(()),
        Err(_) if !bundle_name => Ok(()),
        _ => Err(Violation::InputPathInconsistent),
    }
}
