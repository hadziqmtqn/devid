//! Sites: parked folders and explicit links resolved into `<name>.<tld>` entries (D-011), each
//! with an app type (D-035): a serving mode filled in by a detected preset, changeable per site.

use crate::config::{App, Config};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Component, Path, PathBuf},
};

/// What the web server does with a site.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Files from the web root; `.php` goes to the site's php-fpm (the behaviour before D-035).
    #[default]
    Php,
    /// Files from the web root; nothing else runs.
    Static,
    /// Everything goes to a dev server on `localhost:<upstream>`, WebSockets included.
    Proxy,
}

impl Mode {
    pub const NAMES: [&'static str; 3] = ["php", "static", "proxy"];

    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "php" => Some(Self::Php),
            "static" => Some(Self::Static),
            "proxy" => Some(Self::Proxy),
            _ => None,
        }
    }
}

/// A framework label that fills in a site's defaults (D-035).
pub struct Preset {
    pub key: &'static str,
    pub label: &'static str,
    pub mode: Mode,
    /// Proxy: the port the framework's dev server uses by default.
    pub upstream: u16,
    /// Static: where the framework's build puts its files.
    pub static_root: &'static str,
}

const fn preset(
    key: &'static str,
    label: &'static str,
    mode: Mode,
    upstream: u16,
    static_root: &'static str,
) -> Preset {
    Preset { key, label, mode, upstream, static_root }
}

/// In detection order (`detect`). "php" is also the fallback when nothing matches.
pub const PRESETS: [Preset; 12] = [
    preset("laravel", "Laravel", Mode::Php, 3000, "."),
    preset("ci4", "CodeIgniter 4", Mode::Php, 3000, "."),
    preset("ci3", "CodeIgniter 3", Mode::Php, 3000, "."),
    preset("symfony", "Symfony", Mode::Php, 3000, "."),
    preset("wordpress", "WordPress", Mode::Php, 3000, "."),
    preset("ghost", "Ghost", Mode::Proxy, 2368, "."),
    preset("php", "PHP", Mode::Php, 3000, "."),
    preset("next", "Next.js", Mode::Proxy, 3000, "out"),
    preset("nuxt", "Nuxt", Mode::Proxy, 3000, ".output/public"),
    preset("node", "Node.js", Mode::Proxy, 3000, "."),
    preset("vite", "Vite", Mode::Proxy, 5173, "dist"),
    preset("static", "Static", Mode::Static, 3000, "."),
];

pub fn find_preset(key: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.key == key)
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Site {
    pub name: String,
    pub host: String,
    pub path: PathBuf,
    /// Web root for php and static: the `root` override, else `<path>/public` when it exists
    /// (php) or the preset's build folder (static); `<path>` for proxy.
    pub docroot: PathBuf,
    /// PHP version actually used: the isolated one or the default.
    pub php: String,
    pub isolated: bool,
    pub linked: bool,
    /// Preset key in force: the owner's choice, else the detected one, else "php".
    pub preset: &'static str,
    /// What detection found, whatever the owner chose.
    pub detected: Option<&'static str>,
    pub mode: Mode,
    /// Proxy: dev server port (override, else `PORT=` in `.env` or Ghost's own config, else the
    /// preset's).
    pub upstream: u16,
    /// Static: unknown paths load /index.html.
    pub spa: bool,
    /// Proxy: send the .test Host and Origin unchanged. On for Ghost, whose login refuses any other.
    pub pass_host: bool,
    /// Also served on http://127.0.0.1:<port> (D-037). The daemon drops it from the web server's
    /// config while another program listens there.
    pub port: Option<u16>,
    /// D-054: the saved command a request starts, for a proxy site that has one marked; None
    /// otherwise, also when the marked command is no longer saved.
    pub on_demand: Option<String>,
    /// Minutes without use before the on-demand command stops; 0 never.
    pub idle_stop: u32,
    /// D-065: a WordPress network in subfolders (`wp_subdir_network`), which nginx and Caddy serve
    /// with WordPress's rules for it; Apache reads its .htaccess.
    pub wp_subdir: bool,
}

impl Site {
    /// D-041: the `PORT` a proxy site's commands get, its dev server port ("Forward to").
    pub fn dev_port(&self) -> Option<u16> {
        (self.mode == Mode::Proxy).then_some(self.upstream)
    }

    /// D-072: Ghost opens its port before it is ready and answers 503 until then. On demand, its
    /// visitors wait for that too (`ondemand::start`).
    pub fn boots_behind_503(&self) -> bool {
        self.preset == "ghost" && self.on_demand.is_some()
    }
}

/// D-054: forget `on_demand` (and its `idle_stop`) for sites where it no longer applies: the site
/// is not a proxy site any more, or the command was removed. A linked folder that cannot be read,
/// such as one on a disk that is not mounted, looks like a PHP site but says nothing about the type.
/// Returns the sites it changed.
pub fn drop_stale_on_demand(config: &mut Config) -> Vec<String> {
    let stale = |s: &Site| {
        let Some(app) = config.apps.get(&s.name) else { return false };
        let Some(command) = &app.on_demand else { return false };
        let type_known = || app.mode.is_some() || app.preset.is_some() || fs::read_dir(&s.path).is_ok();
        s.on_demand.is_none() && (!app.commands.iter().any(|c| c.name == *command) || type_known())
    };
    let stale: Vec<String> = resolve(config).into_iter().filter(|s| stale(s)).map(|s| s.name).collect();
    for name in &stale {
        if let Some(app) = config.apps.get_mut(name) {
            (app.on_demand, app.idle_stop) = (None, None);
            if app.is_empty() {
                config.apps.remove(name);
            }
        }
    }
    stale
}

/// Keys of the given top-level objects in a JSON file (dependencies, scripts…); empty if unreadable.
fn json_keys(file: &Path, sections: &[&str]) -> BTreeSet<String> {
    let Ok(text) = fs::read_to_string(file) else { return BTreeSet::new() };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else { return BTreeSet::new() };
    sections.iter().filter_map(|s| value[*s].as_object()).flat_map(|o| o.keys().cloned()).collect()
}

/// The preset a project's files point to, checked in `PRESETS` order; None when nothing matches.
/// It only reads marker files and never runs anything from the project.
pub fn detect(dir: &Path) -> Option<&'static str> {
    let has = |f: &str| dir.join(f).exists();
    let composer = json_keys(&dir.join("composer.json"), &["require", "require-dev"]);
    if has("artisan") && composer.contains("laravel/framework") {
        return Some("laravel");
    }
    if has("spark") {
        return Some("ci4");
    }
    if has("system/CodeIgniter.php") || has("system/core/CodeIgniter.php") {
        return Some("ci3");
    }
    if has("bin/console") && composer.contains("symfony/framework-bundle") {
        return Some("symfony");
    }
    if has("wp-config.php") || has("wp-load.php") {
        return Some("wordpress");
    }
    if ghost_config(dir).is_some() {
        return Some("ghost");
    }
    if has("composer.json") || has("index.php") || has("public/index.php") {
        return Some("php");
    }
    if has("package.json") {
        let deps = json_keys(&dir.join("package.json"), &["dependencies", "devDependencies"]);
        let scripts = json_keys(&dir.join("package.json"), &["scripts"]);
        let any = |names: &[&str]| names.iter().any(|n| deps.contains(*n));
        if any(&["next"]) {
            return Some("next");
        }
        if any(&["nuxt"]) {
            return Some("nuxt");
        }
        if any(&["express", "fastify", "koa", "hono"]) {
            return Some("node");
        }
        if any(&["vite"]) {
            return Some("vite");
        }
        if scripts.contains("dev") || scripts.contains("start") {
            return Some("node");
        }
    }
    if has("index.html") {
        return Some("static");
    }
    None
}

/// The config of a Ghost that Ghost-CLI installed in `dir` (D-072), and the `NODE_ENV` that has Ghost
/// read it: a local install's is `config.development.json`.
pub fn ghost_config(dir: &Path) -> Option<(PathBuf, &'static str)> {
    if !dir.join(".ghost-cli").is_file() || !dir.join("current/index.js").is_file() {
        return None;
    }
    let config = |env: &str| dir.join(format!("config.{env}.json"));
    ["development", "production"].into_iter().map(|env| (config(env), env)).find(|(file, _)| file.is_file())
}

/// The port in a Ghost's own config, which it listens on.
fn ghost_port(dir: &Path) -> Option<u16> {
    let config: serde_json::Value = serde_json::from_str(&fs::read_to_string(ghost_config(dir)?.0).ok()?).ok()?;
    config["server"]["port"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0)
}

/// D-065: whether `wp-config.php` makes a WordPress network in subfolders: `MULTISITE` on and
/// `SUBDOMAIN_INSTALL` not, as WP-CLI writes them (`define( 'MULTISITE', true );`). Only that file
/// is read, and nothing in it runs.
pub fn wp_subdir_network(dir: &Path) -> bool {
    let Ok(text) = fs::read_to_string(dir.join("wp-config.php")) else { return false };
    let flat: String = text
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| if c == '"' { '\'' } else { c })
        .collect::<String>()
        .to_lowercase();
    flat.contains("define('multisite',true)") && !flat.contains("define('subdomain_install',true)")
}

/// `PORT=<n>` in the project's `.env`, the port its dev server listens on. Only that line is read.
fn env_port(dir: &Path) -> Option<u16> {
    let text = fs::read_to_string(dir.join(".env")).ok()?;
    text.lines().find_map(|l| {
        let value = l.trim().strip_prefix("export ").unwrap_or(l.trim()).strip_prefix("PORT=")?;
        value.trim().trim_matches(|c| c == '"' || c == '\'').parse().ok().filter(|p| *p > 0)
    })
}

/// D-056: how a Laravel site's Vite dev server gets HTTPS.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "tls", rename_all = "snake_case")]
pub enum ViteTls {
    /// Devid sets `VITE_DEV_SERVER_KEY` and `VITE_DEV_SERVER_CERT` on the site's commands.
    Devid,
    /// The project sets them itself.
    Own,
    /// `APP_URL` is missing or names another host, so Vite stays on plain HTTP, which Safari
    /// blocks on an HTTPS page. `want` is the value that would fix it.
    AppUrl { app_url: Option<String>, want: String },
}

/// The `.env` files Vite reads for `vite` (development mode), later ones winning.
const VITE_ENV_FILES: [&str; 4] = [".env", ".env.local", ".env.development", ".env.development.local"];

/// D-056: None unless `site` is a PHP site whose package.json uses laravel-vite-plugin. Reads
/// only `APP_URL`, `VITE_DEV_SERVER_KEY` and `VITE_DEV_SERVER_CERT` from the files Vite reads.
pub fn vite_tls(site: &Site) -> Option<ViteTls> {
    if site.mode != Mode::Php
        || !json_keys(&site.path.join("package.json"), &["dependencies", "devDependencies"])
            .contains("laravel-vite-plugin")
    {
        return None;
    }
    let mut vars: BTreeMap<&str, String> = BTreeMap::new();
    for file in VITE_ENV_FILES {
        let Ok(text) = fs::read_to_string(site.path.join(file)) else { continue };
        for line in text.lines() {
            let line = line.trim();
            let line = line.strip_prefix("export ").unwrap_or(line);
            for key in ["APP_URL", "VITE_DEV_SERVER_KEY", "VITE_DEV_SERVER_CERT"] {
                if let Some(value) = line.strip_prefix(key).and_then(|r| r.strip_prefix('=')) {
                    vars.insert(key, value.trim().trim_matches(|c| c == '"' || c == '\'').to_string());
                }
            }
        }
    }
    let set = |key: &str| vars.get(key).is_some_and(|v| !v.is_empty());
    if set("VITE_DEV_SERVER_KEY") || set("VITE_DEV_SERVER_CERT") {
        return Some(ViteTls::Own);
    }
    let app_url = vars.remove("APP_URL").filter(|v| !v.is_empty());
    match app_url.as_deref().and_then(url_host) {
        Some(host) if host.eq_ignore_ascii_case(&site.host) => Some(ViteTls::Devid),
        _ => Some(ViteTls::AppUrl { app_url, want: format!("https://{}", site.host) }),
    }
}

/// The host of an http(s) URL, port included, as JavaScript's `URL.host` gives it (the plugin
/// listens on that host, so a port there makes Vite fail to start).
fn url_host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    (!host.is_empty()).then_some(host)
}

/// Ghost in the foreground, on every system.
pub const GHOST_COMMAND: &str = "node current/index.js";

/// Commands a site could run (D-036), as (name, shell line): package.json scripts named dev*,
/// start* or watch*, with the package manager its lockfile shows, and Laravel's workers. Only
/// suggestions: nothing runs until the owner saves one and starts it.
pub fn suggest_commands(dir: &Path, preset: &str) -> Vec<(String, String)> {
    let has = |f: &str| dir.join(f).exists();
    let pm = match () {
        _ if has("pnpm-lock.yaml") => "pnpm",
        _ if has("yarn.lock") => "yarn",
        _ if has("bun.lock") || has("bun.lockb") => "bun",
        _ => "npm",
    };
    let mut out: Vec<(String, String)> = json_keys(&dir.join("package.json"), &["scripts"])
        .into_iter()
        .filter(|s| ["dev", "start", "watch"].iter().any(|p| s.starts_with(p)))
        .map(|s| (s.clone(), format!("{pm} run {s}")))
        .collect();
    if preset == "ghost" {
        // Not `ghost start`, which leaves the terminal: Devid could neither see nor stop it (D-072).
        out.push(("dev".into(), GHOST_COMMAND.into()));
    }
    if preset == "laravel" {
        out.push(("queue".into(), "php artisan queue:work".into()));
        out.push(("schedule".into(), "php artisan schedule:work".into()));
        if json_keys(&dir.join("composer.json"), &["require", "require-dev"]).contains("laravel/reverb") {
            out.push(("reverb".into(), "php artisan reverb:start".into()));
        }
    }
    out
}

/// A web root override must stay inside the project: relative, without `..`.
pub fn safe_root(root: &str) -> bool {
    !root.is_empty() && Path::new(root).components().all(|c| matches!(c, Component::Normal(_) | Component::CurDir))
}

/// The site's app type: the owner's overrides over the detected preset's defaults.
fn app_type(path: &Path, app: Option<&App>) -> (Option<&'static str>, &'static Preset, Mode) {
    let detected = detect(path);
    let chosen = app.and_then(|a| a.preset.as_deref()).and_then(find_preset);
    let preset = chosen
        .or_else(|| detected.and_then(find_preset))
        .unwrap_or_else(|| find_preset("php").expect("the php preset exists"));
    let mode = app.and_then(|a| a.mode.as_deref()).and_then(Mode::parse).unwrap_or(preset.mode);
    (detected, preset, mode)
}

/// DNS label rules, so a folder name can never inject into nginx config or a hostname.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 63
        && !name.starts_with('-')
        && !name.ends_with('-')
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A folder name as a site name: lowercased, `_`/`.`/spaces become `-`. None if still invalid.
pub fn name_from_folder(folder: &str) -> Option<String> {
    let name: String =
        folder.to_lowercase().chars().map(|c| if c == '_' || c == '.' || c == ' ' { '-' } else { c }).collect();
    valid_name(&name).then_some(name)
}

/// All sites, sorted by name. Unreadable parked folders and invalid names are skipped, not fatal.
pub fn resolve(config: &Config) -> Vec<Site> {
    let mut found: BTreeMap<String, (PathBuf, bool)> = BTreeMap::new();
    for parked in &config.parked {
        let Ok(entries) = fs::read_dir(parked) else { continue };
        for entry in entries.flatten() {
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            let ignored = config.ignored.iter().any(|i| Path::new(i) == path);
            if hidden || ignored || !path.is_dir() {
                continue;
            }
            if let Some(name) = name_from_folder(&entry.file_name().to_string_lossy()) {
                found.entry(name).or_insert((path, false));
            }
        }
    }
    for (name, path) in &config.links {
        found.insert(name.clone(), (PathBuf::from(path), true));
    }

    found
        .into_iter()
        .map(|(name, (path, linked))| {
            let isolated = config.isolated.get(&name);
            let app = config.apps.get(&name);
            let (detected, preset, mode) = app_type(&path, app);
            let root = app.and_then(|a| a.root.as_deref()).filter(|r| safe_root(r));
            let public = path.join("public");
            let docroot = match (mode, root) {
                (Mode::Proxy, _) => path.clone(),
                (_, Some(r)) => path.join(r),
                (Mode::Static, None) => path.join(preset.static_root),
                (Mode::Php, None) if public.is_dir() => public,
                (Mode::Php, None) => path.clone(),
            };
            // Here `.env` is read only for proxy sites, and only its PORT line (`vite_tls` reads
            // APP_URL for a PHP site's commands, D-056).
            let upstream = match mode {
                Mode::Proxy => app
                    .and_then(|a| a.upstream)
                    .or_else(|| env_port(&path))
                    .or_else(|| (preset.key == "ghost").then(|| ghost_port(&path)).flatten())
                    .unwrap_or(preset.upstream),
                _ => app.and_then(|a| a.upstream).unwrap_or(preset.upstream),
            };
            Site {
                host: format!("{name}.{}", config.tld),
                // Collecting the components drops "." ("<path>/." becomes "<path>").
                docroot: docroot.components().collect(),
                php: isolated.cloned().unwrap_or_else(|| config.default_php.clone()),
                isolated: isolated.is_some(),
                linked,
                preset: preset.key,
                detected,
                mode,
                upstream,
                spa: app.and_then(|a| a.spa).unwrap_or(preset.key == "vite"),
                pass_host: app.and_then(|a| a.pass_host).unwrap_or(preset.key == "ghost"),
                port: app.and_then(|a| a.port),
                on_demand: app
                    .and_then(|a| a.on_demand.clone())
                    .filter(|c| mode == Mode::Proxy && app.is_some_and(|a| a.commands.iter().any(|x| x.name == *c))),
                idle_stop: app.and_then(|a| a.idle_stop).unwrap_or(crate::config::DEFAULT_IDLE_STOP),
                wp_subdir: mode == Mode::Php && preset.key == "wordpress" && wp_subdir_network(&path),
                name,
                path,
            }
        })
        .collect()
}

/// D-042: a proxy site Devid has nothing saved for (no `[apps.<site>]` in `known`) and no `PORT`
/// in `.env`, nor a port in Ghost's own config, forwards to its type's default port. When another
/// site already forwards there, it gets the next port no site uses and `busy` does not report, saved
/// as its upstream so it never moves again. Older folders keep the default, so a new project never moves an existing one.
/// Returns the sites it moved.
pub fn spread_ports(known: &Config, config: &mut Config, busy: impl Fn(u16) -> bool) -> Vec<(String, u16)> {
    let sites = resolve(config);
    let movable = |s: &Site| {
        s.mode == Mode::Proxy
            && !known.apps.contains_key(&s.name)
            && config.apps.get(&s.name).and_then(|a| a.upstream).is_none()
            && env_port(&s.path).is_none()
            && (s.preset != "ghost" || ghost_port(&s.path).is_none())
    };
    let mut taken: BTreeSet<u16> = sites
        .iter()
        .filter(|s| s.mode == Mode::Proxy && !movable(s))
        .map(|s| s.upstream)
        .chain(sites.iter().filter_map(|s| s.port))
        .collect();
    let mut candidates: Vec<&Site> = sites.iter().filter(|s| movable(s)).collect();
    candidates.sort_by_key(|s| (fs::metadata(&s.path).and_then(|m| m.created()).ok(), s.name.clone()));
    let mut moved = Vec::new();
    for s in candidates {
        if taken.insert(s.upstream) {
            continue;
        }
        let Some(free) = (s.upstream..=u16::MAX).find(|p| !taken.contains(p) && !busy(*p)) else { continue };
        taken.insert(free);
        config.apps.entry(s.name.clone()).or_default().upstream = Some(free);
        moved.push((s.name.clone(), free));
    }
    moved
}

/// The site name an ignored folder had (D-029): its folder name as a site name.
pub fn ignored_name(path: &str) -> String {
    let folder = Path::new(path).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    name_from_folder(&folder).unwrap_or(folder)
}

/// The site whose folder contains `dir` (deepest match), for commands run inside a project.
pub fn find_by_dir<'a>(sites: &'a [Site], dir: &Path) -> Option<&'a Site> {
    sites.iter().filter(|s| dir.starts_with(&s.path)).max_by_key(|s| s.path.components().count())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wordpress_networks_in_subfolders() {
        let dir = std::env::temp_dir().join(format!("devid-wpms-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let config = |text: &str| {
            fs::write(dir.join("wp-config.php"), text).unwrap();
            wp_subdir_network(&dir)
        };
        // As WP-CLI writes them (D-065), and as people type them.
        assert!(config("<?php\ndefine( 'MULTISITE', true );\ndefine( 'SUBDOMAIN_INSTALL', false );\n"));
        assert!(config("<?php define(\"MULTISITE\",TRUE);"), "no SUBDOMAIN_INSTALL means subfolders");
        assert!(!config("<?php\ndefine( 'MULTISITE', true );\ndefine( 'SUBDOMAIN_INSTALL', true );\n"));
        assert!(!config("<?php\ndefine( 'WP_ALLOW_MULTISITE', true );\n"), "allowed, not set up yet");
        assert!(!config("<?php\ndefine( 'DB_NAME', 'shop' );\n"), "one site");
        fs::remove_dir_all(&dir).unwrap();
        assert!(!wp_subdir_network(&dir), "no wp-config.php");
    }

    #[test]
    fn names() {
        assert!(valid_name("erdbpro-saas"));
        assert!(!valid_name("bad name"));
        assert!(!valid_name("evil;}"));
        assert!(!valid_name("-x"));
        assert_eq!(name_from_folder("My_App.v2").as_deref(), Some("my-app-v2"));
        assert_eq!(name_from_folder("caf\u{e9}"), None);
    }

    #[test]
    fn resolve_parked_links_and_isolation() {
        let root = std::env::temp_dir().join(format!("devid-sites-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        for dir in ["parked/blog/public", "parked/api", "parked/.hidden", "parked/Bad Name!", "elsewhere/shop"] {
            fs::create_dir_all(root.join(dir)).unwrap();
        }
        fs::write(root.join("parked/notes.txt"), b"").unwrap();

        let config = Config {
            parked: vec![root.join("parked").display().to_string(), "/does/not/exist".into()],
            links: [
                ("shop".to_string(), root.join("elsewhere/shop").display().to_string()),
                ("api".to_string(), root.join("elsewhere/shop").display().to_string()),
            ]
            .into(),
            isolated: [("blog".to_string(), "8.4".to_string())].into(),
            ..Config::default()
        };
        let sites = resolve(&config);
        let names: Vec<&str> = sites.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["api", "blog", "shop"], "hidden, files and invalid names skipped");

        let blog = &sites[1];
        assert_eq!(blog.host, "blog.test");
        assert_eq!(blog.docroot, root.join("parked/blog/public"));
        assert_eq!((blog.php.as_str(), blog.isolated, blog.linked), ("8.4", true, false));

        let api = &sites[0];
        assert!(api.linked, "a link overrides the parked folder with the same name");
        assert_eq!(api.docroot, root.join("elsewhere/shop"));
        assert_eq!(api.php, "8.5");

        assert_eq!(find_by_dir(&sites, &root.join("parked/blog/public/css")).unwrap().name, "blog");
        assert!(find_by_dir(&sites, &root).is_none());

        // An ignored parked folder is skipped (D-029); a link of the same name still wins.
        let ignored = Config { ignored: vec![root.join("parked/blog").display().to_string()], ..config.clone() };
        let names: Vec<String> = resolve(&ignored).into_iter().map(|s| s.name).collect();
        assert_eq!(names, ["api", "shop"]);
        assert_eq!(ignored_name(&root.join("parked/My_App").display().to_string()), "my-app");

        fs::remove_dir_all(&root).unwrap();
    }

    /// A folder that is away (moved, or on a disk that is not mounted) says nothing about the site's
    /// type, so only the settings can end on-demand then.
    #[test]
    fn on_demand_stays_while_the_folder_is_away() {
        use crate::config::{App, AppCommand};
        let root = std::env::temp_dir().join(format!("devid-ondemand-away-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let web = root.join("web");
        fs::create_dir_all(&web).unwrap();
        fs::write(web.join("package.json"), r#"{"devDependencies": {"vite": "^6"}}"#).unwrap();
        let app = App {
            commands: vec![AppCommand { name: "dev".into(), run: "npm run dev".into() }],
            on_demand: Some("dev".into()),
            idle_stop: Some(5),
            ..App::default()
        };
        let with = |app: &App| Config {
            links: [("web".to_string(), web.display().to_string())].into(),
            apps: [("web".to_string(), app.clone())].into(),
            ..Config::default()
        };
        let on_demand = |config: &Config| resolve(config)[0].on_demand.clone();

        let mut config = with(&app);
        assert_eq!(on_demand(&config).as_deref(), Some("dev"), "a detected Vite project");
        fs::rename(&web, root.join("away")).unwrap();
        assert_eq!(on_demand(&config), None, "nothing to start");
        assert!(drop_stale_on_demand(&mut config).is_empty());
        assert_eq!(config, with(&app));

        // What the settings alone decide still counts.
        for gone in [
            App { commands: Vec::new(), ..app.clone() },
            App { mode: Some("static".into()), ..app.clone() },
            App { preset: Some("laravel".into()), ..app.clone() },
        ] {
            assert_eq!(drop_stale_on_demand(&mut with(&gone)), ["web"], "{gone:?}");
        }

        // The folder is back: on demand as before, until it holds another kind of project.
        fs::rename(root.join("away"), &web).unwrap();
        assert_eq!(on_demand(&config).as_deref(), Some("dev"));
        fs::remove_file(web.join("package.json")).unwrap();
        assert_eq!(drop_stale_on_demand(&mut config), ["web"]);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn on_demand_needs_a_proxy_site_and_its_command() {
        use crate::config::{App, AppCommand};
        let root = std::env::temp_dir().join(format!("devid-ondemand-sites-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let dev = AppCommand { name: "dev".into(), run: "npm run dev".into() };
        let app = |mode: &str, commands: Vec<AppCommand>| App {
            mode: Some(mode.into()),
            upstream: Some(4321),
            commands,
            on_demand: Some("dev".into()),
            idle_stop: Some(5),
            ..App::default()
        };
        let mut config = Config {
            links: ["front", "blog", "gone"].map(|n| (n.to_string(), root.display().to_string())).into(),
            apps: [
                ("front".to_string(), app("proxy", vec![dev.clone()])),
                ("blog".to_string(), app("php", vec![dev.clone()])),
                ("gone".to_string(), app("proxy", Vec::new())),
            ]
            .into(),
            ..Config::default()
        };
        let sites = resolve(&config);
        let front = sites.iter().find(|s| s.name == "front").unwrap();
        assert_eq!((front.on_demand.as_deref(), front.idle_stop), (Some("dev"), 5));
        assert!(sites.iter().filter(|s| s.name != "front").all(|s| s.on_demand.is_none()), "php site, no command");

        assert_eq!(drop_stale_on_demand(&mut config), ["blog", "gone"]);
        assert_eq!(config.apps["front"].on_demand.as_deref(), Some("dev"));
        assert_eq!((config.apps["blog"].on_demand.as_ref(), config.apps["blog"].idle_stop), (None, None));
        assert_eq!(config.apps["blog"].commands, [dev], "the command stays");
        assert!(drop_stale_on_demand(&mut config).is_empty());
        let default =
            Config { apps: [("front".to_string(), App { idle_stop: None, ..app("proxy", vec![]) })].into(), ..config };
        assert!(resolve(&default).iter().all(|s| s.idle_stop == crate::config::DEFAULT_IDLE_STOP));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn spread_ports_moves_only_new_sites_on_a_taken_port() {
        let root = std::env::temp_dir().join(format!("devid-spread-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        // Created in this order, so the older folder of a pair keeps the default port.
        for (name, dep) in [("used", "next"), ("vold", "vite"), ("env", "next"), ("zeta", "next"), ("avite", "vite")] {
            fs::create_dir_all(root.join("p").join(name)).unwrap();
            fs::write(
                root.join("p").join(name).join("package.json"),
                format!(r#"{{"dependencies": {{"{dep}": "1"}}}}"#),
            )
            .unwrap();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        if fs::metadata(root.join("p/used")).and_then(|m| m.created()).is_err() {
            return; // shortcut: no folder birth times on this file system, so no order to check.
        }
        fs::write(root.join("p/env/.env"), "PORT=3001\n").unwrap();
        let cmd = || App {
            commands: vec![crate::config::AppCommand { name: "dev".into(), run: "x".into() }],
            ..App::default()
        };
        let mut known = Config { parked: vec![root.join("p").display().to_string()], ..Config::default() };
        known.apps.insert("used".into(), cmd());
        // This change saves zeta's first command: it is still new to Devid.
        let mut config = known.clone();
        config.apps.insert("zeta".into(), cmd());

        let moved = spread_ports(&known, &mut config, |p| p == 3002);
        assert_eq!(moved, [("zeta".to_string(), 3003), ("avite".to_string(), 5174)]);
        assert_eq!(config.apps["zeta"].upstream, Some(3003));
        assert_eq!(config.apps["zeta"].commands.len(), 1, "its command stays");
        assert_eq!(config.apps["used"].upstream, None, "a site with settings keeps its port");
        assert!(!config.apps.contains_key("vold"), "the older Vite folder keeps 5173, unsaved");
        assert!(!config.apps.contains_key("env"), ".env's PORT is the project's choice");
        assert!(spread_ports(&config.clone(), &mut config, |_| false).is_empty(), "nothing moves twice");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn app_types_detected_and_overridden() {
        let root = std::env::temp_dir().join(format!("devid-apps-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let file = |rel: &str, text: &str| {
            let p = root.join("p").join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        };
        file("lara/artisan", "");
        file("lara/composer.json", r#"{"require": {"laravel/framework": "^12"}}"#);
        fs::create_dir_all(root.join("p/lara/public")).unwrap();
        file("ci3/system/core/CodeIgniter.php", "");
        file("wp/wp-config.php", "");
        file("pma/composer.json", "{}");
        file("pma/package.json", r#"{"devDependencies": {"vite": "^6"}}"#);
        file("erd/package.json", r#"{"dependencies": {"express": "^5"}, "devDependencies": {"vite": "^8"}}"#);
        file("erd/.env", "APP_URL=https://x\nexport PORT=\"3010\"\n");
        file("vt/package.json", r#"{"devDependencies": {"vite": "^6"}}"#);
        file("nx/package.json", r#"{"dependencies": {"next": "16"}}"#);
        file("docs/package.json", r#"{"scripts": {"dev": "x"}}"#);
        file("lp/index.html", "");
        fs::create_dir_all(root.join("p/lp/public")).unwrap();
        file("rust/Cargo.toml", "");

        let mut config = Config { parked: vec![root.join("p").display().to_string()], ..Config::default() };
        let get = |config: &Config, name: &str| resolve(config).into_iter().find(|s| s.name == name).unwrap();
        let summary = |s: &Site| (s.preset, s.detected, s.mode);
        assert_eq!(summary(&get(&config, "lara")), ("laravel", Some("laravel"), Mode::Php));
        assert_eq!(get(&config, "lara").docroot, root.join("p/lara/public"));
        assert_eq!(summary(&get(&config, "ci3")), ("ci3", Some("ci3"), Mode::Php));
        assert_eq!(summary(&get(&config, "wp")), ("wordpress", Some("wordpress"), Mode::Php));
        assert_eq!(
            summary(&get(&config, "pma")),
            ("php", Some("php"), Mode::Php),
            "composer.json wins over package.json"
        );
        let erd = get(&config, "erd");
        assert_eq!((summary(&erd), erd.upstream), (("node", Some("node"), Mode::Proxy), 3010), "PORT from .env");
        assert_eq!(erd.docroot, root.join("p/erd"));
        let vt = get(&config, "vt");
        assert_eq!((summary(&vt), vt.upstream, vt.spa), (("vite", Some("vite"), Mode::Proxy), 5173, true));
        assert_eq!(summary(&get(&config, "nx")), ("next", Some("next"), Mode::Proxy));
        assert_eq!(summary(&get(&config, "docs")), ("node", Some("node"), Mode::Proxy));
        let lp = get(&config, "lp");
        assert_eq!((summary(&lp), lp.docroot.clone()), (("static", Some("static"), Mode::Static), root.join("p/lp")));
        let rust = get(&config, "rust");
        assert_eq!(
            (summary(&rust), rust.docroot.clone()),
            (("php", None, Mode::Php), root.join("p/rust")),
            "as before"
        );

        // Overrides: a mode keeps the preset; a preset brings its own mode; a root may not leave the project.
        config.apps.insert("vt".into(), App { mode: Some("static".into()), ..App::default() });
        config
            .apps
            .insert("erd".into(), App { preset: Some("vite".into()), root: Some("../x".into()), ..App::default() });
        config.apps.insert("lp".into(), App { root: Some("./public".into()), spa: Some(true), ..App::default() });
        let vt = get(&config, "vt");
        assert_eq!(
            (vt.preset, vt.mode, vt.docroot.clone(), vt.spa),
            ("vite", Mode::Static, root.join("p/vt/dist"), true)
        );
        let erd = get(&config, "erd");
        assert_eq!((erd.preset, erd.detected, erd.mode, erd.upstream), ("vite", Some("node"), Mode::Proxy, 3010));
        let lp = get(&config, "lp");
        assert_eq!((lp.docroot.clone(), lp.spa), (root.join("p/lp/public"), true));

        assert!(safe_root(".") && safe_root("public") && safe_root("./dist/app"));
        assert!(!safe_root("") && !safe_root("../x") && !safe_root("/etc") && !safe_root("a/../../b"));

        // Command suggestions (D-036): dev/start/watch scripts with the lockfile's package manager.
        file("erd/package.json", r#"{"scripts": {"dev:pg:local": "x", "build": "x", "start": "x"}}"#);
        file("erd/pnpm-lock.yaml", "");
        let erd: Vec<String> =
            suggest_commands(&root.join("p/erd"), "node").into_iter().map(|(n, r)| format!("{n}={r}")).collect();
        assert_eq!(erd, ["dev:pg:local=pnpm run dev:pg:local", "start=pnpm run start"]);
        let lara: Vec<String> = suggest_commands(&root.join("p/lara"), "laravel").into_iter().map(|(n, _)| n).collect();
        assert_eq!(lara, ["queue", "schedule"], "reverb only when the app requires laravel/reverb");
        assert!(suggest_commands(&root.join("p/rust"), "php").is_empty());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn ghost_is_found_by_its_install() {
        let root = std::env::temp_dir().join(format!("devid-ghost-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let put = |site: &str, port: u16| {
            let dir = root.join(site);
            fs::create_dir_all(dir.join("current")).unwrap();
            fs::write(dir.join("current/index.js"), "").unwrap();
            fs::write(dir.join(".ghost-cli"), "{}").unwrap();
            let config = format!(r#"{{"url": "http://localhost:{port}", "server": {{"port": {port}}}}}"#);
            fs::write(dir.join("config.development.json"), config).unwrap();
            dir
        };
        let blog = put("blog", 2368);
        put("news", 2368);
        put("shop", 2371);
        let known = Config { parked: vec![root.display().to_string()], ..Config::default() };
        let get = |config: &Config, name: &str| resolve(config).into_iter().find(|s| s.name == name).unwrap();

        let shop = get(&known, "shop");
        assert_eq!((shop.preset, shop.detected, shop.mode), ("ghost", Some("ghost"), Mode::Proxy));
        assert_eq!(shop.upstream, 2371, "the port in its own config");
        assert!(shop.pass_host, "its login refuses another Host");
        assert!(!shop.boots_behind_503(), "nobody waits for a Ghost that Devid does not start");
        assert_eq!(suggest_commands(&blog, "ghost"), [("dev".to_string(), GHOST_COMMAND.to_string())]);

        // Devid never moves a Ghost off the port that its own config names.
        let mut config = known.clone();
        assert!(spread_ports(&known, &mut config, |_| false).is_empty());

        config.apps.insert(
            "blog".into(),
            App { upstream: Some(2400), pass_host: Some(false), on_demand: Some("dev".into()), ..App::default() },
        );
        config
            .apps
            .get_mut("blog")
            .unwrap()
            .commands
            .push(crate::config::AppCommand { name: "dev".into(), run: GHOST_COMMAND.into() });
        let site = get(&config, "blog");
        assert_eq!((site.upstream, site.pass_host, site.boots_behind_503()), (2400, false, true));

        assert_eq!(ghost_config(&blog).unwrap(), (blog.join("config.development.json"), "development"));
        fs::rename(blog.join("config.development.json"), blog.join("config.production.json")).unwrap();
        assert_eq!(ghost_config(&blog).unwrap().1, "production");
        fs::remove_file(blog.join(".ghost-cli")).unwrap();
        assert_eq!(detect(&blog), None, "a theme's folder, or Ghost's own source, is no Ghost site");
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn vite_tls_from_env() {
        let root = std::env::temp_dir().join(format!("devid-vite-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let site = Site {
            name: "shop".into(),
            host: "shop.test".into(),
            path: root.clone(),
            mode: Mode::Php,
            ..Site::default()
        };
        let write = |file: &str, text: &str| fs::write(root.join(file), text).unwrap();
        let fix = |app_url: Option<&str>| ViteTls::AppUrl {
            app_url: app_url.map(String::from),
            want: "https://shop.test".into(),
        };

        write(".env", "APP_URL=https://shop.test\n");
        assert_eq!(vite_tls(&site), None, "no package.json");
        write("package.json", r#"{"devDependencies": {"vite": "^8"}}"#);
        assert_eq!(vite_tls(&site), None, "Vite without laravel-vite-plugin");
        write("package.json", r#"{"devDependencies": {"vite": "^8", "laravel-vite-plugin": "^3"}}"#);
        assert_eq!(vite_tls(&site), Some(ViteTls::Devid));
        assert_eq!(vite_tls(&Site { mode: Mode::Proxy, ..site.clone() }), None, "only PHP sites");

        write(".env", "APP_NAME=Shop\nexport APP_URL=\"http://SHOP.test/\"\n");
        assert_eq!(vite_tls(&site), Some(ViteTls::Devid), "quoted, export, http and case are fine");
        write(".env", "APP_URL=http://localhost:8000\n");
        assert_eq!(vite_tls(&site), Some(fix(Some("http://localhost:8000"))), "another host");
        write(".env", "APP_URL=https://shop.test:8443\n");
        assert_eq!(vite_tls(&site), Some(fix(Some("https://shop.test:8443"))), "a port: Vite would listen on it");
        write(".env", "APP_NAME=Shop\nAPP_URL=\n");
        assert_eq!(vite_tls(&site), Some(fix(None)), "empty");
        fs::remove_file(root.join(".env")).unwrap();
        assert_eq!(vite_tls(&site), Some(fix(None)), "no .env yet");

        write(".env", "APP_URL=http://localhost\n");
        write(".env.development", "APP_URL=https://shop.test\n");
        assert_eq!(vite_tls(&site), Some(ViteTls::Devid), "a later file wins, as in Vite");
        write(".env.local", "VITE_DEV_SERVER_CERT=/certs/shop.crt\n");
        assert_eq!(vite_tls(&site), Some(ViteTls::Own), "the project's own certificate");
        fs::remove_dir_all(&root).unwrap();
    }
}
