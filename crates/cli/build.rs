//! devid.exe on Windows (Phase 17, D-066). It embeds `devid.manifest`: without it, the daemon that the
//! logon task starts opens a console window on the user's desktop. And its main thread gets the 8 MB
//! of stack it has on macOS and Linux, not Windows' 1 MB, which reading the arguments overflows in a
//! debug build. Only addresses are reserved, so the idle daemon takes no more memory.

fn main() {
    println!("cargo:rerun-if-changed=devid.manifest");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        let manifest = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("devid.manifest");
        println!("cargo:rustc-link-arg-bin=devid=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg-bin=devid=/MANIFESTINPUT:{}", manifest.display());
        println!("cargo:rustc-link-arg-bin=devid=/STACK:8388608");
    }
}
