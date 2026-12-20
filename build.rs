fn main() {
    println!("cargo:rerun-if-changed=assets/cielata.ico");
    println!("cargo:rerun-if-changed=Cargo.toml");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        winresource::WindowsResource::new()
            .set_icon("assets/cielata.ico")
            .set("ProductName", "Cielata")
            .set("FileDescription", "Cielata")
            .set("InternalName", "Cielata")
            .set("OriginalFilename", "cielata.exe")
            .compile()
            .expect("Could not embed Cielata Windows resources");
    }
}
