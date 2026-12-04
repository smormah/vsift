# Architecture

VSift is a local-first Rust application that converts technical video into evidence an AI coding agent can inspect progressively.

## Dependency rule

```text
          vsift-cli (host)
            |          |
            v          v
   vsift (engine) --> vsift-contract
            |               |
            v               |
 vsift-infrastructure       |
            |               |
            v               v
        vsift-application <-+
            |
            v
       vsift-domain
```

- `vsift-domain` owns stable business concepts and invariants. It has no infrastructure dependencies.
- `vsift-application` owns use cases and the ports required from infrastructure, including
  the `Clock` and `IdentifierSource` ports that keep time and identity out of use cases.
- `vsift-infrastructure` implements process, filesystem, provider, and persistence ports,
  plus the system clock, random identifiers and session-root location.
- `vsift-contract` owns the versioned v1 JSON wire types and the mapping from domain and
  application values into them, so every host emits identical JSON
  ([ADR 0016](decisions/0016-embeddable-engine-and-evidence-contract.md)). It depends only
  on `vsift-domain`, `vsift-application`, `serde` and `serde_json`; never on
  infrastructure or a host.
- `vsift` is the embeddable engine and the composition root for use cases. A host builds
  an `Engine` from explicit configuration (session root, per-user configuration location,
  host isolation) and injected clock and identifier ports, then calls typed operations
  that return typed results and a typed `EngineError`. It re-exports the domain and
  application value types its API uses and mirrors infrastructure errors, so hosts never
  depend on the inner crates. Its Rust API is 0.x and unstable.
- `vsift-cli` is a thin host. It parses arguments, resolves effective configuration,
  builds one engine per invocation and presents results: human text, JSON through
  `vsift-contract` types, exit codes and the output byte budget. Its normal dependencies
  are `vsift` and `vsift-contract` only; the opt-in P06 checkpoint test still reaches
  `vsift-application` and `vsift-infrastructure` as development dependencies.
- `vsift-mcp` is the host behind `vsift mcp` ([ADR 0039](decisions/0039-a-thin-mcp-server.md)): a
  local MCP server over standard input and output. Each tool runs one CLI command (this same
  executable, by its own path, with `--json`) in a process of its own and returns its v1 envelope
  unchanged, so it holds no engine state between calls. Of VSift's crates it depends on
  `vsift-contract` alone (its other dependencies are the protocol crate `rmcp` and crates the workspace
  already uses); `vsift-cli` composes it for its `mcp` command.

Arrows show the only permitted dependency directions; every path ends at
`vsift-domain`, and a crate may also use any crate further down its path (the engine
names domain types directly, for example). Cross-crate access uses each crate's public
root exports; implementation modules remain private. Hosts sit beside `vsift-cli` and use
only `vsift` and `vsift-contract`: `vsift-mcp` today (ADR 0039), and later a worker, an
indexing service and a desktop application.

## Runtime boundary

FFmpeg, FFprobe, `whisper.cpp`, OCR engines, and future local models are external providers. VSift invokes approved executables with explicit argument arrays and never through a command shell.

The P02 process boundary implements:

- canonical absolute executable selection with explicit provenance;
- exact argument arrays, null stdin, the provider's own canonical folder as its working
  directory (#469) and a cleared, explicitly allowlisted child environment;
- independent concurrent stdout/stderr drains capped at 64 KiB per stream;
- one operation deadline, caller cancellation, graceful/forced escalation and final reap;
- Windows Job Object or Unix process-group descendant lifecycle containment; and
- an effective-control report that distinguishes process containment from inherited
  strict Linux worker isolation.

The boundary is intended to support these additional capabilities as later adapters
are implemented and qualified:

- managed-runtime identity verification and compatibility policy;
- simpler cross-platform builds and licensing analysis;
- per-stage provider contracts and strict worker-host integration.

Direct native linking requires benchmark evidence and an accepted architecture decision record.

A child process or Unix process group alone does not provide filesystem/network
isolation or kernel CPU/memory/PID caps. Required strict-worker isolation therefore
fails with `ISOLATION_UNAVAILABLE` unless a trusted Linux host attests inherited
container/cgroup controls. Ambient `PATH` discovery remains bring-your-own, with
unverified provenance: P06 verifies a selected FFmpeg/FFprobe pair by running a fixture
through it, and since P13 a managed version (Ubuntu 24.04 x64) is identified by digest on
every use ([ADR 0015](decisions/0015-r0-delivery-replan.md),
[ADR 0023](decisions/0023-r0-distribution-managed-installation-and-handoff-check.md)).
See the [baseline review](planning/baseline-review.md) and
[process contract](planning/architecture-and-contracts.md#7-multiprocessing-admission-and-cancellation).

## Data lifecycle

The first product slice uses self-contained investigation workspaces rather than a permanent database:

```text
source video
    |
ephemeral session
    |-- manifest
    |-- transcript records
    |-- visual candidates
    `-- derived artifacts
          |
          +-- automatically removed
          `-- explicitly retained as a portable bundle
```

The scoped R1 persistent catalogue indexes retained bundles through an application
port. It is never part of the default desktop lifecycle, and an embedded database
adapter does not become the domain model or a distributed work queue. See the
[R1 industrial capability expansion](planning/r1-industrial-capability-expansion.md).

P03 defines the storage boundary; P05 composes its ephemeral profile into the
foreground CLI. The
domain distinguishes a caller's `ephemeral` or `durable` requirement from the
publication guarantee qualified for an adapter. The application authorizes a
session-store initialization only after that guarantee check. Consequently, an
explicit durable request cannot reach the mutating port while the R0 desktop adapter
is qualified only for process-crash-consistent publication.

The internal filesystem adapter provisions or opens an explicit private owned root,
validates Unix owner/mode or the Windows DACL, and keeps all subsequent operations
relative to held directory capabilities. It rejects traversal, reserved/ADS names,
links at metadata and lock boundaries, and root-policy changes before mutation.
Stable OS lock anchors implement immutable root-wide weighted admission, shared read
and writer lifetime holds, exclusive cleanup coordination, and short metadata-writer
transactions in the order admission -> lifetime -> writer.

Initialization publishes generation zero atomically. Later publication requires the
caller's expected generation, installs an immutable checksummed manifest, and replaces
the commit pointer only after validation and file synchronization. Recovery verifies
the bounded manifest chain, ignores unpublished attempts, and rejects corrupt, missing
or future-version metadata. Fault and child-process tests cover every manifest/pointer
write, flush and rename boundary. An ephemeral session is process-crash consistent.
A durable session (ADR 0020; an engine request, or since P11 PR 2 any session of a
durable worker workspace created by `session init-workspace`) also synchronises the
artifact, generation and session directories before it acknowledges; since P10 PR 4
the adapter offers it only on the qualified Ubuntu 24.04 / local ext4 profile (ADR
0010's crash campaign, `durable_profile`), and an explicit durable request anywhere
else fails before admission or mutation.

P05 registers each new session in a bounded root-local hash index before source
staging. A held marker lock protects an opener across processes. Source binding,
renewal, close and artifact publication extend the same immutable manifest chain.
Each list/clean page holds whole buckets in order, as many as fit within 256
registrations (#371; until `0.2.2` a page was one bucket, so scattered sessions
came back one a page). Cleanup claims an
exclusive lifetime lock, validates the contained owned tree, quarantines it,
and removes it without touching the original or a retained export. Expiry makes
a temporary session eligible for cleanup; with no background process, physical
cleanup requires a later explicit clean invocation and does not occur at the
expiration instant. The [P05 qualification record](planning/p05-session-qualification.md)
and [ADR 0013](decisions/0013-retained-bundle-publication.md) specify bundle
portability and the unchanged publication guarantee.

## Proposed worker execution extension

The [implementation blueprint](planning/README.md) proposes single-host multiprocessing,
bounded admission, checkpoint recovery and explicit durable workspaces in the first
functional release. A server supervisor would stage sources and manage its own queue,
tenant authorization and durable remote result storage. Default desktop investigations
remain disposable; cross-video indexing remains an explicit R1 capability.

This extension is recorded in [accepted ADR 0004](decisions/0004-recoverable-worker-core.md)
and designed in [ADR 0021](decisions/0021-worker-and-batch-host.md). As of P11 PR 2 the
worker workspace (an explicit root with an immutable durability, admission and
retention policy), weighted cross-process admission, the strict Linux attestation and
contained request inputs exist; `job run` and `job batch` come with P11 PRs 3 and 4.
It is not yet a throughput guarantee.

## Public contracts

CLI commands expose two presentations of the same typed application result:

- concise human-readable output;
- an explicit JSON mode with a schema version.

JSON fields, error codes, exit codes, and evidence identifiers are public API. Changes require contract tests, documentation, and compatibility review.
The published [v1 CLI contract](contracts/cli-v1.md) and
[JSON schemas](../schemas/v1/README.md) define the v1 boundary. `setup check`,
foreground `ingest` (with optional supplied-transcript import), the P05 `session`
lifecycle, `transcript get`, `transcript retranscribe` and `bundle validate` are
operational; remaining commands fail with a typed not-implemented result until their
owning packets ship.

Transcript evidence (P07) follows the segment-first model of ADR 0016: a finite file
is one closed source segment, and each transcript revision and segment carries its
source and source-segment identity as well as normalized source time. The domain owns
the transcript values and the order, overlap and alignment rules; infrastructure owns
the bounded SubRip/WebVTT parsers, the FFprobe duration probe and the versioned
`transcript_record` storage format; the application derives identities and pages
revisions; `vsift-contract` publishes the segment as the first evidence record and
sequences a page as the `--events jsonl` evidence stream (one keyed evidence event
per segment, then the terminal event), so every host streams identically. The stored
`transcript_record` has its own published bundle schema, and `bundle validate`
decodes it strictly.

Local speech recognition (P07 increments 3a and 3b, ADR 0017) uses the same revision
type and is requested only by `transcript retranscribe`. A revision's provenance is
either an import (sidecar, format, offset) or one local ASR run (provider build and
model digests, decoding profile, chunk plan, threads, audio stream and every chunk's
outcome), and each segment names its own origin, so `TranscriptRevision::new` can
re-derive every segment's range. A revision spliced from the one it supersedes also
holds `inherited` provenance and carried segments (`carried_from`), each checked
against the provenance that produced it, and may hold no segment when the run heard
no speech. The domain `asr` module owns chunk planning, provider-output validation,
silence and the seam merge (whose guard restores dropped segments until no stretch of what the
chunks wrote longer than half a second is in no kept segment, and which reports the stretches
where rejected words may lie, as an upper bound, #359), and `TranscriptRevision::snap_to_segments` owns how a
bounded range widens to whole segments. The application's `transcribe_range` drives
the `SpeechAudioSource` and `SpeechRecognizer` ports, refuses unpinned models and
checks the recognizer's identity before and after a run; `build_asr_revision` splices
the result into the superseded revision; `preflight_local_asr` runs the
`LocalAsrVerifier` port once per identity. Infrastructure provides
`FfmpegMedia::speech_pcm`, the whisper.cpp CLI adapter (closed argument list,
supervised per-chunk runs, a bounded parser of its `-ojf` file), the
`FixtureAsrVerifier` and its fingerprint, `BoundSource`, the session work directory
and version 2 of the `transcript_record` format. The engine's `Engine::retranscribe`
composes them; imports still write version 1.

A provider call proves it reads the committed source bytes through a sealed
`SourceBinding`. A single-call operation passes the `SourceSnapshot`, which rehashes
the private copy before the call (ADR 0012). An operation that calls a provider many
times over one source, such as a retranscription's chunk decodes, binds it once as a
`BoundSource`: a full SHA-256 verification when it is opened, an on-disk identity
comparison before each call, and a second full verification in `release_verified`
before anything derived from it is committed (issue #148, ADR 0012 note of
2026-09-26).

## Error model

Expected outcomes are represented by exhaustive enums and typed `Result` values. Examples include missing dependencies, changed source media, expired sessions, invalid time ranges, and insufficient evidence.

Engine operations fail with a typed `EngineError` that keeps its cause;
`EngineError::failure_code` is the single mapping to public failure codes, which a host
applies only at its presentation boundary.

Unexpected failures are translated only at the outer CLI boundary. They must retain a causal chain for diagnostics without exposing sensitive data.

## Security boundaries

The primary trust boundaries are:

1. User-supplied paths and media.
2. External executable discovery and output.
3. Downloaded binaries and model files.
4. Generated transcripts, OCR, and model metadata.
5. Automatic cleanup of temporary evidence.

Each boundary requires validation, bounded resource use, typed failure, and tests before it is considered complete.
