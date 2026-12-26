fn main() {
    println!("cargo:rerun-if-env-changed=TARANGA_VERSION");
    println!("cargo:rerun-if-env-changed=TARANGA_FEED");
    println!("cargo:rerun-if-changed=taranga.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("taranga.ico");
        r.set("ProductName", "Taranga").set("FileDescription", "Taranga");
        r.set("LegalCopyright", "GPL-3.0-or-later");
        if let Err(e) = r.compile() {
            println!("cargo:warning=no program icon: {e}");
        }
    }
}
