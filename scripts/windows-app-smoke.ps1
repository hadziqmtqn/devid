# Phase 17 W5 (D-066): the release desktop app on Windows. Usage:
#   scripts/windows-app-smoke.ps1 <devid-gui.exe>
# It checks that the app:
#   - is a windowed program with no Visual C++ runtime to install first;
#   - writes the Start menu shortcut `devid setup` asks it for, with its AppUserModelID (W5b);
#   - starts with its icon only, as at a sign-in, and keeps one copy: a second launch ends and the
#     first copy opens its window, whose web view (WebView2) starts and loads the app's page.
# Runs against a test home with no daemon: the app's icon then shows Devid as stopped.
param([Parameter(Mandatory)][string]$App)
$ErrorActionPreference = 'Stop'
$built = (Resolve-Path $App).Path
$work = Join-Path ([IO.Path]::GetTempPath()) "devid-app-smoke-$PID"
$env:DEVID_HOME = Join-Path $work 'home'
New-Item -ItemType Directory -Force $env:DEVID_HOME, (Join-Path $work 'Devid') | Out-Null
# The app alone in a folder, as the release's zip holds it: nothing the build left beside it helps.
$App = Join-Path $work 'Devid\devid-gui.exe'
Copy-Item $built $App

# A windowed program (subsystem 2), not a console one (3): no console window opens with it.
$bytes = [IO.File]::ReadAllBytes($App)
$pe = [BitConverter]::ToInt32($bytes, 0x3C)
$subsystem = [BitConverter]::ToUInt16($bytes, $pe + 24 + 68)
if ($subsystem -ne 2) { throw "devid-gui.exe has subsystem $subsystem, not 2 (Windows GUI)" }
"ok  a windowed program ({0:N0} bytes)" -f $bytes.Length

# No Visual C++ runtime to install first (crt-static, .cargo/config.toml).
foreach ($dll in 'VCRUNTIME140.dll', 'MSVCP140.dll') {
  if (Select-String -Path $App -Pattern $dll -SimpleMatch -List) { throw "devid-gui.exe imports $dll" }
}
"ok  no Visual C++ runtime DLL"

# The Start menu shortcut, written where it is asked to be (setup gives the user's Start menu).
$link = Join-Path $work 'Start Menu\Devid.lnk'
$made = Start-Process $App -ArgumentList '--shortcut', "`"$link`"" -Wait -PassThru
if ($made.ExitCode -ne 0) { throw "--shortcut failed (exit code $($made.ExitCode))" }
if (-not (Test-Path $link)) { throw "no shortcut at $link" }
$item = (New-Object -ComObject Shell.Application).NameSpace((Split-Path $link)).ParseName('Devid.lnk')
$id = $item.ExtendedProperty('System.AppUserModel.ID')
if ($id -ne 'dev.devid.app') { throw "the shortcut's AppUserModelID is '$id', not dev.devid.app" }
$target = (New-Object -ComObject WScript.Shell).CreateShortcut($link).TargetPath
if ($target -ne $App) { throw "the shortcut opens '$target', not $App" }
"ok  the Start menu shortcut opens the app, with AppUserModelID $id"

# WebView2 lists its pages on this port, for the check of the window's page below.
$env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--remote-debugging-port=9333'

# The first copy: the icon only, as at a sign-in.
$first = Start-Process $App -ArgumentList '--background' -PassThru
Start-Sleep -Seconds 8
if ($first.HasExited) { throw "the app ended at once (exit code $($first.ExitCode))" }
"ok  the app runs with its icon only (pid $($first.Id), {0:N1} MB private)" -f ((Get-Process -Id $first.Id).PrivateMemorySize64 / 1MB)

# A second launch hands over to the first copy and ends; the first one opens its window.
$second = Start-Process $App -PassThru
if (-not $second.WaitForExit(10000)) {
  Stop-Process -Id $second.Id -Force
  throw 'a second copy kept running'
}
if ($first.HasExited) { throw 'the first copy ended when the second started' }
"ok  a second launch ended (exit code $($second.ExitCode)); the first copy runs on"

# The window's web view runs in WebView2's own processes, children of the app. Their start shows
# WebView2's loader is in the app: devid-gui.exe names WebView2Loader.dll but needs no such file.
$views = @()
for ($i = 0; $i -lt 30 -and -not $views; $i++) {
  Start-Sleep -Seconds 1
  $views = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($first.Id) AND Name = 'msedgewebview2.exe'")
}
if (-not $views) { throw 'the window opened no web view (no msedgewebview2.exe under the app)' }
"ok  the window's web view started ({0} WebView2 process(es)), with no WebView2Loader.dll beside the app" -f $views.Count

# The app's page is in the window. In 0.25.0-rc.1 the window stayed blank and the page opened in the
# browser instead, with the web view's processes running all the same.
$page = $null
for ($i = 0; $i -lt 30 -and -not $page; $i++) {
  Start-Sleep -Seconds 1
  try { $pages = @((Invoke-WebRequest -UseBasicParsing 'http://127.0.0.1:9333/json' -TimeoutSec 5).Content | ConvertFrom-Json | ForEach-Object { $_ }) } catch { $pages = @() }
  $page = $pages | Where-Object { $_.url -like 'http://tauri.localhost/*' -and $_.title -eq 'Devid' } | Select-Object -First 1
}
if (-not $page) { throw "the window did not load the app's page; the web view has: $(($pages | ForEach-Object { $_.url }) -join ', ')" }
"ok  the window shows the app's page ($($page.url))"

Stop-Process -Id $first.Id -Force
Start-Sleep -Seconds 1
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
