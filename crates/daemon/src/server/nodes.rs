//! The daemon's side of Node.js, Bun, pnpm and Yarn (Phase 21, D-072): plan, install, choose, remove and
//! update Devid's copies. What a folder gets, and what the user already has, is `node`'s.

use super::{Install, Planned, State, pick_site};
use crate::{
    config::{Config, DEVIDS, OWN},
    install,
    node::{self, Found, Look, Tool, Want},
    platform, releases,
    sites::{self, Site},
};
use serde_json::{Value, json};
use std::fs;

/// The Node.js series a plain `devid node install` takes: the default one, or on an older macOS the
/// newest that still runs there. With a range, the default one if it fits, else the newest that does.
fn suggested(manifest: &Value, range: Option<&str>) -> Option<String> {
    let order = std::iter::once(node::DEFAULT_SERIES).chain(node::SERIES.into_iter().rev());
    order.map(String::from).find(|s| {
        let tool = Tool::Node(s.clone());
        let fits = |version: &str| match (range, crate::newproject::parse_node_version(version)) {
            (Some(range), Some(v)) => crate::newproject::node_satisfies(v, range),
            _ => true,
        };
        runs_here(manifest, &tool).is_ok() && build(manifest, &tool).is_ok_and(|b| fits(&b.version))
    })
}

fn build(manifest: &Value, tool: &Tool) -> Result<releases::Artifact, String> {
    let (name, series) = tool.slot();
    match series {
        Some(_) => releases::db_artifact(manifest, name, series),
        None => releases::artifact(manifest, name, None),
    }
    .ok_or_else(|| format!("Devid's release has no {} for this computer", tool.label()))
}

/// Whether the tool's newest build runs on this macOS; the other systems have no such floor.
fn runs_here(manifest: &Value, tool: &Tool) -> Result<(), String> {
    let (name, series) = tool.slot();
    let numbers = |v: &str| v.split('.').map(|p| p.parse::<u32>().unwrap_or(0)).collect::<Vec<_>>();
    match (releases::macos_min(manifest, name, series), platform::os_version()) {
        (Some(min), Some(has)) if numbers(&has) < numbers(&min) => {
            Err(format!("{} needs macOS {min} or newer; this is macOS {has}", tool.label()))
        }
        _ => Ok(()),
    }
}

/// The user's own copy that does what Devid's `tool` would: a Node.js of that series, or any Bun,
/// pnpm or Yarn.
fn own_copy<'a>(tool: &Tool, found: &'a [Found]) -> Option<&'a Found> {
    found.iter().filter(|f| f.tool == tool.command()).find(|f| match tool.slot().1 {
        Some(s) => f.version.as_ref().is_some_and(|v| v.split('.').next() == Some(s)),
        None => true,
    })
}

fn manifest(state: &State) -> Result<Value, String> {
    releases::fetch_node_manifest(&state.paths).map_err(|e| format!("Devid's list of Node.js versions: {e}"))
}

/// What Corepack adds to a first Node.js.
fn corepack(state: &State, manifest: &Value, tool: &Tool) -> Option<releases::Artifact> {
    let needed = matches!(tool, Tool::Node(_)) && !Tool::Corepack.installed(&state.paths);
    needed.then(|| build(manifest, &Tool::Corepack).ok()).flatten()
}

/// For `NodeAvailable`: each tool's newest build and its size, or why it does not run here, and the
/// Node.js series to install first.
pub(super) fn available(state: &State) -> Result<Value, String> {
    let manifest = manifest(state)?;
    let one = |tool: Tool| match runs_here(&manifest, &tool).and_then(|()| build(&manifest, &tool)) {
        Ok(b) => json!({"version": b.version, "size": b.size}),
        Err(e) => json!({"problem": e}),
    };
    let series = node::SERIES.map(|s| (s.to_string(), one(Tool::Node(s.to_string()))));
    Ok(json!({
        "ok": true, "node": serde_json::Map::from_iter(series), "bun": one(Tool::Bun), "pnpm": one(Tool::Pnpm),
        "yarn": one(Tool::Corepack), "suggested": suggested(&manifest, None),
    }))
}

/// What installing `tool` would do, before anything is downloaded: its version and size, and the
/// copy of the user's that makes it unnecessary.
pub(super) fn plan(state: &State, tool: &str, series: Option<&str>, range: Option<&str>) -> Result<Value, String> {
    let manifest = manifest(state)?;
    let series = match (tool, series) {
        ("node", None) => suggested(&manifest, range).ok_or_else(|| match range {
            Some(range) => format!("Devid has no Node.js that meets {range}"),
            None => "Devid's release has no Node.js for this computer".to_string(),
        })?,
        (_, series) => series.unwrap_or_default().to_string(),
    };
    let tool = Tool::parse(tool, &series)?;
    let new = build(&manifest, &tool)?;
    runs_here(&manifest, &tool)?;
    let installed = tool.version(&state.paths);
    let look = Look::terminal(&state.paths);
    let found = look.find();
    let own = own_copy(&tool, &found).filter(|_| installed.is_none());
    let size = new.size + corepack(state, &manifest, &tool).map_or(0, |c| c.size);
    // Corepack may be here for Devid's Node.js, and nobody's `yarn` yet.
    let decided = !node::default_of(&state.config.lock().unwrap().node, &tool).is_empty();
    Ok(json!({
        "ok": true, "tool": tool.command(), "series": tool.slot().1, "label": tool.label(),
        "version": new.version, "size": size,
        "installed": installed, "newest": decided && installed.as_ref().is_some_and(|i| !releases::newer(&new.version, i)),
        "own": own.map(Found::json), "own_text": own.map(Found::text),
    }))
}

/// Installs `tool`'s newest build, and with the first Node.js Corepack. The first install decides
/// whose copy is the default; the reply says so, and what a new terminal finds.
pub(super) fn install(state: &State, tool: &str, series: &str) -> Result<Value, String> {
    let tool = Tool::parse(tool, series)?;
    let _one = state.update_lock.lock().unwrap();
    let was = tool.version(&state.paths);
    let version = fetch(state, &tool, None, &|| {})?;
    let undecided = {
        let config = state.config.lock().unwrap();
        node::default_of(&config.node, &tool).is_empty()
    };
    let look = Look::terminal(&state.paths);
    if undecided {
        let default = node::first_default(&tool, &look.find());
        change(state, |c, _| {
            node::set_default(&mut c.node, &tool, &default);
            Ok(())
        })?;
    }
    let config = link(state);
    Ok(json!({
        "ok": true, "tool": tool.command(), "series": tool.slot().1, "label": tool.label(),
        "from": was.filter(|v| *v != version), "version": version, "first": undecided,
        "default": node::default_of(&config.node, &tool), "own": is_own(&config, &tool),
        "terminal": node::terminal_json(&look, &config.node, &tool, &state.paths),
    }))
}

fn is_own(config: &Config, tool: &Tool) -> bool {
    node::default_of(&config.node, tool) == OWN
}

/// Changes the settings without touching the services: none of them runs on Node.js.
fn change<T>(state: &State, f: impl FnOnce(&mut Config, &[Site]) -> Result<T, String>) -> Result<T, String> {
    let mut current = state.config.lock().unwrap();
    let mut next = current.clone();
    let done = f(&mut next, &sites::resolve(&current))?;
    next.save(&state.paths.config()).map_err(|e| e.to_string())?;
    *current = next;
    Ok(done)
}

/// Brings the commands in `~/.devid/bin` in line with the settings; returns those.
fn link(state: &State) -> Config {
    let config = state.config.lock().unwrap().clone();
    install::link_node(&state.paths, &config.node);
    config
}

/// Downloads a tool's newest build from its maker and puts it in place; the progress is in
/// `node_download`. A dev server that runs keeps the old one until it restarts.
fn fetch(state: &State, tool: &Tool, known: Option<&Value>, on_downloaded: &dyn Fn()) -> Result<String, String> {
    let fetched;
    let manifest = match known {
        Some(m) => m,
        None => {
            fetched = manifest(state)?;
            &fetched
        }
    };
    let new = build(manifest, tool)?;
    runs_here(manifest, tool)?;
    if let Tool::Node(series) = tool {
        platform::node_needs(series)?;
    }
    if tool.version(&state.paths).as_ref() == Some(&new.version) {
        return Ok(new.version);
    }
    if let Some(corepack) = corepack(state, manifest, tool) {
        put(state, &Tool::Corepack, &corepack, &|| {})?;
    }
    put(state, tool, &new, on_downloaded)?;
    Ok(new.version)
}

fn put(state: &State, tool: &Tool, new: &releases::Artifact, on_downloaded: &dyn Fn()) -> Result<(), String> {
    let archive = releases::archive_path(&state.paths, new);
    *state.node_download.lock().unwrap() = Some((tool.label(), archive, new.size));
    let downloaded = releases::download_node(&state.paths, new).map_err(|e| e.to_string());
    *state.node_download.lock().unwrap() = None;
    let dir = downloaded?;
    on_downloaded();
    let placed = node::install(&state.paths, tool, &dir, &new.version).map_err(|e| e.to_string());
    let _ = fs::remove_dir_all(&dir);
    placed
}

/// `devid node use <series|own>`, and the same for Bun, pnpm and Yarn with `own` and `devid`. Moving a
/// terminal away from the user's own copy asks first, unless `yes`, saying what it will find.
pub(super) fn use_default(state: &State, tool: &str, to: &str, yes: bool) -> Result<Value, String> {
    let to = to.to_ascii_lowercase();
    // Any series stands for the tool here: only its settings are read.
    let tool = match (tool, to.as_str()) {
        ("node", OWN) => Tool::Node(node::DEFAULT_SERIES.into()),
        ("node", series) => Tool::parse("node", series)?,
        (name, OWN | DEVIDS) => Tool::parse(name, "")?,
        (name, other) => return Err(format!("{name} is \"{DEVIDS}\" or \"{OWN}\", not {other:?}")),
    };
    if to != OWN && !tool.installed(&state.paths) {
        return Err(not_installed(&tool));
    }
    let look = Look::terminal(&state.paths);
    let before = state.config.lock().unwrap().node.clone();
    let mut after = before.clone();
    node::set_default(&mut after, &tool, &to);
    let (now, then) = [&before, &after].map(|n| node::terminal_json(&look, n, &tool, &state.paths)).into();
    let from_own = to != OWN && !node::is_devids(&before, &tool);
    let own = look.find().into_iter().find(|f| f.tool == tool.command());
    if let Some(own) = own.filter(|_| from_own && !yes) {
        return Ok(json!({"ok": true, "ask": true, "tool": tool.command(), "label": tool.label(), "to": to,
                         "now": now, "then": then, "own": own.text()}));
    }
    change(state, |c, _| {
        node::set_default(&mut c.node, &tool, &to);
        Ok(())
    })?;
    link(state);
    Ok(json!({"ok": true, "tool": tool.command(), "label": tool.label(), "default": to, "terminal": then}))
}

fn not_installed(tool: &Tool) -> String {
    let series = tool.slot().1.map_or(String::new(), |s| format!(" {s}"));
    format!("Devid's {} is not installed; `devid {} install{series}` installs it", tool.label(), tool.command())
}

/// `devid node use 24 --site shop`: the site's own setting; None takes it back.
pub(super) fn use_for_site(state: &State, to: Option<&str>, site: Option<String>, cwd: &str) -> Result<Value, String> {
    if let Some(series) = to {
        let major: u32 = series.parse().map_err(|_| format!("{series:?} is not a Node.js series, such as 24"))?;
        let mine = node::installed(&state.paths).iter().any(|(s, _)| s == series);
        if !mine && !Look::terminal(&state.paths).versions().iter().any(|o| o.version.0 == major) {
            return Err(match node::SERIES.contains(&series) {
                true => format!("Node.js {series} is not here; `devid node install {series}` installs it"),
                false => format!(
                    "Node.js {series} is not here, and Devid has only {}; nvm, fnm or Volta can install it",
                    node::SERIES.join(", ")
                ),
            });
        }
    }
    let name = change(state, |c, all| {
        let name = pick_site(all, site, cwd)?;
        match to {
            Some(series) => c.node.sites.insert(name.clone(), series.to_string()),
            None => c.node.sites.remove(&name),
        };
        Ok(name)
    })?;
    let config = state.config.lock().unwrap().clone();
    let running = state.commands.running().iter().any(|(s, n)| *s == name && n != crate::commands::SHARE);
    let dir = sites::resolve(&config).into_iter().find(|s| s.name == name).map(|s| s.path).unwrap_or_default();
    let choice = node::choose(&state.paths, &config.node, Some(&name), &dir, &Look::terminal(&state.paths));
    Ok(json!({"ok": true, "site": name, "set": to, "node": node::choice_json(&choice), "running": running}))
}

/// Removes Devid's copy. Where it was the default, the user's own takes over, else Devid's newest
/// other series. Sites that are set to it ask first, unless `yes`; they go by their own files again,
/// unless the user has that series too.
pub(super) fn remove(state: &State, tool: &str, series: &str, yes: bool) -> Result<Value, String> {
    let tool = Tool::parse(tool, series)?;
    let _one = state.update_lock.lock().unwrap();
    if !tool.installed(&state.paths) {
        return Err(format!("Devid's {} is not installed", tool.label()));
    }
    if tool == Tool::Corepack && !node::installed(&state.paths).is_empty() {
        return Err("Devid's Node.js needs its Corepack too; it goes with the last one. `devid yarn use own` makes \
                    your own yarn the default"
            .into());
    }
    let config = state.config.lock().unwrap().clone();
    let sites: Vec<String> = match &tool {
        Tool::Node(series) => {
            config.node.sites.iter().filter(|(_, s)| *s == series).map(|(name, _)| name.clone()).collect()
        }
        _ => Vec::new(),
    };
    if !yes && !sites.is_empty() {
        return Ok(json!({"ok": true, "ask": true, "label": tool.label(), "sites": sites}));
    }
    let version = tool.version(&state.paths);
    node::remove(&state.paths, &tool).map_err(|e| e.to_string())?;
    let packages = match &tool {
        Tool::Node(series) => node::global_packages(&state.paths, series),
        _ => Vec::new(),
    };
    let left = node::installed(&state.paths);
    let yarn_alone = config.node.yarn == DEVIDS;
    if matches!(tool, Tool::Node(_)) && left.is_empty() && !yarn_alone && Tool::Corepack.installed(&state.paths) {
        let _ = node::remove(&state.paths, &Tool::Corepack);
    }
    let look = Look::terminal(&state.paths);
    let theirs = look.versions().iter().any(|o| tool.slot().1 == Some(o.version.0.to_string().as_str()));
    if !sites.is_empty() && !theirs {
        change(state, |c, _| {
            c.node.sites.retain(|name, _| !sites.contains(name));
            Ok(())
        })?;
    }
    if node::is_devids(&config.node, &tool) && node::default_of(&config.node, &tool) == default_name(&tool) {
        let own = look.find().iter().any(|f| f.tool == tool.command());
        let next = match (own, &tool) {
            (true, _) => OWN.to_string(),
            (false, Tool::Node(_)) => left.last().map(|(s, _)| s.clone()).unwrap_or_default(),
            // Nobody's: the next install decides again.
            (false, _) => String::new(),
        };
        change(state, |c, _| {
            node::set_default(&mut c.node, &tool, &next);
            Ok(())
        })?;
    }
    let config = link(state);
    Ok(json!({
        "ok": true, "tool": tool.command(), "series": tool.slot().1, "label": tool.label(), "version": version,
        "default": node::default_of(&config.node, &tool), "sites": sites, "kept": theirs, "packages": packages,
        "packages_dir": tool.slot().1.map(|s| node::global(&state.paths, s).display().to_string()),
        "terminal": node::terminal_json(&look, &config.node, &tool, &state.paths),
    }))
}

/// The value that makes Devid's `tool` the default.
fn default_name(tool: &Tool) -> &str {
    tool.slot().1.unwrap_or(DEVIDS)
}

/// Newer builds of what Devid installed: each Node.js series, Bun, pnpm and Corepack.
pub(super) fn plan_updates(state: &State, manifest: &Value, plan: &mut Vec<Planned>, unknown: &mut Vec<String>) {
    let series = node::SERIES.iter().map(|s| Tool::Node(s.to_string()));
    for tool in series.chain([Tool::Bun, Tool::Pnpm, Tool::Corepack]).filter(|t| t.installed(&state.paths)) {
        // A build that asks for a newer macOS than this one is no update here.
        let Ok(new) = build(manifest, &tool).and_then(|b| runs_here(manifest, &tool).map(|()| b)) else { continue };
        let (name, series) = tool.slot();
        let what = series.map_or(name.to_string(), |s| format!("{name} {s}"));
        match tool.version(&state.paths) {
            None => unknown.push(what),
            Some(current) if releases::newer(&new.version, &current) => plan.push(Planned {
                change: json!({"what": what, "from": current, "to": new.version, "size": new.size}),
                download: Some((releases::archive_path(&state.paths, &new), new.size)),
                install: Install::Node(tool),
            }),
            Some(_) => {}
        }
    }
}

pub(super) fn update(state: &State, tool: &Tool, manifest: &Value, on_downloaded: &dyn Fn()) -> Result<(), String> {
    let new = build(manifest, tool)?;
    put(state, tool, &new, on_downloaded)?;
    link(state);
    Ok(())
}

/// For `status`, which the app and the TUI poll: only what is quick to say, so nothing of the
/// user's own.
pub(super) fn status(state: &State, config: &Config) -> Value {
    let download = state.node_download.lock().unwrap().clone();
    let mut status = node::installed_json(&state.paths, &config.node);
    status["download"] = json!(download.map(|(what, path, size)| {
        json!({"what": what, "got": super::arrived(&Some((path, size)), true), "size": size})
    }));
    status
}

/// A Node.js for a new project whose framework asks for `range`, when the default one does not
/// meet it: the user's or Devid's, whichever comes first by the default setting.
pub(super) fn fitting(state: &State, env: &crate::commands::Env, range: &str) -> Option<node::Picked> {
    let config = state.config.lock().unwrap().node.clone();
    node::fitting(&state.paths, &config, &Look::new(&state.paths, env.clone()), &Want::Range(range.into()))
}
