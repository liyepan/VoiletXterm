fn main() {
    println!("cargo:rerun-if-changed=packaging/voiletxterm.ico");
    #[cfg(target_os = "windows")]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon_with_id("packaging/voiletxterm.ico", "1");
        res.set("ProductName", "VoiletXterm");
        res.set("FileDescription", "VoiletXterm - Native Shell Terminal Workspace");
        res.compile().expect("embed Windows icon resource");
    }
}
