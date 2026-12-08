// Windows gives a program 1 MB of stack unless the program asks for more; Linux and macOS give 8 MB.
// The command line is built and parsed on the main thread, and in a debug build that alone needs close
// to 1 MB, so on Windows we ask for 8 MB as well. This only touches the programs, not the Android library.
// The window must stay on the main thread (macOS needs it there), so we raise the stack and not move work to another thread.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    const STACK: u32 = 8 * 1024 * 1024;
    let os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if os == "windows" {
        match env.as_str() {
            "msvc" => println!("cargo:rustc-link-arg-bins=/STACK:{STACK}"),
            "gnu" => println!("cargo:rustc-link-arg-bins=-Wl,--stack,{STACK}"),
            _ => {}
        }
    }
}
