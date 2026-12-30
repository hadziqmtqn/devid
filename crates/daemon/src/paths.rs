//! Locations under the Devid home (`~/.devid`, overridable with `DEVID_HOME` for tests).

use std::{
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
};

/// The user's home: `$HOME`, or the account's when a parent cleared the environment
/// (`php artisan serve` starts `php -S` without HOME), or on Windows `%USERPROFILE%`.
pub fn user_home() -> PathBuf {
    if let Some(h) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        return PathBuf::from(h);
    }
    crate::sys::account_home()
}

/// `path` with `.`, `..` and links resolved, as `fs::canonicalize` gives it, without the `\\?\`
/// that Windows puts before a drive path (D-066): Devid shows the paths it is sent, writes them
/// into configs, and runs commands in them, and `cmd.exe` refuses `\\?\C:\…` as its folder.
pub fn canonical(path: &Path) -> io::Result<PathBuf> {
    Ok(plain(fs::canonicalize(path)?))
}

/// `\\?\C:\x` as `C:\x`; any other path as it is.
fn plain(path: PathBuf) -> PathBuf {
    let bytes = path.as_os_str().as_encoded_bytes();
    match bytes.strip_prefix(br"\\?\") {
        Some(rest) if rest.len() >= 3 && rest[0].is_ascii_alphabetic() && rest[1..3] == *br":\" => {
            // SAFETY: the prefix ends at an ASCII byte, so the rest is still valid encoded bytes.
            PathBuf::from(unsafe { OsStr::from_encoded_bytes_unchecked(rest) })
        }
        _ => path,
    }
}

#[derive(Debug, Clone)]
pub struct Paths {
    pub home: PathBuf,
}

impl Paths {
    pub fn from_env() -> Self {
        let home = match std::env::var_os("DEVID_HOME") {
            Some(h) if !h.is_empty() => PathBuf::from(h),
            _ => user_home().join(".devid"),
        };
        Self { home }
    }

    pub fn run_dir(&self) -> PathBuf {
        self.home.join("run")
    }

    pub fn socket(&self) -> PathBuf {
        self.run_dir().join("devid.sock")
    }

    /// D-054: where the web server asks the daemon to start an on-demand site's command.
    pub fn wake_socket(&self) -> PathBuf {
        self.run_dir().join("wake.sock")
    }

    /// D-054: the web server appends a line here for each request to an on-demand site; only the
    /// file's modification time is read, as the site's last request.
    pub fn last_request(&self, site: &str) -> PathBuf {
        self.run_dir().join(format!("requests-{site}"))
    }

    /// D-072: here while an on-demand Ghost starts and answers every request with 503. The web server
    /// then asks the daemon instead, as when nothing listens (`ondemand::start`).
    pub fn booting(&self, site: &str) -> PathBuf {
        self.run_dir().join(format!("booting-{site}"))
    }

    pub fn log_dir(&self) -> PathBuf {
        self.home.join("log")
    }

    pub fn config(&self) -> PathBuf {
        self.home.join("config.toml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn passwd_home_matches_home() {
        assert_eq!(crate::sys::account_home(), std::path::PathBuf::from(std::env::var_os("HOME").unwrap()));
    }

    #[test]
    fn a_verbatim_drive_path_loses_its_prefix() {
        assert_eq!(plain(PathBuf::from(r"\\?\C:\Users\me\Sites")), PathBuf::from(r"C:\Users\me\Sites"));
        for kept in [r"\\?\UNC\server\share", r"\\?\Volume{1}\x", "/Users/me/Sites", r"C:\x"] {
            assert_eq!(plain(PathBuf::from(kept)), PathBuf::from(kept));
        }
        let here = canonical(Path::new(".")).unwrap();
        assert!(here.is_absolute() && !here.to_string_lossy().starts_with(r"\\?\"), "{}", here.display());
    }
}
