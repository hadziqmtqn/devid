//! Downloads from Devid's public binary releases (D-016, Phase 5 R3): read `manifest.json`,
//! fetch an artifact, verify its SHA-256 and unpack it. Nothing is installed from a URL the
//! manifest's own repository did not publish, and nothing unverified is unpacked.

use serde_json::Value;
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Command,
    sync::atomic::{AtomicU64, Ordering},
};

/// D-038: the PHP, nginx and Caddy builds are the rolling `runtime-latest` release; GitHub's
/// "Latest" is the newest devid.
pub const MANIFEST_URL: &str =
    "https://github.com/hadziqmtqn/devid-binaries/releases/download/runtime-latest/manifest.json";
const TRUSTED_PREFIX: &str = "https://github.com/hadziqmtqn/devid-binaries/releases/download/";
const REPO: &str = "https://github.com/hadziqmtqn/devid-binaries";
const RELEASE_BASE: &str = "https://github.com/hadziqmtqn/devid-binaries/releases/download";
/// As a release name: GitHub's "Latest" release, the newest devid that is not a pre-release (D-038).
pub const LATEST: &str = "latest";
/// D-058: the database builds are a release track of their own; `db-latest` holds the newest
/// manifest, which Devid reads only to install or update a database (D-061).
pub const DB_MANIFEST_URL: &str =
    "https://github.com/hadziqmtqn/devid-binaries/releases/download/db-latest/manifest.json";
/// D-072: Node.js, Bun, pnpm and Corepack. This release holds only a manifest: the files are their
/// makers' own, at the versions and SHA-256 it names. Read only to install or update one of them.
pub const NODE_MANIFEST_URL: &str =
    "https://github.com/hadziqmtqn/devid-binaries/releases/download/node-latest/manifest.json";
/// The one place each of them may come from (D-072), which widens D-016 by exactly these.
const MAKERS: [(&str, &str); 4] = [
    ("node", "https://nodejs.org/dist/"),
    ("bun", "https://github.com/oven-sh/bun/releases/download/"),
    ("pnpm", "https://github.com/pnpm/pnpm/releases/download/"),
    ("corepack", "https://registry.npmjs.org/corepack/-/"),
];

fn err(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

/// `DEVID_MANIFEST_URL` overrides the manifest location (tests use a local `file://` release).
pub fn manifest_url() -> String {
    std::env::var("DEVID_MANIFEST_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| MANIFEST_URL.into())
}

/// `DEVID_DB_MANIFEST_URL` overrides the database manifest's location, as `DEVID_MANIFEST_URL` does
/// the runtime's.
pub fn db_manifest_url() -> String {
    std::env::var("DEVID_DB_MANIFEST_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| DB_MANIFEST_URL.into())
}

/// `DEVID_NODE_MANIFEST_URL` overrides the location of Node.js's manifest, as the two above.
pub fn node_manifest_url() -> String {
    std::env::var("DEVID_NODE_MANIFEST_URL").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| NODE_MANIFEST_URL.into())
}

/// Artifacts must live where the manifest lives: the official release prefix, or for an override
/// the override's own folder.
fn trusted_prefix(manifest: &str) -> String {
    if manifest == MANIFEST_URL || manifest == DB_MANIFEST_URL {
        TRUSTED_PREFIX.into()
    } else {
        manifest.rsplit_once('/').map(|(dir, _)| format!("{dir}/")).unwrap_or_default()
    }
}

/// Where a file of `tool` ("node-26", "bun"…) must come from: its maker, or for an override the
/// override's own folder. Empty, which `download_under` refuses, for anything else.
fn maker_prefix(manifest: &str, tool: &str) -> String {
    if manifest != NODE_MANIFEST_URL {
        return trusted_prefix(manifest);
    }
    let name = tool.split_once('-').map_or(tool, |(name, _)| name);
    MAKERS.iter().find(|(maker, _)| *maker == name).map_or(String::new(), |(_, prefix)| (*prefix).into())
}

#[derive(Debug, Clone, PartialEq)]
pub struct Artifact {
    pub tool: String,
    pub version: String,
    pub url: String,
    pub sha256: String,
    /// Download size in bytes, from the manifest (0 if missing); for progress only.
    pub size: u64,
}

/// Where `devid self-update` and install.sh find the devid binary; `DEVID_RELEASE_BASE` overrides it
/// for tests (`file://`).
pub fn release_base() -> String {
    std::env::var("DEVID_RELEASE_BASE").ok().filter(|u| !u.is_empty()).unwrap_or_else(|| RELEASE_BASE.into())
}

/// A devid release file's URL under `base`. GitHub serves its Latest release at its own path; a
/// test release (`DEVID_RELEASE_BASE`) keeps it in a `latest` folder.
fn devid_url(base: &str, release: &str, name: &str) -> String {
    match release {
        LATEST if base == RELEASE_BASE => format!("{REPO}/releases/latest/download/{name}"),
        _ => format!("{base}/{release}/{name}"),
    }
}

/// Download `url` to `dest` with curl, HTTPS only (file:// only when a test points Devid at a local
/// release through DEVID_MANIFEST_URL or DEVID_RELEASE_BASE).
pub fn fetch(url: &str, dest: &Path) -> io::Result<()> {
    fetch_with(url, dest, &[])
}

fn fetch_with(url: &str, dest: &Path, more: &[&str]) -> io::Result<()> {
    let local_release = manifest_url().starts_with("file://")
        || db_manifest_url().starts_with("file://")
        || node_manifest_url().starts_with("file://")
        || release_base().starts_with("file://");
    let proto = if url.starts_with("file://") && local_release { "=file" } else { "=https" };
    curl(url, dest, &[&["--proto", proto], more].concat())
}

/// `devid self-update`'s progress for the app, while it runs: `run/self-update.json` holds
/// `{"to", "step", "file"}`, and `run/self-update.headers` the response headers of the download in
/// progress, for its size. `step` is `devid` (the binary downloads), `install` (its setup runs and
/// the daemon restarts) or `app` (that setup downloads Devid.app); `file` is the download.
pub fn self_update_files(paths: &crate::paths::Paths) -> (PathBuf, PathBuf) {
    (paths.run_dir().join("self-update.json"), paths.run_dir().join("self-update.headers"))
}

/// Records a self-update step, only while `devid self-update` runs (it creates the file first).
pub fn self_update_step(paths: &crate::paths::Paths, step: &Value, first: bool) {
    let (file, headers) = self_update_files(paths);
    if first {
        let _ = fs::create_dir_all(paths.run_dir());
    }
    if first || file.exists() {
        let _ = fs::remove_file(headers);
        let _ = fs::write(file, step.to_string());
    }
}

/// The size the download in progress announced: the Content-Length of its last response (curl
/// writes the redirects' headers first). None until that response arrives.
pub fn self_update_size(paths: &crate::paths::Paths) -> Option<u64> {
    announced_size(&fs::read_to_string(self_update_files(paths).1).ok()?)
}

fn announced_size(headers: &str) -> Option<u64> {
    let last = headers.rsplit_once("HTTP/").map_or(headers, |(_, r)| r);
    last.lines()
        .find_map(|l| l.split_once(':').filter(|(k, _)| k.trim().eq_ignore_ascii_case("content-length")))
        .and_then(|(_, v)| v.trim().parse().ok())
        .filter(|n| *n > 0)
}

/// Tries a download up to 3 times, pausing 1 s and then 2 s, as `--retry 2` did. The retries are
/// Devid's own: macOS 27's curl 8.14.1 exits 0 on any failure once `--retry` is passed, so a 404 or
/// a missing file looked like a download.
fn curl(url: &str, dest: &Path, extra: &[&str]) -> io::Result<()> {
    const TRIES: u64 = 3;
    for attempt in 1..=TRIES {
        let out = Command::new("curl")
            .arg("-fsSL")
            .args(extra)
            .arg("-o")
            .arg(dest)
            .arg(url)
            .output()
            .map_err(|e| err(format!("curl: {e}")))?;
        let stderr = String::from_utf8_lossy(&out.stderr);
        match curl_error(out.status.code(), &stderr) {
            None => return Ok(()),
            Some(code) if attempt < TRIES && transient(code, &stderr) => {
                std::thread::sleep(std::time::Duration::from_secs(attempt));
            }
            Some(_) => return Err(err(format!("download failed: {url}: {}", stderr.trim()))),
        }
    }
    unreachable!("the last try returns")
}

/// curl's error code, or None for a download that worked. An error line (`curl: (22) …`, which
/// `-S` prints) counts even with exit status 0, in case a curl misreports its status again.
fn curl_error(status: Option<i32>, stderr: &str) -> Option<i32> {
    match status {
        Some(0) => stderr
            .lines()
            .find_map(|l| l.trim().strip_prefix("curl: (")?.split_once(')')?.0.parse().ok())
            .filter(|code| *code != 0),
        Some(code) => Some(code),
        None => Some(-1), // killed by a signal
    }
}

/// The failures curl's `--retry` retries: the network for a moment (no DNS answer, no connection,
/// a timeout, a dropped TLS handshake or reply) and HTTP 408, 429 and 5xx gateway errors.
fn transient(code: i32, stderr: &str) -> bool {
    match code {
        6 | 7 | 18 | 28 | 35 | 52 | 55 | 56 => true,
        22 => ["408", "429", "500", "502", "503", "504"].iter().any(|s| stderr.contains(&format!("error: {s}"))),
        _ => false,
    }
}

pub fn fetch_manifest(paths: &crate::paths::Paths) -> io::Result<Value> {
    fetch_manifest_to(paths, &manifest_url(), "manifest.json")
}

/// The database manifest (D-061), saved beside the runtime's so neither overwrites the other.
pub fn fetch_db_manifest(paths: &crate::paths::Paths) -> io::Result<Value> {
    fetch_manifest_to(paths, &db_manifest_url(), "db-manifest.json")
}

/// The manifest of Node.js, Bun, pnpm and Corepack (D-072), in a file of its own.
pub fn fetch_node_manifest(paths: &crate::paths::Paths) -> io::Result<Value> {
    fetch_manifest_to(paths, &node_manifest_url(), "node-manifest.json")
}

fn fetch_manifest_to(paths: &crate::paths::Paths, url: &str, file: &str) -> io::Result<Value> {
    static FETCHES: AtomicU64 = AtomicU64::new(0);
    let dir = paths.home.join("downloads");
    fs::create_dir_all(&dir)?;
    // A name of its own while it arrives: a list and an update may read the same manifest at once.
    let part = dir.join(format!("{file}.{}", FETCHES.fetch_add(1, Ordering::Relaxed)));
    let text = fetch(url, &part).and_then(|()| fs::read_to_string(&part));
    let _ = match text.is_ok() {
        true => fs::rename(&part, dir.join(file)),
        false => fs::remove_file(&part),
    };
    let manifest: Value = serde_json::from_str(&text?).map_err(|e| err(format!("bad manifest: {e}")))?;
    if manifest["schema"] != 1 {
        return Err(err(format!("unsupported manifest schema {}; update devid", manifest["schema"])));
    }
    Ok(manifest)
}

/// This system's build of a database `series` (`db_artifact(m, "mysql", Some("8.4"))`), or of
/// mongosh with no series. Each platform entry carries its own version, which wins: Intel Macs
/// keep an older MySQL than the other platforms (D-058).
pub fn db_artifact(manifest: &Value, engine: &str, series: Option<&str>) -> Option<Artifact> {
    let slot = match series {
        Some(s) => &manifest[engine][s],
        None => &manifest[engine],
    };
    let entry = &slot["arch"][crate::platform::arch_key()];
    Some(Artifact {
        tool: series.map_or_else(|| engine.to_string(), |s| format!("{engine}-{s}")),
        version: entry["version"].as_str().or_else(|| slot["version"].as_str())?.into(),
        url: entry["url"].as_str()?.into(),
        sha256: entry["sha256"].as_str()?.to_lowercase(),
        size: entry["size"].as_u64().unwrap_or(0),
    })
}

/// The oldest macOS this system's build of a tool in Node.js's manifest runs on ("13.5"); None on the
/// other systems.
pub fn macos_min(manifest: &Value, tool: &str, series: Option<&str>) -> Option<String> {
    let slot = match series {
        Some(s) => &manifest[tool][s],
        None => &manifest[tool],
    };
    slot["arch"][crate::platform::arch_key()]["macos_min"].as_str().map(String::from)
}

/// The series of `engine` the database manifest has a build of for this system, oldest first.
pub fn db_series(manifest: &Value, engine: &str) -> Vec<String> {
    let mut series: Vec<String> = manifest[engine]
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(_, e)| e["arch"][crate::platform::arch_key()]["url"].is_string())
                .map(|(s, _)| s.clone())
                .collect()
        })
        .unwrap_or_default();
    series.sort_by_key(|s| version_parts(s));
    series
}

/// "8.4" → [8, 4], for ordering versions by number ("10" after "9").
fn version_parts(v: &str) -> Vec<u64> {
    v.split('.').map(|p| p.parse().unwrap_or(0)).collect()
}

/// This system's entry for `tool` ("php" needs `minor`, e.g. "8.4"); see `platform::arch_key`.
pub fn artifact(manifest: &Value, tool: &str, minor: Option<&str>) -> Option<Artifact> {
    let slot = match (tool, minor) {
        ("php", Some(m)) => &manifest["php"][m],
        (_, None) => &manifest[tool],
        _ => return None,
    };
    let entry = &slot["arch"][crate::platform::arch_key()];
    Some(Artifact {
        tool: tool.into(),
        version: slot["version"].as_str()?.into(),
        url: entry["url"].as_str()?.into(),
        sha256: entry["sha256"].as_str()?.to_lowercase(),
        size: entry["size"].as_u64().unwrap_or(0),
    })
}

pub fn sha256_hex(path: &Path) -> io::Result<String> {
    digest_hex(path, &ring::digest::SHA256)
}

/// A file's SHA-512, as WP-CLI publishes it (D-063).
pub fn sha512_hex(path: &Path) -> io::Result<String> {
    digest_hex(path, &ring::digest::SHA512)
}

fn digest_hex(path: &Path, algorithm: &'static ring::digest::Algorithm) -> io::Result<String> {
    let mut ctx = ring::digest::Context::new(algorithm);
    let mut file = fs::File::open(path)?;
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = io::Read::read(&mut file, &mut buf)?;
        if n == 0 {
            break;
        }
        ctx.update(&buf[..n]);
    }
    Ok(ctx.finish().as_ref().iter().map(|b| format!("{b:02x}")).collect())
}

/// Where `download` writes `artifact`'s archive while it arrives (its size there is the progress).
pub fn archive_path(paths: &crate::paths::Paths, artifact: &Artifact) -> PathBuf {
    // Node's makers use other kinds of archive (D-072).
    let kind = ["zip", "tar.xz", "tgz"].into_iter().find(|k| artifact.url.ends_with(&format!(".{k}")));
    let kind = kind.unwrap_or("tar.gz");
    paths.home.join("downloads").join(format!("{}-{}.{kind}", artifact.tool, artifact.version))
}

/// Download, verify and unpack `artifact`; returns the unpacked folder (deleted and recreated per call).
pub fn download(paths: &crate::paths::Paths, artifact: &Artifact) -> io::Result<PathBuf> {
    download_under(paths, artifact, &trusted_prefix(&manifest_url()))
}

/// `download` for an artifact of the database manifest (D-061).
pub fn download_db(paths: &crate::paths::Paths, artifact: &Artifact) -> io::Result<PathBuf> {
    download_under(paths, artifact, &trusted_prefix(&db_manifest_url()))
}

/// `download` for an artifact of Node.js's manifest, from its maker (D-072).
pub fn download_node(paths: &crate::paths::Paths, artifact: &Artifact) -> io::Result<PathBuf> {
    download_under(paths, artifact, &maker_prefix(&node_manifest_url(), &artifact.tool))
}

fn download_under(paths: &crate::paths::Paths, artifact: &Artifact, prefix: &str) -> io::Result<PathBuf> {
    if prefix.is_empty() || !artifact.url.starts_with(prefix) {
        let from = if prefix.is_empty() { "a place Devid trusts" } else { prefix };
        return Err(err(format!("refusing {}: not under {from}", artifact.url)));
    }
    if artifact.sha256.len() != 64 || !artifact.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(err(format!("manifest has no valid sha256 for {}", artifact.url)));
    }
    let dir = paths.home.join("downloads");
    fs::create_dir_all(&dir)?;
    let name = format!("{}-{}", artifact.tool, artifact.version);
    let archive = archive_path(paths, artifact);
    if is_zip(&archive) {
        // A Linux without a program for it says so now, not after the download.
        crate::platform::unzip_command(&archive, &dir).map_err(err)?;
    }
    fetch(&artifact.url, &archive)?;
    let actual = sha256_hex(&archive)?;
    if actual != artifact.sha256 {
        let _ = fs::remove_file(&archive);
        return Err(err(format!(
            "checksum mismatch for {} (expected {}, got {actual}); not installed",
            artifact.url, artifact.sha256
        )));
    }
    let unpacked = dir.join(&name);
    let _ = fs::remove_dir_all(&unpacked);
    fs::create_dir_all(&unpacked)?;
    let done = unpack(&archive, &unpacked);
    let _ = fs::remove_file(&archive);
    if done.is_err() {
        let _ = fs::remove_dir_all(&unpacked);
    }
    done.map(|()| unpacked)
}

fn is_zip(archive: &Path) -> bool {
    archive.extension().is_some_and(|e| e == "zip")
}

/// Unpacks `archive` into the folder `dir`. tar sees by itself how an archive is compressed.
fn unpack(archive: &Path, dir: &Path) -> io::Result<()> {
    let mut cmd = match is_zip(archive) {
        true => crate::platform::unzip_command(archive, dir).map_err(err)?,
        false => {
            let mut tar = Command::new(crate::sys::tar());
            tar.arg("-xf").arg(archive).arg("-C").arg(dir);
            tar
        }
    };
    crate::sys::no_console(&mut cmd);
    let out = cmd.output().map_err(|e| err(format!("{}: {e}", cmd.get_program().to_string_lossy())))?;
    match out.status.success() {
        true => Ok(()),
        // GNU tar names the program it lacks, such as xz.
        false => Err(err(format!(
            "could not unpack {}: {}",
            archive.display(),
            String::from_utf8_lossy(&out.stderr).lines().next().unwrap_or("no reason given").trim()
        ))),
    }
}

/// Download one file from GitHub's Latest release (the newest devid, D-038) into ~/.devid/downloads.
pub fn fetch_latest(paths: &crate::paths::Paths, name: &str) -> io::Result<std::path::PathBuf> {
    fetch_devid(paths, LATEST, name)
}

/// Download one file from a devid release (`LATEST` or `devid-v<version>`). When github.com's
/// download link fails for an official release, the same file comes through the GitHub API (on
/// 2026-11-08 the download links answered 504 from the Southeast Asia edge while the API worked).
pub fn fetch_devid(paths: &crate::paths::Paths, release: &str, name: &str) -> io::Result<std::path::PathBuf> {
    let dir = paths.home.join("downloads");
    fs::create_dir_all(&dir)?;
    let dest = dir.join(format!("self-update-{name}"));
    let base = release_base();
    // During a self-update the headers tell the app the download's size.
    let (progress, headers) = self_update_files(paths);
    let headers = headers.to_string_lossy();
    let more: &[&str] = if progress.exists() { &["-D", &headers] } else { &[] };
    if let Err(e) = fetch_with(&devid_url(&base, release, name), &dest, more) {
        if base != RELEASE_BASE {
            return Err(e);
        }
        fetch_from_api(release, name, &dest).map_err(|api| err(format!("{e}; through the GitHub API: {api}")))?;
    }
    Ok(dest)
}

/// The official releases through GitHub's API (60 requests an hour without a token; one update
/// check is two). An asset's `url` there redirects to the same file as its download link.
const API_RELEASES: &str = "https://api.github.com/repos/hadziqmtqn/devid-binaries/releases";

fn fetch_from_api(release: &str, name: &str, dest: &Path) -> io::Result<()> {
    let get = |url: &str, accept: &str| {
        curl(url, dest, &["--proto", "=https", "--proto-redir", "=https", "-H", &format!("Accept: {accept}")])
    };
    let info_url = match release {
        LATEST => format!("{API_RELEASES}/latest"),
        tag => format!("{API_RELEASES}/tags/{tag}"),
    };
    get(&info_url, "application/vnd.github+json")?;
    let info: Value =
        serde_json::from_str(&fs::read_to_string(dest)?).map_err(|e| err(format!("bad release info: {e}")))?;
    let url = asset_api_url(&info, name).ok_or_else(|| err(format!("{name} is not in release {release}")))?;
    get(&url, "application/octet-stream")
}

/// The API link of the asset `name`, only when it points into the official repository.
fn asset_api_url(release: &Value, name: &str) -> Option<String> {
    let asset = release["assets"].as_array()?.iter().find(|a| a["name"] == name)?;
    asset["url"].as_str().filter(|u| u.starts_with(&format!("{API_RELEASES}/assets/"))).map(String::from)
}

/// The newest released devid version.
pub fn latest_devid(paths: &crate::paths::Paths) -> io::Result<String> {
    let file = fetch_latest(paths, "devid-version.txt")?;
    let version = fs::read_to_string(&file)?.trim().to_string();
    let _ = fs::remove_file(file);
    Ok(version)
}

/// "8.4.27" > "8.4.9", numerically; a release is newer than its own pre-release ("0.11.0" >
/// "0.11.0-rc.1"); anything unparsable counts as older.
pub fn newer(candidate: &str, installed: &str) -> bool {
    let parse = |v: &str| {
        let (numbers, stable) = v.split_once('-').map_or((v, true), |(n, _)| (n, false));
        numbers.split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<u64>>>().map(|n| (n, stable))
    };
    match (parse(candidate), parse(installed)) {
        (Some(c), Some(i)) => c > i,
        (Some(_), None) => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// macOS 27's curl exits 0 for a missing file when `--retry` is passed; Devid must still say
    /// the download failed, at once, since a missing file is not worth another try.
    #[test]
    fn a_missing_file_url_is_a_failed_download() {
        let dir = std::env::temp_dir().join(format!("devid-curl-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let missing = dir.join("missing.tar.gz");
        let path = missing.to_string_lossy().replace('\\', "/");
        let url = if cfg!(windows) { format!("file:///{path}") } else { format!("file://{path}") };
        let dest = dir.join("out");
        let start = std::time::Instant::now();
        let e = curl(&url, &dest, &["--proto", "=file"]).unwrap_err().to_string();
        assert!(e.starts_with(&format!("download failed: {url}: curl: (37)")), "{e}");
        assert!(start.elapsed() < std::time::Duration::from_secs(1), "no retry for a missing file");
        fs::write(&missing, "x").unwrap();
        curl(&url, &dest, &["--proto", "=file"]).unwrap();
        assert_eq!(fs::read_to_string(&dest).unwrap(), "x");
        let _ = fs::remove_dir_all(dir);
    }

    /// Node.js and the rest come from their makers (D-072), each only from its own address, and only
    /// with a checksum of ours.
    #[test]
    fn a_makers_download_comes_from_its_own_address() {
        let under = |tool: &str| maker_prefix(NODE_MANIFEST_URL, tool);
        assert_eq!(under("node-24"), "https://nodejs.org/dist/");
        assert_eq!(under("bun"), "https://github.com/oven-sh/bun/releases/download/");
        assert_eq!(under("pnpm"), "https://github.com/pnpm/pnpm/releases/download/");
        assert_eq!(under("corepack"), "https://registry.npmjs.org/corepack/-/");
        assert_eq!(under("php-8.5"), "", "nothing else");

        let paths =
            crate::paths::Paths { home: std::env::temp_dir().join(format!("devid-maker-{}", std::process::id())) };
        let artifact = |url: &str, sha256: &str| Artifact {
            tool: "bun".into(),
            version: "1.5.0".into(),
            url: url.into(),
            sha256: sha256.into(),
            size: 1,
        };
        let refused = |a: &Artifact| download_under(&paths, a, &under("bun")).unwrap_err().to_string();
        let sum = "a".repeat(64);
        for url in [
            "https://nodejs.org/dist/bun.zip",
            "https://github.com/oven-sh/bun-evil/releases/download/x.zip",
            "http://github.com/oven-sh/bun/releases/download/x.zip",
        ] {
            assert!(refused(&artifact(url, &sum)).starts_with("refusing"), "{url}");
        }
        let url = "https://github.com/oven-sh/bun/releases/download/bun-v1.5.0/bun-darwin-aarch64.zip";
        assert!(refused(&artifact(url, "")).contains("no valid sha256"));
        assert!(!paths.home.join("downloads").exists(), "nothing was fetched");
    }

    #[test]
    fn a_mac_may_be_too_old_for_a_build() {
        let arch = crate::platform::arch_key();
        let manifest = serde_json::json!({
            "node": {"24": {"arch": {arch: {"macos_min": "13.5"}}}}, "pnpm": {"arch": {arch: {"macos_min": "11.0"}}},
            "corepack": {"arch": {arch: {}}}
        });
        assert_eq!(macos_min(&manifest, "node", Some("24")).as_deref(), Some("13.5"));
        assert_eq!(macos_min(&manifest, "pnpm", None).as_deref(), Some("11.0"));
        assert_eq!(macos_min(&manifest, "corepack", None), None);
    }

    #[test]
    fn curls_error_line_counts_even_with_exit_status_0() {
        assert_eq!(curl_error(Some(0), ""), None);
        assert_eq!(curl_error(Some(0), "curl: (22) The requested URL returned error: 404\n"), Some(22));
        assert_eq!(curl_error(Some(0), "curl: (37) Couldn't open file /x\n"), Some(37));
        assert_eq!(curl_error(Some(7), ""), Some(7));
        assert_eq!(curl_error(None, ""), Some(-1));
    }

    #[test]
    fn only_passing_failures_are_retried() {
        assert!(transient(7, "curl: (7) Failed to connect"));
        assert!(transient(28, ""));
        assert!(transient(22, "curl: (22) The requested URL returned error: 503"));
        assert!(!transient(22, "curl: (22) The requested URL returned error: 404"));
        assert!(!transient(37, "curl: (37) Couldn't open file"));
        assert!(!transient(1, "curl: (1) Protocol \"file\" disabled"));
    }

    #[test]
    fn a_download_size_is_its_last_responses_content_length() {
        let github =
            "HTTP/2 302 \r\ncontent-length: 0\r\n\r\nHTTP/2 200 \r\ncontent-type: x\r\ncontent-length: 2739360\r\n\r\n";
        assert_eq!(announced_size(github), Some(2739360));
        assert_eq!(announced_size("HTTP/2 302 \r\ncontent-length: 0\r\n\r\n"), None, "only a redirect so far");
        assert_eq!(announced_size("Content-Length: 12345\r\nAccept-ranges: bytes\r\n"), Some(12345), "file://");
    }

    #[test]
    fn versions_compare_numerically() {
        assert!(newer("8.4.27", "8.4.9"));
        assert!(!newer("8.4.9", "8.4.27"));
        assert!(!newer("8.4.27", "8.4.27"));
        assert!(newer("8.4.27", "garbage"));
        assert!(!newer("garbage", "8.4.27"));
        assert!(newer("0.11.0", "0.11.0-rc.1") && !newer("0.11.0-rc.1", "0.11.0"));
        assert!(!newer("0.10.1", "0.11.0-rc.1"), "a pre-release is not offered an older release");
    }

    #[test]
    fn latest_is_githubs_latest_release() {
        assert_eq!(
            devid_url(RELEASE_BASE, LATEST, "devid-version.txt"),
            "https://github.com/hadziqmtqn/devid-binaries/releases/latest/download/devid-version.txt"
        );
        assert_eq!(
            devid_url(RELEASE_BASE, "devid-v0.10.1", "checksums.txt"),
            format!("{TRUSTED_PREFIX}devid-v0.10.1/checksums.txt")
        );
        assert_eq!(devid_url("file:///tmp/rel", LATEST, "x"), "file:///tmp/rel/latest/x");
        assert!(MANIFEST_URL.starts_with(TRUSTED_PREFIX));
    }

    #[test]
    fn artifacts_must_come_from_the_release() {
        assert_eq!(trusted_prefix(MANIFEST_URL), TRUSTED_PREFIX);
        assert_eq!(trusted_prefix("file:///tmp/rel/manifest.json"), "file:///tmp/rel/");
        let manifest: Value = serde_json::json!({
            "schema": 1,
            "php": {"8.4": {"version": "8.4.27", "arch": {
                "x86_64": {"url": "x86_64", "sha256": "AB"},
                "arm64": {"url": "arm64", "sha256": "ab"},
                "linux-x86_64": {"url": "linux-x86_64", "sha256": "aB"},
                "windows-x86_64": {"url": "windows-x86_64", "sha256": "Ab"}}}},
            "nginx": {"version": "1.30.6", "arch": {
                "x86_64": {"url": "n", "sha256": "cd"}, "arm64": {"url": "n", "sha256": "cd"},
                "linux-x86_64": {"url": "n", "sha256": "cd"}, "windows-x86_64": {"url": "n", "sha256": "cd"}}}
        });
        let php = artifact(&manifest, "php", Some("8.4")).unwrap();
        assert_eq!((php.version.as_str(), php.sha256.as_str()), ("8.4.27", "ab"));
        assert_eq!(
            php.url,
            crate::platform::arch_key(),
            "this system's build, macOS, Linux and Windows apart (D-057, D-066)"
        );
        assert_eq!(artifact(&manifest, "nginx", None).unwrap().version, "1.30.6");
        assert!(artifact(&manifest, "php", Some("8.1")).is_none());
        assert!(artifact(&manifest, "caddy", None).is_none());
    }

    /// D-061: the database manifest's own platform version wins (MySQL on Intel Macs, D-058), its
    /// series sort by number, and its artifacts come from the official release too.
    #[test]
    fn database_builds_and_series() {
        assert_eq!(trusted_prefix(DB_MANIFEST_URL), TRUSTED_PREFIX);
        let build = |v: &str| serde_json::json!({"version": v, "url": format!("u-{v}"), "sha256": "EF", "size": 7});
        let manifest: Value = serde_json::json!({
            "schema": 1,
            "mysql": {"8.4": {"version": "8.4.13", "arch": {
                "x86_64": build("8.4.11"), "arm64": build("8.4.13"), "linux-x86_64": build("8.4.13"),
                "windows-x86_64": build("8.4.13")}}},
            "postgresql": {
                "9": {"version": "9.6.24", "arch": {"x86_64": build("9.6.24"), "arm64": build("9.6.24"),
                      "linux-x86_64": build("9.6.24"), "windows-x86_64": build("9.6.24")}},
                "18": {"version": "18.7", "arch": {"x86_64": build("18.7"), "arm64": build("18.7"),
                       "linux-x86_64": build("18.7"), "windows-x86_64": build("18.7")}},
                "19": {"version": "19.0", "arch": {}}},
            "mongosh": {"version": "2.14.3", "arch": {
                "x86_64": build("2.14.3"), "arm64": build("2.14.3"), "linux-x86_64": build("2.14.3"),
                "windows-x86_64": build("2.14.3")}}
        });
        let mysql = db_artifact(&manifest, "mysql", Some("8.4")).unwrap();
        let intel_mac = cfg!(target_os = "macos") && crate::platform::arch_key() == "x86_64";
        assert_eq!(mysql.version, if intel_mac { "8.4.11" } else { "8.4.13" });
        assert_eq!((mysql.tool.as_str(), mysql.sha256.as_str(), mysql.size), ("mysql-8.4", "ef", 7));
        assert_eq!(db_artifact(&manifest, "mongosh", None).unwrap().tool, "mongosh");
        assert!(db_artifact(&manifest, "postgresql", Some("19")).is_none(), "no build for this system");
        assert_eq!(db_series(&manifest, "postgresql"), ["9", "18"], "by number, and only with a build here");
        assert!(db_series(&manifest, "mongodb").is_empty());
    }

    #[test]
    fn the_api_fallback_only_follows_official_asset_links() {
        let release = serde_json::json!({"assets": [
            {"name": "checksums.txt", "url": format!("{API_RELEASES}/assets/1")},
            {"name": "devid-darwin-x86_64", "url": "https://api.github.com/repos/someone/else/releases/assets/2"}
        ]});
        assert_eq!(asset_api_url(&release, "checksums.txt").unwrap(), format!("{API_RELEASES}/assets/1"));
        assert!(asset_api_url(&release, "devid-darwin-x86_64").is_none(), "another repository's asset");
        assert!(asset_api_url(&release, "devid-version.txt").is_none(), "not in the release");
        assert!(asset_api_url(&serde_json::json!({"message": "Not Found"}), "checksums.txt").is_none());
    }

    /// Live, against the real release: `cargo test -p devid-daemon -- --ignored api_fallback`.
    #[test]
    #[ignore = "network"]
    fn the_api_fallback_downloads_the_checksummed_binary() {
        let dest = std::env::temp_dir().join(format!("devid-api-test-{}", std::process::id()));
        fetch_from_api("devid-latest", "checksums.txt", &dest).unwrap();
        let sums = fs::read_to_string(&dest).unwrap();
        fetch_from_api("devid-latest", "devid-darwin-x86_64", &dest).unwrap();
        let line = format!("{}  devid-darwin-x86_64", sha256_hex(&dest).unwrap());
        fs::remove_file(&dest).unwrap();
        assert!(sums.lines().any(|l| l == line), "{line} not in\n{sums}");
    }
}
