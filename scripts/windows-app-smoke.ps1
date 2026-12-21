# Phase 17 W5 (D-066): the release desktop app starts on Windows, keeps one copy, and opens no
# console window. Usage: scripts/windows-app-smoke.ps1 <devid-gui.exe>
# Runs against a test home with no daemon: the app's icon then shows Devid as stopped.
param([Parameter(Mandatory)][string]$App)
$ErrorActionPreference = 'Stop'
$App = (Resolve-Path $App).Path
$env:DEVID_HOME = Join-Path $env:RUNNER_TEMP "devid-app-smoke"
New-Item -ItemType Directory -Force $env:DEVID_HOME | Out-Null

# A windowed program (subsystem 2), not a console one (3): no console window opens with it.
$bytes = [IO.File]::ReadAllBytes($App)
$pe = [BitConverter]::ToInt32($bytes, 0x3C)
$subsystem = [BitConverter]::ToUInt16($bytes, $pe + 24 + 68)
if ($subsystem -ne 2) { throw "devid-gui.exe has subsystem $subsystem, not 2 (Windows GUI)" }
"ok  a windowed program ({0:N0} bytes)" -f $bytes.Length

# No Visual C++ runtime to install first (crt-static, .cargo/config.toml), and whether it needs
# WebView2's loader DLL beside it.
foreach ($dll in 'VCRUNTIME140.dll', 'MSVCP140.dll') {
  if (Select-String -Path $App -Pattern $dll -SimpleMatch -List) { throw "devid-gui.exe imports $dll" }
}
if (Select-String -Path $App -Pattern 'WebView2Loader.dll' -SimpleMatch -List) {
  "note  devid-gui.exe names WebView2Loader.dll: the release must ship it beside the app"
} else {
  "ok  no WebView2Loader.dll needed"
}

# The first copy: the icon only, as at a login.
$first = Start-Process $App -ArgumentList '--background' -PassThru
Start-Sleep -Seconds 8
if ($first.HasExited) { throw "the app ended at once (exit code $($first.ExitCode))" }
"ok  the app runs with its icon only (pid $($first.Id), {0:N1} MB private)" -f ((Get-Process -Id $first.Id).PrivateMemorySize64 / 1MB)

# A second launch hands over to the first copy and ends.
$second = Start-Process $App -PassThru
if (-not $second.WaitForExit(10000)) {
  Stop-Process -Id $second.Id -Force
  throw 'a second copy kept running'
}
if ($first.HasExited) { throw 'the first copy ended when the second started' }
"ok  a second launch ended (exit code $($second.ExitCode)); the first copy runs on"

Stop-Process -Id $first.Id -Force
Remove-Item -Recurse -Force $env:DEVID_HOME
