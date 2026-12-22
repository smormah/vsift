//! Verified reads of committed transcript, visual-index, screen-text, evidence and speaker records
//! and the source copy.

use std::{io::Read, path::PathBuf};

use cap_fs_ext::DirExt;
use cap_std::fs::Dir;
use vsift_application::SessionStorageError;
use vsift_domain::{
    EvidenceRecord, ScreenTextIndex, SessionId, SessionPhase, SourceId, SpeakerRecordParts,
    TranscriptRevision, TranscriptRevisionId, VisualIndex,
};

use super::map_committed_io;
use super::{
    ARTIFACTS_DIRECTORY, CommittedSource, FilesystemSessionStore, SESSIONS_DIRECTORY,
    SessionReadHold, SessionStatus, SpeakerRecordRead, StoredArtifact, StoredArtifactKind,
    chain::read_committed_manifest, map_storage_io, open_regular_file, sha256_hex,
};
use crate::VerifiedSourceIdentity;

impl FilesystemSessionStore {
    /// Reads the latest committed transcript revision of an open session.
    ///
    /// The record is read under a shared lifetime hold, its size and SHA-256
    /// are checked against the committed manifest, and it is rebuilt through
    /// the domain constructors. The committed status is returned beside it so
    /// callers can present lifecycle and scope cursors to it.
    ///
    /// # Errors
    ///
    /// Closed or expired sessions conflict; a changed, oversized or invalid
    /// record is an integrity failure.
    pub fn read_transcript(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
    ) -> Result<Option<(TranscriptRevision, SessionStatus)>, SessionStorageError> {
        self.read_transcript_where(session_id, now_unix_seconds, |_| true)
    }

    /// Reads one committed transcript revision of an open session by identity.
    ///
    /// Every revision stays readable after a newer one supersedes it, so a
    /// citation of an older revision can always be resolved (ADR 0017). Records
    /// are read newest first, each verified and decoded as by
    /// [`Self::read_transcript`], until one has `revision`'s identity.
    ///
    /// # Errors
    ///
    /// As [`Self::read_transcript`]; a revision the session does not hold is
    /// `Ok(None)`.
    pub fn read_transcript_revision(
        &self,
        session_id: &SessionId,
        revision: &TranscriptRevisionId,
        now_unix_seconds: u64,
    ) -> Result<Option<(TranscriptRevision, SessionStatus)>, SessionStorageError> {
        self.read_transcript_where(session_id, now_unix_seconds, |candidate| {
            candidate.id() == revision
        })
    }

    /// Reads the newest committed transcript revision of an open session, if
    /// it has one, and the committed status, both from one manifest.
    ///
    /// A caller that needs both, such as a commit that must follow the
    /// session, never pairs a head without a revision with a generation that
    /// already holds one: separate reads could see a commit in between.
    ///
    /// # Errors
    ///
    /// As [`Self::read_transcript`].
    pub fn read_transcript_head(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
    ) -> Result<(Option<TranscriptRevision>, SessionStatus), SessionStorageError> {
        let mut status = None;
        let newest = self.read_transcript_scan(
            session_id,
            now_unix_seconds,
            |_| true,
            |observed| status = Some(observed.clone()),
        )?;
        match (newest, status) {
            (Some((revision, status)), _) => Ok((Some(revision), status)),
            (None, Some(status)) => Ok((None, status)),
            (None, None) => Err(SessionStorageError::StateConflict),
        }
    }

    /// Hands every committed transcript revision of an open session to
    /// `visit`, newest first, each verified and decoded as by
    /// [`Self::read_transcript`]. `handoff check --session` reads every
    /// revision's segment identities with it, because a handoff may cite an
    /// older revision (P13 PR 5). Nothing is renewed or written.
    ///
    /// # Errors
    ///
    /// As [`Self::read_transcript`].
    pub fn visit_transcript_revisions(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
        mut visit: impl FnMut(&TranscriptRevision),
    ) -> Result<(), SessionStorageError> {
        self.read_transcript_where(session_id, now_unix_seconds, |revision| {
            visit(revision);
            false
        })
        .map(|_| ())
    }

    /// Reads the revision numbered `number` of an open session, open or
    /// sealed (ADR 0033: a since token names its revision by number, which no
    /// other revision of the session has).
    ///
    /// # Errors
    ///
    /// As [`Self::read_transcript`]; a number the session does not hold is
    /// `Ok(None)`.
    pub fn read_transcript_where_number(
        &self,
        session_id: &SessionId,
        number: u32,
        now_unix_seconds: u64,
    ) -> Result<Option<(TranscriptRevision, SessionStatus)>, SessionStorageError> {
        self.read_transcript_where(session_id, now_unix_seconds, |candidate| {
            candidate.number() == number
        })
    }

    /// Reads a session's open revision (ADR 0033) from its parts, if it has
    /// one, verified and decoded as [`Self::read_transcript`] reads a record.
    ///
    /// # Errors
    ///
    /// As [`Self::read_transcript`].
    pub fn read_open_transcript(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
    ) -> Result<Option<crate::OpenRevisionRecord>, SessionStorageError> {
        let _hold = self.acquire_read(session_id)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_committed_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        let record = committed
            .manifest
            .lifecycle
            .ok_or(SessionStorageError::StateConflict)?;
        let status = record.to_status(session_id.clone(), committed.manifest.generation)?;
        if status.phase() != SessionPhase::Open || status.lifetime().expired(now_unix_seconds) {
            return Err(SessionStorageError::StateConflict);
        }
        let parts: Vec<&StoredArtifact> = record
            .artifacts
            .iter()
            .filter(|artifact| artifact.kind == StoredArtifactKind::TranscriptPart)
            .collect();
        if parts.is_empty() {
            return Ok(None);
        }
        let artifacts = session
            .open_dir_nofollow(ARTIFACTS_DIRECTORY)
            .map_err(map_committed_io)?;
        read_transcript_parts(&artifacts, &parts, status.source_id()).map(Some)
    }

    pub(super) fn read_transcript_where(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
        wanted: impl FnMut(&TranscriptRevision) -> bool,
    ) -> Result<Option<(TranscriptRevision, SessionStatus)>, SessionStorageError> {
        self.read_transcript_scan(session_id, now_unix_seconds, wanted, |_| {})
    }

    /// The first revision, newest first, that `wanted` accepts; `observed`
    /// sees the status of the manifest read, whatever is found.
    fn read_transcript_scan(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
        mut wanted: impl FnMut(&TranscriptRevision) -> bool,
        observed: impl FnOnce(&SessionStatus),
    ) -> Result<Option<(TranscriptRevision, SessionStatus)>, SessionStorageError> {
        let _hold = self.acquire_read(session_id)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_committed_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        let record = committed
            .manifest
            .lifecycle
            .ok_or(SessionStorageError::StateConflict)?;
        let status = record.to_status(session_id.clone(), committed.manifest.generation)?;
        if status.phase() != SessionPhase::Open || status.lifetime().expired(now_unix_seconds) {
            return Err(SessionStorageError::StateConflict);
        }
        observed(&status);
        let parts: Vec<&StoredArtifact> = record
            .artifacts
            .iter()
            .filter(|artifact| artifact.kind == StoredArtifactKind::TranscriptPart)
            .collect();
        let mut records = record
            .artifacts
            .iter()
            .rev()
            .filter(|artifact| artifact.kind == StoredArtifactKind::TranscriptRecord)
            .peekable();
        if records.peek().is_none() && parts.is_empty() {
            return Ok(None);
        }
        let artifacts = session
            .open_dir_nofollow(ARTIFACTS_DIRECTORY)
            .map_err(map_committed_io)?;
        // An open revision (ADR 0033) is the newest: it supersedes the newest
        // sealed one, and no other revision is sealed while it is open.
        if !parts.is_empty() {
            let open = read_transcript_parts(&artifacts, &parts, status.source_id())?;
            if wanted(&open.revision) {
                return Ok(Some((open.revision, status)));
            }
        }
        for artifact in records {
            let revision = read_transcript_artifact(&artifacts, artifact, status.source_id())?;
            if wanted(&revision) {
                return Ok(Some((revision, status)));
            }
        }
        Ok(None)
    }

    /// Reads the newest committed visual-index revision of an open session.
    ///
    /// Each revision holds every window of the one before it, so only the
    /// newest record is read. It is read under a shared lifetime hold, its
    /// size and SHA-256 are checked against the committed manifest, and it is
    /// decoded strictly (window grid, coverage and change rules, identities)
    /// and must describe the session's source.
    ///
    /// # Errors
    ///
    /// Closed or expired sessions conflict; a changed, oversized or invalid
    /// record is an integrity failure, and a newer record version is
    /// unsupported.
    pub fn read_visual_index(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
    ) -> Result<Option<(VisualIndex, SessionStatus)>, SessionStorageError> {
        let _hold = self.acquire_read(session_id)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_committed_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        let record = committed
            .manifest
            .lifecycle
            .ok_or(SessionStorageError::StateConflict)?;
        let status = record.to_status(session_id.clone(), committed.manifest.generation)?;
        if status.phase() != SessionPhase::Open || status.lifetime().expired(now_unix_seconds) {
            return Err(SessionStorageError::StateConflict);
        }
        let Some(newest) = record
            .artifacts
            .iter()
            .rev()
            .find(|artifact| artifact.kind == StoredArtifactKind::VisualIndexRecord)
        else {
            return Ok(None);
        };
        let artifacts = session
            .open_dir_nofollow(ARTIFACTS_DIRECTORY)
            .map_err(map_committed_io)?;
        let index = read_visual_index_artifact(&artifacts, newest, session_id, status.source_id())?;
        Ok(Some((index, status)))
    }

    /// The newest speaker record of an open session that labels `revision_id`, with
    /// how many speaker records the session holds and its published status.
    ///
    /// Records are read from the newest back; each is checked against the committed
    /// manifest's size and SHA-256 before any byte is interpreted, then decoded
    /// strictly ([`crate::decode_speaker_record`]) and must describe the session's
    /// source. The labels are not read: the caller derives them from the record and
    /// its revision. `revision_id` of `None` takes the newest record of any revision.
    ///
    /// # Errors
    ///
    /// Closed or expired sessions conflict; a changed, oversized or invalid record is
    /// an integrity failure, and a newer record version is unsupported.
    pub fn read_speaker_record(
        &self,
        session_id: &SessionId,
        revision_id: Option<&TranscriptRevisionId>,
        now_unix_seconds: u64,
    ) -> Result<SpeakerRecordRead, SessionStorageError> {
        let _hold = self.acquire_read(session_id)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_committed_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        let record = committed
            .manifest
            .lifecycle
            .ok_or(SessionStorageError::StateConflict)?;
        let status = record.to_status(session_id.clone(), committed.manifest.generation)?;
        if status.phase() != SessionPhase::Open || status.lifetime().expired(now_unix_seconds) {
            return Err(SessionStorageError::StateConflict);
        }
        let speaker_artifacts: Vec<&StoredArtifact> = record
            .artifacts
            .iter()
            .filter(|artifact| artifact.kind == StoredArtifactKind::SpeakerRecord)
            .collect();
        let count = speaker_artifacts.len();
        let mut found = None;
        if !speaker_artifacts.is_empty() {
            let artifacts = session
                .open_dir_nofollow(ARTIFACTS_DIRECTORY)
                .map_err(map_committed_io)?;
            for artifact in speaker_artifacts.iter().rev() {
                let parts =
                    read_speaker_artifact(&artifacts, artifact, session_id, status.source_id())?;
                if revision_id.is_none_or(|wanted| &parts.revision_id == wanted) {
                    found = Some(parts);
                    break;
                }
            }
        }
        Ok(SpeakerRecordRead {
            record: found,
            records: count,
            status,
        })
    }

    /// Reads the newest committed screen-text index revision of an open session
    /// (ADR 0030), with the session's status.
    ///
    /// Each revision of an index carries on the frames of the one before it, or
    /// replaces quick readings with complete ones, so only the newest record is
    /// read. It is read under a shared lifetime hold, its
    /// size and SHA-256 are checked against the committed manifest, and it is
    /// decoded strictly and must describe the session's source.
    ///
    /// # Errors
    ///
    /// Closed or expired sessions conflict; a changed, oversized or invalid
    /// record is an integrity failure, and a newer record version is
    /// unsupported.
    pub fn read_screen_text_index(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
    ) -> Result<(Option<ScreenTextIndex>, SessionStatus), SessionStorageError> {
        let _hold = self.acquire_read(session_id)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_committed_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        let record = committed
            .manifest
            .lifecycle
            .ok_or(SessionStorageError::StateConflict)?;
        let status = record.to_status(session_id.clone(), committed.manifest.generation)?;
        if status.phase() != SessionPhase::Open || status.lifetime().expired(now_unix_seconds) {
            return Err(SessionStorageError::StateConflict);
        }
        let Some(newest) = record
            .artifacts
            .iter()
            .rev()
            .find(|artifact| artifact.kind == StoredArtifactKind::ScreenTextIndexRecord)
        else {
            return Ok((None, status));
        };
        let artifacts = session
            .open_dir_nofollow(ARTIFACTS_DIRECTORY)
            .map_err(map_committed_io)?;
        let index =
            read_screen_text_index_artifact(&artifacts, newest, session_id, status.source_id())?;
        Ok((Some(index), status))
    }

    /// How many more screen-text index revisions the open session may hold
    /// (at most [`crate::MAX_SCREEN_TEXT_INDEX_RECORDS`] in all). `ocr` asks
    /// before it reads anything, so a session with none left costs no runner
    /// work (RV-2 finding 5).
    ///
    /// # Errors
    ///
    /// The same as [`Self::read_screen_text_index`], without decoding a record.
    pub fn screen_text_revisions_left(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
    ) -> Result<usize, SessionStorageError> {
        let _hold = self.acquire_read(session_id)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_committed_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        let record = committed
            .manifest
            .lifecycle
            .ok_or(SessionStorageError::StateConflict)?;
        let status = record.to_status(session_id.clone(), committed.manifest.generation)?;
        if status.phase() != SessionPhase::Open || status.lifetime().expired(now_unix_seconds) {
            return Err(SessionStorageError::StateConflict);
        }
        let held = record
            .artifacts
            .iter()
            .filter(|artifact| artifact.kind == StoredArtifactKind::ScreenTextIndexRecord)
            .count();
        Ok(crate::MAX_SCREEN_TEXT_INDEX_RECORDS.saturating_sub(held))
    }

    /// Opens the committed private source copy of an open session under a
    /// shared lifetime hold, with the identity its lifecycle record gives it.
    pub(crate) fn committed_source(
        &self,
        session_id: &SessionId,
        now_unix_seconds: u64,
    ) -> Result<CommittedSource, SessionStorageError> {
        let hold = self.acquire_read(session_id)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_committed_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        let record = committed
            .manifest
            .lifecycle
            .ok_or(SessionStorageError::StateConflict)?;
        let status = record.to_status(session_id.clone(), committed.manifest.generation)?;
        if status.phase() != SessionPhase::Open || status.lifetime().expired(now_unix_seconds) {
            return Err(SessionStorageError::StateConflict);
        }
        let directory = session
            .open_dir_nofollow(ARTIFACTS_DIRECTORY)
            .map_err(map_committed_io)?;
        let directory_path = self
            .root_path
            .join(SESSIONS_DIRECTORY)
            .join(session_id.as_str())
            .join(ARTIFACTS_DIRECTORY);
        let verified_identity = match record.verified_source_identity.as_deref() {
            None => None,
            Some(text) => Some(
                VerifiedSourceIdentity::parse(text).ok_or(SessionStorageError::IntegrityFailure)?,
            ),
        };
        Ok(CommittedSource {
            directory,
            directory_path,
            hold,
            source_id: status.source_id().clone(),
            file_name: record.source_name,
            bytes: status.source_bytes(),
            verified_identity,
        })
    }
}

impl FilesystemSessionStore {
    /// Opens the existing artifact directory under a verified session and lifetime hold.
    /// The returned capability is for internal media staging; P05 owns publication.
    pub(crate) fn source_artifact_directory(
        &self,
        session_id: &SessionId,
    ) -> Result<(Dir, PathBuf, SessionReadHold), SessionStorageError> {
        let hold = self.acquire_read(session_id)?;
        let sessions = self
            .root
            .open_dir_nofollow(SESSIONS_DIRECTORY)
            .map_err(map_storage_io)?;
        let session = sessions
            .open_dir_nofollow(session_id.as_str())
            .map_err(map_storage_io)?;
        let committed = read_committed_manifest(&session, session_id, self.chain_check())?;
        if let Some(record) = committed.manifest.lifecycle {
            let status = record.to_status(session_id.clone(), committed.manifest.generation)?;
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| SessionStorageError::Io)?
                .as_secs();
            if status.phase() != SessionPhase::Open || status.lifetime().expired(now) {
                return Err(SessionStorageError::StateConflict);
            }
        }
        let artifacts = session
            .open_dir_nofollow(ARTIFACTS_DIRECTORY)
            .map_err(map_storage_io)?;
        let path = self
            .root_path
            .join(SESSIONS_DIRECTORY)
            .join(session_id.as_str())
            .join(ARTIFACTS_DIRECTORY);
        Ok((artifacts, path, hold))
    }
}

/// Reads, verifies and decodes one transcript record artifact.
///
/// The recorded size and digest are checked before any byte is interpreted;
/// the record is then decoded strictly and must describe `source_id`. The
/// artifact record's size was already bounded by its kind, so the read is too.
pub(super) fn read_transcript_artifact(
    directory: &Dir,
    artifact: &StoredArtifact,
    source_id: &SourceId,
) -> Result<TranscriptRevision, SessionStorageError> {
    let file = open_regular_file(directory, &artifact.name, false).map_err(map_committed_io)?;
    let mut bytes = Vec::new();
    file.take(artifact.bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(map_storage_io)?;
    if u64::try_from(bytes.len()).ok() != Some(artifact.bytes)
        || sha256_hex(&bytes) != artifact.sha256
    {
        return Err(SessionStorageError::IntegrityFailure);
    }
    let revision = crate::decode_transcript_record(&bytes)?;
    if revision.source_id() != source_id {
        return Err(SessionStorageError::IntegrityFailure);
    }
    Ok(revision)
}

/// Reads, verifies and decodes every part of a session's open revision (ADR
/// 0033), in the order the manifest lists them: each part's recorded size
/// and digest are checked before any byte is interpreted, and the revision
/// must describe `source_id`.
pub(super) fn read_transcript_parts(
    directory: &Dir,
    parts: &[&StoredArtifact],
    source_id: &SourceId,
) -> Result<crate::OpenRevisionRecord, SessionStorageError> {
    let mut encoded = Vec::with_capacity(parts.len());
    for artifact in parts {
        let file = open_regular_file(directory, &artifact.name, false).map_err(map_committed_io)?;
        let mut bytes = Vec::new();
        file.take(artifact.bytes.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(map_storage_io)?;
        if u64::try_from(bytes.len()).ok() != Some(artifact.bytes)
            || sha256_hex(&bytes) != artifact.sha256
        {
            return Err(SessionStorageError::IntegrityFailure);
        }
        encoded.push(bytes);
    }
    let open = crate::decode_transcript_parts(&encoded)?;
    if open.revision.source_id() != source_id {
        return Err(SessionStorageError::IntegrityFailure);
    }
    Ok(open)
}

/// Reads, verifies and decodes one visual-index record artifact.
///
/// As for transcript records, the recorded size and digest are checked
/// before any byte is interpreted; the record is then decoded strictly, must
/// belong to `session_id` and must describe `source_id`.
pub(super) fn read_visual_index_artifact(
    directory: &Dir,
    artifact: &StoredArtifact,
    session_id: &SessionId,
    source_id: &SourceId,
) -> Result<VisualIndex, SessionStorageError> {
    let file = open_regular_file(directory, &artifact.name, false).map_err(map_committed_io)?;
    let mut bytes = Vec::new();
    file.take(artifact.bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(map_storage_io)?;
    if u64::try_from(bytes.len()).ok() != Some(artifact.bytes)
        || sha256_hex(&bytes) != artifact.sha256
    {
        return Err(SessionStorageError::IntegrityFailure);
    }
    let index = crate::decode_visual_index_record(&bytes, session_id)?;
    if index.source_id() != source_id {
        return Err(SessionStorageError::IntegrityFailure);
    }
    Ok(index)
}

/// Reads, verifies and decodes one screen-text index record artifact (ADR 0030).
///
/// As for the other records, the recorded size and digest are checked before
/// any byte is interpreted; the record is then decoded strictly, must belong to
/// `session_id` and must describe `source_id`.
pub(super) fn read_screen_text_index_artifact(
    directory: &Dir,
    artifact: &StoredArtifact,
    session_id: &SessionId,
    source_id: &SourceId,
) -> Result<ScreenTextIndex, SessionStorageError> {
    let file = open_regular_file(directory, &artifact.name, false).map_err(map_committed_io)?;
    let mut bytes = Vec::new();
    file.take(artifact.bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(map_storage_io)?;
    if u64::try_from(bytes.len()).ok() != Some(artifact.bytes)
        || sha256_hex(&bytes) != artifact.sha256
    {
        return Err(SessionStorageError::IntegrityFailure);
    }
    let index = crate::decode_screen_text_index_record(&bytes, session_id)?;
    if index.scope().source_id != *source_id {
        return Err(SessionStorageError::IntegrityFailure);
    }
    Ok(index)
}

/// Reads, verifies and decodes one evidence record artifact.
///
/// As for the other records, the recorded size and digest are checked
/// before any byte is interpreted; the record is then decoded strictly,
/// must belong to `session_id` and must describe `source_id`.
pub(super) fn read_evidence_artifact(
    directory: &Dir,
    artifact: &StoredArtifact,
    session_id: &SessionId,
    source_id: &SourceId,
) -> Result<EvidenceRecord, SessionStorageError> {
    let file = open_regular_file(directory, &artifact.name, false).map_err(map_committed_io)?;
    let mut bytes = Vec::new();
    file.take(artifact.bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(map_storage_io)?;
    if u64::try_from(bytes.len()).ok() != Some(artifact.bytes)
        || sha256_hex(&bytes) != artifact.sha256
    {
        return Err(SessionStorageError::IntegrityFailure);
    }
    let record = crate::decode_evidence_record(&bytes, session_id)?;
    if record.source_id() != source_id {
        return Err(SessionStorageError::IntegrityFailure);
    }
    Ok(record)
}

/// Reads, verifies and decodes one speaker record artifact (ADR 0031).
///
/// As for the other records, the recorded size and digest are checked before any
/// byte is interpreted; the record is then decoded strictly, must belong to
/// `session_id` and must describe `source_id`.
pub(super) fn read_speaker_artifact(
    directory: &Dir,
    artifact: &StoredArtifact,
    session_id: &SessionId,
    source_id: &SourceId,
) -> Result<SpeakerRecordParts, SessionStorageError> {
    let file = open_regular_file(directory, &artifact.name, false).map_err(map_committed_io)?;
    let mut bytes = Vec::new();
    file.take(artifact.bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(map_storage_io)?;
    if u64::try_from(bytes.len()).ok() != Some(artifact.bytes)
        || sha256_hex(&bytes) != artifact.sha256
    {
        return Err(SessionStorageError::IntegrityFailure);
    }
    let parts = crate::decode_speaker_record(&bytes, session_id)?;
    if &parts.source_id != source_id {
        return Err(SessionStorageError::IntegrityFailure);
    }
    Ok(parts)
}
