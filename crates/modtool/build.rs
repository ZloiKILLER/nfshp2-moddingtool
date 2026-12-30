//! The program's icon and its version in the file's properties.
fn main() {
    println!("cargo:rerun-if-changed=modtool.ico");
    let mut r = winresource::WindowsResource::new();
    r.set_icon("modtool.ico").set("ProductName", "NFSHP2 Mod Tool").set("FileDescription", "NFSHP2 Mod Tool")
        .set("CompanyName", "ZloiKILLER").set("LegalCopyright", "ZloiKILLER, 2026").set("OriginalFilename", "ModTool.exe");
    if let Err(e) = r.compile() {
        println!("cargo:warning=no icon in the program: {e}");
    }
}
