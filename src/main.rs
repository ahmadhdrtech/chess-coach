// Sembunyikan jendela konsol di Windows untuk build release.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
#![allow(dead_code)]

/// Laptop dual-GPU (NVIDIA Optimus / AMD PowerXpress): minta driver memakai GPU performa tinggi
/// untuk aplikasi ini. Simbol diekspor dari exe lewat build.rs (MSVC).
#[cfg(windows)]
#[no_mangle]
#[allow(non_upper_case_globals)]
#[used]
pub static NvOptimusEnablement: u32 = 1;
#[cfg(windows)]
#[no_mangle]
#[allow(non_upper_case_globals)]
#[used]
pub static AmdPowerXpressRequestHighPerformance: u32 = 1;

mod analysis;
mod app;
mod board;
mod coach;
mod commentary;
mod content;
mod db;
mod engine;
mod explain;
mod explorer;
mod features;
mod gpu;
mod koleksi;
mod mascot;
mod movelist;
mod online;
mod openings;
mod pieces;
mod rapor;
mod render;
mod rules;
mod report;
mod theme;
mod tur;
mod ui_archive;
mod ui_board;
mod ui_drill;
mod ui_learn;
mod ui_play;
mod ui_progress;
mod ui_jalur;
mod ui_jelajah;
mod ui_koleksi;
mod ui_rapor;
mod xp;
mod ui_settings;
mod ui_stats;
mod ui_tur;

use eframe::egui;

fn setup_fonts(ctx: &egui::Context) {
    theme::setup_fonts(ctx);
}

/// Mode baris-perintah: `chess-coach --analyze partai.pgn [--user nama] [--depth 14]`
/// menganalisis semua partai dalam file dan menyimpannya ke database statistik.
fn cli_analyze(args: &[String]) -> i32 {
    let file = match args
        .iter()
        .position(|a| a == "--analyze")
        .and_then(|i| args.get(i + 1))
    {
        Some(f) => f.clone(),
        None => return 2,
    };
    let get = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let mut settings = app::Settings::load();
    // --profile <nama>: pilih (atau buat) profil pengguna
    if let Some(name) = get("--profile") {
        let i = match settings
            .profiles
            .iter()
            .position(|p| p.name.eq_ignore_ascii_case(&name))
        {
            Some(i) => i,
            None => settings.add_profile(&name),
        };
        settings.active_profile = i;
    }
    if let Some(u) = get("--user") {
        settings.profile_mut().chess_names = u;
    }
    // Simpan hanya perubahan profil; override di bawah berlaku untuk perintah ini saja.
    settings.save();
    if let Some(d) = get("--depth").and_then(|d| d.parse().ok()) {
        settings.analysis_depth = d;
    }
    if let Some(e) = get("--engine") {
        settings.engine_path = e;
    }
    let text = match std::fs::read(&file) {
        Ok(b) => String::from_utf8_lossy(&b).to_string(),
        Err(e) => {
            eprintln!("Gagal membaca {}: {}", file, e);
            return 1;
        }
    };
    let games = analysis::parse_pgn(&text);
    let mut eng = match engine::Engine::start(&settings.engine_path) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("{}", e);
            return 1;
        }
    };
    let _ = eng.set_option("Threads", &settings.threads.to_string());
    println!("Profil: {}", settings.profile().name);
    let mut db = match db::Db::open(&settings.db_path()) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Database: {}", e);
            return 1;
        }
    };
    let names = settings.usernames();
    let a_settings = settings.analysis_settings();
    for (i, g) in games.iter().enumerate() {
        let w = g.info.white.to_lowercase();
        let b = g.info.black.to_lowercase();
        let color = if names.contains(&w) {
            Some(shakmaty::Color::White)
        } else if names.contains(&b) {
            Some(shakmaty::Color::Black)
        } else {
            None
        };
        match analysis::analyse_game(&mut eng, g, color, &a_settings, |_, _| true) {
            Ok(a) => {
                let _ = db.save_game(&a);
                let errs = a
                    .moves
                    .iter()
                    .filter(|m| color.map(|c| c == m.color()).unwrap_or(true) && m.class.is_error())
                    .count();
                println!(
                    "[{}/{}] {} - {}: {} kesalahan tercatat",
                    i + 1,
                    games.len(),
                    g.info.white,
                    g.info.black,
                    errs
                );
            }
            Err(e) => eprintln!("[{}/{}] gagal: {}", i + 1, games.len(), e),
        }
    }
    0
}

/// `chess-coach --export partai.pgn hasil.pdf|hasil.docx [--user nama] [--speed 0|1|2]`
/// Review partai pertama dalam file lalu ekspor ke Word/PDF (tanpa membuka jendela).
fn cli_export(args: &[String]) -> i32 {
    let i = args.iter().position(|a| a == "--export").unwrap();
    let (Some(input), Some(output)) = (args.get(i + 1), args.get(i + 2)) else {
        eprintln!("Pakai: --export partai.pgn hasil.pdf");
        return 2;
    };
    let get = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let mut settings = app::Settings::load();
    if let Some(s) = get("--speed").and_then(|s| s.parse().ok()) {
        settings.review_speed = s;
    }
    if let Some(e) = get("--engine") {
        settings.engine_path = e;
    }
    let text = match std::fs::read(input) {
        Ok(b) => String::from_utf8_lossy(&b).to_string(),
        Err(e) => {
            eprintln!("Gagal membaca {}: {}", input, e);
            return 1;
        }
    };
    let Some(g) = analysis::parse_pgn(&text).into_iter().next() else {
        eprintln!("Tidak ada partai di {}", input);
        return 1;
    };
    let names: Vec<String> = get("--user")
        .map(|u| vec![u.to_lowercase()])
        .unwrap_or_else(|| settings.usernames());
    let color = app::detect_user_color(&g, &names, &settings.profile().name);
    let workers = if settings.review_workers == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get().saturating_sub(1).max(1))
            .unwrap_or(2)
    } else {
        settings.review_workers as usize
    };
    let t0 = std::time::Instant::now();
    // --cache file.json : pakai hasil review tersimpan bila ada (mempercepat uji tata letak)
    let cache = get("--cache");
    if let Some(a) = cache
        .as_ref()
        .and_then(|c| std::fs::read_to_string(c).ok())
        .and_then(|t| serde_json::from_str::<analysis::StoredAnalysis>(&t).ok())
        .map(|st| analysis::GameAnalysis::from_stored(st, text.clone()))
    {
        let opt = report::Options {
            standard: settings.thresholds.style_name().into(),
            focus: report::Focus::from_u8(
                get("--focus")
                    .and_then(|f| f.parse().ok())
                    .unwrap_or(settings.review_focus),
            ),
            every_move: settings.export_every_move,
        };
        return match report::export(&a, &opt, std::path::Path::new(output)) {
            Ok(()) => {
                println!("Tersimpan (dari cache): {}", output);
                0
            }
            Err(e) => {
                eprintln!("{}", e);
                1
            }
        };
    }
    let a = match analysis::analyse_game_parallel(
        &settings.engine_path,
        workers,
        settings.hash_mb,
        &g,
        color,
        &settings.analysis_settings(),
        &|_, _| true,
    ) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("Review gagal: {}", e);
            return 1;
        }
    };
    println!(
        "Review selesai dalam {:.1} dtk (akurasi Putih {:.1}, Hitam {:.1})",
        t0.elapsed().as_secs_f64(),
        a.accuracy_white,
        a.accuracy_black
    );
    if let Some(c) = &cache {
        if let Ok(t) = serde_json::to_string(&a.to_stored()) {
            let _ = std::fs::write(c, t);
        }
    }
    let opt = report::Options {
        standard: settings.thresholds.style_name().into(),
        focus: report::Focus::from_u8(
            get("--focus")
                .and_then(|f| f.parse().ok())
                .unwrap_or(settings.review_focus),
        ),
        every_move: settings.export_every_move,
    };
    match report::export(&a, &opt, std::path::Path::new(output)) {
        Ok(()) => {
            println!("Tersimpan: {}", output);
            0
        }
        Err(e) => {
            eprintln!("{}", e);
            1
        }
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--analyze") {
        std::process::exit(cli_analyze(&args));
    }
    if args.iter().any(|a| a == "--export") {
        std::process::exit(cli_export(&args));
    }
    // Catat panic ke log + tampilkan pesan, karena aplikasi jendela tidak punya konsol
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        log_startup(&format!("PANIC: {}", info));
        default_hook(info);
    }));
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Chess Coach")
        .with_inner_size([1440.0, 900.0])
        .with_min_inner_size([1024.0, 680.0]);
    if let Ok(pm) = tiny_skia::Pixmap::decode_png(include_bytes!("../assets/icon/icon256.png")) {
        let rgba: Vec<u8> = pm
            .pixels()
            .iter()
            .flat_map(|p| {
                let c = p.demultiply();
                [c.red(), c.green(), c.blue(), c.alpha()]
            })
            .collect();
        viewport = viewport.with_icon(egui::IconData {
            rgba,
            width: pm.width(),
            height: pm.height(),
        });
    }
    // Renderer: OpenGL (glow) dulu; bila gagal (mis. VM tanpa akselerasi 3D / OpenGL < 2.0),
    // jalankan ulang dengan wgpu (DirectX 12 / Vulkan, termasuk adaptor perangkat lunak WARP).
    let marker = app::data_dir().join("renderer.txt");
    let forced = std::env::var("CHESS_COACH_RENDERER").ok();
    let saved = std::fs::read_to_string(&marker).ok().map(|s| s.trim().to_string());
    let use_wgpu = matches!(forced.as_deref().or(saved.as_deref()), Some("wgpu"));
    let options = eframe::NativeOptions {
        viewport,
        renderer: if use_wgpu { eframe::Renderer::Wgpu } else { eframe::Renderer::Glow },
        ..Default::default()
    };
    let marker_c = marker.clone();
    let res = eframe::run_native(
        "Chess Coach",
        options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            if use_wgpu {
                // jendela berhasil dibuat dengan wgpu → langsung pakai wgpu di peluncuran berikutnya
                let _ = std::fs::write(&marker_c, "wgpu");
            }
            Ok(Box::new(app::App::new(cc)))
        }),
    );
    let Err(e) = &res else { return res };
    let msg = format!("{}", e);
    log_startup(&format!("Gagal memulai dengan renderer {}: {}", if use_wgpu { "wgpu" } else { "OpenGL" }, msg));
    if forced.is_none() {
        // Coba sekali lagi dengan renderer satunya, di proses baru (event loop winit tidak bisa dibuat
        // dua kali dalam satu proses). Proses anak menampilkan pesan galatnya sendiri bila ikut gagal.
        if use_wgpu {
            let _ = std::fs::remove_file(&marker);
        }
        if let Ok(exe) = std::env::current_exe() {
            if let Ok(st) = std::process::Command::new(exe)
                .args(std::env::args().skip(1))
                .env("CHESS_COACH_RENDERER", if use_wgpu { "glow" } else { "wgpu" })
                .status()
            {
                std::process::exit(st.code().unwrap_or(1));
            }
        }
    }
    let log = app::data_dir().join("startup-log.txt");
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Chess Coach tidak bisa dibuka")
        .set_description(format!(
            "Jendela grafis gagal dibuat.\n\n{}\n\nPenyebab paling umum: driver grafis tidak mendukung OpenGL 2.0 maupun DirectX 12 \
             (mis. mesin virtual tanpa akselerasi 3D). Aktifkan akselerasi 3D di pengaturan VM, atau perbarui driver grafis.\n\n\
             Catatan lengkap: {}",
            msg,
            log.display()
        ))
        .show();
    res
}

/// Catat galat saat memulai ke %APPDATA%\ChessCoach\startup-log.txt (aplikasi jendela tidak punya konsol).
fn log_startup(line: &str) {
    use std::io::Write;
    let path = app::data_dir().join("startup-log.txt");
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let _ = writeln!(f, "[{}] v{} {}", t, env!("CARGO_PKG_VERSION"), line);
    }
}
