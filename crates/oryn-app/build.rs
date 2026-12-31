fn main() {
    println!("cargo:rerun-if-changed=packaging/icons/icon.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        // Resolve Oryn's own imported DLLs from System32, so a DLL planted
        // next to the portable .exe can't stand in for a system one. MSVC only.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg=/DEPENDENTLOADFLAG:0x800");
        }
        let mut res = winresource::WindowsResource::new();
        res.set_icon("packaging/icons/icon.ico")
            .set("ProductName", "Oryn")
            .set("FileDescription", "Oryn")
            .set("LegalCopyright", "AGPL-3.0-only");
        if let Err(e) = res.compile() {
            println!("cargo:warning=windows resources skipped: {e}");
        }
    }
}
