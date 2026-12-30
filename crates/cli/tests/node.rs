//! Phase 21 N3 (D-072): Devid's own Node.js, Bun and pnpm from a fake release, alone and beside the
//! user's nvm. The makers' real builds run in scripts/node-e2e.sh and windows-e2e.ps1.

mod common;

use common::*;
use devid_daemon::{
    paths::Paths,
    protocol::{Request, request},
};
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

/// A Node.js that says its version, runs a "script" by saying its name, its arguments and its own
/// version, and as npm installs or removes a package with one command.
#[cfg(unix)]
const FAKE_NODE: &str = r#"#!/bin/sh
version=VERSION
case "$1" in --version|-v) echo "v$version"; exit 0 ;; esac
[ -f "$1" ] || { echo "node $* on $version"; exit 0; }
script=$1; shift
name=$(basename "$script" .js)
if [ "$name" = npm-cli ]; then
  prefix=$(sed -n 's/^prefix=//p' "$(dirname "$script")/../npmrc" 2>/dev/null)
  bin=$prefix/bin; package=$prefix/lib/node_modules/$3
  case "$1 $2" in
    "install -g") mkdir -p "$bin" "$package"; printf '#!/usr/bin/env node\n' > "$bin/$3"; chmod +x "$bin/$3" ;;
    "uninstall -g") rm -r "$bin/$3" "$package" ;;
    "view vite") echo '^20.19.0 || >=22.12.0'; exit 0 ;;
    "create "*) mkdir -p "$3"; echo '{"scripts": {"dev": "vite"}}' > "$3/package.json" ;;
  esac
fi
echo "$name $* on $version"
"#;

/// Bun and pnpm.
#[cfg(unix)]
const FAKE_TOOL: &str = r#"#!/bin/sh
[ "$1" = --version ] && echo VERSION || echo "$(basename "$0") $* on VERSION"
"#;

fn put_node(bin: &Path, version: &str) {
    fs::create_dir_all(bin).unwrap();
    #[cfg(unix)]
    script(&bin.join("node"), &FAKE_NODE.replace("VERSION", version));
    #[cfg(windows)]
    stand_in(&bin.join("node.exe"), "node", &[("version", version)]);
}

struct Setup {
    root: PathBuf,
    home: PathBuf,
    user: PathBuf,
    site: PathBuf,
    release: PathBuf,
    manifest: Value,
    /// A new terminal's PATH: Devid's commands, then the user's own node, if they have one.
    path: String,
}

impl Setup {
    fn new(name: &str, own: Option<&str>) -> Self {
        let root = temp_root(name);
        let (home, user) = (root.join("home"), root.join("user"));
        let (site, release) = (root.join("sites").join("shop"), root.join("release"));
        for dir in [&home.join("bin"), &user, &site, &release] {
            fs::create_dir_all(dir).unwrap();
        }
        // An installed devid, which the commands are links to.
        fs::copy(BIN, home.join("bin").join(exe("devid"))).unwrap();
        let mut path = vec![home.join("bin")];
        if let Some(version) = own {
            path.push(nvm(&user, version));
        }
        let path = std::env::join_paths(path).unwrap().into_string().unwrap();
        fs::write(
            release.join("runtime.json"),
            r#"{"schema": 1, "tag": "r1", "repo": "local/test", "php": {}, "nginx": {}}"#,
        )
        .unwrap();
        Self { root, home, user, site, release, manifest: json!({"schema": 1, "node": {}}), path }
    }

    fn start(&self) -> Daemon {
        let env = self.env();
        start_daemon_env(&self.home, &env.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>())
    }

    fn env(&self) -> Vec<(&'static str, String)> {
        let text = |p: PathBuf| p.display().to_string();
        vec![
            ("HOME", text(self.user.clone())),
            ("NVM_DIR", text(self.user.join("nvm"))),
            ("NVM_HOME", text(self.user.join("nvm"))),
            ("DEVID_TERMINAL_PATH", self.path.clone()),
            ("DEVID_MANIFEST_URL", file_url(&self.release.join("runtime.json"))),
            ("DEVID_NODE_MANIFEST_URL", file_url(&self.release.join("node.json"))),
            #[cfg(unix)]
            ("SHELL", "/bin/sh".into()),
        ]
    }

    /// Puts a build into the release, the way its maker packs it.
    fn publish(&mut self, tool: &str, series: Option<&str>, version: &str) {
        let stage = self.root.join(format!("stage-{tool}-{version}"));
        let top = stage.join(format!("{tool}-v{version}"));
        match tool {
            "node" => {
                let npm = if cfg!(windows) { "node_modules/npm" } else { "lib/node_modules/npm" };
                put_node(&if cfg!(windows) { top.clone() } else { top.join("bin") }, version);
                fs::create_dir_all(top.join(npm).join("bin")).unwrap();
                for script in ["npm-cli.js", "npx-cli.js"] {
                    fs::write(top.join(npm).join("bin").join(script), "").unwrap();
                }
            }
            "corepack" => {
                fs::create_dir_all(stage.join("package/dist")).unwrap();
                for script in ["corepack.js", "yarn.js"] {
                    fs::write(stage.join("package/dist").join(script), "").unwrap();
                }
            }
            tool => {
                fs::create_dir_all(&top).unwrap();
                #[cfg(unix)]
                script(&top.join(tool), &FAKE_TOOL.replace("VERSION", version));
                #[cfg(windows)]
                stand_in(&top.join(exe(tool)), "tool", &[("name", tool), ("version", version)]);
            }
        }
        let name = format!("{tool}-{version}.tar.gz");
        tar_gz(&self.release.join(&name), &stage);
        let arch = every_arch(json!({"url": file_url(&self.release.join(&name)),
            "sha256": sha256(&self.release.join(&name)), "size": 1_000_000}));
        let build = json!({"version": version, "arch": arch});
        match series {
            Some(series) => self.manifest[tool][series] = build,
            None => self.manifest[tool] = build,
        }
        fs::write(self.release.join("node.json"), self.manifest.to_string()).unwrap();
    }

    fn run(&self, program: &Path, args: &[&str], cwd: &Path) -> Output {
        let env = self.env();
        // What a terminal has: its own PATH, with the system's folders behind it.
        let mut path: Vec<PathBuf> = std::env::split_paths(&self.path).collect();
        path.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap()));
        Command::new(program)
            .args(args)
            .current_dir(cwd)
            .envs(env)
            .env("PATH", std::env::join_paths(path).unwrap())
            .env("DEVID_HOME", &self.home)
            .stdin(std::process::Stdio::null())
            .output()
            .unwrap()
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.run(Path::new(BIN), args, &self.root);
        assert!(out.status.success(), "{args:?}: {}", stderr(&out));
        String::from_utf8(out.stdout).unwrap()
    }

    /// What the app asks.
    fn request(&self, req: &Request) -> Value {
        request(&Paths { home: self.home.clone() }, req).unwrap()
    }

    fn fails(&self, args: &[&str]) -> String {
        let out = self.run(Path::new(BIN), args, &self.root);
        assert!(!out.status.success(), "{args:?} should fail");
        stderr(&out)
    }

    /// One of the commands in `~/.devid/bin`, as a terminal in `cwd` runs it.
    fn command(&self, name: &str, args: &[&str], cwd: &Path) -> String {
        let out = self.run(&self.home.join("bin").join(exe(name)), args, cwd);
        assert!(out.status.success(), "{name} {args:?}: {}", stderr(&out));
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }

    /// The names in `~/.devid/bin`, without devid's own and Windows' `.cmd` twins.
    fn linked(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.home.join("bin"))
            .unwrap()
            .flatten()
            .map(|e| e.file_name().into_string().unwrap())
            .filter(|n| !n.ends_with(".cmd") && !n.contains(".old"))
            .map(|n| n.trim_end_matches(".exe").to_string())
            .filter(|n| n != "devid")
            .collect();
        names.sort();
        names
    }
}

fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

/// A Node.js in the user's nvm; returns the folder for PATH.
fn nvm(user: &Path, version: &str) -> PathBuf {
    let bin = match cfg!(windows) {
        true => user.join("nvm").join(format!("v{version}")),
        false => user.join("nvm/versions/node").join(format!("v{version}")).join("bin"),
    };
    put_node(&bin, version);
    bin
}

const NODE_COMMANDS: [&str; 5] = ["corepack", "node", "npm", "npx", "yarn"];

fn with(names: &[&str]) -> Vec<String> {
    let mut all: Vec<String> = NODE_COMMANDS.iter().chain(names).map(|n| n.to_string()).collect();
    all.sort();
    all
}

#[test]
fn devids_node_from_its_first_install_to_its_removal() {
    let mut t = Setup::new("devid-node-it", None);
    t.publish("node", Some("24"), "24.24.0");
    t.publish("node", Some("26"), "26.15.1");
    t.publish("bun", None, "1.5.0");
    t.publish("pnpm", None, "12.31.0");
    t.publish("corepack", None, "0.37.0");
    let daemon = t.start();
    t.ok(&["park", t.root.join("sites").to_str().unwrap()]);
    assert!(t.ok(&["node"]).contains("No Node.js here yet"));

    // The first one is the default, since there is no other: `node` and the rest are linked.
    let out = t.ok(&["node", "install"]);
    assert!(out.contains("installed Node.js 26.15.1") && out.contains("Devid's Node.js 26.15.1"), "{out}");
    assert_eq!(t.linked(), with(&["node26"]));
    assert_eq!(t.command("node", &["-v"], &t.site), "v26.15.1");
    assert_eq!(t.command("npm", &["run", "a b"], &t.site), "npm-cli run a b on 26.15.1");
    assert_eq!(t.command("npx", &["x"], &t.site), "npx-cli x on 26.15.1");
    assert_eq!(t.command("yarn", &["add"], &t.site), "yarn add on 26.15.1");
    assert!(t.ok(&["path"]).contains("node26"));
    assert!(t.ok(&["node", "install", "26"]).contains("is here already"));

    // The app's page: what is left to install and its size, and why one does not run here.
    let v = t.request(&Request::NodeAvailable);
    assert_eq!(v["node"]["24"], json!({"version": "24.24.0", "size": 1_000_000}));
    assert!(v["node"]["22"]["problem"].as_str().unwrap().contains("no Node.js 22"), "{v}");
    assert_eq!((&v["yarn"]["version"], &v["suggested"]), (&json!("0.37.0"), &json!("26")));

    // Another series is there under its own name, and where a project asks for it.
    let out = t.ok(&["node", "install", "24"]);
    assert!(out.contains("Node.js 26 stays the default"), "{out}");
    fs::write(t.site.join(".nvmrc"), "24.1.0\n").unwrap();
    assert_eq!(t.command("node", &["-v"], &t.site), "v24.24.0");
    assert_eq!(t.command("node26", &["-v"], &t.site), "v26.15.1");
    assert_eq!(t.command("node", &["-v"], &t.root), "v26.15.1");
    let out = t.ok(&["node", "use", "26", "--site", "shop"]);
    assert!(out.contains("shop now runs on Node.js 26.15.1"), "{out}");
    assert_eq!(t.command("node", &["-v"], &t.site), "v26.15.1");
    assert!(t.ok(&["node"]).contains("set to 26"));
    let shop = t.request(&Request::NodeList)["choices"][0].clone();
    assert_eq!((&shop["set"], &shop["asked"]["text"]), (&json!("26"), &json!("24.1.0")), "what it goes back to");

    assert!(t.ok(&["status"]).contains("Node.js:     24.24.0, 26.15.1 (default)"));

    // The site's commands run on it too, and find Devid's other tools.
    t.ok(&["cmd", "add", "shop", "which", "--", "node -v"]);
    let log = t.home.join("log").join("app-shop-which.log");
    let ran = |version: &str| {
        // A start while the last run still counts as running does nothing, so it is asked again.
        wait_for(version, || {
            t.ok(&["cmd", "start", "shop", "which"]);
            fs::read_to_string(&log).unwrap_or_default().contains(version)
        });
    };
    ran("v26.15.1");
    t.ok(&["node", "use", "default", "--site", "shop"]);
    ran("v24.24.0");
    t.ok(&["node", "use", "26", "--site", "shop"]);

    // A global package's command is there as soon as npm is done, and goes with it.
    t.command("npm", &["install", "-g", "cow"], &t.root);
    assert_eq!(t.linked(), with(&["cow", "node24", "node26"]));
    assert_eq!(t.command("cow", &["say", "hi there"], &t.root), "cow say hi there on 26.15.1");
    t.command("npm", &["uninstall", "-g", "cow"], &t.root);
    assert_eq!(t.linked(), with(&["node24", "node26"]));
    t.command("npm", &["install", "-g", "cow"], &t.root);

    t.ok(&["bun", "install"]);
    t.ok(&["pnpm", "install"]);
    assert_eq!(t.command("bunx", &["vite"], &t.site), "bun x vite on 1.5.0");
    assert_eq!(t.command("pnpm", &["i"], &t.site), "pnpm i on 12.31.0");
    // Yarn came with Node.js, and goes with it.
    assert!(t.ok(&["yarn"]).contains("Devid's (Corepack 0.37.0)"));
    assert!(t.fails(&["yarn", "remove"]).contains("Devid's Node.js needs its Corepack"));
    t.ok(&["yarn", "use", "own"]);
    assert!(!t.linked().contains(&"yarn".to_string()));
    t.ok(&["yarn", "use", "devid"]);

    // An update moves each to its newest build and leaves the packages.
    t.publish("node", Some("26"), "26.16.0");
    t.publish("pnpm", None, "12.32.0");
    let out = t.ok(&["update", "--check"]);
    assert!(out.contains("26.15.1 -> 26.16.0") && out.contains("12.31.0 -> 12.32.0"), "{out}");
    assert!(!out.contains("24.24.0") && !out.contains("bun"), "{out}");
    t.ok(&["update"]);
    assert_eq!(t.command("node", &["-v"], &t.root), "v26.16.0");
    assert_eq!(t.command("cow", &[], &t.root), "cow  on 26.16.0");
    assert_eq!(t.command("pnpm", &[], &t.root), "pnpm  on 12.32.0");

    // Removing: a site's version asks first, the packages stay, and another series takes over.
    let err = t.fails(&["node", "remove", "26"]);
    assert!(err.contains("is set for shop") && err.contains("--yes"), "{err}");
    let out = t.ok(&["node", "remove", "26", "--yes"]);
    assert!(out.contains("removed Devid's Node.js 26.16.0") && out.contains("(cow)"), "{out}");
    assert!(out.contains("shop: back to the project's own files"), "{out}");
    assert_eq!(t.request(&Request::Status)["node"]["sites"], json!({}), "the setting goes with its version");
    assert_eq!(t.command("node", &["-v"], &t.root), "v24.24.0");
    assert!(!t.linked().contains(&"cow".to_string()));
    t.ok(&["node", "remove", "24"]);
    t.ok(&["bun", "remove"]);
    t.ok(&["pnpm", "remove"]);
    assert_eq!(t.linked(), ["yarn"], "it was chosen by itself, for a Node.js of the user's too");
    t.ok(&["yarn", "remove"]);
    assert!(t.linked().is_empty(), "{:?}", t.linked());
    assert!(!t.home.join("node").join("24").exists() && !t.home.join("bun").exists());

    daemon.stop();
    fs::remove_dir_all(&t.root).unwrap();
}

#[test]
fn the_users_own_node_stays_until_they_switch() {
    let mut t = Setup::new("devid-node-own-it", Some("24.22.3"));
    let daemon = t.start();
    t.ok(&["park", t.root.join("sites").to_str().unwrap()]);

    // As after an update from 0.27: no new commands, and no look at the list of Node.js versions,
    // which is not even there.
    assert!(t.linked().is_empty());
    assert!(t.ok(&["update", "--check"]).contains("up to date"));
    let out = t.ok(&["node"]);
    assert!(out.contains("24.22.3") && out.contains("yours (nvm)"), "{out}");
    assert!(!t.home.join("node").exists() && !t.home.join("downloads").join("node-manifest.json").exists());

    // A site that asks for one nvm lacks shows, with what Devid has; the doctor leaves it to nvm.
    fs::write(t.site.join(".nvmrc"), "26\n").unwrap();
    let shop = t.request(&Request::NodeList)["choices"][0].clone();
    assert_eq!((&shop["offer"], &shop["set"]), (&json!("26"), &Value::Null), "{shop}");
    fs::write(t.site.join(".nvmrc"), "20\n").unwrap();
    let shop = t.request(&Request::NodeList)["choices"][0].clone();
    assert!(shop["problem"].is_string() && shop["offer"].is_null(), "none of Devid's is a 20: {shop}");
    let out = t.run(Path::new(BIN), &["doctor"], &t.root);
    assert!(!String::from_utf8_lossy(&out.stdout).contains(".nvmrc"));
    fs::remove_file(t.site.join(".nvmrc")).unwrap();

    // Their 24 does what Devid's would, so nothing is downloaded without a yes.
    t.publish("node", Some("24"), "24.24.0");
    t.publish("node", Some("26"), "26.15.1");
    t.publish("corepack", None, "0.37.0");
    let err = t.fails(&["node", "install", "24"]);
    assert!(err.contains("Node.js 24.22.3 (nvm)") && err.contains("2 MB") && err.contains("--yes"), "{err}");
    assert!(!t.home.join("node").exists(), "nothing was installed");
    let out = t.ok(&["node", "install", "24", "--yes"]);
    assert!(out.contains("Your own node stays the default") && out.contains("`node24`"), "{out}");
    assert_eq!(t.linked(), ["node24"]);
    assert_eq!(t.command("node24", &["-v"], &t.site), "v24.24.0");

    // A project's 24 is theirs, unless the site is set to Devid's; one they lack is Devid's.
    fs::write(t.site.join(".nvmrc"), "24\n").unwrap();
    assert!(t.ok(&["node"]).contains("24.22.3 (yours, nvm's)"));
    fs::write(t.site.join(".nvmrc"), "26\n").unwrap();
    let out = t.ok(&["node"]);
    assert!(out.contains(".nvmrc asks for Node.js 26, which is not here"), "{out}");
    t.ok(&["node", "install", "26"]);
    assert!(t.ok(&["node"]).contains("26.15.1 (Devid's)"));
    assert_eq!(t.linked(), ["node24", "node26"], "their node is still the default");
    let out = t.run(Path::new(BIN), &["doctor"], &t.root);
    let doctor = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(doctor.contains("ok       node in a new terminal: Node.js 24.22.3 (nvm)"), "{doctor}");

    // The switch says what a terminal will find; back to their own is as simple.
    let err = t.fails(&["node", "use", "24"]);
    assert!(err.contains("runs Node.js 24.22.3 (nvm) now and will run Devid's Node.js 24.24.0"), "{err}");
    assert_eq!(t.linked(), ["node24", "node26"]);
    t.ok(&["node", "use", "24", "--yes"]);
    assert_eq!(t.linked(), with(&["node24", "node26"]));
    assert_eq!(t.command("node", &["-v"], &t.root), "v24.24.0");
    t.ok(&["node", "use", "own", "--yes"]);
    assert_eq!(t.linked(), ["node24", "node26"]);

    // A site that is set to 24 keeps the setting when Devid's goes: theirs is a 24 too.
    t.ok(&["node", "use", "24", "--site", "shop"]);
    let out = t.ok(&["node", "remove", "24", "--yes"]);
    assert!(!out.contains("back to the project's own files"), "{out}");
    assert!(t.ok(&["node"]).contains("24.22.3 (yours, nvm's)"));

    // nvm is gone: Devid's stands in for the sites, and the doctor says so.
    fs::remove_dir_all(t.user.join("nvm")).unwrap();
    let out = t.run(Path::new(BIN), &["doctor"], &t.root);
    let doctor = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(doctor.contains("PROBLEM  node in a new terminal: none"), "{doctor}");

    daemon.stop();
    fs::remove_dir_all(&t.root).unwrap();
}

/// `devid new` on a computer whose `node` is missing or too old for the framework.
#[cfg(unix)]
#[test]
fn a_new_project_gets_a_node_that_fits() {
    // The daemon runs tools in the login shell's environment: this one has no Node.js but the
    // test's, whatever this computer has.
    let start = |t: &Setup| {
        let shell = t.root.join("shell");
        let user = t.path.split_once(':').map_or(String::new(), |(_, own)| format!("{own}:"));
        let body = format!("#!/bin/sh\n[ \"$1\" = -l ] && shift\nPATH='{user}/usr/bin:/bin' exec /bin/sh \"$@\"\n");
        script(&shell, &body);
        let mut env = t.env();
        env.push(("SHELL", shell.display().to_string()));
        start_daemon_env(&t.home, &env.iter().map(|(k, v)| (*k, v.as_str())).collect::<Vec<_>>())
    };
    let config = |t: &Setup| fs::read_to_string(t.home.join("config.toml")).unwrap();

    // None at all: it says what to do, and with --yes does it.
    let mut t = Setup::new("devid-node-new-it", None);
    t.publish("node", Some("26"), "26.15.1");
    t.publish("corepack", None, "0.37.0");
    let daemon = start(&t);
    t.ok(&["park", t.root.join("sites").to_str().unwrap()]);
    let err = t.fails(&["new", "vue", "web"]);
    assert!(err.contains("no Node.js found") && err.contains("devid node install"), "{err}");
    assert!(!t.home.join("node").exists() && !t.root.join("sites/web").exists());
    let out = t.ok(&["new", "vue", "web", "--yes"]);
    assert!(out.contains("installed Node.js 26.15.1") && out.contains("web is ready"), "{out}");
    daemon.stop();
    fs::remove_dir_all(&t.root).unwrap();

    // Theirs is too old, but their nvm has one that does: nothing to download.
    let t = Setup::new("devid-node-nvm-it", Some("20.0.0"));
    let new = nvm(&t.user, "24.22.3");
    let cli = t.user.join("npm-cli.js");
    fs::write(&cli, "").unwrap();
    for bin in [new, t.user.join("nvm/versions/node/v20.0.0/bin")] {
        let node = bin.join("node");
        script(&bin.join("npm"), &format!("#!/bin/sh\nexec '{}' '{}' \"$@\"\n", node.display(), cli.display()));
    }
    let daemon = start(&t);
    t.ok(&["park", t.root.join("sites").to_str().unwrap()]);
    let out = t.ok(&["new", "vue", "web"]);
    assert!(out.contains("web is ready"), "{out}");
    assert!(!t.home.join("node").exists(), "nothing was downloaded");
    assert!(config(&t).contains("web = \"24\""), "the site keeps the one it was made with: {}", config(&t));
    let out = t.ok(&["node"]);
    assert!(out.contains("24.22.3 (yours, nvm's)") && out.contains("set to 24"), "{out}");

    // `--pm` with a manager nobody has: said, and with --yes installed alone, for their Node.js.
    let mut t = t;
    t.publish("pnpm", None, "12.31.0");
    t.publish("corepack", None, "0.37.0");
    let err = t.fails(&["new", "vue", "fast", "--pm", "pnpm"]);
    assert!(err.contains("no pnpm found") && err.contains("devid pnpm install"), "{err}");
    assert!(!t.root.join("sites/fast").exists() && !t.home.join("pnpm").exists());
    let out = t.ok(&["new", "vue", "fast", "--pm", "pnpm", "--yes"]);
    assert!(out.contains("installed pnpm 12.31.0") && out.contains("command  dev: pnpm run dev"), "{out}");
    let out = t.ok(&["new", "vue", "yarned", "--pm", "yarn", "--yes"]);
    assert!(out.contains("installed Corepack 0.37.0") && out.contains("command  dev: yarn run dev"), "{out}");
    assert!(!t.home.join("node").join("26").exists(), "their own Node.js does");
    assert_eq!(t.linked(), ["pnpm", "yarn"]);
    let log = fs::read_to_string(t.home.join("log/new-yarned.log")).unwrap();
    assert!(log.contains("yarn install on 24.22.3"), "{log}");
    t.ok(&["pnpm", "remove"]);
    t.ok(&["yarn", "remove"]);
    assert!(!t.home.join("node").exists(), "nothing of Devid's Node.js is left");
    daemon.stop();
    fs::remove_dir_all(&t.root).unwrap();
}
