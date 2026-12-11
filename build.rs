fn main() {
    println!("cargo:rerun-if-changed=packaging/assets/remote-access-manager.ico");
    println!("cargo:rerun-if-changed=packaging/assets/remote-access-manager.svg");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set("ProductName", "Remote Access Manager");
        res.set("FileDescription", "Remote Access Manager");
        res.set("OriginalFilename", "remote-access-manager.exe");

        let ico_path = std::path::Path::new("packaging/assets/remote-access-manager.ico");
        if ico_path.exists() {
            res.set_icon("packaging/assets/remote-access-manager.ico");
        }
        if let Err(err) = res.compile() {
            println!("cargo:warning=winresource skipped: {err}");
        }
    }
}
