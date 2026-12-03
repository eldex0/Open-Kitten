//! Embeds the release browser into the installer when it has already been built.
//!
//! `cargo test --workspace` must work on a clean checkout, so a missing release
//! build is not an error: the installer then falls back to installing the files
//! that sit next to it (portable-payload mode).

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rustc-check-cfg=cfg(embedded_payload)");

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("manifest directory"));
    let assets = manifest.join("../../../assets");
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
    .expect("cannot embed the Open Kitten installer icon");
    let release = manifest.join("../target/release");
    println!("cargo:rerun-if-env-changed=OPEN_KITTEN_SETUP_BROWSER");
    let browser = std::env::var_os("OPEN_KITTEN_SETUP_BROWSER")
        .map(PathBuf::from)
        .unwrap_or_else(|| release.join("open-kitten.exe"));
    let loader = release.join("WebView2Loader.dll");
    println!("cargo:rerun-if-changed={}", browser.display());
    println!("cargo:rerun-if-changed={}", loader.display());

    if !browser.exists() || !loader.exists() {
        println!(
            "cargo:warning=no release build found in {}; the installer will use the payload next to it",
            release.display()
        );
        return;
    }

    let out = PathBuf::from(std::env::var("OUT_DIR").expect("output directory"));
    for (source, name) in [
        (&browser, "open-kitten.exe"),
        (&loader, "WebView2Loader.dll"),
    ] {
        std::fs::copy(source, out.join(name)).unwrap_or_else(|error| {
            panic!("cannot copy {}: {error}", source.display());
        });
    }
    println!("cargo:rustc-cfg=embedded_payload");
}
