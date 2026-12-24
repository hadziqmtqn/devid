//! What the app does by itself while it runs, with or without a window: it asks the daemon for its
//! state, posts a notification for new mail (D-050), and keeps the menu-bar icon current (Phase 7 G3)
//! on macOS and Windows, which have one.

use devid_daemon::{
    paths::Paths,
    protocol::{Request, request},
};
use serde_json::Value;
use std::{sync::Mutex, time::Duration};
use tauri::AppHandle;

/// How often the app asks the daemon for its state: one small socket request, so idle stays
/// at about 0% CPU (the G1 limit).
const EVERY: Duration = Duration::from_secs(15);
/// While Mail runs with notifications on (D-050): a new message shows up within 5 s.
const EVERY_MAIL: Duration = Duration::from_secs(5);

/// Mail as the app sees it (D-049, D-050).
#[derive(Debug, Clone, PartialEq)]
pub struct MailView {
    pub running: bool,
    pub unread: u64,
    pub notify: bool,
    /// The newest message, from `status.mail.latest`.
    pub latest: Option<Latest>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Latest {
    /// When Mailpit received it (RFC 3339, so later sorts later).
    pub created: String,
    pub from: String,
    pub subject: String,
}

/// What to post since the app last looked at Mail (D-050), as (title, subtitle, text): a first
/// notification when they were just turned on, so macOS asks for permission right then, or the
/// newest message when it is newer than the last one seen, with the sender as the title, as Mail.app
/// does, and the subject; nothing more, which was too much (the owner, 2026-11-16). Nothing at the
/// first look, so old mail stays quiet when the app starts.
pub fn mail_news(before: Option<&MailView>, now: Option<&MailView>) -> Option<(String, String, String)> {
    let (before, now) = (before?, now?);
    if !now.notify || !now.running {
        return None;
    }
    if !before.notify {
        return Some(("Devid Mail".into(), "Notifications are on".into(), String::new()));
    }
    let latest = now.latest.as_ref()?;
    // shortcut: compares Mailpit's local-time strings; in the hour after a fall-back to winter time a new
    // message can look older and stays quiet. Parse the times if that ever matters.
    if before.latest.as_ref().is_some_and(|b| b.created >= latest.created) {
        return None;
    }
    let subject = if latest.subject.is_empty() { "(no subject)".into() } else { latest.subject.clone() };
    Some((latest.from.clone(), subject, String::new()))
}

/// Mail in the daemon's answer to `Status`; None while it is off.
pub fn mail(status: &Value) -> Option<MailView> {
    let m = &status["mail"];
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    (m["enabled"] == true).then(|| MailView {
        running: m["state"] == "running",
        unread: m["unread"].as_u64().unwrap_or(0),
        notify: m["notify"] == true,
        latest: m["latest"]["created"].as_str().map(|created| Latest {
            created: created.to_string(),
            from: text(&m["latest"]["from"]),
            subject: text(&m["latest"]["subject"]),
        }),
    })
}

/// Mail as last seen, for new-mail notifications.
static SEEN: Mutex<Option<MailView>> = Mutex::new(None);

pub fn start(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            let mail_watch = refresh(&app);
            std::thread::sleep(if mail_watch { EVERY_MAIL } else { EVERY });
        }
    });
}

/// Asks the daemon for its state, posts a notification for new mail, and shows the state on the icon.
/// True while Mail runs with notifications on (check more often).
pub fn refresh(app: &AppHandle) -> bool {
    // A self-update installed a new app while only the icon ran: become the new version now, so the
    // menu and the next window are current (D-027 restarts the same way). On Linux the app never runs
    // without its window.
    #[cfg(not(target_os = "linux"))]
    {
        use tauri::Manager;
        if crate::updated() && app.get_webview_window("main").is_none() {
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                if handle.get_webview_window("main").is_none() {
                    crate::restart(&handle, &["--background"]);
                }
            });
            return false;
        }
    }
    let status = request(&Paths::from_env(), &Request::Status);
    let now = status.as_ref().ok().and_then(mail);
    {
        let mut seen = SEEN.lock().unwrap();
        if let Some((title, subtitle, text)) = mail_news(seen.as_ref(), now.as_ref()) {
            crate::notify::post(app, title, subtitle, text);
        }
        *seen = now.clone();
    }
    #[cfg(not(target_os = "linux"))]
    crate::tray::show(app, status.as_ref().map_err(String::as_str));
    now.is_some_and(|m| m.running && m.notify)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn mail_as_the_daemon_reports_it() {
        assert_eq!(mail(&json!({"mail": null})), None, "a daemon without Mail");
        assert_eq!(mail(&json!({"mail": {"enabled": false, "state": "off"}})), None);
        let on = json!({"mail": {"enabled": true, "state": "running", "unread": 3, "notify": true,
            "latest": {"created": "2026-11-16T14:00:00Z", "from": "Shop", "subject": "Hello"}}});
        let m = mail(&on).unwrap();
        assert_eq!((m.running, m.unread, m.notify), (true, 3, true));
        assert_eq!(m.latest.map(|l| (l.from, l.subject)), Some(("Shop".into(), "Hello".into())));
    }

    #[test]
    fn new_mail_notifications() {
        let latest = |created: &str| {
            Some(Latest {
                created: created.into(),
                from: "ERD Builder Pro".into(),
                subject: "Reset Password Notification".into(),
            })
        };
        let mail = |notify, running, l: Option<Latest>| MailView { running, unread: 1, notify, latest: l };
        let a = mail(true, true, latest("2026-11-16T14:00:00Z"));
        assert_eq!(mail_news(None, Some(&a)), None, "nothing at the first look, when the app starts");
        assert_eq!(mail_news(Some(&a), Some(&a)), None, "the same newest message");
        let b = mail(true, true, latest("2026-11-16T14:00:05Z"));
        let posted = mail_news(Some(&a), Some(&b)).unwrap();
        assert_eq!(
            (posted.0.as_str(), posted.1.as_str(), posted.2.as_str()),
            ("ERD Builder Pro", "Reset Password Notification", ""),
            "the sender as the title, as Mail.app shows it, and the subject"
        );
        assert_eq!(mail_news(Some(&b), Some(&a)), None, "the newest was deleted: an older one is not new");
        assert_eq!(
            mail_news(Some(&mail(true, true, None)), Some(&a)).map(|p| p.0),
            Some("ERD Builder Pro".into()),
            "the first message in an empty inbox"
        );
        let off = mail(false, true, latest("2026-11-16T14:00:00Z"));
        assert_eq!(mail_news(Some(&off), Some(&b)).map(|p| p.0), Some("Devid Mail".into()), "turned on: ask macOS now");
        assert_eq!(
            mail_news(Some(&a), Some(&mail(false, true, latest("2026-11-16T14:00:09Z")))),
            None,
            "notifications off"
        );
        assert_eq!(mail_news(Some(&a), Some(&mail(true, false, latest("2026-11-16T14:00:09Z")))), None, "Mail stopped");
        assert_eq!(mail_news(Some(&a), None), None, "Mail turned off");
        let mut untitled = b.clone();
        untitled.latest.as_mut().unwrap().subject.clear();
        assert_eq!(mail_news(Some(&a), Some(&untitled)).map(|p| p.1), Some("(no subject)".into()));
    }
}
