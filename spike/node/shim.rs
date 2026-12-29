// Phase 21 N1: a stand-in for Devid's shims (crates/cli/src/shim.rs): one program, hard-linked as
// node, npm, npx, corepack, yarn, pnpm and bun, that finds its runtime and becomes it.
//   rustc -O shim.rs -o shim
// N1_RT is fetch.py's folder. The series is the one of the nearest .nvmrc, .node-version or
// package.json's engines.node above the current folder, else N1_DEFAULT (26). N1_CA is the CA file.
use std::{env, ffi::OsString, fs, path::{Path, PathBuf}, process::{exit, Command}};

/// The first series a project's text names: "v24.11.0", "24", "^22.1 || >=24" (22 there).
fn series(text: &str) -> Option<String> {
    let digits: String = text.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

fn wanted(cwd: &Path) -> String {
    for dir in cwd.ancestors() {
        for file in [".nvmrc", ".node-version"] {
            if let Some(s) = fs::read_to_string(dir.join(file)).ok().and_then(|t| series(&t)) {
                return s;
            }
        }
        if let Ok(text) = fs::read_to_string(dir.join("package.json")) {
            if let Some(s) = text.split("\"engines\"").nth(1).and_then(|t| t.split("\"node\"").nth(1)).and_then(series) {
                return s;
            }
        }
    }
    env::var("N1_DEFAULT").unwrap_or_else(|_| "26".into())
}

fn main() {
    let args: Vec<OsString> = env::args_os().collect();
    let name = Path::new(&args[0]).file_stem().unwrap().to_str().unwrap().to_string();
    let rt = PathBuf::from(env::var_os("N1_RT").expect("N1_RT"));
    let root = rt.join(format!("node-{}", wanted(&env::current_dir().unwrap())));
    let (node, modules) = if cfg!(windows) {
        (root.join("node.exe"), root.join("node_modules"))
    } else {
        (root.join("bin/node"), root.join("lib/node_modules"))
    };
    let mut cmd = match name.as_str() {
        "bun" => Command::new(rt.join("bun").join(if cfg!(windows) { "bun.exe" } else { "bun" })),
        "pnpm" => Command::new(rt.join("pnpm").join(if cfg!(windows) { "pnpm.exe" } else { "pnpm" })),
        _ => Command::new(&node),
    };
    match name.as_str() {
        "npm" | "npx" => drop(cmd.arg(modules.join(format!("npm/bin/{name}-cli.js")))),
        "yarn" | "corepack" => drop(cmd.arg(rt.join(format!("corepack/dist/{name}.js")))),
        _ => {}
    }
    if let (Some(ca), None) = (env::var_os("N1_CA"), env::var_os("NODE_EXTRA_CA_CERTS")) {
        cmd.env("NODE_EXTRA_CA_CERTS", ca);
    }
    cmd.args(&args[1..]);
    #[cfg(unix)]
    {
        let err = std::os::unix::process::CommandExt::exec(&mut cmd);
        eprintln!("shim ({name}): {err}");
        exit(127);
    }
    #[cfg(not(unix))]
    exit(cmd.status().map_or(127, |s| s.code().unwrap_or(1)));
}
