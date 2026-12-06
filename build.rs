// Windows: ikon aplikasi (winresource). Windows (MSVC): ekspor penanda GPU performa tinggi dari chess-coach.exe agar laptop dual-GPU
// memakai GPU diskret (NVIDIA Optimus / AMD PowerXpress). Lihat src/main.rs.
fn main() {
    let windows = std::env::var("CARGO_CFG_TARGET_OS").map(|v| v == "windows").unwrap_or(false);
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").map(|v| v == "msvc").unwrap_or(false);
    if windows && msvc {
        println!("cargo:rustc-link-arg-bins=/EXPORT:NvOptimusEnablement,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:AmdPowerXpressRequestHighPerformance,DATA");
    }
    // Ikon & info versi di chess-coach.exe (Explorer, taskbar, Alt+Tab)
    #[cfg(windows)]
    if windows {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon/chess-coach.ico");
        res.set("ProductName", "Chess Coach");
        res.set("FileDescription", "Chess Coach - pelatih catur desktop");
        res.set("LegalCopyright", "GPL-3.0 - github.com/ahmadhdrtech/chess-coach");
        if let Err(e) = res.compile() {
            println!("cargo:warning=ikon Windows tidak tertanam: {}", e);
        }
    }
    println!("cargo:rerun-if-changed=assets/icon/chess-coach.ico");
    println!("cargo:rerun-if-changed=build.rs");
}
