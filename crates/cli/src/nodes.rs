//! `devid node`, `devid bun` and `devid pnpm` (Phase 21, D-072): Devid's copies next to the user's
//! own. Everything is decided in the daemon; here are the questions and the wording.

use clap::Subcommand;
use devid_daemon::{
    paths::Paths,
    platform,
    protocol::{Request, request},
};
use serde_json::Value;
use std::io::{IsTerminal, Write};

#[derive(Subcommand)]
pub enum NodeAction {
    /// Devid's Node.js versions, your own (nvm, fnm, Volta, Homebrew…), and what each site gets
    List {
        /// The daemon's reply as JSON
        #[arg(long)]
        json: bool,
    },
    /// Install Devid's Node.js 22, 24 or 26 (default: 26). If you have that version already, it
    /// asks first
    Install {
        series: Option<String>,
        /// Do not ask
        #[arg(long, short)]
        yes: bool,
    },
    /// Whose Node.js is the default: 22, 24 or 26 (Devid's), or `own` for yours. With --site, the
    /// Node.js of one site; `default` takes a site's choice back
    Use {
        version: String,
        /// This site only (without a name: the site of the current folder)
        #[arg(long, num_args = 0..=1, default_missing_value = "")]
        site: Option<String>,
        /// Do not ask
        #[arg(long, short)]
        yes: bool,
    },
    /// Remove one of Devid's versions; the packages of its `npm install -g` stay
    Remove {
        series: String,
        /// Do not ask
        #[arg(long, short)]
        yes: bool,
    },
}

#[derive(Subcommand)]
pub enum ToolAction {
    /// Install Devid's copy. If you have one already, it asks first
    Install {
        /// Do not ask
        #[arg(long, short)]
        yes: bool,
    },
    /// Whose copy a terminal gets: `devid` or `own`
    Use {
        #[arg(value_parser = ["devid", "own"])]
        whose: String,
        /// Do not ask
        #[arg(long, short)]
        yes: bool,
    },
    /// Remove Devid's copy
    Remove,
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("?")
}

fn items(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or_default()
}

/// "57 MB", never "0 MB".
fn mb(size: &Value) -> String {
    format!("{} MB", (size.as_u64().unwrap_or(0) as f64 / 1e6).round().max(1.0))
}

/// Ask a yes-or-no question. None when nobody is there to answer.
fn confirm(question: &str) -> Result<Option<bool>, String> {
    if !std::io::stdin().is_terminal() {
        return Ok(None);
    }
    print!("{question} [y/N] ");
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).map_err(|e| e.to_string())?;
    Ok(Some(matches!(answer.trim(), "y" | "Y" | "yes")))
}

/// `question`, or with nobody to answer an error that says why and how to go on.
fn confirm_or_stop(why: &str, question: &str) -> Result<bool, String> {
    if std::io::stdin().is_terminal() {
        println!("{why}");
    }
    match confirm(question)? {
        Some(yes) => Ok(yes),
        None => Err(format!("{why} Nothing changed; add --yes to go on.")),
    }
}

pub fn node(paths: &Paths, action: Option<NodeAction>) -> Result<(), String> {
    match action {
        None | Some(NodeAction::List { json: false }) => {
            print_list(&request(paths, &Request::NodeList)?);
            Ok(())
        }
        Some(NodeAction::List { json: true }) => {
            println!("{}", request(paths, &Request::NodeList)?);
            Ok(())
        }
        Some(NodeAction::Install { series, yes }) => install(paths, "node", series, yes),
        Some(NodeAction::Use { version, site: None, yes }) => use_default(paths, "node", version, yes),
        Some(NodeAction::Use { version, site: Some(site), .. }) => {
            let series = Some(version).filter(|v| v != "default");
            let cwd = std::env::current_dir().map_err(|e| e.to_string())?.display().to_string();
            let req = Request::NodeSite { series, site: Some(site).filter(|s| !s.is_empty()), cwd };
            let v = request(paths, &req)?;
            let gets = match v["node"]["version"].as_str() {
                Some(version) => format!("Node.js {version} ({})", whose(&v["node"]["by"])),
                None => "the node on your PATH".into(),
            };
            match v["set"].as_str() {
                Some(_) => println!("{} now runs on {gets}", text(&v["site"])),
                None => println!("{} goes by its own files and the default again: {gets}", text(&v["site"])),
            }
            if let Some(problem) = v["node"]["problem"].as_str() {
                println!("  ! {problem}");
            }
            if v["running"] == true {
                println!("its commands keep the old one until they restart (`devid cmd stop`, then `devid cmd start`)");
            }
            Ok(())
        }
        Some(NodeAction::Remove { series, yes }) => remove(paths, "node", Some(series), yes),
    }
}

/// `devid bun` and `devid pnpm`.
pub fn tool(paths: &Paths, tool: &str, action: Option<ToolAction>) -> Result<(), String> {
    match action {
        None => {
            let v = request(paths, &Request::NodeList)?;
            let rows = rows(&v, tool);
            if rows.is_empty() {
                println!("no {tool} here; `devid {tool} install` installs Devid's");
            }
            rows.iter().for_each(|row| println!("{row}"));
            print_terminal(&v["terminal"][tool], tool);
            Ok(())
        }
        Some(ToolAction::Install { yes }) => install(paths, tool, None, yes),
        Some(ToolAction::Use { whose, yes }) => use_default(paths, tool, whose, yes),
        Some(ToolAction::Remove) => remove(paths, tool, None, true),
    }
}

/// "Devid's" or "yours (nvm)".
fn whose(by: &Value) -> String {
    match text(by) {
        "Devid" => "Devid's".into(),
        "" => "yours".into(),
        by => format!("yours, {by}'s"),
    }
}

/// "Node.js 24.24.0, 26.15.1 (default), Bun 1.5.0" for `devid status`; None without any of Devid's.
pub fn status_line(node: &Value) -> Option<String> {
    let one = |i: &Value| {
        let name = match text(&i["tool"]) {
            "node" => "",
            "bun" => "Bun ",
            "corepack" => return None,
            _ => "pnpm ",
        };
        let default = if i["tool"] == "node" && i["default"] == true { " (default)" } else { "" };
        Some(format!("{name}{}{default}", text(&i["version"])))
    };
    let list: Vec<String> = items(&node["installed"]).iter().filter_map(one).collect();
    let own = if node["default"] == "own" { "; your own is the default" } else { "" };
    (!list.is_empty()).then(|| format!("{}{own}", list.join(", ")))
}

/// The copies of `tool`, Devid's first.
fn rows(v: &Value, tool: &str) -> Vec<String> {
    let label = match tool {
        "node" => "Node.js",
        "bun" => "Bun",
        "yarn" => "Yarn",
        other => other,
    };
    let default = match tool {
        "node" => &v["default"],
        tool => &v[tool],
    };
    let mine = items(&v["installed"]).iter().filter(|i| i["tool"] == tool).map(|i| {
        let mark = if i["default"] == true { "default" } else { "" };
        (text(&i["version"]).to_string(), "Devid's".to_string(), mark.to_string())
    });
    let own = items(&v["own"]).iter().filter(|o| o["tool"] == tool).map(|o| {
        let by = match (o["launcher"] == true, text(&o["by"])) {
            (_, "") => "yours".to_string(),
            (true, by) => format!("yours ({by}'s launcher)"),
            (false, by) => format!("yours ({by})"),
        };
        let mark = if default == "own" && o["on_path"] == true { "default" } else { "" };
        (o["version"].as_str().unwrap_or("").to_string(), by, format!("{mark:<9}{}", text(&o["path"])))
    });
    mine.chain(own)
        .map(|(version, by, rest)| format!("  {label:<9}{version:<11}{by:<28}{rest}").trim_end().to_string())
        .collect()
}

fn print_terminal(terminal: &Value, tool: &str) {
    match text(&terminal["runs"]) {
        "nothing" => println!("A new terminal finds no {tool}."),
        _ => println!("{tool} in a new terminal: {}", text(&terminal["text"])),
    }
    if let Some(note) = terminal["note"].as_str() {
        println!("  ! {note}");
    }
}

fn print_list(v: &Value) {
    let tools = ["node", "bun", "pnpm", "yarn"];
    let all: Vec<String> = tools.iter().flat_map(|t| rows(v, t)).collect();
    all.iter().for_each(|row| println!("{row}"));
    if all.is_empty() {
        println!("No Node.js here yet.");
    } else {
        print_terminal(&v["terminal"]["node"], "node");
    }
    let sites = items(&v["choices"]);
    if !sites.is_empty() {
        println!("Sites with a version of their own:");
    }
    for s in sites {
        let gets = match s["version"].as_str() {
            Some(version) => format!("{version} ({})", whose(&s["by"])),
            None => "the node on your PATH".into(),
        };
        let why = match (s["set"].as_str(), s["asked"].is_object()) {
            (Some(set), _) => format!("set to {set}"),
            (None, true) => format!("{} asks for {}", text(&s["asked"]["file"]), text(&s["asked"]["text"])),
            (None, false) => String::new(),
        };
        println!("  {:<20}{gets:<28}{why}", text(&s["site"]));
        if let Some(problem) = s["problem"].as_str() {
            println!("  {:<20}! {problem}", "");
        }
    }
    let series: Vec<&str> = items(&v["series"]).iter().map(text).collect();
    println!("`devid node install <{}>` installs Devid's own copy.", series.join("|"));
}

/// Install Devid's copy, asking first where the user's own already does the job.
fn install(paths: &Paths, tool: &str, series: Option<String>, yes: bool) -> Result<(), String> {
    let plan = request(paths, &Request::NodePlan { tool: tool.into(), series: series.clone(), range: None })?;
    let label = text(&plan["label"]).to_string();
    if plan["newest"] == true {
        println!("Devid's {label} is here already, at the newest version ({})", text(&plan["installed"]));
        return Ok(());
    }
    if let Some(own) = plan["own_text"].as_str().filter(|_| !yes) {
        let why = format!("You have {own} already, and sites and commands can use it as it is.");
        let question =
            format!("Install Devid's own {} too ({})?", named(&label, text(&plan["version"])), mb(&plan["size"]));
        if !confirm_or_stop(&format!("{why} Devid's own copy is another {}.", mb(&plan["size"])), &question)? {
            println!("nothing installed");
            return Ok(());
        }
    }
    let series = plan["series"].as_str().map(String::from);
    run_install(paths, tool, series, &plan)?;
    Ok(())
}

/// "Node.js 24.24.0" from "Node.js 24", "Bun 1.5.0" from "Bun".
fn named(label: &str, version: &str) -> String {
    format!("{} {version}", label.split(' ').next().unwrap_or(label))
}

fn run_install(paths: &Paths, tool: &str, series: Option<String>, plan: &Value) -> Result<(), String> {
    let label = text(&plan["label"]);
    println!("downloading {} ({})…", named(label, text(&plan["version"])), mb(&plan["size"]));
    let v = request(paths, &Request::NodeInstall { tool: tool.into(), series: series.clone() })?;
    let name = named(label, text(&v["version"]));
    match v["from"].as_str() {
        Some(from) => println!("updated {} from {from}", name),
        None => println!("installed {name}"),
    }
    if v["own"] == true {
        let command = series.as_ref().map(|s| format!(" It is `node{s}` in a terminal."));
        println!(
            "Your own {tool} stays the default.{} `devid {tool} use {}` switches to Devid's.",
            command.unwrap_or_default(),
            series.as_deref().unwrap_or("devid"),
        );
    } else if v["first"] == true {
        print_terminal(&v["terminal"], tool);
        hint_path(&v["terminal"]);
    } else if tool == "node" && v["default"] != series.as_deref().unwrap_or_default() {
        println!(
            "Node.js {} stays the default; `devid node use {}` changes it",
            text(&v["default"]),
            text(&v["series"])
        );
    }
    Ok(())
}

/// Why a terminal does not run Devid's copy, though it is the default.
fn hint_path(terminal: &Value) {
    if terminal["on_path"] != true {
        println!("Devid's commands are not on your PATH yet; `devid path on` adds them");
    } else if terminal["runs"] == "own" {
        println!("  ! {}", platform::NODE_ORDER);
    }
}

fn use_default(paths: &Paths, tool: &str, to: String, yes: bool) -> Result<(), String> {
    let mut v = request(paths, &Request::NodeUse { tool: tool.into(), to: to.clone(), yes })?;
    if v["ask"] == true {
        let runs = |t: &Value| match text(&t["runs"]) {
            "nothing" => format!("no {tool}"),
            _ => text(&t["text"]).to_string(),
        };
        let (now, then) = (runs(&v["now"]), runs(&v["then"]));
        let why = match now == then {
            true => format!(
                "A new terminal runs {now}, and still will: its folder comes before Devid's on your PATH. \
                 Sites and their commands change to Devid's."
            ),
            false => format!(
                "A new terminal runs {now} now and will run {then}, also for npm and npx. \
                 Packages you installed with your own `npm install -g` stay with your own."
            ),
        };
        if !confirm_or_stop(&why, "Go on?")? {
            println!("nothing changed");
            return Ok(());
        }
        v = request(paths, &Request::NodeUse { tool: tool.into(), to: to.clone(), yes: true })?;
    }
    match to.as_str() {
        "own" => println!("your own {tool} is the default; Devid's stays installed"),
        _ => println!("{} is the default", text(&v["label"])),
    }
    print_terminal(&v["terminal"], tool);
    if to != "own" {
        hint_path(&v["terminal"]);
    }
    Ok(())
}

fn remove(paths: &Paths, tool: &str, series: Option<String>, yes: bool) -> Result<(), String> {
    let ask = |yes| request(paths, &Request::NodeRemove { tool: tool.into(), series: series.clone(), yes });
    let mut v = ask(yes)?;
    if v["ask"] == true {
        let sites: Vec<&str> = items(&v["sites"]).iter().map(text).collect();
        let why = format!("{} is set for {}.", text(&v["label"]), sites.join(", "));
        if !confirm_or_stop(&why, "Remove it anyway?")? {
            println!("nothing removed");
            return Ok(());
        }
        v = ask(true)?;
    }
    println!("removed Devid's {}", named(text(&v["label"]), text(&v["version"])));
    let packages: Vec<&str> = items(&v["packages"]).iter().map(text).collect();
    if !packages.is_empty() {
        println!("its global packages stay in {} ({})", text(&v["packages_dir"]), packages.join(", "));
    }
    print_terminal(&v["terminal"], tool);
    Ok(())
}

/// After a `devid new` that failed: when it was for want of a Node.js, offer Devid's. True once it
/// is installed, and the project can be tried again.
pub fn offer_for_project(paths: &Paths, name: &str, yes: bool) -> Result<bool, String> {
    let progress = request(paths, &Request::NewProjectProgress)?["progress"].take();
    let needs = &progress["needs_node"];
    if progress["name"] != name || !needs.is_object() || !(yes || std::io::stdin().is_terminal()) {
        return Ok(false);
    }
    let range = needs["range"].as_str().filter(|r| !r.is_empty()).map(String::from);
    let plan = request(paths, &Request::NodePlan { tool: "node".into(), series: None, range: range.clone() })?;
    let has = match needs["found"].as_str() {
        Some(found) => format!("It needs Node.js {}, and yours is {found}.", range.unwrap_or_default()),
        None => "It needs Node.js, and there is none here.".to_string(),
    };
    println!("{has}");
    let question =
        format!("Install Devid's {} ({})?", named(text(&plan["label"]), text(&plan["version"])), mb(&plan["size"]));
    if !yes && confirm(&question)? != Some(true) {
        return Ok(false);
    }
    run_install(paths, "node", plan["series"].as_str().map(String::from), &plan)?;
    Ok(true)
}
