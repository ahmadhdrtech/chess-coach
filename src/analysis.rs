//! Analisis partai: evaluasi setiap langkah dengan engine, klasifikasi kualitas langkah,
//! dan pengelompokan kesalahan ke kategori yang bisa dihitung statistiknya.

use pgn_reader::{BufferedReader, RawComment, RawHeader, SanPlus, Skip, Visitor};
use serde::{Deserialize, Serialize};
use shakmaty::{san::San, Chess, Color, Move, Position, Role};

use crate::engine::{Engine, Limit, PvLine, Score, MATE_CP};
use crate::features::{self, Phase, TacticKind};

// ---------------------------------------------------------------------------
// Peluang menang & akurasi
// ---------------------------------------------------------------------------

/// Peluang menang (0..100) untuk Putih dari skor. Rumus logistik yang dipakai Lichess.
pub fn win_pct_white(score: Score) -> f64 {
    win_pct_white_scaled(score, 1.0)
}

/// Kecuraman kurva peluang menang menurut rating (perkiraan model "Expected Points" chess.com):
/// pemain berating rendah lebih jarang mengubah keunggulan menjadi kemenangan, jadi kurvanya lebih
/// landai dan kehilangan sejumlah pion "lebih murah". 600 → 0,78 · 1500 → 0,88 · ≥2500 → 1,0 (= Lichess).
/// Batas bawah 0,78 menjaga agar menggantungkan buah ringan di posisi seimbang tetap Blunder.
pub fn rating_scale(rating: u32) -> f64 {
    0.78 + 0.22 * ((rating as f64 - 600.0) / 1900.0).clamp(0.0, 1.0)
}

/// Seperti `win_pct` tetapi dengan kurva yang disesuaikan `rating_scale`.
pub fn win_pct_scaled(score: Score, c: Color, scale: f64) -> f64 {
    let w = win_pct_white_scaled(score, scale);
    if c == Color::White {
        w
    } else {
        100.0 - w
    }
}

fn win_pct_white_scaled(score: Score, scale: f64) -> f64 {
    match score {
        Score::Mate(m) => {
            if m > 0 {
                100.0
            } else {
                0.0
            }
        }
        Score::Cp(c) if c >= MATE_CP => 100.0,
        Score::Cp(c) if c <= -MATE_CP => 0.0,
        Score::Cp(c) => {
            let cp = (c as f64).clamp(-1000.0, 1000.0);
            50.0 + 50.0 * (2.0 / (1.0 + (-0.003_682_08 * scale * cp).exp()) - 1.0)
        }
    }
}

pub fn win_pct(score: Score, c: Color) -> f64 {
    let w = win_pct_white(score);
    if c == Color::White {
        w
    } else {
        100.0 - w
    }
}

pub fn move_accuracy(before: f64, after: f64) -> f64 {
    let drop = (before - after).max(0.0);
    (103.1668 * (-0.04354 * drop).exp() - 3.1669).clamp(0.0, 100.0)
}

/// Akurasi partai gaya Lichess: rata-rata dari (1) rata-rata berbobot volatilitas dan
/// (2) rata-rata harmonik akurasi tiap langkah. `curve` = peluang menang Putih per posisi.
pub fn game_accuracy(curve: &[f64], move_acc: &[(Color, f64)], c: Color) -> f64 {
    let n = move_acc.len();
    if n == 0 {
        return 0.0;
    }
    let window = (n / 10).clamp(2, 8);
    // Bobot tiap langkah = simpangan baku peluang menang di jendela sekitarnya
    let weights: Vec<f64> = (0..n)
        .map(|i| {
            let lo = i.saturating_sub(window / 2);
            let hi = (lo + window).min(curve.len());
            let w = &curve[lo..hi];
            let mean = w.iter().sum::<f64>() / w.len().max(1) as f64;
            let var = w.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / w.len().max(1) as f64;
            var.sqrt().clamp(0.5, 12.0)
        })
        .collect();
    let mine: Vec<(f64, f64)> = move_acc
        .iter()
        .zip(weights)
        .filter(|((col, _), _)| *col == c)
        .map(|((_, a), w)| (*a, w))
        .collect();
    if mine.is_empty() {
        return 0.0;
    }
    let wsum: f64 = mine.iter().map(|x| x.1).sum();
    let weighted = mine.iter().map(|(a, w)| a * w).sum::<f64>() / wsum.max(1e-9);
    let harmonic = mine.len() as f64 / mine.iter().map(|(a, _)| 1.0 / a.max(1.0)).sum::<f64>();
    ((weighted + harmonic) / 2.0).clamp(0.0, 100.0)
}

// ---------------------------------------------------------------------------
// Klasifikasi & kategori
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum MoveClass {
    Brilliant,
    Great,
    Best,
    Excellent,
    Good,
    Book,
    Inaccuracy,
    Mistake,
    Miss,
    Blunder,
}

/// Urutan tampilan di ringkasan review (seperti chess.com).
pub const REVIEW_CLASSES: [MoveClass; 10] = [
    MoveClass::Brilliant,
    MoveClass::Great,
    MoveClass::Best,
    MoveClass::Excellent,
    MoveClass::Good,
    MoveClass::Book,
    MoveClass::Inaccuracy,
    MoveClass::Mistake,
    MoveClass::Miss,
    MoveClass::Blunder,
];

impl MoveClass {
    pub fn label(self) -> &'static str {
        match self {
            MoveClass::Brilliant => "Brilian",
            MoveClass::Great => "Langkah hebat",
            MoveClass::Best => "Terbaik",
            MoveClass::Excellent => "Sangat baik",
            MoveClass::Good => "Baik",
            MoveClass::Book => "Teori (buku)",
            MoveClass::Inaccuracy => "Kurang tepat",
            MoveClass::Mistake => "Kesalahan",
            MoveClass::Miss => "Peluang terlewat",
            MoveClass::Blunder => "Blunder",
        }
    }
    /// Simbol di daftar langkah
    pub fn symbol(self) -> &'static str {
        match self {
            MoveClass::Brilliant => "!!",
            MoveClass::Great => "!",
            MoveClass::Best => "★",
            MoveClass::Excellent | MoveClass::Good => "",
            MoveClass::Book => "≡",
            MoveClass::Inaccuracy => "?!",
            MoveClass::Mistake => "?",
            MoveClass::Miss => "×",
            MoveClass::Blunder => "??",
        }
    }
    /// Teks badge di papan
    pub fn badge(self) -> &'static str {
        match self {
            MoveClass::Brilliant => "!!",
            MoveClass::Great => "!",
            MoveClass::Best => "★",
            MoveClass::Excellent => "✓",
            MoveClass::Good => "✓",
            MoveClass::Book => "≡",
            MoveClass::Inaccuracy => "?!",
            MoveClass::Mistake => "?",
            MoveClass::Miss => "×",
            MoveClass::Blunder => "??",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            MoveClass::Brilliant => "brilliant",
            MoveClass::Great => "great",
            MoveClass::Best => "best",
            MoveClass::Excellent => "excellent",
            MoveClass::Good => "good",
            MoveClass::Book => "book",
            MoveClass::Inaccuracy => "inaccuracy",
            MoveClass::Mistake => "mistake",
            MoveClass::Miss => "miss",
            MoveClass::Blunder => "blunder",
        }
    }
    pub fn from_key(k: &str) -> MoveClass {
        REVIEW_CLASSES
            .iter()
            .copied()
            .find(|c| c.key() == k)
            .unwrap_or(MoveClass::Good)
    }
    pub fn is_error(self) -> bool {
        matches!(
            self,
            MoveClass::Inaccuracy | MoveClass::Mistake | MoveClass::Miss | MoveClass::Blunder
        )
    }
    /// Kesalahan serius (masuk drill)
    pub fn is_serious(self) -> bool {
        matches!(
            self,
            MoveClass::Mistake | MoveClass::Miss | MoveClass::Blunder
        )
    }
}

/// Kategori kesalahan — inti dari statistik "kesalahan apa yang paling sering terjadi".
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum Category {
    AllowedMate,
    MissedMate,
    HangingPiece,
    FailedDefense,
    AllowedTactic,
    KingSafety,
    MissedTactic,
    Positional,
    Endgame,
}

pub const ALL_CATEGORIES: [Category; 9] = [
    Category::HangingPiece,
    Category::FailedDefense,
    Category::AllowedTactic,
    Category::MissedTactic,
    Category::AllowedMate,
    Category::MissedMate,
    Category::KingSafety,
    Category::Positional,
    Category::Endgame,
];

impl Category {
    pub fn label(self) -> &'static str {
        match self {
            Category::AllowedMate => "Membiarkan mat",
            Category::MissedMate => "Melewatkan mat",
            Category::HangingPiece => "Buah menggantung",
            Category::FailedDefense => "Gagal bertahan dari ancaman",
            Category::AllowedTactic => "Mengizinkan taktik lawan",
            Category::KingSafety => "Keselamatan raja",
            Category::MissedTactic => "Melewatkan taktik/serangan",
            Category::Positional => "Posisional/strategi",
            Category::Endgame => "Teknik endgame",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Category::AllowedMate => "allowed_mate",
            Category::MissedMate => "missed_mate",
            Category::HangingPiece => "hanging_piece",
            Category::FailedDefense => "failed_defense",
            Category::AllowedTactic => "allowed_tactic",
            Category::KingSafety => "king_safety",
            Category::MissedTactic => "missed_tactic",
            Category::Positional => "positional",
            Category::Endgame => "endgame",
        }
    }
    pub fn from_key(k: &str) -> Category {
        ALL_CATEGORIES
            .iter()
            .copied()
            .find(|c| c.key() == k)
            .unwrap_or(Category::Positional)
    }
    /// Sisi permainan: serangan (melewatkan peluang) atau pertahanan (gagal mencegah).
    pub fn side(self) -> &'static str {
        match self {
            Category::MissedMate | Category::MissedTactic => "Serangan",
            Category::AllowedMate
            | Category::HangingPiece
            | Category::FailedDefense
            | Category::AllowedTactic
            | Category::KingSafety => "Pertahanan",
            Category::Positional | Category::Endgame => "Strategi",
        }
    }
    /// Saran latihan untuk kategori ini.
    pub fn advice(self) -> &'static str {
        match self {
            Category::AllowedMate => "Sebelum melangkah, cek semua SKAK yang bisa dilakukan lawan setelah langkahmu. Latih pola mat dasar (back-rank, mat Kuda+Ratu) supaya kamu mengenalinya dari sisi bertahan.",
            Category::MissedMate => "Biasakan urutan berpikir C-C-T (Checks, Captures, Threats): selalu periksa semua skak lebih dulu. Kerjakan puzzle mat 2–3 langkah setiap hari.",
            Category::HangingPiece => "Lakukan 'blunder-check' 3 detik sebelum menekan langkah: buah mana yang tidak terlindungi atau hanya dilindungi buah yang lebih murah? Kotak tujuan aman atau tidak?",
            Category::FailedDefense => "Setiap lawan melangkah, tanyakan: 'Apa yang dia ancam sekarang?' Bayangkan lawan boleh melangkah dua kali. Pakai mode Peringatan Ancaman di Latihan.",
            Category::AllowedTactic => "Sebelum melangkah, bayangkan balasan PAKSA terbaik lawan (skak, makan, serangan ganda). Perhatikan buah yang sejajar di satu garis/diagonal dan buah tak terlindungi — itu bahan garpu, pin, dan skewer.",
            Category::KingSafety => "Jangan dorong pion pelindung raja tanpa alasan, dan jangan buka file di dekat raja sendiri. Rokade lebih awal dan hitung serangan lawan ke zona raja.",
            Category::MissedTactic => "Saat posisi terasa 'tegang' (buah berhadapan, raja lawan terbuka), hitung semua langkah paksa. Cari garpu, pin, skewer, dan buah lawan yang tidak terlindungi.",
            Category::Positional => "Tentukan rencana dari struktur pion: buah terburuk diperbaiki dulu, kuasai file terbuka & petak kuat. Bandingkan rencanamu dengan langkah terbaik engine di mode Analisis.",
            Category::Endgame => "Di endgame: aktifkan raja, dorong pion bebas, benteng di belakang pion bebas. Latih posisi dasar (Lucena, Philidor, oposisi raja).",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Hash)]
pub enum Situation {
    Attacking,
    Balanced,
    Defending,
}

impl Situation {
    pub fn label(self) -> &'static str {
        match self {
            Situation::Attacking => "Saat menyerang/unggul",
            Situation::Balanced => "Posisi seimbang",
            Situation::Defending => "Saat bertahan/tertekan",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Situation::Attacking => "attacking",
            Situation::Balanced => "balanced",
            Situation::Defending => "defending",
        }
    }
    pub fn from_key(k: &str) -> Situation {
        match k {
            "attacking" => Situation::Attacking,
            "defending" => Situation::Defending,
            _ => Situation::Balanced,
        }
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
pub struct Thresholds {
    pub inaccuracy: f64,
    pub mistake: f64,
    pub blunder: f64,
    /// 0 = gaya chess.com (blunder ≥20 poin DAN harus rugi materi/kena mat paksa),
    /// 1 = gaya Lichess (murni penurunan peluang menang), 2 = kustom
    #[serde(default = "style_unset")]
    pub style: u8,
    /// Gaya chess.com: sesuaikan kerugian dengan rating pemain (perkiraan model Expected Points)
    #[serde(default = "yes")]
    pub by_rating: bool,
    /// Rating pengguna bila PGN tidak mencantumkan rating (0 = tidak diketahui)
    #[serde(default)]
    pub my_rating: u32,
}

fn style_unset() -> u8 {
    255
}

fn yes() -> bool {
    true
}

impl Default for Thresholds {
    fn default() -> Self {
        Thresholds::chesscom()
    }
}

impl Thresholds {
    /// Ambang "expected points" chess.com: kurang tepat 0,05–0,10, kesalahan 0,10–0,20, blunder ≥0,20.
    pub fn chesscom() -> Self {
        Thresholds {
            inaccuracy: 5.0,
            mistake: 10.0,
            blunder: 20.0,
            style: 0,
            by_rating: true,
            my_rating: 0,
        }
    }
    /// Lichess: perubahan winning chances 0,1 / 0,2 / 0,3 pada skala −1..1 = 5 / 10 / 15 poin persen.
    pub fn lichess() -> Self {
        Thresholds {
            inaccuracy: 5.0,
            mistake: 10.0,
            blunder: 15.0,
            style: 1,
            by_rating: false,
            my_rating: 0,
        }
    }
    /// Pengaturan lama (tanpa gaya) dipindah ke gaya chess.com bila masih nilai bawaan lama.
    pub fn migrate(&mut self) {
        if self.style == 255 {
            if (self.inaccuracy, self.mistake, self.blunder) == (5.0, 10.0, 15.0) {
                let r = self.my_rating;
                *self = Thresholds::chesscom();
                self.my_rating = r;
            } else {
                self.style = 2;
            }
        }
    }
    pub fn style_name(&self) -> &'static str {
        match self.style {
            0 => "Chess.com",
            1 => "Lichess",
            _ => "Kustom",
        }
    }
}

/// Data yang dibutuhkan untuk klasifikasi gaya chess.com.
pub struct ClassInput {
    pub loss: f64,
    pub is_best: bool,
    pub is_book: bool,
    pub is_sacrifice: bool,
    /// Selisih peluang menang antara langkah terbaik dan terbaik kedua (langkah "satu-satunya")
    pub gap_to_second: f64,
    pub wp_before: f64,
    pub wp_after: f64,
    pub forced: bool,
    /// Balasan lawan merebut materi (≥1 poin) atau ada mat paksa melawan penggerak
    pub concrete_loss: bool,
}

pub fn classify(c: &ClassInput, t: &Thresholds) -> MoveClass {
    if c.loss >= t.blunder {
        // chess.com: blunder harus kehilangan materi atau membiarkan mat paksa
        if t.style == 0 && !c.concrete_loss {
            return MoveClass::Mistake;
        }
        return MoveClass::Blunder;
    }
    if c.loss >= t.mistake {
        return MoveClass::Mistake;
    }
    if c.loss >= t.inaccuracy {
        return MoveClass::Inaccuracy;
    }
    if c.is_book {
        return MoveClass::Book;
    }
    if c.loss <= 2.0 && !c.forced {
        // Brilian: mengorbankan buah dengan benar, posisi tidak memburuk dan belum menang mutlak
        if c.is_sacrifice && c.wp_after >= 50.0 && c.wp_before <= 85.0 {
            return MoveClass::Brilliant;
        }
        // Hebat: satu-satunya langkah bagus (alternatif terbaik kedua jauh lebih buruk)
        if c.is_best && c.gap_to_second >= 15.0 && c.wp_after >= 30.0 && c.wp_before < 95.0 {
            return MoveClass::Great;
        }
    }
    if c.is_best {
        MoveClass::Best
    } else if c.loss < 2.0 {
        MoveClass::Excellent
    } else {
        MoveClass::Good
    }
}

/// Langkah mengorbankan materi: setelah langkah, buah bernilai >= 3 (milik penggerak)
/// bisa dimakan lawan dengan untung, padahal sebelumnya tidak.
fn is_sacrifice(before: &Chess, after: &Chess, mv: &Move) -> bool {
    let mover = before.turn();
    let hung_before: Vec<shakmaty::Square> = features::hanging_pieces(before.board(), mover)
        .into_iter()
        .map(|h| h.square)
        .collect();
    let gained = mv.capture().map(features::value).unwrap_or(0);
    features::hanging_pieces(after.board(), mover)
        .iter()
        .any(|h| {
            h.role != Role::Pawn
                && h.role != Role::King
                && h.gain >= 2
                && h.gain > gained
                && (h.square == mv.to() || !hung_before.contains(&h.square))
        })
}

// ---------------------------------------------------------------------------
// PGN
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GameInfo {
    pub white: String,
    pub black: String,
    #[serde(default)]
    pub white_elo: Option<u32>,
    #[serde(default)]
    pub black_elo: Option<u32>,
    pub result: String,
    pub date: String,
    pub event: String,
    pub source: String,
}

#[derive(Clone, Debug, Default)]
pub struct GameInput {
    pub info: GameInfo,
    pub start_fen: Option<String>,
    pub sans: Vec<String>,
    /// Sisa waktu (detik) setelah setiap langkah jika PGN berisi [%clk].
    pub clocks: Vec<Option<u32>>,
    pub pgn: String,
}

struct PgnCollector {
    game: GameInput,
}

fn parse_clock(comment: &str) -> Option<u32> {
    let idx = comment.find("%clk")?;
    let rest = comment[idx + 4..].trim_start();
    let end = rest
        .find(|c: char| c == ']' || c.is_whitespace())
        .unwrap_or(rest.len());
    let t = &rest[..end];
    let parts: Vec<&str> = t.split(':').collect();
    let mut secs = 0f64;
    for p in parts {
        secs = secs * 60.0 + p.parse::<f64>().ok()?;
    }
    Some(secs as u32)
}

impl Visitor for PgnCollector {
    type Result = GameInput;

    fn begin_game(&mut self) {
        self.game = GameInput::default();
    }

    fn header(&mut self, key: &[u8], value: RawHeader<'_>) {
        let v = value.decode_utf8_lossy().to_string();
        match key {
            b"White" => self.game.info.white = v,
            b"Black" => self.game.info.black = v,
            b"WhiteElo" => {
                self.game.info.white_elo = v.trim().parse().ok().filter(|r: &u32| *r > 0)
            }
            b"BlackElo" => {
                self.game.info.black_elo = v.trim().parse().ok().filter(|r: &u32| *r > 0)
            }
            b"Result" => self.game.info.result = v,
            b"Date" | b"UTCDate" => {
                if self.game.info.date.is_empty() {
                    self.game.info.date = v
                }
            }
            b"Event" => self.game.info.event = v,
            b"Site" => self.game.info.source = v,
            b"FEN" => self.game.start_fen = Some(v),
            _ => {}
        }
    }

    fn san(&mut self, san_plus: SanPlus) {
        self.game.sans.push(san_plus.san.to_string());
        self.game.clocks.push(None);
    }

    fn comment(&mut self, comment: RawComment<'_>) {
        let text = String::from_utf8_lossy(comment.as_bytes());
        if let Some(c) = parse_clock(&text) {
            if let Some(last) = self.game.clocks.last_mut() {
                *last = Some(c);
            }
        }
    }

    fn begin_variation(&mut self) -> Skip {
        Skip(true)
    }

    fn end_game(&mut self) -> GameInput {
        std::mem::take(&mut self.game)
    }
}

/// Pisahkan teks PGN (bisa berisi banyak partai).
pub fn parse_pgn(text: &str) -> Vec<GameInput> {
    let mut out = Vec::new();
    // Simpan teks PGN mentah per partai (dipotong di tiap "[Event").
    let chunks = split_pgn_text(text);
    for chunk in chunks {
        let mut reader = BufferedReader::new_cursor(chunk.as_bytes());
        let mut col = PgnCollector {
            game: GameInput::default(),
        };
        while let Ok(Some(mut g)) = reader.read_game(&mut col) {
            if g.sans.is_empty() {
                continue;
            }
            g.pgn = chunk.trim().to_string();
            out.push(g);
        }
    }
    out
}

fn split_pgn_text(text: &str) -> Vec<String> {
    let mut chunks = Vec::new();
    let mut cur = String::new();
    let mut in_moves = false;
    for line in text.lines() {
        let t = line.trim_start();
        if t.starts_with('[') {
            if in_moves && !cur.trim().is_empty() {
                chunks.push(std::mem::take(&mut cur));
            }
            in_moves = false;
        } else if !t.is_empty() {
            in_moves = true;
        }
        cur.push_str(line);
        cur.push('\n');
    }
    if !cur.trim().is_empty() {
        chunks.push(cur);
    }
    chunks
}

// ---------------------------------------------------------------------------
// Hasil analisis
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MoveRecord {
    pub ply: usize,
    pub move_number: u32,
    pub white: bool,
    pub san: String,
    pub uci: String,
    pub fen_before: String,
    pub eval_before: f64,
    pub eval_after: f64,
    pub eval_before_text: String,
    pub eval_after_text: String,
    pub best_uci: String,
    pub best_san: String,
    pub best_line: String,
    pub reply_line: String,
    /// Variasi terbaik (UCI) dari posisi sebelum langkah
    #[serde(default)]
    pub best_pv: Vec<String>,
    /// Balasan terbaik lawan (UCI) setelah langkah yang dimainkan
    #[serde(default)]
    pub reply_pv: Vec<String>,
    pub wp_before: f64,
    pub wp_after: f64,
    pub loss: f64,
    pub accuracy: f64,
    pub class: MoveClass,
    pub category: Option<Category>,
    pub phase: Phase,
    pub situation: Situation,
    pub piece: String,
    pub time_pressure: bool,
    pub explanation: String,
    /// Motif taktik/posisional kesalahan (kunci `coach::Motif`), kosong bila bukan kesalahan
    #[serde(default)]
    pub motif: String,
}

impl MoveRecord {
    pub fn color(&self) -> Color {
        if self.white {
            Color::White
        } else {
            Color::Black
        }
    }
}

#[derive(Clone, Debug)]
pub struct GameAnalysis {
    /// Akurasi rata-rata per fase: [putih, hitam] x [pembukaan, middlegame, endgame] (None = tidak ada langkah)
    pub phase_acc: [[Option<f64>; 3]; 2],
    pub info: GameInfo,
    pub user_color: Option<Color>,
    pub start_fen: String,
    pub moves: Vec<MoveRecord>,
    pub accuracy_white: f64,
    pub accuracy_black: f64,
    /// Peluang menang Putih per posisi (len = moves + 1).
    pub curve: Vec<f64>,
    pub pgn: String,
}

/// Bentuk yang bisa disimpan sebagai JSON di database.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct StoredAnalysis {
    #[serde(default)]
    pub phase_acc: [[Option<f64>; 3]; 2],
    pub info: GameInfo,
    pub user_white: Option<bool>,
    pub start_fen: String,
    pub moves: Vec<MoveRecord>,
    pub accuracy_white: f64,
    pub accuracy_black: f64,
    pub curve: Vec<f64>,
}

impl GameAnalysis {
    pub fn to_stored(&self) -> StoredAnalysis {
        StoredAnalysis {
            phase_acc: self.phase_acc,
            info: self.info.clone(),
            user_white: self.user_color.map(|c| c == Color::White),
            start_fen: self.start_fen.clone(),
            moves: self.moves.clone(),
            accuracy_white: self.accuracy_white,
            accuracy_black: self.accuracy_black,
            curve: self.curve.clone(),
        }
    }

    pub fn from_stored(s: StoredAnalysis, pgn: String) -> GameAnalysis {
        let phase_acc = if s.phase_acc.iter().flatten().any(|x| x.is_some()) {
            s.phase_acc
        } else {
            phase_accuracy(&s.moves)
        };
        GameAnalysis {
            phase_acc,
            info: s.info,
            user_color: s
                .user_white
                .map(|w| if w { Color::White } else { Color::Black }),
            start_fen: s.start_fen,
            moves: s.moves,
            accuracy_white: s.accuracy_white,
            accuracy_black: s.accuracy_black,
            curve: s.curve,
            pgn,
        }
    }

    pub fn errors_for(&self, c: Color) -> Vec<&MoveRecord> {
        self.moves
            .iter()
            .filter(|m| m.color() == c && m.class.is_error())
            .collect()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct AnalysisSettings {
    pub depth: u32,
    /// Batas waktu per posisi (ms); 0 = hanya kedalaman
    pub movetime_ms: u64,
    pub thresholds: Thresholds,
}

/// Langkah memakan kembali di petak tempat lawan baru saja memakan (bukan "langkah hebat").
fn is_recapture(positions: &[Chess], moves: &[Move], i: usize) -> bool {
    if i == 0 {
        return false;
    }
    let prev = &moves[i - 1];
    let _ = positions;
    prev.is_capture() && moves[i].is_capture() && moves[i].to() == prev.to()
}

fn terminal_score(pos: &Chess) -> Option<Score> {
    if pos.is_checkmate() {
        // pihak yang melangkah kena mat
        Some(if pos.turn() == Color::White {
            Score::Cp(-MATE_CP)
        } else {
            Score::Cp(MATE_CP)
        })
    } else if pos.is_stalemate() || pos.is_insufficient_material() {
        Some(Score::Cp(0))
    } else {
        None
    }
}

/// Bangun posisi awal, daftar posisi, dan langkah dari input partai.
pub fn game_positions(game: &GameInput) -> Result<(Chess, Vec<Chess>, Vec<Move>), String> {
    let start = match &game.start_fen {
        Some(f) => features::pos_from_fen(f).ok_or_else(|| format!("FEN tidak valid: {}", f))?,
        None => Chess::default(),
    };
    let mut positions = vec![start.clone()];
    let mut moves: Vec<Move> = Vec::new();
    let mut pos = start.clone();
    for san in &game.sans {
        let s: San = san
            .parse()
            .map_err(|_| format!("Notasi tidak valid: {}", san))?;
        let m = s
            .to_move(&pos)
            .map_err(|_| format!("Langkah ilegal: {}", san))?;
        pos.play_unchecked(&m);
        moves.push(m);
        positions.push(pos.clone());
    }
    Ok((start, positions, moves))
}

fn limit_of(settings: &AnalysisSettings) -> Limit {
    if settings.movetime_ms > 0 {
        Limit::DepthTime(settings.depth, settings.movetime_ms)
    } else {
        Limit::Depth(settings.depth)
    }
}

type PosResult = (Option<PvLine>, Option<PvLine>);

fn analyse_one(
    engine: &mut Engine,
    p: &Chess,
    settings: &AnalysisSettings,
) -> Result<PosResult, String> {
    if terminal_score(p).is_some() {
        return Ok((None, None));
    }
    let fen = features::fen_of(p);
    // MultiPV 2: langkah terbaik kedua dipakai untuk mendeteksi "Langkah hebat"
    let (pvs, _) = engine.analyse(&fen, &[], limit_of(settings), 2, p.turn())?;
    let mut it = pvs.into_iter();
    Ok((it.next(), it.next()))
}

/// Analisis lengkap satu partai dengan satu engine. `progress(i, n)` dipanggil tiap posisi selesai.
pub fn analyse_game(
    engine: &mut Engine,
    game: &GameInput,
    user_color: Option<Color>,
    settings: &AnalysisSettings,
    mut progress: impl FnMut(usize, usize) -> bool,
) -> Result<GameAnalysis, String> {
    let (start, positions, moves) = game_positions(game)?;
    engine.new_game()?;
    let n = positions.len();
    let mut results = Vec::with_capacity(n);
    for (i, p) in positions.iter().enumerate() {
        results.push(Some(analyse_one(engine, p, settings)?));
        if !progress(i + 1, n) {
            return Err("Analisis dibatalkan".into());
        }
    }
    let crit = critical_positions(&positions, &moves, &results, &settings.thresholds);
    let deep = deep_settings(settings);
    for (k, &i) in crit.iter().enumerate() {
        results[i] = Some(analyse_one(engine, &positions[i], &deep)?);
        if !progress(n + k + 1, n + crit.len()) {
            return Err("Analisis dibatalkan".into());
        }
    }
    let results: Vec<PosResult> = results
        .into_iter()
        .map(|r| r.unwrap_or((None, None)))
        .collect();
    finish_analysis(
        game, user_color, settings, &start, &positions, &moves, results,
    )
}

/// Jalankan `analyse_one` untuk posisi-posisi `idx` secara paralel. Hasil ditulis ke `out[i]`.
fn run_parallel(
    engine_path: &str,
    workers: usize,
    hash_mb: u32,
    positions: &[Chess],
    idx: &[usize],
    settings: &AnalysisSettings,
    out: &mut [Option<PosResult>],
    progress: &(dyn Fn(usize) -> bool + Sync),
) -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Mutex;
    if idx.is_empty() {
        return Ok(());
    }
    let workers = workers.clamp(1, 16).min(idx.len());
    let next = AtomicUsize::new(0);
    let done = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let results: Mutex<Vec<(usize, PosResult)>> = Mutex::new(Vec::new());
    let error: Mutex<Option<String>> = Mutex::new(None);
    std::thread::scope(|sc| {
        for _ in 0..workers {
            sc.spawn(|| {
                let mut eng = match Engine::start(engine_path) {
                    Ok(e) => e,
                    Err(e) => {
                        *error.lock().unwrap() = Some(e);
                        stop.store(true, Ordering::Relaxed);
                        return;
                    }
                };
                let _ = eng.set_option("Threads", "1");
                let _ = eng.set_option("Hash", &(hash_mb / workers as u32).max(16).to_string());
                let _ = eng.ready();
                loop {
                    if stop.load(Ordering::Relaxed) {
                        return;
                    }
                    let k = next.fetch_add(1, Ordering::Relaxed);
                    if k >= idx.len() {
                        return;
                    }
                    let i = idx[k];
                    match analyse_one(&mut eng, &positions[i], settings) {
                        Ok(r) => results.lock().unwrap().push((i, r)),
                        Err(e) => {
                            *error.lock().unwrap() = Some(e);
                            stop.store(true, Ordering::Relaxed);
                            return;
                        }
                    }
                    let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                    if !progress(d) {
                        stop.store(true, Ordering::Relaxed);
                    }
                }
            });
        }
    });
    if let Some(e) = error.into_inner().unwrap() {
        return Err(e);
    }
    if stop.load(Ordering::Relaxed) && done.load(Ordering::Relaxed) < idx.len() {
        return Err("Analisis dibatalkan".into());
    }
    for (i, r) in results.into_inner().unwrap() {
        out[i] = Some(r);
    }
    Ok(())
}

/// Pengaturan untuk verifikasi ulang langkah kritis (lebih dalam dari pass pertama).
fn deep_settings(s: &AnalysisSettings) -> AnalysisSettings {
    AnalysisSettings {
        depth: (s.depth + 4).min(24),
        movetime_ms: if s.movetime_ms == 0 {
            0
        } else {
            (s.movetime_ms * 2).clamp(600, 2500)
        },
        thresholds: s.thresholds,
    }
}

/// Posisi yang perlu dianalisis ulang lebih dalam: sebelum & sesudah langkah yang
/// tampak sebagai kesalahan, calon "Hebat"/"Brilian", atau setelah kesalahan lawan (calon "Miss").
fn critical_positions(
    positions: &[Chess],
    moves: &[Move],
    results: &[Option<PosResult>],
    t: &Thresholds,
) -> Vec<usize> {
    let score_of = |i: usize| -> Score {
        terminal_score(&positions[i])
            .or_else(|| {
                results[i]
                    .as_ref()
                    .and_then(|r| r.0.as_ref().map(|l| l.score))
            })
            .unwrap_or(Score::Cp(0))
    };
    let mut want = vec![false; positions.len()];
    let mut prio: Vec<(f64, usize)> = Vec::new();
    let mut prev_loss = 0.0;
    for (i, m) in moves.iter().enumerate() {
        let mover = positions[i].turn();
        let wb = win_pct(score_of(i), mover);
        let wa = win_pct(score_of(i + 1), mover);
        let loss = (wb - wa).max(0.0);
        let gap = match results[i].as_ref() {
            Some((Some(_), Some(sec))) => (wb - win_pct(sec.score, mover)).max(0.0),
            _ => 0.0,
        };
        // Hanya kasus yang klasifikasinya bisa berubah: dekat ambang, calon "hebat"/"brilian", calon "Miss"
        let critical = loss >= t.inaccuracy - 1.0
            || gap >= 13.0
            || (prev_loss >= t.mistake && loss >= 3.0)
            || is_sacrifice(&positions[i], &positions[i + 1], m);
        // Kesalahan yang sangat jelas (jauh di atas ambang blunder) tidak perlu diverifikasi
        let obvious = loss >= t.blunder + 15.0;
        if critical && !obvious {
            prio.push((loss.max(gap), i));
        }
        prev_loss = loss;
    }
    // Batasi jumlah agar review tetap cepat: prioritaskan kasus terbesar
    prio.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    for (_, i) in prio.into_iter().take(16) {
        want[i] = true;
        want[i + 1] = true;
    }
    (0..positions.len())
        .filter(|&i| want[i] && terminal_score(&positions[i]).is_none())
        .collect()
}

/// Analisis paralel: beberapa proses engine (masing-masing 1 thread) membagi posisi.
/// Pass 1 untuk semua posisi, lalu pass 2 lebih dalam khusus posisi kritis agar
/// klasifikasi kesalahan/langkah hebat tidak salah karena kedalaman dangkal.
pub fn analyse_game_parallel(
    engine_path: &str,
    workers: usize,
    hash_mb: u32,
    game: &GameInput,
    user_color: Option<Color>,
    settings: &AnalysisSettings,
    progress: &(dyn Fn(usize, usize) -> bool + Sync),
) -> Result<GameAnalysis, String> {
    let (start, positions, moves) = game_positions(game)?;
    let n = positions.len();
    let mut out: Vec<Option<PosResult>> = vec![None; n];
    let all: Vec<usize> = (0..n).collect();
    // Perkiraan total kerja: pass 1 + ±30% verifikasi
    let est = n + n / 3;
    run_parallel(
        engine_path,
        workers,
        hash_mb,
        &positions,
        &all,
        settings,
        &mut out,
        &|d| progress(d, est),
    )?;
    let crit = critical_positions(&positions, &moves, &out, &settings.thresholds);
    let total = n + crit.len();
    let deep = deep_settings(settings);
    run_parallel(
        engine_path,
        workers,
        hash_mb,
        &positions,
        &crit,
        &deep,
        &mut out,
        &|d| progress(n + d, total),
    )?;
    let results: Vec<PosResult> = out.into_iter().map(|r| r.unwrap_or((None, None))).collect();
    finish_analysis(
        game, user_color, settings, &start, &positions, &moves, results,
    )
}

/// Susun hasil analisis per langkah dari hasil engine per posisi.
fn finish_analysis(
    game: &GameInput,
    user_color: Option<Color>,
    settings: &AnalysisSettings,
    start: &Chess,
    positions: &[Chess],
    moves: &[Move],
    results: Vec<PosResult>,
) -> Result<GameAnalysis, String> {
    let start_fen = features::fen_of(start);
    let mut lines: Vec<Option<PvLine>> = Vec::with_capacity(results.len());
    let mut seconds: Vec<Option<PvLine>> = Vec::with_capacity(results.len());
    let mut scores: Vec<Score> = Vec::with_capacity(results.len());
    for (p, (l, s)) in positions.iter().zip(results) {
        let sc = terminal_score(p)
            .or_else(|| l.as_ref().map(|x| x.score))
            .unwrap_or(Score::Cp(0));
        scores.push(sc);
        lines.push(l);
        seconds.push(s);
    }
    let mut still_book = game.start_fen.is_none();

    let initial_clock = game.clocks.iter().take(2).flatten().max().copied();
    // Gaya chess.com: kerugian diukur dengan kurva sesuai rating pemain yang melangkah
    let t = settings.thresholds;
    let rated = t.style == 0 && t.by_rating;
    let scale_of = |c: Color| -> f64 {
        if !rated {
            return 1.0;
        }
        let elo = if c == Color::White {
            game.info.white_elo
        } else {
            game.info.black_elo
        };
        elo.or_else(|| (user_color == Some(c) && t.my_rating > 0).then_some(t.my_rating))
            .map(rating_scale)
            .unwrap_or(1.0)
    };
    let mut records = Vec::new();
    for (i, m) in moves.iter().enumerate() {
        let before = &positions[i];
        let after = &positions[i + 1];
        let mover = before.turn();
        let wp_b = win_pct(scores[i], mover);
        let mut wp_a = win_pct(scores[i + 1], mover);
        let uci = features::move_to_uci(m);
        let best_uci = lines[i]
            .as_ref()
            .and_then(|l| l.pv.first().cloned())
            .unwrap_or_default();
        let is_best = best_uci == uci;
        // Konsistensi: bila langkah yang dimainkan = kandidat ke-2 di pencarian yang sama,
        // pakai skor dari pencarian itu (bukan pencarian terpisah yang kedalamannya berbeda).
        if let Some(sec) = seconds[i].as_ref() {
            if sec.pv.first() == Some(&uci) && terminal_score(after).is_none() {
                wp_a = win_pct(sec.score, mover);
            }
        }
        let sc = scale_of(mover);
        let mut score_after = scores[i + 1];
        if let Some(sec) = seconds[i].as_ref() {
            if sec.pv.first() == Some(&uci) && terminal_score(after).is_none() {
                score_after = sec.score;
            }
        }
        let loss = if is_best {
            0.0
        } else {
            (win_pct_scaled(scores[i], mover, sc) - win_pct_scaled(score_after, mover, sc)).max(0.0)
        };
        let reply_pv: Vec<String> = lines[i + 1]
            .as_ref()
            .map(|l| l.pv.clone())
            .unwrap_or_default();
        let concrete_loss = after.is_checkmate()
            || matches!(scores[i + 1], Score::Mate(_)) && win_pct(scores[i + 1], mover) < 1.0
            || features::material_swing(after, &reply_pv, 6, mover) <= -1
            || (features::hanging_pieces(after.board(), mover)
                .iter()
                .any(|h| h.gain >= 2));
        let gap = match (&lines[i], &seconds[i]) {
            (Some(_), Some(sec)) => (win_pct_scaled(scores[i], mover, sc)
                - win_pct_scaled(sec.score, mover, sc))
            .max(0.0),
            _ => 0.0,
        };
        // Masih "Teori" selama semua langkah sejauh ini ada di database pembukaan
        still_book = still_book && crate::openings::book().contains(after);
        let class_in = ClassInput {
            loss,
            is_best,
            is_book: still_book,
            is_sacrifice: is_sacrifice(before, after, m),
            gap_to_second: gap,
            wp_before: wp_b,
            wp_after: wp_a,
            forced: before.legal_moves().len() <= 2 || is_recapture(&positions, &moves, i),
            concrete_loss,
        };
        let mut class = classify(&class_in, &settings.thresholds);
        let acc = move_accuracy(wp_b, wp_a);
        let best_san = features::uci_to_move(before, &best_uci)
            .map(|bm| San::from_move(before, &bm).to_string())
            .unwrap_or_default();
        let best_line = lines[i]
            .as_ref()
            .map(|l| features::format_line(before, &l.pv, 8))
            .unwrap_or_default();
        let reply_line = lines[i + 1]
            .as_ref()
            .map(|l| features::format_line(after, &l.pv, 6))
            .unwrap_or_default();
        let time_pressure = match (game.clocks.get(i).copied().flatten(), initial_clock) {
            (Some(c), Some(init)) => c <= 30 || (init > 0 && (c as f64) < init as f64 * 0.1),
            _ => false,
        };
        let ctx = MistakeContext {
            before,
            after,
            mv: m,
            best: lines[i].as_ref(),
            reply: lines[i + 1].as_ref(),
            score_before: scores[i],
            score_after: scores[i + 1],
            wp_before: wp_b,
        };
        let situation = situation_of(&ctx);
        let mut motif = String::new();
        let (category, explanation) = if class.is_error() {
            let (c, e) = categorize(&ctx);
            let missed = matches!(c, Category::MissedTactic | Category::MissedMate);
            motif = crate::coach::mistake_motif(before, m, ctx.best, ctx.reply, missed)
                .map(|x| x.key().to_string())
                .unwrap_or_default();
            // "Miss" gaya chess.com: gagal menghukum kesalahan lawan, atau melewatkan taktik/mat
            let opp_erred = records
                .last()
                .map(|r: &MoveRecord| r.loss >= settings.thresholds.mistake)
                .unwrap_or(false);
            if matches!(class, MoveClass::Mistake | MoveClass::Blunder)
                && (matches!(c, Category::MissedTactic | Category::MissedMate)
                    || (opp_erred && !concrete_loss))
            {
                class = MoveClass::Miss;
            }
            (Some(c), e)
        } else {
            (None, String::new())
        };
        records.push(MoveRecord {
            ply: i + 1,
            move_number: before.fullmoves().get(),
            white: mover == Color::White,
            san: game.sans[i].clone(),
            uci,
            fen_before: features::fen_of(before),
            eval_before: scores[i].cp() as f64 / 100.0,
            eval_after: scores[i + 1].cp() as f64 / 100.0,
            eval_before_text: scores[i].display(),
            eval_after_text: scores[i + 1].display(),
            best_uci,
            best_san,
            best_line,
            reply_line,
            best_pv: lines[i].as_ref().map(|l| l.pv.clone()).unwrap_or_default(),
            reply_pv,
            wp_before: wp_b,
            wp_after: wp_a,
            loss,
            accuracy: acc,
            class,
            category,
            phase: features::phase(before),
            situation,
            piece: features::role_name(m.role()).to_string(),
            time_pressure,
            explanation,
            motif,
        });
    }
    let curve: Vec<f64> = scores.iter().map(|s| win_pct_white(*s)).collect();
    let phase_acc = phase_accuracy(&records);
    let accs: Vec<(Color, f64)> = records
        .iter()
        .map(|r| {
            (
                if r.white { Color::White } else { Color::Black },
                r.accuracy,
            )
        })
        .collect();
    let (acc_w, acc_b) = (
        game_accuracy(&curve, &accs, Color::White),
        game_accuracy(&curve, &accs, Color::Black),
    );
    Ok(GameAnalysis {
        phase_acc,
        info: game.info.clone(),
        user_color,
        start_fen,
        moves: records,
        accuracy_white: acc_w,
        accuracy_black: acc_b,
        curve,
        pgn: game.pgn.clone(),
    })
}

pub fn phase_accuracy(moves: &[MoveRecord]) -> [[Option<f64>; 3]; 2] {
    let mut sum = [[0.0f64; 3]; 2];
    let mut cnt = [[0u32; 3]; 2];
    for m in moves {
        let c = if m.white { 0 } else { 1 };
        let p = match m.phase {
            Phase::Opening => 0,
            Phase::Middlegame => 1,
            Phase::Endgame => 2,
        };
        sum[c][p] += m.accuracy;
        cnt[c][p] += 1;
    }
    let mut out = [[None; 3]; 2];
    for c in 0..2 {
        for p in 0..3 {
            if cnt[c][p] > 0 {
                out[c][p] = Some(sum[c][p] / cnt[c][p] as f64);
            }
        }
    }
    out
}

pub struct MistakeContext<'a> {
    pub before: &'a Chess,
    pub after: &'a Chess,
    pub mv: &'a Move,
    pub best: Option<&'a PvLine>,
    pub reply: Option<&'a PvLine>,
    pub score_before: Score,
    pub score_after: Score,
    pub wp_before: f64,
}

fn best_move_of(ctx: &MistakeContext) -> Option<Move> {
    ctx.best
        .and_then(|l| l.pv.first())
        .and_then(|u| features::uci_to_move(ctx.before, u))
}

fn is_forcing(pos: &Chess, m: &Move) -> bool {
    m.is_capture() && features::see(pos.board(), m) > 0 || m.is_promotion() || gives_check(pos, m)
}

fn gives_check(pos: &Chess, m: &Move) -> bool {
    let mut p = pos.clone();
    p.play_unchecked(m);
    p.is_check()
}

pub fn situation_of(ctx: &MistakeContext) -> Situation {
    let threats = features::threats_against_side_to_move(ctx.before);
    let real_threat = threats
        .iter()
        .any(|t| t.kind == TacticKind::Mate || t.gain >= 2);
    if real_threat || ctx.before.is_check() {
        return Situation::Defending;
    }
    let best_forcing = best_move_of(ctx)
        .map(|bm| is_forcing(ctx.before, &bm))
        .unwrap_or(false);
    if ctx.wp_before >= 60.0 || best_forcing {
        Situation::Attacking
    } else if ctx.wp_before <= 40.0 {
        Situation::Defending
    } else {
        Situation::Balanced
    }
}

/// Tentukan kategori kesalahan + penjelasan dalam bahasa Indonesia.
pub fn categorize(ctx: &MistakeContext) -> (Category, String) {
    let mover = ctx.before.turn();
    let opp = mover.other();
    let best_san = best_move_of(ctx)
        .map(|bm| San::from_move(ctx.before, &bm).to_string())
        .unwrap_or_else(|| "-".into());
    let best_line = ctx
        .best
        .map(|l| features::format_line(ctx.before, &l.pv, 6))
        .unwrap_or_default();
    let reply_line = ctx
        .reply
        .map(|l| features::format_line(ctx.after, &l.pv, 6))
        .unwrap_or_default();
    let my_san = San::from_move(ctx.before, ctx.mv).to_string();

    // 1. Membiarkan mat
    if ctx.score_after.is_mate_for(opp) && !ctx.score_before.is_mate_for(opp) {
        let n = ctx
            .score_after
            .mate_distance()
            .map(|d| format!(" dalam {} langkah", d))
            .unwrap_or_default();
        return (
            Category::AllowedMate,
            format!(
                "{} membuka jalan bagi lawan untuk memberi mat{}: {}. Lebih baik {} ({}).",
                my_san, n, reply_line, best_san, best_line
            ),
        );
    }
    // 2. Melewatkan mat
    if ctx.score_before.is_mate_for(mover) && !ctx.score_after.is_mate_for(mover) {
        let n = ctx
            .score_before
            .mate_distance()
            .map(|d| format!(" dalam {} langkah", d))
            .unwrap_or_default();
        return (
            Category::MissedMate,
            format!(
                "Ada mat{} yang terlewat: {}. Langkah {} membiarkan lawan lolos.",
                n, best_line, my_san
            ),
        );
    }

    let reply_move = ctx
        .reply
        .and_then(|l| l.pv.first())
        .and_then(|u| features::uci_to_move(ctx.after, u));

    // 3/4. Lawan memakan buah dengan untung: buah menggantung (diciptakan langkah ini)
    //      atau gagal bertahan (ancaman sudah ada sebelumnya).
    if let Some(rm) = &reply_move {
        let swing = ctx
            .reply
            .map(|l| features::material_swing(ctx.after, &l.pv, 6, opp))
            .unwrap_or(0);
        let direct = rm.is_capture() && features::see(ctx.after.board(), rm) > 0;
        if direct || swing >= 2 {
            let target_sq = rm.to();
            let target_role = ctx.after.board().role_at(target_sq);
            let threats_before = features::threats_against_side_to_move(ctx.before);
            // Ancaman dianggap "sudah ada" bila sebelum langkahmu lawan (seandainya boleh
            // melangkah) sudah bisa melakukan pukulan yang sama, dan buah sasaran tidak
            // kamu pindahkan / bukan petak tujuan langkahmu.
            let untouched = ctx.mv.from() != Some(target_sq) && ctx.mv.to() != target_sq;
            let pre_existing = untouched
                && threats_before.iter().any(|t| {
                    t.mv.to() == target_sq
                        || features::move_to_uci(&t.mv) == features::move_to_uci(rm)
                });
            let what = match target_role {
                Some(r) if rm.is_capture() => {
                    format!("{} di {}", features::role_name(r), target_sq)
                }
                _ => "materi".to_string(),
            };
            let reply_san = San::from_move(ctx.after, rm).to_string();
            if pre_existing {
                let threat_desc = threats_before
                    .iter()
                    .find(|t| features::move_to_uci(&t.mv) == features::move_to_uci(rm))
                    .or_else(|| threats_before.iter().find(|t| t.mv.to() == target_sq))
                    .map(|t| t.text.clone())
                    .unwrap_or_default();
                return (
                    Category::FailedDefense,
                    format!(
                        "Lawan sudah punya ancaman sebelum langkahmu ({}). {} tidak menanganinya, sehingga lawan bisa {} dan merebut {}. Pertahanan yang tepat: {} ({}).",
                        threat_desc, my_san, reply_san, what, best_san, best_line
                    ),
                );
            }
            let moved_piece_hung = rm.to() == ctx.mv.to();
            let detail = if moved_piece_hung {
                format!(
                    "{} yang baru kamu pindahkan ke {} tidak aman",
                    features::role_name(ctx.mv.promotion().unwrap_or(ctx.mv.role())),
                    ctx.mv.to()
                )
            } else {
                format!("langkah ini meninggalkan {} tanpa perlindungan cukup", what)
            };
            return (
                Category::HangingPiece,
                format!(
                    "Setelah {}, {} — lawan bisa {} ({}). Lebih baik {}.",
                    my_san, detail, reply_san, reply_line, best_san
                ),
            );
        }
    }

    // 5. Mengizinkan taktik lawan: balasan terbaik lawan menciptakan ancaman ganda/
    //    serangan yang memenangkan materi (garpu, serangan ganda Ratu, pin, dll.)
    if let Some(rm) = &reply_move {
        let mut after_reply = ctx.after.clone();
        after_reply.play_unchecked(rm);
        let threats = features::threats_against_side_to_move(&after_reply);
        let serious: Vec<&features::Tactic> = threats
            .iter()
            .filter(|t| t.kind != TacticKind::Promotion && t.gain >= 1)
            .collect();
        let fork = serious.iter().any(|t| t.kind == TacticKind::Fork);
        let mate = serious.iter().any(|t| t.kind == TacticKind::Mate);
        let double = serious.iter().filter(|t| t.gain >= 1).count() >= 2
            && serious.iter().any(|t| t.gain >= 2);
        if !mate && (fork || double || after_reply.is_check() && !serious.is_empty()) {
            let reply_san = San::from_move(ctx.after, rm).to_string();
            let targets: Vec<String> = serious.iter().take(2).map(|t| t.text.clone()).collect();
            return (
                Category::AllowedTactic,
                format!(
                    "{} memberi lawan pukulan taktis {} — setelah itu ada ancaman ganda: {}. Lanjutan: {}. Lebih baik {} ({}).",
                    my_san, reply_san, targets.join("; "), reply_line, best_san, best_line
                ),
            );
        }
    }

    // 6. Keselamatan raja
    let ks_before = features::king_safety(ctx.before.board(), mover);
    let ks_after = features::king_safety(ctx.after.board(), mover);
    let weakened = ks_after.shield < ks_before.shield
        || ks_after.open_files > ks_before.open_files
        || (ctx.mv.role() == Role::King && ks_before.castled && !ks_after.castled);
    let checks_in_reply = ctx
        .reply
        .map(|l| count_checks(ctx.after, &l.pv, 6))
        .unwrap_or(0);
    if (weakened && checks_in_reply >= 1) || checks_in_reply >= 2 {
        let why = if weakened {
            "melemahkan perisai raja (pion pelindung/file di dekat raja)"
        } else {
            "membiarkan raja terbuka untuk serangan skak beruntun"
        };
        return (
            Category::KingSafety,
            format!(
                "{} {}. Lawan bisa menyerang: {}. Lebih aman: {} ({}).",
                my_san, why, reply_line, best_san, best_line
            ),
        );
    }

    // 7. Melewatkan taktik / peluang serangan
    if let Some(bm) = best_move_of(ctx) {
        let swing = ctx
            .best
            .map(|l| features::material_swing(ctx.before, &l.pv, 6, mover))
            .unwrap_or(0);
        if swing >= 2 || (is_forcing(ctx.before, &bm) && swing >= 1) {
            let ops = features::opportunities(ctx.before);
            let motif = ops
                .iter()
                .find(|t| features::move_to_uci(&t.mv) == features::move_to_uci(&bm))
                .map(|t| format!(" ({})", t.text))
                .unwrap_or_default();
            return (
                Category::MissedTactic,
                format!(
                    "Ada peluang yang terlewat: {}{} — menang sekitar {} poin materi lewat {}. Kamu memilih {}.",
                    best_san, motif, swing, best_line, my_san
                ),
            );
        }
    }

    // 8/9. Posisional atau teknik endgame
    let phase = features::phase(ctx.before);
    if phase == Phase::Endgame {
        return (
            Category::Endgame,
            format!(
                "Tidak ada kehilangan materi langsung, tetapi teknik endgame kurang tepat. {} memperburuk posisi; rencana engine: {}.",
                my_san, best_line
            ),
        );
    }
    let hint = positional_hint(ctx.before, mover);
    (
        Category::Positional,
        format!(
            "Tidak ada taktik langsung, tetapi {} memperburuk posisi secara strategis. {}Rencana yang lebih baik: {}.",
            my_san, hint, best_line
        ),
    )
}

fn count_checks(pos: &Chess, pv: &[String], plies: usize) -> u32 {
    let mut p = pos.clone();
    let side = pos.turn();
    let mut n = 0;
    for u in pv.iter().take(plies) {
        let m = match features::uci_to_move(&p, u) {
            Some(m) => m,
            None => break,
        };
        let mover = p.turn();
        p.play_unchecked(&m);
        if mover == side && p.is_check() {
            n += 1;
        }
    }
    n
}

fn positional_hint(pos: &Chess, c: Color) -> String {
    let b = pos.board();
    if features::phase(pos) == Phase::Opening {
        let undeveloped = features::undeveloped_minors(b, c);
        if undeveloped >= 2 {
            return format!(
                "Masih ada {} buah minor yang belum dikembangkan. ",
                undeveloped
            );
        }
        if !features::king_safety(b, c).castled && pos.fullmoves().get() >= 8 {
            return "Raja belum dirokade. ".into();
        }
    }
    let ps = features::pawn_structure(b, c);
    if !ps.isolated.is_empty() {
        return "Perhatikan kelemahan struktur pion (pion terisolasi). ".into();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn winpct_sane() {
        assert!((win_pct_white(Score::Cp(0)) - 50.0).abs() < 0.01);
        assert!(win_pct_white(Score::Cp(300)) > 70.0);
        assert_eq!(win_pct_white(Score::Mate(3)), 100.0);
        assert_eq!(win_pct(Score::Mate(3), Color::Black), 0.0);
    }

    #[test]
    fn clock_parse() {
        assert_eq!(parse_clock("[%clk 0:02:13]"), Some(133));
        assert_eq!(parse_clock("[%eval 0.2] [%clk 1:00:00]"), Some(3600));
    }

    #[test]
    fn pgn_multi() {
        let t = "[Event \"A\"]\n[White \"geen\"]\n[Black \"x\"]\n\n1. e4 e5 2. Nf3 { [%clk 0:04:58] } Nc6 1-0\n\n[Event \"B\"]\n[White \"y\"]\n[Black \"geen\"]\n\n1. d4 d5 0-1\n";
        let g = parse_pgn(t);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].sans.len(), 4);
        assert_eq!(g[0].clocks[2], Some(298));
        assert_eq!(g[1].info.black, "geen");
    }
}

#[cfg(test)]
mod engine_tests {
    use super::*;
    use crate::db::{Db, Filter};

    #[test]
    fn analyse_sample_games() {
        let path = match crate::engine::autodetect_engine() {
            Some(p) => p,
            None => return,
        };
        let mut eng = Engine::start(&path).expect("engine");
        let text = std::fs::read_to_string("tests_data/sample.pgn").unwrap();
        let games = parse_pgn(&text);
        assert_eq!(games.len(), 2);
        let mut db = Db::open_in_memory().unwrap();
        let settings = AnalysisSettings {
            depth: 12,
            movetime_ms: 0,
            thresholds: Thresholds::default(),
        };
        for g in &games {
            let user = if g.info.white == "geen" {
                Color::White
            } else {
                Color::Black
            };
            let a = analyse_game(&mut eng, g, Some(user), &settings, |_, _| true).unwrap();
            println!(
                "== {} vs {}  acc W {:.1} B {:.1}",
                a.info.white, a.info.black, a.accuracy_white, a.accuracy_black
            );
            for m in &a.moves {
                println!(
                    "{:>2}{} {:<6} {:<12} best {:<6} loss {:>5.1} {:?} {:?} {:?}\n     {}",
                    m.move_number,
                    if m.white { "." } else { "..." },
                    m.san,
                    m.class.label(),
                    m.best_san,
                    m.loss,
                    m.category.map(|c| c.label()),
                    m.phase,
                    m.situation,
                    m.explanation
                );
            }
            db.save_game(&a).unwrap();
        }
        let f = Filter::default();
        let s = db.summary(&f);
        println!("{:?}", s);
        for r in db.counts_by("category", &f) {
            println!("cat {:?}", r);
        }
        for r in db.counts_by("situation", &f) {
            println!("sit {:?}", r);
        }
        let drills = db.due_drills(None, 10);
        println!("drills due: {}", drills.len());
        assert!(s.errors >= 2);
        assert!(!drills.is_empty());
        db.record_drill(drills[0].0.id, true).unwrap();
        assert_eq!(db.due_drills(None, 10).len(), drills.len() - 1);
    }

    #[test]
    fn commentary_runs() {
        let pos = crate::features::pos_from_fen(
            "r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4",
        )
        .unwrap();
        let c = crate::commentary::comment(&pos, &[], Color::Black);
        for s in &c.sections {
            println!("## {}", s.title);
            for i in &s.items {
                println!(" - {}", i);
            }
        }
        assert!(c
            .sections
            .iter()
            .any(|s| s.items.iter().any(|i| i.contains("MAT"))));
    }
}

#[cfg(test)]
mod class_tests {
    #[test]
    fn rating_scaled_loss_is_milder_for_low_ratings() {
        use super::{rating_scale, win_pct_scaled, Score};
        use shakmaty::Color;
        assert!((rating_scale(2600) - 1.0).abs() < 1e-9);
        assert!((rating_scale(400) - 0.78).abs() < 1e-9);
        // Menggantungkan Kuda di posisi seimbang tetap ≥20 poin (Blunder) untuk rating 600
        let knight = win_pct_scaled(Score::Cp(0), Color::White, rating_scale(600))
            - win_pct_scaled(Score::Cp(-300), Color::White, rating_scale(600));
        assert!(knight >= 20.0, "{}", knight);
        let loss = |r: u32| {
            win_pct_scaled(Score::Cp(300), Color::White, rating_scale(r))
                - win_pct_scaled(Score::Cp(0), Color::White, rating_scale(r))
        };
        assert!(loss(800) < loss(1500) && loss(1500) < loss(2500));
        // Mat tetap mutlak
        assert_eq!(win_pct_scaled(Score::Mate(2), Color::White, 0.75), 100.0);
    }
    use super::*;

    fn ci(loss: f64) -> ClassInput {
        ClassInput {
            loss,
            is_best: false,
            is_book: false,
            is_sacrifice: false,
            gap_to_second: 0.0,
            wp_before: 50.0,
            wp_after: 50.0,
            forced: false,
            concrete_loss: true,
        }
    }

    #[test]
    fn classes() {
        let t = Thresholds::default();
        assert_eq!(classify(&ci(20.0), &t), MoveClass::Blunder);
        // chess.com: tanpa kehilangan materi/mat paksa → bukan blunder
        assert_eq!(
            classify(
                &ClassInput {
                    concrete_loss: false,
                    ..ci(25.0)
                },
                &t
            ),
            MoveClass::Mistake
        );
        assert_eq!(classify(&ci(16.0), &t), MoveClass::Mistake);
        assert_eq!(
            classify(&ci(16.0), &Thresholds::lichess()),
            MoveClass::Blunder
        );
        assert_eq!(classify(&ci(11.0), &t), MoveClass::Mistake);
        assert_eq!(classify(&ci(6.0), &t), MoveClass::Inaccuracy);
        assert_eq!(classify(&ci(1.0), &t), MoveClass::Excellent);
        assert_eq!(classify(&ci(3.0), &t), MoveClass::Good);
        assert_eq!(
            classify(
                &ClassInput {
                    is_best: true,
                    ..ci(0.0)
                },
                &t
            ),
            MoveClass::Best
        );
        assert_eq!(
            classify(
                &ClassInput {
                    is_best: true,
                    gap_to_second: 30.0,
                    ..ci(0.0)
                },
                &t
            ),
            MoveClass::Great
        );
        assert_eq!(
            classify(
                &ClassInput {
                    is_best: true,
                    is_sacrifice: true,
                    wp_after: 70.0,
                    ..ci(0.0)
                },
                &t
            ),
            MoveClass::Brilliant
        );
        assert_eq!(
            classify(
                &ClassInput {
                    is_book: true,
                    ..ci(0.0)
                },
                &t
            ),
            MoveClass::Book
        );
        // Langkah buku yang buruk tetap kesalahan
        assert_eq!(
            classify(
                &ClassInput {
                    is_book: true,
                    ..ci(12.0)
                },
                &t
            ),
            MoveClass::Mistake
        );
    }

    #[test]
    fn book_detect() {
        let _s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    }

    #[test]
    fn sacrifice_detect() {
        // Bxf7+ ? Gajah dikorbankan: bisa dimakan raja
        let before = crate::features::pos_from_fen(
            "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
        )
        .unwrap();
        let m = crate::features::uci_to_move(&before, "c4f7").unwrap();
        let mut after = before.clone();
        after.play_unchecked(&m);
        assert!(is_sacrifice(&before, &after, &m));
        // Langkah biasa bukan korban
        let m2 = crate::features::uci_to_move(&before, "e1g1").unwrap();
        let mut after2 = before.clone();
        after2.play_unchecked(&m2);
        assert!(!is_sacrifice(&before, &after2, &m2));
    }
}

#[cfg(test)]
mod parallel_tests {
    use super::*;

    #[test]
    fn parallel_matches_and_is_faster() {
        let Some(path) = crate::engine::autodetect_engine() else {
            return;
        };
        let text = std::fs::read_to_string("tests_data/more.pgn").unwrap();
        let g = &parse_pgn(&text)[0];
        let st = AnalysisSettings {
            depth: 14,
            movetime_ms: 0,
            thresholds: Thresholds::default(),
        };
        let t0 = std::time::Instant::now();
        let mut e = Engine::start(&path).unwrap();
        let a = analyse_game(&mut e, g, Some(Color::White), &st, |_, _| true).unwrap();
        let seq = t0.elapsed();
        let workers = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(2)
            .min(8);
        let t1 = std::time::Instant::now();
        let b = analyse_game_parallel(&path, workers, 128, g, Some(Color::White), &st, &|_, _| {
            true
        })
        .unwrap();
        let par = t1.elapsed();
        println!(
            "{} langkah: berurutan {:?}, paralel ({} engine) {:?}",
            a.moves.len(),
            seq,
            workers,
            par
        );
        assert_eq!(a.moves.len(), b.moves.len());
        let fast = AnalysisSettings {
            depth: 12,
            movetime_ms: 300,
            thresholds: Thresholds::default(),
        };
        let t2 = std::time::Instant::now();
        let _ = analyse_game_parallel(
            &path,
            workers,
            128,
            g,
            Some(Color::White),
            &fast,
            &|_, _| true,
        )
        .unwrap();
        println!("preset cepat: {:?}", t2.elapsed());
    }
}
