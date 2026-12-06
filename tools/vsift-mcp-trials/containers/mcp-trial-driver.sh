#!/bin/bash
# In-container driver for the MCP agent trial's Codex runs (runbook:
# docs/agents/trials.md, "The MCP agent trial"). It mirrors the P14 driver
# (tools/vsift-agent-trials/containers/codex/trial-driver.sh), which stays
# as it is so the P14 Codex path is unchanged: one container per step, each
# value checked against a fixed pattern and handed on as a single argument.
# Nothing here builds a command from a string.
#
#   prepare  (harness image)  prepares the trial from the MCP scenario's base
#                             scenario with the published package, then
#                             configures it for the MCP trial;
#   run      (agent image)    Codex with only the VSift server, which it starts
#                             itself as `vsift mcp`;
#   grade    (harness image)  after the agent has exited: grade, record, export.
set -euo pipefail
umask 077

readonly SRC=/opt/vsift/src
readonly HARNESS=/opt/vsift-trials/bin/vsift-agent-trials
readonly MCP=/opt/vsift-trials/bin/vsift-mcp-trials
readonly CODEX=/opt/codex/bin/codex
readonly FFMPEG=/opt/ffmpeg/bin/ffmpeg
readonly FFPROBE=/opt/ffmpeg/bin/ffprobe
readonly TRIALS=/trials
readonly EXPORTS=/exports
readonly PUBLISHED_PROOF=/opt/vsift-published-proof.json
readonly AUTH_SOURCE=/run/codex-auth/auth.json
readonly CODEX_HOME_DIR=/run/codex-home
readonly P14_FREEZE=/run/freeze.json
readonly MCP_FREEZE=/run/mcp-freeze.json
readonly TRIAL_PATTERN='^[a-z0-9][a-z0-9-]{0,80}$'
readonly MODEL_PATTERN='^[A-Za-z0-9._-]{1,64}$'
readonly RECORD_PATTERN='^[0-9]{3}-(pilot|counted|reserve)-[a-z0-9-]{1,80}\.json$'

fail() {
  printf 'mcp-trial-driver: %s\n' "$1" >&2
  exit 2
}

usage() {
  cat <<'EOF'
mcp-trial-driver prepare --scenario <id> [--freeze] [--mcp-freeze]  (harness image)
    Prepares a trial under /trials from tools/vsift-mcp-trials/scenarios/<id>.json
    with the published package and the managed tools, configures it with
    <id>.mcp.json and prints "trial <directory>". --freeze checks the P14
    freeze mounted at /run/freeze.json; --mcp-freeze the MCP freeze mounted
    at /run/mcp-freeze.json.
mcp-trial-driver run --trial <directory> --model <model>             (agent image)
    Runs Codex once with only the VSift server. The sign-in is copied to a
    tmpfs CODEX_HOME for the run and deleted afterwards. Exits 75 when Codex
    stopped at its usage limit.
mcp-trial-driver grade --trial <directory> --record <name> [--counted] (harness image)
    Grades, writes the record to /exports/records/<name> and exports the
    harness folder (raw logs) to /exports/trials/.
EOF
}

require_match() {
  # $1 value, $2 pattern, $3 what
  [[ "$1" =~ $2 ]] || fail "invalid $3"
}

trial_directory() {
  require_match "$1" "$TRIAL_PATTERN" "trial directory"
  [ -f "$TRIALS/$1/harness/trial.json" ] || fail "no prepared trial at /trials/$1"
  printf '%s\n' "$TRIALS/$1"
}

auth_digest=""
setup_codex_home() {
  [ -f "$AUTH_SOURCE" ] || fail "the Codex sign-in file is not mounted"
  [ -d "$CODEX_HOME_DIR" ] || fail "$CODEX_HOME_DIR is not mounted (tmpfs)"
  find "$CODEX_HOME_DIR" -mindepth 1 -delete
  install -m 0600 "$AUTH_SOURCE" "$CODEX_HOME_DIR/auth.json"
  auth_digest=$(sha256sum "$CODEX_HOME_DIR/auth.json" | cut -d' ' -f1)
  trap cleanup_codex_home EXIT
}

cleanup_codex_home() {
  if [ -f "$CODEX_HOME_DIR/auth.json" ]; then
    local now
    now=$(sha256sum "$CODEX_HOME_DIR/auth.json" | cut -d' ' -f1)
    if [ "$now" != "$auth_digest" ]; then
      echo "note: Codex refreshed its sign-in during the run; the refreshed copy was discarded." >&2
    fi
  fi
  find "$CODEX_HOME_DIR" -mindepth 1 -delete 2>/dev/null || true
}

cmd_prepare() {
  local scenario="" freeze=0 mcp_freeze=0
  while [ $# -gt 0 ]; do
    case "$1" in
      --scenario) scenario=${2-}; shift 2 ;;
      --freeze) freeze=1; shift ;;
      --mcp-freeze) mcp_freeze=1; shift ;;
      *) fail "unknown argument" ;;
    esac
  done
  [ -e "$SRC" ] || fail "prepare needs the harness image"
  [ -f "$PUBLISHED_PROOF" ] || fail "prepare needs a published image"
  require_match "$scenario" '^M-[0-9]{2}-[a-z0-9-]{1,56}$' "scenario"
  local base="$SRC/tools/vsift-mcp-trials/scenarios/$scenario.json"
  local sidecar="$SRC/tools/vsift-mcp-trials/scenarios/$scenario.mcp.json"
  [ -f "$base" ] && [ -f "$sidecar" ] || fail "no such MCP scenario"
  local freeze_arguments=() mcp_freeze_arguments=()
  if [ "$freeze" = 1 ]; then
    [ -f "$P14_FREEZE" ] || fail "the P14 freeze is not mounted at $P14_FREEZE"
    freeze_arguments=(--freeze "$P14_FREEZE")
  fi
  if [ "$mcp_freeze" = 1 ]; then
    [ -f "$MCP_FREEZE" ] || fail "the MCP freeze is not mounted at $MCP_FREEZE"
    mcp_freeze_arguments=(--freeze "$MCP_FREEZE")
  fi
  local out
  out=$("$HARNESS" prepare --root "$TRIALS" \
    --scenario "$base" \
    --install-proof "$PUBLISHED_PROOF" --tools managed \
    --vsift-commit "$VSIFT_COMMIT" \
    --ffmpeg "$FFMPEG" --ffprobe "$FFPROBE" \
    --repository "$SRC" "${freeze_arguments[@]}")
  local trial=${out#prepared }
  [[ "$trial" == "$TRIALS"/* && -d "$trial" ]] || fail "prepare did not report a trial under $TRIALS"
  "$MCP" configure --trial "$trial" --repository "$SRC" --scenario "$sidecar" "${mcp_freeze_arguments[@]}"
  printf 'trial %s\n' "${trial#"$TRIALS"/}"
}

cmd_run() {
  local relative="" model=""
  while [ $# -gt 0 ]; do
    case "$1" in
      --trial) relative=${2-}; shift 2 ;;
      --model) model=${2-}; shift 2 ;;
      *) fail "unknown argument" ;;
    esac
  done
  [ ! -e "$SRC" ] || fail "run refuses the harness image: the agent must not see the repository"
  local trial
  trial=$(trial_directory "$relative")
  require_match "$model" "$MODEL_PATTERN" "model"
  setup_codex_home
  # The time and turn limits are the MCP scenario's own.
  "$MCP" run --trial "$trial" --client codex --executable "$CODEX" \
    --model "$model" --client-home "$CODEX_HOME_DIR"
}

cmd_grade() {
  local relative="" record="" counted=()
  while [ $# -gt 0 ]; do
    case "$1" in
      --trial) relative=${2-}; shift 2 ;;
      --record) record=${2-}; shift 2 ;;
      --counted) counted=(--counted); shift ;;
      *) fail "unknown argument" ;;
    esac
  done
  [ -e "$SRC" ] || fail "grade needs the harness image"
  local trial
  trial=$(trial_directory "$relative")
  require_match "$record" "$RECORD_PATTERN" "record name"
  "$MCP" grade --trial "$trial" "${counted[@]}"
  mkdir -p "$EXPORTS/records"
  "$MCP" record --trial "$trial" --output "$EXPORTS/records/$record" --client-home "$CODEX_HOME_DIR"
  local id
  id=$(basename "$trial")
  mkdir -p "$EXPORTS/trials/$id"
  cp -R "$trial/harness" "$EXPORTS/trials/$id/"
  echo "exported /exports/trials/$id/harness"
}

[ -n "${VSIFT_COMMIT:-}" ] || fail "VSIFT_COMMIT is not set in the image"
command=${1-help}
[ $# -gt 0 ] && shift
case "$command" in
  prepare) cmd_prepare "$@" ;;
  run) cmd_run "$@" ;;
  grade) cmd_grade "$@" ;;
  help|--help|-h) usage ;;
  *) usage; exit 2 ;;
esac
