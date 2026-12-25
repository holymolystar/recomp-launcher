// Gives cove.exe its icon.
fn main() {
    let ico = std::path::Path::new("launcher.ico");
    println!("cargo:rerun-if-changed=launcher.ico");
    if ico.exists() && std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ico.to_str().unwrap());
        res.set("ProductName", "Cove");
        res.set("FileDescription", "Cove");
        let _ = res.compile();
    }
}
