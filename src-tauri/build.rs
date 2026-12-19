fn main() {
    // On Windows (CI, local builds) every failure is fatal. On other hosts (e.g. a Linux cross-check with
    // `cargo check --target x86_64-pc-windows-msvc`) only the Windows resource compiler is unavailable, so the error is downgraded.
    if let Err(err) = tauri_build::try_build(tauri_build::Attributes::new()) {
        if cfg!(windows) {
            panic!("tauri-build failed: {err:#}");
        }
        println!("cargo:warning=tauri-build: {err:#}");
    }
}
