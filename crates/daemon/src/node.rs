//! Node.js, Bun, pnpm and Corepack (Phase 21, D-072): the copies Devid installs in `~/.devid`, the
//! user's own ones (nvm's, fnm's, Volta's, Homebrew's…), and which Node.js a folder gets.
//!
//! - **Devid's copies** are the makers' files, one build per Node.js series: `node/<series>`, `bun`,
//!   `pnpm` and `corepack`. None is a service, and `devid setup` installs none.
//! - **The user's copies** are only looked at, when something needs a program and in `devid doctor`.
//!   Devid neither changes nor removes them, and never runs one that could download.
//! - **The choice** (`choose`) is one function for a site's commands and for the shims, so a
//!   terminal and Devid agree. Without a Node.js of Devid's it is what it was before Phase 21.

use crate::{
    config::{self, DEVIDS, OWN},
    install,
    newproject::{node_satisfies, parse_node_version},
    paths::{Paths, user_home},
    platform, sys,
    webserver::probe,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

/// The series Devid installs, oldest first: the lines Node.js still supports.
pub const SERIES: [&str; 3] = ["22", "24", "26"];
/// What `devid node install` takes where it runs: the newest long-term series.
pub const DEFAULT_SERIES: &str = "26";
/// The long-term lines by the names an `.nvmrc` may use, for whoever has no nvm to ask.
const LTS: [(&str, u32); 5] = [("hydrogen", 18), ("iron", 20), ("jod", 22), ("krypton", 24), ("lithium", 26)];
/// The commands that come with Devid's Node.js when it is the default.
pub const NODE_COMMANDS: [&str; 5] = ["node", "npm", "npx", "corepack", "yarn"];
const VERSION_FILE: &str = ".devid-version";
const WINDOWS: bool = cfg!(windows);

pub type Version = (u32, u32, u32);

pub fn show(v: Version) -> String {
    format!("{}.{}.{}", v.0, v.1, v.2)
}

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

/// A program Devid installs, at one version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tool {
    Node(String),
    Bun,
    Pnpm,
    /// Devid's Yarn: it fetches the one a project names. It comes with the first Node.js, or alone
    /// for the user's own.
    Corepack,
}

impl Tool {
    /// "node" with a series of `SERIES`, "bun", "pnpm" or "yarn".
    pub fn parse(tool: &str, series: &str) -> Result<Tool, String> {
        match tool {
            "node" if SERIES.contains(&series) => Ok(Tool::Node(series.into())),
            "node" => Err(format!("Devid has no Node.js {series:?}; it has {}", SERIES.join(", "))),
            "bun" => Ok(Tool::Bun),
            "pnpm" => Ok(Tool::Pnpm),
            "yarn" => Ok(Tool::Corepack),
            _ => Err(format!("unknown program {tool:?}; Devid installs node, bun, pnpm and yarn")),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Tool::Node(series) => format!("Node.js {series}"),
            Tool::Bun => "Bun".into(),
            Tool::Pnpm => "pnpm".into(),
            Tool::Corepack => "Corepack".into(),
        }
    }

    /// The command people know it by, which is also its name in the settings and `devid <name>`.
    pub fn command(&self) -> &'static str {
        match self {
            Tool::Corepack => "yarn",
            _ => self.slot().0,
        }
    }

    /// Its place in the manifest: the tool, and a series for Node.js.
    pub fn slot(&self) -> (&'static str, Option<&str>) {
        match self {
            Tool::Node(series) => ("node", Some(series)),
            Tool::Bun => ("bun", None),
            Tool::Pnpm => ("pnpm", None),
            Tool::Corepack => ("corepack", None),
        }
    }

    pub fn dir(&self, paths: &Paths) -> PathBuf {
        match self {
            Tool::Node(series) => paths.home.join("node").join(series),
            _ => paths.home.join(self.slot().0),
        }
    }

    /// Its program inside `dir`; for Corepack the script that Node.js runs.
    fn program_in(&self) -> &'static str {
        match (self, WINDOWS) {
            (Tool::Node(_), false) => "bin/node",
            (Tool::Node(_), true) => "node.exe",
            (Tool::Bun, false) => "bun",
            (Tool::Bun, true) => "bun.exe",
            (Tool::Pnpm, false) => "pnpm",
            (Tool::Pnpm, true) => "pnpm.exe",
            (Tool::Corepack, _) => "dist/corepack.js",
        }
    }

    pub fn program(&self, paths: &Paths) -> PathBuf {
        self.dir(paths).join(self.program_in())
    }

    pub fn installed(&self, paths: &Paths) -> bool {
        self.program(paths).is_file()
    }

    /// The installed version, or None when it is not installed.
    pub fn version(&self, paths: &Paths) -> Option<String> {
        self.program(paths).is_file().then_some(())?;
        let text = fs::read_to_string(self.dir(paths).join(VERSION_FILE)).ok()?;
        Some(text.trim().to_string()).filter(|v| !v.is_empty())
    }
}

/// Devid's Node.js series that are installed, oldest first, with their versions.
pub fn installed(paths: &Paths) -> Vec<(String, Version)> {
    SERIES
        .iter()
        .filter_map(|s| {
            let version = Tool::Node(s.to_string()).version(paths)?;
            Some((s.to_string(), parse_node_version(&version)?))
        })
        .collect()
}

/// Whether Devid installed any of them, and so whether an update looks for newer ones.
pub fn any_installed(paths: &Paths) -> bool {
    !installed(paths).is_empty() || [Tool::Bun, Tool::Pnpm, Tool::Corepack].iter().any(|t| t.installed(paths))
}

/// The folder of a series' `node`, `npm`, `npx`, `corepack` and `yarn`, as PATH takes it.
fn bin_of(root: &Path) -> PathBuf {
    if WINDOWS { root.to_path_buf() } else { root.join("bin") }
}

/// The npm that came with a Node.js, under its folder.
fn npm_in(root: &Path) -> PathBuf {
    root.join(if WINDOWS { "node_modules/npm" } else { "lib/node_modules/npm" })
}

/// Where `npm install -g` of a series puts packages: outside the runtime, which an update replaces.
pub fn global(paths: &Paths, series: &str) -> PathBuf {
    paths.home.join("node").join("global").join(series)
}

fn global_bin(paths: &Paths, series: &str) -> PathBuf {
    bin_of(&global(paths, series))
}

/// Puts an unpacked download in place: tried first, so that a build that does not start here
/// changes nothing, then made ready, then swapped with the installed one.
pub fn install(paths: &Paths, tool: &Tool, unpacked: &Path, version: &str) -> io::Result<()> {
    let root = root_of(unpacked, tool)?;
    let program = root.join(tool.program_in());
    if *tool == Tool::Corepack {
        // npm's archives carry no executable bit, which `yarn` in a series' folder needs.
        for script in ["corepack.js", "yarn.js"] {
            sys::set_mode(&root.join("dist").join(script), 0o755)?;
        }
    } else {
        starts(tool, &program, version)?;
    }
    if let Tool::Node(series) = tool {
        make_ready(paths, series, &root)?;
    }
    fs::write(root.join(VERSION_FILE), version)?;
    put_in_place(&root, &tool.dir(paths))
}

/// The folder that holds the tool: Node.js, Bun and Corepack come inside one of their own.
fn root_of(unpacked: &Path, tool: &Tool) -> io::Result<PathBuf> {
    let folders = fs::read_dir(unpacked)?.flatten().map(|e| e.path()).filter(|p| p.is_dir());
    std::iter::once(unpacked.to_path_buf())
        .chain(folders)
        .find(|d| d.join(tool.program_in()).is_file())
        .ok_or_else(|| err(format!("the download of {} has no {}", tool.label(), tool.program_in())))
}

/// Whether the program runs here and is the version it should be.
fn starts(tool: &Tool, program: &Path, version: &str) -> io::Result<()> {
    let out = probe(program, &["--version"])?;
    let said = String::from_utf8_lossy(&out.stdout).trim().trim_start_matches('v').to_string();
    if out.status.success() && said == version {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr).lines().find(|l| !l.trim().is_empty()).map(str::to_string);
    let why = why.unwrap_or_else(|| if said.is_empty() { out.status.to_string() } else { format!("it says {said}") });
    Err(err(format!("{} {version} does not run here ({why}); not installed", tool.label())))
}

/// npm's packages for every folder go outside the runtime, through npm's own built-in config, which
/// no file or variable of the user's carries (nvm would complain about those); and `corepack` and
/// `yarn` are Devid's Corepack, which Node.js 26 no longer brings.
fn make_ready(paths: &Paths, series: &str, root: &Path) -> io::Result<()> {
    let npmrc = npm_in(root).join("npmrc");
    let own = fs::read_to_string(&npmrc).unwrap_or_default();
    let mut text: String =
        own.lines().filter(|l| !l.trim_start().starts_with("prefix")).map(|l| format!("{l}\n")).collect();
    text.push_str(&format!("prefix={}\n", ini_value(&global(paths, series).display().to_string())));
    fs::write(npmrc, text)?;
    let bin = bin_of(root);
    for name in ["corepack", "yarn"] {
        for file in [name.to_string(), format!("{name}.cmd"), format!("{name}.ps1")] {
            let _ = fs::remove_file(bin.join(file));
        }
        #[cfg(unix)]
        std::os::unix::fs::symlink(format!("../../../corepack/dist/{name}.js"), bin.join(name))?;
        #[cfg(windows)]
        fs::write(
            bin.join(format!("{name}.cmd")),
            format!("@\"%~dp0node.exe\" \"%~dp0..\\..\\corepack\\dist\\{name}.js\" %*\r\n"),
        )?;
    }
    Ok(())
}

/// A value in npm's ini files: `;` and `#` would start a comment.
fn ini_value(value: &str) -> String {
    match value.contains([';', '#', '"', '\'']) {
        true => json!(value).to_string(),
        false => value.to_string(),
    }
}

/// Swaps `target` with the folder `from`. A program that runs from it goes on: on Unix it keeps its
/// file. Windows renames a running program but not the folder it is in, so there each entry steps
/// aside, and what still runs is deleted at a later install.
fn put_in_place(from: &Path, target: &Path) -> io::Result<()> {
    if WINDOWS && target.exists() { swap_entries(from, target) } else { crate::db::put_in_place(from, target) }
}

fn swap_entries(from: &Path, target: &Path) -> io::Result<()> {
    let entries =
        |dir: &Path| -> io::Result<Vec<PathBuf>> { Ok(fs::read_dir(dir)?.flatten().map(|e| e.path()).collect()) };
    let aside = |path: &Path| path.file_name().is_some_and(|n| n.to_string_lossy().starts_with(".old-"));
    let delete = |path: &Path| if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) };
    for old in entries(target)?.iter().filter(|p| aside(p)) {
        let _ = delete(old);
    }
    let stamp = (0..).find(|n| !target.join(format!(".old-{n}")).exists()).unwrap_or(0);
    let old = target.join(format!(".old-{stamp}"));
    fs::create_dir_all(&old)?;
    let mut moved = Vec::new();
    for path in entries(target)?.into_iter().filter(|p| !aside(p)) {
        let to = old.join(path.file_name().unwrap_or_default());
        if let Err(e) = fs::rename(&path, &to) {
            for (path, to) in moved {
                let _ = fs::rename(to, path);
            }
            let _ = fs::remove_dir_all(&old);
            return Err(err(format!("{}: {e}", path.display())));
        }
        moved.push((path, to));
    }
    for path in entries(from)? {
        fs::rename(&path, target.join(path.file_name().unwrap_or_default()))?;
    }
    let _ = fs::remove_dir_all(&old);
    Ok(())
}

/// Deletes a runtime of Devid's. The packages that `npm install -g` put beside a Node.js stay.
pub fn remove(paths: &Paths, tool: &Tool) -> io::Result<()> {
    let dir = tool.dir(paths);
    // Windows cannot delete a program while it runs, which would leave half a runtime.
    if WINDOWS && let Some(program) = running_program(&dir, tool) {
        return Err(err(format!("{} runs now; stop what uses {} and try again", tool.label(), program.display())));
    }
    fs::remove_dir_all(&dir).map_err(|e| err(format!("{}: {e}", dir.display())))
}

/// The tool's program in `dir` that Windows keeps from being changed because it runs: the installed
/// one, or an older one that an update set aside (`swap_entries`).
fn running_program(dir: &Path, tool: &Tool) -> Option<PathBuf> {
    let aside = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let aside = aside.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(".old-")));
    std::iter::once(dir.to_path_buf())
        .chain(aside)
        .map(|d| d.join(tool.program_in()))
        .find(|p| p.is_file() && fs::OpenOptions::new().write(true).open(p).is_err())
}

/// The commands `~/.devid/bin` should hold for these programs now (`install::link_node`): each
/// installed series under its own name, and the plain names only where Devid's copy is the default,
/// since that folder comes first on PATH.
pub fn commands(paths: &Paths, node: &config::Node) -> BTreeSet<String> {
    let mine = installed(paths);
    let mut names: BTreeSet<String> = mine.iter().map(|(s, _)| format!("node{s}")).collect();
    if node.bun == DEVIDS && Tool::Bun.installed(paths) {
        names.extend(["bun".into(), "bunx".into()]);
    }
    if node.pnpm == DEVIDS && Tool::Pnpm.installed(paths) {
        names.insert("pnpm".into());
    }
    if yarn_is_devids(paths, node) {
        names.insert("yarn".into());
    }
    if mine.iter().any(|(s, _)| *s == node.default) {
        names.extend(NODE_COMMANDS.iter().filter(|n| **n != "yarn").map(|n| n.to_string()));
        let taken = |n: &str| n == "devid" || install::SHIMS.contains(&n) || crate::db::client_engine(n).is_some();
        let global: Vec<String> = mine.iter().flat_map(|(s, _)| global_names(paths, s)).collect();
        names.extend(global.into_iter().filter(|n| !taken(n)));
    }
    names
}

/// Whether `yarn` in a terminal is Devid's: chosen, or with Devid's Node.js as the default.
fn yarn_is_devids(paths: &Paths, node: &config::Node) -> bool {
    let with_node = || node.yarn != OWN && Tool::Node(node.default.clone()).installed(paths);
    Tool::Corepack.installed(paths) && (node.yarn == DEVIDS || with_node())
}

/// The commands of a series' `npm install -g` packages. On Windows npm writes each one three times:
/// for `cmd` (`tsc.cmd`), PowerShell and `sh`.
fn global_names(paths: &Paths, series: &str) -> Vec<String> {
    let files = fs::read_dir(global_bin(paths, series)).into_iter().flatten().flatten();
    files
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|n| if WINDOWS { n.strip_suffix(".cmd").map(String::from) } else { Some(n) })
        .filter(|n| !n.starts_with('.') && !n.is_empty())
        .collect()
}

/// The packages `npm install -g` put beside a series, for the note that they stay.
pub fn global_packages(paths: &Paths, series: &str) -> Vec<String> {
    let modules = global(paths, series).join(if WINDOWS { "node_modules" } else { "lib/node_modules" });
    let mut names: Vec<String> = fs::read_dir(modules)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort();
    names
}

// ---------------------------------------------------------------------------------------------
// What the user already has.

/// Where to look for the user's own copies: an environment, with its PATH and its managers' folders.
pub struct Look {
    vars: Vec<(OsString, OsString)>,
    path: Vec<PathBuf>,
    home: PathBuf,
    /// Devid's own folder: what it holds is not the user's.
    devid: PathBuf,
    /// Why the terminal's environment could not be read, when another stands in for it.
    pub note: Option<String>,
}

/// A Node.js in a version manager's folder.
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    pub version: Version,
    /// The folder with its `node`, as PATH takes it.
    pub bin: PathBuf,
    pub by: &'static str,
}

/// A program of the user's, found without running anything that could download.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub tool: &'static str,
    pub version: Option<String>,
    pub path: PathBuf,
    /// Who put it there: "nvm", "Homebrew"… or "" when nothing says.
    pub by: &'static str,
    /// Whether a new terminal runs this one, were Devid's not there.
    pub on_path: bool,
    /// Volta's or Corepack's stand-in, which picks a version, and may download it, when it runs.
    pub launcher: bool,
}

impl Found {
    pub fn json(&self) -> Value {
        json!({"tool": self.tool, "version": self.version, "path": self.path.display().to_string(), "by": self.by,
               "on_path": self.on_path, "launcher": self.launcher})
    }

    /// "Node.js 24.24.0 (nvm)", "pnpm (Corepack's launcher)".
    pub fn text(&self) -> String {
        let name = if self.tool == "node" { "Node.js" } else { self.tool };
        let version = self.version.as_ref().map_or(String::new(), |v| format!(" {v}"));
        match (self.launcher, self.by) {
            // A launcher of nobody Devid knows is a program that does not say its version.
            (_, "") => format!("{name}{version} ({})", self.path.display()),
            (true, by) => format!("{name}{version} ({by}'s launcher)"),
            (false, by) => format!("{name}{version} ({by})"),
        }
    }
}

impl Look {
    pub fn new(paths: &Paths, vars: Vec<(OsString, OsString)>) -> Self {
        let vars: Vec<_> = vars.into_iter().map(|(k, v)| (sys::env_name(k), v)).collect();
        let home = vars.iter().find(|(k, v)| k == "HOME" && !v.is_empty()).map(|(_, v)| PathBuf::from(v));
        let path = vars.iter().find(|(k, _)| k == "PATH").map(|(_, v)| std::env::split_paths(v).collect());
        Self {
            vars,
            path: path.unwrap_or_default(),
            home: home.unwrap_or_else(user_home),
            devid: paths.home.clone(),
            note: None,
        }
    }

    /// This process's environment, for the shims: a terminal's, with whatever `nvm use` made of it.
    pub fn here(paths: &Paths) -> Self {
        Self::new(paths, std::env::vars_os().collect())
    }

    /// What a new terminal gets. Where that cannot be read, the login environment stands in, with a
    /// note. `DEVID_TERMINAL_PATH` names a PATH to take instead, for tests.
    pub fn terminal(paths: &Paths) -> Self {
        if let Some(path) = std::env::var_os("DEVID_TERMINAL_PATH") {
            let mut vars: Vec<_> = std::env::vars_os().filter(|(k, _)| sys::env_name(k.clone()) != "PATH").collect();
            vars.push(("PATH".into(), path));
            return Self::new(paths, vars);
        }
        match sys::terminal_environment(&install::login_shell(), &user_home(), &paths.run_dir()) {
            Ok(vars) => Self::new(paths, vars),
            Err(e) => {
                let vars = sys::login_environment().unwrap_or_else(|_| std::env::vars_os().collect());
                Self { note: Some(format!("could not read a new terminal's PATH ({e})")), ..Self::new(paths, vars) }
            }
        }
    }

    fn var(&self, name: &str) -> Option<PathBuf> {
        self.vars.iter().find(|(k, v)| k == name && !v.is_empty()).map(|(_, v)| PathBuf::from(v))
    }

    /// PATH without Devid's own folders, and without entries such as `.`.
    fn own_path(&self) -> impl Iterator<Item = &PathBuf> {
        self.path.iter().filter(|p| p.is_absolute() && !p.starts_with(&self.devid))
    }

    /// The user's copy of a command that a shell with this PATH runs.
    pub fn on_path(&self, name: &str) -> Option<PathBuf> {
        self.own_path().find_map(|d| program_in(d, name))
    }

    pub fn nvm_dir(&self) -> PathBuf {
        match WINDOWS {
            true => self.var("NVM_HOME").unwrap_or_else(|| self.home.join(r"AppData\Local\nvm")),
            false => self.var("NVM_DIR").unwrap_or_else(|| self.home.join(".nvm")),
        }
    }

    fn fnm_dirs(&self) -> Vec<PathBuf> {
        let mut dirs: Vec<PathBuf> = [
            self.var("FNM_DIR"),
            self.var("XDG_DATA_HOME").map(|d| d.join("fnm")),
            Some(self.home.join(".local/share/fnm")),
            Some(self.home.join("Library/Application Support/fnm")),
            self.var("APPDATA").map(|d| d.join("fnm")),
            self.var("LOCALAPPDATA").map(|d| d.join("fnm")),
        ]
        .into_iter()
        .flatten()
        .collect();
        dirs.dedup();
        dirs
    }

    fn volta_dir(&self) -> PathBuf {
        self.var("VOLTA_HOME")
            .or_else(|| self.var("LOCALAPPDATA").filter(|_| WINDOWS).map(|d| d.join("Volta")))
            .unwrap_or_else(|| self.home.join(".volta"))
    }

    /// The Node.js versions nvm, fnm and Volta keep, newest first.
    pub fn versions(&self) -> Vec<Own> {
        let mut found: Vec<Own> = Vec::new();
        let mut add = |root: PathBuf, version: Option<Version>, by| {
            let bin = bin_of(&root);
            if let Some(version) = version.filter(|_| program_in(&bin, "node").is_some())
                && !found.iter().any(|o| o.bin == bin)
            {
                found.push(Own { version, bin, by });
            }
        };
        let folders = |dir: PathBuf| -> Vec<(PathBuf, Option<Version>)> {
            let entries = fs::read_dir(dir).into_iter().flatten().flatten();
            entries.map(|e| (e.path(), exact_version(&e.file_name().to_string_lossy()))).collect()
        };
        let nvm = self.nvm_dir();
        match WINDOWS {
            false => folders(nvm.join("versions/node")).into_iter().for_each(|(d, v)| add(d, v, "nvm")),
            true => {
                folders(nvm.clone()).into_iter().for_each(|(d, v)| add(d, v, "nvm"));
                // nvm for Windows 2 keeps them below `installs`, some folders down (Phase 21 N1).
                let mut below = vec![(nvm.join("installs"), 0)];
                while let Some((dir, depth)) = below.pop() {
                    for (d, v) in folders(dir) {
                        add(d.clone(), v.or_else(|| version_in(&d)), "nvm");
                        if depth < 3 && d.is_dir() && !d.ends_with("node_modules") {
                            below.push((d, depth + 1));
                        }
                    }
                }
            }
        }
        for dir in self.fnm_dirs() {
            folders(dir.join("node-versions")).into_iter().for_each(|(d, v)| add(d.join("installation"), v, "fnm"));
        }
        folders(self.volta_dir().join("tools/image/node")).into_iter().for_each(|(d, v)| add(d, v, "Volta"));
        found.sort_by_key(|o| std::cmp::Reverse(o.version));
        found
    }

    /// The version a manager gives a new terminal: nvm's `default` alias, fnm's, or Volta's.
    fn manager_default(&self, versions: &[Own]) -> Option<Own> {
        let bin = nvm_default(&self.nvm_dir());
        if let Some(own) = versions.iter().find(|o| Some(&o.bin) == bin.as_ref()) {
            return Some(own.clone());
        }
        let fnm = self.fnm_dirs().into_iter().find_map(|d| fs::canonicalize(d.join("aliases/default")).ok());
        let volta = || {
            let text = fs::read_to_string(self.volta_dir().join("tools/user/platform.json")).ok()?;
            exact_version(serde_json::from_str::<Value>(&text).ok()?["node"]["runtime"].as_str()?)
        };
        match fnm.and_then(|d| version_in(&d)) {
            Some(v) => versions.iter().find(|o| o.by == "fnm" && o.version == v).cloned(),
            None => volta().and_then(|v| versions.iter().find(|o| o.by == "Volta" && o.version == v).cloned()),
        }
    }

    /// The user's `node` on this PATH.
    pub fn node_on_path(&self) -> Option<Found> {
        self.on_path("node").map(|f| Found { on_path: true, ..describe("node", &f) })
    }

    /// Every copy of the user's: on PATH, then in the managers' folders.
    pub fn find(&self) -> Vec<Found> {
        const TOOLS: [&str; 5] = ["node", "bun", "pnpm", "yarn", "corepack"];
        let mut found: Vec<Found> = Vec::new();
        let mut seen = BTreeSet::new();
        for tool in TOOLS {
            for file in self.own_path().filter_map(|d| program_in(d, tool)) {
                if seen.insert((tool, real(&file))) {
                    let first = !found.iter().any(|f| f.tool == tool);
                    found.push(Found { on_path: first, ..describe(tool, &file) });
                }
            }
        }
        for own in self.versions() {
            for tool in TOOLS {
                let Some(file) = program_in(&own.bin, tool).filter(|f| seen.insert((tool, real(f)))) else { continue };
                let one = match tool {
                    "node" => Found {
                        tool,
                        version: Some(show(own.version)),
                        path: file,
                        by: own.by,
                        on_path: false,
                        launcher: false,
                    },
                    _ => describe(tool, &file),
                };
                // Each version's own Corepack, and its launchers, say nothing more.
                if tool == "node" || !(one.launcher || tool == "corepack") {
                    found.push(one);
                }
            }
        }
        found
    }

    /// What `name` ("node", "bun", "pnpm" or "yarn") is in a terminal with this PATH. `linked`: whether
    /// Devid's commands include it.
    pub fn runs(&self, name: &'static str, linked: bool) -> Terminal {
        let bin = self.devid.join("bin");
        for dir in &self.path {
            if same_dir(dir, &bin) {
                if linked {
                    return Terminal::Devid;
                }
            } else if !dir.starts_with(&self.devid)
                && let Some(file) = program_in(dir, name)
            {
                return Terminal::Own(Found { on_path: true, ..describe(name, &file) });
            }
        }
        Terminal::Nothing
    }

    /// Whether Devid's commands are on this PATH at all.
    pub fn has_devid(&self) -> bool {
        self.path.iter().any(|d| same_dir(d, &self.devid.join("bin")))
    }
}

/// What `node` runs in a new terminal.
#[derive(Debug, Clone, PartialEq)]
pub enum Terminal {
    Nothing,
    Devid,
    Own(Found),
}

fn same_dir(a: &Path, b: &Path) -> bool {
    let key = |p: &Path| p.to_string_lossy().trim_end_matches(['/', '\\']).to_lowercase();
    a == b || (WINDOWS && key(a) == key(b))
}

fn real(file: &Path) -> PathBuf {
    crate::paths::canonical(file).unwrap_or_else(|_| file.to_path_buf())
}

/// The file a shell runs for `name` in the folder `dir`.
pub fn program_in(dir: &Path, name: &str) -> Option<PathBuf> {
    let endings: &[&str] = if WINDOWS { &[".exe", ".cmd"] } else { &[""] };
    endings.iter().map(|e| dir.join(format!("{name}{e}"))).find(|f| f.is_file())
}

/// `v24.11.0` or `24.11.0`, and nothing else.
fn exact_version(text: &str) -> Option<Version> {
    let parts: Vec<u32> =
        text.trim().trim_start_matches('v').split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    (parts.len() == 3).then(|| (parts[0], parts[1], parts[2]))
}

/// The version a folder of the path is named after: `…/node/v24.24.0/bin`, `…/Cellar/node/24.24.0/bin`.
fn version_in(path: &Path) -> Option<Version> {
    path.components().rev().find_map(|c| exact_version(&c.as_os_str().to_string_lossy()))
}

/// Who put a program where it is, by the folders on its path, then by the system's records.
fn owner(file: &Path) -> &'static str {
    let parts: Vec<String> = file.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
    let has = |names: &[&str]| parts.iter().any(|p| names.contains(&p.as_str()));
    let starts = |start: &str| parts.iter().any(|p| p.starts_with(start));
    if has(&["node-versions", "fnm_multishells"]) {
        "fnm"
    } else if has(&["cellar", "homebrew", ".linuxbrew"]) {
        "Homebrew"
    } else if has(&["volta", ".volta"]) {
        "Volta"
    } else if has(&[".asdf"]) {
        "asdf"
    } else if has(&["mise"]) {
        "mise"
    } else if starts("nvm") || starts(".nvm") {
        "nvm"
    } else if has(&["nodejs"]) && parts.iter().any(|p| p.starts_with("program files")) {
        "Node.js's installer"
    } else {
        platform::package_owner(file).unwrap_or("")
    }
}

/// A program of the user's by its file: whose it is and its version. Only a real `node`, `bun` or
/// `pnpm` program is asked for its version, and only when no file says it.
fn describe(tool: &'static str, file: &Path) -> Found {
    let target = real(file);
    let mut by = owner(&target);
    if by.is_empty()
        && tool != "node"
        && let Some(node) = file.parent().and_then(|d| program_in(d, "node"))
    {
        // Homebrew's npm and its packages live outside its Cellar: they are their neighbour's.
        by = owner(&real(&node));
    }
    let found = |version: Option<String>, by, launcher| Found {
        tool,
        version,
        path: file.to_path_buf(),
        by,
        on_path: false,
        launcher,
    };
    let part = |name: &str| target.components().any(|c| c.as_os_str() == name);
    let stem = target.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
    if stem == "volta-shim" || (by == "Volta" && !part("image")) {
        return found(None, "Volta", true);
    }
    // nvm for Windows 2, asdf and mise put stand-ins in a folder of their own.
    if (by == "nvm" && file.parent().is_some_and(|d| d.ends_with(".nodejs"))) || part("shims") || stem == "mise" {
        return found(None, by, true);
    }
    if let Some((name, version)) = package(&target).filter(|_| tool != "node") {
        return match name == "corepack" && tool != "corepack" {
            true => found(None, "Corepack", true),
            false => found(Some(version), by, false),
        };
    }
    let version = header_version(&target).or_else(|| version_in(&target)).map(show).or_else(|| {
        // A script named node is some manager's stand-in, and could do anything.
        let program = fs::File::open(&target).ok().and_then(|mut f| {
            let mut start = [0u8; 2];
            io::Read::read_exact(&mut f, &mut start).ok().map(|()| start != *b"#!")
        });
        let asked = (program == Some(true) && stem == tool).then(|| probe(&target, &["--version"]).ok())??;
        let text = String::from_utf8_lossy(&asked.stdout).trim().trim_start_matches('v').to_string();
        exact_version(&text).map(show)
    });
    let launcher = version.is_none();
    found(version, by, launcher)
}

/// The version in the header file that every Node.js on macOS and Linux carries.
fn header_version(node: &Path) -> Option<Version> {
    let text = fs::read_to_string(node.parent()?.parent()?.join("include/node/node_version.h")).ok()?;
    let part = |name: &str| {
        let line = text.lines().find(|l| l.starts_with(&format!("#define NODE_{name}_VERSION ")))?;
        line.split_whitespace().nth(2)?.parse().ok()
    };
    Some((part("MAJOR")?, part("MINOR")?, part("PATCH")?))
}

/// The npm package a command belongs to, and its version: the nearest package.json above it, or on
/// Windows the one that npm's `.cmd` names.
fn package(file: &Path) -> Option<(String, String)> {
    let dirs: Vec<PathBuf> = match file.extension().is_some_and(|e| e.eq_ignore_ascii_case("cmd")) {
        true => vec![cmd_script(file)?.parent()?.to_path_buf()],
        false => Vec::new(),
    };
    let above = dirs.first().map_or(file, |d| d.as_path());
    dirs.iter().map(PathBuf::as_path).chain(above.ancestors().skip(1)).take(8).find_map(|d| {
        let json: Value = serde_json::from_str(&fs::read_to_string(d.join("package.json")).ok()?).ok()?;
        Some((json["name"].as_str()?.to_string(), json["version"].as_str()?.to_string()))
    })
}

/// The script that npm's `.cmd` for a package's command runs: `"%dp0%\node_modules\…\tsc"`.
fn cmd_script(cmd: &Path) -> Option<PathBuf> {
    let text = fs::read_to_string(cmd).ok()?;
    let start = text.find(r"%\node_modules\").or_else(|| text.find(r"%~dp0\node_modules\"))?;
    let rest = &text[start..];
    let rest = &rest[rest.find(r"\node_modules\")? + 1..];
    let end = rest.find('"')?;
    let script = rest[..end].split('\\').fold(cmd.parent()?.to_path_buf(), |dir, part| dir.join(part));
    script.is_file().then_some(script)
}

// ---------------------------------------------------------------------------------------------
// Which Node.js a folder gets.

/// The version a project names.
#[derive(Debug, Clone, PartialEq)]
pub enum Want {
    /// "24", "24.11" or "24.11.0"; empty for "the newest".
    Version(Vec<u32>),
    /// `engines.node`: "^22.13 || >=24".
    Range(String),
}

impl Want {
    /// Whether this very version is what is asked for.
    fn fits(&self, v: Version) -> bool {
        match self {
            Want::Version(parts) => [v.0, v.1, v.2].starts_with(parts),
            Want::Range(range) => node_satisfies(v, range),
        }
    }

    /// Whether Devid's build of a series will do: for a version only the series counts, as
    /// `devid isolate` works for PHP.
    fn fits_series(&self, v: Version) -> bool {
        match self {
            Want::Version(parts) => parts.first().is_none_or(|major| *major == v.0),
            Want::Range(_) => self.fits(v),
        }
    }
}

/// What a project asks for, and where it says so.
#[derive(Debug, Clone, PartialEq)]
pub struct Asked {
    pub want: Want,
    /// As it is written: "lts/jod", ">=22.13".
    pub text: String,
    /// ".nvmrc", ".node-version" or "package.json".
    pub file: &'static str,
}

/// The first lines of a version file, without comments.
fn version_file(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    let line = text.lines().map(|l| l.split('#').next().unwrap_or("").trim()).find(|l| !l.is_empty())?;
    Some(line.to_string())
}

/// What the project around `dir` asks for: the nearest `.nvmrc` or `.node-version` above it, since
/// those name one version, else the nearest `engines.node`. A Ghost site has it one level down, in the
/// Ghost it runs.
pub fn asked(dir: &Path, nvm_dir: &Path) -> Option<Asked> {
    let files = [".nvmrc", ".node-version"];
    let named = dir.ancestors().find_map(|d| {
        files.into_iter().find_map(|file| {
            let text = version_file(&d.join(file))?;
            Some(Asked { want: parse_want(&text, nvm_dir)?, text, file })
        })
    });
    named.or_else(|| {
        dir.ancestors().find_map(|d| {
            let ghost = crate::sites::ghost_config(d).map(|_| d.join("current/package.json"));
            let file = ghost.unwrap_or_else(|| d.join("package.json"));
            let json: Value = serde_json::from_str(&fs::read_to_string(file).ok()?).ok()?;
            let text = json["engines"]["node"].as_str()?.trim().to_string();
            // A range Devid cannot read asks for nothing.
            let readable =
                (0..100).any(|major| node_satisfies((major, 99, 99), &text) || node_satisfies((major, 0, 0), &text));
            readable.then(|| Asked { want: Want::Range(text.clone()), text, file: "package.json" })
        })
    })
}

/// A version file's text: a version, a range, or a name such as `lts/*`, by nvm's own aliases first.
fn parse_want(text: &str, nvm_dir: &Path) -> Option<Want> {
    let name = nvm_alias(nvm_dir, text);
    let lts = |major: u32| Some(Want::Version(vec![major]));
    match name.to_lowercase().as_str() {
        "node" | "stable" | "latest" | "current" | "*" => return Some(Want::Version(Vec::new())),
        "lts/*" | "lts" | "lts/latest" => return lts(LTS.last()?.1),
        named if named.starts_with("lts/") => return lts(LTS.iter().find(|(n, _)| *n == &named[4..])?.1),
        _ => {}
    }
    let version = name.trim_start_matches('v');
    if version.starts_with(|c: char| c.is_ascii_digit()) && !version.contains([' ', '|', '-']) {
        let parts = version.split('.').take_while(|p| !matches!(*p, "x" | "X" | "*"));
        return parts.map(|p| p.parse().ok()).collect::<Option<Vec<u32>>>().map(Want::Version);
    }
    let range = name.starts_with(['^', '~', '>', '<', '=']) || name.contains("||");
    range.then_some(Want::Range(name))
}

/// `name` through nvm's aliases, which are files: default -> lts/* -> lts/jod -> v22.12.0.
fn nvm_alias(nvm_dir: &Path, name: &str) -> String {
    let mut want = name.trim().to_string();
    for _ in 0..5 {
        let safe = !want.contains("..") && want.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-/*".contains(&b));
        let next = fs::read_to_string(nvm_dir.join("alias").join(&want)).ok().map(|s| s.trim().to_string());
        match next.filter(|n| safe && !n.is_empty()) {
            Some(next) => want = next,
            None => break,
        }
    }
    want
}

/// nvm's Node `bin` for a folder (D-036): the version in its `.nvmrc`, else nvm's default alias, as
/// the highest installed `versions/node/v<…>` that matches. None without nvm or a match.
pub fn nvm_bin(nvm_dir: &Path, folder: &Path) -> Option<PathBuf> {
    let read = |p: PathBuf| fs::read_to_string(p).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    match read(folder.join(".nvmrc")) {
        Some(want) => nvm_version(nvm_dir, &want),
        None => nvm_default(nvm_dir),
    }
}

fn nvm_default(nvm_dir: &Path) -> Option<PathBuf> {
    fs::read_to_string(nvm_dir.join("alias/default")).ok().and_then(|want| nvm_version(nvm_dir, &want))
}

fn nvm_version(nvm_dir: &Path, want: &str) -> Option<PathBuf> {
    let parse =
        |v: &str| v.trim_start_matches('v').split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>();
    let wanted = match nvm_alias(nvm_dir, want).as_str() {
        "" => return None,
        "node" | "stable" => Vec::new(),
        w => parse(w)?,
    };
    let versions = nvm_dir.join("versions/node");
    fs::read_dir(&versions)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            parse(&name).filter(|v| v.starts_with(&wanted)).map(|v| (v, name))
        })
        .max()
        .map(|(_, name)| versions.join(name).join("bin"))
}

/// The Node.js a folder gets.
#[derive(Debug, Clone, PartialEq)]
pub struct Picked {
    /// The folder with its `node`, as PATH takes it.
    pub bin: PathBuf,
    pub version: Version,
    /// Devid's series, or None for a copy of the user's.
    pub series: Option<String>,
    /// "Devid" or whose it is.
    pub by: &'static str,
}

impl Picked {
    fn devids(paths: &Paths, (series, version): &(String, Version)) -> Self {
        let bin = bin_of(&Tool::Node(series.clone()).dir(paths));
        Self { bin, version: *version, series: Some(series.clone()), by: "Devid" }
    }

    fn users(own: &Own) -> Self {
        Self { bin: own.bin.clone(), version: own.version, series: None, by: own.by }
    }
}

/// Which Node.js a folder gets, and why.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Choice {
    /// None: whatever `node` PATH has, if any.
    pub node: Option<Picked>,
    /// The site's own setting.
    pub set: Option<String>,
    /// What the project's files ask for, when the site has no setting.
    pub asked: Option<Asked>,
    /// Why the folder does not get what it asks for, and what to do.
    pub problem: Option<String>,
    /// With a problem: the series of Devid's that would solve it, if one would.
    pub offer: Option<&'static str>,
}

/// The series of Devid's to offer where `major` is asked for: the nearest one that is not older,
/// else the newest.
pub fn nearest(major: u32) -> &'static str {
    SERIES.iter().find(|s| s.parse::<u32>().is_ok_and(|s| s >= major)).unwrap_or(&SERIES[SERIES.len() - 1])
}

/// The Node.js for `dir`, in the site `site` if it is in one:
///
/// 1. the site's own setting (`devid node use 24 --site shop`);
/// 2. what the project asks for: `.nvmrc` or `.node-version`, else `engines.node`;
/// 3. the default.
///
/// With `own` as the default, the user's copies come before Devid's in 2 and 3; with a series of
/// Devid's, only an exact version that Devid does not have comes from the user's. Without any
/// Node.js of Devid's it is nvm's, by `.nvmrc` or its default, as before Phase 21; the default also
/// where nvm lacks what `.nvmrc` asks for, since the login shell's PATH often has no `node` at all.
pub fn choose(paths: &Paths, node: &config::Node, site: Option<&str>, dir: &Path, look: &Look) -> Choice {
    let mine = installed(paths);
    let set = site.and_then(|s| node.sites.get(s).cloned());
    let devids = |m: &(String, Version)| Picked::devids(paths, m);
    if mine.is_empty() && set.is_none() {
        let nvm = look.nvm_dir();
        let bin = if WINDOWS { None } else { nvm_bin(&nvm, dir).or_else(|| nvm_default(&nvm)) };
        let node = bin.and_then(|bin| Some(Picked { version: version_in(&bin)?, bin, series: None, by: "nvm" }));
        return Choice { node, ..Choice::default() };
    }
    let own = look.versions();
    let mut choice = Choice { set, ..Choice::default() };
    if let Some(series) = &choice.set {
        let major = series.parse().unwrap_or(0);
        let picked = mine.iter().find(|(s, _)| s == series).map(devids);
        choice.node = picked.or_else(|| own.iter().find(|o| o.version.0 == major).map(Picked::users));
        if choice.node.is_some() {
            return choice;
        }
        let get = if SERIES.contains(&series.as_str()) { series } else { nearest(major) };
        choice.offer = SERIES.into_iter().find(|s| s == series);
        choice.problem = Some(format!(
            "it is set to Node.js {series}, which is not here any more; `devid node install {get}` gets {}",
            if get == series { "it".to_string() } else { format!("the nearest one, {get}") }
        ));
    }
    let default = mine.iter().find(|(s, _)| *s == node.default);
    if choice.set.is_none() {
        choice.asked = asked(dir, &look.nvm_dir());
    }
    if let Some(asked) = &choice.asked {
        choice.node = fitting(paths, node, look, &asked.want);
        if choice.node.is_some() {
            return choice;
        }
        let (problem, offer) = unmet(asked);
        (choice.problem, choice.offer) = (Some(problem), offer);
    }
    choice.node = default.map(devids).or_else(|| look.manager_default(&own).map(|o| Picked::users(&o)));
    if choice.node.is_none() && look.node_on_path().is_none() {
        // The user's own is gone: Devid's stands in until they decide (`devid doctor` says so).
        choice.node = mine.last().map(devids);
    }
    choice
}

/// The Node.js that meets `want`, if one is here: with `own` as the default the user's before
/// Devid's, else Devid's, except for an exact version that only the user has.
pub fn fitting(paths: &Paths, node: &config::Node, look: &Look, want: &Want) -> Option<Picked> {
    let (mine, own) = (installed(paths), look.versions());
    let default = mine.iter().find(|(s, _)| *s == node.default);
    let from_devid = || {
        let fits = |m: &&(String, Version)| want.fits_series(m.1);
        default.filter(fits).or_else(|| mine.iter().rev().find(fits)).map(|m| Picked::devids(paths, m))
    };
    let from_user = || {
        // For a range the version the user works with anyway; for a version the newest of it.
        let usual = match want {
            Want::Range(_) => look.manager_default(&own).filter(|o| want.fits(o.version)),
            Want::Version(_) => None,
        };
        usual.or_else(|| own.iter().find(|o| want.fits(o.version)).cloned()).map(|o| Picked::users(&o)).or_else(|| {
            let found = look.node_on_path()?;
            let version = exact_version(found.version.as_ref()?).filter(|v| want.fits(*v))?;
            Some(Picked { bin: found.path.parent()?.to_path_buf(), version, series: None, by: found.by })
        })
    };
    let exact = || match want {
        Want::Version(parts) if parts.len() == 3 => own.iter().find(|o| want.fits(o.version)).map(Picked::users),
        _ => None,
    };
    match default {
        Some(_) => exact().or_else(from_devid).or_else(from_user),
        None => from_user().or_else(from_devid),
    }
}

/// What `devid doctor` and a command's log say of a version nobody has, and the series of Devid's that
/// is one.
fn unmet(asked: &Asked) -> (String, Option<&'static str>) {
    let major = match &asked.want {
        Want::Version(parts) => parts.first().copied().unwrap_or(0),
        Want::Range(range) => SERIES
            .iter()
            .filter_map(|s| s.parse().ok())
            .find(|s| node_satisfies((*s, 999, 0), range))
            .unwrap_or_else(|| range.split(|c: char| !c.is_ascii_digit()).find_map(|p| p.parse().ok()).unwrap_or(0)),
    };
    let series = nearest(major);
    let meets = series.parse() == Ok(major);
    let offer = match meets {
        true => format!("`devid node install {series}` gets it"),
        false => format!("the nearest Devid has is {series} (`devid node install {series}`)"),
    };
    let file = if asked.file == "package.json" { "package.json's engines" } else { asked.file };
    let problem = format!("{file} asks for Node.js {}, which is not here; {offer}", asked.text);
    (problem, meets.then_some(series))
}

/// The variables Node.js, Bun and what they run get, unless the user set them (D-072): the Devid
/// CA, which they do not read from the system, and for Devid's Corepack that it does not stop to ask
/// before it downloads Yarn, nor writes the version it took into the project's package.json.
pub fn vars(paths: &Paths) -> Vec<(&'static str, OsString)> {
    let ca = crate::ca::ca_cert(paths);
    let mut vars = Vec::new();
    if Tool::Corepack.installed(paths) {
        vars.push(("COREPACK_ENABLE_DOWNLOAD_PROMPT", OsString::from("0")));
        vars.push(("COREPACK_ENABLE_AUTO_PIN", OsString::from("0")));
    }
    if ca.is_file() {
        vars.push(("NODE_EXTRA_CA_CERTS", ca.into_os_string()));
    }
    vars
}

/// The PATH of a command (`commands::Commands::env_for`). `look` holds the login shell's own.
///
/// 1. Devid's Node.js, when that is the choice: the program itself, so that nothing chooses twice.
/// 2. Devid's commands, so `php` and `mongosh` are its own whatever an npm package brings.
/// 3. The user's Node.js, when that is the choice; or the packages of Devid's.
/// 4. The login shell's PATH.
/// 5. Once Devid installed any of these: a pnpm that only nvm's default has, then Devid's Bun and
///    pnpm, for programs that nothing before them has.
pub fn command_path(paths: &Paths, choice: &Choice, look: &Look) -> Vec<PathBuf> {
    let (mut path, mut after) = (Vec::new(), Vec::new());
    if let Some(node) = &choice.node {
        match &node.series {
            Some(series) => {
                path.push(node.bin.clone());
                after.push(global_bin(paths, series));
            }
            None => after.push(node.bin.clone()),
        }
    }
    path.push(install::bin_dir(paths));
    path.extend(after);
    path.extend(look.path.iter().cloned());
    if any_installed(paths) {
        path.extend(look.manager_default(&look.versions()).map(|o| o.bin));
        path.extend([Tool::Bun, Tool::Pnpm].iter().filter(|t| t.installed(paths)).map(|t| t.dir(paths)));
    }
    path
}

/// Whether `name` is one of the shims for Node.js, Bun and pnpm.
pub fn is_command(name: &str) -> bool {
    NODE_COMMANDS.contains(&name) || ["pnpm", "bun", "bunx"].contains(&name) || series_of(name).is_some()
}

/// "24" for `node24`.
pub fn series_of(name: &str) -> Option<&str> {
    name.strip_prefix("node").filter(|s| SERIES.contains(s))
}

pub fn installed_series(paths: &Paths, series: &str) -> Option<Picked> {
    installed(paths).iter().find(|(s, _)| s == series).map(|m| Picked::devids(paths, m))
}

/// What a shim runs, before its arguments, and the folder whose `node` it runs on.
pub struct Run {
    pub program: Command,
    pub node: Option<PathBuf>,
}

/// The program behind a shim's `name` in a folder that gets the Node.js `picked`, or without one
/// whatever else PATH has. npm and Corepack are scripts, which run on their Node.js directly.
pub fn run(
    paths: &Paths,
    config: &config::Node,
    name: &str,
    picked: Option<&Picked>,
    look: &Look,
) -> Result<Run, String> {
    let program = |file: &Path, node: Option<PathBuf>| Run { program: Command::new(file), node };
    let bin = picked.map(|p| p.bin.clone());
    let node = bin.as_ref().and_then(|b| program_in(b, "node"));
    let script = |node: &Path, script: PathBuf| {
        let mut cmd = Command::new(node);
        cmd.arg(script);
        Run { program: cmd, node: node.parent().map(Path::to_path_buf) }
    };
    let missing = |what: &str| format!("no {name} here; `devid {what} install` installs one");
    let elsewhere = |what: &str| look.on_path(name).map(|f| program(&f, None)).ok_or_else(|| missing(what));
    match name {
        "npm" | "npx" => {
            let root = bin.as_ref().and_then(|b| if WINDOWS { Some(b.as_path()) } else { b.parent() });
            let file = root.map(|r| npm_in(r).join("bin").join(format!("{name}-cli.js"))).filter(|f| f.is_file());
            match (node, file) {
                (Some(node), Some(file)) => Ok(script(&node, file)),
                _ => elsewhere("node"),
            }
        }
        "corepack" | "yarn" => {
            // The user's Node.js may have its own.
            let devids = name == "yarn" && config.yarn == DEVIDS;
            let own = bin.as_ref().filter(|_| !devids && picked.is_some_and(|p| p.series.is_none()));
            if let Some(file) = own.and_then(|b| program_in(b, name)) {
                return Ok(program(&file, bin));
            }
            let file = Tool::Corepack.dir(paths).join("dist").join(format!("{name}.js"));
            match (node.or_else(|| look.on_path("node")), file.is_file()) {
                (Some(node), true) => Ok(script(&node, file)),
                _ => elsewhere("node"),
            }
        }
        "bun" | "bunx" if config.bun == DEVIDS && Tool::Bun.installed(paths) => {
            let mut run = program(&Tool::Bun.program(paths), bin);
            if name == "bunx" {
                run.program.arg("x");
            }
            Ok(run)
        }
        "pnpm" if config.pnpm == DEVIDS && Tool::Pnpm.installed(paths) => Ok(program(&Tool::Pnpm.program(paths), bin)),
        // `npm install -g pnpm` works too.
        "bun" | "bunx" => global_command(paths, name, picked).map_or_else(|| elsewhere("bun"), Ok),
        "pnpm" => global_command(paths, name, picked).map_or_else(|| elsewhere("pnpm"), Ok),
        "node" => node.map(|n| program(&n, bin)).map_or_else(|| elsewhere("node"), Ok),
        _ if series_of(name).is_some() => node.map(|n| program(&n, bin)).ok_or_else(|| missing("node")),
        _ => global_command(paths, name, picked)
            .or_else(|| look.on_path(name).map(|f| program(&f, None)))
            .ok_or_else(|| "its npm package is no longer installed".into()),
    }
}

/// A global package's command, on the series it was installed with: the chosen one's if that has
/// it, else the newest that does.
fn global_command(paths: &Paths, name: &str, picked: Option<&Picked>) -> Option<Run> {
    let chosen = picked.and_then(|p| p.series.clone());
    let others = SERIES.iter().rev().map(|s| s.to_string());
    let file = if WINDOWS { format!("{name}.cmd") } else { name.to_string() };
    let (file, bin) = chosen.into_iter().chain(others).find_map(|series| {
        let file = Some(global_bin(paths, &series).join(&file)).filter(|f| f.is_file())?;
        Some((file, installed_series(paths, &series)?.bin))
    })?;
    // Windows' `.cmd` would take some arguments apart; the script it runs does not.
    let program = match cmd_script(&file).filter(|s| s.extension().is_none_or(|e| e != "exe")) {
        Some(script) if WINDOWS => {
            let mut cmd = Command::new(bin.join("node.exe"));
            cmd.arg(script);
            cmd
        }
        _ => Command::new(&file),
    };
    Some(Run { program, node: Some(bin) })
}

/// Whether Devid's copy of a tool is the default.
pub fn is_devids(node: &config::Node, tool: &Tool) -> bool {
    !matches!(default_of(node, tool), "" | OWN)
}

/// Whose default a tool has: `OWN`, a series, or `DEVIDS`; "" before the first install.
pub fn default_of<'a>(node: &'a config::Node, tool: &Tool) -> &'a str {
    match tool {
        Tool::Bun => &node.bun,
        Tool::Pnpm => &node.pnpm,
        Tool::Corepack => &node.yarn,
        Tool::Node(_) => &node.default,
    }
}

pub fn set_default(node: &mut config::Node, tool: &Tool, value: &str) {
    match tool {
        Tool::Bun => node.bun = value.into(),
        Tool::Pnpm => node.pnpm = value.into(),
        Tool::Corepack => node.yarn = value.into(),
        Tool::Node(_) => node.default = value.into(),
    }
}

/// The default a first install sets: the user's own copy where there is one, else Devid's.
pub fn first_default(tool: &Tool, found: &[Found]) -> String {
    let name = tool.command();
    match (found.iter().any(|f| f.tool == name), tool) {
        (true, _) => OWN.into(),
        (false, Tool::Node(series)) => series.clone(),
        (false, _) => DEVIDS.into(),
    }
}

// ---------------------------------------------------------------------------------------------
// For the replies.

/// What Devid installed, and whose copies are the defaults.
pub fn installed_json(paths: &Paths, node: &config::Node) -> Value {
    let series = SERIES.iter().map(|s| Tool::Node(s.to_string()));
    let list: Vec<Value> = series
        .chain([Tool::Bun, Tool::Pnpm, Tool::Corepack])
        .filter(|t| t.installed(paths))
        .map(|t| {
            let (name, series) = t.slot();
            let default = match series {
                Some(s) => node.default == s,
                None => is_default(paths, node, &t),
            };
            json!({"tool": name, "series": series, "label": t.label(), "version": t.version(paths),
                   "default": default, "dir": t.dir(paths).display().to_string()})
        })
        .collect();
    json!({"installed": list, "default": node.default, "bun": node.bun, "pnpm": node.pnpm, "yarn": node.yarn,
           "sites": node.sites})
}

pub fn choice_json(choice: &Choice) -> Value {
    let node = choice.node.as_ref();
    json!({
        "version": node.map(|n| show(n.version)), "by": node.map(|n| n.by), "series": node.map(|n| n.series.clone()),
        "set": choice.set, "problem": choice.problem, "offer": choice.offer,
        "asked": choice.asked.as_ref().map(|a| json!({"file": a.file, "text": a.text})),
    })
}

/// What a new terminal runs for a tool with these settings: `{"runs": "devid" | "own" | "nothing",
/// "text", "on_path"}`. `on_path` is false when Devid's commands are not on PATH at all.
pub fn terminal_json(look: &Look, node: &config::Node, tool: &Tool, paths: &Paths) -> Value {
    let (runs, text, path) = match look.runs(tool.command(), is_default(paths, node, tool)) {
        Terminal::Devid => {
            let version = match tool {
                Tool::Node(_) => Tool::Node(node.default.clone()).version(paths),
                _ => tool.version(paths),
            };
            let version = version.unwrap_or_default();
            let text = match tool {
                Tool::Node(_) => format!("Devid's Node.js {version}"),
                Tool::Corepack => format!("Devid's Yarn (Corepack {version})"),
                _ => format!("Devid's {} {version}", tool.label()),
            };
            ("devid", text, None)
        }
        Terminal::Own(found) => ("own", found.text(), Some(found.path.display().to_string())),
        Terminal::Nothing => ("nothing", String::new(), None),
    };
    json!({"runs": runs, "text": text, "path": path, "on_path": look.has_devid(), "note": look.note})
}

/// Whether Devid's commands include the tool's: its copy is the default, and here.
fn is_default(paths: &Paths, node: &config::Node, tool: &Tool) -> bool {
    match tool {
        Tool::Node(_) => Tool::Node(node.default.clone()).installed(paths),
        Tool::Corepack => yarn_is_devids(paths, node),
        _ => is_devids(node, tool) && tool.installed(paths),
    }
}

/// Everything `devid node list` and `devid doctor` show: Devid's copies, the user's, what a new
/// terminal runs, and each site that has a Node.js of its own choice or asks for one.
pub fn report(paths: &Paths, config: &config::Config, look: &Look) -> Value {
    let mut report = installed_json(paths, &config.node);
    let own = look.find();
    report["own"] = own.iter().map(Found::json).collect();
    report["series"] = json!(SERIES);
    report["note"] = json!(look.note);
    report["terminal"] = json!({
        "node": terminal_json(look, &config.node, &Tool::Node(DEFAULT_SERIES.into()), paths),
        "bun": terminal_json(look, &config.node, &Tool::Bun, paths),
        "pnpm": terminal_json(look, &config.node, &Tool::Pnpm, paths),
        "yarn": terminal_json(look, &config.node, &Tool::Corepack, paths),
    });
    // What a site gets that has no setting and asks for nothing.
    report["usual"] = choice_json(&choose(paths, &config.node, None, Path::new("/"), look));
    let sites = crate::sites::resolve(config);
    let (mine, theirs) = (installed(paths), look.versions());
    let chosen = sites.iter().filter_map(|s| {
        let mut choice = choose(paths, &config.node, Some(&s.name), &s.path, look);
        // `choose` leaves this out where the files decide nothing: the site is set to one, or there is
        // none of Devid's and nvm's is taken as it always was.
        choice.asked = choice.asked.or_else(|| asked(&s.path, &look.nvm_dir()));
        if let (None, true, Some(asked)) = (&choice.set, mine.is_empty(), &choice.asked) {
            let here = choice.node.as_ref().map(|n| n.version).into_iter().chain(theirs.iter().map(|o| o.version));
            if !here.into_iter().any(|v| asked.want.fits(v)) {
                let (problem, offer) = unmet(asked);
                (choice.problem, choice.offer) = (Some(problem), offer);
            }
        }
        (choice.set.is_some() || choice.asked.is_some()).then(|| {
            let mut v = choice_json(&choice);
            v["site"] = s.name.clone().into();
            v
        })
    });
    report["choices"] = chosen.collect();
    report
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg_attr(
        windows,
        ignore = "nvm is Unix-only, and its `lts/*` alias cannot be a Windows file name; Node comes from the user's PATH there"
    )]
    #[test]
    fn nvm_picks_the_highest_matching_installed_node() {
        let root = std::env::temp_dir().join(format!("devid-nvm-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (nvm, app) = (root.join("nvm"), root.join("app"));
        for v in ["v20.11.1", "v22.12.0", "v22.9.0", "v24.20.0"] {
            fs::create_dir_all(nvm.join("versions/node").join(v).join("bin")).unwrap();
        }
        fs::create_dir_all(nvm.join("alias/lts")).unwrap();
        fs::create_dir_all(&app).unwrap();
        let bin = |v: &str| Some(nvm.join("versions/node").join(v).join("bin"));

        assert_eq!(nvm_bin(&nvm, &app), None, "no .nvmrc and no default alias");
        fs::write(nvm.join("alias/default"), "24\n").unwrap();
        assert_eq!(nvm_bin(&nvm, &app), bin("v24.20.0"), "default alias");
        fs::write(app.join(".nvmrc"), "v22").unwrap();
        assert_eq!(nvm_bin(&nvm, &app), bin("v22.12.0"), ".nvmrc wins; 22.12 > 22.9, numerically");
        fs::write(app.join(".nvmrc"), "lts/*").unwrap();
        fs::write(nvm.join("alias/lts/*"), "lts/iron").unwrap();
        fs::write(nvm.join("alias/lts/iron"), "v20.11.1").unwrap();
        assert_eq!(nvm_bin(&nvm, &app), bin("v20.11.1"), "aliases are followed");
        fs::write(app.join(".nvmrc"), "node").unwrap();
        assert_eq!(nvm_bin(&nvm, &app), bin("v24.20.0"), "node: the newest");
        fs::write(app.join(".nvmrc"), "18").unwrap();
        assert_eq!(nvm_bin(&nvm, &app), None, "not installed: PATH stays as it is");
        fs::write(app.join(".nvmrc"), "../../etc/x").unwrap();
        assert_eq!(nvm_bin(&nvm, &app), None);
        fs::remove_dir_all(&root).unwrap();
    }

    /// A test's folders: Devid's home, the user's home and a site.
    struct Files {
        root: PathBuf,
        paths: Paths,
        home: PathBuf,
        site: PathBuf,
    }

    impl Files {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("devid-node-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            let (home, site) = (root.join("user"), root.join("sites/shop"));
            fs::create_dir_all(&home).unwrap();
            fs::create_dir_all(&site).unwrap();
            Self { paths: Paths { home: root.join("devid") }, home, site, root }
        }

        fn put(&self, file: PathBuf, text: &str) -> PathBuf {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(&file, text).unwrap();
            file
        }

        /// Devid's own copy of a tool.
        fn devids(&self, tool: Tool, version: &str) {
            self.put(tool.program(&self.paths), "");
            self.put(tool.dir(&self.paths).join(VERSION_FILE), version);
        }

        /// A version in nvm's folder.
        fn nvm(&self, version: &str) -> PathBuf {
            let versions = if WINDOWS { "nvm" } else { ".nvm/versions/node" };
            let bin = bin_of(&self.home.join(versions).join(format!("v{version}")));
            self.put(bin.join(exe("node")), "");
            bin
        }

        /// The user's environment with these folders on PATH.
        fn look(&self, path: &[&Path]) -> Look {
            let mut vars = vec![
                (OsString::from("HOME"), self.home.clone().into_os_string()),
                ("PATH".into(), std::env::join_paths(path).unwrap()),
            ];
            if WINDOWS {
                vars.push(("NVM_HOME".into(), self.home.join("nvm").into_os_string()));
            }
            Look::new(&self.paths, vars)
        }

        fn choose(&self, node: &config::Node, look: &Look) -> Choice {
            choose(&self.paths, node, Some("shop"), &self.site, look)
        }
    }

    impl Drop for Files {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn exe(name: &str) -> String {
        format!("{name}{}", std::env::consts::EXE_SUFFIX)
    }

    fn default(series: &str) -> config::Node {
        config::Node { default: series.into(), ..config::Node::default() }
    }

    fn got(choice: &Choice) -> (String, &'static str) {
        choice.node.as_ref().map_or((String::new(), ""), |n| (show(n.version), n.by))
    }

    #[test]
    fn a_project_names_its_node() {
        let f = Files::new("asked");
        let nvm = f.home.join(".nvm");
        let ask = |file: &str, text: &str| {
            let path = f.put(f.site.join(file), text);
            let asked = asked(&f.site, &nvm);
            fs::remove_file(path).unwrap();
            asked.map(|a| (a.want, a.file))
        };
        let version = |parts: &[u32], file| Some((Want::Version(parts.to_vec()), file));
        assert_eq!(ask(".nvmrc", "v24.11.0\n"), version(&[24, 11, 0], ".nvmrc"));
        assert_eq!(ask(".nvmrc", "# ours\n\n22 # LTS\n"), version(&[22], ".nvmrc"));
        assert_eq!(ask(".node-version", "24.x"), version(&[24], ".node-version"));
        assert_eq!(ask(".nvmrc", "lts/jod"), version(&[22], ".nvmrc"));
        assert_eq!(ask(".nvmrc", "lts/*"), version(&[LTS.last().unwrap().1], ".nvmrc"));
        assert_eq!(ask(".nvmrc", "node"), version(&[], ".nvmrc"));
        assert_eq!(ask(".nvmrc", "../../etc/passwd"), None);
        let engines = |range: &str| format!(r#"{{"engines": {{"node": "{range}"}}}}"#);
        let range = |range: &str| Some((Want::Range(range.into()), "package.json"));
        assert_eq!(ask("package.json", &engines("^22.13 || >=24")), range("^22.13 || >=24"));
        assert_eq!(ask("package.json", &engines("whatever")), None, "a range nobody can read asks for nothing");
        assert_eq!(ask("package.json", "{}"), None);

        // A folder further up counts, and a version file before package.json, wherever it is.
        f.put(f.root.join("sites/.nvmrc"), "22");
        f.put(f.site.join("package.json"), &engines(">=24"));
        assert_eq!(asked(&f.site, &nvm).unwrap().want, Want::Version(vec![22]));

        // A Ghost site asks for what the Ghost in it needs.
        fs::remove_file(f.root.join("sites/.nvmrc")).unwrap();
        for (file, text) in [(".ghost-cli", "{}"), ("current/index.js", ""), ("config.development.json", "{}")] {
            f.put(f.site.join(file), text);
        }
        f.put(f.site.join("current/package.json"), &engines("^26.15.1"));
        assert_eq!(asked(&f.site, &nvm).unwrap().want, Want::Range("^26.15.1".into()));
    }

    #[cfg_attr(windows, ignore = "nvm is Unix-only")]
    #[test]
    fn without_devids_node_a_site_gets_nvms() {
        let f = Files::new("nvm-alone");
        f.nvm("22.24.0");
        f.nvm("24.24.0");
        f.put(f.home.join(".nvm/alias/default"), "24");
        let look = f.look(&[]);
        assert_eq!(got(&f.choose(&default(""), &look)), ("24.24.0".into(), "nvm"));
        let rc = f.put(f.site.join(".nvmrc"), "22");
        assert_eq!(got(&f.choose(&default(""), &look)), ("22.24.0".into(), "nvm"));
        fs::write(&rc, "20").unwrap();
        assert_eq!(got(&f.choose(&default(""), &look)), ("24.24.0".into(), "nvm"), "20 is not here: the default");
    }

    #[test]
    fn a_site_gets_its_setting_then_its_files_then_the_default() {
        let f = Files::new("choose");
        let none = f.look(&[]);
        assert_eq!(f.choose(&default(""), &none), Choice::default(), "nothing here, and nothing said");

        f.devids(Tool::Node("22".into()), "22.24.0");
        f.devids(Tool::Node("24".into()), "24.24.0");
        let mut node = default("24");
        assert_eq!(got(&f.choose(&node, &none)), ("24.24.0".into(), "Devid"));
        let rc = f.put(f.site.join(".nvmrc"), "22.1.0");
        assert_eq!(got(&f.choose(&node, &none)), ("22.24.0".into(), "Devid"), "only the series counts");
        node.sites.insert("shop".into(), "24".into());
        let choice = f.choose(&node, &none);
        assert_eq!((got(&choice).0.as_str(), &choice.asked), ("24.24.0", &None), "the setting wins");
        node.sites.insert("shop".into(), "26".into());
        let choice = f.choose(&node, &none);
        assert_eq!(got(&choice).0, "24.24.0", "the default stands in for a series that is gone");
        assert!(choice.problem.unwrap().contains("devid node install 26"));
        node.sites.clear();

        fs::write(&rc, "20").unwrap();
        let choice = f.choose(&node, &none);
        assert_eq!(got(&choice).0, "24.24.0");
        let problem = choice.problem.unwrap();
        assert!(
            problem.contains(".nvmrc asks for Node.js 20") && problem.contains("nearest Devid has is 22"),
            "{problem}"
        );
        fs::remove_file(rc).unwrap();
        f.put(f.site.join("package.json"), r#"{"engines": {"node": "^22"}}"#);
        assert_eq!(got(&f.choose(&node, &none)).0, "22.24.0");
    }

    #[test]
    fn beside_nvm_the_default_says_whose_copy_comes_first() {
        let f = Files::new("beside");
        let bin = f.nvm("24.22.3");
        f.nvm("20.11.1");
        let look = f.look(&[&bin]);
        assert_eq!(look.versions().iter().map(|o| show(o.version)).collect::<Vec<_>>(), ["24.22.3", "20.11.1"]);

        f.devids(Tool::Node("24".into()), "24.24.0");
        let (own, devids) = (default(OWN), default("24"));
        assert_eq!(f.choose(&own, &look).node, None, "PATH's own node stays");
        assert_eq!(got(&f.choose(&devids, &look)), ("24.24.0".into(), "Devid"));

        let rc = f.put(f.site.join(".nvmrc"), "24");
        assert_eq!(got(&f.choose(&own, &look)), ("24.22.3".into(), "nvm"));
        assert_eq!(got(&f.choose(&devids, &look)), ("24.24.0".into(), "Devid"));
        for (asked, by) in [("24.22.3", "nvm"), ("20", "nvm"), ("24.1.0", "Devid")] {
            fs::write(&rc, asked).unwrap();
            assert_eq!(f.choose(&devids, &look).node.unwrap().by, by, "{asked}");
        }
        // The site's own setting is Devid's copy, whoever has the default.
        let mut set = own.clone();
        set.sites.insert("shop".into(), "24".into());
        assert_eq!(got(&f.choose(&set, &look)), ("24.24.0".into(), "Devid"));
        // The user removed nvm later: Devid's stands in.
        fs::remove_file(rc).unwrap();
        fs::remove_dir_all(f.home.join(if WINDOWS { "nvm" } else { ".nvm" })).unwrap();
        assert_eq!(got(&f.choose(&own, &look)), ("24.24.0".into(), "Devid"));
    }

    #[test]
    fn the_users_copy_that_fits_is_found() {
        let f = Files::new("fitting");
        let (old, new) = (f.nvm("20.11.1"), f.nvm("24.22.3"));
        let look = f.look(&[&old]);
        let fit = |node: &config::Node, range: &str| {
            fitting(&f.paths, node, &look, &Want::Range(range.into())).map(|p| (p.bin, p.by))
        };
        assert_eq!(fit(&default(""), "^20.19.0 || >=22.12.0"), Some((new.clone(), "nvm")), "nothing to download");
        assert_eq!(fit(&default(""), ">=26"), None);
        f.devids(Tool::Node("26".into()), "26.15.1");
        assert_eq!(fit(&default(OWN), ">=22"), Some((new, "nvm")));
        assert_eq!(fit(&default(OWN), ">=26").unwrap().1, "Devid");
        assert_eq!(fit(&default("26"), ">=22").unwrap().1, "Devid");
    }

    /// Stand-ins of version managers pick a version, and may download it, when they run: their files
    /// say what they are, and nothing starts them.
    #[cfg(unix)]
    #[test]
    fn launchers_are_known_by_their_files() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let f = Files::new("launchers");
        let ran = f.root.join("ran");
        let trap = format!("#!/bin/sh\ntouch '{}'\necho 9.9.9\n", ran.display());
        let program = |file: PathBuf| {
            let file = f.put(file, &trap);
            fs::set_permissions(&file, fs::Permissions::from_mode(0o755)).unwrap();
            file
        };
        let volta = f.home.join(".volta/bin");
        let shim = program(volta.join("volta-shim"));
        symlink(&shim, volta.join("node")).unwrap();
        let asdf = f.home.join(".asdf/shims");
        program(asdf.join("pnpm"));
        let modules = f.root.join("opt/lib/node_modules");
        program(modules.join("corepack/dist/yarn.js"));
        f.put(modules.join("corepack/package.json"), r#"{"name": "corepack", "version": "0.37.0"}"#);
        fs::create_dir_all(f.root.join("opt/bin")).unwrap();
        symlink("../lib/node_modules/corepack/dist/yarn.js", f.root.join("opt/bin/yarn")).unwrap();

        let look = f.look(&[&volta, &asdf, &f.root.join("opt/bin")]);
        let found: Vec<(&str, &str, bool)> = look.find().iter().map(|o| (o.tool, o.by, o.launcher)).collect();
        assert_eq!(found, [("node", "Volta", true), ("pnpm", "asdf", true), ("yarn", "Corepack", true)]);
        assert_eq!(look.find()[1].text(), "pnpm (asdf's launcher)");
        let own = program(f.root.join("own/pnpm"));
        assert_eq!(f.look(&[&f.root.join("own")]).find()[0].text(), format!("pnpm ({})", own.display()));
        assert!(!ran.exists(), "none of them ran");
    }

    #[cfg(unix)]
    #[test]
    fn fnm_and_volta_versions_are_found_and_a_package_says_its_version() {
        let f = Files::new("managers");
        f.put(f.home.join(".local/share/fnm/node-versions/v22.13.0/installation/bin/node"), "");
        f.put(f.home.join(".volta/tools/image/node/24.1.0/bin/node"), "");
        f.put(f.home.join(".volta/tools/user/platform.json"), r#"{"node": {"runtime": "24.1.0"}}"#);
        let prefix = f.root.join("opt/homebrew");
        f.put(prefix.join("lib/node_modules/pnpm/package.json"), r#"{"name": "pnpm", "version": "11.2.0"}"#);
        f.put(prefix.join("lib/node_modules/pnpm/bin/pnpm.cjs"), "");
        fs::create_dir_all(prefix.join("bin")).unwrap();
        std::os::unix::fs::symlink("../lib/node_modules/pnpm/bin/pnpm.cjs", prefix.join("bin/pnpm")).unwrap();
        let look = f.look(&[&prefix.join("bin")]);
        let versions: Vec<_> = look.versions().iter().map(|o| (show(o.version), o.by)).collect();
        assert_eq!(versions, [("24.1.0".to_string(), "Volta"), ("22.13.0".to_string(), "fnm")]);
        assert_eq!(look.manager_default(&look.versions()).unwrap().by, "Volta");
        let found = look.find();
        assert_eq!(found.iter().find(|o| o.tool == "node").unwrap().text(), "Node.js 24.1.0 (Volta)");
        let pnpm = found.into_iter().find(|o| o.tool == "pnpm").unwrap();
        assert_eq!((pnpm.version.as_deref(), pnpm.by, pnpm.on_path), (Some("11.2.0"), "Homebrew", true));
    }

    #[test]
    fn a_terminal_runs_whichever_folder_comes_first() {
        let f = Files::new("terminal");
        let nvm = f.nvm("24.22.3");
        let bin = f.paths.home.join("bin");
        f.put(bin.join(exe("node")), "");
        let runs = |path: &[&Path], linked| f.look(path).runs("node", linked);
        assert_eq!(runs(&[&bin, &nvm], true), Terminal::Devid);
        assert!(matches!(runs(&[&bin, &nvm], false), Terminal::Own(o) if o.by == "nvm"));
        assert!(matches!(runs(&[&nvm, &bin], true), Terminal::Own(o) if o.version.as_deref() == Some("24.22.3")));
        assert_eq!(runs(&[&bin], false), Terminal::Nothing);
        assert!(f.look(&[&bin]).on_path("node").is_none(), "Devid's shim is not the user's copy");
    }

    #[test]
    fn commands_are_linked_only_for_devids_default() {
        let f = Files::new("commands");
        let names = |node: &config::Node| commands(&f.paths, node).into_iter().collect::<Vec<_>>();
        assert!(names(&default("")).is_empty(), "an update from before Phase 21 links nothing");
        f.devids(Tool::Node("24".into()), "24.24.0");
        f.devids(Tool::Pnpm, "12.31.0");
        let global = global_bin(&f.paths, "24");
        for name in ["tsc", "php", "devid", "node"] {
            f.put(global.join(if WINDOWS { format!("{name}.cmd") } else { name.into() }), "");
        }
        assert_eq!(names(&default(OWN)), ["node24"]);
        let node = config::Node { pnpm: DEVIDS.into(), ..default("24") };
        assert_eq!(names(&node), ["corepack", "node", "node24", "npm", "npx", "pnpm", "tsc"]);
        // Yarn goes with Devid's Node.js, or on its own beside the user's.
        f.put(Tool::Corepack.program(&f.paths), "");
        assert!(names(&node).contains(&"yarn".to_string()));
        assert!(!names(&config::Node { yarn: OWN.into(), ..node }).contains(&"yarn".to_string()));
        assert_eq!(names(&default(OWN)), ["node24"]);
        assert_eq!(names(&config::Node { yarn: DEVIDS.into(), ..default(OWN) }), ["node24", "yarn"]);
    }

    /// A program that still runs after an update set it aside keeps the whole runtime: half of one
    /// would be left. The open file stands in for it, since Windows guards both alike.
    #[cfg(windows)]
    #[test]
    fn a_runtime_that_runs_is_not_removed() {
        use std::os::windows::fs::OpenOptionsExt;
        let f = Files::new("remove");
        let tool = Tool::Node("24".into());
        f.devids(tool.clone(), "24.24.0");
        let old = f.put(tool.dir(&f.paths).join(".old-0/node.exe"), "");
        for program in [&old, &tool.program(&f.paths)] {
            let runs = fs::OpenOptions::new().read(true).share_mode(0).open(program).unwrap();
            let refused = remove(&f.paths, &tool).unwrap_err().to_string();
            assert!(refused.contains("runs now"), "{refused}");
            drop(runs);
            assert_eq!(tool.version(&f.paths).as_deref(), Some("24.24.0"), "nothing was deleted");
        }
        remove(&f.paths, &tool).unwrap();
        assert!(!tool.dir(&f.paths).exists());
    }

    /// npm's `.cmd` for a package's command, as npm 11 writes it.
    #[test]
    fn a_cmd_file_names_its_script() {
        let f = Files::new("cmd");
        let script = f.put(f.root.join("node_modules/typescript/bin/tsc"), "");
        let line = r#"endLocal & goto #_undefined_# 2>NUL || title %COMSPEC% & "%_prog%"  "%dp0%\node_modules\typescript\bin\tsc" %*"#;
        let cmd = f.put(f.root.join("tsc.cmd"), &format!("@ECHO off\r\nSETLOCAL\r\n{line}\r\n"));
        assert_eq!(cmd_script(&cmd), Some(script));
        fs::write(&cmd, "@echo hi\r\n").unwrap();
        assert_eq!(cmd_script(&cmd), None);
    }
}
