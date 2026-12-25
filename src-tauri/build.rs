fn main() {
    // CTranslate2 runs on Visual C++'s OpenMP, which a machine may lack and only the translation needs: loaded as it is first
    // used, after a look at whether it is there (crates/linea-translate/src/opus.rs), and not as the app opens.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:VCOMP140.dll");
        println!("cargo:rustc-link-arg-bins=delayimp.lib");
    }
    tauri_build::build()
}
