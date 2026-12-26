fn main() {
    println!("cargo:rerun-if-env-changed=FLOW_VERSION");
    println!("cargo:rerun-if-env-changed=FLOW_FEED");
    println!("cargo:rerun-if-changed=windows-flow.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut r = winresource::WindowsResource::new();
        r.set_icon("windows-flow.ico");
        r.set("ProductName", "Windows Flow").set("FileDescription", "Windows Flow");
        r.set("LegalCopyright", "GPL-3.0-or-later");
        if let Err(e) = r.compile() {
            println!("cargo:warning=no program icon: {e}");
        }
    }
}
