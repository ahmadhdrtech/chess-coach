//! Deteksi kartu grafis (GPU) & rekomendasi pemakaian.
//!
//! Stockfish dan engine alpha-beta lain hanya memakai CPU. GPU berguna untuk:
//! * engine jaringan saraf (Lc0, Maia) — jauh lebih cepat di GPU;
//! * tampilan aplikasi (egui digambar lewat OpenGL).
//!
//! Sumber deteksi (semua brand, generasi lama & baru):
//! * Windows: WMI `Win32_VideoController` lewat PowerShell (fallback `wmic` untuk Windows lama),
//!   VRAM akurat dari registry `HardwareInformation.qwMemorySize` bila ada.
//! * Linux: `/sys/class/drm/card*/device` (ID vendor PCI) + `lspci` untuk nama.
//! * Semua OS: string `GL_RENDERER` dari konteks OpenGL aplikasi = GPU yang benar-benar dipakai.

#[cfg(windows)]
use serde::Deserialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vendor {
    Nvidia,
    Amd,
    Intel,
    Apple,
    Qualcomm,
    MooreThreads,
    Matrox,
    Via,
    Virtual,
    Other,
}

impl Vendor {
    pub fn label(self) -> &'static str {
        match self {
            Vendor::Nvidia => "NVIDIA",
            Vendor::Amd => "AMD / ATI",
            Vendor::Intel => "Intel",
            Vendor::Apple => "Apple",
            Vendor::Qualcomm => "Qualcomm",
            Vendor::MooreThreads => "Moore Threads",
            Vendor::Matrox => "Matrox",
            Vendor::Via => "VIA / S3",
            Vendor::Virtual => "Virtual / dasar",
            Vendor::Other => "Lainnya",
        }
    }

    /// Dari ID vendor PCI (mis. 0x10DE).
    pub fn from_pci(id: u32) -> Vendor {
        match id {
            0x10de | 0x12d2 => Vendor::Nvidia,
            0x1002 | 0x1022 => Vendor::Amd,
            0x8086 | 0x8087 => Vendor::Intel,
            0x106b => Vendor::Apple,
            0x5143 | 0x17cb => Vendor::Qualcomm,
            0x1ed5 => Vendor::MooreThreads,
            0x102b => Vendor::Matrox,
            0x1106 | 0x5333 => Vendor::Via,
            0x1414 | 0x15ad | 0x80ee | 0x1af4 | 0x1234 => Vendor::Virtual,
            _ => Vendor::Other,
        }
    }

    /// Dari nama perangkat / produsen.
    pub fn from_name(s: &str) -> Vendor {
        let n = s.to_lowercase();
        let has = |k: &[&str]| k.iter().any(|x| n.contains(x));
        if has(&["nvidia", "geforce", "quadro", "tesla", "titan", "rtx ", "gtx", "nvs "]) {
            Vendor::Nvidia
        } else if has(&["amd", "radeon", "ati ", "ati technologies", "firepro", "firegl"]) {
            Vendor::Amd
        } else if has(&["intel", "iris", "uhd graphics", "hd graphics", "arc "]) {
            Vendor::Intel
        } else if has(&["apple", " m1", " m2", " m3", " m4"]) {
            Vendor::Apple
        } else if has(&["qualcomm", "adreno"]) {
            Vendor::Qualcomm
        } else if has(&["moore threads", "mtt "]) {
            Vendor::MooreThreads
        } else if has(&["matrox"]) {
            Vendor::Matrox
        } else if has(&["s3 graphics", "chrome", "via "]) {
            Vendor::Via
        } else if has(&["microsoft basic", "vmware", "virtualbox", "llvmpipe", "softpipe", "swiftshader", "parallels", "qxl", "virtio", "hyper-v", "remote display"]) {
            Vendor::Virtual
        } else {
            Vendor::Other
        }
    }
}

/// Kelas GPU untuk rekomendasi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Diskret modern dengan inti AI/fp16 cepat (RTX, RX 6000+, Arc)
    HighEnd,
    /// Diskret biasa (GTX 900–1600, RX 400–5000, Vega)
    Discrete,
    /// Diskret generasi lama (GTX 400–700, Radeon HD)
    LegacyDiscrete,
    /// Terintegrasi di prosesor (Intel UHD/Iris, AMD Vega/Radeon Graphics, Apple)
    Integrated,
    /// Adapter virtual / software (tanpa akselerasi)
    Software,
}

impl Tier {
    pub fn label(self) -> &'static str {
        match self {
            Tier::HighEnd => "Diskret modern",
            Tier::Discrete => "Diskret",
            Tier::LegacyDiscrete => "Diskret generasi lama",
            Tier::Integrated => "Terintegrasi",
            Tier::Software => "Tanpa akselerasi",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Gpu {
    pub name: String,
    pub vendor: Vendor,
    pub vram_mb: Option<u64>,
    pub driver: String,
    pub tier: Tier,
}

fn digits_after(n: &str, key: &str) -> Option<u32> {
    let i = n.find(key)? + key.len();
    let d: String = n[i..].trim_start().chars().take_while(|c| c.is_ascii_digit()).collect();
    d.parse().ok()
}

/// Perkirakan kelas GPU dari vendor + nama model (mengenali generasi lama & baru).
pub fn classify(vendor: Vendor, name: &str, vram_mb: Option<u64>) -> Tier {
    let n = name.to_lowercase();
    match vendor {
        Vendor::Virtual => Tier::Software,
        Vendor::Nvidia => {
            if n.contains("rtx") || n.contains("titan v") || n.contains("titan rtx") || n.contains("a100") || n.contains("h100") || n.contains("l40") {
                Tier::HighEnd
            } else if let Some(m) = digits_after(&n, "gtx") {
                // GTX 1650/1660 (Turing), 10xx (Pascal), 9xx (Maxwell) → modern; 4xx–7xx → lama
                if m >= 900 {
                    Tier::Discrete
                } else {
                    Tier::LegacyDiscrete
                }
            } else if n.contains("mx") {
                Tier::Integrated
            } else if n.contains("quadro") && (n.contains(" p") || n.contains(" t") || n.contains(" a") || n.contains("rtx")) {
                Tier::Discrete
            } else if n.contains("gt ") || n.contains("gts") || n.contains("nvs") || n.contains("quadro") || n.contains("geforce") {
                Tier::LegacyDiscrete
            } else {
                Tier::Discrete
            }
        }
        Vendor::Amd => {
            if let Some(m) = digits_after(&n, "rx") {
                // RX 6000/7000/9000 (RDNA2+) → modern; RX 400–5700, Vega → diskret
                if (6000..10000).contains(&m) {
                    Tier::HighEnd
                } else if m >= 400 || n.contains("vega") {
                    Tier::Discrete
                } else {
                    Tier::Discrete
                }
            } else if n.contains("radeon pro") || n.contains("instinct") || n.contains("radeon vii") || n.contains("vega 56") || n.contains("vega 64") {
                Tier::Discrete
            } else if n.contains("radeon(tm) graphics") || n.contains("radeon graphics") || n.contains("vega 3") || n.contains("vega 6") || n.contains("vega 8") || n.contains("vega 10") || n.contains("vega 11") || n.contains("780m") || n.contains("680m") || n.contains("890m") || n.contains(" r5") || n.contains(" r7 graphics") {
                Tier::Integrated
            } else if n.contains("hd ") || n.contains("r9") || n.contains("r7") || n.contains("firepro") || n.contains("x1") || n.contains("mobility") {
                Tier::LegacyDiscrete
            } else if vram_mb.map(|v| v >= 2048).unwrap_or(false) {
                Tier::Discrete
            } else {
                Tier::Integrated
            }
        }
        Vendor::Intel => {
            if n.contains("arc") && !n.contains("arc graphics") {
                Tier::HighEnd // Arc A/B-series diskret
            } else if n.contains("data center") || n.contains("max") {
                Tier::HighEnd
            } else {
                Tier::Integrated // HD / UHD / Iris / Iris Xe / Arc Graphics (iGPU)
            }
        }
        Vendor::Apple | Vendor::Qualcomm => Tier::Integrated,
        Vendor::MooreThreads => Tier::Discrete,
        Vendor::Matrox | Vendor::Via => Tier::LegacyDiscrete,
        Vendor::Other => {
            if vram_mb.map(|v| v >= 2048).unwrap_or(false) {
                Tier::Discrete
            } else {
                Tier::Integrated
            }
        }
    }
}

fn make(name: &str, vendor_hint: Option<Vendor>, vram_mb: Option<u64>, driver: &str) -> Gpu {
    let mut vendor = vendor_hint.unwrap_or(Vendor::Other);
    if vendor == Vendor::Other {
        vendor = Vendor::from_name(name);
    }
    let name = name.trim().to_string();
    Gpu { tier: classify(vendor, &name, vram_mb), name, vendor, vram_mb, driver: driver.trim().to_string() }
}

/// Hasil deteksi lengkap.
#[derive(Clone, Debug, Default)]
pub struct GpuReport {
    pub gpus: Vec<Gpu>,
    /// GPU yang dipakai untuk menggambar aplikasi (dari OpenGL), mis. "NVIDIA GeForce RTX 3060/PCIe/SSE2"
    pub renderer: String,
    pub gl_version: String,
    pub errors: Vec<String>,
}

impl GpuReport {
    /// GPU terbaik untuk komputasi (diskret modern > diskret > … > software).
    pub fn best(&self) -> Option<&Gpu> {
        let rank = |t: Tier| match t {
            Tier::HighEnd => 0,
            Tier::Discrete => 1,
            Tier::LegacyDiscrete => 2,
            Tier::Integrated => 3,
            Tier::Software => 4,
        };
        self.gpus.iter().min_by_key(|g| (rank(g.tier), std::cmp::Reverse(g.vram_mb.unwrap_or(0))))
    }

    /// Aplikasi sedang digambar oleh GPU yang lebih lemah padahal ada GPU diskret (laptop dual-GPU)?
    pub fn rendering_on_weaker(&self) -> bool {
        let (Some(best), false) = (self.best(), self.renderer.is_empty()) else { return false };
        if !matches!(best.tier, Tier::HighEnd | Tier::Discrete) {
            return false;
        }
        Vendor::from_name(&self.renderer) != best.vendor
    }

    pub fn software_rendering(&self) -> bool {
        Vendor::from_name(&self.renderer) == Vendor::Virtual
    }
}

/// Saran pemakaian berdasarkan GPU terbaik.
pub struct Advice {
    pub headline: String,
    pub lines: Vec<String>,
    /// (teks tombol, URL)
    pub links: Vec<(String, String)>,
}

pub const LC0_RELEASES: &str = "https://github.com/LeelaChessZero/lc0/releases";

pub fn advice(r: &GpuReport) -> Advice {
    let mut lines = Vec::new();
    let mut links = vec![("Unduh Lc0".to_string(), LC0_RELEASES.to_string()), ("Panduan Lc0".to_string(), "https://lczero.org/play/quickstart/".to_string())];
    let headline;
    match r.best() {
        None => {
            headline = "GPU tidak terdeteksi — pakai Stockfish (CPU).".into();
            lines.push("Stockfish berjalan penuh di CPU dan tetap engine terkuat. Atur Threads ≈ jumlah core di atas.".into());
            links.clear();
        }
        Some(g) => match (g.vendor, g.tier) {
            (_, Tier::Software) => {
                headline = "Hanya adapter virtual/dasar — pasang driver GPU resmi.".into();
                lines.push("Windows memakai \"Microsoft Basic Display\" atau adapter virtual: tampilan bisa patah-patah. Pasang driver dari situs NVIDIA/AMD/Intel.".into());
                links = vec![
                    ("Driver NVIDIA".into(), "https://www.nvidia.com/Download/index.aspx".into()),
                    ("Driver AMD".into(), "https://www.amd.com/en/support".into()),
                    ("Driver Intel".into(), "https://www.intel.com/content/www/us/en/support/detect.html".into()),
                ];
            }
            (Vendor::Nvidia, Tier::HighEnd) => {
                headline = format!("{} — sangat cocok untuk Lc0/Maia.", g.name);
                lines.push("Unduh Lc0 build NVIDIA (CUDA/cuDNN). Kartu RTX memakai inti Tensor (fp16): Lc0 bisa ribuan node/detik dan bermain setara/melebihi Stockfish untuk analisis posisional.".into());
                lines.push("Jaringan Maia (1100–1900) di GPU ini terasa seperti lawan manusia yang instan.".into());
            }
            (Vendor::Nvidia, Tier::Discrete) => {
                headline = format!("{} — cocok untuk Lc0/Maia.", g.name);
                lines.push("Unduh Lc0 build NVIDIA (CUDA). GTX 900/1000/1600 cukup cepat untuk analisis dengan jaringan ukuran sedang.".into());
            }
            (Vendor::Nvidia, Tier::LegacyDiscrete) => {
                headline = format!("{} — GPU lama: Lc0 bisa jalan, tapi terbatas.", g.name);
                lines.push("Coba Lc0 build OpenCL (CUDA terbaru tidak lagi mendukung kartu ini) dengan jaringan kecil, atau tetap pakai Stockfish (CPU) yang lebih kuat di PC ini.".into());
            }
            (Vendor::Amd, Tier::HighEnd | Tier::Discrete) => {
                headline = format!("{} — cocok untuk Lc0/Maia.", g.name);
                lines.push("Unduh Lc0 build DirectX 12 / ONNX-DirectML (Windows) atau OpenCL. RX 6000 ke atas memberi hasil terbaik.".into());
            }
            (Vendor::Amd, Tier::LegacyDiscrete) => {
                headline = format!("{} — GPU lama: Lc0 terbatas.", g.name);
                lines.push("Coba Lc0 build OpenCL dengan jaringan kecil; untuk analisis serius Stockfish (CPU) tetap lebih kuat.".into());
            }
            (Vendor::Intel, Tier::HighEnd) => {
                headline = format!("{} — cocok untuk Lc0/Maia.", g.name);
                lines.push("Unduh Lc0 build DirectX 12 / ONNX-DirectML. Intel Arc mendukung fp16 yang mempercepat jaringan saraf.".into());
            }
            (_, Tier::Integrated) => {
                headline = format!("{} — GPU terintegrasi: pakai Stockfish.", g.name);
                lines.push("GPU bawaan prosesor terlalu lemah untuk Lc0 jaringan besar. Stockfish (CPU) adalah pilihan terbaik; Maia jaringan kecil masih bisa dicoba dengan Lc0 build DirectX 12/OpenCL.".into());
            }
            _ => {
                headline = format!("{} terdeteksi.", g.name);
                lines.push("Lc0 build OpenCL atau DirectX 12 mungkin bisa dipakai; Stockfish (CPU) tetap pilihan utama.".into());
            }
        },
    }
    lines.push("Catatan: Stockfish & engine alpha-beta (Berserk, Ethereal, …) hanya memakai CPU — GPU tidak mempercepat mereka.".into());
    if r.rendering_on_weaker() {
        lines.push("Aplikasi sedang digambar oleh GPU terintegrasi. Chess Coach sudah meminta GPU performa tinggi; bila tetap begini, atur di Pengaturan Windows → Display → Graphics → Chess Coach → \"High performance\".".into());
    }
    if r.software_rendering() {
        lines.push("Tampilan memakai rendering software (tanpa GPU) — pasang/perbarui driver GPU agar lebih mulus.".into());
    }
    Advice { headline, lines, links }
}

// ---------------------------------------------------------------------------
// Deteksi per OS
// ---------------------------------------------------------------------------

#[cfg(windows)]
fn run_hidden(prog: &str, args: &[&str]) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let out = std::process::Command::new(prog).args(args).creation_flags(CREATE_NO_WINDOW).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).to_string())
}

#[cfg(windows)]
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct WmiGpu {
    name: Option<String>,
    adapter_compatibility: Option<String>,
    adapter_r_a_m: Option<u64>,
    driver_version: Option<String>,
    p_n_p_device_i_d: Option<String>,
    vram: Option<u64>,
}

#[cfg(windows)]
fn detect_os(errors: &mut Vec<String>) -> Vec<Gpu> {
    // AdapterRAM WMI dibatasi 4 GB (uint32); qwMemorySize di registry memberi nilai sebenarnya.
    let ps = r#"$ErrorActionPreference='SilentlyContinue';
$reg = @{}; Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0*' |
  ForEach-Object { if ($_.MatchingDeviceId) { $reg[$_.DriverDesc] = $_.'HardwareInformation.qwMemorySize' } };
Get-CimInstance Win32_VideoController | ForEach-Object {
  [pscustomobject]@{ Name=$_.Name; AdapterCompatibility=$_.AdapterCompatibility; AdapterRAM=[uint64]$_.AdapterRAM;
    DriverVersion=$_.DriverVersion; PNPDeviceID=$_.PNPDeviceID; Vram=[uint64]$reg[$_.Name] } } | ConvertTo-Json -Compress"#;
    let mut out = Vec::new();
    if let Some(json) = run_hidden("powershell", &["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", ps]) {
        let json = json.trim();
        let list: Vec<WmiGpu> = if json.starts_with('[') {
            serde_json::from_str(json).unwrap_or_default()
        } else {
            serde_json::from_str::<WmiGpu>(json).map(|g| vec![g]).unwrap_or_default()
        };
        for g in list {
            let name = g.name.unwrap_or_default();
            if name.is_empty() {
                continue;
            }
            let pci = g.p_n_p_device_i_d.as_deref().and_then(|p| p.to_uppercase().find("VEN_").and_then(|i| u32::from_str_radix(&p[i + 4..(i + 8).min(p.len())], 16).ok()));
            let vendor = pci.map(Vendor::from_pci).filter(|v| *v != Vendor::Other).or_else(|| g.adapter_compatibility.as_deref().map(Vendor::from_name));
            let bytes = g.vram.filter(|v| *v > 0).or(g.adapter_r_a_m.filter(|v| *v > 0));
            out.push(make(&name, vendor, bytes.map(|b| b / (1024 * 1024)), g.driver_version.as_deref().unwrap_or("")));
        }
    }
    if out.is_empty() {
        // Windows lama / PowerShell diblokir: wmic
        if let Some(t) = run_hidden("wmic", &["path", "win32_VideoController", "get", "Name,AdapterRAM,DriverVersion", "/format:csv"]) {
            for line in t.lines().skip(1) {
                let c: Vec<&str> = line.trim().split(',').collect();
                if c.len() >= 4 && !c[3].is_empty() {
                    let ram = c[1].trim().parse::<u64>().ok().filter(|v| *v > 0).map(|b| b / (1024 * 1024));
                    out.push(make(c[3], None, ram, c[2]));
                }
            }
        } else {
            errors.push("Tidak bisa membaca daftar GPU dari Windows (PowerShell/WMI tidak tersedia).".into());
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn detect_os(errors: &mut Vec<String>) -> Vec<Gpu> {
    let mut out = Vec::new();
    let lspci = std::process::Command::new("lspci").arg("-mm").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).to_string()).unwrap_or_default();
    for line in lspci.lines() {
        let l = line.to_lowercase();
        if l.contains("vga compatible") || l.contains("3d controller") || l.contains("display controller") {
            let parts: Vec<&str> = line.split('"').filter(|s| !s.trim().is_empty()).collect();
            if parts.len() >= 4 {
                let name = format!("{} {}", parts[2], parts[3]);
                out.push(make(&name, Some(Vendor::from_name(parts[2])), None, ""));
            }
        }
    }
    if out.is_empty() {
        if let Ok(rd) = std::fs::read_dir("/sys/class/drm") {
            for e in rd.flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if !n.starts_with("card") || n.contains('-') {
                    continue;
                }
                let v = std::fs::read_to_string(e.path().join("device/vendor")).ok().and_then(|s| u32::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok());
                if let Some(v) = v {
                    let vendor = Vendor::from_pci(v);
                    out.push(make(&format!("{} GPU ({})", vendor.label(), n), Some(vendor), None, ""));
                }
            }
        }
    }
    if out.is_empty() {
        errors.push("Tidak menemukan GPU lewat lspci maupun /sys/class/drm.".into());
    }
    out
}

#[cfg(not(any(windows, target_os = "linux")))]
fn detect_os(_errors: &mut Vec<String>) -> Vec<Gpu> {
    Vec::new()
}

/// Deteksi semua GPU (lambat ±0,5–2 dtk di Windows — jalankan di thread latar).
/// `renderer`/`gl_version` diisi dari konteks OpenGL aplikasi bila tersedia.
pub fn detect(renderer: &str, gl_version: &str) -> GpuReport {
    let mut errors = Vec::new();
    let mut gpus = detect_os(&mut errors);
    gpus.dedup_by(|a, b| a.name == b.name);
    // Bila OS tidak memberi daftar, pakai GPU pembuat tampilan (OpenGL)
    if gpus.is_empty() && !renderer.is_empty() {
        gpus.push(make(renderer.split('/').next().unwrap_or(renderer), None, None, ""));
    }
    GpuReport { gpus, renderer: renderer.to_string(), gl_version: gl_version.to_string(), errors }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classify_generations_and_brands() {
        let t = |n: &str| classify(Vendor::from_name(n), n, None);
        assert_eq!(t("NVIDIA GeForce RTX 4070"), Tier::HighEnd);
        assert_eq!(t("NVIDIA GeForce RTX 2060"), Tier::HighEnd);
        assert_eq!(t("NVIDIA GeForce GTX 1660 SUPER"), Tier::Discrete);
        assert_eq!(t("NVIDIA GeForce GTX 1050 Ti"), Tier::Discrete);
        assert_eq!(t("NVIDIA GeForce GTX 960"), Tier::Discrete);
        assert_eq!(t("NVIDIA GeForce GTX 750 Ti"), Tier::LegacyDiscrete);
        assert_eq!(t("NVIDIA GeForce GT 730"), Tier::LegacyDiscrete);
        assert_eq!(t("NVIDIA GeForce MX350"), Tier::Integrated);
        assert_eq!(t("AMD Radeon RX 7900 XTX"), Tier::HighEnd);
        assert_eq!(t("AMD Radeon RX 6600"), Tier::HighEnd);
        assert_eq!(t("Radeon RX 580 Series"), Tier::Discrete);
        assert_eq!(t("AMD Radeon(TM) Graphics"), Tier::Integrated);
        assert_eq!(t("AMD Radeon HD 7700 Series"), Tier::LegacyDiscrete);
        assert_eq!(t("ATI Radeon HD 5450"), Tier::LegacyDiscrete);
        assert_eq!(t("Intel(R) Arc(TM) A770 Graphics"), Tier::HighEnd);
        assert_eq!(t("Intel(R) UHD Graphics 620"), Tier::Integrated);
        assert_eq!(t("Intel(R) Iris(R) Xe Graphics"), Tier::Integrated);
        assert_eq!(t("Intel(R) HD Graphics 4000"), Tier::Integrated);
        assert_eq!(t("Microsoft Basic Display Adapter"), Tier::Software);
        assert_eq!(Vendor::from_pci(0x10de), Vendor::Nvidia);
        assert_eq!(Vendor::from_pci(0x1002), Vendor::Amd);
        assert_eq!(Vendor::from_pci(0x8086), Vendor::Intel);
    }

    #[test]
    fn detects_dual_gpu_rendering() {
        let r = GpuReport {
            gpus: vec![make("Intel(R) UHD Graphics 630", None, None, ""), make("NVIDIA GeForce RTX 3060 Laptop GPU", None, Some(6144), "")],
            renderer: "Intel(R) UHD Graphics 630".into(),
            ..Default::default()
        };
        assert_eq!(r.best().unwrap().vendor, Vendor::Nvidia);
        assert!(r.rendering_on_weaker());
        assert!(advice(&r).headline.contains("RTX 3060"));
    }
}
