//! Klien UCI sederhana untuk Stockfish (atau engine UCI lain).
//! Engine dijalankan sebagai proses terpisah; komunikasi lewat stdin/stdout.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

use shakmaty::Color;

/// Nilai mat dinyatakan sebagai centipawn sangat besar untuk posisi terminal.
pub const MATE_CP: i32 = 100_000;

/// Skor dari sudut pandang PUTIH (sudah dinormalisasi).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Score {
    Cp(i32),
    /// Mat dalam n langkah. n > 0: Putih yang memberi mat; n < 0: Hitam yang memberi mat.
    Mate(i32),
}

impl Score {
    pub fn negate(self) -> Score {
        match self {
            Score::Cp(c) => Score::Cp(-c),
            Score::Mate(m) => Score::Mate(-m),
        }
    }

    /// Skor dari sudut pandang warna `c`.
    pub fn for_color(self, c: Color) -> Score {
        if c == Color::White {
            self
        } else {
            self.negate()
        }
    }

    /// Centipawn (mat dipetakan ke ±MATE_CP dikurangi jarak mat).
    pub fn cp(self) -> i32 {
        match self {
            Score::Cp(c) => c,
            Score::Mate(m) if m > 0 => MATE_CP - m,
            Score::Mate(m) if m < 0 => -MATE_CP - m,
            Score::Mate(_) => 0,
        }
    }

    /// Apakah skor ini mat untuk warna `c` (c yang memberi mat).
    pub fn is_mate_for(self, c: Color) -> bool {
        match self.for_color(c) {
            Score::Mate(m) => m > 0,
            Score::Cp(cp) => cp >= MATE_CP,
        }
    }

    pub fn mate_distance(self) -> Option<i32> {
        match self {
            Score::Mate(m) => Some(m.abs()),
            _ => None,
        }
    }

    /// Teks ringkas, mis. "+1.25", "-0.40", "M3", "-M2", "#".
    pub fn display(self) -> String {
        match self {
            Score::Cp(c) if c >= MATE_CP => "1-0 (#)".to_string(),
            Score::Cp(c) if c <= -MATE_CP => "0-1 (#)".to_string(),
            Score::Cp(c) => format!("{:+.2}", c as f64 / 100.0),
            Score::Mate(m) if m > 0 => format!("M{}", m),
            Score::Mate(m) => format!("-M{}", -m),
        }
    }
}

/// Satu baris variasi utama dari engine.
#[derive(Clone, Debug)]
pub struct PvLine {
    /// Skor dari sudut pandang Putih.
    pub score: Score,
    /// Langkah dalam notasi UCI (mis. "e2e4").
    pub pv: Vec<String>,
    pub depth: u32,
    pub multipv: u32,
}

/// Batas pencarian.
#[derive(Clone, Copy, Debug)]
pub enum Limit {
    Depth(u32),
    MoveTime(u64),
    /// Kedalaman maksimum dengan batas waktu (mana yang tercapai lebih dulu)
    DepthTime(u32, u64),
    /// Waktu sisa & increment (ms) — engine mengatur waktunya sendiri seperti partai nyata.
    Clock {
        wtime: u64,
        btime: u64,
        winc: u64,
        binc: u64,
    },
}

impl Limit {
    fn go(self) -> String {
        match self {
            Limit::Depth(d) => format!("go depth {}", d),
            Limit::MoveTime(ms) => format!("go movetime {}", ms),
            Limit::DepthTime(d, ms) => format!("go depth {} movetime {}", d, ms),
            Limit::Clock {
                wtime,
                btime,
                winc,
                binc,
            } => format!(
                "go wtime {} btime {} winc {} binc {}",
                wtime.max(50),
                btime.max(50),
                winc,
                binc
            ),
        }
    }
}

pub struct Engine {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    pub name: String,
    multipv: u32,
}

impl Engine {
    pub fn start(path: &str) -> Result<Engine, String> {
        if path.trim().is_empty() {
            return Err("Path engine belum diisi (menu Pengaturan).".into());
        }
        let mut cmd = Command::new(path);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        if let Some(dir) = std::path::Path::new(path).parent() {
            if dir.is_dir() {
                cmd.current_dir(dir);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // CREATE_NO_WINDOW: jangan munculkan jendela konsol untuk engine.
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| format!("Gagal menjalankan engine '{}': {}", path, e))?;
        let stdin = child.stdin.take().ok_or("stdin engine tidak tersedia")?;
        let stdout = child.stdout.take().ok_or("stdout engine tidak tersedia")?;
        let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            for line in reader.lines() {
                match line {
                    Ok(l) => {
                        if tx.send(l).is_err() {
                            break;
                        }
                    }
                    Err(_) => break,
                }
            }
        });
        let mut eng = Engine {
            child,
            stdin,
            rx,
            name: String::from("UCI engine"),
            multipv: 1,
        };
        eng.send("uci")?;
        let lines = eng.wait_for("uciok", Duration::from_secs(15))?;
        for l in &lines {
            if let Some(n) = l.strip_prefix("id name ") {
                eng.name = n.trim().to_string();
            }
        }
        eng.ready()?;
        Ok(eng)
    }

    fn send(&mut self, cmd: &str) -> Result<(), String> {
        writeln!(self.stdin, "{}", cmd).map_err(|e| format!("Engine tidak merespons: {}", e))?;
        self.stdin
            .flush()
            .map_err(|e| format!("Engine tidak merespons: {}", e))
    }

    fn wait_for(&mut self, prefix: &str, timeout: Duration) -> Result<Vec<String>, String> {
        let deadline = Instant::now() + timeout;
        let mut lines = Vec::new();
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(format!("Timeout menunggu '{}' dari engine", prefix));
            }
            match self.rx.recv_timeout(deadline - now) {
                Ok(l) => {
                    let done = l.starts_with(prefix);
                    lines.push(l);
                    if done {
                        return Ok(lines);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    return Err(format!("Timeout menunggu '{}' dari engine", prefix))
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Engine berhenti tiba-tiba".into())
                }
            }
        }
    }

    pub fn ready(&mut self) -> Result<(), String> {
        self.send("isready")?;
        self.wait_for("readyok", Duration::from_secs(30))
            .map(|_| ())
    }

    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), String> {
        self.send(&format!("setoption name {} value {}", name, value))
    }

    pub fn new_game(&mut self) -> Result<(), String> {
        self.send("ucinewgame")?;
        self.ready()
    }

    /// Menganalisis posisi `fen` (+ langkah tambahan UCI) dan mengembalikan baris-baris PV
    /// (diurutkan berdasarkan multipv) serta bestmove.
    pub fn analyse(
        &mut self,
        fen: &str,
        moves: &[String],
        limit: Limit,
        multipv: u32,
        turn_after: Color,
    ) -> Result<(Vec<PvLine>, Option<String>), String> {
        let multipv = multipv.max(1);
        if multipv != self.multipv {
            self.set_option("MultiPV", &multipv.to_string())?;
            self.multipv = multipv;
        }
        let pos_cmd = if moves.is_empty() {
            format!("position fen {}", fen)
        } else {
            format!("position fen {} moves {}", fen, moves.join(" "))
        };
        self.send(&pos_cmd)?;
        self.send(&limit.go())?;
        let timeout = match limit {
            Limit::Depth(_) => Duration::from_secs(300),
            Limit::MoveTime(ms) => Duration::from_millis(ms + 20_000),
            Limit::DepthTime(_, ms) => Duration::from_millis(ms + 30_000),
            Limit::Clock { wtime, btime, .. } => Duration::from_millis(wtime.max(btime) + 20_000),
        };
        let lines = self.wait_for("bestmove", timeout)?;
        let mut best: Vec<Option<PvLine>> = vec![None; multipv as usize];
        let mut bestmove = None;
        for l in &lines {
            if let Some(rest) = l.strip_prefix("bestmove") {
                let bm = rest.split_whitespace().next().unwrap_or("");
                if !bm.is_empty() && bm != "(none)" {
                    bestmove = Some(bm.to_string());
                }
            } else if l.starts_with("info") {
                if let Some(pv) = parse_info(l, turn_after) {
                    let idx = (pv.multipv.max(1) - 1) as usize;
                    if idx < best.len() {
                        best[idx] = Some(pv);
                    }
                }
            }
        }
        Ok((best.into_iter().flatten().collect(), bestmove))
    }
}

impl Engine {
    /// Mulai pencarian tanpa menunggu hasil (untuk analisis streaming).
    pub fn start_search(&mut self, fen: &str, multipv: u32, max_depth: u32) -> Result<(), String> {
        let multipv = multipv.max(1);
        if multipv != self.multipv {
            self.set_option("MultiPV", &multipv.to_string())?;
            self.multipv = multipv;
        }
        self.send(&format!("position fen {}", fen))?;
        if max_depth == 0 {
            self.send("go infinite")
        } else {
            self.send(&format!("go depth {}", max_depth))
        }
    }

    /// Seperti start_search, tetapi `pos` boleh berisi "fen ... moves ...".
    pub fn start_search_pos(&mut self, pos: &str, multipv: u32, depth: u32) -> Result<(), String> {
        let multipv = multipv.max(1);
        if multipv != self.multipv {
            self.set_option("MultiPV", &multipv.to_string())?;
            self.multipv = multipv;
        }
        self.send(&format!("position fen {}", pos))?;
        self.send(&format!("go depth {}", depth.max(1)))
    }

    /// Analisis hanya untuk langkah-langkah tertentu (UCI searchmoves) — dipakai untuk
    /// "kenapa bukan langkah X?". Mengembalikan baris terbaik di antara langkah itu.
    pub fn analyse_searchmoves(
        &mut self,
        fen: &str,
        moves: &[String],
        depth: u32,
        turn: Color,
    ) -> Result<PvLine, String> {
        if self.multipv != 1 {
            self.set_option("MultiPV", "1")?;
            self.multipv = 1;
        }
        self.send(&format!("position fen {}", fen))?;
        let moves: Vec<&String> = moves
            .iter()
            .filter(|m| !m.is_empty() && m.as_str() != "*")
            .collect();
        if moves.is_empty() {
            self.send(&format!("go depth {}", depth.max(1)))?;
        } else {
            self.send(&format!(
                "go depth {} searchmoves {}",
                depth.max(1),
                moves
                    .iter()
                    .map(|m| m.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            ))?;
        }
        let lines = self.wait_for("bestmove", Duration::from_secs(300))?;
        let mut best = None;
        for l in &lines {
            if l.starts_with("info") {
                if let Some(pv) = parse_info(l, turn) {
                    best = Some(pv);
                }
            }
        }
        best.ok_or_else(|| "Engine tidak memberi variasi".to_string())
    }

    /// Ambil satu baris output engine (atau None bila belum ada dalam `timeout`).
    pub fn poll_line(&mut self, timeout: Duration) -> Result<Option<String>, String> {
        match self.rx.recv_timeout(timeout) {
            Ok(l) => Ok(Some(l)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err("Engine berhenti tiba-tiba".into()),
        }
    }

    /// Hentikan pencarian berjalan dan buang output sampai "bestmove".
    pub fn stop_search(&mut self) -> Result<(), String> {
        self.send("stop")?;
        self.wait_for("bestmove", Duration::from_secs(10))
            .map(|_| ())
    }
}

/// Parse baris "info ..." UCI. Skor dikonversi ke sudut pandang Putih.
pub fn parse_info(line: &str, turn: Color) -> Option<PvLine> {
    let toks: Vec<&str> = line.split_whitespace().collect();
    let mut depth = 0;
    let mut multipv = 1;
    let mut score = None;
    let mut pv = Vec::new();
    let mut i = 1;
    while i < toks.len() {
        match toks[i] {
            "depth" => {
                depth = toks.get(i + 1).and_then(|t| t.parse().ok()).unwrap_or(0);
                i += 2;
            }
            "multipv" => {
                multipv = toks.get(i + 1).and_then(|t| t.parse().ok()).unwrap_or(1);
                i += 2;
            }
            "score" => {
                let kind = toks.get(i + 1).copied().unwrap_or("");
                let val: i32 = toks.get(i + 2).and_then(|t| t.parse().ok()).unwrap_or(0);
                score = match kind {
                    "cp" => Some(Score::Cp(val)),
                    "mate" => {
                        if val == 0 {
                            // pihak yang melangkah sudah kena mat
                            Some(Score::Cp(-MATE_CP))
                        } else {
                            Some(Score::Mate(val))
                        }
                    }
                    _ => None,
                };
                i += 3;
            }
            "pv" => {
                pv = toks[i + 1..].iter().map(|s| s.to_string()).collect();
                break;
            }
            "string" => return None,
            _ => i += 1,
        }
    }
    let score = score?;
    if pv.is_empty() {
        return None;
    }
    Some(PvLine {
        score: score.for_color(turn),
        pv,
        depth,
        multipv,
    })
}

impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(500) {
            if let Ok(Some(_)) = self.child.try_wait() {
                return;
            }
            thread::sleep(Duration::from_millis(20));
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Cari otomatis file Stockfish di sekitar aplikasi.
/// Engine UCI open source populer: (nama, ciri khas, tautan unduh/kode sumber).
pub const POPULAR_ENGINES: &[(&str, &str, &str)] = &[
    (
        "Stockfish",
        "Terkuat di dunia, bawaan Chess Coach (GPL-3.0)",
        "https://stockfishchess.org/download/",
    ),
    (
        "Leela Chess Zero (Lc0)",
        "Jaringan saraf ala AlphaZero; paling cepat dengan GPU, butuh file jaringan (GPL-3.0)",
        "https://lczero.org/play/quickstart/",
    ),
    (
        "Maia",
        "Jaringan Lc0 yang meniru gaya manusia rating 1100–1900 — cocok untuk latihan",
        "https://github.com/CSSLab/maia-chess",
    ),
    (
        "Berserk",
        "Sangat kuat, gaya agresif (GPL-3.0)",
        "https://github.com/jhonnold/berserk",
    ),
    (
        "Ethereal",
        "Kuat, kode rapi & terkenal di komunitas (GPL-3.0)",
        "https://github.com/AndyGrant/Ethereal",
    ),
    (
        "Koivisto",
        "Kuat, NNUE sendiri",
        "https://github.com/Luecx/Koivisto",
    ),
    (
        "Stormphrax",
        "NNUE dilatih dari nol",
        "https://github.com/Ciekce/Stormphrax",
    ),
    (
        "Obsidian",
        "Salah satu engine open source terkuat",
        "https://github.com/gab8192/Obsidian",
    ),
    (
        "Caissa",
        "Kuat, gaya bermain menarik",
        "https://github.com/Witek902/Caissa",
    ),
    (
        "Viridithas",
        "Ditulis dengan Rust",
        "https://github.com/cosmobobak/viridithas",
    ),
    (
        "Alexandria",
        "Kuat, NNUE",
        "https://github.com/PGG106/Alexandria",
    ),
    (
        "Patricia",
        "Dirancang sangat agresif — seru untuk latihan menyerang/bertahan",
        "https://github.com/Adam-Kulju/Patricia",
    ),
];

/// Folder `engines` yang diperiksa: di samping aplikasi (hasil instalasi), dan di folder-folder
/// induknya (saat dijalankan dari `target/release` di folder proyek), serta folder kerja.
pub fn engine_dirs() -> Vec<std::path::PathBuf> {
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut d = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..4 {
            if let Some(p) = d {
                dirs.push(p.join("engines"));
                d = p.parent().map(|x| x.to_path_buf());
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("engines"));
    }
    dirs.dedup();
    dirs
}

fn looks_like_engine(p: &std::path::Path) -> bool {
    let name = p
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if cfg!(windows) {
        name.ends_with(".exe") && !name.starts_with("unins") && !name.contains("setup")
    } else {
        !name.contains('.') && std::fs::metadata(p).map(|m| m.is_file()).unwrap_or(false)
    }
}

/// Semua file engine di folder `engines/` (sampai 2 tingkat subfolder), Stockfish lebih dulu.
pub fn scan_engines() -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    fn walk(d: &std::path::Path, depth: usize, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && depth > 0 {
                walk(&p, depth - 1, out);
            } else if p.is_file() && looks_like_engine(&p) {
                out.push(p.to_string_lossy().to_string());
            }
        }
    }
    for d in engine_dirs() {
        walk(&d, 2, &mut out);
    }
    out.sort_by_key(|p| {
        let n = std::path::Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        (!n.starts_with("stockfish"), n)
    });
    out.dedup();
    out
}

/// Cari Stockfish: folder `engines/` dulu, lalu lokasi lama (di samping/di atas aplikasi), lalu sistem.
pub fn autodetect_engine() -> Option<String> {
    let is_sf = |p: &String| {
        std::path::Path::new(p)
            .file_name()
            .map(|n| n.to_string_lossy().to_lowercase().starts_with("stockfish"))
            .unwrap_or(false)
    };
    let scanned = scan_engines();
    if let Some(p) = scanned.iter().find(|p| is_sf(p)) {
        return Some(p.clone());
    }
    // Lokasi lama: file stockfish* langsung di folder aplikasi atau induknya
    let mut dirs: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        let mut d = exe.parent().map(|p| p.to_path_buf());
        for _ in 0..5 {
            if let Some(p) = d {
                dirs.push(p.clone());
                d = p.parent().map(|x| x.to_path_buf());
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.clone());
        if let Some(p) = cwd.parent() {
            dirs.push(p.to_path_buf());
        }
    }
    for d in dirs {
        if let Ok(rd) = std::fs::read_dir(&d) {
            let mut found: Vec<String> = rd
                .flatten()
                .filter(|e| e.path().is_file())
                .filter_map(|e| {
                    let name = e.file_name().to_string_lossy().to_lowercase();
                    let ok = name.starts_with("stockfish")
                        && (name.ends_with(".exe") || !name.contains('.'));
                    ok.then(|| e.path().to_string_lossy().to_string())
                })
                .collect();
            found.sort();
            if let Some(f) = found.into_iter().next() {
                return Some(f);
            }
        }
    }
    for p in [
        "/usr/games/stockfish",
        "/usr/bin/stockfish",
        "/usr/local/bin/stockfish",
    ] {
        if std::path::Path::new(p).exists() {
            return Some(p.to_string());
        }
    }
    scanned.into_iter().next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_multipv() {
        let Some(path) = autodetect_engine() else {
            return;
        };
        let mut e = Engine::start(&path).unwrap();
        e.start_search(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            5,
            12,
        )
        .unwrap();
        let mut seen = std::collections::HashSet::new();
        loop {
            match e.poll_line(Duration::from_secs(10)).unwrap() {
                Some(l) if l.starts_with("bestmove") => break,
                Some(l) => {
                    if let Some(pv) = parse_info(&l, Color::White) {
                        seen.insert(pv.multipv);
                    }
                }
                None => panic!("timeout"),
            }
        }
        assert_eq!(seen.len(), 5);
        // Stop di tengah pencarian tak terbatas
        e.start_search(
            "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
            3,
            0,
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(200));
        e.stop_search().unwrap();
        let (lines, bm) = e
            .analyse(
                "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1",
                &[],
                Limit::Depth(8),
                2,
                Color::White,
            )
            .unwrap();
        assert_eq!(lines.len(), 2);
        assert!(bm.is_some());
    }
}
