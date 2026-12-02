use std::process::Command;

fn main() {
    // Rebuild when a migration is added/changed (they're embedded by sqlx::migrate!).
    println!("cargo:rerun-if-changed=migrations");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        link_clang_runtime();
    }

    tauri_build::build()
}

/// ONNX Runtime (via `ort`) and whisper.cpp's Metal code use Objective-C
/// `@available(...)` checks, which call `___isPlatformVersionAtLeast` from
/// clang's runtime library. rustc links with `-nodefaultlibs`, so that library
/// is missing whenever the code is built for an older macOS than the checks
/// (release builds target `bundle.macOS.minimumSystemVersion`). Link it here.
fn link_clang_runtime() {
    let Ok(out) = Command::new("xcrun")
        .args(["--sdk", "macosx", "clang", "-print-resource-dir"])
        .output()
    else {
        println!("cargo:warning=xcrun not found; skipping clang runtime link");
        return;
    };
    let resource_dir = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let lib_dir = format!("{resource_dir}/lib/darwin");
    if std::path::Path::new(&format!("{lib_dir}/libclang_rt.osx.a")).exists() {
        println!("cargo:rustc-link-search=native={lib_dir}");
        println!("cargo:rustc-link-lib=static=clang_rt.osx");
    } else {
        println!("cargo:warning=libclang_rt.osx.a not found in {lib_dir}");
    }
}
