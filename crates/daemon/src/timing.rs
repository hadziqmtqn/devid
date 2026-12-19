//! Where the daemon's start spends its time (Phase 17, W4). Each stage of the start writes one line
//! to the daemon's log, with the time since the daemon began and how long the stage took, so a slow
//! start, such as nginx 27 s after the daemon at a login, shows which stage it waited in. Its stop
//! writes such lines too, counted from the stop's request: on Windows the end of a session shows
//! "apps preventing shutdown" once the daemon takes more than about 5 s to stop.

use std::{
    sync::OnceLock,
    time::{Duration, Instant},
};

static BEGAN: OnceLock<Instant> = OnceLock::new();
static STOPPING: OnceLock<Instant> = OnceLock::new();

/// Starts the clock the lines count from; the daemon calls it first.
pub fn begin() {
    let _ = BEGAN.set(Instant::now());
}

/// Starts the clock the stop's lines count from, at the stop's request; later calls keep it.
pub fn stop_begins() {
    let _ = STOPPING.set(Instant::now());
}

/// Writes the stop's line for `what`, which began at `since`.
pub fn stop_took(what: &str, since: Instant) {
    let clock = STOPPING.get().map_or(Duration::ZERO, Instant::elapsed);
    eprintln!("devid: stop +{}: {what} took {}", seconds(clock), seconds(since.elapsed()));
}

/// Writes the stop's line for `what`, a point in time.
pub fn stop_mark(what: &str) {
    eprintln!("devid: stop +{}: {what}", seconds(STOPPING.get().map_or(Duration::ZERO, Instant::elapsed)));
}

/// Writes the line for `what`, which began at `since`.
pub fn took(what: &str, since: Instant) {
    eprintln!("{}", line(BEGAN.get().map_or(Duration::ZERO, Instant::elapsed), since.elapsed(), what));
}

/// Writes the line for `what`, a point in time that took no time of its own.
pub fn mark(what: &str) {
    eprintln!("devid: start +{}: {what}", seconds(BEGAN.get().map_or(Duration::ZERO, Instant::elapsed)));
}

fn line(since_begin: Duration, took: Duration, what: &str) -> String {
    format!("devid: start +{}: {what} took {}", seconds(since_begin), seconds(took))
}

fn seconds(d: Duration) -> String {
    format!("{:.2}s", d.as_secs_f64())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_names_the_stage_and_both_times() {
        let text = line(Duration::from_millis(27_450), Duration::from_millis(3_700), "nginx -t");
        assert_eq!(text, "devid: start +27.45s: nginx -t took 3.70s");
    }
}
