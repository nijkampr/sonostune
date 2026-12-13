// Windows gives a program 1 MB of stack unless the program asks for more; Linux and macOS give 8 MB.
// The command line is built and parsed on the main thread. The command list is split into groups so clap's part
// fits in 1 MB, but the code that runs a command still has big frames in a debug build, so we keep 8 MB on Windows.
// This only touches the programs, not the Android library.
//
// On Windows (MSVC) it also puts the icon inside the program: assets/icon/sonostune.ico becomes a resource file in the build folder and the
// linker takes it. build_support/icon_res.rs does the conversion without any tool or crate, so Mac and Linux builds are not affected.
#[allow(dead_code)]
#[path = "build_support/icon_res.rs"]
mod icon_res;

// The window must stay on the main thread (macOS needs it there), so we raise the stack and not move work to another thread.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    const STACK: u32 = 8 * 1024 * 1024;
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" {
        match env.as_str() {
            "msvc" => {
                println!("cargo:rustc-link-arg-bins=/STACK:{STACK}");
                embed_icon();
            }
            "gnu" => println!("cargo:rustc-link-arg-bins=-Wl,--stack,{STACK}"),
            _ => {}
        }
    }
}

/// Link assets/icon/sonostune.ico into the program as its icon. Only for MSVC: the GNU linker does not read resource files.
fn embed_icon() {
    let ico = std::path::Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("assets/icon/sonostune.ico");
    println!("cargo:rerun-if-changed={}", ico.display());
    let bytes = std::fs::read(&ico).unwrap_or_else(|e| panic!("can't read {}: {e}", ico.display()));
    let res = icon_res::res_from_ico(&bytes).unwrap_or_else(|e| panic!("{}: {e}", ico.display()));
    let out = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("sonostune-icon.res");
    std::fs::write(&out, res).unwrap_or_else(|e| panic!("can't write {}: {e}", out.display()));
    println!("cargo:rustc-link-arg-bins={}", out.display());
}
