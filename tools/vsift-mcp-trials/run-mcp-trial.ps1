<#
.SYNOPSIS
    Runs the MCP agent trial (ADR 0039 section 16) for one client: pilot,
    counted or reserve runs of the MCP scenario, each prepared, run, graded
    and recorded, then the summary.

.DESCRIPTION
    THIS SCRIPT SPENDS MONEY: the capped API keys the maintainer funded (the
    default, -Credential ApiKey) or a client's own allowance (-Credential
    SignIn). It is never run by a test or by CI, and no run starts before the
    maintainer's go for the trial (docs/agents/trials.md, "The MCP agent
    trial"). -DryRun calls no client, no npm and no docker.

    The credentials are handled exactly as run-campaign.ps1 handles them:
    Claude Code's key comes from the user environment variable
    VSIFT_TRIALS_ANTHROPIC_API_KEY and reaches the client by name only, as
    ANTHROPIC_API_KEY, from a client home that holds no sign-in; Codex reads
    its key from its trial home's auth.json, which must be an API-key login.
    No key value is ever printed, logged or written.

    What it does, in order:
      1. reads the campaign configuration (the same file run-campaign.ps1
         reads: tools/vsift-agent-trials/campaigns/campaign.example.json is the
         template) and refuses a checkout with changes outside the records
         folder: the records name a committed state;
      2. builds both harnesses (cargo build --release), or for Codex the two
         MCP images (the Dockerfile's agent-published-mcp and
         harness-published-mcp targets), and checks the pinned client version;
      3. Claude Code: installs the exact published version with
         `vsift-agent-trials install` (or verifies the install that exists);
         Codex: the images install it from the registry at build time;
      4. writes the MCP freeze into the records folder on the first run (at
         the commit under test) and has every later `configure` check it; the
         P14 freeze given by -P14Freeze is checked by `prepare`;
      5. for each run: `vsift-agent-trials prepare` from the MCP scenario's
         base scenario (registered tools for Claude Code, the managed tools a
         user installs for Codex), `vsift-mcp-trials configure`, `run`,
         `grade` and `record`, then the summary (summary.json, SUMMARY.md);
      6. stops at a usage limit or a spending limit (exit 5): nothing of that
         run is recorded, and the same command runs it again later.

    The run counts follow the planner's ruling of 2026-12-06, per client:
    one pilot (never counted), five counted runs and up to two reserve runs.
    A reserve run is allowed only once five counted runs exist and fewer than
    five of them are valid: it replaces an invalid run (a harness failure,
    a usage limit the harness caught, a leak). The script refuses more.

    -UnpublishedBuild (Claude Code, -Kind Pilot only; the planner's ruling for
    0.4.1) pilots a build from this checkout's commit instead of a published
    candidate, so a failure shows before there is a candidate. The script
    builds vsift at HEAD (release, with VSIFT_SOURCE_COMMIT set, so its
    version line names the commit), checks that line, and prepares the
    trial with that executable instead of an install proof. The records go
    to mcp-<version>-unpublished-<commit12> by default, whose freeze names
    the commit. Every record of such a run says "unpublished build, not
    countable", and the harness refuses to grade it as counted. Nothing is
    installed from a registry.

    To pause: create the stop file (default <root>\STOP-MCP-TRIAL). The
    script finishes the run it is in and stops.

    Every command is started with an explicit executable and an argument
    array. No value read from a file, a scenario or a client's output is ever
    placed in a command string.

.EXAMPLE
    .\run-mcp-trial.ps1 -Client claude -Version 0.4.0-rc.1 -Config C:\vsift-trials\campaign.json -Model claude-sonnet-5-5 -Kind Pilot -DryRun
    .\run-mcp-trial.ps1 -Client claude -Version 0.4.0-rc.1 -Config C:\vsift-trials\campaign.json -Model claude-sonnet-5-5 -Kind Counted -Runs 5
    .\run-mcp-trial.ps1 -Client codex -Version 0.4.0-rc.1 -Config C:\vsift-trials\campaign.json -SummaryOnly
    .\run-mcp-trial.ps1 -Client claude -Version 0.4.1 -Config C:\vsift-trials\campaign.json -Model claude-opus-5-5 -Kind Pilot -UnpublishedBuild
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('claude', 'codex')]
    [string] $Client,

    [Parameter(Mandatory = $true)]
    [ValidatePattern('^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?$')]
    [string] $Version,

    [Parameter(Mandatory = $true)]
    [string] $Config,

    # The model; batch 2 pins the ones for a candidate.
    [ValidatePattern('^[A-Za-z0-9._-]{1,64}$')]
    [string] $Model,

    [ValidateSet('Pilot', 'Counted', 'Reserve')]
    [string] $Kind,

    # How many runs of -Kind to make now.
    [ValidateRange(1, 5)]
    [int] $Runs = 1,

    [ValidatePattern('^M-[0-9]{2}-[a-z0-9-]{1,56}$')]
    [string] $Scenario = 'M-01-f05-long-bug-report',

    # Where the MCP freeze, the records and the summary go (default:
    # docs/planning/p14-agent-trials/mcp-<version> in this checkout).
    [string] $RecordsDirectory,

    # The P14 freeze `prepare` checks (default: batch 2's, the candidate's).
    [string] $P14Freeze,

    [string] $StopFile,

    [ValidateSet('ApiKey', 'SignIn')]
    [string] $Credential = 'ApiKey',

    [switch] $NoBuild,

    # Pilot a build from this checkout's commit, not a published candidate
    # (Claude Code, -Kind Pilot only). Never counted.
    [switch] $UnpublishedBuild,

    # Regenerate the summary from the records folder, call nothing, and stop.
    [switch] $SummaryOnly,

    # Check everything and print what would run; call no client, npm or docker.
    [switch] $DryRun
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandArgumentPassing = 'Standard'

$here = $PSScriptRoot
$repository = (Resolve-Path (Join-Path $here '..\..')).Path
$configuration = Get-Content -LiteralPath $Config -Raw | ConvertFrom-Json
$trialsOutput = 'docs/planning/p14-agent-trials'
if ($UnpublishedBuild) {
    if ($Client -ne 'claude' -or (-not $SummaryOnly -and $Kind -ne 'Pilot')) {
        throw '-UnpublishedBuild is for one Claude Code pilot (-Client claude -Kind Pilot): a run on an unpublished build is never counted'
    }
    $unpublishedCommit = (& git -C $repository rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $unpublishedCommit -notmatch '^[0-9a-f]{40}$') { throw 'git rev-parse HEAD failed' }
    if (-not $RecordsDirectory) {
        $RecordsDirectory = Join-Path $repository "$trialsOutput\mcp-$Version-unpublished-$($unpublishedCommit.Substring(0, 12))"
    }
}
if (-not $RecordsDirectory) { $RecordsDirectory = Join-Path $repository "$trialsOutput\mcp-$Version" }
if (-not $P14Freeze) { $P14Freeze = Join-Path $repository "$trialsOutput\batch-2\freeze.json" }
$root = Join-Path $configuration.root 'mcp'
if (-not $StopFile) { $StopFile = Join-Path $configuration.root 'STOP-MCP-TRIAL' }
$records = Join-Path $RecordsDirectory 'records'
$mcpFreeze = Join-Path $RecordsDirectory 'freeze.json'
$baseScenario = Join-Path $here "scenarios\$Scenario.json"
$sidecar = Join-Path $here "scenarios\$Scenario.mcp.json"
$harnessExe = Join-Path $repository 'target\release\vsift-agent-trials.exe'
$mcpExe = Join-Path $repository 'target\release\vsift-mcp-trials.exe'
$builtVsift = Join-Path $repository 'target\release\vsift.exe'
$claudeKeyVariable = 'VSIFT_TRIALS_ANTHROPIC_API_KEY'
$usageLimitExit = 75
$spendLimitExit = 5
$trialVolume = 'vsift-mcp-trials'
# The planner's ruling of 2026-12-06, per client.
$allowed = @{ Pilot = 1; Counted = 5; Reserve = 2 }

function Write-Step([string] $Text) { Write-Host ("[{0:HH:mm:ss}] {1}" -f (Get-Date), $Text) }

function Get-Field([object] $Object, [string] $Name) {
    if ($null -eq $Object) { return $null }
    $property = $Object.PSObject.Properties[$Name]
    if ($property) { return $property.Value }
    return $null
}

function Invoke-Tool([string] $Executable, [string[]] $Arguments) {
    $output = & $Executable @Arguments
    return [pscustomobject]@{ Code = $LASTEXITCODE; Output = @($output) }
}

function Get-HeadCommit {
    $sha = (& git -C $repository rev-parse HEAD).Trim()
    if ($LASTEXITCODE -ne 0 -or $sha -notmatch '^[0-9a-f]{40}$') { throw 'git rev-parse HEAD failed' }
    return $sha
}

function Get-UserVariable([string] $Name) {
    $value = [Environment]::GetEnvironmentVariable($Name, 'Process')
    if ([string]::IsNullOrEmpty($value) -and $IsWindows) {
        $value = [Environment]::GetEnvironmentVariable($Name, 'User')
    }
    return $value
}

function Assert-NeutralPath([string] $Path, [string] $What) {
    $user = [Environment]::UserName
    if ($Path -like "*$user*" -or $Path -like "$env:USERPROFILE*" -or $Path -like "$env:TEMP*") {
        throw "$What must be a neutral path outside the user profile and the temporary folder, without the user name"
    }
}

function Test-PathUnder([string] $Path, [string] $Parent) {
    $prefix = $Parent.TrimEnd('\', '/') + [IO.Path]::DirectorySeparatorChar
    return $Path.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)
}

# The records already written for this client, by kind.
function Get-RecordCounts {
    $counts = @{ Pilot = 0; Counted = 0; Reserve = 0; CountedValid = 0 }
    if (-not (Test-Path -LiteralPath $records)) { return $counts }
    foreach ($file in Get-ChildItem -LiteralPath $records -Filter "*-$Client.json") {
        if ($file.Name -notmatch '^[0-9]{3}-(pilot|counted|reserve)-') { continue }
        $recordKind = (Get-Culture).TextInfo.ToTitleCase($Matches[1])
        $counts[$recordKind]++
        if ($recordKind -ne 'Pilot' -and (Get-Content -LiteralPath $file.FullName -Raw | ConvertFrom-Json).valid) {
            $counts.CountedValid++
        }
    }
    return $counts
}

# The next record's file name: a three-digit sequence over all clients keeps
# the records in run order, which the summary relies on.
function Get-RecordName([string] $TrialId) {
    $next = 1
    if (Test-Path -LiteralPath $records) {
        $next += @(Get-ChildItem -LiteralPath $records -Filter '*.json' | Where-Object { $_.Name -match '^[0-9]{3}-' }).Count
    }
    return ('{0:D3}-{1}-{2}-{3}.json' -f $next, $Kind.ToLowerInvariant(), $TrialId, $Client)
}

# --- the checks that cost nothing --------------------------------------------
Assert-NeutralPath $configuration.root 'The trial root'
foreach ($file in @($baseScenario, $sidecar, $P14Freeze)) {
    if (-not (Test-Path -LiteralPath $file -PathType Leaf)) { throw "Missing $file" }
}
if (-not $SummaryOnly) {
    if (-not $Model -or -not $Kind) { throw 'A run needs -Model and -Kind (or use -SummaryOnly)' }
    $outputFull = [IO.Path]::GetFullPath((Join-Path $repository $trialsOutput))
    $recordsFull = [IO.Path]::GetFullPath($RecordsDirectory)
    if ((Test-PathUnder $recordsFull $repository) -and -not (Test-PathUnder $recordsFull $outputFull)) {
        throw "-RecordsDirectory is inside the checkout but not under $trialsOutput"
    }
    $changes = @(& git -C $repository status --porcelain -- . ":(exclude)$trialsOutput")
    if ($LASTEXITCODE -ne 0) { throw 'git status failed: the checkout cannot be shown to be clean' }
    if ($changes.Count -gt 0) {
        throw ("The checkout has uncommitted changes outside ${trialsOutput}: the records name a committed state." + [Environment]::NewLine + (($changes | Select-Object -First 10) -join [Environment]::NewLine))
    }
    $counts = Get-RecordCounts
    if ($counts[$Kind] + $Runs -gt $allowed[$Kind]) {
        throw "$Client has $($counts[$Kind]) $Kind run(s) recorded; the ruling allows $($allowed[$Kind])"
    }
    if ($Kind -eq 'Reserve' -and ($counts.Counted -lt 5 -or $counts.CountedValid -ge 5)) {
        throw 'A reserve run replaces an invalid counted run: it needs five counted runs with fewer than five valid'
    }
}

function Write-Summary {
    if (-not (Test-Path -LiteralPath $records)) { Write-Step 'No records yet'; return }
    $summarized = Invoke-Tool $mcpExe @('summarize', '--records', $records, '--output', $RecordsDirectory)
    if ($summarized.Code -ne 0) { throw "summarize failed: $($summarized.Output)" }
    Write-Step "Summary: $($summarized.Output -join ' ')"
}

# --- the harness -------------------------------------------------------------
if (-not $NoBuild) {
    Write-Step 'Building the harnesses'
    & cargo build --release --locked -p vsift-agent-trials -p vsift-mcp-trials --manifest-path (Join-Path $repository 'Cargo.toml')
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    if ($UnpublishedBuild) {
        Write-Step "Building vsift at $($unpublishedCommit.Substring(0, 12)) (unpublished build, not countable)"
        $env:VSIFT_SOURCE_COMMIT = $unpublishedCommit
        try {
            & cargo build --release --locked -p vsift-cli --manifest-path (Join-Path $repository 'Cargo.toml')
            if ($LASTEXITCODE -ne 0) { throw 'cargo build of vsift failed' }
        }
        finally { Remove-Item Env:VSIFT_SOURCE_COMMIT -ErrorAction SilentlyContinue }
    }
}
if ($SummaryOnly) { Write-Summary; exit 0 }

$commit = Get-HeadCommit
if ($DryRun) {
    Write-Step "Dry run at $($commit.Substring(0, 12)): $Runs $Kind run(s) of $Scenario with $Client and $Model, records in $records"
    if ($UnpublishedBuild) { Write-Step "vsift: the build at $($unpublishedCommit.Substring(0, 12)) (unpublished build, not countable), records in $RecordsDirectory" }
    Write-Step "Recorded so far for ${Client}: $((Get-RecordCounts | ConvertTo-Json -Compress))"
    Write-Step 'No client, npm or docker was called.'
    exit 0
}

# --- the credential ----------------------------------------------------------
$claudeKey = $null
if ($Credential -eq 'SignIn') {
    Write-Step 'Credential: the client home''s own sign-in (-Credential SignIn)'
}
elseif ($Client -eq 'claude') {
    $claudeKey = Get-UserVariable $claudeKeyVariable
    if ([string]::IsNullOrEmpty($claudeKey)) { throw "No Claude API key: set the user environment variable $claudeKeyVariable, or run with -Credential SignIn" }
    if (Test-Path -LiteralPath (Join-Path $configuration.clientHome '.credentials.json')) {
        throw "The Claude Code trial home $($configuration.clientHome) holds a sign-in: a run on the API key must not be able to fall back to it"
    }
    Write-Step "Credential: the API key in $claudeKeyVariable (present; never shown), a client home without a sign-in"
}
else {
    $codexAuth = Join-Path $configuration.codexClientHome 'auth.json'
    if (-not (Test-Path -LiteralPath $codexAuth -PathType Leaf)) { throw "No Codex API-key login at $codexAuth" }
    $login = Get-Content -LiteralPath $codexAuth -Raw | ConvertFrom-Json
    if ($null -ne (Get-Field $login 'tokens') -or [string]::IsNullOrEmpty((Get-Field $login 'OPENAI_API_KEY'))) {
        throw "The Codex trial home $($configuration.codexClientHome) is not an API-key login only"
    }
    Write-Step 'Credential: the API-key login in the Codex trial home (present; never shown)'
}

# --- the MCP freeze ----------------------------------------------------------
New-Item -ItemType Directory -Force -Path $records | Out-Null
if (-not (Test-Path -LiteralPath $mcpFreeze)) {
    $written = Invoke-Tool $mcpExe @('freeze', 'write', '--repository', $repository, '--commit', $commit, '--output', $mcpFreeze)
    if ($written.Code -ne 0) { throw "freeze write failed: $($written.Output)" }
    Write-Step "Froze the MCP trial at $($commit.Substring(0, 12)): $($written.Output[0])"
}
$held = Invoke-Tool $mcpExe @('freeze', 'check', '--repository', $repository, '--freeze', $mcpFreeze)
if ($held.Code -ne 0) { throw "The MCP freeze no longer holds: $($held.Output) A changed trial needs a new records folder and a new pilot." }

# --- Claude Code -------------------------------------------------------------
function Test-ClaudeKeyRun([string] $TrialDirectory) {
    $runFile = Join-Path $TrialDirectory 'harness\phase-1\run.json'
    if (-not (Test-Path -LiteralPath $runFile)) { return 'ok' }
    $runRecord = Get-Content -LiteralPath $runFile -Raw | ConvertFrom-Json
    $stdoutLog = Get-Field $runRecord 'stdout'
    $logs = @($stdoutLog, (Get-Field $runRecord 'stderr')) | Where-Object { $_ -and (Test-Path -LiteralPath $_) }
    if (Get-Field (Get-Field $runRecord 'sign_in_leak_check') 'found') {
        foreach ($log in $logs) {
            if ([IO.File]::ReadAllText($log).Contains($claudeKey)) { return 'leaked' }
        }
    }
    if ($stdoutLog -and (Test-Path -LiteralPath $stdoutLog)) {
        foreach ($line in [IO.File]::ReadLines($stdoutLog)) {
            if (-not $line.StartsWith('{')) { continue }
            $entry = $null
            try { $entry = $line | ConvertFrom-Json } catch { continue }
            if ((Get-Field $entry 'type') -eq 'system' -and (Get-Field $entry 'subtype') -eq 'init') {
                if ((Get-Field $entry 'apiKeySource') -ne 'ANTHROPIC_API_KEY') { return 'not-on-key' }
                break
            }
        }
    }
    if ((Get-Field (Get-Field $runRecord 'usage_limit') 'matched') -eq 'limit') { return 'spend-limit' }
    return 'ok'
}

function Initialize-Claude {
    $versionLine = (& $configuration.claudeExecutable --version) -join ' '
    if ($versionLine -notlike "*$($configuration.claudeVersion)*") {
        throw "Claude Code is '$versionLine', the trial pins $($configuration.claudeVersion)"
    }
    Write-Step "Claude Code: $versionLine"
    if ($UnpublishedBuild) {
        if (-not (Test-Path -LiteralPath $builtVsift -PathType Leaf)) { throw "No vsift build at $builtVsift (run without -NoBuild)" }
        $builtLine = (& $builtVsift --version) -join ' '
        if ($LASTEXITCODE -ne 0 -or $builtLine -notlike "*($($unpublishedCommit.Substring(0, 12)))*") {
            throw "The vsift build reports '$builtLine', not the commit $($unpublishedCommit.Substring(0, 12)): build it again at HEAD"
        }
        Write-Step "vsift: $builtLine (unpublished build, not countable)"
    }
    $env:CLAUDE_CODE_GIT_BASH_PATH = $configuration.gitBashPath
    $script:passEnvironment = @('--pass-env', 'CLAUDE_CODE_GIT_BASH_PATH')
    if ($Credential -eq 'ApiKey') {
        $env:ANTHROPIC_API_KEY = $claudeKey
        $env:CLAUDE_CODE_SUBPROCESS_ENV_SCRUB = '1'
        $script:passEnvironment += @('--pass-env', 'ANTHROPIC_API_KEY', '--pass-env', 'CLAUDE_CODE_SUBPROCESS_ENV_SCRUB')
    }
    if ($UnpublishedBuild) { return }
    $script:proof = Join-Path $configuration.root ".installs\$Version.proof.json"
    if (-not (Test-Path -LiteralPath $script:proof)) {
        Write-Step "Installing vsift-cli@$Version from the registry into a fresh prefix"
        $installed = Invoke-Tool $harnessExe @(
            'install', '--version', $Version,
            '--prefix', (Join-Path $configuration.root ".installs\$Version"),
            '--node', $configuration.node, '--npm-cli', $configuration.npmCli,
            '--proof', $script:proof)
        if ($installed.Code -ne 0) { throw "install failed: $($installed.Output)" }
    }
    $verified = Invoke-Tool $harnessExe @('verify-install', '--proof', $script:proof)
    if ($verified.Code -ne 0) { throw "verify-install failed: $($verified.Output)" }
    Write-Step $verified.Output[0]
}

function Invoke-ClaudeRun {
    $source = if ($UnpublishedBuild) { @('--vsift', $builtVsift) } else { @('--install-proof', $script:proof) }
    $prepared = Invoke-Tool $harnessExe (@(
        'prepare', '--root', $root, '--scenario', $baseScenario) + $source + @(
        '--tools', 'registered', '--freeze', $P14Freeze,
        '--vsift-commit', $commit,
        '--ffmpeg', $configuration.ffmpeg, '--ffprobe', $configuration.ffprobe,
        '--whisper', $configuration.whisper, '--model', $configuration.model,
        '--repository', $repository))
    if ($prepared.Code -ne 0) { throw "prepare failed: $($prepared.Output)" }
    $trialDirectory = ($prepared.Output[0] -replace '^prepared ', '').Trim()
    $trialId = Split-Path $trialDirectory -Leaf
    $configured = Invoke-Tool $mcpExe @('configure', '--trial', $trialDirectory, '--repository', $repository, '--scenario', $sidecar, '--freeze', $mcpFreeze)
    if ($configured.Code -ne 0) { throw "configure failed: $($configured.Output)" }
    Write-Step "$trialId $($configured.Output[0])"
    $ran = Invoke-Tool $mcpExe (@(
        'run', '--trial', $trialDirectory, '--client', 'claude',
        '--executable', $configuration.claudeExecutable, '--model', $Model,
        '--client-home', $configuration.clientHome,
        '--path-dir', $configuration.gitBashUsr) + $script:passEnvironment)
    if ($Credential -eq 'ApiKey') {
        $keyCheck = Test-ClaudeKeyRun $trialDirectory
        if ($keyCheck -eq 'leaked') {
            Remove-Item -LiteralPath $trialDirectory -Recurse -Force
            throw "The API key appeared in the client's output. The trial ($trialId) was deleted and nothing of it was recorded. Revoke the key at the provider now."
        }
        if ($keyCheck -eq 'not-on-key') { throw "Run $trialId did not run on the API key: nothing is recorded. Check that the client home holds no sign-in." }
        if ($ran.Code -eq $usageLimitExit -and $keyCheck -eq 'spend-limit') {
            Write-Step "Run $trialId stopped at the key's spending limit or credit: nothing is recorded; top the key up and run the same command again."
            exit $spendLimitExit
        }
    }
    if ($ran.Code -eq $usageLimitExit) {
        Write-Step "Run $trialId stopped at the client's usage limit ($($ran.Output -join ' ')): nothing is recorded; run the same command again after it lifts."
        exit $spendLimitExit
    }
    if ($ran.Code -ne 0) { throw "run failed: $($ran.Output)" }
    $gradeArguments = @('grade', '--trial', $trialDirectory)
    if ($Kind -ne 'Pilot') { $gradeArguments += '--counted' }
    $graded = Invoke-Tool $mcpExe $gradeArguments
    if ($graded.Code -ne 0) { throw "grade failed: $($graded.Output)" }
    $record = Join-Path $records (Get-RecordName $trialId)
    $written = Invoke-Tool $mcpExe @('record', '--trial', $trialDirectory, '--output', $record, '--client-home', $configuration.clientHome)
    if ($written.Code -ne 0) { throw "record failed: $($written.Output)" }
    Write-Step "$trialId $($graded.Output -join ' ')"
}

# --- Codex, in the Linux container -------------------------------------------
# The container options mirror codex-trial.ps1's: unprivileged, no
# capabilities, a read-only root and the committed seccomp profile that lets
# Codex's bubblewrap create its user namespace.
$codexContainers = Join-Path $repository 'tools\vsift-agent-trials\containers\codex'
$tag = "$($commit.Substring(0, 12))-$Version"
$agentImage = "vsift-mcp-trials-agent:$tag"
$harnessImage = "vsift-mcp-trials-harness:$tag"
$exports = Join-Path $configuration.codexExports 'mcp'
$common = @(
    'run', '--rm', '--init',
    '--hostname', 'vsift-trials',
    '--user', '10001:10001',
    '--cap-drop', 'ALL',
    '--security-opt', 'no-new-privileges',
    '--security-opt', "seccomp=$(Join-Path $codexContainers 'seccomp-userns.json')",
    '--read-only',
    '--tmpfs', '/tmp:rw,nosuid,nodev,size=2g,mode=1777',
    '--pids-limit', '1024',
    '--memory', '8g'
)

function Invoke-Docker([string[]] $Arguments) {
    $output = & docker @Arguments
    return [pscustomobject]@{ Code = $LASTEXITCODE; Output = @($output) }
}

function Get-TrialMount([string] $Relative) {
    return @('--mount', "type=volume,source=$trialVolume,target=/trials/$Relative,volume-subpath=$Relative")
}

function Initialize-Codex {
    Assert-NeutralPath $exports 'The exports folder'
    New-Item -ItemType Directory -Force -Path $exports | Out-Null
    foreach ($target in @(@('agent-published-mcp', $agentImage), @('harness-published-mcp', $harnessImage))) {
        & docker image inspect $target[1] *> $null
        if ($LASTEXITCODE -eq 0) { continue }
        Write-Step "Building $($target[1]) (it installs vsift-cli@$Version from the registry)"
        $built = Invoke-Docker @(
            'build', '--file', (Join-Path $codexContainers 'Dockerfile'),
            '--build-arg', "VSIFT_COMMIT=$commit",
            '--build-arg', "VSIFT_PUBLISHED_VERSION=$Version",
            '--target', $target[0], '--tag', $target[1], $repository)
        if ($built.Code -ne 0) { throw "docker build of $($target[0]) failed" }
    }
    $seen = (& docker run --rm --entrypoint /opt/codex/bin/codex $agentImage --version) -join ' '
    if ($seen -notlike "*$($configuration.codexVersion)*") { throw "The Codex image reports '$seen', the trial pins $($configuration.codexVersion)" }
    Write-Step "Codex images $tag; $seen"
}

function Invoke-CodexRun {
    $prepare = $common + @(
        '--mount', "type=volume,source=$trialVolume,target=/trials",
        '--mount', "type=bind,source=$P14Freeze,target=/run/freeze.json,readonly",
        '--mount', "type=bind,source=$mcpFreeze,target=/run/mcp-freeze.json,readonly",
        $harnessImage, 'prepare', '--scenario', $Scenario, '--freeze', '--mcp-freeze')
    $prepared = Invoke-Docker $prepare
    if ($prepared.Code -ne 0) { throw "prepare failed: $($prepared.Output)" }
    $line = @($prepared.Output | Where-Object { $_ -match '^trial (run-[0-9a-f]{8})$' })
    if ($line.Count -ne 1) { throw 'prepare did not report one trial' }
    $trialId = $line[0].Substring(6)
    $auth = Join-Path $configuration.codexClientHome 'auth.json'
    $run = $common + @(
        '--tmpfs', '/run/codex-home:rw,nosuid,nodev,size=64m,mode=0700,uid=10001,gid=10001',
        '--mount', "type=bind,source=$auth,target=/run/codex-auth/auth.json,readonly"
    ) + (Get-TrialMount $trialId) + @($agentImage, 'run', '--trial', $trialId, '--model', $Model)
    $ran = Invoke-Docker $run
    if ($ran.Code -eq $usageLimitExit) {
        Write-Step "Run $trialId stopped at a usage or spending limit: nothing is recorded; run the same command again once it lifts."
        exit $spendLimitExit
    }
    if ($ran.Code -ne 0) { throw "run failed (docker exited with $($ran.Code))" }
    $recordName = Get-RecordName $trialId
    $grade = $common + @('--mount', "type=bind,source=$exports,target=/exports") +
        (Get-TrialMount $trialId) + @($harnessImage, 'grade', '--trial', $trialId, '--record', $recordName)
    if ($Kind -ne 'Pilot') { $grade += '--counted' }
    $graded = Invoke-Docker $grade
    if ($graded.Code -ne 0) { throw "grade failed: $($graded.Output)" }
    Copy-Item -LiteralPath (Join-Path $exports "records\$recordName") -Destination (Join-Path $records $recordName)
    Write-Step "$trialId $($graded.Output -join ' ')"
}

# --- the runs ----------------------------------------------------------------
if ($Client -eq 'claude') { Initialize-Claude } else { Initialize-Codex }
for ($index = 1; $index -le $Runs; $index++) {
    if (Test-Path -LiteralPath $StopFile) {
        Write-Step "The stop file exists ($StopFile): stopping before run $index of $Runs."
        break
    }
    Write-Step "$Kind run $index of $Runs ($Client, $Model)"
    if ($Client -eq 'claude') { Invoke-ClaudeRun } else { Invoke-CodexRun }
    Write-Summary
}
