//! What macOS and Linux share: sh scripts, and `devid` run in the user's login shell. The tests run
//! the real shells, which CI has.

use std::{ffi::OsStr, path::Path, process::Command};

/// The login shell when SHELL names none: the system's default for a new user.
const SHELL: &str = if cfg!(target_os = "macos") { "/bin/zsh" } else { "/bin/bash" };

/// Keeps a terminal's window open until the user has read it.
pub const WAIT_FOR_ENTER: &str = "printf '\\nPress Enter to close this window. '\nread -r _\n";

/// Writes a script only the user may run.
pub fn write_script(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    devid_daemon::sys::set_mode(path, 0o700).map_err(|e| e.to_string())
}

/// The sh script that runs a client's shim and, with a login (MongoDB), the script that the client
/// runs first. The password stays out of every command line; a JSON string is also a JavaScript
/// string literal.
pub fn client_script(
    shim: &Path,
    home: Option<&OsStr>,
    login: Option<(&Path, &str, &str)>,
) -> (String, Option<String>) {
    script(shim, home, login, cfg!(target_os = "linux"))
}

/// `client_script`'s two. `hold`: a Linux terminal closes with its script (macOS's stays open), so
/// after a client that failed it waits for Enter, or nobody could read why.
fn script(
    shim: &Path,
    home: Option<&OsStr>,
    login: Option<(&Path, &str, &str)>,
    hold: bool,
) -> (String, Option<String>) {
    let mut sh = String::from("#!/bin/sh\n");
    if let Some(home) = home {
        sh += &format!("export DEVID_HOME={}\n", sh_quote(&home.to_string_lossy()));
    }
    let shim = sh_quote(&shim.display().to_string());
    let keep = if hold { "code=$?\n" } else { "" };
    let end = if hold { format!("if [ \"$code\" -ne 0 ]; then\n{WAIT_FOR_ENTER}fi\n") } else { String::new() };
    let Some((js, user, password)) = login else {
        let exec = if hold { "" } else { "exec " };
        sh += &format!("{exec}{shim}\n{keep}{end}");
        return (sh, None);
    };
    let file = js.display().to_string();
    sh += &format!("{shim} --shell --file {0}\n{keep}rm -f {0}\n{end}", sh_quote(&file));
    (sh, Some(crate::api::mongosh_login(&file, user, password)))
}

/// A word as sh, bash, zsh and fish all read it: in single quotes, with each quote and backslash
/// outside them, after a backslash. Inside the quotes fish alone reads `\\` and `\'` as escapes.
pub fn sh_quote(text: &str) -> String {
    let quoted: String =
        text.chars().map(|c| if matches!(c, '\'' | '\\') { format!(r"'\{c}'") } else { c.into() }).collect();
    format!("'{quoted}'")
}

/// `devid <args>` as a new terminal would run it: in the user's interactive login shell, so what it
/// looks for on PATH (doctor's checks, `claude` and `codex` for `devid mcp`) is what the user's PATH
/// has. An app opened from the Dock gets launchd's PATH instead, and one opened from a Linux menu the
/// session's.
pub fn devid_in_shell(devid: &Path, args: &[&str]) -> Result<Command, String> {
    let shell = std::env::var("SHELL").unwrap_or_else(|_| SHELL.into());
    Ok(in_shell(&shell, devid, args))
}

/// `devid_in_shell`'s command. The words are in the line itself: fish has no `"$0" "$@"`.
fn in_shell(shell: &str, devid: &Path, args: &[&str]) -> Command {
    let mut line = sh_quote(&devid.display().to_string());
    for arg in args {
        line += &format!(" {}", sh_quote(arg));
    }
    let mut cmd = Command::new(shell);
    cmd.args(["-ilc", &line]);
    cmd
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Stdio;

    #[test]
    fn a_client_runs_through_its_shim() {
        let (sh, js) = script(Path::new("/Users/o'neil/.devid/bin/psql"), None, None, false);
        assert_eq!(sh, "#!/bin/sh\nexec '/Users/o'\\''neil/.devid/bin/psql'\n");
        assert_eq!(js, None);
        let (sh, _) = script(Path::new("/t/bin/mysql"), Some(OsStr::new("/t")), None, false);
        assert_eq!(sh, "#!/bin/sh\nexport DEVID_HOME='/t'\nexec '/t/bin/mysql'\n", "a test home goes along");
    }

    #[test]
    fn the_login_shell_gets_one_line_of_quoted_words() {
        let words = |devid: &str, args: &[&str]| -> Vec<String> {
            in_shell("/usr/bin/fish", Path::new(devid), args)
                .get_args()
                .map(|a| a.to_string_lossy().into_owned())
                .collect()
        };
        assert_eq!(
            words("/Users/me/.devid/bin/devid", &["mcp", "agents", "--json"]),
            ["-ilc", "'/Users/me/.devid/bin/devid' 'mcp' 'agents' '--json'"]
        );
        assert_eq!(
            words("/Users/o'neil/.devid/bin/devid", &["doctor"]),
            ["-ilc", r"'/Users/o'\''neil/.devid/bin/devid' 'doctor'"]
        );
        assert_eq!(words(r"/t/a\b/devid", &["doctor"]), ["-ilc", r"'/t/a'\\'b/devid' 'doctor'"], "a backslash too");
    }

    /// The real shells, where this computer has them (CI installs zsh and fish): `devid` gets every
    /// word as it is and the PATH of a new terminal, and its output and exit code come back.
    #[test]
    fn real_shells_run_devid_as_a_new_terminal_would() {
        let root = std::env::temp_dir().join(format!("devid-shells-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let bin = root.join(r"o'neil\\s\'bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(root.join(".config/fish")).unwrap();
        // zsh reads .zshrc only when it is interactive, sh and bash their files only at a login.
        for file in [".profile", ".bash_profile", ".zshrc"] {
            std::fs::write(root.join(file), "export PATH=\"/new/terminal:$PATH\"\n").unwrap();
        }
        // Ubuntu's bash greets a user who has not used sudo yet with a hint about it.
        std::fs::write(root.join(".hushlogin"), "").unwrap();
        let fish = "if status is-interactive; and status is-login\n    set -gx PATH /new/terminal $PATH\nend\n";
        std::fs::write(root.join(".config/fish/config.fish"), fish).unwrap();
        let devid = bin.join("devid");
        write_script(&devid, "#!/bin/sh\nprintf '%s\\n' \"${PATH%%:*}\" \"$@\"\nexit 7\n").unwrap();

        let args = ["mcp", "two words", "$HOME `id` \"*\"", "it's", r"a\b\\c", r"\'", r"end\", "--json"];
        let fishes = ["/usr/bin/fish", "/opt/homebrew/bin/fish", "/usr/local/bin/fish"];
        let shells = ["/bin/sh", "/bin/bash", "/bin/zsh"].into_iter().chain(fishes);
        for shell in shells.filter(|s| Path::new(s).exists()) {
            let mut cmd = in_shell(shell, &devid, &args);
            cmd.env_clear().env("HOME", &root).env("PATH", "/usr/bin:/bin").stdin(Stdio::null());
            // No terminal, as in an app opened from the Dock; an interactive shell would take over
            // the one that runs the tests.
            devid_daemon::sys::command_child(&mut cmd);
            let out = cmd.output().unwrap();
            let (said, error) = (String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
            assert_eq!(said.lines().collect::<Vec<_>>(), [&["/new/terminal"], &args[..]].concat(), "{shell}: {error}");
            assert_eq!(out.status.code(), Some(7), "{shell}: {error}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn mongodb_logs_in_from_a_file_not_the_command_line() {
        let secret = devid_daemon::db::password();
        let login = Some((Path::new("/h/run/in.js"), "root", secret.as_str()));
        let (sh, js) = script(Path::new("/h/bin/mongosh"), None, login, false);
        assert_eq!(sh, "#!/bin/sh\n'/h/bin/mongosh' --shell --file '/h/run/in.js'\nrm -f '/h/run/in.js'\n");
        let js = js.unwrap();
        assert!(js.starts_with("try { require('fs').unlinkSync(\"/h/run/in.js\"); }"), "{js}");
        assert!(js.contains(&format!("db.getSiblingDB('admin').auth(\"root\", \"{secret}\")")), "{js}");
    }

    /// Linux: the terminal's window closes with the script, so a client that failed keeps it open and
    /// one that ended well does not. MongoDB's login file goes either way.
    #[test]
    fn a_window_that_closes_with_its_script_waits_after_a_failure() {
        let root = std::env::temp_dir().join(format!("devid-client-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (client, file, js) = (root.join("it's"), root.join("run.sh"), root.join("in.js"));
        for (code, login) in [(0, false), (3, false), (0, true), (3, true)] {
            write_script(&client, &format!("#!/bin/sh\necho client \"$@\"\nexit {code}\n")).unwrap();
            std::fs::write(&js, "").unwrap();
            let login = login.then_some((js.as_path(), "root", "secret"));
            write_script(&file, &script(&client, None, login, true).0).unwrap();
            let out = Command::new("/bin/sh").arg(&file).stdin(Stdio::null()).output().unwrap();
            let said = String::from_utf8_lossy(&out.stdout);
            assert!(said.starts_with("client"), "{said}");
            assert_eq!(said.contains("Press Enter"), code != 0, "{said}");
            assert_eq!(js.exists(), login.is_none());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
