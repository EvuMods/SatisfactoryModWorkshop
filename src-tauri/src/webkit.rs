/// WebKitGTK's DMA-BUF renderer shows a blank window with some NVIDIA driver versions.
/// Turn it off there, unless the user already decided.
pub fn apply_workarounds() {
    #[cfg(target_os = "linux")]
    {
        const VAR: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
        let nvidia = std::path::Path::new("/proc/driver/nvidia/version").exists()
            || std::path::Path::new("/sys/module/nvidia").exists();
        if nvidia && std::env::var_os(VAR).is_none() {
            // Safe here: nothing else is running yet.
            unsafe { std::env::set_var(VAR, "1") };
        }
    }
}
