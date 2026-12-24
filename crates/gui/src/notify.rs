//! New-mail notifications (Phase 9, D-050). macOS's UserNotifications framework refuses an ad-hoc
//! signed app ("Notifications are not allowed for this application", tested 2026-11-16), so Devid
//! posts with the older NSUserNotificationCenter. Its first notification makes macOS ask for
//! permission (Options › Allow).
//!
//! On Windows (Phase 17 W5c) they are toasts, posted under the app's AppUserModelID, which the
//! Start menu shortcut `devid setup --gui` makes carries: Windows shows a desktop app's toasts only
//! then, and names the app and shows its icon from that shortcut.
//!
//! On Linux (Phase 19 X2) they go to the desktop's freedesktop service over D-Bus, under the name and
//! icon of the app's menu entry. GLib's own notifications would stay in GNOME's list after the app has
//! ended, where a click does nothing (X1).

use std::sync::OnceLock;
use tauri::AppHandle;

/// The app, for a click on a notification.
static APP: OnceLock<AppHandle> = OnceLock::new();

/// Listens for clicks, which open the Mail page; on macOS the delegate also shows banners while the
/// window is in front. Call once, on the main thread (Tauri's setup).
pub fn start(app: &AppHandle) {
    let _ = APP.set(app.clone());
    #[cfg(target_os = "macos")]
    mac::set_delegate();
    #[cfg(target_os = "linux")]
    linux::listen();
}

/// Takes back the notifications that are still there as the app ends: a click on one would do nothing.
#[cfg(target_os = "linux")]
pub use linux::withdraw;

/// Posts one notification, from any thread. Nothing happens outside an app bundle (a debug build
/// run from a terminal), where macOS has no notification center for the process.
pub fn post(app: &AppHandle, title: String, subtitle: String, text: String) {
    #[cfg(target_os = "macos")]
    let _ = app.run_on_main_thread(move || mac::deliver(&title, &subtitle, &text));
    // A thread of its own, with COM for Windows' notification calls; not the window's thread.
    #[cfg(windows)]
    {
        let _ = app;
        std::thread::spawn(move || {
            if let Err(e) = win::deliver(&title, &subtitle, &text) {
                eprintln!("devid-gui: no notification: {e}");
            }
        });
    }
    // Off the thread that polls the daemon, which would wait for the desktop's answer.
    #[cfg(target_os = "linux")]
    {
        let _ = app;
        std::thread::spawn(move || {
            if let Err(e) = linux::deliver(&title, &subtitle, &text) {
                eprintln!("devid-gui: no notification: {e}");
            }
        });
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use crate::os::{APP_ID, call, come_forward};
    use gtk::{
        gio::{self, DBusCallFlags},
        glib::{self, prelude::*},
    };
    use std::{collections::BTreeMap, sync::Mutex};

    /// The service, and the interface it speaks.
    const SERVICE: &str = "org.freedesktop.Notifications";
    const PATH: &str = "/org/freedesktop/Notifications";

    /// The notifications of this app that are still there, each with the activation token that a
    /// click on it brought. None once the app is ending.
    static SHOWN: Mutex<Option<BTreeMap<u32, String>>> = Mutex::new(Some(BTreeMap::new()));

    /// Hears the clicks and the closings, on the main thread. The service tells every program about
    /// every notification, so each handler looks for its own.
    pub fn listen() {
        let Ok(bus) = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE) else { return };
        let hear = |signal: &str, then: fn(&glib::Variant)| {
            let heard = bus.subscribe_to_signal(
                None,
                Some(SERVICE),
                Some(signal),
                Some(PATH),
                None,
                gio::DBusSignalFlags::NONE,
                move |s| then(s.parameters),
            );
            // It would stop listening when dropped.
            std::mem::forget(heard);
        };
        // Comes before the click it belongs to, from a desktop that has tokens.
        hear("ActivationToken", |args| {
            let Some((id, token)) = args.get::<(u32, String)>() else { return };
            if let Some(kept) = SHOWN.lock().unwrap().as_mut().and_then(|s| s.get_mut(&id)) {
                *kept = token;
            }
        });
        hear("ActionInvoked", |args| {
            let Some((id, _)) = args.get::<(u32, String)>() else { return };
            let token = SHOWN.lock().unwrap().as_mut().and_then(|s| s.get_mut(&id)).map(std::mem::take);
            if let (Some(token), Some(app)) = (token, super::APP.get()) {
                crate::open_window(app, Some("mail"));
                if !token.is_empty() {
                    come_forward(&token);
                }
            }
        });
        hear("NotificationClosed", |args| {
            if let (Some((id, _)), Some(shown)) = (args.get::<(u32, u32)>(), SHOWN.lock().unwrap().as_mut()) {
                shown.remove(&id);
            }
        });
    }

    /// Posts one. Plasma and GNOME run its action on a click anywhere on it, and Xfce shows the
    /// action as a button with this name.
    pub fn deliver(title: &str, subtitle: &str, text: &str) -> Result<(), String> {
        let ask =
            |method: &str, args: &glib::Variant| call(SERVICE, PATH, SERVICE, method, args, DBusCallFlags::NONE, 5_000);
        let can = ask("GetCapabilities", &().to_variant())?.get::<(Vec<String>,)>().unwrap_or_default().0;
        let markup = can.iter().any(|c| c == "body-markup");
        let hints = glib::VariantDict::new(None);
        hints.insert("desktop-entry", APP_ID);
        let args = glib::Variant::tuple_from_iter([
            "Devid".to_variant(),
            0u32.to_variant(),
            APP_ID.to_variant(),
            title.to_variant(),
            body(subtitle, text, markup).to_variant(),
            vec!["default", "Open Mail"].to_variant(),
            hints.end(),
            // The desktop's own time on screen.
            (-1i32).to_variant(),
        ]);
        let (id,) = ask("Notify", &args)?.get::<(u32,)>().ok_or("the desktop gave it no number")?;
        match SHOWN.lock().unwrap().as_mut() {
            Some(shown) => {
                shown.insert(id, String::new());
            }
            None => close(id),
        }
        Ok(())
    }

    /// Two lines below the title. What a mail says must not read as markup where the desktop knows it.
    pub fn body(subtitle: &str, text: &str, markup: bool) -> String {
        let lines: Vec<&str> = [subtitle, text].into_iter().filter(|l| !l.is_empty()).collect();
        let body = lines.join("\n");
        if markup { glib::markup_escape_text(&body).to_string() } else { body }
    }

    pub fn withdraw() {
        let shown = SHOWN.lock().unwrap().take().unwrap_or_default();
        shown.into_keys().for_each(close);
    }

    fn close(id: u32) {
        let args = (id,).to_variant();
        let _ = call(SERVICE, PATH, SERVICE, "CloseNotification", &args, DBusCallFlags::NO_AUTO_START, 500);
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn what_a_mail_says_is_not_markup() {
            let body = super::body;
            assert_eq!(body("Tom & <b>Jerry</b>", "", true), "Tom &amp; &lt;b&gt;Jerry&lt;/b&gt;");
            assert_eq!(body("Tom & <b>Jerry</b>", "", false), "Tom & <b>Jerry</b>", "a desktop without markup");
            assert_eq!(body("one", "two", true), "one\ntwo");
        }
    }
}

#[cfg(windows)]
mod win {
    use std::{collections::VecDeque, sync::Mutex};
    use windows::{
        Data::Xml::Dom::XmlDocument,
        Foundation::TypedEventHandler,
        UI::Notifications::{ToastNotification, ToastNotificationManager},
        Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx},
        core::{HSTRING, IInspectable},
    };

    /// The newest toasts, kept alive: a click reaches the app through a toast's own Activated
    /// handler, which lives only as long as the toast object does.
    static SHOWN: Mutex<VecDeque<ToastNotification>> = Mutex::new(VecDeque::new());
    const KEEP: usize = 20;

    /// Shows one toast; a click on it opens the window on the Mail page, as Show does on macOS.
    pub fn deliver(title: &str, subtitle: &str, text: &str) -> windows::core::Result<()> {
        // S_FALSE (already set up) is fine.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let xml = XmlDocument::new()?;
        xml.LoadXml(&HSTRING::from(toast_xml(title, subtitle, text)))?;
        let toast = ToastNotification::CreateToastNotification(&xml)?;
        toast.Activated(&TypedEventHandler::<ToastNotification, IInspectable>::new(|_, _| {
            if let Some(app) = super::APP.get() {
                let handle = app.clone();
                let _ = app.run_on_main_thread(move || crate::open_window(&handle, Some("mail")));
            }
            Ok(())
        }))?;
        ToastNotificationManager::CreateToastNotifierWithId(&HSTRING::from(crate::os::APP_ID))?.Show(&toast)?;
        let mut shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
        shown.push_back(toast);
        while shown.len() > KEEP {
            shown.pop_front();
        }
        Ok(())
    }

    /// A toast with the title in bold and two lines below it, Windows' generic layout.
    pub fn toast_xml(title: &str, subtitle: &str, text: &str) -> String {
        let lines: String = [title, subtitle, text]
            .iter()
            .filter(|l| !l.is_empty())
            .map(|l| format!("<text>{}</text>", escape(l)))
            .collect();
        format!("<toast><visual><binding template=\"ToastGeneric\">{lines}</binding></visual></toast>")
    }

    fn escape(s: &str) -> String {
        s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn a_toast_escapes_what_the_mail_says() {
            assert_eq!(
                super::toast_xml("New mail", "Shop <shop@a.test>", ""),
                "<toast><visual><binding template=\"ToastGeneric\"><text>New mail</text><text>Shop &lt;shop@a.test&gt;</text></binding></visual></toast>"
            );
        }
    }
}

#[cfg(target_os = "macos")]
#[allow(deprecated)] // NSUserNotification, on purpose: see the module doc (D-050).
mod mac {
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained, runtime::ProtocolObject};
    use objc2_foundation::{
        NSBundle, NSObject, NSObjectProtocol, NSString, NSUserNotification, NSUserNotificationCenter,
        NSUserNotificationCenterDelegate, NSUserNotificationDefaultSoundName,
    };

    define_class!(
        // SAFETY: NSObject has no subclassing requirements, and Delegate does not implement Drop.
        #[unsafe(super = NSObject)]
        #[thread_kind = MainThreadOnly]
        #[name = "DevidNotificationDelegate"]
        struct Delegate;

        // SAFETY: NSObjectProtocol has no safety requirements.
        unsafe impl NSObjectProtocol for Delegate {}

        // SAFETY: the signatures are the protocol's.
        unsafe impl NSUserNotificationCenterDelegate for Delegate {
            // Banners show while the Devid window is in front, too.
            #[unsafe(method(userNotificationCenter:shouldPresentNotification:))]
            fn should_present(&self, _center: &NSUserNotificationCenter, _notification: &NSUserNotification) -> bool {
                true
            }

            // Show opens the window on the Mail page.
            #[unsafe(method(userNotificationCenter:didActivateNotification:))]
            fn did_activate(&self, _center: &NSUserNotificationCenter, _notification: &NSUserNotification) {
                if let Some(app) = super::APP.get() {
                    crate::open_window(app, Some("mail"));
                }
            }
        }
    );

    /// Without a bundle identifier, the notification center does not exist for the process.
    fn bundled() -> bool {
        NSBundle::mainBundle().bundleIdentifier().is_some()
    }

    pub fn set_delegate() {
        let Some(mtm) = MainThreadMarker::new() else { return };
        if !bundled() {
            return;
        }
        let delegate: Retained<Delegate> = unsafe { msg_send![Delegate::alloc(mtm), init] };
        let center = NSUserNotificationCenter::defaultUserNotificationCenter();
        // SAFETY: the center keeps an unretained reference; the delegate is never freed (forget below).
        unsafe { center.setDelegate(Some(ProtocolObject::from_ref(&*delegate))) };
        std::mem::forget(delegate);
    }

    pub fn deliver(title: &str, subtitle: &str, text: &str) {
        if !bundled() {
            return;
        }
        let n = NSUserNotification::new();
        n.setTitle(Some(&NSString::from_str(title)));
        n.setSubtitle(Some(&NSString::from_str(subtitle)));
        n.setInformativeText(Some(&NSString::from_str(text)));
        // SAFETY: a constant string that Foundation exports.
        n.setSoundName(Some(unsafe { NSUserNotificationDefaultSoundName }));
        NSUserNotificationCenter::defaultUserNotificationCenter().deliverNotification(&n);
    }
}
