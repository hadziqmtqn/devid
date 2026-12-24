# Devid's setup and uninstall on Windows end to end (Phase 17 W3e, D-066), on a GitHub runner,
# which is an administrator without UAC prompts:
#
#   1. `devid setup` in Devid's default home: the binary and its shims, PATH in the registry, the
#      background task that starts the daemon in session 0 (D-068), and the elevated step (the NRPT
#      rule, the CA in the machine's Root store, the preshutdown service). HTTP.sys holds port 80
#      on the runner, so setup moves HTTP to 8088, and HTTPS stays on 443.
#   2. PHP and nginx from upstream (no runtime release has Windows builds yet), and a site.
#   3. https://shop.test/ and its subdomain https://acme.shop.test/ by name, with every check on:
#      Windows' own curl.exe (Schannel, with the CRL), then headless Chrome and Edge.
#   4. `devid helper install` again, which the doctor advises for a missing part: the service that is
#      there is only configured again, nothing says FAILED, and the site still answers.
#   5. `devid self-update` while the task's daemon runs (W4): a release on disk holds this same
#      devid.exe, labelled 99.0.0. Its real setup moves the running devid.exe aside, puts itself in
#      place and restarts the daemon from it: a new file at the same path, a new daemon, and the site
#      still answers.
#   6. The preshutdown service's signal (D-068), set by hand: the daemon stops its servers and says so.
#   7. The same self-update while Windows has locked the account, so that Task Scheduler takes the
#      request to run the task and does not run it: setup starts the daemon itself, says why, and the
#      site answers after the update and after the elevated step. The signal stops that daemon as
#      cleanly. In a job that lets nothing outlive it, setup ends with the cause instead of serving
#      the sites itself. Unlocked, the task's time trigger starts the daemon again.
#   8. `devid uninstall --purge` puts back what setup changed: no home, no task, no rule, no CA, no
#      service or its folder, the user's Path as it was, and nothing of Devid's running.
#
#   pwsh -File scripts/windows-setup-e2e.ps1 target\debug\devid.exe
param([Parameter(Mandatory = $true)][string]$Devid)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$NginxVersion = '1.30.8'
$Devid = (Resolve-Path $Devid).Path
$work = Join-Path ([IO.Path]::GetTempPath()) "devid-setup-e2e-$PID"
$downloads = Join-Path $work 'downloads'
New-Item -ItemType Directory -Force $downloads | Out-Null
# Devid's default home, which the task runs: no DEVID_HOME, and no HOME that the task's
# daemon would not see.
Remove-Item Env:DEVID_HOME, Env:HOME -ErrorAction SilentlyContinue
$home_ = Join-Path $env:USERPROFILE '.devid'
$installed = Join-Path $home_ 'bin\devid.exe'
$schannel = Join-Path $env:SystemRoot 'System32\curl.exe'

function Step([string]$text) { Write-Host "== $text" }
function Fail([string]$text) { throw "FAIL: $text" }

# Runs the build under test, as a user runs it from a terminal; fails on a non-zero exit.
function Devid {
    $out = & $Devid @args 2>&1
    if ($LASTEXITCODE -ne 0) { Fail "devid $($args -join ' ') exited $LASTEXITCODE`: $($out -join "`n")" }
    $out
}

function WaitFor([string]$what, [scriptblock]$condition, [int]$seconds = 30) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while (-not (& $condition)) {
        if ((Get-Date) -gt $deadline) { Fail "timed out waiting for $what" }
        Start-Sleep -Milliseconds 250
    }
}

function Download([string]$url, [string]$name) {
    $file = Join-Path $downloads $name
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file
    $file
}

# The user's Path as the registry keeps it, its %VAR%s unexpanded; $null when there is none.
function UserPath {
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment')
    try { $key.GetValue('Path', $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames) }
    finally { $key.Dispose() }
}

# One task per user, named by the user's SID (W4).
$Sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$TaskName = "\Devid-$Sid"
function Task { & schtasks.exe /Query /TN $TaskName 2>&1 | Out-Null; $LASTEXITCODE -eq 0 }
$ServiceDir = Join-Path $env:ProgramFiles 'Devid'

# A page through Windows' own curl.exe: no -k, no --resolve, no --ssl-no-revoke.
function Page([string]$url) {
    $body = (& $schannel -s -S -m 30 $url 2>&1) -join "`n"
    if ($LASTEXITCODE -ne 0) { Fail "curl.exe $url exited $LASTEXITCODE`: $body" }
    $body
}

# The site again, once the daemon that restarted has nginx and PHP running.
function WaitForSite([string]$when) {
    WaitFor "https://shop.test/ $when" { (& $schannel -s -m 10 'https://shop.test/' 2>$null) -match '^shop on shop\.test' } 60
}

# The daemon by its command line: the PHP pools run from devid.exe too (`daemon php-pool`).
function Daemons([string]$program) {
    @(Get-CimInstance Win32_Process -Filter "Name LIKE 'devid.exe%'" |
            Where-Object { $_.ExecutablePath -eq $program -and $_.CommandLine -match ' daemon run$' })
}

# What DevidShutdown does at shutdown, by hand: the event that every daemon waits on. An
# administrator may set it, as the service may. It stays set until reset, which then lets a daemon
# start again.
function Signal {
    $log = Join-Path $home_ 'log\daemon.log'
    $signal = [Threading.EventWaitHandle]::OpenExisting('Global\Devid-Preshutdown')
    try {
        $daemon = Daemons $installed
        $lines = @(Get-Content $log).Count
        [void]$signal.Set()
        WaitFor 'the daemon to stop at the signal' { -not (Get-Process -Id $daemon[0].ProcessId -ErrorAction SilentlyContinue) } 60
        $said = (Get-Content $log | Select-Object -Skip $lines) -join "`n"
        if ($said -notmatch 'Windows shuts down; stopping' -or $said -notmatch 'stopped in [0-9.]+s; Windows may shut down') {
            Fail "daemon.log at the signal: $said"
        }
        if (Get-Process -Name nginx, php-cgi -ErrorAction SilentlyContinue) { Fail 'nginx or PHP still runs after the signal' }
    } finally {
        [void]$signal.Reset()
        $signal.Dispose()
    }
}

# Whether Windows has locked this account after wrong passwords.
function Locked { (Get-CimInstance Win32_UserAccount -Filter "LocalAccount = TRUE AND SID = '$Sid'").Lockout }

# Applies the account policies in `inf`, as `secedit /export` writes them.
function SetPolicy([string]$inf) {
    & secedit.exe /configure /db "$inf.sdb" /cfg $inf /areas SECURITYPOLICY /quiet | Out-Null
}

# What the installed devid.exe says to `arguments`, and its exit code, from a process of its own in a
# new job with `limits`, as an SSH session or a terminal may have. The runner's own job lets nothing
# leave it.
function InJob([int]$limits, [string[]]$arguments) {
    $job = Start-Job -ScriptBlock {
        param([int]$limits, [string]$devid, [string[]]$arguments)
        Add-Type -Namespace Devid -Name Job -MemberDefinition @'
[DllImport("kernel32.dll")] public static extern IntPtr CreateJobObjectW(IntPtr attributes, IntPtr name);
[DllImport("kernel32.dll")] public static extern bool SetInformationJobObject(IntPtr job, int kind, byte[] info, int size);
[DllImport("kernel32.dll")] public static extern bool AssignProcessToJobObject(IntPtr job, IntPtr process);
'@
        # JOBOBJECT_EXTENDED_LIMIT_INFORMATION, which is class 9, has its LimitFlags at byte 16.
        $info = [byte[]]::new(144)
        [BitConverter]::GetBytes($limits).CopyTo($info, 16)
        $handle = [Devid.Job]::CreateJobObjectW([IntPtr]::Zero, [IntPtr]::Zero)
        if (-not [Devid.Job]::SetInformationJobObject($handle, 9, $info, $info.Length)) { throw 'the job has no limits' }
        $self = [Diagnostics.Process]::GetCurrentProcess().Handle
        if (-not [Devid.Job]::AssignProcessToJobObject($handle, $self)) { throw 'the process is not in the job' }
        & $devid @arguments 2>&1 | ForEach-Object { "$_" }
        "exit code $LASTEXITCODE"
    } -ArgumentList $limits, $installed, $arguments
    if (-not (Wait-Job $job -Timeout 180)) { Fail "devid $($arguments -join ' ') did not end" }
    $out = @(Receive-Job $job)
    Remove-Job $job
    $out | Write-Host
    $out -join "`n"
}

# The DOM of `url` in a headless browser with a profile of its own.
function Dom([string]$browser, [string]$url) {
    $userData = Join-Path $work "profile-$([IO.Path]::GetFileNameWithoutExtension($browser))"
    $out = Join-Path $work 'dom.html'
    $err = Join-Path $work 'dom.err'
    $argv = '--headless=new', '--disable-gpu', '--no-first-run', '--no-default-browser-check',
        "--user-data-dir=$userData", '--dump-dom', $url
    $p = Start-Process -FilePath $browser -ArgumentList $argv -PassThru -NoNewWindow `
        -RedirectStandardOutput $out -RedirectStandardError $err
    if (-not $p.WaitForExit(60000)) { $p.Kill($true); Fail "$browser did not finish with $url" }
    (Get-Content $out -Raw)
}

$pathBefore = UserPath
$ok = $false
try {
    Step 'before setup'
    if (Test-Path $home_) { Fail "$home_ is there before setup" }
    if (Task) { Fail "a task $TaskName is there before setup" }
    if (Get-Service DevidShutdown -ErrorAction SilentlyContinue) { Fail 'the shutdown service is there before setup' }
    Write-Host "user Path before: $pathBefore"

    Step 'downloads: PHP 8.5 and nginx'
    $releases = Invoke-RestMethod -UseBasicParsing -Uri 'https://downloads.php.net/~windows/releases/releases.json'
    $build = $releases.'8.5'.PSObject.Properties | Where-Object { $_.Name -like 'nts-*-x64' -and $_.Value.zip } |
        Select-Object -First 1
    if (-not $build) { Fail "no NTS x64 build of PHP 8.5 in releases.json" }
    $zip = Download "https://downloads.php.net/~windows/releases/$($build.Value.zip.path)" 'php.zip'
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $build.Value.zip.sha256.ToUpper()) { Fail "php.zip's SHA-256" }
    $php = Join-Path $work 'php-8.5'
    Expand-Archive $zip $php
    $zip = Download "https://nginx.org/download/nginx-$NginxVersion.zip" 'nginx.zip'
    Expand-Archive $zip $work
    $nginx = Join-Path $work "nginx-$NginxVersion\nginx.exe"

    Step 'devid setup'
    $out = Devid setup --no-php --no-server
    $out | Write-Host
    $said = $out -join "`n"
    if ($said -notmatch 'port 80 is held by .*so the web server listens on 8088') { Fail "setup did not move off port 80: $said" }
    if (-not (Test-Path $installed)) { Fail "$installed is not there" }
    foreach ($shim in 'php.exe', 'composer.exe', 'php8.5.exe') {
        if (-not (Test-Path (Join-Path $home_ "bin\$shim"))) { Fail "no $shim beside devid.exe" }
    }
    if ((UserPath) -notlike "$(Join-Path $home_ 'bin');*" -and (UserPath) -ne (Join-Path $home_ 'bin')) {
        Fail "Devid's bin is not first in the user's Path: $(UserPath)"
    }
    if (-not (Task)) { Fail "no task $TaskName" }
    $xml = [xml](& schtasks.exe /Query /TN $TaskName /XML)
    # An empty <BootTrigger /> reads as an empty string, so the trigger is looked for by its name.
    $boot = $xml.Task.Triggers.ChildNodes | Where-Object LocalName -eq 'BootTrigger'
    if ($xml.Task.Principals.Principal.LogonType -ne 'S4U' -or -not $boot) {
        Fail "the task is not an S4U task at boot: $($xml.OuterXml)"
    }
    $daemon = Get-CimInstance Win32_Process -Filter "Name = 'devid.exe'" | Where-Object CommandLine -match ' daemon run$'
    if (@($daemon).Count -ne 1 -or (Get-Process -Id $daemon.ProcessId).SessionId -ne 0) { Fail 'the daemon does not run in session 0' }
    $service = Get-CimInstance Win32_Service -Filter "Name = 'DevidShutdown'"
    if (-not $service -or $service.State -ne 'Running' -or $service.StartName -ne 'NT AUTHORITY\LocalService' -or
        $service.StartMode -ne 'Auto') { Fail "the shutdown service: $($service | Format-List | Out-String)" }
    $config = Get-Content (Join-Path $home_ 'config.toml') -Raw
    if ($config -notmatch '(?m)^http_port = 8088$' -or $config -notmatch '(?m)^https_port = 443$' -or $config -notmatch '(?m)^dns_port = 53$') {
        Fail "config.toml's ports: $config"
    }
    $status = (Devid helper status) -join "`n"
    if ($status -notmatch 'ok\s+NRPT rule' -or $status -notmatch 'ok\s+CA trusted' -or $status -notmatch 'ok\s+shutdown service' -or
        $status -notmatch 'ok\s+background task at boot') {
        Fail "helper status: $status"
    }
    Write-Host 'ok: setup installed Devid, its PATH, its background task in session 0 and the elevated step'

    Step 'PHP 8.5, nginx and a site'
    Devid php install 8.5 --from $php | Write-Host
    Devid server install nginx --from $nginx | Write-Host
    $site = Join-Path $work 'sites\shop'
    New-Item -ItemType Directory -Force (Join-Path $site 'public') | Out-Null
    Set-Content (Join-Path $site 'public\index.php') '<?php echo "shop on ", $_SERVER["HTTP_HOST"], " with PHP ", PHP_VERSION;'
    Devid link shop --path $site | Write-Host
    WaitFor 'nginx and PHP running' {
        $s = & $Devid status --json | ConvertFrom-Json
        $s.server_status -eq 'running' -and $s.php[0].status -eq 'running'
    }

    Step 'the site and its subdomain by name: curl.exe'
    foreach ($host_ in 'shop.test', 'acme.shop.test') {
        $answer = Resolve-DnsName -Name $host_ -Type A -ErrorAction SilentlyContinue | Where-Object IPAddress
        if (@($answer).IPAddress -ne '127.0.0.1') { Fail "$host_ through the NRPT rule: $($answer | Out-String)" }
    }
    # nginx reloads after `devid link`; the reloaded worker serves the site soon after.
    WaitFor 'https://shop.test/' { (& $schannel -s -m 10 'https://shop.test/' 2>$null) -match '^shop on shop\.test' }
    foreach ($host_ in 'shop.test', 'acme.shop.test') {
        $page = Page "https://$host_/"
        if ($page -notmatch "^shop on $([regex]::Escape($host_)) with PHP 8\.5") { Fail "https://$host_/: $page" }
    }
    if ((Page 'http://shop.test:8088/') -notmatch '^shop on shop\.test:8088') { Fail 'http://shop.test:8088/' }
    Write-Host 'ok: curl.exe reaches the site and its subdomain over HTTPS on 443, and HTTP on 8088'

    Step 'headless Chrome and Edge'
    $browsers = @(
        (Join-Path ${env:ProgramFiles} 'Google\Chrome\Application\chrome.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Microsoft\Edge\Application\msedge.exe')
    )
    foreach ($browser in $browsers) {
        if (-not (Test-Path $browser)) { Fail "no $browser on the runner" }
        foreach ($host_ in 'shop.test', 'acme.shop.test') {
            $dom = Dom $browser "https://$host_/"
            if ($dom -notmatch "shop on $([regex]::Escape($host_)) with PHP 8\.5") { Fail "$browser, https://$host_/: $dom" }
        }
        Write-Host "ok: $(Split-Path $browser -Leaf) trusts https://shop.test/ and https://acme.shop.test/"
    }

    Step 'devid doctor'
    # A new terminal's PATH: the machine's, then the user's from the registry.
    $machine = [Environment]::GetEnvironmentVariable('Path', 'Machine')
    $env:Path = "$machine;$([Environment]::ExpandEnvironmentVariables((UserPath)))"
    $doctor = (& $installed doctor 2>&1) -join "`n"
    Write-Host $doctor
    foreach ($line in @(
            'background task runs',
            'daemon answers',
            'DNS listening on 127\.0\.0\.1:53',
            'nginx running',
            'system: NRPT rule',
            'system: CA trusted',
            'system: shutdown service',
            '\*\.test resolves to 127\.0\.0\.1 through Windows',
            'Windows sends \.test lookups to Devid''s DNS',
            'port 53 \(DNS\) is free for Devid',
            'port 443 \(HTTPS\) is free for Devid',
            'devid on PATH is'
        )) {
        if ($doctor -notmatch "(?m)^ok\s+$line") { Fail "doctor's check: $line" }
    }
    Write-Host "ok: the doctor's Windows checks pass"

    Step 'the elevated step again, with the service installed'
    # `sc create` would fail here and put "CreateService FAILED 1073" in the output, as in 0.25.0-rc.2.
    $again = (& $installed helper install 2>&1) -join "`n"
    if ($LASTEXITCODE -ne 0) { Fail "devid helper install exited $LASTEXITCODE`: $again" }
    if ($again -cmatch 'FAILED' -or $again -match 'sc\.exe create' -or $again -notmatch 'sc\.exe config') {
        Fail "the elevated step again: $again"
    }
    if (((& $installed helper status 2>&1) -join "`n") -notmatch 'ok\s+shutdown service') { Fail 'the shutdown service does not run' }
    # The step registers the task again, which restarts the daemon.
    WaitForSite 'after the elevated step'
    Write-Host 'ok: a second elevated step configures what is there'

    Step 'devid self-update while the daemon runs'
    $latest = Join-Path $work 'release\latest'
    New-Item -ItemType Directory -Force $latest | Out-Null
    Copy-Item $Devid (Join-Path $latest 'devid-windows-x86_64.exe')
    Set-Content (Join-Path $latest 'devid-version.txt') '99.0.0'
    $hash = (Get-FileHash (Join-Path $latest 'devid-windows-x86_64.exe') -Algorithm SHA256).Hash.ToLower()
    Set-Content (Join-Path $latest 'checksums.txt') "$hash  devid-windows-x86_64.exe"
    # The file's NTFS ID: the release holds the same bytes, so only the ID shows a new file.
    function FileId([string]$path) { ((fsutil file queryFileID $path) -join ' ') -replace '^.*: ', '' }
    $idBefore = FileId $installed
    $daemonBefore = Daemons $installed
    if ($daemonBefore.Count -ne 1) { Fail "expected one daemon running $installed, found $($daemonBefore.Count)" }
    $env:DEVID_RELEASE_BASE = ([Uri](Join-Path $work 'release')).AbsoluteUri
    # The installed devid.exe runs the update, so it is itself the running program setup moves aside.
    $out = & $installed self-update 2>&1
    $code = $LASTEXITCODE
    Remove-Item Env:DEVID_RELEASE_BASE
    $out | Write-Host
    if ($code -ne 0) { Fail "self-update exited $code" }
    # Setup moved the running devid.exe aside and, at its end, deleted what no longer runs.
    if ((FileId $installed) -eq $idBefore) { Fail "$installed is still the file that ran before the update ($idBefore)" }
    if ((Get-FileHash $installed).Hash -ne (Get-FileHash $Devid).Hash) { Fail "$installed is not the release's devid.exe" }
    WaitFor 'the old daemon to stop' { -not (Get-Process -Id $daemonBefore[0].ProcessId -ErrorAction SilentlyContinue) } 30
    WaitFor 'a daemon from the new devid.exe' { (Daemons $installed).Count -eq 1 } 60
    WaitForSite 'after the update'
    Write-Host 'ok: self-update replaced the running devid.exe and restarted the daemon from the new one'

    Step 'the preshutdown signal'
    Signal
    & schtasks.exe /Run /TN $TaskName | Out-Null
    WaitForSite 'after the signal'
    Write-Host 'ok: the preshutdown signal stopped the daemon cleanly, and the task started it again'

    Step 'devid self-update while Windows has locked the account'
    # As on the VPS on 2026-12-24, where bots that guess passwords locked it during an update. The
    # runner's account is the built-in Administrator, which Windows locks only if AllowAdministratorLockout
    # says so.
    $before = Join-Path $work 'policy-before.inf'
    & secedit.exe /export /cfg $before /areas SECURITYPOLICY | Out-Null
    $locking = Join-Path $work 'policy-locking.inf'
    Set-Content $locking -Encoding Unicode @'
[Unicode]
Unicode=yes
[Version]
signature="$CHICAGO$"
Revision=1
[System Access]
LockoutBadCount = 3
ResetLockoutCount = 30
LockoutDuration = 30
AllowAdministratorLockout = 1
'@
    Add-Type -Namespace Devid -Name Logon -MemberDefinition @'
[DllImport("advapi32.dll", CharSet = CharSet.Unicode)]
public static extern bool LogonUserW(string user, string domain, string password, int type, int provider, out IntPtr token);
'@
    try {
        SetPolicy $locking
        for ($try = 1; -not (Locked); $try++) {
            if ($try -gt 10) { Fail 'ten wrong passwords did not lock the account' }
            $token = [IntPtr]::Zero
            # A network logon, as over RDP.
            [void][Devid.Logon]::LogonUserW($env:USERNAME, '.', "wrong $try", 3, 0, [ref]$token)
        }
        $env:DEVID_RELEASE_BASE = ([Uri](Join-Path $work 'release')).AbsoluteUri
        # KILL_ON_JOB_CLOSE and BREAKAWAY_OK, as OpenSSH's sessions have: the end of the session ends
        # what is still in its job.
        $said = InJob 0x2800 'self-update'
        Remove-Item Env:DEVID_RELEASE_BASE
        Write-Host ("the task's last result: 0x{0:X8}" -f (Get-ScheduledTaskInfo -TaskName $TaskName.TrimStart('\')).LastTaskResult)
        $why = 'Windows has locked this account'
        if ($said -notmatch $why -or $said -notmatch 'exit code 0$') { Fail "self-update with the account locked: $said" }
        $daemon = Daemons $installed
        if ($daemon.Count -ne 1) { Fail "expected one daemon running $installed, found $($daemon.Count)" }
        WaitForSite 'after the update with the account locked'
        $said = InJob 0x2800 'helper', 'install'
        if ($said -notmatch $why -or $said -notmatch 'exit code 0$') { Fail "the elevated step with the account locked: $said" }
        WaitFor 'the daemon to restart' { -not (Get-Process -Id $daemon[0].ProcessId -ErrorAction SilentlyContinue) } 30
        WaitForSite 'after the elevated step with the account locked'
        Signal
        # Without BREAKAWAY_OK the daemon cannot leave the job.
        $said = InJob 0 'setup', '--no-php', '--no-server'
        if ($said -notmatch $why -or $said -notmatch 'os error 5' -or $said -notmatch 'exit code 1$') {
            Fail "setup in a job that lets nothing leave it: $said"
        }
    } finally {
        & net.exe user $env:USERNAME /active:yes | Out-Null
        SetPolicy $before
    }
    if (Locked) { Fail 'the account is still locked' }
    # Nothing but the task's time trigger starts the daemon now. It fires every five minutes; every
    # minute here, so that this need not wait as long.
    $xml = (& schtasks.exe /Query /TN $TaskName /XML) -join "`n"
    if ($xml -notmatch '<Interval>PT5M</Interval>') { Fail "the task has no five-minute trigger: $xml" }
    $everyMinute = Join-Path $work 'task-every-minute.xml'
    Set-Content $everyMinute ($xml -replace '<Interval>PT5M</Interval>', '<Interval>PT1M</Interval>') -Encoding Unicode
    & schtasks.exe /Create /TN $TaskName /XML $everyMinute /F | Out-Null
    if ($LASTEXITCODE -ne 0) { Fail 'schtasks did not take the task with a trigger every minute' }
    WaitFor 'the task to start the daemon again' { (Daemons $installed).Count -eq 1 } 90
    if ((Get-Process -Id (Daemons $installed)[0].ProcessId).SessionId -ne 0) { Fail 'the daemon does not run in session 0' }
    WaitForSite 'from the task again'
    Write-Host 'ok: with the account locked, setup started the daemon without the task, which took over later'

    Step 'devid uninstall --purge'
    # The installed devid.exe, as a user runs it: Windows cannot delete it while it runs.
    & $installed uninstall --purge | Write-Host
    if ($LASTEXITCODE -ne 0) { Fail "devid uninstall exited $LASTEXITCODE" }
    WaitFor 'Devid to stop' { -not (Get-Process -Name devid, nginx, php-cgi -ErrorAction SilentlyContinue) } 30
    if (Test-Path $home_) { Fail "$home_ is still there: $(Get-ChildItem -Recurse $home_ | Out-String)" }
    if (Task) { Fail 'the task is still there' }
    if (Get-Service DevidShutdown -ErrorAction SilentlyContinue) { Fail 'the shutdown service is still there' }
    if (Test-Path $ServiceDir) { Fail "$ServiceDir is still there" }
    if (Get-DnsClientNrptRule | Where-Object Comment -eq 'Devid') { Fail 'the NRPT rule is still there' }
    if (Get-ChildItem Cert:\LocalMachine\Root | Where-Object Subject -like '*CN=Devid Local CA*') { Fail 'the CA is still trusted' }
    if ([string](UserPath) -ne [string]$pathBefore) { Fail "the user's Path changed: before '$pathBefore', now '$(UserPath)'" }
    if (Resolve-DnsName -Name 'shop.test' -Type A -ErrorAction SilentlyContinue | Where-Object IPAddress) {
        Fail 'shop.test still resolves'
    }
    Write-Host 'ok: uninstall put back everything setup changed'
    Write-Host 'windows-setup-e2e: all checks passed'
    $ok = $true
} catch {
    Write-Host $_
    & schtasks.exe /Query /TN $TaskName /V /FO LIST 2>&1 | Write-Host
    foreach ($log in @(Get-ChildItem (Join-Path $home_ 'log') -ErrorAction SilentlyContinue | ForEach-Object FullName)) {
        Write-Host "--- $log"; Get-Content $log -Tail 40 | Write-Host
    }
} finally {
    if (-not $ok) {
        & $Devid uninstall --purge *> $null
        exit 1
    }
}
