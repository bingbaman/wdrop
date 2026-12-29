fn main() {
    println!("cargo:rerun-if-changed=assets/link.ico");
    winresource::WindowsResource::new()
        .set_icon("assets/link.ico")
        .set("ProductName", "wdrop")
        .set("FileDescription", "wdrop")
        .compile()
        .unwrap();
}
