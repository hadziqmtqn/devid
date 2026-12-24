# Fix: Health check and AI Agents work when the login shell is fish

> Date: 2026-12-24 · Branch: `fish-login-shell` (PR #243), in 0.25.1

## Problem

With fish as the login shell, Settings › Health check answered `fish: $@ is not supported. In fish, please use $argv.` The AI Agents page starts `devid` the same way. Phase 19's X1 found it on a CachyOS VM, where a spike of the app for Linux used macOS's own line. No one has tried the app on a Mac with fish.

## Cause

- `devid_in_shell` (`crates/gui/src/os/mac.rs`) ran `$SHELL -ilc '"$0" "$@"' <devid> <args>`. fish has no `$0` or `$@`, so it refused the line and `devid` never started.
- `devid doctor`, `devid mcp agents --json` and `devid mcp add|remove` all start this way.

## Fix

- **The words are in the line itself:** `$SHELL -ilc "'/Users/me/.devid/bin/devid' 'mcp' 'agents' '--json'"`. It is still an interactive login shell, since doctor's checks need the PATH of a new terminal.
- **`sh_quote` writes a word that sh, bash, zsh and fish read alike:** each quote and each backslash goes outside the single quotes, after a backslash. Inside the quotes, fish reads `\\` and `\'` as escapes and the other shells do not. A folder named `a\\b` would lose a backslash, and a word ending in `\` would leave the line without its closing quote.
- The `sh` scripts that the app writes for the terminal use `sh_quote` too, and mean the same as before.

## Checked

- **Two new tests in `os/mac.rs`:**
  - the line that is built;
  - the real shells that the computer has. Each must give `devid` its words and the PATH of a new terminal, and pass back its output and exit code. CI's `gui` job now installs fish and zsh for this.
- **fish 4.9.3 on the CachyOS VM,** in a temporary folder:
  - `os/mac.rs`'s tests, built for Linux, failed on the old line with the message above and pass now. With `sh_quote` as it was, they fail on the backslash.
  - A `devid` built from this branch and started by `devid_in_shell` ran `doctor`, `mcp agents --json`, `mcp add claude` and `mcp remove claude`, each in under 0.1 s. It found a stand-in `claude` that only fish's `config.fish` puts on PATH.
- **Not checked:** the app's window on a Mac with fish.
- **tcsh and csh** refuse `-ilc` itself, before and after this fix.
