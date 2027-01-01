fn main() {
    // UniformTypeIdentifiers.framework only exists from macOS 11. Tauri's macOS crates link it,
    // so on Catalina (10.15) the app would stop at launch with "Library not loaded". Linking it
    // weakly lets the app start there.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-weak_framework,UniformTypeIdentifiers");
    }
    tauri_build::build()
}
