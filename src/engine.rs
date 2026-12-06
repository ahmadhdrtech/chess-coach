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

/// Penanda baris stderr di kanal output engine (dipakai untuk diagnosis, bukan protokol UCI).
const STDERR: &str = "\u{1}stderr ";

pub struct Engine {
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
    pub name: String,
    multipv: u32,
    /// Baris `option name ...` dari engine (untuk cek kemampuan, mis. Skill Level)
    options: Vec<String>,
    /// Engine tidak lagi sinkron (tidak menjawab `stop`); harus dimulai ulang.
    pub broken: bool,
    /// Beberapa pesan terakhir dari stderr / baris `error` (untuk pesan galat yang jelas)
    recent_err: Vec<String>,
    /// Batas node per langkah (meniru level kekuatan pada engine tanpa Skill Level, mis. Lc0)
    pub nodes_cap: Option<u64>,
}

/// Hasil pencarian: baris output sampai `bestmove`, atau None bila disela.
pub type SearchOut = Option<Vec<String>>;

impl Engine {
    pub fn start(path: &str) -> Result<Engine, String> {
        if path.trim().is_empty() {
            return Err("Path engine belum diisi (menu Pengaturan).".into());
        }
        let mut cmd = Command::new(path);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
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
        let stderr = child.stderr.take();
        let (tx, rx): (Sender<String>, Receiver<String>) = mpsc::channel();
        // stderr harus terus dibaca: bila pipanya penuh, engine (mis. Lc0 yang banyak menulis log)
        // akan macet menunggu.
        if let Some(err) = stderr {
            let tx2 = tx.clone();
            thread::spawn(move || {
                for line in BufReader::new(err).lines() {
                    match line {
                        Ok(l) => {
                            if tx2.send(format!("{}{}", STDERR, l)).is_err() {
                                break;
                            }
                        }
                        Err(_) => break,
                    }
                }
            });
        }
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
            options: Vec::new(),
            broken: false,
            recent_err: Vec::new(),
            nodes_cap: None,
        };
        eng.handshake()?;
        // Engine jaringan saraf (Lc0) memuat bobot jaringan saat isready pertama — bisa lama.
        eng.send("isready")?;
        eng.wait_for("readyok", Duration::from_secs(120))?;
        Ok(eng)
    }

    /// Hanya uji jabat tangan UCI (cepat; tanpa memuat jaringan). Untuk menambah engine ke daftar.
    pub fn probe(path: &str) -> Result<String, String> {
        if path.trim().is_empty() {
            return Err("Path engine belum diisi.".into());
        }
        let mut cmd = Command::new(path);
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        if let Some(dir) = std::path::Path::new(path).parent() {
            if dir.is_dir() {
                cmd.current_dir(dir);
            }
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x0800_0000);
        }
        let mut child = cmd.spawn().map_err(|e| format!("Gagal menjalankan '{}': {}", path, e))?;
        let mut stdin = child.stdin.take().ok_or("stdin engine tidak tersedia")?;
        let stdout = child.stdout.take().ok_or("stdout engine tidak tersedia")?;
        let (tx, rx) = mpsc::channel::<String>();
        thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let _ = writeln!(stdin, "uci");
        let _ = stdin.flush();
        let deadline = Instant::now() + Duration::from_secs(15);
        let mut name = String::new();
        let mut ok = false;
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match rx.recv_timeout(left) {
                Ok(l) => {
                    if let Some(n) = l.strip_prefix("id name ") {
                        name = n.trim().to_string();
                    }
                    if l.starts_with("uciok") {
                        ok = true;
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = writeln!(stdin, "quit");
        let _ = stdin.flush();
        thread::sleep(Duration::from_millis(150));
        let _ = child.kill();
        let _ = child.wait();
        if ok {
            Ok(if name.is_empty() { "UCI engine".into() } else { name })
        } else {
            Err("Program ini tidak menjawab protokol UCI (bukan engine catur?).".into())
        }
    }

    fn handshake(&mut self) -> Result<(), String> {
        self.send("uci")?;
        let lines = self.wait_for("uciok", Duration::from_secs(15))?;
        for l in &lines {
            if let Some(n) = l.strip_prefix("id name ") {
                self.name = n.trim().to_string();
            } else if l.starts_with("option name ") {
                self.options.push(l.clone());
            }
        }
        Ok(())
    }

    /// Apakah engine punya opsi UCI ini (tidak peka huruf besar/kecil)?
    pub fn has_option(&self, name: &str) -> bool {
        self.option_line(name).is_some()
    }

    fn option_line(&self, name: &str) -> Option<&String> {
        let n = name.to_lowercase();
        self.options.iter().find(|l| {
            let rest = &l["option name ".len()..];
            let lname = rest.split(" type ").next().unwrap_or("").trim().to_lowercase();
            lname == n
        })
    }

    /// Nilai min/max opsi spin (mis. UCI_Elo).
    pub fn option_range(&self, name: &str) -> Option<(i64, i64)> {
        let l = self.option_line(name)?;
        let w: Vec<&str> = l.split_whitespace().collect();
        let get = |k: &str| w.iter().position(|x| *x == k).and_then(|i| w.get(i + 1)).and_then(|v| v.parse().ok());
        Some((get("min")?, get("max")?))
    }

    /// Pesan galat terakhir dari engine (stderr / baris `error`), bila ada.
    pub fn last_error(&self) -> Option<String> {
        if self.recent_err.is_empty() {
            None
        } else {
            Some(self.recent_err.join(" · "))
        }
    }

    fn note_err(&mut self, l: &str) {
        let l = l.trim();
        if l.is_empty() {
            return;
        }
        self.recent_err.push(l.chars().take(200).collect());
        if self.recent_err.len() > 3 {
            self.recent_err.remove(0);
        }
    }

    fn err_msg(&self, base: &str) -> String {
        match self.last_error() {
            Some(e) => format!("{} ({}). Pesan engine: {}", base, self.name, e),
            None => format!("{} ({}).", base, self.name),
        }
    }

    fn send(&mut self, cmd: &str) -> Result<(), String> {
        let r = writeln!(self.stdin, "{}", cmd).and_then(|_| self.stdin.flush());
        r.map_err(|e| {
            self.broken = true;
            format!("Engine tidak merespons ({}): {}", self.name, e)
        })
    }

    fn wait_for(&mut self, prefix: &str, timeout: Duration) -> Result<Vec<String>, String> {
        let deadline = Instant::now() + timeout;
        let mut lines = Vec::new();
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(self.err_msg(&format!("Engine tidak menjawab '{}'", prefix)));
            }
            match self.rx.recv_timeout(deadline - now) {
                Ok(l) => {
                    if let Some(e) = l.strip_prefix(STDERR) {
                        let low = e.to_lowercase();
                        if low.contains("error") || low.contains("fail") || low.contains("not found") || low.contains("exception") {
                            self.note_err(e);
                        }
                        continue;
                    }
                    if let Some(e) = l.strip_prefix("error") {
                        self.note_err(e);
                        return Err(self.err_msg("Engine melaporkan galat"));
                    }
                    let done = l.starts_with(prefix);
                    lines.push(l);
                    if done {
                        return Ok(lines);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    return Err(self.err_msg(&format!("Engine tidak menjawab '{}'", prefix)))
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.broken = true;
                    return Err(self.err_msg("Engine berhenti tiba-tiba"));
                }
            }
        }
    }

    /// isready dengan waktu tunggu panjang (engine jaringan saraf bisa lama memuat).
    pub fn send_ready(&mut self) -> Result<(), String> {
        self.send("isready")?;
        self.wait_for("readyok", Duration::from_secs(120)).map(|_| ())
    }

    pub fn ready(&mut self) -> Result<(), String> {
        self.send("isready")?;
        self.wait_for("readyok", Duration::from_secs(30))
            .map(|_| ())
    }

    /// Setel opsi UCI — hanya bila engine memang punya opsi itu.
    pub fn set_option(&mut self, name: &str, value: &str) -> Result<(), String> {
        if !self.options.is_empty() && !self.has_option(name) {
            return Ok(());
        }
        self.send(&format!("setoption name {} value {}", name, value))
    }

    /// Kirim `go` lalu tunggu `bestmove` dengan pengaman waktu:
    /// - `soft`: setelah lewat, kirim `stop` dan pakai hasil sejauh ini;
    /// - bila engine tetap diam 8 detik setelah `stop`, engine ditandai rusak (perlu restart);
    /// - `interrupt()` → hentikan dan kembalikan None (permintaan lain lebih penting).
    pub fn run_go(
        &mut self,
        go: &str,
        soft: Duration,
        mut interrupt: impl FnMut() -> bool,
    ) -> Result<SearchOut, String> {
        let go = match self.nodes_cap {
            Some(n) if !go.contains(" nodes ") && !go.contains("infinite") => format!("{} nodes {}", go, n),
            _ => go.to_string(),
        };
        self.send(&go)?;
        let start = Instant::now();
        let mut stopped_at: Option<Instant> = None;
        let mut lines = Vec::new();
        loop {
            if stopped_at.is_none() {
                if interrupt() {
                    self.stop_search()?;
                    return Ok(None);
                }
                if start.elapsed() > soft {
                    self.send("stop")?;
                    stopped_at = Some(Instant::now());
                }
            } else if stopped_at.map(|t| t.elapsed() > Duration::from_secs(8)).unwrap_or(false) {
                self.broken = true;
                return Err(self.err_msg("Engine tidak berhenti setelah diminta (mungkin masih memuat jaringan atau macet)"));
            }
            match self.rx.recv_timeout(Duration::from_millis(30)) {
                Ok(l) => {
                    if let Some(e) = l.strip_prefix(STDERR) {
                        let low = e.to_lowercase();
                        if low.contains("error") || low.contains("fail") || low.contains("not found") || low.contains("exception") {
                            self.note_err(e);
                        }
                        continue;
                    }
                    if let Some(e) = l.strip_prefix("error") {
                        self.note_err(e);
                        // Engine tidak akan mengirim bestmove untuk perintah yang gagal
                        return Err(self.err_msg("Engine gagal menganalisis"));
                    }
                    let done = l.starts_with("bestmove");
                    lines.push(l);
                    if done {
                        return Ok(Some(lines));
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.broken = true;
                    return Err(self.err_msg("Engine berhenti tiba-tiba"));
                }
            }
        }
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
        self.analyse_with(fen, moves, limit, multipv, turn_after, || false)
            .map(|r| r.unwrap_or_default())
    }

    /// Seperti `analyse`, tetapi bisa disela (`interrupt` → Ok(None)).
    #[allow(clippy::type_complexity)]
    pub fn analyse_with(
        &mut self,
        fen: &str,
        moves: &[String],
        limit: Limit,
        multipv: u32,
        turn_after: Color,
        interrupt: impl FnMut() -> bool,
    ) -> Result<Option<(Vec<PvLine>, Option<String>)>, String> {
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
        // Batas lunak: engine lambat (mis. Lc0 di CPU) dihentikan dan hasilnya tetap dipakai.
        let soft = match limit {
            Limit::Depth(_) => Duration::from_secs(45),
            Limit::MoveTime(ms) => Duration::from_millis(ms + 3_000),
            Limit::DepthTime(_, ms) => Duration::from_millis(ms + 5_000),
            Limit::Clock { wtime, btime, .. } => {
                let own = if turn_after == Color::White { wtime } else { btime };
                Duration::from_millis(own / 8 + 5_000)
            }
        };
        let Some(lines) = self.run_go(&limit.go(), soft, interrupt)? else {
            return Ok(None);
        };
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
        Ok(Some((best.into_iter().flatten().collect(), bestmove)))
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
        self.analyse_searchmoves_with(fen, moves, depth, turn, || false)?
            .ok_or_else(|| "Penjelasan dibatalkan".to_string())
    }

    pub fn analyse_searchmoves_with(
        &mut self,
        fen: &str,
        moves: &[String],
        depth: u32,
        turn: Color,
        interrupt: impl FnMut() -> bool,
    ) -> Result<Option<PvLine>, String> {
        if self.multipv != 1 {
            self.set_option("MultiPV", "1")?;
            self.multipv = 1;
        }
        self.send(&format!("position fen {}", fen))?;
        let moves: Vec<&String> = moves
            .iter()
            .filter(|m| !m.is_empty() && m.as_str() != "*")
            .collect();
        let go = if moves.is_empty() {
            format!("go depth {}", depth.max(1))
        } else {
            format!(
                "go depth {} searchmoves {}",
                depth.max(1),
                moves.iter().map(|m| m.as_str()).collect::<Vec<_>>().join(" ")
            )
        };
        let Some(lines) = self.run_go(&go, Duration::from_secs(25), interrupt)? else {
            return Ok(None);
        };
        let mut best = None;
        for l in &lines {
            if l.starts_with("info") {
                if let Some(pv) = parse_info(l, turn) {
                    best = Some(pv);
                }
            }
        }
        best.map(Some).ok_or_else(|| "Engine tidak memberi variasi".to_string())
    }

    /// Ambil satu baris output engine (atau None bila belum ada dalam `timeout`).
    pub fn poll_line(&mut self, timeout: Duration) -> Result<Option<String>, String> {
        match self.rx.recv_timeout(timeout) {
            Ok(l) => {
                if let Some(e) = l.strip_prefix(STDERR) {
                    let low = e.to_lowercase();
                    if low.contains("error") || low.contains("fail") || low.contains("not found") || low.contains("exception") {
                        self.note_err(e);
                    }
                    return Ok(None);
                }
                if let Some(e) = l.strip_prefix("error") {
                    self.note_err(e);
                    return Err(self.err_msg("Engine gagal menganalisis"));
                }
                Ok(Some(l))
            }
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                self.broken = true;
                Err(self.err_msg("Engine berhenti tiba-tiba"))
            }
        }
    }

    /// Kirim `stop` tanpa menunggu.
    pub fn send_stop(&mut self) -> Result<(), String> {
        self.send("stop")
    }

    /// Hentikan pencarian berjalan dan buang output sampai "bestmove".
    pub fn stop_search(&mut self) -> Result<(), String> {
        self.send("stop")?;
        match self.wait_for("bestmove", Duration::from_secs(8)) {
            Ok(_) => Ok(()),
            Err(e) => {
                // Pencarian lama masih berjalan: engine tidak sinkron lagi
                self.broken = true;
                Err(e)
            }
        }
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
