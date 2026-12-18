# install.ps1 end to end, from a release on disk (Phase 17 W4, D-066): the release devid.exe as a
# release's asset with its checksums.txt, installed in a test home without setup. Run from Windows
# PowerShell 5.1 and from PowerShell 7, as people will. It checks:
#   - `irm ... | iex`: the script runs in this session, installs devid.exe, and leaves no variables;
#   - DEVID_VERSION picks a release by its tag;
#   - a wrong checksum stops it, with this session still running and the installed devid.exe untouched;
#   - an update while the installed devid.exe runs (a daemon): the running one moves aside;
#   - a URL that is neither https nor file is refused.
# `devid setup` itself is windows-setup's subject.
#
#   pwsh -File scripts/windows-install-e2e.ps1 target\release\devid.exe
param([Parameter(Mandatory = $true)][string]$Devid)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

function Step([string]$text) { Write-Host "== $text ($($PSVersionTable.PSEdition) $($PSVersionTable.PSVersion))" }
function Fail([string]$text) { throw "FAIL: $text" }

$Devid = (Resolve-Path $Devid).Path
$installer = Get-Content -Raw (Join-Path $PSScriptRoot '..\install.ps1')
$work = Join-Path ([IO.Path]::GetTempPath()) "devid-install-e2e-$PID"
$releases = Join-Path $work 'releases'
$env:DEVID_HOME = Join-Path $work 'home'
$env:DEVID_RELEASE_BASE = ([Uri]$releases).AbsoluteUri
$env:DEVID_NO_SETUP = '1'
Remove-Item Env:DEVID_VERSION -ErrorAction SilentlyContinue
$installed = Join-Path $env:DEVID_HOME 'bin\devid.exe'
$want = (& $Devid --version) -join ' '

# A release as release.yml publishes it: the asset and sha256sum's checksums.txt.
function Release([string]$tag, [string]$hash = $null) {
    $dir = Join-Path $releases $tag
    New-Item -ItemType Directory -Force $dir | Out-Null
    Copy-Item $Devid (Join-Path $dir 'devid-windows-x86_64.exe')
    if (-not $hash) { $hash = (Get-FileHash $Devid -Algorithm SHA256).Hash.ToLower() }
    Set-Content (Join-Path $dir 'checksums.txt') "0000  install.sh`n$hash  devid-windows-x86_64.exe" -NoNewline
}

# Windows PowerShell 5.1 turns a native command's redirected stderr into an error, which 'Stop'
# throws: a daemon that has no socket yet would end the script instead of being waited for.
function Answers {
    $ErrorActionPreference = 'Continue'
    & $installed status *> $null
    $LASTEXITCODE -eq 0
}

$daemon = $null
try {
    Release 'devid-latest'
    Release 'devid-v9.9.9'
    Release 'devid-v6.6.6' ('0' * 64)

    Step 'irm | iex'
    Invoke-Expression $installer
    if (-not (Test-Path $installed)) { Fail "no $installed" }
    if (((& $installed --version) -join ' ') -ne $want) { Fail "$installed is not the release's devid.exe" }
    foreach ($name in 'repo', 'base', 'asset', 'tag', 'bin', 'target') {
        # This script defines none of them, so any one would be the installer's.
        if (Get-Variable -Name $name -ErrorAction SilentlyContinue) { Fail "the installer left `$$name in the session" }
    }
    Write-Host 'ok: installed from devid-latest'

    Step 'a release by its version'
    $env:DEVID_VERSION = 'v9.9.9'
    $out = & ([scriptblock]::Create($installer)) 6>&1 | Out-String
    if ($out -notmatch 'devid-v9\.9\.9') { Fail "DEVID_VERSION=v9.9.9 did not fetch devid-v9.9.9: $out" }
    Write-Host 'ok: devid-v9.9.9'

    Step 'a wrong checksum'
    $before = (Get-FileHash $installed).Hash
    $env:DEVID_VERSION = '6.6.6'
    $refused = $null
    try { Invoke-Expression $installer } catch { $refused = "$_" }
    if ($refused -notmatch 'checksum mismatch') { Fail "a wrong checksum was not refused: $refused" }
    if ((Get-FileHash $installed).Hash -ne $before) { Fail 'a refused download replaced devid.exe' }
    Write-Host "ok: refused ($refused), and this session goes on"
    Remove-Item Env:DEVID_VERSION

    Step 'an update while devid.exe runs'
    Set-Content (Join-Path $env:DEVID_HOME 'config.toml') "http_port = 28088`nhttps_port = 28443`ndns_port = 28535`nupdate_check_minutes = 0`n"
    $daemon = Start-Process -FilePath $installed -ArgumentList 'daemon', 'run' -PassThru -NoNewWindow `
        -RedirectStandardOutput (Join-Path $work 'daemon.out') -RedirectStandardError (Join-Path $work 'daemon.err')
    $deadline = (Get-Date).AddSeconds(30)
    while (-not (Answers)) {
        if ((Get-Date) -gt $deadline) { Fail 'the daemon did not start' }
        Start-Sleep -Milliseconds 200
    }
    Invoke-Expression $installer
    if (-not (Test-Path "$installed.old")) { Fail 'the running devid.exe was not moved aside' }
    if (((& $installed --version) -join ' ') -ne $want) { Fail 'the new devid.exe does not run' }
    if (-not (Answers)) { Fail 'the daemon stopped answering during the update' }
    & $installed daemon stop | Write-Host
    if (-not $daemon.WaitForExit(30000)) { Fail 'the daemon did not exit' }
    Write-Host 'ok: the running devid.exe moved aside to devid.exe.old'

    Step 'only https'
    $env:DEVID_RELEASE_BASE = 'http://127.0.0.1:9/releases/download'
    $refused = $null
    try { Invoke-Expression $installer } catch { $refused = "$_" }
    if ($refused -notmatch 'only https') { Fail "an http URL was not refused: $refused" }
    Write-Host 'ok: http refused'

    Write-Host 'windows-install-e2e: all checks passed'
} catch {
    Write-Host $_
    foreach ($log in (Join-Path $work 'daemon.out'), (Join-Path $work 'daemon.err')) {
        if (Test-Path $log) { Write-Host "--- $log"; Get-Content $log -Tail 40 | Write-Host }
    }
    exit 1
} finally {
    if ($daemon -and -not $daemon.HasExited) { $daemon.Kill() }
    Remove-Item $work -Recurse -Force -ErrorAction SilentlyContinue
}
