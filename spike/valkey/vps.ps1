# Phase 22 C1 (D-073), question 2: Valkey on a clean Windows with Defender on, started from session 0,
# where Devid's daemon runs in the background (D-068). It needs nothing but the archive's programs.
#   powershell -NoProfile -ExecutionPolicy Bypass -File vps.ps1 <folder with bin\valkey-server.exe> [new work folder]
# It listens on 127.0.0.1:46379 and touches nothing outside its work folder.
param([Parameter(Mandatory)][string]$Valkey, [string]$Work = "$Valkey\run $(Get-Date -Format HHmmss)")
$ErrorActionPreference = 'Stop'
$Port = 46379
$server = "$Valkey\bin\valkey-server.exe"
function Ask-Valkey { & "$Valkey\bin\valkey-cli.exe" -h 127.0.0.1 -p $Port @args 2>&1 | ForEach-Object { "$_" } }
function Show-Memory { $p = Get-Process valkey-server -ErrorAction SilentlyContinue | Where-Object Path -eq $server; '{0:N1} MB private in {1} process(es)' -f (($p | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB), @($p).Count }
function Show-Free { '{0:N0} MB of memory free' -f ((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1KB) }
function Start-Valkey {
    $t = [Diagnostics.Stopwatch]::StartNew()
    $dir = $Work -replace '\\', '/'
    $line = "`"$server`" --bind 127.0.0.1 --port $Port --dir `"$dir`" --logfile `"$dir/valkey.log`" --save 300 1 --maxmemory 128mb --maxmemory-policy volatile-lru --stop-writes-on-bgsave-error no --hz 1"
    # WMI starts it outside this SSH session's job, so that it lives on as the daemon's programs do.
    $r = Invoke-CimMethod Win32_Process -MethodName Create -Arguments @{ CommandLine = $line; CurrentDirectory = $Work; ProcessStartupInformation = (New-CimInstance -ClassName Win32_ProcessStartup -ClientOnly -Property @{ ShowWindow = [uint16]0 }) }
    if ($r.ReturnValue) { throw "not started: $($r.ReturnValue)" }
    while ((Ask-Valkey PING) -ne 'PONG') {
        if ($t.Elapsed.TotalSeconds -gt 60 -or -not (Get-Process -Id $r.ProcessId -ErrorAction SilentlyContinue)) { Get-Content "$Work\valkey.log" -Tail 20 -ErrorAction SilentlyContinue; throw 'it does not answer' }
        Start-Sleep -Milliseconds 50
    }
    $p = Get-Process -Id $r.ProcessId
    'ok   ready in {0:N2} s, process {1} in session {2}, {3}' -f $t.Elapsed.TotalSeconds, $p.Id, $p.SessionId, (Show-Memory)
}
function Save-Valkey {
    $t = [Diagnostics.Stopwatch]::StartNew(); $most = 0
    [void](Ask-Valkey BGSAVE)
    do {
        $sum = (Get-Process valkey-server | Where-Object Path -eq $server | Measure-Object PrivateMemorySize64 -Sum).Sum
        if ($sum -gt $most) { $most = $sum }
        $i = (Ask-Valkey INFO persistence) -join "`n"
    } while ($i -match 'rdb_bgsave_in_progress:1')
    '{0}{1:N1} s, {2:N1} MB at most in all, {3}' -f $(if ($i -match 'rdb_last_bgsave_status:ok') { 'ok   a save: ' } else { 'FAIL a save: ' }), $t.Elapsed.TotalSeconds, ($most / 1MB), ($i -split "`n" | Select-String 'rdb_last_bgsave_status')
}
New-Item -ItemType Directory $Work | Out-Null
"$([Environment]::OSVersion.VersionString), $env:NUMBER_OF_PROCESSORS processors, $(Show-Free); this shell is in session $((Get-Process -Id $PID).SessionId)"
"Defender: real-time protection $((Get-MpComputerStatus).RealTimeProtectionEnabled), signatures $((Get-MpComputerStatus).AntivirusSignatureVersion)"
try {
    Start-Valkey
    # 100 MB of cache and 1,000 waiting jobs, made by a script inside the server.
    $lua = "for i=tonumber(ARGV[1]),tonumber(ARGV[2]) do redis.call('SET','blog:laravel-cache-page:'..i,string.rep('p',1000)..i,'EX',86400) end return redis.call('DBSIZE')"
    foreach ($k in 0..7) { [void](Ask-Valkey EVAL $lua 0 ($k * 10000) ($k * 10000 + 9999)) }
    [void](Ask-Valkey EVAL "for i=1,1000 do redis.call('RPUSH','blog:queues:default',i) end" 0)
    "ok   $(Ask-Valkey DBSIZE) values, $(Show-Memory), $(Show-Free)"
    foreach ($k in 1..5) { Save-Valkey }
    $t = [Diagnostics.Stopwatch]::StartNew()
    [void](Ask-Valkey SHUTDOWN)
    while (Get-Process valkey-server -ErrorAction SilentlyContinue | Where-Object Path -eq $server) { Start-Sleep -Milliseconds 50; if ($t.Elapsed.TotalSeconds -gt 60) { throw 'it does not stop' } }
    'ok   stopped in {0:N1} s, dump.rdb is {1:N1} MB' -f $t.Elapsed.TotalSeconds, ((Get-Item "$Work\dump.rdb").Length / 1MB)
    Start-Valkey
    "ok   after a restart: $(Ask-Valkey DBSIZE) values, $(Ask-Valkey LLEN blog:queues:default) jobs"
    Get-Process valkey-server | Where-Object Path -eq $server | Stop-Process -Force
    Start-Valkey
    "ok   after a kill: $(Ask-Valkey DBSIZE) values"
    [void](Ask-Valkey SHUTDOWN NOSAVE)
    Start-Sleep 1
} finally {
    Get-Process valkey-server -ErrorAction SilentlyContinue | Where-Object Path -eq $server | Stop-Process -Force
}
"still there: $(@('valkey-server.exe', 'valkey-cli.exe', 'msys-2.0.dll' | Where-Object { Test-Path "$Valkey\bin\$_" }) -join ', '); Defender's detections: $(@(Get-MpThreatDetection -ErrorAction SilentlyContinue | Where-Object { "$($_.Resources)" -match 'valkey' }).Count)"
"windows opened: $(@(Get-Process conhost -ErrorAction SilentlyContinue).Count) conhost in all; $(Show-Free)"
Get-Content "$Work\valkey.log" -Tail 6
