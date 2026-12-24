# Setup on Windows starts the daemon when Task Scheduler does not

> Date: 2026-12-24 · Branch: `windows-task-refused` (PR #242) · Results: `docs/roadmap/phase-17.md`, "0.25.0 (2026-12-24)" · Decision: D-068, amended on 2026-12-24

## Why

Windows locked the VPS's account during its self-update to 0.25.0, so Task Scheduler never ran Devid's task. Setup gave up after 15 s. Every site was down until the lock ended, and the desktop app was not updated.

## What changed

- **Setup and its UAC step** (`platform::windows::settle`): when the task's daemon does not answer within 15 s, setup starts one itself, says why, and goes on.
- **That daemon** (`sys::win32::start_alone`) runs outside setup's job and holds nothing of the terminal. An elevated setup starts it with the user's ordinary rights, as the task does.
- **The message** (`platform::windows::refusal`) names the locked account, or the error of the task's last start. When the daemon does not start either way, setup ends with both reasons.
- **macOS and Linux** behave as before.

## Checked

- **On macOS:** fmt, clippy for macOS and for the Windows target, and the whole suite.
- **On CI:** run 51487319793 (d7fd216) passed every job. In `windows-setup`, Windows had really locked the account; `phase-17.md` lists what each step showed.
- **The first CI run** (51485742100, c3898fb) failed in two checks, both wrong themselves:
  - The runner's steps are in a job that lets nothing leave it, so the elevated step could not start the daemon there. The script now runs that step in a job like an SSH session's.
  - `whoami`, started from a program without a console, wrote to a console of its own and not to the test's file.

## Not checked

- A real sign-out or shutdown with such a daemon.
- A terminal on a Windows 11 desktop. By their sources, Windows Terminal and VS Code's terminal put the shell in no job that would keep the daemon in.

## Next

The owner decides which version carries it, 0.25.1 or 0.26.0.
