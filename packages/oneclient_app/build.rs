fn main() {
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("icons/icon.ico");

        let pkg_version = env!("CARGO_PKG_VERSION");
        let numeric_version = pkg_version.split('-').next().unwrap_or(pkg_version);
        let file_version = format!("{numeric_version}.0");
        res.set("CompanyName", "AMC Studio");
        res.set("ProductName", "AMC Launcher");
        res.set("FileDescription", "AMC Launcher (Fork of OneClient)");
        res.set("LegalCopyright", "AMC Studio - Fork of OneClient (Polyfrost/OneLauncher, GPL-3.0-only)");
        res.set("OriginalFilename", "AMC Launcher.exe");
        res.set("InternalName", "amc_launcher");
        res.set("FileVersion", &file_version);
        res.set("ProductVersion", "1.0 patch 3");

        res.compile()
            .expect("failed to embed Windows icon resource");
    }
}
