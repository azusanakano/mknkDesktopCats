fn main() {
    println!("cargo:rerun-if-changed=VERSION");
    if std::env::var_os("CARGO_FEATURE_NATIVE").is_some() {
        // Reuse the application's import libraries on minimal MinGW installations.
        if cfg!(windows) && std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
            for name in ["gdiplus", "shlwapi", "winhttp"] {
                let path = std::env::current_dir()
                    .unwrap()
                    .join(format!("build/imports/lib{name}.a"));
                println!("cargo:rustc-link-arg={}", path.display());
            }
        }
    }
    let version = std::fs::read_to_string("VERSION").expect("read VERSION");
    println!("cargo:rustc-env=CATS_VERSION={}", version.trim());
}
