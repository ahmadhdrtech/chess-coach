//! Ekspor hasil Game Review ke Word (.docx) dan PDF.
//!
//! Isi dokumen:
//!  Halaman 1 — judul & info partai, "Yang harus diperhatikan", daftar isi (bisa diklik)
//!  1. Ringkasan partai: kartu akurasi & klasifikasi, akurasi per fase, grafik peluang menang
//!  2. Ringkasan pelatih: kelemahan utama, fase terlemah, pola tersering, titik balik
//!  3. Momen penting (sisi sesuai pilihan fokus: saya / lawan / keduanya): dua diagram + situasi,
//!     apa yang terjadi, langkah yang lebih baik dengan variasi yang dijelaskan, pelajaran
//!  4. Langkah demi langkah: diagram setiap langkah, dikelompokkan per 10 langkah
//!  5. Notasi partai berwarna
//!
//! Isi dibangun sekali sebagai daftar `Block`, lalu ditulis oleh `write_docx` / `write_pdf`.
//! PDF dirender dua kali: putaran pertama mencatat nomor halaman tiap bagian, putaran kedua mengisi
//! daftar isi; lalu lopdf menambahkan tautan pada daftar isi dan bookmark di panel samping.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use shakmaty::{san::San, Chess, Color, Move, Position};

use crate::analysis::{GameAnalysis, MoveClass, MoveRecord, REVIEW_CLASSES};
use crate::coach;
use crate::explain;
use crate::features;
use crate::render::{self, BoardArrow, BoardSpec, ClassRow, Image, Rgba};

pub type Rgb = [u8; 3];

#[derive(Clone)]
pub struct Run {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub color: Option<Rgb>,
    /// ukuran font (pt); None = bawaan
    pub size: Option<f32>,
}

impl Run {
    pub fn t(s: impl Into<String>) -> Run {
        Run {
            text: s.into(),
            bold: false,
            italic: false,
            color: None,
            size: None,
        }
    }
    pub fn b(s: impl Into<String>) -> Run {
        Run {
            bold: true,
            ..Run::t(s)
        }
    }
    pub fn c(mut self, c: Rgb) -> Run {
        self.color = Some(c);
        self
    }
    pub fn i(mut self) -> Run {
        self.italic = true;
        self
    }
    pub fn sz(mut self, s: f32) -> Run {
        self.size = Some(s);
        self
    }
    fn same_style(&self, o: &Run) -> bool {
        self.bold == o.bold
            && self.italic == o.italic
            && self.color == o.color
            && self.size == o.size
    }
}

pub struct Pic {
    pub img: Image,
    pub width_mm: f32,
}

pub struct Cell {
    pub pic: Option<Pic>,
    pub paras: Vec<Vec<Run>>,
}

pub enum Block {
    Title(String),
    /// Judul bagian. level 1 = bab, 2 = sub-bab. `id` = tujuan tautan daftar isi.
    H {
        level: u8,
        text: String,
        color: Rgb,
        id: Option<String>,
    },
    Para(Vec<Run>),
    Bullet(Vec<Run>),
    /// Label kecil berwarna di dalam momen ("SITUASI DI PAPAN", dst.)
    Label(String, Rgb),
    /// Kotak penekanan dengan garis warna di kiri
    Callout {
        color: Rgb,
        title: String,
        body: Vec<Vec<Run>>,
    },
    Picture(Pic),
    /// Tabel tanpa garis: sel berisi gambar + paragraf
    Grid {
        cols: usize,
        cells: Vec<Cell>,
    },
    Rule(Rgb),
    PageBreak,
    /// Pindah halaman bila sisa ruang kurang dari N mm (PDF) — agar judul tidak yatim
    Keep(f32),
    /// Tempat daftar isi
    Toc,
    /// Sampul satu halaman penuh
    Cover(Pic),
}

pub const INK: Rgb = [0x22, 0x22, 0x22];
pub const DIM: Rgb = [0x6b, 0x6b, 0x6b];
pub const GREEN: Rgb = [0x2f, 0x7d, 0x22];
pub const RED: Rgb = [0xc0, 0x33, 0x2c];
pub const ORANGE: Rgb = [0xc8, 0x6a, 0x10];
pub const BLUE: Rgb = [0x2f, 0x6f, 0xa8];
pub const BRAND: Rgb = [0x5d, 0x86, 0x35];

pub fn class_rgb(c: MoveClass) -> Rgb {
    match c {
        MoveClass::Brilliant => [27, 172, 166],
        MoveClass::Great => [72, 124, 168],
        MoveClass::Best => [96, 150, 48],
        MoveClass::Excellent => [86, 150, 68],
        MoveClass::Good => [110, 140, 100],
        MoveClass::Book => [160, 126, 90],
        MoveClass::Inaccuracy => [196, 150, 0],
        MoveClass::Mistake => [224, 118, 30],
        MoveClass::Miss => [228, 96, 72],
        MoveClass::Blunder => [210, 40, 40],
    }
}

fn rgba(c: Rgb, a: u8) -> Rgba {
    [c[0], c[1], c[2], a]
}

fn tint(c: Rgb) -> Rgb {
    [
        (c[0] as u16 * 2 / 10 + 255 * 8 / 10) as u8,
        (c[1] as u16 * 2 / 10 + 255 * 8 / 10) as u8,
        (c[2] as u16 * 2 / 10 + 255 * 8 / 10) as u8,
    ]
}

fn mover_of(m: &MoveRecord) -> Color {
    if m.white {
        Color::White
    } else {
        Color::Black
    }
}

fn move_label(m: &MoveRecord) -> String {
    format!(
        "{}{} {}",
        m.move_number,
        if m.white { "." } else { "..." },
        m.san
    )
}

/// Variasi UCI → daftar langkah.
fn pv_moves(pos: &Chess, pv: &[String], n: usize) -> Vec<Move> {
    let mut p = pos.clone();
    let mut out = Vec::new();
    for u in pv.iter().take(n) {
        match features::uci_to_move(&p, u) {
            Some(m) => {
                p.play_unchecked(&m);
                out.push(m);
            }
            None => break,
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Penekanan otomatis
// ---------------------------------------------------------------------------

/// Nada kalimat: menentukan warna kata kunci.
#[derive(Clone, Copy, PartialEq)]
pub enum Tone {
    /// Hanya notasi langkah & angka materi yang ditebalkan
    Neutral,
    /// Bahaya untuk pembaca (ancaman lawan, kesalahan): kata kunci merah
    Danger,
    /// Menguntungkan pembaca (rencana yang benar): kata kunci hijau
    Good,
}

fn is_san(w: &str) -> bool {
    let w = w.trim_end_matches(['+', '#', '!', '?']);
    if w == "O-O" || w == "O-O-O" {
        return true;
    }
    let b: Vec<char> = w.chars().collect();
    if b.len() < 2 || b.len() > 7 {
        return false;
    }
    let mut i = 0;
    if "KQRBN".contains(b[0]) {
        i = 1;
    }
    // sisa: [a-h]?[1-8]?x?[a-h][1-8](=[QRBN])?
    let rest: String = b[i..].iter().collect();
    let rest = match rest.split_once('=') {
        Some((r, p)) => {
            if p.len() != 1 || !"QRBN".contains(p) {
                return false;
            }
            r.to_string()
        }
        None => rest,
    };
    let r: Vec<char> = rest.chars().collect();
    if r.len() < 2 {
        return false;
    }
    let (f, k) = (r[r.len() - 2], r[r.len() - 1]);
    if !('a'..='h').contains(&f) || !('1'..='8').contains(&k) {
        return false;
    }
    let pre: Vec<char> = r[..r.len() - 2]
        .iter()
        .copied()
        .filter(|c| *c != 'x')
        .collect();
    if r[..r.len() - 2].iter().filter(|c| **c == 'x').count() > 1 || pre.len() > 2 {
        return false;
    }
    pre.iter()
        .all(|c| ('a'..='h').contains(c) || ('1'..='8').contains(c))
}

const DANGER_WORDS: &[&str] = &[
    "mengancam",
    "ancaman",
    "terancam",
    "menggantung",
    "kehilangan",
    "rugi",
    "mat",
    "skakmat",
    "perhatian",
    "garpu",
    "paku",
    "tusuk",
    "sate",
    "tersingkap",
    "menyerahkan",
    "terbuka",
    "lemah",
    "pergi",
];
const GOOD_WORDS: &[&str] = &[
    "menangkis",
    "aman",
    "untung",
    "mengancam",
    "skak",
    "mat",
    "skakmat",
    "garpu",
    "paku",
    "menang",
    "menyelamatkan",
];

/// Ubah kalimat biasa menjadi run dengan penekanan: notasi langkah tebal, angka materi tebal,
/// kata kunci berwarna sesuai nada.
pub fn emph(text: &str, tone: Tone, size: f32) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::new();
    let pieces: Vec<&str> = text.split_inclusive(' ').collect();
    let cores: Vec<String> = pieces
        .iter()
        .map(|p| {
            p.trim()
                .trim_start_matches(['(', '"', '\''])
                .trim_end_matches([',', ';', ':', '.', ')', '"', '\''])
                .to_string()
        })
        .collect();
    for (k, piece) in pieces.iter().enumerate() {
        let core = &cores[k];
        let lower = core.to_lowercase();
        let prev_num = k > 0
            && (cores[k - 1].starts_with('±')
                || cores[k - 1].starts_with('+')
                || cores[k - 1].starts_with('−'));
        let mut r = Run::t(*piece).sz(size);
        if is_san(core)
            || core.starts_with('±')
            || (core.len() > 1
                && core.starts_with('+')
                && core[1..].chars().all(|c| c.is_ascii_digit() || c == '.'))
        {
            r.bold = true;
        } else if prev_num && (lower == "poin" || lower == "petak") {
            r.bold = true;
        } else if lower == "berujung" && cores.get(k + 1).map(|x| x == "MAT").unwrap_or(false) {
            r.bold = true;
            r.color = Some(if tone == Tone::Good { GREEN } else { RED });
        } else if core == "MAT" || core == "PERHATIAN" || core == "SKAKMAT" {
            r.bold = true;
            r.color = Some(if tone == Tone::Good { GREEN } else { RED });
        } else if tone == Tone::Danger
            && (DANGER_WORDS.contains(&lower.as_str())
                || (lower == "tak" && cores.get(k + 1).map(|x| x == "terjaga").unwrap_or(false))
                || lower == "terjaga"
                    && k > 0
                    && (cores[k - 1] == "tak" || cores[k - 1] == "kurang"))
        {
            r.bold = true;
            r.color = Some(RED);
        } else if tone == Tone::Good && GOOD_WORDS.contains(&lower.as_str()) {
            r.bold = true;
            r.color = Some(GREEN);
        }
        // gabungkan dengan run sebelumnya bila gayanya sama
        if let Some(last) = out.last_mut() {
            if last.same_style(&r) {
                last.text.push_str(&r.text);
                continue;
            }
        }
        out.push(r);
    }
    out
}

// ---------------------------------------------------------------------------
// Opsi
// ---------------------------------------------------------------------------

/// Sisi yang dianalisis di momen penting & ringkasan pelatih.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Focus {
    Me,
    Opponent,
    Both,
}

impl Focus {
    pub fn from_u8(v: u8) -> Focus {
        match v {
            1 => Focus::Opponent,
            2 => Focus::Both,
            _ => Focus::Me,
        }
    }
    pub fn to_u8(self) -> u8 {
        match self {
            Focus::Me => 0,
            Focus::Opponent => 1,
            Focus::Both => 2,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Focus::Me => "Saya",
            Focus::Opponent => "Lawan",
            Focus::Both => "Keduanya",
        }
    }
    /// Warna yang dianalisis. Bila warna pengguna tidak diketahui, selalu kedua sisi.
    pub fn sides(self, user: Option<Color>) -> Vec<Color> {
        match (self, user) {
            (Focus::Me, Some(c)) => vec![c],
            (Focus::Opponent, Some(c)) => vec![!c],
            _ => vec![Color::White, Color::Black],
        }
    }
    pub fn includes(self, user: Option<Color>, c: Color) -> bool {
        self.sides(user).contains(&c)
    }
}

/// Opsi ekspor.
pub struct Options {
    /// Sertakan diagram untuk SETIAP langkah (bab "Langkah demi langkah")
    pub every_move: bool,
    /// Sisi yang dianalisis di "Momen penting" dan ringkasan pelatih
    pub focus: Focus,
    pub standard: String,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            every_move: true,
            focus: Focus::Me,
            standard: "Chess.com".into(),
        }
    }
}

/// Nama sisi untuk kalimat ("Kamu", "Lawan (rina)", "Putih (rina)").
fn side_name(a: &GameAnalysis, c: Color) -> String {
    let name = if c == Color::White {
        &a.info.white
    } else {
        &a.info.black
    };
    match a.user_color {
        Some(u) if u == c => "Kamu".to_string(),
        Some(_) => format!("Lawan ({})", name),
        None => format!("{} ({})", features::color_name(c), name),
    }
}

// ---------------------------------------------------------------------------
// Isi dokumen
// ---------------------------------------------------------------------------

/// Susun isi dokumen review.
pub fn build(a: &GameAnalysis, opt: &Options) -> Vec<Block> {
    let mut out = Vec::new();
    let flipped = a.user_color == Some(Color::Black);
    let user = a.user_color;
    let info = &a.info;
    let sides = opt.focus.sides(user);

    let start = features::pos_from_fen(&a.start_fen).unwrap_or_default();
    let positions: Vec<Chess> = {
        let mut v = vec![start.clone()];
        let mut p = start.clone();
        for m in &a.moves {
            if let Some(mv) = features::uci_to_move(&p, &m.uci) {
                p.play_unchecked(&mv);
            }
            v.push(p.clone());
        }
        v
    };
    let opening = crate::openings::book()
        .identify(&positions)
        .map(|(o, k)| (format!("{} {}", o.eco, o.name), k));

    // ---------- Sampul ----------
    let final_pos = positions.last().cloned().unwrap_or_default();
    let focus_short = match (opt.focus, user) {
        (_, None) | (Focus::Both, _) => "Kedua pemain".to_string(),
        (Focus::Me, Some(_)) => "Langkahmu".to_string(),
        (Focus::Opponent, Some(_)) => "Langkah lawan".to_string(),
    };
    let date = if info.date.is_empty() || info.date.contains('?') { String::new() } else { info.date.clone() };
    out.push(Block::Cover(Pic {
        img: render::cover_img(
            &render::CoverInfo {
                white: info.white.clone(),
                black: info.black.clone(),
                result: info.result.clone(),
                date: date.clone(),
                opening: opening.as_ref().map(|o| o.0.clone()).unwrap_or_default(),
                moves: a.moves.len().div_ceil(2),
                acc_white: a.accuracy_white,
                acc_black: a.accuracy_black,
                focus: focus_short.clone(),
                standard: opt.standard.clone(),
                version: format!("v{}", env!("CARGO_PKG_VERSION")),
                you: user,
            },
            final_pos.board(),
            flipped,
        ),
        width_mm: 182.0,
    }));
    out.push(Block::PageBreak);

    // ---------- Kata pengantar ----------
    out.push(Block::H {
        level: 1,
        text: "Kata pengantar".into(),
        color: BRAND,
        id: Some("pengantar".into()),
    });
    let who = match user {
        Some(c) => format!("kamu bermain {}", features::color_name(c)),
        None => "kedua pemain dinilai bersama".into(),
    };
    out.push(Block::Para(vec![
        Run::t("Dokumen ini merangkum partai "),
        Run::b(format!("{} vs {}", info.white, info.black)),
        Run::t(format!(
            "{} — {}. Tujuannya bukan menghafal variasi, melainkan melatih kepekaan: melihat ancaman lebih awal, menghitung lebih tepat, dan memilih rencana yang memenangkan partai.",
            if date.is_empty() { String::new() } else { format!(" ({})", date) },
            who
        )),
    ]));
    out.push(Block::Para(vec![Run::t(format!(
        "Setiap langkah dinilai dengan engine catur (Stockfish) memakai standar {}. Fokus analisis: {}.",
        opt.standard,
        focus_short.to_lowercase()
    ))]));
    out.push(Block::Label("CARA MEMBACA DOKUMEN INI".into(), BRAND));
    for (t, d) in [
        ("Bab 1 · Ringkasan partai", " — akurasi, jumlah kesalahan, dan grafik keunggulan dari awal sampai akhir."),
        ("Bab 2 · Ringkasan pelatih", " — kebiasaan yang paling merugikan dan apa yang perlu dilatih."),
        ("Bab 3 · Momen penting", " — posisi kunci: apa yang terjadi, langkah yang lebih baik, dan alasannya langkah demi langkah."),
        ("Bab terakhir · Notasi partai", " — seluruh langkah dengan tanda klasifikasi."),
    ] {
        out.push(Block::Bullet(vec![Run::b(t), Run::t(d)]));
    }
    out.push(Block::Para(vec![
        Run::t("Warna: ").c(DIM).sz(9.0),
        Run::b("hijau").c(GREEN).sz(9.0),
        Run::t(" = langkah yang lebih baik / peluang, ").c(DIM).sz(9.0),
        Run::b("merah").c(RED).sz(9.0),
        Run::t(" = kesalahan dan ancaman lawan, ").c(DIM).sz(9.0),
        Run::b("oranye").c(ORANGE).sz(9.0),
        Run::t(" = hal yang perlu diwaspadai. Di PDF, judul di daftar isi bisa diklik.").c(DIM).sz(9.0),
    ]));
    out.push(Block::PageBreak);

    // ---------- Daftar isi ----------
    out.push(Block::H {
        level: 1,
        text: "Daftar isi".into(),
        color: BRAND,
        id: None,
    });
    out.push(Block::Toc);
    out.push(Block::PageBreak);

    // ---------- 1. Ringkasan partai ----------
    out.push(Block::H {
        level: 1,
        text: "1. Ringkasan partai".into(),
        color: BRAND,
        id: Some("ringkasan".into()),
    });
    if !a.moves.is_empty() && a.moves.iter().all(|m| m.best_pv.is_empty()) {
        out.push(Block::Callout {
            color: ORANGE,
            title: "Review versi lama".into(),
            body: vec![vec![
                Run::t("Penjelasan variasinya terbatas. Tekan ").sz(9.5),
                Run::b("Review ulang").sz(9.5),
                Run::t(" di aplikasi lalu ekspor lagi untuk analisis lengkap.").sz(9.5),
            ]],
        });
    }
    let attention = attention_points(a, &sides);
    if !attention.is_empty() {
        out.push(Block::Callout {
            color: RED,
            title: "Yang harus diperhatikan".into(),
            body: attention,
        });
    }
    let rows: Vec<ClassRow> = REVIEW_CLASSES
        .iter()
        .map(|k| ClassRow {
            label: k.label().to_string(),
            badge: k.badge().to_string(),
            color: rgba(class_rgb(*k), 255),
            white: a.moves.iter().filter(|m| m.white && m.class == *k).count(),
            black: a.moves.iter().filter(|m| !m.white && m.class == *k).count(),
        })
        .collect();
    out.push(Block::Picture(Pic {
        img: render::summary_img(
            &info.white,
            &info.black,
            a.accuracy_white,
            a.accuracy_black,
            &rows,
            user,
            900,
        ),
        width_mm: 140.0,
    }));
    // Akurasi per fase (tabel kecil)
    out.push(Block::Label("AKURASI PER FASE".into(), BRAND));
    let mut cells = vec![
        Cell {
            pic: None,
            paras: vec![vec![Run::b("").sz(9.5)]],
        },
        Cell {
            pic: None,
            paras: vec![vec![Run::b(format!("Putih · {}", info.white)).sz(9.5)]],
        },
        Cell {
            pic: None,
            paras: vec![vec![Run::b(format!("Hitam · {}", info.black)).sz(9.5)]],
        },
    ];
    for (pi, name) in ["Pembukaan", "Middlegame", "Endgame"].iter().enumerate() {
        cells.push(Cell {
            pic: None,
            paras: vec![vec![Run::t(*name).sz(9.5)]],
        });
        let vals: Vec<Option<f64>> = (0..2).map(|c| a.phase_acc[c][pi]).collect();
        let lo = vals.iter().flatten().cloned().fold(f64::MAX, f64::min);
        for v in vals {
            let txt = v.map(|x| format!("{:.0}", x)).unwrap_or_else(|| "–".into());
            let mut r = Run::b(txt).sz(10.0);
            if let Some(x) = v {
                r = r.c(if x < 75.0 {
                    RED
                } else if x >= 90.0 {
                    GREEN
                } else {
                    INK
                });
                if (x - lo).abs() < 0.01 && x < 85.0 {
                    r.text.push_str(" ▼");
                }
            }
            cells.push(Cell {
                pic: None,
                paras: vec![vec![r]],
            });
        }
    }
    out.push(Block::Grid { cols: 3, cells });
    // Grafik
    let marks: Vec<(usize, Rgba)> = a
        .moves
        .iter()
        .filter(|m| {
            m.class.is_error() || matches!(m.class, MoveClass::Brilliant | MoveClass::Great)
        })
        .map(|m| (m.ply, rgba(class_rgb(m.class), 255)))
        .collect();
    out.push(Block::Label("GRAFIK PELUANG MENANG".into(), BRAND));
    out.push(Block::Para(vec![Run::t("Area terang = Putih unggul, gelap = Hitam unggul. Garis berwarna = langkah penting (warna kelas).").c(DIM).sz(8.5)]));
    out.push(Block::Picture(Pic {
        img: render::eval_chart_img(&a.curve, &marks, 1000, 200),
        width_mm: 170.0,
    }));

    // ---------- 2. Ringkasan pelatih ----------
    out.push(Block::Keep(60.0));
    out.push(Block::H {
        level: 1,
        text: "2. Ringkasan pelatih".into(),
        color: BRAND,
        id: Some("pelatih".into()),
    });
    for side in &sides {
        if sides.len() > 1 {
            out.push(Block::Label(side_name(a, *side).to_uppercase(), BRAND));
        }
        for line in coach_summary(a, *side) {
            out.push(Block::Bullet(line));
        }
    }
    if let Some((_, k)) = &opening {
        out.push(Block::Para(vec![Run::t(format!(
            "Pembukaan dikenali sampai langkah ke-{}.",
            k.div_ceil(2)
        ))
        .c(DIM)
        .sz(9.0)]));
    }
    // ---------- 3. Momen penting ----------
    let is_focus = |m: &&MoveRecord| sides.contains(&mover_of(m));
    let mut key: Vec<&MoveRecord> = a
        .moves
        .iter()
        .filter(is_focus)
        .filter(|m| {
            matches!(
                m.class,
                MoveClass::Mistake
                    | MoveClass::Miss
                    | MoveClass::Blunder
                    | MoveClass::Brilliant
                    | MoveClass::Great
            )
        })
        .collect();
    let inacc: Vec<&MoveRecord> = a
        .moves
        .iter()
        .filter(is_focus)
        .filter(|m| m.class == MoveClass::Inaccuracy)
        .collect();
    if key.len() + inacc.len() <= 10 {
        key.extend(inacc);
        key.sort_by_key(|m| m.ply);
    }
    out.push(Block::Keep(150.0));
    out.push(Block::H {
        level: 1,
        text: format!("3. Momen penting ({})", key.len()),
        color: BRAND,
        id: Some("momen".into()),
    });
    out.push(Block::Callout {
        color: BLUE,
        title: "Cara membaca diagram".into(),
        body: vec![
            vec![
                Run::b("Panah warna kelas").sz(9.0),
                Run::t(" = langkah yang dimainkan   ·   ").sz(9.0),
                Run::b("panah hijau ✓").c(GREEN).sz(9.0),
                Run::t(" = langkah terbaik").sz(9.0),
            ],
            vec![
                Run::b("Panah merah bernomor").c(RED).sz(9.0),
                Run::t(" = urutan balasan lawan   ·   ").sz(9.0),
                Run::b("petak merah muda").c(RED).sz(9.0),
                Run::t(" = buah yang terancam").sz(9.0),
            ],
            vec![
                Run::b("Badge bulat").sz(9.0),
                Run::t(
                    " di pojok petak = klasifikasi langkah (warna sama dengan kartu ringkasan).",
                )
                .sz(9.0),
            ],
        ],
    });

    if key.is_empty() {
        out.push(Block::Para(vec![Run::t(
            "Tidak ada kesalahan berarti maupun langkah istimewa — partai yang rapi!",
        )]));
    }
    let total = key.len();
    for (k, m) in key.iter().enumerate() {
        moment(&mut out, a, m, k + 1, total, &positions, flipped);
    }

    // ---------- 4. Langkah demi langkah ----------
    let mut chap = 4;
    if opt.every_move && !a.moves.is_empty() {
        out.push(Block::Keep(130.0));
        out.push(Block::H {
            level: 1,
            text: format!("{}. Langkah demi langkah", chap),
            color: BRAND,
            id: Some("langkah".into()),
        });
        out.push(Block::Para(vec![Run::t("Posisi setelah setiap langkah (kedua pemain). Badge = klasifikasi; panah hijau pada langkah keliru = langkah yang lebih baik.").c(DIM).sz(9.0)]));
        let last_no = a.moves.last().map(|m| m.move_number).unwrap_or(1);
        let mut g0 = a.moves.first().map(|m| m.move_number).unwrap_or(1);
        while g0 <= last_no {
            let g1 = (g0 + 9).min(last_no);
            let group: Vec<(usize, &MoveRecord)> = a
                .moves
                .iter()
                .enumerate()
                .filter(|(_, m)| m.move_number >= g0 && m.move_number <= g1)
                .collect();
            if !group.is_empty() {
                out.push(Block::Keep(72.0));
                out.push(Block::H {
                    level: 2,
                    text: format!("Langkah {}–{}", g0, g1),
                    color: INK,
                    id: Some(format!("l{}", g0)),
                });
                let mut cells = Vec::new();
                for (i, m) in group {
                    if let Some(c) = step_cell(m, &positions[i], &positions[i + 1], flipped) {
                        cells.push(c);
                    }
                }
                out.push(Block::Grid { cols: 3, cells });
            }
            g0 = g1 + 1;
        }
        chap += 1;
    }

    // ---------- Notasi ----------
    out.push(Block::Keep(40.0));
    out.push(Block::H {
        level: 1,
        text: format!("{}. Notasi partai", chap),
        color: BRAND,
        id: Some("notasi".into()),
    });
    let mut runs = Vec::new();
    for m in &a.moves {
        if m.white {
            runs.push(Run::t(format!("{}. ", m.move_number)).c(DIM).sz(9.5));
        } else if m.ply == 1 {
            runs.push(Run::t(format!("{}... ", m.move_number)).c(DIM).sz(9.5));
        }
        let mut r = Run::t(format!("{}{} ", m.san, m.class.symbol())).sz(9.5);
        if !matches!(
            m.class,
            MoveClass::Good | MoveClass::Excellent | MoveClass::Best
        ) {
            r = r.c(class_rgb(m.class));
            if m.class.is_error() || matches!(m.class, MoveClass::Brilliant | MoveClass::Great) {
                r.bold = true;
            }
        }
        runs.push(r);
    }
    runs.push(Run::b(format!(" {}", info.result)).sz(9.5));
    out.push(Block::Para(runs));
    let mut legend = vec![Run::t("Warna: ").sz(8.5).c(DIM)];
    for k in [
        MoveClass::Brilliant,
        MoveClass::Great,
        MoveClass::Book,
        MoveClass::Inaccuracy,
        MoveClass::Mistake,
        MoveClass::Miss,
        MoveClass::Blunder,
    ] {
        legend.push(
            Run::b(format!("{} {}   ", k.symbol(), k.label()))
                .c(class_rgb(k))
                .sz(8.5),
        );
    }
    out.push(Block::Para(legend));
    out.push(Block::Para(vec![Run::t("Penjelasan disusun otomatis dari variasi engine dan aturan; di posisi yang rumit bisa meleset.").i().c(DIM).sz(8.0)]));

    // ---------- Ucapan terima kasih ----------
    out.push(Block::H {
        level: 1,
        text: "Ucapan terima kasih".into(),
        color: BRAND,
        id: Some("terima-kasih".into()),
    });
    out.push(Block::Para(vec![Run::t("Terima kasih sudah meluangkan waktu untuk mempelajari partaimu sendiri — kebiasaan itulah yang paling cepat meningkatkan permainan. Dokumen ini dimungkinkan oleh karya banyak orang:")]));
    for (t, d) in [
        ("Tim Stockfish", " — engine catur open source yang menilai setiap langkah."),
        ("Lichess", " — basis data pembukaan terbuka dan rumus akurasi yang dipakai sebagai acuan."),
        ("Chess.com", " — inspirasi standar klasifikasi langkah dan tampilan Game Review."),
        ("Colin M.L. Burnett", " — desain buah catur \"cburnett\" (GPL / CC BY-SA)."),
        ("Proyek Poppins & Inter", " — huruf open source (SIL Open Font License)."),
        ("Pengguna & pendukung Chess Coach", " — masukan dan dukungan kalian membuat aplikasi ini terus berkembang."),
    ] {
        out.push(Block::Bullet(vec![Run::b(t), Run::t(d)]));
    }

    // ---------- Tentang aplikasi ----------
    out.push(Block::H {
        level: 1,
        text: "Tentang Chess Coach".into(),
        color: BRAND,
        id: Some("tentang".into()),
    });
    for (k, v) in [
        ("Versi", format!("Chess Coach {}", env!("CARGO_PKG_VERSION"))),
        ("Repositori", "github.com/ahmadhdrtech/chess-coach".to_string()),
        ("Lisensi", "GNU General Public License v3.0 — bebas dipakai, diubah, dan dibagikan; karya turunan juga harus GPL-3.0.".to_string()),
        ("Engine", "Stockfish (GPL-3.0) atau engine UCI lain pilihan pengguna.".to_string()),
        ("Privasi", "Partai dan analisis disimpan hanya di komputermu; tidak ada data yang dikirim ke server Chess Coach.".to_string()),
    ] {
        out.push(Block::Bullet(vec![Run::b(format!("{}: ", k)), Run::t(v)]));
    }
    if let Some(q) = tiny_skia::Pixmap::decode_png(include_bytes!("../assets/support/qris.png")).ok() {
        out.push(Block::Label("DUKUNG PENGEMBANGAN".into(), BRAND));
        out.push(Block::Para(vec![Run::t("Chess Coach gratis dan open source. Kalau dokumen ini bermanfaat, kamu bisa mendukung pengembangannya lewat QRIS di bawah — berapa pun nilainya sangat berarti.").sz(9.5)]));
        out.push(Block::Picture(Pic {
            img: render::support_card_img(&q),
            width_mm: 78.0,
        }));
    }

    // Setiap bab besar dimulai di halaman baru
    let mut paged = Vec::with_capacity(out.len() + 8);
    for b in out {
        let chapter = matches!(&b, Block::H { level: 1, id: Some(_), .. });
        if chapter && !matches!(paged.last(), Some(Block::PageBreak) | Some(Block::Keep(_))) {
            paged.push(Block::PageBreak);
        } else if chapter && matches!(paged.last(), Some(Block::Keep(_))) {
            paged.pop();
            if !matches!(paged.last(), Some(Block::PageBreak)) {
                paged.push(Block::PageBreak);
            }
        }
        paged.push(b);
    }
    paged
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// Sel diagram untuk bab "Langkah demi langkah".
fn step_cell(m: &MoveRecord, before: &Chess, after: &Chess, flipped: bool) -> Option<Cell> {
    let mv = features::uci_to_move(before, &m.uci)?;
    let col = class_rgb(m.class);
    let mut spec = BoardSpec {
        flipped,
        last_move: Some(crate::board::move_squares(&mv)),
        badge: Some((mv.to(), m.class.badge().to_string(), rgba(col, 255))),
        ..Default::default()
    };
    if m.class.is_error() && !m.best_uci.is_empty() {
        if let Some(bm) = features::uci_to_move(before, &m.best_uci) {
            let (f, t) = crate::board::move_squares(&bm);
            spec.arrows.push(BoardArrow {
                from: f,
                to: t,
                color: render::GREEN,
                label: None,
            });
        }
    }
    let img = render::board_img(after.board(), &spec, 300);
    let emphasize =
        m.class.is_error() || matches!(m.class, MoveClass::Brilliant | MoveClass::Great);
    let mut head = vec![Run::b(move_label(m)).sz(9.5)];
    let mut cls = Run::t(format!("  {}", m.class.label())).c(col).sz(8.5);
    cls.bold = emphasize;
    head.push(cls);
    head.push(Run::t(format!("  {}", m.eval_after_text)).c(DIM).sz(8.0));
    let comment: Vec<Run> = if m.class.is_error() {
        vec![
            Run::t("Lebih baik ").sz(8.0),
            Run::b(m.best_san.clone()).c(GREEN).sz(8.0),
            Run::t(" (panah hijau)").sz(8.0).c(DIM),
        ]
    } else if before.is_check() {
        vec![Run::t(if m.class == MoveClass::Great {
            "Satu-satunya cara aman keluar dari skak."
        } else {
            "Keluar dari skak."
        })
        .sz(8.0)
        .c(DIM)]
    } else if m.class == MoveClass::Book {
        vec![Run::t("Langkah teori pembukaan.").sz(8.0).c(DIM)]
    } else {
        let r: Vec<String> = explain::describe_move(before, &mv)
            .into_iter()
            .filter(|x| !x.starts_with("langkah tenang"))
            .take(2)
            .collect();
        if r.is_empty() {
            vec![Run::t("Langkah tenang.").sz(8.0).c(DIM)]
        } else {
            let mut v = emph(&capital(&r.join("; ")), Tone::Neutral, 8.0);
            for x in v.iter_mut().filter(|x| !x.bold) {
                x.color = Some(DIM);
            }
            v
        }
    };
    Some(Cell {
        pic: Some(Pic {
            img,
            width_mm: 52.0,
        }),
        paras: vec![head, comment],
    })
}

/// Satu momen penting: dua diagram + penjelasan.
fn moment(
    out: &mut Vec<Block>,
    a: &GameAnalysis,
    m: &MoveRecord,
    no: usize,
    total: usize,
    positions: &[Chess],
    flipped: bool,
) {
    let i = m.ply - 1;
    let before = &positions[i];
    let after = &positions[i + 1];
    let Some(mv) = features::uci_to_move(before, &m.uci) else {
        return;
    };
    let col = class_rgb(m.class);
    let good = matches!(m.class, MoveClass::Brilliant | MoveClass::Great);
    let me = before.turn();
    let who = side_name(a, me);
    let reader_is_mover = a.user_color.map(|c| c == me).unwrap_or(true);

    out.push(Block::Keep(100.0));
    out.push(Block::H {
        level: 2,
        text: format!(
            "Momen {}/{} · {}{} — {}",
            no,
            total,
            move_label(m),
            m.class.symbol(),
            m.class.label()
        ),
        color: col,
        id: Some(format!("m{}", m.ply)),
    });
    let mut meta = vec![
        Run::b(format!("{}  ", who)).sz(9.0),
        Run::t("Evaluasi ").c(DIM).sz(9.0),
        Run::b(&m.eval_before_text).sz(9.0),
        Run::t(" → ").c(DIM).sz(9.0),
    ];
    let mut ev = Run::b(m.eval_after_text.clone()).sz(9.0);
    if m.class.is_error() {
        ev = ev.c(col);
    }
    meta.push(ev);
    meta.push(Run::t(format!("   ·  {}", m.phase.label())).c(DIM).sz(9.0));
    if let Some(c) = m.category {
        meta.push(Run::t("  ·  ").c(DIM).sz(9.0));
        meta.push(Run::b(c.label()).c(col).sz(9.0));
    }
    out.push(Block::Para(meta));
    if !reader_is_mover {
        out.push(Block::Para(vec![Run::t(format!(
            "Dilihat dari sudut pandang {} (yang melangkah): \"kamu\" = lawanmu, \"lawan\" = kamu.",
            if me == Color::White {
                &a.info.white
            } else {
                &a.info.black
            }
        ))
        .i()
        .c(DIM)
        .sz(8.5)]));
    }

    // Diagram 1: sebelum langkah — langkah dimainkan (warna kelas) vs terbaik (hijau)
    let sit = coach::situation(before, None);
    let mut spec1 = BoardSpec {
        flipped,
        ..Default::default()
    };
    spec1.marks = sit
        .marks
        .iter()
        .map(|(s, _)| (*s, [230, 120, 120, 110]))
        .collect();
    let (f, t) = crate::board::move_squares(&mv);
    if !good && !m.best_uci.is_empty() && m.best_uci != m.uci {
        if let Some(bm) = features::uci_to_move(before, &m.best_uci) {
            let (bf, bt) = crate::board::move_squares(&bm);
            spec1.arrows.push(BoardArrow {
                from: bf,
                to: bt,
                color: render::GREEN,
                label: Some("✓".into()),
            });
        }
    }
    spec1.arrows.push(BoardArrow {
        from: f,
        to: t,
        color: rgba(col, 215),
        label: None,
    });
    let img1 = render::board_img(before.board(), &spec1, 460);

    // Diagram 2: setelah langkah
    let mut spec2 = BoardSpec {
        flipped,
        last_move: Some((f, t)),
        badge: Some((t, m.class.badge().into(), rgba(col, 255))),
        ..Default::default()
    };
    let cap2 = if good {
        let cont = pv_moves(before, &m.best_pv, 5);
        let mut n = 0;
        for (k, x) in cont.iter().enumerate().skip(1) {
            let (xf, xt) = crate::board::move_squares(x);
            if k % 2 == 1 {
                n += 1;
                spec2.arrows.push(BoardArrow {
                    from: xf,
                    to: xt,
                    color: render::RED,
                    label: Some(n.to_string()),
                });
            } else {
                spec2.arrows.push(BoardArrow {
                    from: xf,
                    to: xt,
                    color: render::GREEN,
                    label: None,
                });
            }
        }
        "Sesudah: lanjutan terbaik (merah = balasan, hijau = lanjutan)"
    } else {
        let fb = coach::why_wrong(before, &mv, &m.reply_pv);
        for ar in fb.arrows.iter().filter(|a| a.label.is_some()) {
            let c = ar.color.to_array();
            spec2.arrows.push(BoardArrow {
                from: ar.from,
                to: ar.to,
                color: [c[0], c[1], c[2], 210],
                label: ar.label.clone(),
            });
        }
        spec2.marks = fb
            .marks
            .iter()
            .map(|(s, _)| (*s, [230, 120, 120, 110]))
            .collect();
        "Sesudah: balasan lawan (merah bernomor)"
    };
    let img2 = render::board_img(after.board(), &spec2, 460);
    out.push(Block::Grid {
        cols: 2,
        cells: vec![
            Cell {
                pic: Some(Pic {
                    img: img1,
                    width_mm: 74.0,
                }),
                paras: vec![if good {
                    vec![Run::t("Sebelum: langkah yang dimainkan").sz(8.0).c(DIM)]
                } else {
                    vec![
                        Run::t("Sebelum: dimainkan ").sz(8.0).c(DIM),
                        Run::b(m.san.clone()).c(col).sz(8.0),
                        Run::t(" vs terbaik ").sz(8.0).c(DIM),
                        Run::b(format!("{} ✓", m.best_san)).c(GREEN).sz(8.0),
                    ]
                }],
            },
            Cell {
                pic: Some(Pic {
                    img: img2,
                    width_mm: 74.0,
                }),
                paras: vec![vec![Run::t(cap2).sz(8.0).c(DIM)]],
            },
        ],
    });

    // Situasi sebelum langkah
    let sit_lines: Vec<&String> = sit.lines.iter().take(3).collect();
    if !sit_lines.is_empty() {
        out.push(Block::Label(
            "SITUASI DI PAPAN SEBELUM LANGKAH".into(),
            BLUE,
        ));
        for l in sit_lines {
            out.push(Block::Bullet(emph(l, Tone::Danger, 9.5)));
        }
    }

    if good {
        out.push(Block::Label(
            format!("KENAPA {} BAGUS", m.san.to_uppercase()),
            col,
        ));
        let line = if m.best_pv.first() == Some(&m.uci) {
            m.best_pv.clone()
        } else {
            vec![m.uci.clone()]
        };
        for s in explain::explain_line(before, &line, 6, &[]) {
            out.push(Block::Bullet(step_runs(&s, me)));
        }
        return;
    }

    // Apa yang terjadi
    out.push(Block::Label("APA YANG TERJADI".into(), col));
    if m.reply_pv.is_empty() {
        out.push(Block::Bullet(emph(&m.explanation, Tone::Danger, 9.5)));
    } else {
        let fb = coach::why_wrong(before, &mv, &m.reply_pv);
        let mut h = emph(&fb.headline, Tone::Danger, 10.0);
        for r in h.iter_mut() {
            r.bold = true;
        }
        out.push(Block::Bullet(h));
        for l in &fb.lines {
            out.push(Block::Bullet(emph(l, Tone::Danger, 9.5)));
        }
    }

    // Yang lebih baik
    if let Some(bm) = features::uci_to_move(before, &m.best_uci) {
        let (st, why) = coach::classify(before, &bm, None);
        out.push(Block::Label("YANG LEBIH BAIK".into(), GREEN));
        out.push(Block::Para(vec![
            Run::b(San::from_move(before, &bm).to_string())
                .c(GREEN)
                .sz(12.0),
            Run::t("   strategi: ").c(DIM).sz(9.5),
            Run::b(st.label()).sz(9.5),
        ]));
        let mut w = emph(&why, Tone::Good, 9.5);
        for r in w.iter_mut() {
            r.italic = true;
        }
        out.push(Block::Bullet(w));
        let pv = if m.best_pv.is_empty() {
            vec![m.best_uci.clone()]
        } else {
            m.best_pv.clone()
        };
        for s in explain::explain_line(before, &pv, 6, &[]) {
            out.push(Block::Bullet(step_runs(&s, me)));
        }
    }

    // Pelajaran
    if let Some(cat) = m.category {
        let motif = coach::Motif::from_key(&m.motif);
        let mut body = vec![];
        let mut first = vec![Run::b(cat.label()).sz(9.5)];
        if let Some(mo) = motif {
            first.push(Run::t("  ·  pola: ").c(DIM).sz(9.5));
            first.push(Run::b(mo.label()).c(col).sz(9.5));
        }
        body.push(first);
        body.push(emph(cat.advice(), Tone::Neutral, 9.5));
        let title = if reader_is_mover {
            "Pelajaran"
        } else {
            "Pelajaran (cara lawan bisa dihukum)"
        };
        out.push(Block::Callout {
            color: col,
            title: title.into(),
            body,
        });
    }
}

fn step_runs(s: &explain::StepExpl, me: Color) -> Vec<Run> {
    let mine = s.mover == me;
    let reasons: Vec<String> = s
        .reasons
        .iter()
        .map(|r| if mine { r.clone() } else { coach::opp_view(r) })
        .collect();
    let mut v = vec![Run::b(format!("{}  ", s.label))
        .c(if mine { GREEN } else { RED })
        .sz(9.5)];
    let txt = if reasons.is_empty() {
        "langkah tenang".to_string()
    } else {
        reasons.join("; ")
    };
    v.extend(emph(
        &txt,
        if mine { Tone::Good } else { Tone::Danger },
        9.5,
    ));
    v
}

/// Kategori kesalahan dominan sebuah sisi: (kategori, jumlah, total kerugian)
fn top_category(a: &GameAnalysis, side: Color) -> Option<(crate::analysis::Category, usize)> {
    let mut cats: Vec<(crate::analysis::Category, usize, f64)> = Vec::new();
    for m in a
        .moves
        .iter()
        .filter(|m| mover_of(m) == side && m.class.is_error())
    {
        if let Some(c) = m.category {
            match cats.iter_mut().find(|x| x.0 == c) {
                Some(x) => {
                    x.1 += 1;
                    x.2 += m.loss;
                }
                None => cats.push((c, 1, m.loss)),
            }
        }
    }
    cats.sort_by(|x, y| y.2.partial_cmp(&x.2).unwrap_or(std::cmp::Ordering::Equal));
    cats.first().map(|c| (c.0, c.1))
}

fn top_motif(a: &GameAnalysis, side: Color) -> Option<(coach::Motif, usize)> {
    let mut motifs: Vec<(String, usize)> = Vec::new();
    for m in a
        .moves
        .iter()
        .filter(|m| mover_of(m) == side && !m.motif.is_empty())
    {
        match motifs.iter_mut().find(|x| x.0 == m.motif) {
            Some(x) => x.1 += 1,
            None => motifs.push((m.motif.clone(), 1)),
        }
    }
    motifs.sort_by(|x, y| y.1.cmp(&x.1));
    motifs
        .first()
        .and_then(|(k, n)| coach::Motif::from_key(k).map(|m| (m, *n)))
}

fn worst_move(a: &GameAnalysis, side: Color) -> Option<&MoveRecord> {
    a.moves
        .iter()
        .filter(|m| mover_of(m) == side && m.class.is_error())
        .max_by(|x, y| {
            x.loss
                .partial_cmp(&y.loss)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
}

/// 2–4 poin paling penting, untuk halaman pertama.
fn attention_points(a: &GameAnalysis, sides: &[Color]) -> Vec<Vec<Run>> {
    let mut out = Vec::new();
    for &side in sides {
        let pre = if sides.len() > 1 {
            format!("{}: ", side_name(a, side))
        } else {
            String::new()
        };
        if let Some(w) = worst_move(a, side) {
            out.push(vec![
                Run::b(format!("{}Titik balik ", pre)).sz(10.0),
                Run::b(move_label(w)).c(class_rgb(w.class)).sz(10.0),
                Run::t(format!(
                    " ({}) — seharusnya ",
                    w.class.label().to_lowercase()
                ))
                .sz(10.0),
                Run::b(w.best_san.clone()).c(GREEN).sz(10.0),
                Run::t(".").sz(10.0),
            ]);
        }
        if let Some((c, n)) = top_category(a, side) {
            out.push(vec![
                Run::b(format!("{}Kelemahan utama: ", pre)).sz(10.0),
                Run::b(format!("{} ({}×)", c.label(), n)).c(RED).sz(10.0),
                Run::t(" — ").sz(10.0),
                Run::t(c.advice()).i().sz(10.0),
            ]);
        }
        if let Some((mo, n)) = top_motif(a, side) {
            if n >= 2 {
                out.push(vec![
                    Run::b(format!("{}Pola berulang: ", pre)).sz(10.0),
                    Run::b(format!("{} ({}×)", mo.label(), n))
                        .c(ORANGE)
                        .sz(10.0),
                    Run::t(" — cek pola ini sebelum melangkah.").sz(10.0),
                ]);
            }
        }
    }
    out
}

/// Kalimat ringkasan pelatih untuk satu sisi.
fn coach_summary(a: &GameAnalysis, side: Color) -> Vec<Vec<Run>> {
    let mut out = Vec::new();
    let mine: Vec<&MoveRecord> = a.moves.iter().filter(|m| mover_of(m) == side).collect();
    let acc = if side == Color::White {
        a.accuracy_white
    } else {
        a.accuracy_black
    };
    let serious = mine.iter().filter(|m| m.class.is_serious()).count();
    let best = mine
        .iter()
        .filter(|m| {
            matches!(
                m.class,
                MoveClass::Best | MoveClass::Great | MoveClass::Brilliant | MoveClass::Book
            )
        })
        .count();
    out.push(vec![
        Run::b("Akurasi ").sz(10.0),
        Run::b(format!("{:.1}", acc))
            .c(if acc >= 90.0 {
                GREEN
            } else if acc < 75.0 {
                RED
            } else {
                INK
            })
            .sz(10.0),
        Run::t(format!(
            " — {} dari {} langkah terbaik/teori, ",
            best,
            mine.len()
        ))
        .sz(10.0),
        Run::b(format!("{} kesalahan serius", serious))
            .c(if serious > 0 { RED } else { GREEN })
            .sz(10.0),
        Run::t(" (kesalahan, peluang terlewat, blunder).").sz(10.0),
    ]);
    if let Some((c, n)) = top_category(a, side) {
        out.push(vec![
            Run::b("Kelemahan utama: ").sz(10.0),
            Run::b(format!("{} ({}×)", c.label(), n)).c(RED).sz(10.0),
            Run::t(". ").sz(10.0),
            Run::t(c.advice()).i().sz(10.0),
        ]);
    }
    let ci = if side == Color::White { 0 } else { 1 };
    let mut ph: Vec<(usize, f64)> = (0..3)
        .filter_map(|p| a.phase_acc[ci][p].map(|v| (p, v)))
        .collect();
    ph.sort_by(|x, y| x.1.partial_cmp(&y.1).unwrap_or(std::cmp::Ordering::Equal));
    if ph.len() >= 2 {
        let names = ["pembukaan", "middlegame", "endgame"];
        out.push(vec![
            Run::b("Fase terlemah: ").sz(10.0),
            Run::b(format!("{} ({:.0})", names[ph[0].0], ph[0].1))
                .c(RED)
                .sz(10.0),
            Run::t("   ·   terkuat: ").sz(10.0),
            Run::b(format!(
                "{} ({:.0})",
                names[ph[ph.len() - 1].0],
                ph[ph.len() - 1].1
            ))
            .c(GREEN)
            .sz(10.0),
        ]);
    }
    if let Some((mo, n)) = top_motif(a, side) {
        out.push(vec![
            Run::b("Pola tersering: ").sz(10.0),
            Run::b(format!("{} ({}×)", mo.label(), n))
                .c(ORANGE)
                .sz(10.0),
            Run::t(" — cek pola ini sebelum melangkah.").sz(10.0),
        ]);
    }
    if let Some(w) = worst_move(a, side) {
        out.push(vec![
            Run::b("Titik balik: ").sz(10.0),
            Run::b(move_label(w)).c(class_rgb(w.class)).sz(10.0),
            Run::t(format!(
                " — {}; lebih baik ",
                w.class.label().to_lowercase()
            ))
            .sz(10.0),
            Run::b(w.best_san.clone()).c(GREEN).sz(10.0),
            Run::t(".").sz(10.0),
        ]);
    }
    let brill: Vec<String> = mine
        .iter()
        .filter(|m| matches!(m.class, MoveClass::Brilliant | MoveClass::Great))
        .map(|m| move_label(m))
        .collect();
    if !brill.is_empty() {
        out.push(vec![
            Run::b("Langkah istimewa: ").sz(10.0),
            Run::b(brill.join(", "))
                .c(class_rgb(MoveClass::Great))
                .sz(10.0),
        ]);
    }
    out
}

/// Entri daftar isi: (level, judul, id)
fn toc_entries(blocks: &[Block]) -> Vec<(u8, String, String)> {
    blocks
        .iter()
        .filter_map(|b| match b {
            Block::H {
                level,
                text,
                id: Some(id),
                ..
            } => Some((*level, text.clone(), id.clone())),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Penulis Word (.docx)
// ---------------------------------------------------------------------------

fn hex(c: Rgb) -> String {
    format!("{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

fn docx_run(r: &Run, base: f32) -> docx_rs::Run {
    let mut x = docx_rs::Run::new()
        .add_text(&r.text)
        .size((r.size.unwrap_or(base) * 2.0) as usize);
    if r.bold {
        x = x.bold();
    }
    if r.italic {
        x = x.italic();
    }
    x.color(hex(r.color.unwrap_or(INK)))
}

fn docx_runs(p: docx_rs::Paragraph, runs: &[Run], base: f32) -> docx_rs::Paragraph {
    let mut p = p;
    for r in runs {
        p = p.add_run(docx_run(r, base));
    }
    p
}

fn docx_pic(p: &Pic) -> docx_rs::Pic {
    let png = render::png(&p.img);
    let w = (p.width_mm * 36000.0) as u32;
    let h = (w as f64 * p.img.height() as f64 / p.img.width() as f64) as u32;
    docx_rs::Pic::new(&png).size(w, h)
}

fn spacing(before: u32, after: u32) -> docx_rs::LineSpacing {
    docx_rs::LineSpacing::new().before(before).after(after)
}

pub fn write_docx(blocks: &[Block], path: &std::path::Path) -> Result<(), String> {
    use docx_rs::{
        AlignmentType, BorderType, BreakType, Docx, Hyperlink, HyperlinkType, PageMargin,
        Paragraph, RunFonts, Shading, SpecialIndentType, Table, TableAlignmentType, TableCell,
        TableCellBorder, TableCellBorderPosition, TableCellBorders, TableCellMargins, TableRow,
        WidthType,
    };
    // Poppins bila terpasang; Word otomatis memakai huruf pengganti bila tidak.
    let font = RunFonts::new()
        .ascii("Poppins")
        .hi_ansi("Poppins")
        .cs("Poppins");
    let mut doc = Docx::new()
        .page_size(11906, 16838)
        .page_margin(
            PageMargin::new()
                .top(900)
                .bottom(900)
                .left(1000)
                .right(1000),
        )
        .default_fonts(font)
        .default_size(21);
    let toc = toc_entries(blocks);
    let mut bm = 1usize;
    for (bi, b) in blocks.iter().enumerate() {
        let next_is_pic = matches!(
            blocks.get(bi + 1),
            Some(Block::Grid { .. }) | Some(Block::Picture(_))
        );
        doc = match b {
            Block::Title(t) => doc.add_paragraph(docx_runs(
                Paragraph::new().line_spacing(spacing(0, 60)),
                &[Run::b(t.clone()).sz(28.0).c(BRAND)],
                11.0,
            )),
            Block::H {
                level,
                text,
                color,
                id,
            } => {
                let size = if *level == 1 { 18.0 } else { 13.5 };
                let mut p = Paragraph::new()
                    .keep_next(true)
                    .outline_lvl((*level as usize).saturating_sub(1))
                    .line_spacing(spacing(if *level == 1 { 240 } else { 200 }, 80));
                if let Some(id) = id {
                    p = p.add_bookmark_start(bm, id.clone());
                }
                p = p.add_run(docx_run(&Run::b(text.clone()).c(*color), size));
                if id.is_some() {
                    p = p.add_bookmark_end(bm);
                    bm += 1;
                }
                doc.add_paragraph(p)
            }
            Block::Label(t, c) => doc.add_paragraph(docx_runs(
                Paragraph::new()
                    .keep_next(true)
                    .line_spacing(spacing(140, 40)),
                &[Run::b(format!("▌ {}", t)).c(*c).sz(9.0)],
                9.0,
            )),
            Block::Para(r) => doc.add_paragraph(docx_runs(
                Paragraph::new()
                    .keep_next(next_is_pic)
                    .line_spacing(spacing(40, 60)),
                r,
                10.5,
            )),
            Block::Bullet(r) => {
                let mut runs = vec![Run::t("•  ").c(BRAND)];
                runs.extend(r.iter().cloned());
                doc.add_paragraph(docx_runs(
                    Paragraph::new()
                        .indent(Some(300), Some(SpecialIndentType::Hanging(220)), None, None)
                        .line_spacing(spacing(0, 40)),
                    &runs,
                    10.0,
                ))
            }
            Block::Callout { color, title, body } => {
                let mut cell = TableCell::new()
                    .width(9900, WidthType::Dxa)
                    .shading(Shading::new().fill(hex(tint(*color))))
                    .set_borders(
                        TableCellBorders::with_empty().set(
                            TableCellBorder::new(TableCellBorderPosition::Left)
                                .color(hex(*color))
                                .size(36)
                                .border_type(BorderType::Single),
                        ),
                    );
                cell = cell.add_paragraph(docx_runs(
                    Paragraph::new().line_spacing(spacing(60, 40)),
                    &[Run::b(title.clone()).c(*color).sz(10.5)],
                    10.0,
                ));
                for para in body {
                    cell = cell.add_paragraph(docx_runs(
                        Paragraph::new().line_spacing(spacing(0, 40)),
                        para,
                        10.0,
                    ));
                }
                doc.add_table(
                    Table::new(vec![TableRow::new(vec![cell]).cant_split()])
                        .set_grid(vec![9900])
                        .margins(TableCellMargins::new().margin(80, 140, 80, 180)),
                )
                .add_paragraph(
                    Paragraph::new()
                        .line_spacing(spacing(0, 0))
                        .add_run(docx_rs::Run::new().size(8)),
                )
            }
            Block::Picture(p) => doc.add_paragraph(
                Paragraph::new()
                    .align(AlignmentType::Center)
                    .add_run(docx_rs::Run::new().add_image(docx_pic(p))),
            ),
            Block::Cover(p) => doc.add_paragraph(
                Paragraph::new().align(AlignmentType::Center).add_run(
                    docx_rs::Run::new().add_image(docx_pic(&Pic {
                        img: p.img.clone(),
                        width_mm: 168.0,
                    })),
                ),
            ),
            Block::Rule(c) => doc.add_paragraph(docx_runs(
                Paragraph::new().line_spacing(spacing(0, 60)),
                &[Run::t("━".repeat(48)).c(*c).sz(7.0)],
                7.0,
            )),
            Block::PageBreak => doc.add_paragraph(
                Paragraph::new().add_run(docx_rs::Run::new().add_break(BreakType::Page)),
            ),
            Block::Keep(_) => doc,
            Block::Toc => {
                let mut d = doc.add_paragraph(docx_runs(Paragraph::new(), &[Run::t("Klik judul untuk melompat (di Word: Ctrl + klik). Panel Navigasi (View → Navigation Pane) juga menampilkan semua bagian.").i().c(DIM).sz(8.5)], 9.0));
                for (level, text, id) in &toc {
                    let size = if *level == 1 { 11.0 } else { 9.5 };
                    let mut r =
                        Run::t(text.clone())
                            .sz(size)
                            .c(if *level == 1 { INK } else { BLUE });
                    r.bold = *level == 1;
                    let link = Hyperlink::new(id.clone(), HyperlinkType::Anchor)
                        .add_run(docx_run(&r, size));
                    let indent = if *level == 1 { 0 } else { 400 };
                    d = d.add_paragraph(
                        Paragraph::new()
                            .indent(Some(indent), None, None, None)
                            .line_spacing(spacing(if *level == 1 { 80 } else { 0 }, 20))
                            .add_hyperlink(link),
                    );
                }
                d
            }
            Block::Grid { cols, cells } => {
                let width_twips = 9900usize;
                let cw = width_twips / cols;
                let mut rows = Vec::new();
                for chunk in cells.chunks(*cols) {
                    let mut tcs = Vec::new();
                    for c in chunk {
                        let mut tc = TableCell::new()
                            .width(cw, WidthType::Dxa)
                            .clear_all_border();
                        let center = c.pic.is_some();
                        if let Some(p) = &c.pic {
                            tc = tc.add_paragraph(
                                Paragraph::new()
                                    .align(AlignmentType::Center)
                                    .add_run(docx_rs::Run::new().add_image(docx_pic(p))),
                            );
                        }
                        for para in &c.paras {
                            let mut p = Paragraph::new().line_spacing(spacing(0, 20));
                            if center {
                                p = p.align(AlignmentType::Center);
                            }
                            tc = tc.add_paragraph(docx_runs(p, para, 9.0));
                        }
                        tcs.push(tc);
                    }
                    while tcs.len() < *cols {
                        tcs.push(
                            TableCell::new()
                                .width(cw, WidthType::Dxa)
                                .clear_all_border()
                                .add_paragraph(Paragraph::new()),
                        );
                    }
                    rows.push(TableRow::new(tcs).cant_split());
                }
                doc.add_table(
                    Table::new(rows)
                        .set_grid(vec![cw; *cols])
                        .clear_all_border()
                        .align(TableAlignmentType::Center),
                )
            }
        };
    }
    let f = std::fs::File::create(path).map_err(|e| format!("Tidak bisa membuat file: {}", e))?;
    doc.build()
        .pack(f)
        .map_err(|e| format!("Gagal menulis Word: {}", e))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Penulis PDF
// ---------------------------------------------------------------------------

const PAGE_W: f64 = 210.0;
const MARGIN: f64 = 14.0;

fn mm_f(m: genpdf::Mm) -> f64 {
    printpdf::Mm::from(m).0
}

/// Catatan posisi selama render: halaman aktif + posisi penanda (halaman, sisa tinggi area dalam mm).
#[derive(Default)]
struct Rec {
    page: usize,
    marks: HashMap<String, (usize, f64)>,
}

/// Elemen tak terlihat yang mencatat halaman & posisi vertikalnya.
struct Mark {
    id: String,
    rec: Rc<RefCell<Rec>>,
}

impl genpdf::Element for Mark {
    fn render(
        &mut self,
        _ctx: &genpdf::Context,
        area: genpdf::render::Area<'_>,
        _style: genpdf::style::Style,
    ) -> Result<genpdf::RenderResult, genpdf::error::Error> {
        let mut r = self.rec.borrow_mut();
        let page = r.page;
        r.marks
            .insert(self.id.clone(), (page, mm_f(area.size().height)));
        Ok(genpdf::RenderResult::default())
    }
}

/// Gambar yang tidak boleh terpotong di batas halaman: bila tidak muat, pindah ke halaman berikutnya.
struct FitImage {
    img: genpdf::elements::Image,
    mm: f64,
    deferred: bool,
}

impl genpdf::Element for FitImage {
    fn render(
        &mut self,
        ctx: &genpdf::Context,
        area: genpdf::render::Area<'_>,
        style: genpdf::style::Style,
    ) -> Result<genpdf::RenderResult, genpdf::error::Error> {
        if !self.deferred && mm_f(area.size().height) < self.mm + 0.5 {
            self.deferred = true;
            return Ok(genpdf::RenderResult {
                size: genpdf::Size::new(0, 0),
                has_more: true,
            });
        }
        self.img.render(ctx, area, style)
    }
}

/// Sisakan ruang: bila sisa halaman kurang dari `mm`, lanjut di halaman baru.
struct Reserve {
    mm: f64,
    done: bool,
}

impl genpdf::Element for Reserve {
    fn render(
        &mut self,
        _ctx: &genpdf::Context,
        area: genpdf::render::Area<'_>,
        _style: genpdf::style::Style,
    ) -> Result<genpdf::RenderResult, genpdf::error::Error> {
        let mut r = genpdf::RenderResult::default();
        if !self.done && mm_f(area.size().height) < self.mm {
            r.has_more = true;
        }
        self.done = true;
        Ok(r)
    }
}

/// Garis horizontal penuh.
struct HLine {
    color: Rgb,
    thick: usize,
}

impl genpdf::Element for HLine {
    fn render(
        &mut self,
        _ctx: &genpdf::Context,
        area: genpdf::render::Area<'_>,
        _style: genpdf::style::Style,
    ) -> Result<genpdf::RenderResult, genpdf::error::Error> {
        let w = area.size().width;
        let st = genpdf::style::Style::new().with_color(genpdf::style::Color::Rgb(
            self.color[0],
            self.color[1],
            self.color[2],
        ));
        for k in 0..self.thick {
            let y = 1.0 + k as f64 * 0.25;
            area.draw_line(
                vec![
                    genpdf::Position::new(0, y),
                    genpdf::Position::new(w, genpdf::Mm::from(y as f32)),
                ],
                st,
            );
        }
        Ok(genpdf::RenderResult {
            size: genpdf::Size::new(w, 2.0 + self.thick as f32 * 0.25),
            has_more: false,
        })
    }
}

/// Kotak penekanan: isi diberi jarak kiri, lalu garis tebal berwarna di sisi kiri.
struct Bar {
    inner: genpdf::elements::LinearLayout,
    color: Rgb,
}

impl genpdf::Element for Bar {
    fn render(
        &mut self,
        ctx: &genpdf::Context,
        area: genpdf::render::Area<'_>,
        style: genpdf::style::Style,
    ) -> Result<genpdf::RenderResult, genpdf::error::Error> {
        let mut inner_area = area.clone();
        inner_area.add_margins(genpdf::Margins::trbl(1.5, 2, 1.5, 6));
        let mut res = self.inner.render(ctx, inner_area, style)?;
        let h = mm_f(res.size.height) + 3.0;
        let st = genpdf::style::Style::new().with_color(genpdf::style::Color::Rgb(
            self.color[0],
            self.color[1],
            self.color[2],
        ));
        for k in 0..7 {
            let x = 0.6 + k as f32 * 0.22;
            area.draw_line(
                vec![
                    genpdf::Position::new(genpdf::Mm::from(x), 0),
                    genpdf::Position::new(genpdf::Mm::from(x), genpdf::Mm::from(h as f32)),
                ],
                st,
            );
        }
        res.size = genpdf::Size::new(area.size().width, genpdf::Mm::from(h as f32 + 2.0));
        Ok(res)
    }
}

type Toc = Vec<(u8, String, String)>;

fn pdf_document(
    blocks: &[Block],
    title: &str,
    toc: &Toc,
    pages: &HashMap<String, usize>,
    rec: &Rc<RefCell<Rec>>,
) -> Result<genpdf::Document, String> {
    use genpdf::elements::{
        Break, Image as PImage, LinearLayout, PageBreak, Paragraph, TableLayout,
    };
    use genpdf::style::{Color as PColor, Style};
    use genpdf::{fonts, Alignment, Element as _};

    let fd = |b: &[u8]| fonts::FontData::new(b.to_vec(), None).map_err(|e| e.to_string());
    // Chess Coach Sans = Poppins + simbol (panah, centang) dari DejaVu — lihat tools/build_fonts.py
    let family = fonts::FontFamily {
        regular: fd(include_bytes!("../assets/fonts/ChessCoachSans-Regular.ttf"))?,
        bold: fd(include_bytes!("../assets/fonts/ChessCoachSans-SemiBold.ttf"))?,
        italic: fd(include_bytes!("../assets/fonts/ChessCoachSans-Italic.ttf"))?,
        bold_italic: fd(include_bytes!("../assets/fonts/ChessCoachSans-SemiBoldItalic.ttf"))?,
    };
    let mut doc = genpdf::Document::new(family);
    doc.set_title(title);
    doc.set_paper_size(genpdf::PaperSize::A4);
    doc.set_font_size(10);
    doc.set_line_spacing(1.3);
    let mut deco = genpdf::SimplePageDecorator::new();
    deco.set_margins(MARGIN as i32);
    {
        let rec = rec.clone();
        deco.set_header(move |page| {
            rec.borrow_mut().page = page;
            let mut l = LinearLayout::vertical();
            if page > 1 {
                l.push(
                    Paragraph::new(genpdf::style::StyledString::new(
                        format!("Chess Coach  ·  Game Review  ·  {}", page),
                        Style::new()
                            .with_font_size(7)
                            .with_color(PColor::Rgb(140, 140, 140)),
                    ))
                    .aligned(Alignment::Right),
                );
                l.push(Break::new(0.5));
            }
            l
        });
    }
    doc.set_page_decorator(deco);

    let style_of = |r: &Run, base: u8| -> Style {
        let mut s = Style::new().with_font_size(r.size.map(|x| x.round() as u8).unwrap_or(base));
        if r.bold {
            s.set_bold();
        }
        if r.italic {
            s.set_italic();
        }
        let c = r.color.unwrap_or(INK);
        s.set_color(PColor::Rgb(c[0], c[1], c[2]));
        s
    };
    let para = |runs: &[Run], base: u8| -> Paragraph {
        let mut p = Paragraph::default();
        for r in runs {
            p.push(genpdf::style::StyledString::new(
                r.text.clone(),
                style_of(r, base),
            ));
        }
        p
    };
    let pic = |p: &Pic| -> Result<FitImage, String> {
        let (w, h) = (p.img.width(), p.img.height());
        let buf =
            image023::RgbImage::from_raw(w, h, render::rgb(&p.img)).ok_or("gambar tidak valid")?;
        let dpi = w as f64 / (p.width_mm as f64 / 25.4);
        let img = PImage::from_dynamic_image(image023::DynamicImage::ImageRgb8(buf))
            .map_err(|e| e.to_string())?
            .with_dpi(dpi)
            .with_alignment(Alignment::Center);
        Ok(FitImage {
            img,
            mm: p.width_mm as f64 * h as f64 / w as f64,
            deferred: false,
        })
    };
    let mark = |id: String| Mark {
        id,
        rec: rec.clone(),
    };

    for b in blocks {
        match b {
            Block::Title(t) => doc.push(para(&[Run::b(t.clone()).c(BRAND)], 26)),
            Block::Cover(p) => doc.push(pic(p)?),
            Block::H {
                level,
                text,
                color,
                id,
            } => {
                doc.push(Break::new(if *level == 1 { 0.6 } else { 0.5 }));
                if let Some(id) = id {
                    doc.push(mark(id.clone()));
                }
                if *level == 1 {
                    doc.push(para(&[Run::b(text.clone()).c(*color)], 20));
                    doc.push(HLine {
                        color: *color,
                        thick: 2,
                    });
                    doc.push(Break::new(0.4));
                } else {
                    doc.push(para(&[Run::b(text.clone()).c(*color)], 12));
                    doc.push(Break::new(0.2));
                }
            }
            Block::Label(t, c) => {
                doc.push(Break::new(0.45));
                doc.push(para(&[Run::b(format!("▌ {}", t)).c(*c)], 8));
                doc.push(Break::new(0.15));
            }
            Block::Para(r) => doc.push(para(r, 10).padded(genpdf::Margins::trbl(0.6, 0, 0.6, 0))),
            Block::Bullet(r) => {
                let mut t = TableLayout::new(vec![1, 30]);
                t.row()
                    .element(
                        para(&[Run::t("•").c(BRAND)], 10)
                            .aligned(Alignment::Right)
                            .padded(genpdf::Margins::trbl(0, 1.5, 0, 0)),
                    )
                    .element(para(r, 9))
                    .push()
                    .map_err(|e| e.to_string())?;
                doc.push(t.padded(genpdf::Margins::trbl(0.4, 0, 0.4, 0)));
            }
            Block::Callout { color, title, body } => {
                let mut l = LinearLayout::vertical();
                l.push(para(&[Run::b(title.clone()).c(*color)], 10));
                l.push(Break::new(0.2));
                for p in body {
                    l.push(para(p, 10).padded(genpdf::Margins::trbl(0.4, 0, 0.4, 0)));
                }
                let est: f64 = 12.0
                    + body
                        .iter()
                        .map(|p| {
                            5.0 * (1.0
                                + p.iter().map(|r| r.text.chars().count()).sum::<usize>() as f64
                                    / 95.0)
                                .floor()
                        })
                        .sum::<f64>();
                doc.push(Reserve {
                    mm: est.min(80.0),
                    done: false,
                });
                doc.push(Break::new(0.4));
                doc.push(Bar {
                    inner: l,
                    color: *color,
                });
            }
            Block::Picture(p) => {
                doc.push(pic(p)?);
                doc.push(Break::new(0.4));
            }
            Block::Rule(c) => doc.push(HLine {
                color: *c,
                thick: 1,
            }),
            Block::PageBreak => doc.push(PageBreak::new()),
            Block::Keep(mm) => doc.push(Reserve {
                mm: *mm as f64,
                done: false,
            }),
            Block::Toc => {
                doc.push(para(&[Run::t("Klik judul untuk melompat ke bagian itu. Daftar yang sama ada di panel Bookmark pembaca PDF.").i().c(DIM)], 8));
                doc.push(Break::new(0.4));
                for (level, text, id) in toc {
                    let pg = pages
                        .get(id)
                        .map(|p| p.to_string())
                        .unwrap_or_else(|| "00".into());
                    let size = if *level == 1 { 11 } else { 9 };
                    let mut r = Run::t(text.clone()).c(if *level == 1 { INK } else { BLUE });
                    r.bold = *level == 1;
                    let mut t = TableLayout::new(vec![12, 1]);
                    let left = para(&[r], size).padded(genpdf::Margins::trbl(
                        if *level == 1 { 1.2 } else { 0.3 },
                        0,
                        0.3,
                        if *level == 1 { 0 } else { 6 },
                    ));
                    let right = para(&[Run::b(pg).c(if *level == 1 { INK } else { DIM })], size)
                        .aligned(Alignment::Right)
                        .padded(genpdf::Margins::trbl(
                            if *level == 1 { 1.2 } else { 0.3 },
                            0,
                            0.3,
                            0,
                        ));
                    t.row()
                        .element(left)
                        .element(right)
                        .push()
                        .map_err(|e| e.to_string())?;
                    doc.push(mark(format!("toc0:{}", id)));
                    doc.push(t);
                    doc.push(mark(format!("toc1:{}", id)));
                }
            }
            Block::Grid { cols, cells } => {
                for chunk in cells.chunks(*cols) {
                    let mut t = TableLayout::new(vec![1; *cols]);
                    let mut row = t.row();
                    for c in chunk {
                        let mut l = LinearLayout::vertical();
                        let center = c.pic.is_some();
                        if let Some(p) = &c.pic {
                            l.push(pic(p)?);
                        }
                        for pr in &c.paras {
                            let p = para(pr, 8);
                            if center {
                                l.push(p.aligned(Alignment::Center));
                            } else {
                                l.push(p);
                            }
                        }
                        row.push_element(l.padded(genpdf::Margins::trbl(1, 1, 2, 1)));
                    }
                    for _ in chunk.len()..*cols {
                        row.push_element(Paragraph::new(""));
                    }
                    row.push().map_err(|e| e.to_string())?;
                    doc.push(t);
                }
            }
        }
    }
    Ok(doc)
}

fn pdf_text(s: &str) -> lopdf::Object {
    let mut bytes = vec![0xFE, 0xFF];
    for u in s.encode_utf16() {
        bytes.extend_from_slice(&u.to_be_bytes());
    }
    lopdf::Object::String(bytes, lopdf::StringFormat::Hexadecimal)
}

/// Tambah tautan daftar isi + bookmark (outline) ke PDF yang sudah jadi.
fn add_links(
    bytes: &[u8],
    toc: &Toc,
    marks: &HashMap<String, (usize, f64)>,
) -> Result<Vec<u8>, String> {
    use lopdf::{Dictionary, Object};
    let mut d = lopdf::Document::load_mem(bytes).map_err(|e| e.to_string())?;
    let pages = d.get_pages();
    let pt = |mm: f64| mm * 72.0 / 25.4;
    let page_id = |p: usize| pages.get(&(p as u32)).copied();
    let dest = |id: &str| -> Option<Object> {
        let (p, h) = marks.get(id)?;
        let pid = page_id(*p)?;
        Some(Object::Array(vec![
            Object::Reference(pid),
            Object::Name(b"XYZ".to_vec()),
            Object::Null,
            Object::Real(pt(MARGIN + h + 3.0) as _),
            Object::Null,
        ]))
    };
    // Tautan di daftar isi
    let mut annots: HashMap<lopdf::ObjectId, Vec<Object>> = HashMap::new();
    for (_, _, id) in toc {
        let (Some((p0, h0)), Some((_, h1)), Some(dst)) = (
            marks.get(&format!("toc0:{}", id)),
            marks.get(&format!("toc1:{}", id)),
            dest(id),
        ) else {
            continue;
        };
        let Some(pid) = page_id(*p0) else { continue };
        let mut a = Dictionary::new();
        a.set("Type", Object::Name(b"Annot".to_vec()));
        a.set("Subtype", Object::Name(b"Link".to_vec()));
        a.set(
            "Rect",
            Object::Array(vec![
                Object::Real(pt(MARGIN) as _),
                Object::Real(pt(MARGIN + h1) as _),
                Object::Real(pt(PAGE_W - MARGIN) as _),
                Object::Real(pt(MARGIN + h0) as _),
            ]),
        );
        a.set("Border", Object::Array(vec![0.into(), 0.into(), 0.into()]));
        a.set("Dest", dst);
        let aid = d.add_object(a);
        annots.entry(pid).or_default().push(Object::Reference(aid));
    }
    for (pid, list) in annots {
        if let Ok(Object::Dictionary(pd)) = d.get_object_mut(pid) {
            pd.set("Annots", Object::Array(list));
        }
    }
    // Bookmark: bab (level 1) dengan sub-bab (level 2) di bawahnya
    let mut tree: Vec<(String, String, Vec<(String, String)>)> = Vec::new();
    for (level, text, id) in toc {
        if *level == 1 || tree.is_empty() {
            tree.push((text.clone(), id.clone(), vec![]));
        } else if let Some(last) = tree.last_mut() {
            last.2.push((text.clone(), id.clone()));
        }
    }
    if !tree.is_empty() {
        let root = d.new_object_id();
        let ids: Vec<lopdf::ObjectId> = tree.iter().map(|_| d.new_object_id()).collect();
        for (k, (text, id, kids)) in tree.iter().enumerate() {
            let mut item = Dictionary::new();
            item.set("Title", pdf_text(text));
            item.set("Parent", Object::Reference(root));
            if k > 0 {
                item.set("Prev", Object::Reference(ids[k - 1]));
            }
            if k + 1 < ids.len() {
                item.set("Next", Object::Reference(ids[k + 1]));
            }
            if let Some(dst) = dest(id) {
                item.set("Dest", dst);
            }
            if !kids.is_empty() {
                let kid_ids: Vec<lopdf::ObjectId> =
                    kids.iter().map(|_| d.new_object_id()).collect();
                for (j, (kt, kid)) in kids.iter().enumerate() {
                    let mut ki = Dictionary::new();
                    ki.set("Title", pdf_text(kt));
                    ki.set("Parent", Object::Reference(ids[k]));
                    if j > 0 {
                        ki.set("Prev", Object::Reference(kid_ids[j - 1]));
                    }
                    if j + 1 < kid_ids.len() {
                        ki.set("Next", Object::Reference(kid_ids[j + 1]));
                    }
                    if let Some(dst) = dest(kid) {
                        ki.set("Dest", dst);
                    }
                    d.objects.insert(kid_ids[j], Object::Dictionary(ki));
                }
                item.set("First", Object::Reference(kid_ids[0]));
                item.set("Last", Object::Reference(*kid_ids.last().unwrap()));
                // negatif = tertutup secara bawaan
                item.set("Count", Object::Integer(-(kid_ids.len() as i64)));
            }
            d.objects.insert(ids[k], Object::Dictionary(item));
        }
        let mut r = Dictionary::new();
        r.set("Type", Object::Name(b"Outlines".to_vec()));
        r.set("First", Object::Reference(ids[0]));
        r.set("Last", Object::Reference(*ids.last().unwrap()));
        r.set("Count", Object::Integer(ids.len() as i64));
        d.objects.insert(root, Object::Dictionary(r));
        let cat_id = d
            .trailer
            .get(b"Root")
            .and_then(|o| o.as_reference())
            .map_err(|e| e.to_string())?;
        if let Ok(Object::Dictionary(cat)) = d.get_object_mut(cat_id) {
            cat.set("Outlines", Object::Reference(root));
            cat.set("PageMode", Object::Name(b"UseOutlines".to_vec()));
        }
    }
    let mut out = Vec::new();
    d.save_to(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

pub fn write_pdf(blocks: &[Block], path: &std::path::Path, title: &str) -> Result<(), String> {
    let toc = toc_entries(blocks);
    // Putaran 1: catat nomor halaman tiap bagian
    let rec = Rc::new(RefCell::new(Rec::default()));
    let doc = pdf_document(blocks, title, &toc, &HashMap::new(), &rec)?;
    doc.render(std::io::sink())
        .map_err(|e| format!("Gagal menyusun PDF: {}", e))?;
    let pages: HashMap<String, usize> = rec
        .borrow()
        .marks
        .iter()
        .map(|(k, v)| (k.clone(), v.0))
        .collect();
    // Putaran 2: daftar isi dengan nomor halaman
    let rec = Rc::new(RefCell::new(Rec::default()));
    let doc = pdf_document(blocks, title, &toc, &pages, &rec)?;
    let mut buf = Vec::new();
    doc.render(&mut buf)
        .map_err(|e| format!("Gagal menulis PDF: {}", e))?;
    let marks = rec.borrow().marks.clone();
    let bytes = add_links(&buf, &toc, &marks).unwrap_or(buf);
    std::fs::write(path, bytes).map_err(|e| format!("Tidak bisa menyimpan PDF: {}", e))
}

/// Ekspor sesuai ekstensi file (.docx atau .pdf).
pub fn export(a: &GameAnalysis, opt: &Options, path: &std::path::Path) -> Result<(), String> {
    let blocks = build(a, opt);
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_lowercase();
    match ext.as_str() {
        "docx" => write_docx(&blocks, path),
        "pdf" => write_pdf(
            &blocks,
            path,
            &format!("Game Review {} vs {}", a.info.white, a.info.black),
        ),
        _ => Err("Pilih nama file berakhiran .docx atau .pdf".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn san_detection() {
        for w in [
            "e4", "Nf3", "exd5", "Qxe4+", "O-O", "a8=Q", "Nbd7", "R1e2", "Kxf7",
        ] {
            assert!(is_san(w), "{}", w);
        }
        for w in ["poin", "Raja", "d4/e4", "Q", "ab"] {
            assert!(!is_san(w), "{}", w);
        }
    }
    #[test]
    fn emphasis_marks_moves_and_amounts() {
        let r = emph(
            "Balasan Nxe5 memakan Pion dan untung ±3 poin materi",
            Tone::Danger,
            10.0,
        );
        assert!(r.iter().any(|x| x.bold && x.text.contains("Nxe5")));
        assert!(r.iter().any(|x| x.bold && x.text.contains("±3")));
    }
}
