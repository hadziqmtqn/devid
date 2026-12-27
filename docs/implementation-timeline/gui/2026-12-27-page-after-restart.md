# Fix: the window follows a daemon that restarts, and knows an rc from its release

> Date: 2026-12-27 · Branch: `page-after-restart`

Three small findings from the checks of 0.26.0. All are older than 0.26.0.

## "Devid is not running" stayed in the window

- **Problem:** after the daemon restarted, as in a self-update from a terminal, an open window could keep the red message until another page was opened. It stayed for 43 s and more on Ubuntu; macOS and Windows use the same page.
- **Cause:** the window asks every 2 s. A request that falls in the restart draws the error. The next answer brought the same data as before the restart, and `refresh()` in `ui/app.js` then left the page alone, error included. For the same reason the two notes at the top of a page, "Devid … is installed" and "Sites do not answer on ports 80 and 443", came and went only when the page's own data changed. In the inbox, which updates in place, they did not show even then.
- **Fix:** `renderPage()` remembers what it drew from the status (`statusText()`: the error, or the text of the two notes), and `refresh()` draws the page again when that differs. A poll that brings nothing new still draws nothing.

## An rc's window asked for an update of a newer daemon

- **Problem:** the window of 0.26.0-rc.1 asked to update 0.26.0's daemon.
- **Cause:** the comparison read "0-rc" as a number.
- **Fix:** `older()` orders 0.26.0-rc.1, 0.26.0-rc.2, 0.26.0 and 0.26.1 as they were released.

## `devid doctor` named Homebrew on Linux

The advice for `php` on PATH now comes from `platform::OTHER_PHP`:

| System | After "open a new terminal" |
|---|---|
| macOS | (Devid's bin must come before Homebrew), as before |
| Linux | (Devid's bin must come before any other folder with a php, such as /usr/bin) |
| Windows | Windows puts the system's Path before yours, so take another PHP's folder out of it, as before |

## Tests

- **`crates/gui/tests/page.rs`** is the first test of the page. `cargo test -p devid-gui` runs the real `ui/app.js` in Node.js (`page.mjs`) with a stand-in document and daemon: a restart, both notes, an open menu, a page that updates in place, and the order of versions. On a computer without Node.js it is skipped, but not in CI.
- **`the_doctor_names_a_stopped_daemon`** also checks the advice for `php`, on the system it runs on.

## Checked

The real page in macOS's WebKit, in a window that is never shown, with a stand-in daemon and the page's clock 10 times as fast:

| Check | Before | After |
|---|---|---|
| The error, once the daemon answers again | still there after 10 polls | gone with the next poll |
| The note after an update, on Sites and in the inbox | missing | shown |
| The note about ports 80 and 443 | missing | shown, and gone again |
| The inbox after a restart | the error stayed | back |
| Window 0.26.0-rc.1, daemon 0.26.0 | "The Devid daemon is 0.26.0" | "Devid 0.26.0 is installed" |
| Ordinary polls: focus, scroll position, an open menu, an open email | kept | kept |

`page.mjs` fails on the old `app.js`.

The same page with a real 0.26.0 daemon in a throwaway home, stopped and started again: the old page kept the error, the new one lost it with the first answer of the new process.

`cargo fmt`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass on macOS, with the app's crate included. Not checked: the built app itself, on any system, and doctor's advice on Linux and Windows, which CI's tests read.

## Left as it is

"Devid is stopped" on the Sites page has the same cause: when the web server is stopped from outside the window, it shows only once the page is drawn again (seen with the stand-in daemon). The status card in the sidebar is right at once.
