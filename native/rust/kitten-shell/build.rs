//! Build support for the Open Kitten Rust shell.
//!
//! 1. Points the linker at the vendored WebView2 SDK import library so the
//!    `windows-webview` crate (which links `webview2loader.dll` as a raw dylib)
//!    can resolve `WebView2Loader.dll.lib` without a machine-wide SDK install.
//! 2. Copies `WebView2Loader.dll` next to the built binary so `cargo build`
//!    produces a runnable `open-kitten.exe` (the loader shim must sit beside the
//!    executable; the Evergreen runtime itself is resolved separately).

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

fn main() {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let assets = manifest_dir.join("../../../assets");
    println!(
        "cargo:rerun-if-changed={}",
        assets.join("icon.rc").display()
    );
    println!(
        "cargo:rerun-if-changed={}",
        assets.join("icon.ico").display()
    );
    embed_resource::compile(
        assets.join("icon.rc"),
        embed_resource::ParamsIncludeDirs([assets]),
    )
    .manifest_required()
    .expect("cannot embed the Open Kitten application icon");
    let webview2_lib_dir = manifest_dir.join("../../../third_party/webview2/build/native/x64");
    println!(
        "cargo:rustc-link-search=native={}",
        webview2_lib_dir.display()
    );

    let loader = webview2_lib_dir.join("WebView2Loader.dll");
    println!("cargo:rerun-if-changed={}", loader.display());
    // Cargo 1.100 added a directory under build/. Locate the profile folder
    // without depending on the depth of the build script's output directory.
    if let Some(out_dir) = std::env::var_os("OUT_DIR") {
        if let Some(profile_dir) = PathBuf::from(out_dir)
            .ancestors()
            .find(|path| path.file_name() == Some(OsStr::new("build")))
            .and_then(Path::parent)
        {
            let dst = profile_dir.join("WebView2Loader.dll");
            if loader.exists() {
                std::fs::copy(&loader, &dst).unwrap_or_else(|error| {
                    panic!(
                        "cannot copy {} to {}: {error}",
                        loader.display(),
                        dst.display()
                    );
                });
            }
        }
    }

    println!("cargo:rerun-if-changed=build.rs");
}
