//! Locations under the Devid home (`~/.devid`, overridable with `DEVID_HOME` for tests).

use std::path::PathBuf;

/// The user's home: `$HOME`, or the account's when a parent cleared the environment
/// (`php artisan serve` starts `php -S` without HOME), or on Windows `%USERPROFILE%`.
pub fn user_home() -> PathBuf {
    if let Some(h) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        return PathBuf::from(h);
    }
    crate::sys::account_home()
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

    pub fn log_dir(&self) -> PathBuf {
        self.home.join("log")
    }

    pub fn config(&self) -> PathBuf {
        self.home.join("config.toml")
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    #[test]
    fn passwd_home_matches_home() {
        assert_eq!(crate::sys::account_home(), std::path::PathBuf::from(std::env::var_os("HOME").unwrap()));
    }
}
