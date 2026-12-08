//! Kerangka aplikasi: pengaturan, layanan engine (thread terpisah), job review paralel,
//! arsip partai, dan navigasi samping ala chess.com.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::Arc;
use std::thread;

use eframe::egui::{self, Color32, RichText};
use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Position};

use crate::analysis::{self, AnalysisSettings, GameAnalysis, GameInput, MoveClass, Thresholds};
use crate::commentary::Commentary;
use crate::db::{ArchiveInput, Db};
use crate::engine::{autodetect_engine, Engine, Limit, PvLine};
use crate::theme;

// ---------------------------------------------------------------------------
// Pengaturan
// ---------------------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub engine_path: String,
    /// Daftar engine UCI yang dikenal (nama, path). `engine_path` = engine yang aktif.
    pub engines: Vec<EngineEntry>,
    pub threads: u32,
    pub hash_mb: u32,
    pub analysis_depth: u32,
    pub live_depth: u32,
    pub thresholds: Thresholds,
    pub usernames: String,
    pub play_level: u32,
    pub play_movetime_ms: u64,
    pub dark_mode: bool,
    pub profiles: Vec<Profile>,
    pub active_profile: usize,
    /// Promosi otomatis ke Ratu (jika mati: muncul pilihan buah)
    pub auto_queen: bool,
    pub allow_takeback: bool,
    /// Aturan akhir partai (pengulangan, 50 langkah, materi tidak cukup)
    pub draw_rules: crate::rules::DrawRules,
    /// Kontrol waktu latihan: menit (0 = tanpa jam) + increment detik
    pub tc_minutes: f64,
    pub tc_increment: u32,
    pub premove: bool,
    /// Engine melangkah cepat (batas ms) walau partai memakai jam
    pub engine_fast: bool,
    /// Lawan memilih pembukaan bervariasi dari buku (bukan selalu langkah terbaik engine)
    pub opp_varied: bool,
    pub free_multipv: u32,
    pub free_depth: u32,
    pub show_badges: bool,
    /// 0 = Cepat, 1 = Standar, 2 = Mendalam
    pub review_speed: u8,
    /// Jumlah engine paralel untuk review
    pub review_workers: u32,
    /// Fokus momen penting & dokumen review: 0 = saya, 1 = lawan, 2 = keduanya
    pub review_focus: u8,
    /// Dokumen ekspor menyertakan diagram setiap langkah
    pub export_every_move: bool,
    /// Token Lichess (opsional) untuk Opening Explorer master
    pub lichess_token: String,
    /// Database explorer di tab Jelajah: "masters", "lichess", "player", "local"
    pub explorer_db: String,
    /// Kecepatan partai (db Lichess & pemain), dipisah koma
    pub explorer_speeds: String,
    /// Rentang rating (db Lichess), dipisah koma
    pub explorer_ratings: String,
    /// Nama pengguna Lichess untuk database pemain
    pub explorer_player: String,
    /// Warna pemain untuk database pemain: "white"/"black"
    pub explorer_color: String,
    /// Partai saya: 0 = semua, 1 = saat saya Putih, 2 = saat saya Hitam
    pub explorer_side: u8,
    /// Muat statistik otomatis setiap kali posisi berubah
    pub explorer_auto: bool,
    /// Jumlah langkah yang dijelaskan (5–20 ply)
    pub explain_plies: u32,
    /// Target harian (menu Progres)
    pub daily_drills: u32,
    pub daily_games: u32,
    pub daily_lessons: u32,
    /// 0 = hijau (seperti chess.com), 1 = coklat
    pub board_theme: u8,
}

/// Engine UCI yang terdaftar.
#[derive(Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(default)]
pub struct EngineEntry {
    pub name: String,
    pub path: String,
}

/// Profil pengguna — setiap profil punya database statistik sendiri.
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    /// Username Lichess/Chess.com (pisahkan koma) untuk deteksi warna saat impor PGN
    pub chess_names: String,
    pub db_file: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            engine_path: autodetect_engine().unwrap_or_default(),
            engines: Vec::new(),
            threads: (thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2) as u32
                / 2)
            .max(1),
            hash_mb: 128,
            analysis_depth: 14,
            live_depth: 14,
            thresholds: Thresholds::default(),
            usernames: String::new(),
            play_level: 5,
            play_movetime_ms: 600,
            dark_mode: true,
            profiles: Vec::new(),
            active_profile: 0,
            auto_queen: false,
            allow_takeback: true,
            draw_rules: Default::default(),
            tc_minutes: 10.0,
            tc_increment: 0,
            premove: true,
            engine_fast: true,
            opp_varied: true,
            free_multipv: 5,
            free_depth: 0,
            show_badges: true,
            review_speed: 1,
            review_focus: 0,
            export_every_move: true,
            review_workers: (thread::available_parallelism()
                .map(|n| n.get())
                .unwrap_or(2) as u32)
                .saturating_sub(1)
                .clamp(1, 8),
            lichess_token: String::new(),
            explorer_db: "masters".into(),
            explorer_speeds: "blitz,rapid,classical".into(),
            explorer_ratings: "1600,1800,2000,2200,2500".into(),
            explorer_player: String::new(),
            explorer_color: "white".into(),
            explorer_side: 0,
            explorer_auto: true,
            explain_plies: 10,
            daily_drills: 10,
            daily_games: 1,
            daily_lessons: 1,
            board_theme: 0,
        }
    }
}

pub fn data_dir() -> PathBuf {
    let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
    let d = base.join("ChessCoach");
    let _ = std::fs::create_dir_all(&d);
    d
}

impl Settings {
    pub fn load() -> Settings {
        let p = data_dir().join("settings.json");
        let mut s: Settings = std::fs::read_to_string(&p)
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        s.thresholds.migrate();
        if s.engine_path.is_empty() || !std::path::Path::new(&s.engine_path).exists() {
            if let Some(p) = autodetect_engine() {
                s.engine_path = p;
            }
        }
        // Engine aktif selalu tercatat di daftar
        if !s.engine_path.is_empty() && !s.engines.iter().any(|e| e.path == s.engine_path) {
            let name = std::path::Path::new(&s.engine_path)
                .file_stem()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            s.engines.insert(
                0,
                EngineEntry {
                    name,
                    path: s.engine_path.clone(),
                },
            );
        }
        s.engines
            .retain(|e| std::path::Path::new(&e.path).exists() || e.path == s.engine_path);
        // Migrasi: versi lama hanya punya satu database (coach.db) dan satu daftar nama.
        if s.profiles.is_empty() {
            s.profiles.push(Profile {
                name: "Utama".into(),
                chess_names: s.usernames.clone(),
                db_file: "coach.db".into(),
            });
        }
        if s.active_profile >= s.profiles.len() {
            s.active_profile = 0;
        }
        s
    }

    pub fn profile(&self) -> &Profile {
        &self.profiles[self.active_profile.min(self.profiles.len() - 1)]
    }

    pub fn profile_mut(&mut self) -> &mut Profile {
        let i = self.active_profile.min(self.profiles.len() - 1);
        &mut self.profiles[i]
    }

    pub fn db_path(&self) -> PathBuf {
        data_dir().join(&self.profile().db_file)
    }

    /// Tambah profil baru dengan file database unik. Mengembalikan indeksnya.
    pub fn add_profile(&mut self, name: &str) -> usize {
        let slug: String = name
            .to_lowercase()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        let mut n = 1;
        let mut file = format!("coach_{}.db", slug);
        while self.profiles.iter().any(|p| p.db_file == file) || data_dir().join(&file).exists() {
            n += 1;
            file = format!("coach_{}_{}.db", slug, n);
        }
        self.profiles.push(Profile {
            name: name.trim().to_string(),
            chess_names: String::new(),
            db_file: file,
        });
        self.profiles.len() - 1
    }
    pub fn save(&self) {
        let p = data_dir().join("settings.json");
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, t);
        }
    }
    /// Pengaturan analisis sesuai preset kecepatan review.
    pub fn analysis_settings(&self) -> AnalysisSettings {
        let (depth, ms) = match self.review_speed {
            0 => (12, 250),
            2 => (20, 3000),
            _ => (16, 800),
        };
        AnalysisSettings {
            depth,
            movetime_ms: ms,
            thresholds: self.thresholds,
        }
    }

    pub fn usernames(&self) -> Vec<String> {
        self.profile()
            .chess_names
            .split(',')
            .map(|s| s.trim().to_lowercase())
            .filter(|s| !s.is_empty())
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Layanan engine interaktif (main, analisis bebas, komentar, drill, penjelasan)
// ---------------------------------------------------------------------------

pub enum EngReq {
    Configure {
        path: String,
        threads: u32,
        hash: u32,
    },
    NewGame,
    Analyse {
        id: u64,
        fen: String,
        moves: Vec<String>,
        depth: u32,
        multipv: u32,
        turn: Color,
    },
    BestMove {
        id: u64,
        fen: String,
        moves: Vec<String>,
        limit: Limit,
        skill: u32,
        turn: Color,
    },
    /// Analisis terus-menerus (papan analisis); hasil sementara dikirim berkala.
    Stream {
        id: u64,
        fen: String,
        multipv: u32,
        max_depth: u32,
        turn: Color,
    },
    StopStream,
    /// Variasi terbaik untuk setiap kandidat langkah (searchmoves) — untuk "Bandingkan/Jelaskan"
    Explain {
        id: u64,
        fen: String,
        candidates: Vec<String>,
        depth: u32,
        turn: Color,
    },
}

pub enum EngResp {
    /// Engine siap: nama + bisa mengatur level kekuatan sendiri (Skill Level / UCI_Elo)?
    Ready(String, bool),
    Error(String),
    Analysis {
        id: u64,
        lines: Vec<PvLine>,
    },
    BestMove {
        id: u64,
        uci: Option<String>,
    },
    Stream {
        id: u64,
        lines: Vec<PvLine>,
        depth: u32,
        done: bool,
    },
    Explain {
        id: u64,
        lines: Vec<PvLine>,
    },
}

pub struct EngineService {
    tx: Sender<EngReq>,
    pub rx: Receiver<EngResp>,
    next_id: u64,
}

impl EngineService {
    pub fn start(ctx: egui::Context, settings: &Settings) -> EngineService {
        let (tx, rx_req) = mpsc::channel::<EngReq>();
        let (tx_resp, rx) = mpsc::channel::<EngResp>();
        thread::spawn(move || engine_thread(rx_req, tx_resp, ctx));
        let svc = EngineService { tx, rx, next_id: 1 };
        svc.send(EngReq::Configure {
            path: settings.engine_path.clone(),
            threads: settings.threads,
            hash: settings.hash_mb,
        });
        svc
    }
    pub fn send(&self, r: EngReq) {
        let _ = self.tx.send(r);
    }
    pub fn next_id(&mut self) -> u64 {
        self.next_id += 1;
        self.next_id
    }
    pub fn analyse(&mut self, fen: &str, depth: u32, multipv: u32, turn: Color) -> u64 {
        let id = self.next_id();
        self.send(EngReq::Analyse {
            id,
            fen: fen.to_string(),
            moves: vec![],
            depth,
            multipv,
            turn,
        });
        id
    }
    pub fn explain(&mut self, fen: &str, candidates: Vec<String>, depth: u32, turn: Color) -> u64 {
        let id = self.next_id();
        self.send(EngReq::Explain {
            id,
            fen: fen.to_string(),
            candidates,
            depth,
            turn,
        });
        id
    }
}

/// Atur kekuatan engine untuk level 0–20 (20 = penuh). Stockfish: Skill Level; engine lain:
/// UCI_LimitStrength + UCI_Elo; selain itu (mis. Lc0): batasi jumlah node per langkah.
fn apply_strength(e: &mut Engine, level: u32) {
    let level = level.min(20);
    if e.has_option("Skill Level") {
        let _ = e.set_option("Skill Level", &level.to_string());
        e.nodes_cap = None;
    } else if e.has_option("UCI_LimitStrength") && e.has_option("UCI_Elo") {
        let (lo, hi) = e.option_range("UCI_Elo").unwrap_or((1350, 2850));
        if level >= 20 {
            let _ = e.set_option("UCI_LimitStrength", "false");
        } else {
            let elo = lo + (hi - lo) * level as i64 / 20;
            let _ = e.set_option("UCI_LimitStrength", "true");
            let _ = e.set_option("UCI_Elo", &elo.to_string());
        }
        e.nodes_cap = None;
    } else {
        e.nodes_cap = if level >= 20 {
            None
        } else {
            Some(2f64.powf(level as f64 * 0.75).round().max(1.0) as u64)
        };
    }
}

fn engine_thread(rx: Receiver<EngReq>, tx: Sender<EngResp>, ctx: egui::Context) {
    let mut engine: Option<Engine> = None;
    let mut config: Option<(String, u32, u32)> = None;
    let mut skill: u32 = 20;
    let mut queue: VecDeque<EngReq> = VecDeque::new();
    // Mulai engine + uji pencarian singkat agar masalah (mis. jaringan Lc0 tidak ada) langsung terlihat.
    let start = |path: &str, threads: u32, hash: u32| -> Result<(Engine, bool), String> {
        let mut e = Engine::start(path)?;
        let _ = e.set_option("Threads", &threads.to_string());
        let _ = e.set_option("Hash", &hash.to_string());
        let can_limit = e.has_option("Skill Level")
            || (e.has_option("UCI_LimitStrength") && e.has_option("UCI_Elo"));
        e.send_ready()?;
        let fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
        match e.analyse(fen, &[], crate::engine::Limit::MoveTime(200), 1, Color::White) {
            Ok(_) => Ok((e, can_limit)),
            Err(err) => Err(format!("{} bisa dijalankan, tetapi gagal menganalisis. {}", e.name, err)),
        }
    };
    loop {
        // Ganti engine selalu didahulukan
        let req = if let Some(i) = queue.iter().rposition(|r| matches!(r, EngReq::Configure { .. })) {
            let r = queue.remove(i).unwrap();
            queue.retain(|r| !matches!(r, EngReq::Configure { .. }));
            r
        } else {
            match queue.pop_front() {
                Some(r) => r,
                None => match rx.recv() {
                    Ok(r) => r,
                    Err(_) => return,
                },
            }
        };
        // Tarik permintaan yang menumpuk; analisis lama dibuang bila ada yang lebih baru.
        while let Ok(r) = rx.try_recv() {
            queue.push_back(r);
        }
        if queue.iter().any(|r| matches!(r, EngReq::Configure { .. }))
            && !matches!(req, EngReq::Configure { .. })
        {
            continue;
        }
        if let EngReq::Analyse { .. } = req {
            if queue.iter().any(|r| matches!(r, EngReq::Analyse { .. })) {
                continue;
            }
        }
        // Engine rusak dari permintaan sebelumnya → mulai ulang dengan konfigurasi terakhir
        if engine.as_ref().map(|e| e.broken).unwrap_or(false) {
            engine = None;
            if let Some((p, t, h)) = config.clone() {
                if let Ok((e, _)) = start(&p, t, h) {
                    engine = Some(e);
                    skill = 20;
                }
            }
        }
        // Sela pencarian panjang bila pengguna mengganti engine
        let wants_switch = |rx: &Receiver<EngReq>, queue: &mut VecDeque<EngReq>| {
            while let Ok(r) = rx.try_recv() {
                queue.push_back(r);
            }
            queue.iter().any(|r| matches!(r, EngReq::Configure { .. }))
        };
        let resp = match req {
            EngReq::Configure {
                path,
                threads,
                hash,
            } => {
                engine = None;
                config = Some((path.clone(), threads, hash));
                match start(&path, threads, hash) {
                    Ok((e, can_limit)) => {
                        skill = 20;
                        let name = e.name.clone();
                        engine = Some(e);
                        EngResp::Ready(name, can_limit)
                    }
                    Err(err) => EngResp::Error(err),
                }
            }
            EngReq::NewGame => {
                if let Some(e) = engine.as_mut() {
                    let _ = e.new_game();
                }
                continue;
            }
            EngReq::Analyse {
                id,
                fen,
                moves,
                depth,
                multipv,
                turn,
            } => match engine.as_mut() {
                Some(e) => {
                    if skill != 20 {
                        apply_strength(e, 20);
                        skill = 20;
                    }
                    let fen_full = if moves.is_empty() {
                        fen
                    } else {
                        format!("{} moves {}", fen, moves.join(" "))
                    };
                    // Analisis bisa disela permintaan lain (mis. langkah engine saat jam berjalan)
                    match interruptible_analyse(e, &rx, &mut queue, &fen_full, multipv, depth, turn)
                    {
                        Ok(Some(lines)) => EngResp::Analysis { id, lines },
                        Ok(None) => continue,
                        Err(err) => EngResp::Error(err),
                    }
                }
                None => EngResp::Error("Engine belum siap. Periksa engine di Pengaturan.".into()),
            },
            EngReq::StopStream => continue,
            EngReq::Explain {
                id,
                fen,
                candidates,
                depth,
                turn,
            } => match engine.as_mut() {
                Some(e) => {
                    if skill != 20 {
                        apply_strength(e, 20);
                        skill = 20;
                    }
                    let mut lines = Vec::new();
                    let mut err = None;
                    let mut aborted = false;
                    for c in &candidates {
                        match e.analyse_searchmoves_with(&fen, std::slice::from_ref(c), depth, turn, || {
                            wants_switch(&rx, &mut queue)
                        }) {
                            Ok(Some(l)) => lines.push(l),
                            Ok(None) => {
                                aborted = true;
                                break;
                            }
                            Err(x) => {
                                err = Some(x);
                                break;
                            }
                        }
                    }
                    match err {
                        Some(x) => EngResp::Error(x),
                        None if aborted => continue,
                        None => EngResp::Explain { id, lines },
                    }
                }
                None => EngResp::Error("Engine belum siap. Periksa engine di Pengaturan.".into()),
            },
            EngReq::Stream {
                id,
                fen,
                multipv,
                max_depth,
                turn,
            } => match engine.as_mut() {
                Some(e) => {
                    if skill != 20 {
                        apply_strength(e, 20);
                        skill = 20;
                    }
                    match stream_search(
                        e, &rx, &tx, &ctx, &mut queue, id, &fen, multipv, max_depth, turn,
                    ) {
                        Ok(()) => continue,
                        Err(err) => EngResp::Error(err),
                    }
                }
                None => EngResp::Error("Engine belum siap. Periksa engine di Pengaturan.".into()),
            },
            EngReq::BestMove {
                id,
                fen,
                moves,
                limit,
                skill: s,
                turn,
            } => match engine.as_mut() {
                Some(e) => {
                    if s != skill || (s < 20 && e.nodes_cap.is_none() && !e.has_option("Skill Level")) {
                        apply_strength(e, s);
                        skill = s;
                    }
                    let r = e.analyse_with(&fen, &moves, limit, 1, turn, || wants_switch(&rx, &mut queue));
                    match r {
                        Ok(Some((lines, bm))) => EngResp::BestMove {
                            id,
                            uci: bm.or_else(|| lines.first().and_then(|l| l.pv.first().cloned())),
                        },
                        Ok(None) => EngResp::Error("Engine diganti — minta langkah ulang.".into()),
                        Err(err) => EngResp::Error(err),
                    }
                }
                None => EngResp::Error("Engine belum siap. Periksa engine di Pengaturan.".into()),
            },
        };
        let broken = engine.as_ref().map(|e| e.broken).unwrap_or(false);
        let resp = match resp {
            EngResp::Error(m) if broken => EngResp::Error(format!("{} Engine dimulai ulang otomatis.", m)),
            r => r,
        };
        if tx.send(resp).is_err() {
            return;
        }
        ctx.request_repaint();
    }
}

/// Analisis sampai kedalaman tertentu, tetapi berhenti (None) bila ada permintaan baru.
fn interruptible_analyse(
    e: &mut Engine,
    rx: &Receiver<EngReq>,
    queue: &mut VecDeque<EngReq>,
    fen: &str,
    multipv: u32,
    depth: u32,
    turn: Color,
) -> Result<Option<Vec<PvLine>>, String> {
    use std::time::Duration;
    e.start_search_pos(fen, multipv, depth)?;
    let mut lines: Vec<Option<PvLine>> = vec![None; multipv.max(1) as usize];
    let started = std::time::Instant::now();
    let mut stopped: Option<std::time::Instant> = None;
    loop {
        while let Ok(r) = rx.try_recv() {
            queue.push_back(r);
        }
        if stopped.is_none() && queue.iter().any(|r| !matches!(r, EngReq::NewGame)) {
            e.stop_search()?;
            return Ok(None);
        }
        // Engine lambat (mis. Lc0 di CPU): hentikan setelah 30 detik dan pakai hasil sejauh ini
        match stopped {
            None if started.elapsed() > Duration::from_secs(30) => {
                e.send_stop()?;
                stopped = Some(std::time::Instant::now());
            }
            Some(t) if t.elapsed() > Duration::from_secs(8) => {
                e.broken = true;
                return Err(format!("{} tidak berhenti setelah diminta.", e.name));
            }
            _ => {}
        }
        match e.poll_line(Duration::from_millis(30))? {
            Some(l) if l.starts_with("bestmove") => {
                return Ok(Some(lines.into_iter().flatten().collect()));
            }
            Some(l) if l.starts_with("info") => {
                if let Some(pv) = crate::engine::parse_info(&l, turn) {
                    let i = (pv.multipv.max(1) - 1) as usize;
                    if i < lines.len() {
                        lines[i] = Some(pv);
                    }
                }
            }
            _ => {}
        }
    }
}

/// Jalankan pencarian streaming; berhenti bila selesai atau ada permintaan baru.
#[allow(clippy::too_many_arguments)]
fn stream_search(
    e: &mut Engine,
    rx: &Receiver<EngReq>,
    tx: &Sender<EngResp>,
    ctx: &egui::Context,
    queue: &mut VecDeque<EngReq>,
    id: u64,
    fen: &str,
    multipv: u32,
    max_depth: u32,
    turn: Color,
) -> Result<(), String> {
    use std::time::{Duration, Instant};
    e.start_search(fen, multipv, max_depth)?;
    let mut lines: Vec<Option<PvLine>> = vec![None; multipv.max(1) as usize];
    let mut depth = 0u32;
    let mut changed = false;
    let mut last_emit = Instant::now();
    let collect =
        |lines: &[Option<PvLine>]| -> Vec<PvLine> { lines.iter().flatten().cloned().collect() };
    loop {
        while let Ok(r) = rx.try_recv() {
            queue.push_back(r);
        }
        if !queue.is_empty() {
            e.stop_search()?;
            return Ok(());
        }
        match e.poll_line(Duration::from_millis(40))? {
            Some(l) if l.starts_with("bestmove") => {
                let _ = tx.send(EngResp::Stream {
                    id,
                    lines: collect(&lines),
                    depth,
                    done: true,
                });
                ctx.request_repaint();
                return Ok(());
            }
            Some(l) if l.starts_with("info") => {
                if let Some(pv) = crate::engine::parse_info(&l, turn) {
                    let idx = (pv.multipv.max(1) - 1) as usize;
                    if idx < lines.len() {
                        // Satu kedalaman penuh selesai saat multipv 1 diperbarui ke depth baru
                        if idx == 0 {
                            depth = depth.max(pv.depth);
                        }
                        lines[idx] = Some(pv);
                        changed = true;
                    }
                }
            }
            _ => {}
        }
        if changed && last_emit.elapsed() > Duration::from_millis(250) {
            let _ = tx.send(EngResp::Stream {
                id,
                lines: collect(&lines),
                depth,
                done: false,
            });
            ctx.request_repaint();
            changed = false;
            last_emit = Instant::now();
        }
    }
}

// ---------------------------------------------------------------------------
// Job review (paralel, engine terpisah dari layanan interaktif)
// ---------------------------------------------------------------------------

pub enum JobMsg {
    Progress {
        game: usize,
        games: usize,
        done: usize,
        total: usize,
    },
    Done(i64, Box<GameAnalysis>),
    Error(String),
    Finished,
}

pub struct Job {
    pub rx: Receiver<JobMsg>,
    pub cancel: Arc<AtomicBool>,
    pub progress: (usize, usize, usize, usize),
    pub game_ids: Vec<i64>,
}

pub fn start_job(
    ctx: egui::Context,
    settings: &Settings,
    games: Vec<(i64, GameInput, Option<Color>)>,
) -> Job {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let c2 = cancel.clone();
    let path = settings.engine_path.clone();
    let workers = settings.review_workers.max(1) as usize;
    let hash = settings.hash_mb;
    let a_settings = settings.analysis_settings();
    let game_ids = games.iter().map(|g| g.0).collect();
    thread::spawn(move || {
        let n_games = games.len();
        for (gi, (id, g, color)) in games.into_iter().enumerate() {
            if c2.load(Ordering::Relaxed) {
                break;
            }
            let txp = tx.clone();
            let ctxp = ctx.clone();
            let c3 = c2.clone();
            let progress = move |d: usize, t: usize| {
                let _ = txp.send(JobMsg::Progress {
                    game: gi + 1,
                    games: n_games,
                    done: d,
                    total: t,
                });
                ctxp.request_repaint();
                !c3.load(Ordering::Relaxed)
            };
            match analysis::analyse_game_parallel(
                &path,
                workers,
                hash,
                &g,
                color,
                &a_settings,
                &progress,
            ) {
                Ok(a) => {
                    let _ = tx.send(JobMsg::Done(id, Box::new(a)));
                }
                Err(e) => {
                    let _ = tx.send(JobMsg::Error(format!("Partai {}: {}", gi + 1, e)));
                }
            }
            ctx.request_repaint();
        }
        let _ = tx.send(JobMsg::Finished);
        ctx.request_repaint();
    });
    Job {
        rx,
        cancel,
        progress: (0, 0, 0, 0),
        game_ids,
    }
}

// ---------------------------------------------------------------------------
// App
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Play,
    Analysis,
    Learn,
    Progress,
    Archive,
    Stats,
    /// Rapor = Progres + Statistik dalam satu halaman
    Report,
    Settings,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LiveTarget {
    Play,
    DrillCheck,
    LearnCheck,
}

pub struct App {
    pub settings: Settings,
    pub db: Option<Db>,
    pub db_error: String,
    pub tab: Tab,
    pub engine: EngineService,
    pub engine_name: String,
    /// Engine aktif bisa mengatur level kekuatan sendiri (Skill Level / UCI_Elo)
    pub engine_can_limit: bool,
    /// Pesan hasil tombol di Pengaturan → Engine
    pub engine_msg: String,
    pub engine_error: String,
    pub job: Option<Job>,
    pub job_log: Vec<String>,
    pub play: crate::ui_play::PlayState,
    pub board: crate::ui_board::BoardState,
    pub stats: crate::ui_stats::StatsState,
    pub drill: crate::ui_drill::DrillState,
    pub learn: crate::ui_learn::LearnState,
    pub archive: crate::ui_archive::ArchiveState,
    pub progress: crate::ui_progress::ProgressState,
    pub rapor: crate::ui_rapor::RaporState,
    pub koleksi: crate::ui_koleksi::KoleksiState,
    pub new_profile_name: String,
    pub show_profile_dialog: bool,
    /// Jendela "Dukung developer" (QRIS)
    pub show_support: bool,
    /// Hasil deteksi GPU (diisi thread latar saat aplikasi dibuka)
    pub gpu: Option<crate::gpu::GpuReport>,
    gpu_rx: Option<std::sync::mpsc::Receiver<crate::gpu::GpuReport>>,
    support_tex: Option<egui::TextureHandle>,
    pub last_tab: Tab,
    pub ctx: egui::Context,
    /// Respon engine yang ditujukan ke bagian tertentu dicocokkan lewat id permintaan.
    pub pending_live: Vec<(u64, LiveTarget)>,
    /// Pesan singkat di bawah layar (mis. "Disimpan ke Koleksi")
    pub toast: Option<(String, std::time::Instant)>,
    /// Ringkasan XP (diperbarui setiap kali XP bertambah atau profil berganti)
    pub xp: Option<crate::xp::Snapshot>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        let settings = Settings::load();
        theme::apply(&cc.egui_ctx, &settings);
        let (db, db_error) = match Db::open(&settings.db_path()) {
            Ok(d) => (Some(d), String::new()),
            Err(e) => (None, e),
        };
        let engine = EngineService::start(cc.egui_ctx.clone(), &settings);
        // Muat database pembukaan di latar belakang agar start cepat
        thread::spawn(|| {
            let _ = crate::openings::book();
            let _ = crate::content::content();
        });
        App {
            play: crate::ui_play::PlayState::new(&settings),
            board: Default::default(),
            stats: Default::default(),
            drill: Default::default(),
            learn: Default::default(),
            archive: Default::default(),
            progress: Default::default(),
            rapor: Default::default(),
            koleksi: Default::default(),
            settings,
            db,
            db_error,
            tab: Tab::Play,
            engine,
            engine_name: String::new(),
            engine_can_limit: true,
            engine_msg: String::new(),
            engine_error: String::new(),
            job: None,
            job_log: Vec::new(),
            new_profile_name: String::new(),
            show_profile_dialog: false,
            show_support: false,
            toast: None,
            xp: None,
            gpu: None,
            gpu_rx: None,
            support_tex: None,
            last_tab: Tab::Play,
            ctx: cc.egui_ctx.clone(),
            pending_live: Vec::new(),
        }
    }

    /// Ganti profil aktif: buka database profil itu dan muat ulang statistik/drill/arsip.
    pub fn switch_profile(&mut self, i: usize) {
        if i >= self.settings.profiles.len() {
            return;
        }
        self.settings.active_profile = i;
        self.settings.save();
        match Db::open(&self.settings.db_path()) {
            Ok(d) => {
                self.db = Some(d);
                self.db_error.clear();
            }
            Err(e) => {
                self.db = None;
                self.db_error = e;
            }
        }
        self.stats = Default::default();
        self.drill = Default::default();
        self.archive = Default::default();
        self.progress = Default::default();
        self.rapor = Default::default();
        self.koleksi = Default::default();
        self.xp = None;
        self.board.koleksi_index = None;
        self.play.koleksi = None;
        self.learn.done_loaded = false;
        self.board.game = None;
        self.job_log.clear();
    }

    /// Nama singkat engine aktif untuk label UI ("Stockfish", "Lc0", …).
    pub fn engine_short(&self) -> String {
        let n = self.engine_name.trim();
        if n.is_empty() {
            let stem = std::path::Path::new(&self.settings.engine_path)
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            let first = stem.split(['-', '_', ' ']).next().unwrap_or("").to_string();
            return if first.is_empty() { "Engine".into() } else { first };
        }
        n.split_whitespace().next().unwrap_or("Engine").to_string()
    }

    pub fn restart_engine(&mut self) {
        self.engine_name.clear();
        self.engine_error.clear();
        self.engine.send(EngReq::Configure {
            path: self.settings.engine_path.clone(),
            threads: self.settings.threads,
            hash: self.settings.hash_mb,
        });
    }

    /// Minta analisis langsung untuk sebuah posisi; hasil dikirim ke `target`.
    pub fn request_live(
        &mut self,
        pos: &Chess,
        target: LiveTarget,
        depth: u32,
        multipv: u32,
    ) -> u64 {
        self.pending_live.retain(|(_, t)| *t != target);
        let id = self
            .engine
            .analyse(&crate::features::fen_of(pos), depth, multipv, pos.turn());
        self.pending_live.push((id, target));
        id
    }

    /// Mulai sesi petunjuk bertahap: kirim permintaan engine yang dibutuhkan sesi.
    pub fn coach_start(
        engine: &mut EngineService,
        s: &mut crate::coach::CoachSession,
        pos: &Chess,
        best: Option<Vec<String>>,
        plies: usize,
        depth: u32,
    ) {
        for (fen, turn, is_best) in s.start(pos, best, plies) {
            let id = engine.explain(&fen, vec!["*".into()], depth, turn);
            s.set_req(is_best, id);
        }
    }

    /// Minta balasan lawan untuk langkah salah `m` di `pos` (untuk penjelasan "kenapa salah").
    pub fn coach_wrong(
        engine: &mut EngineService,
        s: &mut crate::coach::CoachSession,
        pos: &Chess,
        m: &shakmaty::Move,
        depth: u32,
    ) {
        let mut after = pos.clone();
        after.play_unchecked(m);
        s.wrong = None;
        s.attempts += 1;
        s.wrong_fen = crate::features::fen_of(&after);
        if after.is_game_over() {
            s.wrong = Some(crate::coach::why_wrong(pos, m, &[]));
            return;
        }
        let id = engine.explain(
            &crate::features::fen_of(&after),
            vec!["*".into()],
            depth,
            after.turn(),
        );
        s.wrong_req = Some((id, pos.clone(), m.clone()));
    }

    fn poll_engine(&mut self) {
        while let Ok(resp) = self.engine.rx.try_recv() {
            match resp {
                EngResp::Ready(name, can_limit) => {
                    self.engine_can_limit = can_limit;
                    // Daftar engine: pakai nama dari engine (mis. "Stockfish 16") bila masih nama file
                    let path = self.settings.engine_path.clone();
                    let stem = std::path::Path::new(&path)
                        .file_stem()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_default();
                    if let Some(e) = self
                        .settings
                        .engines
                        .iter_mut()
                        .find(|e| e.path == path && (e.name == stem || e.name.is_empty()))
                    {
                        if !name.is_empty() && e.name != name {
                            e.name = name.clone();
                            self.settings.save();
                        }
                    }
                    self.engine_name = name;
                    self.engine_error.clear();
                }
                EngResp::Error(e) => {
                    self.engine_error = e;
                    self.play.on_engine_error();
                    self.board.on_engine_error();
                }
                EngResp::BestMove { id, uci } => self.play.on_best_move(id, uci),
                EngResp::Stream {
                    id,
                    lines,
                    depth,
                    done,
                } => self.board.on_stream(id, lines, depth, done),
                EngResp::Explain { id, lines } => {
                    self.board.on_explain(id, &lines);
                    self.learn.on_explain(id, &lines);
                    if self.drill.coach.on_explain(id, &lines) {
                        let thr = self.settings.thresholds.inaccuracy;
                        if let Some((mid, ok)) = self.drill.after_coach(thr) {
                            self.drill_result(mid, ok);
                            self.stats.dirty = true;
                        }
                    } else if !self.board.hint.on_explain(id, &lines) {
                        self.play.coach.on_explain(id, &lines);
                    }
                }
                EngResp::Analysis { id, lines } => {
                    let target = self
                        .pending_live
                        .iter()
                        .find(|(i, _)| *i == id)
                        .map(|(_, t)| *t);
                    self.pending_live.retain(|(i, _)| *i != id);
                    match target {
                        Some(LiveTarget::Play) => self.play.on_live(id, lines),
                        Some(LiveTarget::LearnCheck) => {
                            self.learn
                                .on_check(id, lines, self.settings.thresholds.inaccuracy)
                        }
                        Some(LiveTarget::DrillCheck) => {
                            let thr = self.settings.thresholds.inaccuracy;
                            if let Some((mid, ok)) = self.drill.on_check(id, lines, thr) {
                                self.drill_result(mid, ok);
                                self.stats.dirty = true;
                            }
                        }
                        None => {}
                    }
                }
            }
        }
    }

    fn poll_job(&mut self) {
        let mut finished = false;
        let mut new_results = Vec::new();
        if let Some(job) = self.job.as_mut() {
            while let Ok(msg) = job.rx.try_recv() {
                match msg {
                    JobMsg::Progress {
                        game,
                        games,
                        done,
                        total,
                    } => job.progress = (game, games, done, total),
                    JobMsg::Done(id, a) => new_results.push((id, *a)),
                    JobMsg::Error(e) => self.job_log.push(format!("⚠ {}", e)),
                    JobMsg::Finished => finished = true,
                }
            }
        }
        for (id, a) in new_results {
            let mut saved = false;
            if let Some(db) = self.db.as_mut() {
                if let Err(e) = db.save_review(id, &a) {
                    self.job_log.push(format!("Gagal menyimpan review: {}", e));
                } else {
                    saved = true;
                }
            }
            if saved && a.user_color.is_some() {
                self.gain(15, "partai direview", &format!("review:{}", id));
            }
            let acc = match a.user_color {
                Some(Color::White) => a.accuracy_white,
                Some(Color::Black) => a.accuracy_black,
                None => (a.accuracy_white + a.accuracy_black) / 2.0,
            };
            self.job_log.push(format!(
                "✔ {} vs {} — akurasi {:.1}%, {} kesalahan serius",
                a.info.white,
                a.info.black,
                acc,
                a.moves
                    .iter()
                    .filter(|m| a.user_color.map(|c| c == m.color()).unwrap_or(true)
                        && m.class.is_serious())
                    .count()
            ));
            self.board.attach_review(id, a);
            self.stats.dirty = true;
            self.drill.dirty = true;
            self.archive.dirty = true;
            self.progress.dirty = true;
        }
        if finished {
            self.job = None;
        }
    }

    /// Mulai review untuk daftar partai di arsip.
    pub fn start_review(&mut self, ids: Vec<i64>) {
        let Some(db) = &self.db else { return };
        let names = self.settings.usernames();
        let mut list = Vec::new();
        for id in ids {
            if let Some((g, uw)) = db.game_input(id) {
                let color = uw
                    .map(|w| if w { Color::White } else { Color::Black })
                    .or_else(|| detect_user_color(&g, &names, &self.settings.profile().name));
                list.push((id, g, color));
            }
        }
        if list.is_empty() {
            return;
        }
        if let Some(j) = &self.job {
            j.cancel.store(true, Ordering::Relaxed);
        }
        self.job_log.clear();
        self.job = Some(start_job(self.ctx.clone(), &self.settings, list));
    }

    pub fn review_running_for(&self, id: i64) -> bool {
        self.job
            .as_ref()
            .map(|j| j.game_ids.contains(&id))
            .unwrap_or(false)
    }

    /// Simpan partai ke arsip (belum direview). Mengembalikan id.
    pub fn archive_game(
        &mut self,
        g: &GameInput,
        user_color: Option<Color>,
        source_url: &str,
    ) -> Option<i64> {
        self.archive_game_ex(g, user_color, source_url).map(|x| x.0)
    }

    /// Seperti `archive_game`, plus penanda apakah partai baru (false = duplikat).
    pub fn archive_game_ex(
        &mut self,
        g: &GameInput,
        user_color: Option<Color>,
        source_url: &str,
    ) -> Option<(i64, bool)> {
        let db = self.db.as_mut()?;
        let (start, positions, _) = analysis::game_positions(g).ok()?;
        let (opening, eco) = crate::openings::book()
            .identify(&positions)
            .map(|(o, _)| (o.name.clone(), o.eco.clone()))
            .unwrap_or_default();
        let tc = g
            .pgn
            .lines()
            .find_map(|l| {
                l.strip_prefix("[TimeControl \"")
                    .map(|x| x.trim_end_matches("\"]").to_string())
            })
            .unwrap_or_default();
        let a = ArchiveInput {
            info: g.info.clone(),
            pgn: g.pgn.clone(),
            start_fen: crate::features::fen_of(&start),
            user_white: user_color.map(|c| c == Color::White),
            opening,
            eco,
            time_control: tc,
            source_url: source_url.to_string(),
            ply_count: g.sans.len() as i64,
        };
        let r = db.archive_game(&a, &g.sans.join(" ")).ok()?;
        self.archive.dirty = true;
        Some(r)
    }

    /// Buka partai arsip di papan analisis (dengan review bila ada).
    pub fn open_game(&mut self, id: i64, ply: Option<usize>) {
        let Some(db) = &self.db else { return };
        let review = db.load_analysis(id);
        let Some((g, uw)) = db.game_input(id) else {
            return;
        };
        let names = self.settings.usernames();
        let color = uw
            .map(|w| if w { Color::White } else { Color::Black })
            .or_else(|| detect_user_color(&g, &names, &self.settings.profile().name));
        self.board.load_game(Some(id), &g, color, review);
        if let Some(p) = ply {
            self.board.go_to_ply(p);
        }
        self.tab = Tab::Analysis;
    }
}

/// Tentukan warna pemain dari nama (username profil atau nama profil).
pub fn detect_user_color(g: &GameInput, names: &[String], profile_name: &str) -> Option<Color> {
    let w = g.info.white.to_lowercase();
    let b = g.info.black.to_lowercase();
    let p = profile_name.to_lowercase();
    if names.iter().any(|n| *n == w) || w == p || w == "saya" {
        Some(Color::White)
    } else if names.iter().any(|n| *n == b) || b == p || b == "saya" {
        Some(Color::Black)
    } else {
        None
    }
}

pub fn class_color(c: MoveClass) -> Color32 {
    match c {
        MoveClass::Brilliant => Color32::from_rgb(27, 172, 166),
        MoveClass::Great => Color32::from_rgb(92, 139, 176),
        MoveClass::Best => Color32::from_rgb(129, 182, 76),
        MoveClass::Excellent => Color32::from_rgb(110, 175, 90),
        MoveClass::Good => Color32::from_rgb(149, 175, 138),
        MoveClass::Book => Color32::from_rgb(168, 136, 101),
        MoveClass::Inaccuracy => Color32::from_rgb(240, 194, 40),
        MoveClass::Mistake => Color32::from_rgb(232, 130, 40),
        MoveClass::Miss => Color32::from_rgb(238, 110, 85),
        MoveClass::Blunder => Color32::from_rgb(220, 50, 50),
    }
}

/// Tampilkan komentar posisi: judul singkat, chip per bagian (Posisi, Ancaman, Peluang, …),
/// lalu isi satu bagian yang dipilih — tidak menumpuk ke bawah.
pub fn show_commentary(ui: &mut egui::Ui, c: &Commentary, id: &str) {
    let p = theme::pal();
    if !c.headline.is_empty() {
        ui.label(theme::h3(&c.headline));
        ui.add_space(6.0);
    }
    if c.sections.is_empty() {
        return;
    }
    let key = egui::Id::new(("commentary_sel", id));
    let mut sel: usize = ui.data(|d| d.get_temp(key)).unwrap_or(0);
    let meta = |t: &str| -> (&'static str, Color32, bool) {
        match t {
            "Evaluasi" => ("Posisi", p.info, false),
            "Ancaman lawan" => ("Ancaman", p.danger, true),
            "Peluang" => ("Peluang", p.accent, true),
            "Keuntungan & kelemahan" => ("Plus / minus", p.warn, false),
            "Strategi yang disarankan" => ("Strategi", p.accent_hi, false),
            _ => ("Lainnya", p.dim, false),
        }
    };
    let real = |items: &[String]| {
        items
            .iter()
            .filter(|i| {
                let l = i.to_lowercase();
                !(l.starts_with("tidak ada") || l.starts_with("belum ada") || l.contains("tidak ada ancaman"))
            })
            .count()
    };
    sel = sel.min(c.sections.len() - 1);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
        for (i, s) in c.sections.iter().enumerate() {
            let (label, color, count) = meta(&s.title);
            let badge = count.then(|| (real(&s.items), color));
            if theme::chip(ui, label, sel == i, badge).clicked() {
                sel = i;
            }
        }
    });
    ui.data_mut(|d| d.insert_temp(key, sel));
    ui.add_space(6.0);
    if let Some(s) = c.sections.get(sel) {
        let (_, color, _) = meta(&s.title);
        theme::callout(ui, color, |ui| {
            ui.label(theme::caps(&s.title).color(color));
            for item in &s.items {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new("•").color(color));
                    ui.label(item);
                });
            }
        });
    }
}

/// Bar horizontal sederhana dengan label.
pub fn hbar(
    ui: &mut egui::Ui,
    label: &str,
    value: f64,
    max: f64,
    color: Color32,
    suffix: &str,
) -> egui::Response {
    let w = ui.available_width();
    let lw = (w * 0.40).min(200.0);
    let sw = 92.0;
    let bw = (w - lw - sw - 16.0).max(40.0);
    ui.horizontal(|ui| {
        ui.set_height(22.0);
        theme::cell(ui, lw, RichText::new(label).size(13.0));
        let (rect, _) = ui.allocate_exact_size(egui::vec2(bw, 10.0), egui::Sense::hover());
        let p = ui.painter();
        p.rect_filled(rect, 5.0, theme::pal().sunken);
        let frac = if max > 0.0 { (value / max).clamp(0.0, 1.0) } else { 0.0 } as f32;
        let mut r = rect;
        r.set_width((rect.width() * frac).max(if frac > 0.0 { 6.0 } else { 0.0 }));
        p.rect_filled(r, 5.0, color);
        theme::cell(ui, sw, theme::small(suffix));
    })
    .response
}

/// Tanggal hari ini (YYYY.MM.DD) tanpa dependensi tambahan.
pub fn today() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
        + 7 * 3600; // WIB
    let days = secs.div_euclid(86_400);
    // civil_from_days (Howard Hinnant)
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{:04}.{:02}.{:02}", y, m, d)
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        // Deteksi GPU sekali di latar belakang (OpenGL renderer + daftar GPU dari OS)
        if self.gpu.is_none() && self.gpu_rx.is_none() {
            let (renderer, version) = match frame.gl() {
                Some(gl) => {
                    use eframe::glow::HasContext;
                    unsafe { (gl.get_parameter_string(eframe::glow::RENDERER), gl.get_parameter_string(eframe::glow::VERSION)) }
                }
                None => match frame.wgpu_render_state() {
                    // renderer cadangan (wgpu): ambil nama adaptor dari wgpu
                    Some(rs) => {
                        let info = rs.adapter.get_info();
                        (info.name.clone(), format!("{:?} {}", info.backend, info.driver_info))
                    }
                    None => (String::new(), String::new()),
                },
            };
            self.start_gpu_detect(renderer, version, ctx);
        }
        if let Some(rx) = &self.gpu_rx {
            if let Ok(r) = rx.try_recv() {
                self.gpu = Some(r);
                self.gpu_rx = None;
            }
        }
        self.poll_engine();
        self.poll_job();

        egui::SidePanel::left("nav")
            .exact_width(theme::nav_width(ctx))
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::pal().nav)
                    .stroke(egui::Stroke::new(1.0_f32, theme::pal().border))
                    .inner_margin(egui::Margin::symmetric(10, 14)),
            )
            .show(ctx, |ui| self.nav(ui));

        if self.show_support {
            self.support_dialog(ctx);
        }
        if self.show_profile_dialog {
            self.profile_dialog(ctx);
        }

        // Hentikan analisis streaming saat meninggalkan papan analisis
        if self.last_tab == Tab::Analysis && self.tab != Tab::Analysis {
            self.engine.send(EngReq::StopStream);
            self.board.stream_id = None;
            self.board.stream_key.clear();
        }
        self.last_tab = self.tab;

        if !self.db_error.is_empty() {
            egui::TopBottomPanel::bottom("dberr").show(ctx, |ui| {
                ui.colored_label(
                    Color32::RED,
                    format!("Database tidak bisa dibuka: {}", self.db_error),
                );
            });
        }

        // Progres & Statistik kini bagian dari Rapor
        match self.tab {
            Tab::Progress => {
                self.rapor.view = 1;
                self.tab = Tab::Report;
            }
            Tab::Stats => {
                self.rapor.view = 2;
                self.tab = Tab::Report;
            }
            _ => {}
        }
        match self.tab {
            Tab::Play => self.ui_play(ctx),
            Tab::Analysis => self.ui_board(ctx),
            Tab::Learn => self.ui_learn(ctx),
            Tab::Archive => self.ui_archive(ctx),
            Tab::Stats => self.ui_stats(ctx),
            Tab::Progress => self.ui_progress(ctx),
            Tab::Report => self.ui_rapor(ctx),
            Tab::Settings => self.ui_settings(ctx),
        }
        self.show_toast(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.settings.save();
        if let Some(j) = &self.job {
            j.cancel.store(true, Ordering::Relaxed);
        }
    }
}

impl App {
    /// Beri XP untuk bukti belajar (dengan kunci anti-ganda), lalu beri tahu pengguna.
    pub fn gain(&mut self, amount: i64, reason: &str, key: &str) {
        let Some(db) = self.db.as_ref() else { return };
        let before = crate::xp::snapshot(db);
        let got = crate::xp::award(db, amount, reason, key);
        if got <= 0 {
            return;
        }
        let after = crate::xp::snapshot(db);
        self.xp = Some(after);
        let msg = if after.progress.promotions > before.progress.promotions {
            format!("+{} XP · {} — Bidu PROMOSI! Siklus baru dimulai.", got, reason)
        } else if after.progress.rank > before.progress.rank {
            format!("+{} XP · {} — Bidu maju ke baris {}!", got, reason, after.progress.rank)
        } else if before.today < crate::xp::DAILY_GOAL && after.today >= crate::xp::DAILY_GOAL {
            format!("+{} XP · {} — target hari ini tercapai (streak {} hari)", got, reason, after.streak)
        } else {
            format!("+{} XP · {}", got, reason)
        };
        self.notify(msg);
    }

    /// Catat hasil drill + XP bila benar tanpa bantuan.
    pub fn drill_result(&mut self, mid: i64, ok: bool) {
        if let Some(db) = &self.db {
            let _ = db.record_drill(mid, ok);
        }
        if ok {
            let day = crate::koleksi::today();
            self.gain(12, "kesalahan lama diperbaiki", &format!("drill:{}:{}", mid, day));
        }
    }

    /// Tampilkan pesan singkat di bawah layar selama ±3 detik.
    pub fn notify(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), std::time::Instant::now()));
        self.ctx.request_repaint();
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some((msg, t)) = self.toast.clone() else { return };
        let life = std::time::Duration::from_millis(3200);
        if t.elapsed() > life {
            self.toast = None;
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
        let p = theme::pal();
        egui::Area::new(egui::Id::new("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -28.0))
            .order(egui::Order::Foreground)
            .interactable(false)
            .show(ctx, |ui| {
                egui::Frame::new()
                    .fill(p.card)
                    .stroke(egui::Stroke::new(1.0_f32, p.accent))
                    .corner_radius(10.0)
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(theme::medium(msg).color(p.text));
                    });
            });
    }

    /// Kartu kemajuan di navigasi: Bidu di papan (baris 2→8), XP hari ini, streak.
    fn nav_progress(&mut self, ui: &mut egui::Ui, compact: bool) {
        if self.xp.is_none() {
            self.xp = self.db.as_ref().map(crate::xp::snapshot);
        }
        let Some(x) = self.xp else { return };
        let p = theme::pal();
        let mood = if x.today >= crate::xp::DAILY_GOAL {
            crate::mascot::Mood::Bangga
        } else if x.today > 0 {
            crate::mascot::Mood::Senang
        } else {
            crate::mascot::Mood::Bertekad
        };
        let tip = format!(
            "Bidu di baris {} dari 8 · {} XP total{}\nHari ini {} / {} XP · streak {} hari\nXP hanya dari bukti belajar: pelajaran, drill kesalahan, review partai, titik latihan.",
            x.progress.rank,
            x.total,
            if x.progress.promotions > 0 { format!(" · {}× promosi", x.progress.promotions) } else { String::new() },
            x.today,
            crate::xp::DAILY_GOAL,
            x.streak
        );
        if compact {
            crate::mascot::show(ui, crate::mascot::Who::Bidu, mood, 40.0).on_hover_text(tip);
            return;
        }
        let r = egui::Frame::new()
            .fill(p.card)
            .stroke(egui::Stroke::new(1.0_f32, p.border))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    crate::mascot::show(ui, crate::mascot::Who::Bidu, mood, 34.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(theme::bold(format!("Baris {} dari 8", x.progress.rank)));
                        ui.label(theme::small(format!("{} XP · streak {} hari", x.total, x.streak)).size(11.0));
                    });
                });
                ui.add_space(4.0);
                // Papan kecil: petak 2..8, petak saat ini terisi sebagian
                let w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 7.0), egui::Sense::hover());
                let cell = (rect.width() - 6.0 * 3.0) / 7.0;
                for i in 0..7u8 {
                    let r0 = egui::Rect::from_min_size(egui::pos2(rect.left() + i as f32 * (cell + 3.0), rect.top()), egui::vec2(cell, 7.0));
                    let rank = i + 2;
                    ui.painter().rect_filled(r0, 2.0, p.sunken);
                    if rank < x.progress.rank {
                        ui.painter().rect_filled(r0, 2.0, p.accent);
                    } else if rank == x.progress.rank {
                        let mut f = r0;
                        f.set_width(cell * (x.progress.into as f32 / x.progress.need.max(1) as f32).clamp(0.08, 1.0));
                        ui.painter().rect_filled(f, 2.0, p.warn);
                    }
                }
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label(theme::small("Hari ini").size(11.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let col = if x.today >= crate::xp::DAILY_GOAL { p.accent } else { p.dim };
                        ui.label(theme::small(format!("{} / {} XP", x.today, crate::xp::DAILY_GOAL)).size(11.0).color(col));
                    });
                });
            })
            .response;
        r.on_hover_text(tip);
    }

    fn nav(&mut self, ui: &mut egui::Ui) {
        let compact = theme::nav_compact(ui.ctx());
        let p = theme::pal();
        // Logo + nama aplikasi
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
            ui.painter().rect_filled(r, 9.0, p.accent);
            crate::board::draw_piece(ui.painter(), r.center(), 30.0, Color::White, shakmaty::Role::Knight);
            if !compact {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(theme::h2("Chess Coach"));
                    ui.label(theme::small(format!("v{}", env!("CARGO_PKG_VERSION"))).size(11.0));
                });
            }
        });
        ui.add_space(10.0);
        {
            let dark = self.settings.dark_mode;
            let mut mode = dark;
            if compact {
                let icon = if dark { "☀" } else { "🌙" };
                if theme::icon_button(ui, icon, "Ganti tema terang/gelap", 32.0).clicked() {
                    mode = !dark;
                }
            } else {
                theme::seg(ui, &mut mode, &[(true, "🌙  Gelap"), (false, "☀  Terang")]);
            }
            if mode != dark {
                self.settings.dark_mode = mode;
                theme::apply(ui.ctx(), &self.settings);
                self.settings.save();
            }
        }
        ui.add_space(10.0);
        self.nav_progress(ui, compact);
        ui.add_space(10.0);
        if !compact {
            ui.label(theme::caps("Menu"));
            ui.add_space(2.0);
        }
        let (_, due) = self.db.as_ref().map(|d| d.drill_counts()).unwrap_or((0, 0));
        let items: [(Tab, &str, &str, Option<usize>); 6] = [
            (Tab::Play, "♟", "Main", None),
            (Tab::Analysis, "🔍", "Analisis", None),
            (Tab::Learn, "🎓", "Belajar", Some(due.max(0) as usize)),
            (Tab::Report, "📈", "Rapor", None),
            (Tab::Archive, "📁", "Arsip", None),
            (Tab::Settings, "⚙", "Pengaturan", None),
        ];
        ui.spacing_mut().item_spacing.y = 3.0;
        for (t, icon, label, badge) in items {
            if theme::nav_item(ui, icon, label, badge, self.tab == t, compact).clicked() {
                self.tab = t;
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            // Status engine
            let (dot, txt, tip) = if !self.engine_error.is_empty() {
                (p.danger, "Engine bermasalah".to_string(), self.engine_error.clone())
            } else if self.engine_name.is_empty() {
                (p.warn, "Menghubungkan engine…".to_string(), String::new())
            } else {
                (p.accent, self.engine_name.clone(), "Engine aktif".to_string())
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(egui::vec2(8.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, dot);
                if !compact {
                    ui.add(egui::Label::new(theme::small(txt).size(11.5)).truncate());
                }
            })
            .response
            .on_hover_text(tip);
            if let Some(j) = &self.job {
                let (g, gs, d, t) = j.progress;
                let frac = if t > 0 { d as f32 / t as f32 } else { 0.0 };
                if !compact {
                    ui.label(theme::small(format!("Review {}/{}", g.max(1), gs.max(1))).size(11.5));
                }
                theme::progress(ui, frac, ui.available_width(), p.accent);
            }
            ui.add_space(2.0);
            // Profil
            let mut switch_to = None;
            let name = self.settings.profile().name.clone();
            let initial: String = name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_else(|| "?".into());
            egui::ComboBox::from_id_salt("profile_pick")
                .width(ui.available_width())
                .selected_text(if compact { initial } else { format!("👤  {}", name) })
                .show_ui(ui, |ui| {
                    for (i, pr) in self.settings.profiles.iter().enumerate() {
                        if ui
                            .selectable_label(i == self.settings.active_profile, &pr.name)
                            .clicked()
                        {
                            switch_to = Some(i);
                        }
                    }
                    ui.separator();
                    if ui.button("+ Tambah pengguna…").clicked() {
                        self.show_profile_dialog = true;
                        self.new_profile_name.clear();
                    }
                });
            if let Some(i) = switch_to {
                if i != self.settings.active_profile {
                    self.switch_profile(i);
                }
            }
            if !compact {
                ui.label(theme::caps("Pengguna"));
            }
            ui.add_space(6.0);
            // Dukungan
            let label = if compact { "♥" } else { "♥  Dukung developer" };
            if ui
                .add(
                    egui::Button::new(theme::medium(label).size(13.0).color(p.danger))
                        .min_size(egui::vec2(ui.available_width(), 32.0))
                        .fill(p.danger_soft)
                        .corner_radius(8.0),
                )
                .on_hover_text("Chess Coach gratis & open source. Dukungan lewat QRIS membantu pengembangan.")
                .clicked()
            {
                self.show_support = true;
            }
        });
    }

    /// Jalankan deteksi GPU di thread latar.
    pub fn start_gpu_detect(&mut self, renderer: String, version: String, ctx: &egui::Context) {
        let (tx, rx) = std::sync::mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(crate::gpu::detect(&renderer, &version));
            ctx.request_repaint();
        });
        self.gpu_rx = Some(rx);
    }

    /// Jendela QRIS untuk mendukung pengembang.
    fn support_dialog(&mut self, ctx: &egui::Context) {
        if self.support_tex.is_none() {
            if let Some(pm) = tiny_skia::Pixmap::decode_png(include_bytes!("../assets/support/qris.png"))
                .ok()
                .map(|q| crate::render::support_card_img(&q))
            {
                let mut rgba = Vec::with_capacity(pm.data().len());
                for p in pm.pixels() {
                    let c = p.demultiply();
                    rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
                }
                let img = egui::ColorImage::from_rgba_unmultiplied(
                    [pm.width() as usize, pm.height() as usize],
                    &rgba,
                );
                self.support_tex =
                    Some(ctx.load_texture("qris", img, egui::TextureOptions::LINEAR));
            }
        }
        let mut open = true;
        egui::Window::new(theme::h2("Dukung developer"))
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .show(ctx, |ui| {
                ui.set_max_width(400.0);
                ui.label(theme::sub("Chess Coach gratis dan open source (GPL-3.0). Kalau aplikasi ini membantu latihanmu, kamu bisa mendukung pengembangannya lewat QRIS. Nominal bebas, sepenuhnya sukarela."));
                ui.add_space(6.0);
                if let Some(t) = &self.support_tex {
                    let size = t.size_vec2();
                    let max_h = (ctx.screen_rect().height() - 240.0).max(300.0);
                    let w = 400.0_f32.min(max_h * size.x / size.y);
                    ui.vertical_centered(|ui| {
                        ui.add(egui::Image::new((t.id(), egui::vec2(w, w * size.y / size.x))));
                    });
                }
                ui.add_space(4.0);
                ui.label(RichText::new("QRIS a.n. AhmadHdr Solutions · NMID ID1026498810690").small().weak());
                ui.hyperlink_to("Kode sumber di GitHub", "https://github.com/ahmadhdrtech/chess-coach");
            });
        if !open {
            self.show_support = false;
        }
    }

    fn profile_dialog(&mut self, ctx: &egui::Context) {
        let mut open = true;
        let mut create = false;
        egui::Window::new("Tambah pengguna")
            .collapsible(false)
            .resizable(false)
            .open(&mut open)
            .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 80.0))
            .show(ctx, |ui| {
                ui.label("Setiap pengguna punya arsip partai, statistik, dan drill sendiri.");
                ui.horizontal(|ui| {
                    ui.label("Nama:");
                    let r = ui.text_edit_singleline(&mut self.new_profile_name);
                    if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                        create = true;
                    }
                });
                if ui
                    .add_enabled(
                        !self.new_profile_name.trim().is_empty(),
                        egui::Button::new("Buat & pakai"),
                    )
                    .clicked()
                {
                    create = true;
                }
            });
        if create && !self.new_profile_name.trim().is_empty() {
            let name = self.new_profile_name.clone();
            let i = self.settings.add_profile(&name);
            self.switch_profile(i);
            self.show_profile_dialog = false;
        } else if !open {
            self.show_profile_dialog = false;
        }
    }
}

#[cfg(all(test, unix))]
mod engine_service_tests {
    //! Engine "nakal" tiruan (skrip Python) untuk memastikan layanan engine pulih:
    //! Lc0 tanpa file jaringan, engine yang macet saat memuat, lalu kembali ke Stockfish.
    use super::*;
    use std::time::{Duration, Instant};

    fn fake(name: &str, body: &str) -> Option<String> {
        if std::process::Command::new("python3").arg("--version").output().is_err() {
            return None;
        }
        let dir = std::env::temp_dir().join("cc_fake_engines");
        std::fs::create_dir_all(&dir).ok()?;
        let p = dir.join(name);
        let src = format!(
            "#!/usr/bin/env python3\nimport sys, time\ndef out(s):\n    sys.stdout.write(s+'\\n'); sys.stdout.flush()\nfor line in sys.stdin:\n    c = line.strip()\n    if c == 'uci':\n        out('id name {name}'); out('option name Threads type spin default 2 min 1 max 128'); out('uciok')\n    elif c == 'isready':\n        out('readyok')\n    elif c == 'quit':\n        break\n{body}\n"
        );
        std::fs::write(&p, src).ok()?;
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).ok()?;
        Some(p.to_string_lossy().to_string())
    }

    fn wait(rx: &Receiver<EngResp>, secs: u64) -> EngResp {
        rx.recv_timeout(Duration::from_secs(secs)).expect("tidak ada jawaban dari layanan engine")
    }

    #[test]
    fn recovers_from_broken_engines() {
        let Some(sf) = crate::engine::autodetect_engine() else { return };
        let Some(no_net) = fake(
            "fake_lc0_nonet",
            "    elif c.startswith('go'):\n        sys.stderr.write('Found no network file\\n'); sys.stderr.flush()\n        out('error Network weights file not found.')",
        ) else {
            return;
        };
        let Some(hang) = fake(
            "fake_hang",
            "    elif c.startswith('go'):\n        time.sleep(40)\n        out('bestmove e2e4')",
        ) else {
            return;
        };
        let (tx, rx_req) = mpsc::channel();
        let (tx_resp, rx) = mpsc::channel();
        let ctx = egui::Context::default();
        thread::spawn(move || engine_thread(rx_req, tx_resp, ctx));
        let cfg = |p: &str| EngReq::Configure { path: p.to_string(), threads: 1, hash: 16 };

        // 1. Lc0 tanpa jaringan: galat jelas, tidak menggantung
        let t = Instant::now();
        tx.send(cfg(&no_net)).unwrap();
        match wait(&rx, 30) {
            EngResp::Error(m) => assert!(m.contains("weights") || m.contains("network"), "{}", m),
            _ => panic!("harus galat"),
        }
        assert!(t.elapsed() < Duration::from_secs(10));

        // 2. Engine macet: dihentikan setelah batas waktu, layanan tetap hidup
        tx.send(cfg(&hang)).unwrap();
        assert!(matches!(wait(&rx, 30), EngResp::Error(_)));

        // 3. Kembali ke Stockfish tanpa menutup aplikasi
        tx.send(cfg(&sf)).unwrap();
        assert!(matches!(wait(&rx, 30), EngResp::Ready(_, true)));
        let fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1".to_string();
        tx.send(EngReq::BestMove { id: 1, fen: fen.clone(), moves: vec![], limit: crate::engine::Limit::MoveTime(200), skill: 5, turn: Color::White }).unwrap();
        assert!(matches!(wait(&rx, 20), EngResp::BestMove { id: 1, uci: Some(_) }));

        // 4. Ganti engine saat engine sedang berpikir lama: langsung disela
        tx.send(EngReq::BestMove { id: 2, fen, moves: vec![], limit: crate::engine::Limit::MoveTime(60_000), skill: 20, turn: Color::White }).unwrap();
        std::thread::sleep(Duration::from_millis(500));
        let t = Instant::now();
        tx.send(cfg(&sf)).unwrap();
        let mut got_ready = false;
        for _ in 0..3 {
            if let EngResp::Ready(..) = wait(&rx, 20) {
                got_ready = true;
                break;
            }
        }
        assert!(got_ready && t.elapsed() < Duration::from_secs(10), "ganti engine harus segera");
    }
}
