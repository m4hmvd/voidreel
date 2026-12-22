fn main() {
    #[cfg(windows)]
    {
        println!("cargo:rerun-if-changed=assets/voidreel.ico");
        winresource::WindowsResource::new()
            .set_icon("assets/voidreel.ico")
            .set("ProductName", "voidreel")
            .set("FileDescription", "voidreel video player")
            .compile()
            .expect("Windows SDK is required to embed the voidreel icon");
    }
}
