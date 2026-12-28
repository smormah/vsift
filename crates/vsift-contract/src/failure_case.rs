//! The fixed sentences that name the case of a failure, and the remediations
//! of the answers that had none (Q24, after `0.4.1`; #724).
//!
//! The message of an error is fixed prose chosen by its failure code, so that
//! it can never carry an argument, a path or provider output. A few answers
//! share their code with causes that are not alike, and the code's sentence
//! says the wrong thing for them: a read that came before the first part of a
//! transcript is `BUSY`, "temporarily busy", when what is true is that the
//! transcript is not published yet; a command that needs a person at a
//! terminal is `INVALID_ARGUMENT`, "the arguments are invalid", when its
//! arguments are fine. [`FailureCase`] is the closed list of the sentences
//! that replace the code's for those answers. Nothing is interpolated into
//! them, so an error still cannot leak what it was asked.

use vsift_domain::FailureCode;

/// One answer whose message is its own sentence, not its code's.
///
/// The list is closed on purpose: a new entry is a decision, made with its
/// tests, its example and its documentation, and never a string a caller
/// passes. The code each entry belongs to is [`Self::code`], and a response
/// whose code is another keeps the code's own sentence.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FailureCase {
    /// A read of a transcript, before its transcription published a first
    /// part, while the job runs or waits its turn (`BUSY`).
    TranscriptNotYetAvailable,
    /// The same read when the transcription was interrupted
    /// (`INVALID_ARGUMENT`): waiting does not help, `job resume` does.
    TranscriptInterrupted,
    /// Plain `setup` asked for JSON or events (`INVALID_ARGUMENT`): it asks a
    /// person questions, so it needs a terminal.
    NeedsATerminal,
    /// `session clean` without `--expired` (`INVALID_ARGUMENT`).
    ExpiredRequired,
}

impl FailureCase {
    /// Every case, for tests that hold each sentence to the contract.
    pub const ALL: [Self; 4] = [
        Self::TranscriptNotYetAvailable,
        Self::TranscriptInterrupted,
        Self::NeedsATerminal,
        Self::ExpiredRequired,
    ];

    /// The failure code the case belongs to.
    #[must_use]
    pub const fn code(self) -> FailureCode {
        match self {
            Self::TranscriptNotYetAvailable => FailureCode::Busy,
            Self::TranscriptInterrupted | Self::NeedsATerminal | Self::ExpiredRequired => {
                FailureCode::InvalidArgument
            }
        }
    }

    /// The fixed sentence, which names no command line, path, session or job.
    #[must_use]
    pub const fn sentence(self) -> &'static str {
        match self {
            Self::TranscriptNotYetAvailable => "The transcript is not available yet.",
            Self::TranscriptInterrupted => {
                "The transcript is not available: its transcription was interrupted."
            }
            Self::NeedsATerminal => "This command needs a person at a terminal.",
            Self::ExpiredRequired => "The --expired option is required.",
        }
    }
}

/// Remediation of `session clean` without `--expired` (Q24, gap 3 of A1's
/// run 3). The command only ever removes expired sessions, and says so; the
/// suggested command lists what it would remove without removing it.
pub const SESSION_CLEAN_EXPIRED_REMEDIATION: &str = "session clean removes only sessions that have expired, so it needs the --expired option. Nothing was changed. Run the suggested command to list the expired sessions without removing any; run it again without --dry-run to remove them.";

/// Remediation of a file that could not be opened as a video, from `watch`,
/// `ingest` or `vsift <file>` (Q24, gap 14 of A1's run 3).
///
/// The answer's code, `INVALID_SOURCE`, stays; before Q24 it carried no
/// remediation at all. The cause is not typed any finer than "could not be
/// opened as a video", so the text lists what that covers and what to do.
/// Fixed prose; it names no path.
pub const SOURCE_NOT_A_VIDEO_REMEDIATION: &str = "VSift could not open this file as a video, and nothing was changed. It opens MP4 and MOV files and Matroska and WebM files, with video in H.264, H.265, VP8, VP9, AV1 or MPEG-4 and audio in AAC, MP3, Opus, Vorbis, FLAC or uncompressed PCM. A file of another kind, an AVI, FLV or WMV file, a video in another codec, a damaged file, a file over four hours or over the size limits and a file that changed while VSift read it are all refused this way. Check that the file plays in an ordinary player and is not being written to. If it is another format, re-save it as MP4 or MKV and open the new file; if it may be the wrong file, ask the user which one they meant.";

#[cfg(test)]
mod tests {
    use vsift_domain::FailureCode;

    use super::FailureCase;
    use crate::OperationResponse;

    /// A case replaces the message of its own code and never another's, so a
    /// sentence cannot be put on an answer it does not describe.
    #[test]
    fn a_case_applies_only_to_its_own_code() {
        let busy = OperationResponse::<serde_json::Value>::failure("search", FailureCode::Busy);
        assert_eq!(
            busy.clone()
                .with_failure_case(FailureCase::TranscriptNotYetAvailable)
                .error_message(),
            FailureCase::TranscriptNotYetAvailable.sentence()
        );
        assert_eq!(
            busy.clone()
                .with_failure_case(FailureCase::ExpiredRequired)
                .error_message(),
            busy.error_message()
        );
        let invalid =
            OperationResponse::<serde_json::Value>::failure("setup", FailureCode::InvalidArgument);
        assert_eq!(
            invalid.error_message(),
            "The arguments of this request are invalid."
        );
        for case in FailureCase::ALL {
            let response = OperationResponse::<serde_json::Value>::failure("setup", case.code())
                .with_failure_case(case);
            assert_eq!(response.error_message(), case.sentence(), "{case:?}");
        }
    }

    #[test]
    fn each_case_has_a_distinct_host_neutral_sentence() {
        let mut seen = Vec::new();
        for case in FailureCase::ALL {
            let sentence = case.sentence();
            assert!(!sentence.is_empty() && sentence.len() <= 120, "{case:?}");
            assert!(!sentence.contains("command line"), "{case:?}");
            assert!(!seen.contains(&sentence), "{case:?}");
            seen.push(sentence);
        }
    }
}
