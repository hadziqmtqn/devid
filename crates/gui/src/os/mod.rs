//! What the app asks of the operating system: open a URL, a file or a folder, copy text, pick a
//! folder, open a terminal, run `devid` with the user's PATH, and keep one copy running. `mac`
//! is macOS's side (CI also compiles it on Linux, where the app does not ship yet: Phase 19,
//! D-069); `win` is Windows' (Phase 17 W5, D-066). Both offer the same functions.

#[cfg(not(windows))]
mod mac;
#[cfg(not(windows))]
pub use mac::*;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
