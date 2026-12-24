fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("packaging/voiletxterm.ico");
        res.set("ProductName", "VoiletXterm");
        res.set("FileDescription", "VoiletXterm - SSH / Telnet / Serial Terminal");
        if let Err(err) = res.compile() {
            println!("cargo:warning=winres failed: {err}");
        }
    }
}
