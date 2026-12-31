//! PHP versions under `~/.devid/php/<ver>/`: install, list, and the files php-fpm runs with (D-008, D-009).
//! On Windows (D-066) the version's folder holds the PHP project's build as it is, and php-cgi
//! serves the web server through Devid's own pool (`phpcgi`), since Windows has no php-fpm.

use crate::{paths::Paths, supervisor::Spec};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

/// D-009 and D-062: the only versions Devid manages.
pub const SUPPORTED: [&str; 4] = ["8.3", "8.4", "8.5", "8.6"];

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

pub fn check_supported(version: &str) -> io::Result<()> {
    if SUPPORTED.contains(&version) {
        Ok(())
    } else {
        Err(err(format!("PHP {version} is not supported; choose one of {}", SUPPORTED.join(", "))))
    }
}

/// "8.4" -> "84", used in socket, pid and log file names.
pub fn tag(version: &str) -> String {
    version.replace('.', "")
}

pub fn dir(paths: &Paths, version: &str) -> PathBuf {
    paths.home.join("php").join(version)
}

/// The command-line PHP: `bin/php`, or on Windows `php.exe` at the top of the version's folder,
/// beside the DLLs it loads.
pub fn cli_bin(paths: &Paths, version: &str) -> PathBuf {
    match cfg!(windows) {
        true => dir(paths, version).join("php.exe"),
        false => dir(paths, version).join("bin/php"),
    }
}

/// What serves the version's PHP to the web server: php-fpm, or on Windows php-cgi, which Devid's
/// pool starts on demand (`phpcgi`).
pub fn server_bin(paths: &Paths, version: &str) -> PathBuf {
    match cfg!(windows) {
        true => dir(paths, version).join("php-cgi.exe"),
        false => dir(paths, version).join("bin/php-fpm"),
    }
}

/// A shipped extension's file (D-008): `modules/<ext>.so`, or `modules\php_<ext>.dll` on Windows.
pub fn module(paths: &Paths, version: &str, ext: &str) -> PathBuf {
    match cfg!(windows) {
        true => dir(paths, version).join("modules").join(format!("php_{ext}.dll")),
        false => dir(paths, version).join("modules").join(format!("{ext}.so")),
    }
}

/// Where the web server reaches a version's PHP.
#[derive(Debug, Clone, PartialEq)]
pub enum FastCgi {
    /// php-fpm's socket.
    Socket(PathBuf),
    /// The pool's port on 127.0.0.1 on Windows, whose nginx has no Unix sockets.
    Port(u16),
}

pub fn fastcgi(paths: &Paths, version: &str) -> FastCgi {
    match cfg!(windows) {
        true => FastCgi::Port(port(version)),
        false => FastCgi::Socket(socket(paths, version)),
    }
}

/// The pool's port on Windows: 9083 for PHP 8.3, up to 9086 for 8.6 (`ports::own_port`).
pub fn port(version: &str) -> u16 {
    crate::ports::own_port(tag(version).parse::<u16>().unwrap_or(0))
}

pub fn etc(paths: &Paths, version: &str) -> PathBuf {
    dir(paths, version).join("etc")
}

/// php-fpm's socket. On Windows the pool writes its address here once it listens, as the sign
/// that it is ready.
pub fn socket(paths: &Paths, version: &str) -> PathBuf {
    paths.run_dir().join(format!("php{}.sock", tag(version)))
}

pub fn pid_file(paths: &Paths, version: &str) -> PathBuf {
    paths.run_dir().join(format!("php{}-fpm.pid", tag(version)))
}

/// Installed versions, sorted, newest last.
pub fn installed(paths: &Paths) -> Vec<String> {
    let mut found: Vec<String> =
        SUPPORTED.iter().filter(|v| server_bin(paths, v).is_file()).map(|v| v.to_string()).collect();
    found.sort();
    found
}

/// The programs a build folder must hold: the command-line PHP, and php-fpm or on Windows php-cgi.
const BUILD_PROGRAMS: [&str; 2] = match cfg!(windows) {
    true => ["php.exe", "php-cgi.exe"],
    false => ["php", "php-fpm"],
};

/// Install a version from a build folder: from a release archive, or spike/php/out/<ver>.
/// - **macOS and Linux:** `php`, `php-fpm` and `modules/*.so`.
/// - **Windows:** the whole folder, since `php.exe` and `php-cgi.exe` load `php8.dll`, the
///   libraries beside them and `ext\*.dll` (D-066).
pub fn install(paths: &Paths, version: &str, from: &Path) -> io::Result<()> {
    check_supported(version)?;
    for bin in BUILD_PROGRAMS {
        if !from.join(bin).is_file() {
            return Err(err(format!("{} not found", from.join(bin).display())));
        }
    }
    let reported = php_version(&from.join(BUILD_PROGRAMS[0]))?;
    if reported != version {
        return Err(err(format!("{} is PHP {reported}, not {version}", from.display())));
    }

    // Copy into a temp dir and rename, so a failed copy never leaves a half-installed version.
    let target = dir(paths, version);
    let tmp = paths.home.join("php").join(format!(".install-{version}"));
    let _ = fs::remove_dir_all(&tmp);
    if cfg!(windows) {
        copy_dir(from, &tmp)?;
        let _ = fs::remove_dir_all(tmp.join("etc"));
    } else {
        fs::create_dir_all(tmp.join("bin"))?;
        fs::create_dir_all(tmp.join("modules"))?;
        for bin in BUILD_PROGRAMS {
            fs::copy(from.join(bin), tmp.join("bin").join(bin))?;
        }
        if let Ok(entries) = fs::read_dir(from.join("modules")) {
            for entry in entries.flatten() {
                if entry.path().extension().is_some_and(|e| e == "so") {
                    fs::copy(entry.path(), tmp.join("modules").join(entry.file_name()))?;
                }
            }
        }
    }
    // Keep the owner's edited ini files across a reinstall.
    if target.join("etc").is_dir() {
        copy_dir(&target.join("etc"), &tmp.join("etc"))?;
    }
    if target.exists() {
        fs::remove_dir_all(&target)?;
    }
    fs::rename(&tmp, &target)?;
    write_config(paths, version)
}

/// `php -r` reports "major.minor" of a binary, ignoring any ini.
fn php_version(php: &Path) -> io::Result<String> {
    let mut cmd = Command::new(php);
    crate::sys::no_console(&mut cmd);
    let out = cmd.args(["-n", "-r", "echo PHP_MAJOR_VERSION.'.'.PHP_MINOR_VERSION;"]).output()?;
    if !out.status.success() {
        return Err(err(format!("{} -r failed: {}", php.display(), failure(&out))));
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Why a program failed: what it wrote to stderr, or else how it ended. On Windows a program whose
/// DLLs are missing ends before it can write anything, with the loader's STATUS_DLL_NOT_FOUND.
fn failure(out: &std::process::Output) -> String {
    let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
    match out.status.code().map(|c| c as u32) {
        _ if !stderr.is_empty() => stderr,
        Some(0xC000_0135) => "a DLL it needs is missing (0xC0000135); PHP needs the Visual C++ runtime".to_string(),
        _ => out.status.to_string(),
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), dest)?;
        }
    }
    Ok(())
}

/// Write php.ini (only if missing; it is the owner's to edit) and php-fpm.conf (always; Devid owns it).
pub fn write_config(paths: &Paths, version: &str) -> io::Result<()> {
    let etc = etc(paths, version);
    fs::create_dir_all(etc.join("conf.d"))?;
    fs::create_dir_all(paths.run_dir())?;
    fs::create_dir_all(paths.log_dir())?;

    let ini = etc.join("php.ini");
    if !ini.exists() {
        let ca = crate::ca::cacert(paths);
        // nginx gives a request 60 s too.
        let time = match cfg!(windows) {
            true => {
                "; PHP's own limit is 30 s. On Windows it counts waiting too, and Microsoft Defender's scans\n\
                 ; can make a project's first page take longer than that.\n\
                 max_execution_time = 60\n"
            }
            false => "",
        };
        fs::write(
            &ini,
            format!(
                "; Devid base php.ini for PHP {version}. Edit freely; Devid never overwrites this file.\n\
                 memory_limit = 512M\n\
                 {time}\
                 upload_max_filesize = 64M\n\
                 post_max_size = 64M\n\
                 display_errors = On\n\
                 error_reporting = E_ALL\n\
                 opcache.enable = 1\n\
                 ; JIT off (D-008). `off` would parse as an empty boolean, so use `disable` plus a zero buffer.\n\
                 opcache.jit = disable\n\
                 opcache.jit_buffer_size = 0\n\
                 opcache.validate_timestamps = 1\n\
                 opcache.revalidate_freq = 0\n\
                 openssl.cafile = {ca}\n\
                 curl.cainfo = {ca}\n",
                ca = ini_path(&ca)
            ),
        )?;
    }
    if cfg!(windows) {
        return write_windows_ini(paths, version);
    }

    let t = tag(version);
    // php-fpm starts workers with a cleared environment, so catalog extensions that need a variable
    // (imagick: MAGICK_CONFIGURE_PATH) get it through the pool.
    let env: String =
        crate::phpext::env(paths, version).iter().map(|(k, v)| format!("env[{k}] = \"{}\"\n", v.display())).collect();
    fs::write(
        etc.join("php-fpm.conf"),
        format!(
            "; Generated by Devid; changes are overwritten.\n\
             [global]\n\
             pid = {pid}\n\
             error_log = {log}\n\
             daemonize = no\n\
             \n\
             [devid-{t}]\n\
             listen = {sock}\n\
             listen.mode = 0600\n\
             pm = ondemand\n\
             pm.max_children = 4\n\
             pm.process_idle_timeout = 10s\n\
             catch_workers_output = yes\n\
             {env}",
            pid = pid_file(paths, version).display(),
            log = paths.log_dir().join(format!("php{t}-fpm.log")).display(),
            sock = socket(paths, version).display(),
        ),
    )
}

/// A path as an ini value: as it is on Unix (Devid's own paths need no quotes there), and on
/// Windows quoted with forward slashes, which PHP reads there too, so that no `\\` or `$` in it
/// means anything to the ini parser.
pub(crate) fn ini_path(path: &Path) -> String {
    match cfg!(windows) {
        true => format!("\"{}\"", path.display().to_string().replace('\\', "/")),
        false => path.display().to_string(),
    }
}

/// Devid's extensions, which the macOS and Linux builds have built in (devid-binaries'
/// build-php.sh, less pcntl and posix). Windows' PHP loads most of them from DLLs in `ext`
/// (devid-binaries' windows-runtime.py checks that each one loads); one without a DLL is built in.
/// mbstring comes before exif, which uses it.
const WINDOWS_EXTENSIONS: [&str; 34] = [
    "bcmath",
    "ctype",
    "curl",
    "dom",
    "mbstring",
    "exif",
    "fileinfo",
    "filter",
    "gd",
    "iconv",
    "intl",
    "mysqli",
    "opcache",
    "openssl",
    "pdo",
    "pdo_mysql",
    "pdo_pgsql",
    "pdo_sqlite",
    "pgsql",
    "phar",
    "readline",
    "redis",
    "session",
    "simplexml",
    "soap",
    "sockets",
    "sodium",
    "sqlite3",
    "tokenizer",
    "xml",
    "xmlreader",
    "xmlwriter",
    "zip",
    "zlib",
];

/// The extensions above that `version`'s build has as DLLs; none elsewhere, where builds have no
/// `ext` folder.
fn windows_dlls(paths: &Paths, version: &str) -> Vec<&'static str> {
    let ext = dir(paths, version).join("ext");
    WINDOWS_EXTENSIONS.into_iter().filter(|name| ext.join(format!("php_{name}.dll")).is_file()).collect()
}

/// The extensions every site of `version` has, for `devid php ext list`: what `php -n -m` lists
/// (`listed`) and, on Windows, what devid-windows.ini loads from DLLs, which `-n` leaves out.
pub fn bundled(paths: &Paths, version: &str, listed: Vec<String>) -> Vec<String> {
    let mut all = listed;
    for name in windows_dlls(paths, version) {
        let name = if name == "opcache" { "Zend OPcache" } else { name };
        if !all.iter().any(|n| n.eq_ignore_ascii_case(name)) {
            all.push(name.to_string());
        }
    }
    all.sort_by_key(|n| n.to_lowercase()); // as PHP lists them
    all
}

/// Windows (D-066): `conf.d/devid-windows.ini`, which Devid owns, turns on the extensions above
/// that the build has as DLLs, so php.ini stays the owner's.
fn write_windows_ini(paths: &Paths, version: &str) -> io::Result<()> {
    let ext = dir(paths, version).join("ext");
    let lines: String = windows_dlls(paths, version)
        .into_iter()
        .map(|name| match name {
            "opcache" => "zend_extension=opcache\n".to_string(),
            _ => format!("extension={name}\n"),
        })
        .collect();
    fs::write(
        etc(paths, version).join("conf.d").join("devid-windows.ini"),
        format!(
            "; Generated by Devid; changes are overwritten. Windows' PHP loads these extensions from\n\
             ; DLLs; the rest of Devid's are built in.\n\
             extension_dir = {ext}\n\
             ; php-cgi answers FastCGI from nginx and Caddy, which pass SCRIPT_FILENAME.\n\
             cgi.force_redirect = 0\n\
             {lines}",
            ext = ini_path(&ext),
        ),
    )
}

/// The environment php-fpm, php-cgi and the command-line PHP run with. D-008: never fall back to
/// compiled-in ini paths. On Windows, catalog extensions that bring DLLs of their own put their
/// folders before this process's PATH (`phpext::dll_dirs`).
pub fn env(paths: &Paths, version: &str) -> Vec<(String, std::ffi::OsString)> {
    let etc = etc(paths, version);
    let mut env: Vec<(String, std::ffi::OsString)> =
        [("PHPRC".into(), etc.clone().into()), ("PHP_INI_SCAN_DIR".into(), etc.join("conf.d").into())]
            .into_iter()
            .chain(crate::phpext::env(paths, version).into_iter().map(|(k, v)| (k, v.into())))
            .collect();
    let dlls = crate::phpext::dll_dirs(paths, version);
    if cfg!(windows) && !dlls.is_empty() {
        let path = std::env::var_os("PATH").unwrap_or_default();
        if let Ok(joined) = std::env::join_paths(dlls.into_iter().chain(std::env::split_paths(&path))) {
            env.push(("PATH".into(), joined));
        }
    }
    if cfg!(windows) {
        env.extend(ldap_cacert(paths, version, Path::new(LDAP_CONF)).map(|ca| ("LDAPTLS_CACERT".into(), ca.into())));
    }
    env
}

/// OpenLDAP's config file, where PHP's Windows builds look for it.
pub(crate) const LDAP_CONF: &str = r"C:\openldap\sysconf\ldap.conf";

/// The certificates for the ldap extension on Windows, which trusts none by itself and so refused
/// every ldaps:// server: the bundle PHP itself uses. None when the user has set OpenLDAP up, by
/// variable or in `conf`, since this variable would override their file.
pub(crate) fn ldap_cacert(paths: &Paths, version: &str, conf: &Path) -> Option<PathBuf> {
    let own = ["LDAPTLS_CACERT", "LDAPCONF", "LDAPRC"].iter().any(|v| std::env::var_os(v).is_some()) || conf.exists();
    let installed = || crate::phpext::installed(paths, version).iter().any(|ext| ext.name == "ldap");
    (!own && installed()).then(|| crate::ca::cacert(paths))
}

/// How the supervisor runs PHP for `version`: php-fpm, or on Windows Devid's own pool
/// (`devid daemon php-pool <version>`, `phpcgi`), which starts php-cgi on demand. The pool's job
/// ends its php-cgi with it, so it has no stop of its own and ends at once.
pub fn spec(paths: &Paths, version: &str) -> Spec {
    if cfg!(windows) {
        return Spec {
            program: std::env::current_exe().unwrap_or_else(|_| crate::install::installed_bin(paths)),
            args: vec!["daemon".into(), "php-pool".into(), version.into()],
            env: env(paths, version),
            pid_file: pid_file(paths, version),
            write_pid: true,
            comm: "devid",
            stop_signal: crate::sys::SIGQUIT,
            stop_command: None,
            stop_timeout: crate::supervisor::STOP_TIMEOUT,
            log: Some(paths.log_dir().join(format!("php{}-cgi.log", tag(version)))),
            ready_port: None,
            ready_redirect: None,
            ready_file: Some(socket(paths, version)),
            ready_in_pid_file: false,
            ready_greeting: false,
            ready_pong: false,
            cut_off_saves: None,
            restricted: false,
            console: false,
        };
    }
    let etc = etc(paths, version);
    Spec {
        program: server_bin(paths, version),
        args: vec![
            "--nodaemonize".into(),
            "--fpm-config".into(),
            etc.join("php-fpm.conf").into(),
            "-c".into(),
            etc.join("php.ini").into(),
        ],
        env: env(paths, version),
        pid_file: pid_file(paths, version),
        write_pid: false,
        comm: "php-fpm",
        stop_signal: crate::sys::SIGQUIT,
        // Unix only: Windows runs the pool above.
        stop_command: None,
        stop_timeout: crate::supervisor::STOP_TIMEOUT,
        log: None,
        ready_port: None,
        ready_redirect: None,
        ready_file: None,
        ready_in_pid_file: false,
        ready_greeting: false,
        ready_pong: false,
        cut_off_saves: None,
        restricted: false,
        console: false,
    }
}

/// Full version of an installed PHP (e.g. "8.4.27"), if it runs.
pub fn full_version(paths: &Paths, version: &str) -> Option<String> {
    let out = crate::webserver::probe(&cli_bin(paths, version), &["-n", "-r", "echo PHP_VERSION;"]).ok()?;
    let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
    (out.status.success() && !v.is_empty()).then_some(v)
}

/// Loadable extensions Devid ships as .so files (D-008); off by default.
pub const EXTENSIONS: [&str; 2] = ["xdebug", "pcov"];

fn ext_ini(paths: &Paths, version: &str, ext: &str) -> PathBuf {
    etc(paths, version).join("conf.d").join(format!("devid-{ext}.ini"))
}

/// Whether `ext` is turned on for `version` (its ini exists in conf.d).
pub fn extension_enabled(paths: &Paths, version: &str, ext: &str) -> bool {
    ext_ini(paths, version, ext).is_file()
}

/// Turn a shipped extension on (write conf.d/devid-<ext>.ini) or off (remove it). The caller restarts
/// php-fpm; the CLI shim picks it up on the next run (same PHP_INI_SCAN_DIR).
pub fn set_extension(paths: &Paths, version: &str, ext: &str, enabled: bool) -> io::Result<()> {
    if !EXTENSIONS.contains(&ext) {
        return Err(err(format!("unknown extension {ext:?}; choose one of {}", EXTENSIONS.join(", "))));
    }
    let ini = ext_ini(paths, version, ext);
    if !enabled {
        return match fs::remove_file(&ini) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    let so = module(paths, version, ext);
    if !so.is_file() {
        // Windows' builds take both DLLs from their makers, who may have none yet for a new PHP
        // series: Xdebug had none for 8.6 on 2026-12-19.
        return Err(err(match cfg!(windows) {
            true => format!("PHP {version} for Windows comes without {ext}, which has no Windows build for it yet"),
            false => format!("{} is missing; reinstall PHP {version}", so.display()),
        }));
    }
    let body = match ext {
        // Debugging only when an IDE/browser asks for it (XDEBUG_TRIGGER / XDEBUG_SESSION), so normal
        // requests stay fast; `develop` adds the nicer var_dump and error output.
        "xdebug" => format!(
            "; Generated by Devid (`devid php ext {version} xdebug off` removes it)\n\
             zend_extension={so}\n\
             xdebug.mode=debug,develop\n\
             xdebug.start_with_request=trigger\n\
             xdebug.client_port=9003\n",
            so = ini_path(&so)
        ),
        _ => format!(
            "; Generated by Devid (`devid php ext {version} pcov off` removes it)\n\
             extension={so}\n\
             pcov.enabled=1\n",
            so = ini_path(&so)
        ),
    };
    fs::create_dir_all(ini.parent().expect("ini has a parent"))?;
    fs::write(ini, body)
}

#[cfg(test)]
mod tests {

    /// A failure says why even when the program wrote nothing (on Windows, a missing DLL).
    #[test]
    fn a_failure_says_why() {
        use std::process::{ExitStatus, Output};
        #[cfg(unix)]
        let status = |code: u32| <ExitStatus as std::os::unix::process::ExitStatusExt>::from_raw((code as i32) << 8);
        #[cfg(windows)]
        let status = |code: u32| <ExitStatus as std::os::windows::process::ExitStatusExt>::from_raw(code);
        let failed = |code: u32, stderr: &str| Output { status: status(code), stdout: vec![], stderr: stderr.into() };
        assert_eq!(failure(&failed(1, "PHP Warning: bad ini\n")), "PHP Warning: bad ini");
        assert!(failure(&failed(1, "")).contains('1'), "{}", failure(&failed(1, "")));
        #[cfg(windows)]
        assert!(failure(&failed(0xC000_0135, "")).contains("Visual C++ runtime"));
    }
    use super::*;

    #[test]
    fn supported_versions_and_tags() {
        assert!(check_supported("8.4").is_ok());
        assert!(check_supported("8.1").is_err());
        assert!(check_supported("8.4; rm -rf /").is_err());
        assert_eq!(tag("8.5"), "85");
        assert_eq!((port("8.3"), port("8.6")), (9083, 9086));
    }

    /// The supervisor runs php-fpm, or on Windows Devid's own pool, whose job ends its php-cgi.
    #[test]
    fn php_runs_as_php_fpm_or_as_devids_pool() {
        let paths = Paths { home: PathBuf::from("/h/.devid") };
        let spec = spec(&paths, "8.5");
        let args: Vec<String> = spec.args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
        if cfg!(windows) {
            assert_eq!(args, ["daemon", "php-pool", "8.5"]);
            assert_eq!(spec.ready_file, Some(socket(&paths, "8.5")), "the pool writes it once it listens");
            assert!(spec.write_pid && spec.stop_command.is_none());
            assert_eq!(fastcgi(&paths, "8.5"), FastCgi::Port(9085));
        } else {
            assert_eq!(spec.program, PathBuf::from("/h/.devid/php/8.5/bin/php-fpm"));
            assert_eq!(args[..2], ["--nodaemonize", "--fpm-config"]);
            assert_eq!(fastcgi(&paths, "8.5"), FastCgi::Socket(PathBuf::from("/h/.devid/run/php85.sock")));
        }
        assert!(spec.env.iter().any(|(k, _)| k == "PHPRC") && spec.env.iter().any(|(k, _)| k == "PHP_INI_SCAN_DIR"));
    }

    /// Windows' PHP gets the extensions of Devid's that its build has as DLLs, and no others (D-066).
    #[test]
    fn the_windows_ini_turns_on_the_dlls_the_build_has() {
        let home = std::env::temp_dir().join(format!("devid-php-windows-ini-{}", std::process::id()));
        let paths = Paths { home: home.clone() };
        let ext = dir(&paths, "8.4").join("ext");
        fs::create_dir_all(&ext).unwrap();
        fs::create_dir_all(etc(&paths, "8.4").join("conf.d")).unwrap();
        for dll in ["php_curl.dll", "php_opcache.dll", "php_mbstring.dll", "php_exif.dll", "php_oci8_19.dll"] {
            fs::write(ext.join(dll), b"").unwrap();
        }
        write_windows_ini(&paths, "8.4").unwrap();
        let ini = fs::read_to_string(etc(&paths, "8.4").join("conf.d").join("devid-windows.ini")).unwrap();
        assert!(ini.contains("\nextension=curl\n") && ini.contains("\nzend_extension=opcache\n"), "{ini}");
        assert!(ini.find("extension=mbstring").unwrap() < ini.find("extension=exif").unwrap(), "exif uses mbstring");
        assert!(!ini.contains("gd") && !ini.contains("oci8"), "only Devid's, and only those it has: {ini}");
        assert!(ini.contains(&format!("extension_dir = {}\n", ini_path(&ext))));
        assert!(ini.contains("cgi.force_redirect = 0\n"));

        // `php -n -m` does not read that ini, so the list of what sites have adds its DLLs.
        let listed = ["Core", "ctype", "mbstring", "zlib"].map(String::from).to_vec();
        assert_eq!(
            bundled(&paths, "8.4", listed.clone()),
            ["Core", "ctype", "curl", "exif", "mbstring", "Zend OPcache", "zlib"]
        );
        assert_eq!(bundled(&paths, "8.5", listed.clone()), listed, "a build without DLLs has what PHP lists");
        fs::remove_dir_all(home).unwrap();
    }
}
