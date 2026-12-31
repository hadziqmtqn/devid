//! `~/.devid/config.toml`: the owner's choices. Created with defaults on first start.

use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, io, path::Path};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Top-level domain for sites (`<name>.test`).
    pub tld: String,
    /// Active web server: nginx (default, D-015), caddy or apache.
    pub server: String,
    /// PHP version for sites without their own (D-009, D-062: 8.3 to 8.6).
    pub default_php: String,
    // shortcut: high port until the M5 helper redirects 80/443.
    /// Port the web server listens on (127.0.0.1 only).
    pub http_port: u16,
    /// HTTPS port (127.0.0.1 only), with certificates from the Devid CA.
    pub https_port: u16,
    /// UDP port of the daemon's DNS responder for `.<tld>` (127.0.0.1 only).
    pub dns_port: u16,
    /// Folders whose subfolders each become `<name>.<tld>` (D-011).
    pub parked: Vec<String>,
    /// Explicit sites: name -> folder. A link wins over a parked folder of the same name.
    pub links: BTreeMap<String, String>,
    /// Per-site PHP version: site name -> version.
    pub isolated: BTreeMap<String, String>,
    /// Folders of parked sites the owner removed (D-029): not served; the folders stay as they are.
    pub ignored: Vec<String>,
    /// Start nginx and php-fpm when the daemon starts, at login (D-031). Off: they wait for
    /// `devid start all`, also after the daemon restarts.
    pub autostart: bool,
    /// Minutes between automatic update checks (D-028); 0 turns them off.
    pub update_check_minutes: u32,
    /// Per-site changes to the detected app type (D-035): site name -> overrides.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub apps: BTreeMap<String, App>,
    /// Mail (D-049): Mailpit catches the mail apps send.
    pub mail: Mail,
    /// Databases (D-061): one server per engine ("mysql", "mariadb", "postgresql", "mongodb",
    /// "valkey"), off until `devid db start` starts it.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub databases: BTreeMap<String, Database>,
    /// Node.js, Bun and pnpm (D-072): whose copy is the default, and the sites with a Node.js of
    /// their own choice.
    #[serde(skip_serializing_if = "Node::is_empty")]
    pub node: Node,
}

/// `[node]` (D-072). A default that is not set yet is decided by the first install: the user's own
/// copy where there is one, else Devid's.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Node {
    /// `OWN`, or the series ("26") that `node` in a terminal and a site's commands get.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub default: String,
    /// `OWN` or `DEVIDS`: whose `bun` a terminal gets.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub bun: String,
    /// The same for pnpm.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pnpm: String,
    /// The same for Yarn. Unset, it goes with the default Node.js.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub yarn: String,
    /// Site name -> series, set with `devid node use <series> --site <name>`.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub sites: BTreeMap<String, String>,
}

/// The user's own copy (nvm's, Homebrew's…), which Devid leaves as it is.
pub const OWN: &str = "own";
/// Devid's copy of Bun, pnpm or Yarn, which have no series.
pub const DEVIDS: &str = "devid";

impl Node {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `[databases.<engine>]`: which series Devid runs, on which port, and whether it runs (D-061).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Database {
    /// The series in use ("8.4", "18", "8.0").
    pub series: String,
    /// On 127.0.0.1: the engine's usual port, or the next free one, chosen at the first start so
    /// `.env` files keep working; 0 until then.
    pub port: u16,
    /// Starts with the daemon; `devid db stop` turns it off.
    pub enabled: bool,
    /// Valkey's memory limit in MB, once the user changed it (D-073).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub memory: Option<u32>,
}

/// `[mail]`: whether Devid runs Mailpit (D-049) and how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Mail {
    /// Off by default; the first time it is turned on, Mailpit is downloaded.
    pub enabled: bool,
    /// SMTP on 127.0.0.1; the inbox and its API use the next port.
    pub port: u16,
    /// Messages Mailpit keeps; it deletes the oldest beyond that.
    pub keep: u32,
    /// While Mail is on, PHP's mail() goes to Mailpit too (conf.d/devid-mail.ini).
    pub php_mail: bool,
    /// The app posts a notification for each new message.
    pub notify: bool,
}

impl Default for Mail {
    fn default() -> Self {
        // 2525: the port Laravel's .env.example uses.
        Self { enabled: false, port: 2525, keep: 500, php_mail: true, notify: false }
    }
}

/// What the owner changed about one site's app type (D-035). A missing field falls back to
/// detection, so `[apps.<site>]` holds only what differs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct App {
    /// A preset key from `sites::PRESETS` (laravel, vite, …).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
    /// php, static or proxy.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    /// Web root for php and static, relative to the project folder ("." is the folder).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
    /// Port of the dev server a proxy site forwards to.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upstream: Option<u16>,
    /// Static sites: unknown paths load /index.html.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spa: Option<bool>,
    /// Proxy sites: send the .test Host and Origin unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pass_host: Option<bool>,
    /// Also serve the site on http://127.0.0.1:<port>, for a tunnel or a tool (D-037).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    /// Commands the owner starts and stops from Devid (D-036), in the order they were added.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<AppCommand>,
    /// Proxy sites (D-054): the saved command a request to the site starts when its dev server is
    /// not running, and that stops again after `idle_stop` minutes without use.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub on_demand: Option<String>,
    /// Minutes without requests or open connections before the on-demand command stops; 0 never.
    /// None is `DEFAULT_IDLE_STOP`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub idle_stop: Option<u32>,
}

/// D-054: an on-demand command stops after this many idle minutes unless the site says otherwise.
pub const DEFAULT_IDLE_STOP: u32 = 10;

/// One saved command: `[[apps.<site>.commands]]` with `name` and `run` (a shell line).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AppCommand {
    pub name: String,
    pub run: String,
}

impl App {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            tld: "test".into(),
            server: "nginx".into(),
            // D-062: 8.6 becomes the default once Xdebug 3.6.0 is stable and the catalog builds for it.
            default_php: "8.5".into(),
            // Windows has no redirect to them, so its web server listens on 80 and 443 itself, and an
            // NRPT rule names a DNS server without a port, so Devid's DNS listens on 53 (D-066).
            http_port: if cfg!(windows) { 80 } else { 8088 },
            https_port: if cfg!(windows) { 443 } else { 8443 },
            dns_port: if cfg!(windows) { 53 } else { 53535 },
            parked: Vec::new(),
            links: BTreeMap::new(),
            isolated: BTreeMap::new(),
            ignored: Vec::new(),
            autostart: true,
            update_check_minutes: 20,
            apps: BTreeMap::new(),
            mail: Mail::default(),
            databases: BTreeMap::new(),
            node: Node::default(),
        }
    }
}

impl Config {
    /// The defaults with the ports of macOS and Linux on every system, for tests that read the web
    /// server's ports in what they render; Windows' defaults are 80, 443 and 53 (D-066).
    #[cfg(test)]
    pub fn high_ports() -> Self {
        Self { http_port: 8088, https_port: 8443, dns_port: 53535, ..Self::default() }
    }

    /// Load the config, writing the defaults first if the file does not exist yet.
    pub fn load_or_create(path: &Path) -> io::Result<Self> {
        match fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", path.display()))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let config = Self::default();
                config.save(path)?;
                Ok(config)
            }
            Err(e) => Err(e),
        }
    }

    /// Write atomically (temp file + rename) so a crash never leaves a truncated config.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, toml::to_string_pretty(self).expect("config serializes"))?;
        fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn creates_defaults_then_reads_them_back() {
        let dir = std::env::temp_dir().join(format!("devid-config-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = fs::remove_dir_all(&dir);

        let created = Config::load_or_create(&path).unwrap();
        assert_eq!(created, Config::default());
        assert!(path.exists());

        fs::write(&path, "default_php = \"8.4\"\n").unwrap();
        let edited = Config::load_or_create(&path).unwrap();
        assert_eq!(edited.default_php, "8.4");
        assert_eq!(edited.server, "nginx", "missing keys fall back to defaults");

        fs::write(&path, "default_php = \"8.4\"\n[apps.shop]\nmode = \"proxy\"\nupstream = 5173\n").unwrap();
        let apps = Config::load_or_create(&path).unwrap();
        let shop = &apps.apps["shop"];
        assert_eq!((shop.mode.as_deref(), shop.upstream, shop.preset.as_deref()), (Some("proxy"), Some(5173), None));
        apps.save(&path).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("[apps.shop]") && !text.contains("preset"), "only the overrides are written: {text}");
        fs::write(&path, "[[apps.erd.commands]]\nname = \"dev:pg:local\"\nrun = \"npm run dev:pg:local\"\n").unwrap();
        let erd = &Config::load_or_create(&path).unwrap().apps["erd"];
        assert_eq!(
            (erd.commands[0].name.as_str(), erd.commands[0].run.as_str()),
            ("dev:pg:local", "npm run dev:pg:local")
        );
        fs::write(&path, "[apps.site]\non_demand = \"dev\"\nidle_stop = 5\n").unwrap();
        let site = &Config::load_or_create(&path).unwrap().apps["site"];
        assert_eq!((site.on_demand.as_deref(), site.idle_stop), (Some("dev"), Some(5)));
        Config::default().save(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("apps"), "no empty [apps] table");

        fs::write(&path, "[mail]\nenabled = true\n").unwrap();
        let mail = Config::load_or_create(&path).unwrap().mail;
        assert!(mail.enabled && mail.port == 2525 && mail.keep == 500 && mail.php_mail, "{mail:?}");

        fs::write(&path, "[databases.mysql]\nseries = \"8.4\"\nport = 3307\nenabled = true\n").unwrap();
        let dbs = Config::load_or_create(&path).unwrap().databases;
        assert_eq!(dbs["mysql"], Database { series: "8.4".into(), port: 3307, enabled: true, memory: None });
        Config::default().save(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("databases"), "no empty [databases] table");

        fs::write(&path, "[node]\ndefault = \"own\"\n[node.sites]\nshop = \"24\"\n").unwrap();
        let read = Config::load_or_create(&path).unwrap();
        assert_eq!((read.node.default.as_str(), read.node.sites["shop"].as_str()), (OWN, "24"));
        read.save(&path).unwrap();
        assert_eq!(Config::load_or_create(&path).unwrap(), read);
        assert!(!fs::read_to_string(&path).unwrap().contains("bun"), "only what is set is written");
        Config::default().save(&path).unwrap();
        assert!(!fs::read_to_string(&path).unwrap().contains("node"), "no empty [node] table");

        fs::write(&path, "server = [").unwrap();
        assert!(Config::load_or_create(&path).is_err(), "invalid TOML is an error, not silently replaced");

        fs::remove_dir_all(&dir).unwrap();
    }
}
