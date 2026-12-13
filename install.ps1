# Devid installer for Windows (D-066): fetches devid.exe for this PC and hands over to `devid setup`,
# as install.sh does on macOS and Linux (D-014, D-057). It needs no administrator: `devid setup`
# lists its system changes first and asks Windows for them once (UAC).
# Runs in Windows PowerShell 5.1 and in PowerShell 7.
#
#   irm https://github.com/hadziqmtqn/devid-binaries/releases/download/devid-latest/install.ps1 | iex
#   & ([scriptblock]::Create((irm <same URL>))) --php 8.3 --server caddy   pass options to `devid setup`
#   $env:DEVID_VERSION = '0.25.0'   a specific release
#   $env:DEVID_NO_SETUP = '1'       install devid.exe only
#
# Piped to iex it runs in the caller's session, so it never calls `exit`, which would close the
# window, and keeps its variables inside the script block.
& {
    $ErrorActionPreference = 'Stop'
    # Windows PowerShell 5.1 draws a progress bar for every block it downloads, which is slow.
    $ProgressPreference = 'SilentlyContinue'

    function Say([string]$text) { Write-Host "devid: $text" }

    # Binaries live in the devid-binaries repo (D-016); the source is in hadziqmtqn/devid (D-043).
    $repo = 'hadziqmtqn/devid-binaries'
    $base = if ($env:DEVID_RELEASE_BASE) { $env:DEVID_RELEASE_BASE } else { "https://github.com/$repo/releases/download" }
    $version = if ($env:DEVID_VERSION) { $env:DEVID_VERSION } else { 'latest' }
    $home_dir = if ($env:DEVID_HOME) { $env:DEVID_HOME } else { Join-Path $env:USERPROFILE '.devid' }
    $bin = Join-Path $home_dir 'bin'

    if ($PSVersionTable.PSEdition -eq 'Core' -and -not $IsWindows) {
        throw 'devid: this installer is for Windows; on macOS and Linux, use install.sh'
    }
    # A 32-bit PowerShell on 64-bit Windows names the PC's processor in PROCESSOR_ARCHITEW6432.
    $arch = if ($env:PROCESSOR_ARCHITEW6432) { $env:PROCESSOR_ARCHITEW6432 } else { $env:PROCESSOR_ARCHITECTURE }
    if ($arch -ne 'AMD64') { throw "devid: Devid on Windows runs on x64 only for now; this PC is $arch" }

    $asset = 'devid-windows-x86_64.exe'
    $tag = if ($version -eq 'latest') { 'devid-latest' } else { 'devid-v' + ($version -replace '^v', '') }

    # Windows PowerShell 5.1 may still offer TLS 1.0 first, which GitHub refuses.
    if ($PSVersionTable.PSEdition -ne 'Core') {
        [Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
    }
    # https, or file: for a release on disk (the tests). PowerShell 7 cannot fetch file: URLs.
    function Fetch([string]$url, [string]$to) {
        $uri = [Uri]$url
        if ($uri.Scheme -eq 'file') { Copy-Item -LiteralPath $uri.LocalPath -Destination $to }
        elseif ($uri.Scheme -eq 'https') { Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $to }
        else { throw "devid: refusing ${url}: only https" }
    }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) ("devid-install-" + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        Say "downloading $asset ($tag)"
        $exe = Join-Path $tmp $asset
        try { Fetch "$base/$tag/$asset" $exe }
        catch { throw "devid: no $asset in release $tag (releases before 0.25.0 have no Windows build): $_" }
        $sums = Join-Path $tmp 'checksums.txt'
        try { Fetch "$base/$tag/checksums.txt" $sums } catch { throw "devid: checksums.txt missing: $_" }

        # sha256sum's lines: "<hash>  <name>", or "<hash> *<name>".
        $expected = Get-Content -LiteralPath $sums | ForEach-Object {
            $hash, $name = $_ -split '\s+', 2
            if ($name -eq $asset -or $name -eq "*$asset") { $hash }
        } | Select-Object -First 1
        if (-not $expected) { throw "devid: no checksum listed for $asset" }
        $actual = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash
        if ($actual -ne $expected) { throw "devid: checksum mismatch for $asset" }

        New-Item -ItemType Directory -Force -Path $bin | Out-Null
        $target = Join-Path $bin 'devid.exe'
        # Windows cannot replace a program while it runs, as an older daemon does, but it can rename
        # it: the same names as `devid setup` uses, which deletes them once nothing runs them.
        if (Test-Path -LiteralPath $target) {
            try { Remove-Item -LiteralPath $target -Force }
            catch {
                $aside = $null
                foreach ($n in 0..99) {
                    $name = if ($n -eq 0) { "$target.old" } else { "$target.old-$n" }
                    if (Test-Path -LiteralPath $name) {
                        try { Remove-Item -LiteralPath $name -Force } catch { continue }
                    }
                    $aside = $name
                    break
                }
                if (-not $aside) { throw "devid: $target is in use, and so are its 100 earlier copies" }
                Move-Item -LiteralPath $target -Destination $aside
            }
        }
        Move-Item -LiteralPath $exe -Destination $target
        $installed = (& $target --version) -join ' '
        if ($LASTEXITCODE -ne 0) { throw "devid: $target does not run (exit code $LASTEXITCODE)" }
        Say "installed $target ($installed)"
    } finally {
        Remove-Item -LiteralPath $tmp -Recurse -Force -ErrorAction SilentlyContinue
    }

    if ($env:DEVID_NO_SETUP) {
        Say "skipping setup; run '$target setup' when ready"
        return
    }
    & $target setup @args
    if ($LASTEXITCODE -ne 0) { throw "devid: setup failed (exit code $LASTEXITCODE)" }
    # Setup adds devid's folder to the user's Path for new terminals; this one gets it too.
    if (($env:Path -split ';') -notcontains $bin) { $env:Path = "$bin;$env:Path" }
} @args
