fn main() {
    println!("cargo:rerun-if-changed=assets/logo.ico");
    #[cfg(windows)]
    {
        let mut res = winres::WindowsResource::new();
        res.set_icon("assets/logo.ico");
        res.set("CompanyName", "Sweep");
        res.set("FileDescription", "Sweep");
        res.set("ProductName", "Sweep");
        res.set("OriginalFilename", "sweep.exe");
        res.set("LegalCopyright", "Copyright (c) Sweep contributors");
        res.set("FileVersion", concat!(env!("CARGO_PKG_VERSION"), ".0"));
        res.set("ProductVersion", concat!(env!("CARGO_PKG_VERSION"), ".0"));
        if let Err(e) = res.compile() {
            panic!("winres failed: {e}");
        }
    }
}
