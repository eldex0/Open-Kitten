//! Build support for the Open Kitten Rust shell.
//!
//! 1. Points the linker at the vendored WebView2 SDK import library so the
//!    `windows-webview` crate (which links `webview2loader.dll` as a raw dylib)
//!    can resolve `WebView2Loader.dll.lib` without a machine-wide SDK install.
//! 2. Copies `WebView2Loader.dll` next to the built binary so `cargo build`
//!    produces a runnable `open-kitten.exe` (the loader shim must sit beside the
//!    executable; the Evergreen runtime itself is resolved separately).

use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let webview2_lib_dir = manifest_dir.join("../../../third_party/webview2/build/native/x64");
    println!(
        "cargo:rustc-link-search=native={}",
        webview2_lib_dir.display()
    );

    // OUT_DIR = <target>/<profile>/build/<package>-<hash>/out, so three parents
    // up is the profile directory that receives the executable.
    if let Ok(out_dir) = std::env::var("OUT_DIR") {
        if let Some(profile_dir) = PathBuf::from(out_dir)
            .parent()
            .and_then(|p| p.parent())
            .and_then(|p| p.parent())
        {
            let src = webview2_lib_dir.join("WebView2Loader.dll");
            let dst = profile_dir.join("WebView2Loader.dll");
            if src.exists() {
                let _ = std::fs::copy(&src, &dst);
            }
        }
    }

    println!("cargo:rerun-if-changed=build.rs");
}
