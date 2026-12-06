// Windows (MSVC): ekspor penanda GPU performa tinggi dari chess-coach.exe agar laptop dual-GPU
// memakai GPU diskret (NVIDIA Optimus / AMD PowerXpress). Lihat src/main.rs.
fn main() {
    let windows = std::env::var("CARGO_CFG_TARGET_OS").map(|v| v == "windows").unwrap_or(false);
    let msvc = std::env::var("CARGO_CFG_TARGET_ENV").map(|v| v == "msvc").unwrap_or(false);
    if windows && msvc {
        println!("cargo:rustc-link-arg-bins=/EXPORT:NvOptimusEnablement,DATA");
        println!("cargo:rustc-link-arg-bins=/EXPORT:AmdPowerXpressRequestHighPerformance,DATA");
    }
    println!("cargo:rerun-if-changed=build.rs");
}
