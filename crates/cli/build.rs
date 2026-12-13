//! Embeds `devid.manifest` in devid.exe on Windows (Phase 17, D-066): without it, the daemon that the
//! logon task starts opens a console window on the user's desktop.

fn main() {
    println!("cargo:rerun-if-changed=devid.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("devid.manifest");
        println!("cargo:rustc-link-arg-bin=devid=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=devid=/MANIFESTINPUT:{}", manifest.display());
    }
}
