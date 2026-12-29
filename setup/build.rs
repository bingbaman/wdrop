fn main() {
    winresource::WindowsResource::new()
        .set_icon("../assets/link.ico")
        .set("ProductName", "wdrop")
        .set("FileDescription", "wdrop Setup")
        .compile()
        .unwrap();
}
