//! What the app asks of the operating system: open a URL, a file or a folder, copy text, pick a
//! folder, open a terminal, run `devid` with the user's PATH, and keep one copy running. `mac`,
//! `linux` (Phase 19 X2, D-069) and `win` (Phase 17 W5, D-066) offer the same functions, and a few
//! that only their own system needs. What macOS and Linux do alike is in `unix`.

#[cfg(unix)]
mod unix;
#[cfg(unix)]
pub use unix::*;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::*;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "linux")]
pub use linux::*;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
