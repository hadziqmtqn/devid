# Devid on Windows end to end, as far as Phase 17 W3d goes (D-066): PHP answers through nginx and
# through Caddy, and an on-demand site's first request wakes its dev server through the daemon's
# wake port (with the runner's own Node); the dev server stops once idle and wakes again, a slow
# start gets the Starting page and a command that exits its failure page. The daemon runs in a test home, its web server on 8088 and
# 8443 (HTTP.sys holds port 80 on the runner), and its DNS on 53, where the NRPT rule sends .test.
# Until the elevated step runs, curl names the sites with --resolve and skips the certificate check.
# Then `devid helper install` adds the rule and the CA (the runner is an administrator, so there is
# no UAC prompt), curl.exe reaches a site by name with Schannel's checks, the CRL included, and
# `devid helper uninstall` takes both away. PHP is the PHP project's own 8.5 build, checked against
# its releases.json; nginx is nginx.org's Windows zip and Caddy its own release. They come from
# upstream until a runtime release carries Windows builds. Mailpit, MySQL, MariaDB, PostgreSQL
# and Valkey come from Devid's own releases, as users get them; PHP's mail() lands in Mail, PDO reaches all three
# servers, also PostgreSQL, which runs with a restricted token since it refuses an administrator's
# (the runner's daemon is one), Valkey (D-073) runs next to another server on 6379, `devid new laravel` makes a project with Composer, and
# `devid new wordpress` one with WP-CLI on MariaDB. Devid's own Node.js, Bun and pnpm (D-072) come from
# their makers next to the runner's Node.js, which stays the default until a switch, and `devid new
# ghost` makes a site on SQLite and one on MySQL, whose first visitor waits for Ghost and never gets
# its own 503 page. Last, sign-out: the messages Windows sends then reach the daemon's hidden window,
# which answers only once everything, the databases included, has stopped.
#
#   pwsh -File scripts/windows-e2e.ps1 target\debug\devid.exe
param([Parameter(Mandatory = $true)][string]$Devid)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$NginxVersion = '1.30.8'
$CaddyVersion = '2.11.9'
$Devid = (Resolve-Path $Devid).Path
$work = Join-Path ([IO.Path]::GetTempPath()) "devid-e2e-$PID"
$downloads = Join-Path $work 'downloads'
New-Item -ItemType Directory -Force $downloads | Out-Null
$env:DEVID_HOME = Join-Path $work 'home'

function Step([string]$text) { Write-Host "== $text" }
function Fail([string]$text) { throw "FAIL: $text" }

function Devid {
    $out = & $Devid @args 2>&1
    if ($LASTEXITCODE -ne 0) { Fail "devid $($args -join ' ') exited $LASTEXITCODE`: $out" }
    $out
}

function Status { & $Devid status --json | ConvertFrom-Json }

function WaitFor([string]$what, [scriptblock]$condition, [int]$seconds = 30) {
    $deadline = (Get-Date).AddSeconds($seconds)
    while (-not (& $condition)) {
        if ((Get-Date) -gt $deadline) { Fail "timed out waiting for $what" }
        Start-Sleep -Milliseconds 250
    }
}

# A site's page over HTTP or HTTPS, with its name resolved to 127.0.0.1 (no DNS before setup) and
# no certificate check (the CA is trusted by setup).
function Page([string]$site, [string]$path = '/', [string]$scheme = 'http') {
    $port = if ($scheme -eq 'https') { 8443 } else { 8088 }
    $body = & curl.exe -s -k -m 30 --resolve "${site}:${port}:127.0.0.1" "${scheme}://${site}:${port}${path}"
    if ($LASTEXITCODE -ne 0) { Fail "curl ${scheme}://${site}:${port}${path} exited $LASTEXITCODE" }
    ($body -join "`n")
}

# The page, or '' while nothing answers yet.
function TryPage([string]$site, [string]$path = '/', [string]$scheme = 'http') {
    try { Page $site $path $scheme } catch { '' }
}

# Whether something accepts on 127.0.0.1:$port.
function Listening([int]$port) {
    $client = New-Object Net.Sockets.TcpClient
    try { $client.Connect('127.0.0.1', $port); $true } catch { $false } finally { $client.Dispose() }
}

function Download([string]$url, [string]$name) {
    $file = Join-Path $downloads $name
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $file
    $file
}

function Count([string]$process) { @(Get-Process -Name $process -ErrorAction SilentlyContinue).Count }

# What Windows sends a process's top-level windows at sign-out: WM_QUERYENDSESSION, then
# WM_ENDSESSION, after which it may end the process. Returns WM_ENDSESSION's time in seconds.
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class SessionEnd {
    delegate bool EnumProc(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr data);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr window, StringBuilder name, int size);
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr window, uint message, IntPtr wparam, IntPtr lparam);
    const uint WM_QUERYENDSESSION = 0x11, WM_ENDSESSION = 0x16;
    static readonly IntPtr LOGOFF = new IntPtr(unchecked((int)0x80000000));
    public static IntPtr Find(int pid) {
        IntPtr found = IntPtr.Zero;
        EnumWindows((w, d) => {
            uint owner; GetWindowThreadProcessId(w, out owner);
            var name = new StringBuilder(64); GetClassName(w, name, 64);
            if (owner == pid && name.ToString() == "DevidSessionEnd") { found = w; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }
    public static long Send(IntPtr window) {
        if (SendMessage(window, WM_QUERYENDSESSION, IntPtr.Zero, LOGOFF) == IntPtr.Zero) return -1;
        return (long)SendMessage(window, WM_ENDSESSION, new IntPtr(1), LOGOFF);
    }
}
'@

$daemon = $null
try {
    Step "downloads: PHP 8.5, nginx $NginxVersion, Caddy $CaddyVersion"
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
    $zip = Download "https://github.com/caddyserver/caddy/releases/download/v$CaddyVersion/caddy_${CaddyVersion}_windows_amd64.zip" 'caddy.zip'
    Expand-Archive $zip (Join-Path $work 'caddy')
    $caddy = Join-Path $work 'caddy\caddy.exe'

    Step 'sites'
    foreach ($site in 'blog', 'shop') { New-Item -ItemType Directory -Force (Join-Path $work "sites\$site\public") | Out-Null }
    $public = Join-Path $work 'sites\blog\public'
    Set-Content (Join-Path $public 'index.php') '<?php echo "devid e2e: PHP ", PHP_VERSION, " ", PHP_SAPI;'
    Set-Content (Join-Path $public 'slow.php') '<?php usleep(1500000); echo "pid:", getmypid(), "\n";'
    Set-Content (Join-Path $public 'ext.php') @'
<?php
foreach (['curl', 'mbstring', 'openssl', 'intl', 'pdo_mysql', 'pdo_sqlite', 'sodium', 'zip', 'gd', 'Zend OPcache'] as $e) {
    if (!extension_loaded($e)) echo "missing $e\n";
}
$c = curl_init('https://github.com/');
curl_setopt_array($c, [CURLOPT_NOBODY => true, CURLOPT_RETURNTRANSFER => true, CURLOPT_TIMEOUT => 20]);
echo curl_exec($c) === false ? 'curl: ' . curl_error($c) : 'https ok', "\n";
'@
    Set-Content (Join-Path $work 'sites\shop\public\index.php') '<?php echo "shop ", PHP_SAPI;'

    Step 'the daemon'
    New-Item -ItemType Directory -Force $env:DEVID_HOME | Out-Null
    Set-Content (Join-Path $env:DEVID_HOME 'config.toml') "http_port = 8088`nhttps_port = 8443`ndns_port = 53`n"
    $daemon = Start-Process -FilePath $Devid -ArgumentList 'daemon', 'run' -PassThru -NoNewWindow `
        -RedirectStandardOutput (Join-Path $work 'daemon.out') -RedirectStandardError (Join-Path $work 'daemon.err')
    WaitFor 'the daemon' { & $Devid status *> $null; $LASTEXITCODE -eq 0 }
    if (-not (Select-String -Quiet -Path (Join-Path $env:DEVID_HOME 'ca\cacert.pem') -Pattern 'BEGIN CERTIFICATE')) {
        Fail "cacert.pem has no certificate from the Root store"
    }

    Step 'PHP 8.5 and nginx'
    Devid php install 8.5 --from $php | Write-Host
    Devid server install nginx --from $nginx | Write-Host
    Devid link blog --path (Join-Path $work 'sites\blog') | Write-Host
    WaitFor 'nginx running' { (Status).server_status -eq 'running' }
    WaitFor 'PHP running' { (Status).php[0].status -eq 'running' }
    if ((Count 'php-cgi') -ne 0) { Fail 'php-cgi runs before any request' }
    # `devid link` returns once nginx is told to reload; the reloaded worker serves the site soon after.
    WaitFor 'blog.test through nginx' { (TryPage 'blog.test') -match '^devid e2e' }
    foreach ($scheme in 'http', 'https') {
        $page = Page 'blog.test' '/' $scheme
        if ($page -notmatch '^devid e2e: PHP 8\.5\.\d+ cgi-fcgi$') { Fail "blog.test over ${scheme}: $page" }
    }
    $ext = Page 'blog.test' '/ext.php'
    if ($ext -ne 'https ok') { Fail "extensions or PHP's CA bundle: $ext" }
    Write-Host "ok: PHP answers through nginx over HTTP and HTTPS, with Devid's extensions and the CA bundle"

    Step 'php-cgi on demand'
    $time = Measure-Command { $out = & curl.exe -s -Z -m 30 --resolve 'blog.test:8088:127.0.0.1' 'http://blog.test:8088/slow.php?[1-4]' }
    $pids = @(($out -join "`n") -split "`n" | Where-Object { $_ -match '^pid:\d+$' } | Sort-Object -Unique)
    if ($pids.Count -lt 2 -or $pids.Count -gt 4) { Fail "4 requests at once took $($pids.Count) php-cgi: $out" }
    if ($time.TotalSeconds -gt 4.5) { Fail "4 requests of 1.5 s at once took $($time.TotalSeconds) s" }
    Write-Host "ok: 4 requests at once, $($pids.Count) php-cgi, $([math]::Round($time.TotalSeconds, 2)) s"
    WaitFor 'php-cgi to stop when idle' { (Count 'php-cgi') -eq 0 } 30
    Write-Host 'ok: every php-cgi stopped once PHP was idle'

    Step 'catalog extensions in a site: DLLs of their own, and ldap''s certificates'
    Set-Content (Join-Path $public 'catalog.php') @'
<?php
echo extension_loaded('imagick') ? 'imagick' : 'no imagick', ', ', getenv('LDAPTLS_CACERT') ? 'certificates' : 'none';
'@
    Devid php ext install 8.5 imagick ldap | Write-Host
    WaitFor 'imagick and ldap in the site right after the install' {
        (TryPage 'blog.test' '/catalog.php') -eq 'imagick, certificates'
    }
    # That request left a php-cgi with their DLLs loaded, which Windows does not delete, and a PHP in
    # a terminal keeps them for as long as it runs: each change still works.
    Copy-Item $Devid (Join-Path $work 'php8.5.exe')
    $terminal = Start-Process -FilePath (Join-Path $work 'php8.5.exe') -PassThru -NoNewWindow `
        -ArgumentList '-S', '127.0.0.1:18999', '-t', $public
    WaitFor 'imagick in the PHP in a terminal' {
        (& curl.exe -s -m 10 'http://127.0.0.1:18999/catalog.php') -eq 'imagick, certificates'
    }
    foreach ($change in 'remove', 'install', 'remove', 'install') { Devid php ext $change 8.5 imagick | Write-Host }
    Stop-Process -Id $terminal.Id
    WaitFor 'the PHP in the terminal to end with its command' { -not (Listening 18999) } 5
    foreach ($name in 'imagick', 'ldap') { Devid php ext remove 8.5 $name | Write-Host }
    WaitFor 'the site without them right after the removal' { (TryPage 'blog.test' '/catalog.php') -eq 'no imagick, none' }
    $left = Get-ChildItem (Join-Path $env:DEVID_HOME 'php-ext\8.5') -Force -ErrorAction SilentlyContinue
    if ($left) { Fail "left in php-ext: $left" }
    Write-Host 'ok: extensions work in the site at once, and go while PHP runs with them'

    Step 'a new site through nginx -s reload'
    Devid link shop --path (Join-Path $work 'sites\shop') | Write-Host
    WaitFor 'shop.test' { (Page 'shop.test') -eq 'shop cgi-fcgi' }
    Write-Host 'ok: nginx reloaded with the new site'

    Step 'Mail from the release, and PHP''s mail()'
    Devid mail on | Write-Host
    WaitFor 'Mailpit running' { (Status).mail.state -eq 'running' } 120
    Set-Content (Join-Path $public 'mail.php') '<?php echo mail("to@example.com", "devid e2e mail", "from php-cgi", "From: e2e@blog.test") ? "sent" : "failed";'
    # Mail on writes devid-mail.ini and restarts php-cgi's pool, which then reads it.
    WaitFor "mail() through Mail's SMTP port" { (TryPage 'blog.test' '/mail.php') -eq 'sent' }
    WaitFor 'the message in the inbox' { ((& $Devid mail list) -join "`n") -match 'devid e2e mail' }
    Devid mail test | Write-Host
    Write-Host "ok: Mailpit from the release runs, and PHP's mail() lands in it"

    Step 'MySQL, MariaDB and PostgreSQL from the database release'
    Set-Content (Join-Path $public 'db.php') @'
<?php
$e = parse_ini_file(__DIR__ . "/{$_GET['e']}.env", false, INI_SCANNER_RAW);
// Laravel's name for MariaDB; PDO reaches it with MySQL's driver.
$driver = $e['DB_CONNECTION'] === 'mariadb' ? 'mysql' : $e['DB_CONNECTION'];
$pdo = new PDO("$driver:host={$e['DB_HOST']};port={$e['DB_PORT']};dbname=e2e", $e['DB_USERNAME'], $e['DB_PASSWORD']);
$pdo->exec('CREATE TABLE IF NOT EXISTS t (n int)');
$pdo->exec('INSERT INTO t VALUES (42)');
echo $e['DB_CONNECTION'], ' ', $pdo->query('SELECT max(n) FROM t')->fetchColumn();
'@
    # The runner's daemon is an administrator's (UAC is off), whose token PostgreSQL refuses: the
    # supervisor starts it with a restricted one, as pg_ctl does.
    foreach ($engine in 'mysql', 'mariadb', 'postgresql') {
        Devid db start $engine | Write-Host
        WaitFor "$engine running" { ((Status).databases | Where-Object engine -eq $engine).state -eq 'running' } 300
        Devid db create $engine e2e | Write-Host
        $driver = if ($engine -eq 'postgresql') { 'pgsql' } else { $engine }
        # Only its KEY=value lines: it also says how to use them.
        Devid db env $engine | Where-Object { $_ -match '^[A-Z_]+=' } | Set-Content (Join-Path $public "$driver.env")
        $page = Page 'blog.test' "/db.php?e=$driver"
        if ($page -ne "$driver 42") { Fail "PHP through PDO to ${engine}: $page" }
    }
    # MySQL and MariaDB side by side: whichever starts second takes the next free port.
    $ports = @((Status).databases | Where-Object engine -in 'mysql', 'mariadb' | ForEach-Object port)
    if ($ports.Count -ne 2 -or $ports[0] -eq $ports[1]) { Fail "MySQL's and MariaDB's ports: $ports" }
    # Its named event stops it cleanly: 60 s would be the supervisor's kill.
    $time = Measure-Command { Devid stop mariadb | Write-Host; WaitFor 'mariadbd to stop' { (Count 'mariadbd') -eq 0 } 70 }
    if ($time.TotalSeconds -gt 30) { Fail "MariaDB took $($time.TotalSeconds) s to stop" }
    Devid start mariadb | Write-Host
    WaitFor 'mariadb running again' { ((Status).databases | Where-Object engine -eq 'mariadb').state -eq 'running' } 120
    Write-Host "ok: MySQL, MariaDB and PostgreSQL from the release run, PostgreSQL under an administrator's daemon, and PHP reaches all three through PDO"

    Step 'Valkey from the database release, next to another server on 6379'
    # The runner's PHP is upstream's, without phpredis, so the page speaks Valkey's protocol itself.
    Set-Content (Join-Path $public 'valkey.php') @'
<?php
$e = parse_ini_file(__DIR__ . '/valkey.env', false, INI_SCANNER_RAW);
$s = fsockopen($e['REDIS_HOST'], (int) $e['REDIS_PORT'], $code, $why, 5) or exit("no connection: $why");
stream_set_timeout($s, 5);
$name = $e['REDIS_PREFIX'] . 'greeting';
if (isset($_GET['set'])) { fwrite($s, "SET $name hello\r\n"); fgets($s); }
fwrite($s, "GET $name\r\n");
fgets($s);
echo $name, '=', trim((string) fgets($s));
'@
    function Valkey { (Status).databases | Where-Object engine -eq 'valkey' }
    $other = [Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback, 6379)
    $other.Start()
    try {
        Devid db start redis | Write-Host
        WaitFor 'valkey running' { (Valkey).state -eq 'running' } 300
        $port = (Valkey).port
        if ($port -eq 6379) { Fail 'Valkey took the port of another server' }
        if (-not $other.Server.IsBound) { Fail 'the other server on 6379 is gone' }
    } finally { $other.Stop() }
    Devid db env valkey blog | Where-Object { $_ -match '^[A-Z_]+=' } | Set-Content (Join-Path $public 'valkey.env')
    $page = Page 'blog.test' '/valkey.php?set=1'
    if ($page -ne 'blog:greeting=hello') { Fail "PHP through the .env lines to Valkey: $page" }
    # A new limit reaches the running server.
    $id = (Valkey).pid
    Devid db memory valkey 256 | Write-Host
    $cli = Join-Path $env:DEVID_HOME "db\valkey-$((Valkey).series)\bin\valkey-cli.exe"
    $limit = @(& $cli -h 127.0.0.1 -p $port config get maxmemory)[-1]
    if ($limit -ne '268435456' -or (Valkey).pid -ne $id) { Fail "Valkey's new limit: $limit, process $((Valkey).pid) after $id" }
    # Its own SHUTDOWN saves and stops it: 60 s would be the supervisor's kill.
    $time = Measure-Command { Devid db stop valkey | Write-Host; WaitFor 'valkey-server to stop' { (Count 'valkey-server') -eq 0 } 70 }
    if ($time.TotalSeconds -gt 30) { Fail "Valkey took $($time.TotalSeconds) s to stop" }
    # Data it cannot read: Devid names the file, and starts it again once that is whole.
    $dump = Join-Path $env:DEVID_HOME "data\valkey-$((Valkey).series)\dump.rdb"
    $whole = [IO.File]::ReadAllBytes($dump)
    [IO.File]::WriteAllBytes($dump, $whole[0..59])
    $out = (& $Devid db start valkey 2>&1) -join "`n"
    if ($LASTEXITCODE -eq 0 -or $out -notmatch 'cannot read its saved data' -or -not $out.Contains($dump)) { Fail "a cut-off dump.rdb: $out" }
    [IO.File]::WriteAllBytes($dump, $whole)
    Devid db start valkey | Write-Host
    WaitFor 'valkey running again' { (Valkey).state -eq 'running' } 60
    $page = Page 'blog.test' '/valkey.php'
    if ($page -ne 'blog:greeting=hello') { Fail "Valkey's data after a stop: $page" }
    # A kill: it comes back with the data, and without the file of a save cut off.
    $half = Join-Path (Split-Path $dump) 'temp-1.rdb'
    Set-Content $half 'half'
    $id = (Valkey).pid
    Stop-Process -Id $id -Force
    WaitFor 'valkey after a kill' { (Valkey).state -eq 'running' -and (Valkey).pid -ne $id } 60
    if ((Page 'blog.test' '/valkey.php') -ne 'blog:greeting=hello') { Fail "Valkey's data after a kill" }
    if (Test-Path $half) { Fail 'the file of a save that was cut off is still there' }
    if (Select-String -Quiet -SimpleMatch 'maxclients has been reduced' (Join-Path $env:DEVID_HOME 'log\valkey.log')) {
        Fail 'Valkey cannot have the connections Devid asks for'
    }
    Write-Host "ok: Valkey from the release runs next to another server on 6379, PHP reaches it, and its data stays"

    Step 'devid new laravel'
    # `devid setup` downloads Composer (windows-setup-e2e.ps1 runs it); this test home has no setup.
    $composer = Join-Path $env:DEVID_HOME 'composer\composer.phar'
    New-Item -ItemType Directory -Force (Split-Path $composer) | Out-Null
    Invoke-WebRequest -UseBasicParsing -Uri 'https://getcomposer.org/download/latest-stable/composer.phar' -OutFile $composer
    $sum = Get-Content (Download 'https://getcomposer.org/download/latest-stable/composer.phar.sha256sum' 'composer.sha256sum') -Raw
    if ((Get-FileHash $composer -Algorithm SHA256).Hash -ne ($sum -split '\s+')[0].ToUpper()) { Fail "composer.phar's SHA-256" }
    Devid new laravel hello --path (Join-Path $work 'sites\hello') | Write-Host
    WaitFor 'hello.test' { (TryPage 'hello.test') -match 'Laravel' } 60
    if ((& curl.exe -s -o NUL -w '%{http_code}' --resolve 'hello.test:8088:127.0.0.1' 'http://hello.test:8088/') -ne '200') {
        Fail "hello.test's welcome page"
    }
    Write-Host 'ok: devid new made a Laravel project with Composer, and nginx serves it'

    Step 'devid new wordpress, on MariaDB'
    # Devid downloads WP-CLI itself here, with Windows' own curl.
    $wordpress = Join-Path $work 'sites\wp'
    Devid new wordpress wp --db mariadb --path $wordpress | Where-Object { $_ -notmatch 'sign in' } | Write-Host
    if (-not (Test-Path (Join-Path $env:DEVID_HOME 'wp-cli\wp-cli.phar'))) { Fail 'WP-CLI is not there' }
    WaitFor 'wp.test' { (TryPage 'wp.test' '/' 'https') -match 'wp-content' } 60
    $port = ((Status).databases | Where-Object engine -eq 'mariadb').port
    if ((Get-Content (Join-Path $wordpress 'wp-config.php') -Raw) -notmatch "127\.0\.0\.1:$port") { Fail "wp-config.php does not name MariaDB's port $port" }
    Write-Host 'ok: devid new downloaded WP-CLI and made a WordPress site on MariaDB'

    Step 'Node.js, Bun and pnpm from their makers, next to the runner''s Node.js'
    # The commands are links to an installed devid, which this test home has no setup for.
    $bin = Join-Path $env:DEVID_HOME 'bin'
    New-Item -ItemType Directory -Force $bin | Out-Null
    Copy-Item $Devid (Join-Path $bin 'devid.exe')
    function NodeList { (& $Devid node list --json) -join "`n" | ConvertFrom-Json }
    function Installed([string]$name) { ((NodeList).installed | Where-Object { $_.series -eq $name -or $_.tool -eq $name }).version }
    # One of Devid's commands, run in a folder outside every project.
    $outside = Join-Path $work 'outside'
    New-Item -ItemType Directory -Force $outside | Out-Null
    function Run([string]$name) {
        Push-Location $outside
        try { $out = (& (Join-Path $bin $name) @args) -join "`n" } finally { Pop-Location }
        if ($LASTEXITCODE -ne 0) { Fail "$name $($args -join ' ') exited $LASTEXITCODE`: $out" }
        $out.Trim()
    }
    function Want([string]$what, [string]$expected, [string]$got) {
        if ($got -ne $expected) { Fail "$what`: expected '$expected', got '$got'" }
        Write-Host "ok: $what`: $got"
    }
    $own = (NodeList).own | Where-Object { $_.tool -eq 'node' -and $_.on_path }
    if (-not $own) { Fail "the runner's own Node.js was not found: $((& $Devid node) -join "`n")" }
    Devid node | Write-Host
    Devid node install 24 --yes | Write-Host
    Want 'whose Node.js is the default' 'own' (NodeList).default
    if (Test-Path (Join-Path $bin 'node.exe')) { Fail 'node.exe is linked though the runner''s own is the default' }
    $n24 = Installed '24'
    Want 'node24' "v$n24" (Run 'node24.exe' -v)
    Devid node use 24 --yes | Write-Host
    Want 'node' "v$n24" (Run 'node.exe' -v)
    $npm = Run 'npm.exe' -v
    Want 'npm.cmd, as programs start it' $npm (Run 'npm.cmd' -v)
    # A folder that the user names wins over Devid's, and GitHub's runner names one too.
    $env:npm_config_prefix = Join-Path $work 'prefix'
    Want 'npm''s folder for global packages, where the user names one' $env:npm_config_prefix (Run 'npm.exe' prefix -g)
    Remove-Item Env:npm_config_prefix
    Want 'npm''s folder for global packages' (Join-Path $env:DEVID_HOME 'node\global\24') (Run 'npm.exe' prefix -g)
    Want 'yarn through Corepack' '1.22.22' (Run 'yarn.exe' --version)
    Run 'npm.exe' install -g --no-fund --no-audit cowsay@1.6.0 | Write-Host
    if ((Run 'cowsay.exe' 'devid says "hi" & more') -notmatch 'devid says "hi" & more') { Fail 'cowsay''s arguments' }
    Run 'npm.exe' uninstall -g cowsay | Write-Host
    if (Test-Path (Join-Path $bin 'cowsay.exe')) { Fail 'cowsay is still a command' }
    Write-Host 'ok: a global package''s command came, took its arguments whole, and went'
    foreach ($tool in 'bun', 'pnpm') {
        Devid $tool install --yes | Write-Host
        Devid $tool use devid --yes | Write-Host
        Want $tool (Installed $tool) (Run "$tool.exe" --version)
    }
    # Windows does not replace a running program: the update sets its files aside.
    $running = Start-Process -FilePath (Join-Path $bin 'node24.exe') -PassThru -NoNewWindow -ArgumentList '-e', '"setInterval(()=>{},1000)"'
    WaitFor 'a running node24' { (Get-Process node -ErrorAction SilentlyContinue).Path -like "$env:DEVID_HOME*" }
    Set-Content (Join-Path $env:DEVID_HOME 'node\24\.devid-version') '24.0.0'
    Devid update | Write-Host
    Want 'node after an update while it runs' "v$n24" (Run 'node.exe' -v)
    if ($running.HasExited) { Fail 'the update ended a running node24' }
    if (((& $Devid node remove 24 2>&1) -join "`n") -notmatch 'runs now') { Fail 'node 24 was removed while it runs' }
    Stop-Process -Id $running.Id
    WaitFor 'node24 to end' { -not ((Get-Process node -ErrorAction SilentlyContinue).Path -like "$env:DEVID_HOME*") }
    Devid node remove 24 | Write-Host
    foreach ($tool in 'bun', 'pnpm') { Devid $tool remove | Write-Host }
    Want 'what is left in bin' 'devid.exe' ((Get-ChildItem $bin | Where-Object Name -notlike '*.old*').Name -join ' ')
    Want 'whose Node.js is the default again' 'own' (NodeList).default

    Step 'devid new ghost, on SQLite and on MySQL'
    foreach ($db in 'sqlite', 'mysql') {
        $site = "ghost-$db"
        $folder = Join-Path $work "sites\$site"
        $watch = [Diagnostics.Stopwatch]::StartNew()
        Devid new ghost $site --db $db --yes --path $folder | Where-Object { $_ -notmatch 'password' } | Write-Host
        $made = [int]$watch.Elapsed.TotalSeconds
        $client = if ($db -eq 'mysql') { 'mysql' } else { 'sqlite3' }
        $config = Get-Content (Join-Path $folder 'config.development.json') -Raw | ConvertFrom-Json
        if ($config.database.client -ne $client) { Fail "$site is on $($config.database.client)" }
        $watch.Restart()
        do {
            $page = TryPage "$site.test" '/' 'https'
            if ($page -match 'be right back') { Fail "$site.test showed Ghost's own page for its start" }
            if ($watch.Elapsed.TotalSeconds -gt 240) { Fail "$site.test after 240 s: $page" }
        } until ($page -match 'name="generator" content="Ghost ')
        $first = $watch.Elapsed.TotalSeconds.ToString('0.0')
        if ((Page "$site.test" '/ghost/' 'https') -notmatch 'name="application-name" content="Ghost"') { Fail "$site.test/ghost/" }
        Devid cmd stop $site dev | Write-Host
        $watch.Restart()
        if ((Page "$site.test" '/' 'https') -notmatch 'content="Ghost ') { Fail "$site.test did not start again" }
        Write-Host "ok: $site made in $made s, its first page after $first s, and after $($watch.Elapsed.TotalSeconds.ToString('0.0')) s on its second start"
        Devid cmd stop $site dev | Write-Host
    }

    Step 'the elevated step: the NRPT rule, the CA and the shutdown service'
    Devid helper install | Write-Host
    $status = (& $Devid helper status) -join "`n"
    if ($status -notmatch 'ok\s+NRPT rule' -or $status -notmatch 'ok\s+CA trusted' -or $status -notmatch 'ok\s+shutdown service') {
        Fail "helper status: $status"
    }
    foreach ($name in 'blog.test', 'acme.blog.test') {
        $answer = Resolve-DnsName -Name $name -Type A -ErrorAction SilentlyContinue | Where-Object IPAddress
        if (@($answer).IPAddress -ne '127.0.0.1') { Fail "$name through the NRPT rule: $($answer | Out-String)" }
    }
    $other = Resolve-DnsName -Name 'github.com' -Type A | Where-Object IPAddress | Select-Object -First 1
    if (-not $other -or $other.IPAddress -like '127.*') { Fail "github.com kept its own route: $($other | Out-String)" }
    # Windows' own curl.exe, not Git's: no -k and no --ssl-no-revoke, so Schannel checks the chain to
    # the machine's Root store and asks the daemon's CRL on 127.0.0.1:9081, which the leaf names.
    $schannel = Join-Path $env:SystemRoot 'System32\curl.exe'
    $page = (& $schannel -s -S -m 30 'https://blog.test:8443/' 2>&1) -join "`n"
    if ($LASTEXITCODE -ne 0 -or $page -notmatch '^devid e2e: PHP 8\.5') { Fail "https://blog.test:8443/ by name: $page" }
    $doctor = (& $Devid doctor 2>&1) -join "`n"
    if ($doctor -notmatch 'ok\s+Windows sends \.test lookups to Devid''s DNS') { Fail "doctor's NRPT check: $doctor" }
    if ($doctor -notmatch 'ok\s+port 53 \(DNS\) is free for Devid') {
        Get-NetUDPEndpoint -LocalPort 53 -ErrorAction SilentlyContinue | Format-Table LocalAddress, LocalPort, OwningProcess | Out-String | Write-Host
        Fail "doctor's port 53 check: $doctor"
    }
    Write-Host 'ok: .test resolves through the NRPT rule, and curl.exe trusts the site with its CRL'

    Step 'the elevated step undone'
    Devid helper uninstall | Write-Host
    if (Get-DnsClientNrptRule | Where-Object Comment -eq 'Devid') { Fail 'the NRPT rule is still there' }
    if (Get-ChildItem Cert:\LocalMachine\Root | Where-Object Subject -like '*CN=Devid Local CA*') { Fail 'the CA is still trusted' }
    if (Get-Service | Where-Object Name -eq 'DevidShutdown') { Fail 'the shutdown service is still there' }
    if (Test-Path (Join-Path $env:ProgramFiles 'Devid')) { Fail 'the shutdown service''s folder is still there' }
    if (Resolve-DnsName -Name 'blog.test' -Type A -ErrorAction SilentlyContinue | Where-Object IPAddress) {
        Fail 'blog.test still resolves'
    }
    Write-Host 'ok: the rule, the CA and the shutdown service are gone'

    Step 'a dev server on demand, through the wake port'
    $app = Join-Path $work 'sites\app'
    New-Item -ItemType Directory -Force $app | Out-Null
    Set-Content (Join-Path $app 'server.js') "require('http').createServer((q, s) => s.end('node on demand')).listen(process.env.PORT, '127.0.0.1');"
    Set-Content (Join-Path $app 'package.json') '{"name": "app", "scripts": {"dev": "node server.js"}}'
    Devid link app --path $app | Write-Host
    Devid app set app --preset node --upstream 3456 | Write-Host
    # nginx refused its config for a Vite site with a name of 6 characters or more (32-byte hash buckets).
    $long = 'a-name-that-has-32-characters-in'
    Devid link $long --path $app | Write-Host
    Devid app set $long --preset vite --upstream 3456 | Write-Host
    if (-not (Select-String -Quiet -SimpleMatch "https://$long.test" (Join-Path $env:DEVID_HOME 'nginx\conf\nginx.conf'))) {
        Fail "nginx does not serve $long.test"
    }
    Devid unlink $long | Write-Host
    Write-Host 'ok: nginx takes a Vite site with a long name'
    # Quoted: PowerShell takes a bare -- as the end of its own parameters and drops it.
    Devid cmd add app dev '--' node server.js | Write-Host
    Devid cmd on-demand app dev | Write-Host
    # Each of those commands reloads nginx, and until the last reload is done, a worker with an
    # earlier config answers: "No Devid site", or "Nothing answers" while app.test is not on
    # demand yet. Its config on demand wakes the dev server instead, so the first answer of
    # another kind must come from it.
    WaitFor 'app.test on demand in nginx' {
        $script:page = TryPage 'app.test'
        $script:page -notmatch '(?s)^(No Devid site.*|Nothing answers.*)?$'
    } 60
    if ($script:page -ne 'node on demand') { Fail "app.test's first request through nginx: $($script:page)" }
    Write-Host "ok: the first request woke the site's dev server through 127.0.0.1:9080"
    if (-not ((Devid cmd app) -match 'on demand: running')) { Fail "dev is not running on demand: $(Devid cmd app)" }
    $log = Join-Path $env:DEVID_HOME 'log\app-app-dev.log'
    if (-not (Select-String -Quiet -SimpleMatch 'started by a request to app.test' $log)) { Fail "dev's log does not say a request started it" }
    Write-Host 'ok: status and log say a request started it'

    Step 'an idle dev server stops, and the next request wakes it'
    # The idle check runs every 30 s and finds no open connection in the TCP table of the command's
    # job, so with --idle 1 the dev server stops 60 to 90 s after the last request.
    Devid cmd on-demand app dev --idle 1 | Write-Host
    WaitFor 'app.test with the new config' { (TryPage 'app.test') -eq 'node on demand' } 60
    WaitFor 'the idle dev server to stop' { -not (Listening 3456) } 150
    if (-not ((Devid cmd app) -match 'on demand: sleeping')) { Fail "dev is not sleeping: $(Devid cmd app)" }
    if ((Page 'app.test') -ne 'node on demand') { Fail 'the request after the idle stop did not wake it' }
    Write-Host 'ok: it stopped once idle and woke again'

    # A browser's page load (Accept: text/html): the body, then the status code on the last line.
    function BrowserPage([string]$site) {
        $body = & curl.exe -s -k -m 30 -H 'Accept: text/html' -w "`n%{http_code}" --resolve "${site}:8088:127.0.0.1" "http://${site}:8088/"
        ($body -join "`n")
    }

    Step 'the Starting page, and the page of a command that exits'
    Set-Content (Join-Path $app 'slow.js') @'
console.log('e2e-compiling');
setTimeout(() => require('http').createServer((q, s) => s.end('node slow')).listen(process.env.PORT, '127.0.0.1'), 8000);
'@
    Set-Content (Join-Path $app 'broken.js') "console.log('e2e-broken'); process.exit(3);"
    Devid cmd add app slow '--' node slow.js | Write-Host
    Devid cmd add app broken '--' node broken.js | Write-Host
    Devid cmd stop app dev | Write-Host
    WaitFor 'the dev server to stop' { -not (Listening 3456) }
    Devid cmd on-demand app slow | Write-Host
    # nginx's config stays the same (the same upstream, on demand): the daemon picks the command.
    $page = BrowserPage 'app.test'
    if ($page -notmatch '(?s)<title>Starting app\.test.*e2e-compiling.*\n503$') { Fail "no Starting page: $page" }
    WaitFor 'the slow command to answer' { (TryPage 'app.test') -eq 'node slow' } 60
    Devid cmd stop app slow | Write-Host
    WaitFor 'the slow command to stop' { -not (Listening 3456) }
    Devid cmd on-demand app broken | Write-Host
    WaitFor 'the failure page' { (BrowserPage 'app.test') -match '\n500$' } 60
    $page = BrowserPage 'app.test'
    if ($page -notmatch '(?s)exited with code 3.*e2e-broken.*\n500$') { Fail "no failure page: $page" }
    Write-Host 'ok: a slow start gets the Starting page, and a command that exits gets its exit code and log'
    Devid cmd on-demand app dev --idle 10 | Write-Host
    WaitFor 'app.test on dev again' { (TryPage 'app.test') -eq 'node on demand' } 60

    Step 'Caddy'
    Devid server install caddy --from $caddy | Write-Host
    Devid server use caddy | Write-Host
    WaitFor 'Caddy running' { (Status).server -eq 'caddy' -and (Status).server_status -eq 'running' }
    WaitFor 'nginx stopped' { (Count 'nginx') -eq 0 }
    # Caddy counts as running once it starts, a moment before it listens.
    WaitFor 'blog.test through Caddy' { (TryPage 'blog.test') -match '^devid e2e' }
    foreach ($scheme in 'http', 'https') {
        $page = Page 'blog.test' '/' $scheme
        if ($page -notmatch '^devid e2e: PHP 8\.5\.\d+ cgi-fcgi$') { Fail "blog.test through Caddy over ${scheme}: $page" }
    }
    if ((Page 'shop.test' '/' 'https') -ne 'shop cgi-fcgi') { Fail 'shop.test through Caddy' }
    Write-Host 'ok: PHP answers through Caddy'
    Devid cmd stop app dev | Write-Host
    WaitFor 'the dev server to stop' { -not (Listening 3456) }
    $page = Page 'app.test'
    if ($page -ne 'node on demand') { Fail "app.test's first request through Caddy: $page" }
    Write-Host 'ok: Caddy woke it too'

    Step 'the daemon stops, and everything with it'
    Devid daemon stop | Write-Host
    if (-not $daemon.WaitForExit(30000)) { Fail 'the daemon did not exit' }
    WaitFor 'its children to end' { (Count 'php-cgi') + (Count 'caddy') + (Count 'nginx') + (Count 'mailpit') + (Count 'mysqld') + (Count 'mariadbd') + (Count 'postgres') + (Count 'valkey-server') -eq 0 } 30
    Write-Host 'ok: no php-cgi, nginx, Caddy, Mailpit, MySQL, MariaDB, PostgreSQL or Valkey left'

    Step 'sign-out stops the daemon before Windows ends it'
    $daemon = Start-Process -FilePath $Devid -ArgumentList 'daemon', 'run' -PassThru -NoNewWindow `
        -RedirectStandardOutput (Join-Path $work 'daemon2.out') -RedirectStandardError (Join-Path $work 'daemon2.err')
    WaitFor 'the daemon' { & $Devid status *> $null; $LASTEXITCODE -eq 0 }
    WaitFor 'Caddy running' { (Status).server_status -eq 'running' }
    # The databases that were on start again with the daemon; at sign-out they flush and stop.
    foreach ($engine in 'mysql', 'mariadb', 'postgresql', 'valkey') {
        WaitFor "$engine running" { ((Status).databases | Where-Object engine -eq $engine).state -eq 'running' } 120
    }
    WaitFor "Valkey's data after the daemon restarted" { (TryPage 'blog.test' '/valkey.php') -eq 'blog:greeting=hello' }
    WaitFor 'its window' { [SessionEnd]::Find($daemon.Id) -ne [IntPtr]::Zero }
    $window = [SessionEnd]::Find($daemon.Id)
    if ([SessionEnd]::Send($window) -lt 0) { Fail 'the daemon refused the sign-out' }
    # WM_ENDSESSION has returned, so Windows would end the daemon now: the stop must be done.
    $left = (Count 'php-cgi') + (Count 'caddy') + (Count 'mailpit') + (Count 'mysqld') + (Count 'mariadbd') + (Count 'postgres') + (Count 'valkey-server')
    if ($left -ne 0) { Fail "$left php-cgi, Caddy, Mailpit or database processes still running when WM_ENDSESSION returned" }
    if (-not $daemon.WaitForExit(10000)) { Fail 'the daemon did not exit after the sign-out' }
    if (-not (Select-String -Quiet -Path (Join-Path $work 'daemon2.err') -Pattern 'received signal 15; stopping')) {
        Fail "the daemon's log does not say it stopped"
    }
    Write-Host 'ok: sign-out stopped the daemon, its servers and its databases first'
    Write-Host 'windows-e2e: all checks passed'
} catch {
    Write-Host $_
    foreach ($log in @((Join-Path $work 'daemon.out'), (Join-Path $work 'daemon.err'), (Join-Path $work 'daemon2.err')) + @(Get-ChildItem (Join-Path $env:DEVID_HOME 'log') -ErrorAction SilentlyContinue | ForEach-Object FullName)) {
        if (Test-Path $log) { Write-Host "--- $log"; Get-Content $log -Tail 40 | Write-Host }
    }
    exit 1
} finally {
    if ($daemon -and -not $daemon.HasExited) { $daemon.Kill($true) }
}
