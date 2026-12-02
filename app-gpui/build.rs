fn main() {
    #[cfg(target_os = "windows")]
    {
        let mut resource = winresource::WindowsResource::new();
        resource.set_icon("assets/icon.ico");
        resource.set(
            "FileDescription",
            "vMix connection, input and shortcut utility",
        );
        resource.set("ProductName", "vmix-utility");
        resource.set("FileVersion", "3.0.0");
        resource.set("ProductVersion", "3.0.0");
        resource.set("CompanyName", "MikanseiLaboratory");
        resource.set("LegalCopyright", "Copyright (c) MikanseiLaboratory");
        resource.set("OriginalFilename", "vmix-utility-gpui.exe");
        if let Err(error) = resource.compile() {
            println!("cargo:warning=failed to embed Windows resources: {error}");
        }
    }
}
