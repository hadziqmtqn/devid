//! The desktop app on Linux as `devid setup --gui` installs it for this user, with no root step
//! (Phase 19 X3, D-069): its files in `~/.devid/app`, an entry in the application menu, and its icons
//! in the user's part of the `hicolor` icon theme.

use super::PACMAN;
use crate::{install::APP_LABEL, paths::Paths, sys};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
    thread,
    time::{Duration, Instant, SystemTime},
};

/// Where the app is installed, and the binary its menu entry starts. `install::app_bundle` and
/// `default_app` give these on Linux; this module never asks those two, whose answer on a Mac is the
/// user's own Devid.app, also in a test.
pub fn folder(paths: &Paths) -> PathBuf {
    paths.home.join("app")
}

pub fn binary(paths: &Paths) -> PathBuf {
    folder(paths).join("devid-gui")
}

/// The library that draws the app's page. Every stock Ubuntu desktop has it; Arch and CachyOS do not
/// (X1).
const WEBKIT: &str = "libwebkit2gtk-4.1.so.0";
/// Where Ubuntu's and Arch's packages put it.
const LIB_DIRS: [&str; 2] = ["/usr/lib/x86_64-linux-gnu", "/usr/lib"];

/// The command that installs the system package the app still needs, if it needs one.
fn webkit_command() -> Option<&'static str> {
    webkit_command_on(|path| Path::new(path).exists())
}

/// On Arch this has to upgrade the whole system (`-Syu`): with older package lists the mirrors no
/// longer had some of the files (X1). So setup names the command and leaves it to the user.
fn webkit_command_on(exists: impl Fn(&str) -> bool) -> Option<&'static str> {
    if LIB_DIRS.iter().any(|dir| exists(&format!("{dir}/{WEBKIT}"))) {
        return None;
    }
    Some(match exists(PACMAN) {
        true => "`sudo pacman -Syu webkit2gtk-4.1`, which also upgrades the system",
        false => "`sudo apt install libwebkit2gtk-4.1-0`",
    })
}

/// What setup says once the app is in place and cannot start yet.
pub fn missing() -> Option<String> {
    webkit_command().map(missing_message)
}

fn missing_message(command: &str) -> String {
    format!("the Devid app opens once WebKitGTK 4.1 is installed: {command}")
}

/// The app's part of `devid doctor`, once it is installed.
pub fn checks(paths: &Paths, home: &Path) -> Vec<super::Check> {
    if !folder(paths).exists() {
        return vec![];
    }
    let command = webkit_command();
    vec![
        (
            menu_entry_path(home).is_file(),
            "the Devid app is in the application menu".into(),
            "run `devid setup`".into(),
        ),
        (
            command.is_none(),
            "WebKitGTK 4.1 is installed, which the Devid app needs".into(),
            command.unwrap_or_default().into(),
        ),
    ]
}

fn data_dir(home: &Path) -> PathBuf {
    home.join(".local/share")
}

/// Named as the app names itself (`os::linux::APP_ID` in the app), or the desktop would show a
/// stand-in icon in the title bar and the task bar.
pub fn menu_entry_path(home: &Path) -> PathBuf {
    data_dir(home).join("applications").join(format!("{APP_LABEL}.desktop"))
}

fn icon_theme(home: &Path) -> PathBuf {
    data_dir(home).join("icons/hicolor")
}

/// What the app's web view keeps, such as the terminal picked for database clients. Tauri names the
/// folder by the app's identifier.
fn web_view_data(home: &Path) -> PathBuf {
    data_dir(home).join(APP_LABEL)
}

pub fn menu_entry(app: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         # Written by `devid setup`, which also updates it; `devid uninstall` removes it.\n\
         Type=Application\n\
         Name=Devid\n\
         GenericName=Local web server\n\
         Comment=Local PHP and Node.js sites at .test\n\
         Exec={}\n\
         Icon={APP_LABEL}\n\
         Terminal=false\n\
         Categories=Development;\n\
         Keywords=php;laravel;nginx;localhost;\n\
         StartupNotify=true\n\
         StartupWMClass={APP_LABEL}\n",
        exec_quote(app)
    )
}

/// A program's path for `Exec=`, by the Desktop Entry Specification: quoted, `%` doubled, and then
/// every backslash doubled, as in any value of an entry.
fn exec_quote(path: &Path) -> String {
    let mut quoted = String::from('"');
    for c in path.display().to_string().chars() {
        match c {
            '"' | '`' | '$' | '\\' => quoted.extend(['\\', c]),
            '%' => quoted.push_str("%%"),
            _ => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted.replace('\\', "\\\\")
}

/// The folders `add_to_menu` made. Uninstall removes only these: Ubuntu's desktop has an empty
/// `~/.local/share/applications` of its own.
fn made_folders(paths: &Paths) -> PathBuf {
    paths.home.join("app-folders.txt")
}

fn make_folder(paths: &Paths, folder: &Path) -> io::Result<()> {
    let missing: Vec<&Path> = folder.ancestors().take_while(|f| !f.exists()).collect();
    if missing.is_empty() {
        return Ok(());
    }
    let mut record = fs::OpenOptions::new().create(true).append(true).open(made_folders(paths))?;
    for made in missing.iter().rev() {
        writeln!(record, "{}", made.display())?;
    }
    fs::create_dir_all(folder)
}

/// Puts the installed app in the application menu, or renews its entry and icons after an update.
/// The app's folder holds an icon per size, `icons/<size>.png`.
pub fn add_to_menu(paths: &Paths, home: &Path) -> io::Result<()> {
    let theme = icon_theme(home);
    for icon in fs::read_dir(folder(paths).join("icons"))? {
        let icon = icon?.path();
        let size = icon.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let folder = theme.join(format!("{size}x{size}/apps"));
        make_folder(paths, &folder)?;
        fs::copy(&icon, folder.join(format!("{APP_LABEL}.png")))?;
    }
    renew(&theme)?;
    // Last, so the menu finds the icon when it reads the entry.
    let entry = menu_entry_path(home);
    make_folder(paths, entry.parent().expect("the entry is in a folder"))?;
    fs::write(&entry, menu_entry(&binary(paths)))
}

/// Desktops look through an icon theme again when its folder has a new time (Icon Theme
/// Specification).
fn renew(theme: &Path) -> io::Result<()> {
    fs::File::open(theme)?.set_modified(SystemTime::now())
}

/// Whether there is anything of the app for uninstall to remove.
pub fn installed(paths: &Paths, home: &Path) -> bool {
    folder(paths).exists() || menu_entry_path(home).exists() || made_folders(paths).exists()
}

/// Quits the app and waits until it and the web view's own processes are gone. Those outlive it for a
/// moment (X1), and could write to the web view's data while uninstall deletes it.
pub fn quit(paths: &Paths) {
    let app = binary(paths);
    let mut pids = pgrep("-f", &app.display().to_string());
    let children: Vec<String> = pids.iter().flat_map(|pid| pgrep("-P", pid)).collect();
    pids.extend(children);
    sys::end_program(&app);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline && pids.iter().any(|pid| Path::new("/proc").join(pid).exists()) {
        thread::sleep(Duration::from_millis(50));
    }
}

fn pgrep(by: &str, what: &str) -> Vec<String> {
    let found = Command::new("/usr/bin/pgrep").args([by, what]).output();
    found.map(|o| String::from_utf8_lossy(&o.stdout).lines().map(str::to_owned).collect()).unwrap_or_default()
}

/// Takes the app out of the menu again, with its icons, what its web view kept, and the folders
/// `add_to_menu` made, unless something else is in them by now.
pub fn remove_from_menu(paths: &Paths, home: &Path) {
    let theme = icon_theme(home);
    let _ = fs::remove_file(menu_entry_path(home));
    for size in fs::read_dir(&theme).into_iter().flatten().flatten() {
        let _ = fs::remove_file(size.path().join("apps").join(format!("{APP_LABEL}.png")));
    }
    let _ = renew(&theme);
    let _ = fs::remove_dir_all(web_view_data(home));
    let record = made_folders(paths);
    for folder in fs::read_to_string(&record).unwrap_or_default().lines().rev() {
        let _ = fs::remove_dir(folder);
    }
    let _ = fs::remove_file(record);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_menu_entry_starts_the_app_and_carries_its_name() {
        let entry = menu_entry(Path::new("/home/me/.devid/app/devid-gui"));
        assert!(entry.starts_with("[Desktop Entry]\n"));
        for line in [
            "Type=Application",
            "Name=Devid",
            "Exec=\"/home/me/.devid/app/devid-gui\"",
            "Icon=dev.devid.app",
            "Terminal=false",
            "Categories=Development;",
            "StartupNotify=true",
            "StartupWMClass=dev.devid.app",
        ] {
            assert!(entry.lines().any(|l| l == line), "{line} is missing in:\n{entry}");
        }
        assert!(entry.ends_with('\n'));
        let path = menu_entry_path(Path::new("/home/me"));
        assert!(path.ends_with(".local/share/applications/dev.devid.app.desktop"), "{}", path.display());
    }

    /// The specification's own cases: `$` becomes `\\$` in the file, and a backslash four of them.
    #[test]
    fn exec_quotes_any_home_folder() {
        let quoted = |p: &str| exec_quote(Path::new(p));
        assert_eq!(quoted("/home/a b/devid-gui"), r#""/home/a b/devid-gui""#);
        assert_eq!(quoted("/home/50%/x"), r#""/home/50%%/x""#);
        assert_eq!(quoted("/home/$a/x"), r#""/home/\\$a/x""#);
        assert_eq!(quoted("/home/`a\"/x"), r#""/home/\\`a\\"/x""#);
        assert_eq!(quoted(r"/home/a\b"), r#""/home/a\\\\b""#);
    }

    #[test]
    fn a_missing_webkitgtk_is_named_for_apt_or_pacman() {
        let ubuntu = |p: &str| p == "/usr/lib/x86_64-linux-gnu/libwebkit2gtk-4.1.so.0";
        assert_eq!(webkit_command_on(ubuntu), None);
        let arch = |p: &str| p == "/usr/lib/libwebkit2gtk-4.1.so.0" || p == PACMAN;
        assert_eq!(webkit_command_on(arch), None);
        // WebKitGTK 6.0, for GTK 4, does not help.
        let other = |p: &str| p == "/usr/lib/x86_64-linux-gnu/libwebkitgtk-6.0.so.4";
        assert_eq!(
            missing_message(webkit_command_on(other).unwrap()),
            "the Devid app opens once WebKitGTK 4.1 is installed: `sudo apt install libwebkit2gtk-4.1-0`"
        );
        assert_eq!(
            missing_message(webkit_command_on(|p| p == PACMAN).unwrap()),
            "the Devid app opens once WebKitGTK 4.1 is installed: `sudo pacman -Syu webkit2gtk-4.1`, \
             which also upgrades the system"
        );
    }

    /// Every file and folder under `dir`, the folders with a slash.
    #[cfg(unix)]
    fn tree(dir: &Path) -> Vec<String> {
        fn walk(dir: &Path, root: &Path, all: &mut Vec<String>) {
            for path in fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()) {
                let name = path.strip_prefix(root).unwrap().display().to_string();
                if path.is_dir() {
                    all.push(format!("{name}/"));
                    walk(&path, root, all);
                } else {
                    all.push(name);
                }
            }
        }
        let mut all = Vec::new();
        walk(dir, dir, &mut all);
        all.sort();
        all
    }

    /// Unix only: Windows opens no folder as a file, which `renew` does.
    #[cfg(unix)]
    #[test]
    fn uninstall_leaves_the_home_folder_as_it_was() {
        let root = std::env::temp_dir().join(format!("devid-linux-app-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let home = root.join("home");
        let paths = Paths { home: home.join(".devid") };
        let icons = folder(&paths).join("icons");
        fs::create_dir_all(&icons).unwrap();
        for size in ["16", "512"] {
            fs::write(icons.join(format!("{size}.png")), size).unwrap();
        }
        // As on Ubuntu's desktop: an empty folder for the user's menu entries, and none for icons.
        fs::create_dir_all(home.join(".local/share/applications")).unwrap();
        let before = tree(&home);

        assert!(checks(&Paths { home: root.join("no-app") }, &home).is_empty(), "no app, nothing to check");
        assert!(!checks(&paths, &home)[0].0, "not in the menu yet");
        // Twice, as setup does after an update.
        for _ in 0..2 {
            add_to_menu(&paths, &home).unwrap();
        }
        assert!(checks(&paths, &home)[0].0);
        assert!(installed(&paths, &home));
        let theme = icon_theme(&home);
        assert_eq!(fs::read_to_string(theme.join("16x16/apps/dev.devid.app.png")).unwrap(), "16");
        assert_eq!(fs::read_to_string(theme.join("512x512/apps/dev.devid.app.png")).unwrap(), "512");
        assert!(fs::read_to_string(menu_entry_path(&home)).unwrap().contains(".devid/app/devid-gui\"\n"));
        fs::create_dir_all(web_view_data(&home).join("localstorage")).unwrap();

        remove_from_menu(&paths, &home);
        assert_eq!(tree(&home), before);

        // What another program added meanwhile stays, with the folders it is in.
        add_to_menu(&paths, &home).unwrap();
        fs::write(theme.join("16x16/apps/other.png"), "").unwrap();
        remove_from_menu(&paths, &home);
        let left: Vec<String> = tree(&home).into_iter().filter(|p| !before.contains(p)).collect();
        assert_eq!(
            left,
            [
                ".local/share/icons/",
                ".local/share/icons/hicolor/",
                ".local/share/icons/hicolor/16x16/",
                ".local/share/icons/hicolor/16x16/apps/",
                ".local/share/icons/hicolor/16x16/apps/other.png",
            ]
        );
        fs::remove_dir_all(&root).unwrap();
    }
}
