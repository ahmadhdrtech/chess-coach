//! Halaman Analisis (tata letak ala chess.com):
//! - Papan di tengah dengan bar pemain & bar evaluasi
//! - Panel kanan dengan tab **Analisis** (baris engine, nama pembukaan, daftar langkah, Pelatih),
//!   **Review** (Game Review: akurasi, klasifikasi tiap langkah, momen penting, coba lagi) dan
//!   **Jelajah** (langkah teori dari database pembukaan + statistik Lichess opsional)
//! - Setelah partai selesai, partai langsung masuk arsip dan dibuka di sini tanpa menunggu review.

use std::sync::mpsc::{self, Receiver};

use eframe::egui::{self, Color32, RichText};
use egui_plot::{Line, Plot, PlotPoints, VLine};
use shakmaty::{
    san::SanPlus, Board, Chess, Color, File, Move, Piece, Position, Rank, Role, Square,
};

use crate::analysis::{
    parse_pgn, win_pct_white, GameAnalysis, GameInfo, GameInput, MoveClass, REVIEW_CLASSES,
};
use crate::app::{class_color, show_commentary, App, EngReq, Tab};
use crate::board::{self, Arrow, BoardEvent, BoardView, Movable};
use crate::commentary::{self, Commentary};
use crate::engine::PvLine;
use crate::explain::{self, Comparison, StepExpl};
use crate::features;
use crate::online::ExplorerResult;
use crate::theme;

pub struct Node {
    pub parent: Option<usize>,
    pub children: Vec<usize>,
    pub mv: Option<Move>,
    pub san: String,
    pub pos: Chess,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PanelTab {
    Analysis,
    Review,
    Explore,
}

/// Partai yang sedang dibuka (dari arsip atau baru selesai dimainkan).
pub struct GameCtx {
    pub id: Option<i64>,
    pub info: GameInfo,
    pub user_color: Option<Color>,
    pub review: Option<GameAnalysis>,
    /// Teks hasil partai untuk banner pasca-partai (kosong = bukan pasca-partai)
    pub banner: String,
    /// Node jalur utama per ply (indeks i = ply i+1)
    pub main: Vec<usize>,
}

/// Hasil "Pelatih": penjelasan satu variasi atau perbandingan dua langkah.
pub enum CoachView {
    Line {
        title: String,
        intro: Vec<String>,
        steps: Vec<StepExpl>,
        plans: Vec<String>,
    },
    Compare(Comparison),
}

pub struct CoachPending {
    pub id: u64,
    pub start: Chess,
    pub plies: usize,
}

pub struct BoardState {
    pub nodes: Vec<Node>,
    pub cur: usize,
    pub flipped: bool,
    pub selected: Option<Square>,
    pub pending_promo: Option<(Square, Square)>,
    pub engine_on: bool,
    pub multipv: u32,
    pub depth_limit: u32,
    pub stream_id: Option<u64>,
    pub stream_key: String,
    pub lines: Vec<PvLine>,
    pub depth: u32,
    pub done: bool,
    pub show_arrows: bool,
    pub fen_input: String,
    pub pgn_input: String,
    pub message: String,
    pub editor: bool,
    pub editor_piece: Option<Piece>,
    pub editor_turn: Color,
    pub editor_board: Board,
    pub show_comment: bool,
    pub commentary_cache: Option<(String, usize, Commentary)>,
    pub initialized: bool,
    // --- baru ---
    pub panel: PanelTab,
    pub game: Option<GameCtx>,
    pub coach: Option<CoachView>,
    pub coach_node: usize,
    /// Node posisi awal penjelasan pelatih (variasi dimainkan dari sini)
    pub coach_start: usize,
    /// Jalur node variasi yang sedang ditelusuri dari daftar penjelasan (◀ ▶ mengikuti jalur ini)
    pub follow: Vec<usize>,
    /// Asal jalur: "coach0", "coach1", "hint"
    pub follow_key: String,
    /// Node tempat pengguna berada sebelum masuk ke variasi penjelasan (tujuan "Kembali")
    pub follow_return: Option<usize>,
    pub coach_pending: Option<CoachPending>,
    pub coach_error: String,
    pub compare_pick: String,
    pub show_best: bool,
    pub opening_cache: (usize, Option<(String, String, String)>),
    /// Hasil explorer online per (database, filter, posisi) — posisi yang sudah dimuat tampil seketika
    pub explorer_cache: std::collections::HashMap<String, Result<ExplorerResult, String>>,
    pub explorer_rx: Option<Receiver<(String, Result<ExplorerResult, String>)>>,
    /// Kunci yang sedang diminta & kapan posisi terakhir berubah (jeda singkat sebelum meminta)
    pub explorer_want: Option<(String, std::time::Instant)>,
    /// Indeks explorer lokal "Partai saya": (jumlah partai, sisi, indeks)
    pub explorer_local: Option<(usize, u8, crate::explorer::LocalIndex)>,
    pub review_scroll: Option<Option<usize>>,
    /// Sesi petunjuk bertahap (latihan di papan analisis / review)
    pub hint: crate::coach::CoachSession,
    /// Status ekspor dokumen review (diisi dari thread latar)
    pub export_status: std::sync::Arc<std::sync::Mutex<String>>,
    /// Kartu bawah tab Analisis: 0 = Pelatih, 1 = Posisi, 2 = Alat
    pub side_tab: u8,
    /// Baris engine (multipv) yang ujung variasinya sedang dibuka
    pub ujung: Option<u32>,
    /// Kunci variasi yang sudah tersimpan di Koleksi (untuk tanda ★)
    pub saved_keys: std::collections::HashSet<String>,
    /// Indeks "Koleksiku" untuk Jelajah; None = perlu dibangun ulang
    pub koleksi_index: Option<crate::koleksi::Index>,
}

impl Default for BoardState {
    fn default() -> Self {
        BoardState {
            nodes: vec![Node {
                parent: None,
                children: vec![],
                mv: None,
                san: String::new(),
                pos: Chess::default(),
            }],
            cur: 0,
            flipped: false,
            selected: None,
            pending_promo: None,
            engine_on: true,
            multipv: 3,
            depth_limit: 0,
            stream_id: None,
            stream_key: String::new(),
            lines: Vec::new(),
            depth: 0,
            done: false,
            show_arrows: true,
            fen_input: String::new(),
            pgn_input: String::new(),
            message: String::new(),
            editor: false,
            editor_piece: Some(Piece {
                color: Color::White,
                role: Role::Pawn,
            }),
            editor_turn: Color::White,
            editor_board: Board::default(),
            show_comment: false,
            commentary_cache: None,
            initialized: false,
            panel: PanelTab::Analysis,
            game: None,
            export_status: Default::default(),
            side_tab: 0,
            ujung: None,
            saved_keys: Default::default(),
            koleksi_index: None,
            coach: None,
            coach_node: usize::MAX,
            coach_start: 0,
            follow: Vec::new(),
            follow_key: String::new(),
            follow_return: None,
            coach_pending: None,
            coach_error: String::new(),
            compare_pick: String::new(),
            show_best: false,
            opening_cache: (usize::MAX, None),
            explorer_cache: Default::default(),
            explorer_rx: None,
            explorer_want: None,
            explorer_local: None,
            review_scroll: None,
            hint: Default::default(),
        }
    }
}

impl BoardState {
    pub fn pos(&self) -> &Chess {
        &self.nodes[self.cur].pos
    }

    /// Posisi dari awal sampai posisi sekarang (mengikuti cabang yang sedang dilihat).
    pub fn history(&self) -> Vec<Chess> {
        let mut out = Vec::new();
        let mut n = Some(self.cur);
        while let Some(i) = n {
            out.push(self.nodes[i].pos.clone());
            n = self.nodes[i].parent;
        }
        out.reverse();
        out
    }

    /// Langkah (UCI) dari akar pohon sampai posisi sekarang.
    pub fn path_ucis(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut n = Some(self.cur);
        while let Some(i) = n {
            if let Some(m) = &self.nodes[i].mv {
                out.push(features::move_to_uci(m));
            }
            n = self.nodes[i].parent;
        }
        out.reverse();
        out
    }

    pub fn reset(&mut self, start: Chess) {
        self.nodes = vec![Node {
            parent: None,
            children: vec![],
            mv: None,
            san: String::new(),
            pos: start,
        }];
        self.cur = 0;
        self.selected = None;
        self.lines.clear();
        self.commentary_cache = None;
        self.coach = None;
        self.coach_pending = None;
        self.opening_cache = (usize::MAX, None);
        self.game = None;
        self.follow.clear();
        self.follow_key.clear();
        self.follow_return = None;
    }

    /// Buka partai (dari arsip) di papan analisis. Review dipasang bila sudah ada.
    pub fn load_game(
        &mut self,
        id: Option<i64>,
        g: &GameInput,
        user_color: Option<Color>,
        review: Option<GameAnalysis>,
    ) {
        let (start, _, moves) = match crate::analysis::game_positions(g) {
            Ok(x) => x,
            Err(e) => {
                self.message = e;
                return;
            }
        };
        self.load_line(start, &moves);
        let mut main = Vec::new();
        let mut n = 0;
        while let Some(&c) = self.nodes[n].children.first() {
            main.push(c);
            n = c;
        }
        let has_review = review.is_some();
        self.game = Some(GameCtx {
            id,
            info: g.info.clone(),
            user_color,
            review,
            banner: String::new(),
            main,
        });
        self.flipped = user_color == Some(Color::Black);
        self.cur = 0;
        self.panel = if has_review {
            PanelTab::Review
        } else {
            PanelTab::Analysis
        };
    }

    /// Setelah partai selesai: tampilkan posisi akhir + banner hasil + tombol Game Review.
    pub fn load_post_game(
        &mut self,
        id: Option<i64>,
        g: &GameInput,
        user_color: Option<Color>,
        banner: String,
    ) {
        self.load_game(id, g, user_color, None);
        self.to_end();
        if let Some(gc) = self.game.as_mut() {
            gc.banner = banner;
        }
        self.panel = PanelTab::Analysis;
    }

    pub fn attach_review(&mut self, id: i64, a: GameAnalysis) {
        if let Some(g) = self.game.as_mut() {
            if g.id == Some(id) {
                g.review = Some(a);
            }
        }
    }

    pub fn on_engine_error(&mut self) {
        self.stream_id = None;
        self.stream_key.clear();
        if self.coach_pending.take().is_some() {
            self.coach_error = "Engine gagal menghitung penjelasan.".into();
        }
    }

    /// Hasil permintaan Explain (searchmoves) → bangun penjelasan pelatih.
    pub fn on_explain(&mut self, id: u64, lines: &[PvLine]) {
        let Some(p) = self.coach_pending.as_ref() else {
            return;
        };
        if p.id != id {
            return;
        }
        let p = self.coach_pending.take().unwrap();
        self.stream_key.clear(); // streaming terhenti oleh Explain → mulai lagi
        self.coach_error.clear();
        self.coach = build_coach(&p.start, lines, p.plies);
        if self.coach.is_none() {
            self.coach_error = "Engine tidak memberi variasi untuk posisi ini.".into();
        }
    }

    /// Ply jalur utama partai untuk node aktif (None bila sedang di variasi sampingan).
    pub fn main_ply(&self) -> Option<usize> {
        if self.cur == 0 {
            return Some(0);
        }
        let g = self.game.as_ref()?;
        g.main.iter().position(|&n| n == self.cur).map(|i| i + 1)
    }

    fn goto_main(&mut self, ply: usize) {
        if ply == 0 {
            self.cur = 0;
        } else if let Some(g) = &self.game {
            if let Some(&n) = g.main.get(ply - 1) {
                self.cur = n;
            }
        }
        self.selected = None;
    }

    /// Posisi-posisi dari akar sampai node aktif.
    fn path_positions(&self, node: usize) -> Vec<Chess> {
        let mut out = Vec::new();
        let mut n = node;
        loop {
            out.push(self.nodes[n].pos.clone());
            match self.nodes[n].parent {
                Some(p) => n = p,
                None => break,
            }
        }
        out.reverse();
        out
    }

    /// (eco, nama, keluarga) pembukaan untuk node aktif, di-cache.
    pub fn opening(&mut self) -> Option<(String, String, String)> {
        if self.opening_cache.0 != self.cur {
            let ps = self.path_positions(self.cur);
            let o = crate::openings::book()
                .identify(&ps)
                .map(|(o, _)| (o.eco.clone(), o.name.clone(), o.family.clone()));
            self.opening_cache = (self.cur, o);
        }
        self.opening_cache.1.clone()
    }

    /// Muat satu jalur langkah sebagai jalur utama. `at` = ply yang dipilih (None = akhir).
    pub fn load_line(&mut self, start: Chess, moves: &[Move]) {
        self.reset(start);
        for m in moves {
            self.play(m.clone());
        }
    }

    pub fn go_to_ply(&mut self, ply: usize) {
        let mut n = 0;
        for _ in 0..ply {
            match self.nodes[n].children.first() {
                Some(c) => n = *c,
                None => break,
            }
        }
        self.cur = n;
    }

    /// Mainkan langkah dari node aktif (pakai node anak yang sudah ada bila sama).
    pub fn play(&mut self, m: Move) {
        let uci = features::move_to_uci(&m);
        for &c in &self.nodes[self.cur].children {
            if self.nodes[c]
                .mv
                .as_ref()
                .map(features::move_to_uci)
                .as_deref()
                == Some(uci.as_str())
            {
                self.cur = c;
                self.selected = None;
                return;
            }
        }
        let mut pos = self.pos().clone();
        let san = SanPlus::from_move_and_play_unchecked(&mut pos, &m).to_string();
        let id = self.nodes.len();
        self.nodes.push(Node {
            parent: Some(self.cur),
            children: vec![],
            mv: Some(m),
            san,
            pos,
        });
        self.nodes[self.cur].children.push(id);
        self.cur = id;
        self.selected = None;
    }

    pub fn on_stream(&mut self, id: u64, lines: Vec<PvLine>, depth: u32, done: bool) {
        if self.stream_id == Some(id) {
            self.lines = lines;
            self.depth = depth;
            self.done = done;
        }
    }

    pub fn back(&mut self) {
        if let Some(p) = self.nodes[self.cur].parent {
            self.cur = p;
        }
    }

    pub fn forward(&mut self) {
        // Sedang menelusuri variasi dari penjelasan → ikuti jalurnya
        if let Some(i) = self.follow.iter().position(|&n| n == self.cur) {
            if let Some(&n) = self.follow.get(i + 1) {
                self.cur = n;
                return;
            }
        }
        if let Some(c) = self.nodes[self.cur].children.first() {
            self.cur = *c;
        }
    }

    pub fn to_end(&mut self) {
        if self.follow.contains(&self.cur) {
            if let Some(&n) = self.follow.last() {
                self.cur = n;
                return;
            }
        }
        while let Some(c) = self.nodes[self.cur].children.first() {
            self.cur = *c;
        }
    }

    /// Mainkan variasi (UCI) dari node `start` sebagai cabang di pohon langkah, lalu tampilkan
    /// posisi setelah `upto` langkah. ◀ ▶ / ← → kemudian mengikuti variasi ini.
    pub fn show_line(&mut self, start: usize, ucis: &[String], upto: usize, key: &str) {
        if start >= self.nodes.len() {
            return;
        }
        if !self.follow.contains(&self.cur) || self.follow_return.is_none() {
            self.follow_return = Some(self.cur);
        }
        self.cur = start;
        let mut path = vec![start];
        for u in ucis {
            let Some(m) = features::uci_to_move(self.pos(), u) else {
                break;
            };
            self.play(m);
            path.push(self.cur);
        }
        self.cur = path[upto.min(path.len() - 1)];
        self.follow = path;
        self.follow_key = key.to_string();
        self.selected = None;
    }

    /// Node berada di jalur utama (bukan variasi sampingan)?
    pub fn is_mainline(&self, n: usize) -> bool {
        if n == 0 {
            return true;
        }
        if let Some(g) = &self.game {
            return g.main.contains(&n);
        }
        let mut c = n;
        while let Some(p) = self.nodes[c].parent {
            if self.nodes[p].children.first() != Some(&c) {
                return false;
            }
            c = p;
        }
        true
    }

    /// Sedang berada di variasi sampingan, atau sedang menelusuri variasi penjelasan?
    pub fn off_main(&self) -> bool {
        let in_explained = self.follow.contains(&self.cur)
            && self.follow_return.is_some()
            && self.follow_return != Some(self.cur);
        in_explained || !self.is_mainline(self.cur)
    }

    /// Keluar dari variasi: kembali ke posisi sebelum masuk variasi penjelasan, atau ke titik
    /// percabangan di jalur utama.
    pub fn return_to_main(&mut self) {
        let target = match self.follow_return {
            Some(r) if self.follow.contains(&self.cur) && r < self.nodes.len() => r,
            _ => {
                let mut c = self.cur;
                while !self.is_mainline(c) {
                    match self.nodes[c].parent {
                        Some(p) => c = p,
                        None => break,
                    }
                }
                c
            }
        };
        self.cur = target;
        // Penjelasan variasi selesai dipakai: fokus kembali ke jalur utama
        if self.follow_key.starts_with("coach") {
            self.coach = None;
        }
        self.follow.clear();
        self.follow_key.clear();
        self.follow_return = None;
        self.selected = None;
    }

    /// Indeks langkah (0 = langkah pertama variasi) yang sedang tampil, bila jalur berasal dari `key`.
    pub fn follow_active(&self, key: &str) -> Option<usize> {
        if self.follow_key != key {
            return None;
        }
        let i = self.follow.iter().position(|&n| n == self.cur)?;
        (i > 0).then(|| i - 1)
    }

    /// Node aktif berada di jalur variasi yang berasal dari daftar berawalan `prefix`.
    pub fn in_follow(&self, prefix: &str) -> bool {
        self.follow_key.starts_with(prefix) && self.follow.contains(&self.cur)
    }

    /// Hapus node aktif beserta seluruh lanjutannya (variasi).
    fn delete_from_here(&mut self) {
        let Some(parent) = self.nodes[self.cur].parent else {
            return;
        };
        let id = self.cur;
        self.nodes[parent].children.retain(|c| *c != id);
        self.cur = parent;
        self.follow.clear();
        // Node yatim dibiarkan di vektor (tidak terjangkau) agar indeks tetap valid.
    }

    /// Jadikan variasi aktif sebagai jalur utama di setiap percabangan.
    fn promote(&mut self) {
        let mut n = self.cur;
        while let Some(p) = self.nodes[n].parent {
            let ch = &mut self.nodes[p].children;
            if let Some(i) = ch.iter().position(|c| *c == n) {
                let v = ch.remove(i);
                ch.insert(0, v);
            }
            n = p;
        }
    }

    fn path_moves(&self, node: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut n = node;
        while let Some(p) = self.nodes[n].parent {
            out.push(self.nodes[n].san.clone());
            n = p;
        }
        out.reverse();
        out
    }

    /// PGN jalur utama (dengan header FEN bila posisi awal bukan standar).
    fn mainline_pgn(&self) -> String {
        let root = &self.nodes[0].pos;
        let fen = features::fen_of(root);
        let mut s = String::new();
        if fen != features::fen_of(&Chess::default()) {
            s.push_str(&format!("[SetUp \"1\"]\n[FEN \"{}\"]\n\n", fen));
        }
        let mut n = 0;
        let mut num = root.fullmoves().get();
        let mut turn = root.turn();
        let mut first = true;
        while let Some(&c) = self.nodes[n].children.first() {
            if turn == Color::White {
                s.push_str(&format!("{}. ", num));
            } else if first {
                s.push_str(&format!("{}... ", num));
            }
            s.push_str(&self.nodes[c].san);
            s.push(' ');
            if turn == Color::Black {
                num += 1;
            }
            turn = turn.other();
            first = false;
            n = c;
        }
        s.push('*');
        s
    }
}

fn move_number_label(parent_pos: &Chess, force: bool) -> Option<String> {
    let num = parent_pos.fullmoves().get();
    if parent_pos.turn() == Color::White {
        Some(format!("{}.", num))
    } else if force {
        Some(format!("{}...", num))
    } else {
        None
    }
}

/// Bangun FEN dari papan editor.
fn editor_fen(b: &Board, turn: Color) -> String {
    let mut castle = String::new();
    let has = |sq: Square, c: Color, r: Role| b.piece_at(sq) == Some(Piece { color: c, role: r });
    if has(Square::E1, Color::White, Role::King) {
        if has(Square::H1, Color::White, Role::Rook) {
            castle.push('K');
        }
        if has(Square::A1, Color::White, Role::Rook) {
            castle.push('Q');
        }
    }
    if has(Square::E8, Color::Black, Role::King) {
        if has(Square::H8, Color::Black, Role::Rook) {
            castle.push('k');
        }
        if has(Square::A8, Color::Black, Role::Rook) {
            castle.push('q');
        }
    }
    if castle.is_empty() {
        castle.push('-');
    }
    format!(
        "{} {} {} - 0 1",
        b,
        if turn == Color::White { "w" } else { "b" },
        castle
    )
}

/// Bangun penjelasan dari hasil Explain. `lines[0]` = langkah terbaik (atau kandidat A),
/// `lines[1]` = langkah pembanding (B) bila ada.
pub fn build_coach(start: &Chess, lines: &[PvLine], plies: usize) -> Option<CoachView> {
    let me = start.turn();
    let first = lines.first()?;
    let plans = {
        let mut v = explain::structure_plans(start, me);
        v.extend(explain::pawn_levers(start, me));
        v
    };
    if lines.len() >= 2 && lines[1].pv.first() != first.pv.first() && !lines[1].pv.is_empty() {
        return Some(CoachView::Compare(explain::compare(
            start,
            first,
            &lines[1],
            plies,
            &[],
            &[],
        )));
    }
    let steps = explain::explain_line(start, &first.pv, plies, &[]);
    let label = steps.first().map(|s| s.label.clone()).unwrap_or_default();
    let title = if lines.len() >= 2 {
        format!("{} adalah langkah terbaik di posisi ini", label)
    } else {
        format!("Kenapa {}?", label)
    };
    let mut intro = vec![format!(
        "Skor setelah {}: {} dari sudut pandang {}.",
        label,
        first.score.for_color(me).display(),
        features::color_name(me)
    )];
    if let Some(s) = steps.first() {
        let rs: Vec<&str> = s
            .reasons
            .iter()
            .map(|x| x.as_str())
            .filter(|x| !x.starts_with("langkah tenang"))
            .take(4)
            .collect();
        if !rs.is_empty() {
            intro.push(format!("Tujuan langsung: {}.", rs.join("; ")));
        }
    }
    if let Some(r) = steps.get(1) {
        intro.push(format!(
            "Balasan terbaik lawan {} — engine memperkirakan inilah perlawanan paling kuat.",
            r.label
        ));
    }
    Some(CoachView::Line {
        title,
        intro,
        steps,
        plans,
    })
}

/// Langkah yang diklik di penjelasan pelatih: (variasi 0 = A/utama, 1 = B, indeks langkah)
pub type CoachClick = (u8, usize);

/// Variasi UCI dari penjelasan (0 = A/utama, 1 = pembanding).
pub fn coach_line(v: &CoachView, which: u8) -> Vec<String> {
    let steps = match (v, which) {
        (CoachView::Line { steps, .. }, _) => steps,
        (CoachView::Compare(c), 0) => &c.a_steps,
        (CoachView::Compare(c), _) => &c.b_steps,
    };
    steps.iter().map(|s| s.uci.clone()).collect()
}

/// Tampilkan penjelasan pelatih sebagai kartu langkah. `active` = langkah yang sedang tampil
/// di papan. Mengembalikan langkah yang dipilih; `(9, 0)` = tutup penjelasan.
pub fn show_coach(
    ui: &mut egui::Ui,
    v: &CoachView,
    me: Color,
    active: Option<CoachClick>,
) -> Option<CoachClick> {
    let pal = theme::pal();
    let mut click = None;
    let map = |a: crate::coach::StepAct, w: u8| match a {
        crate::coach::StepAct::Show(i) => Some((w, i)),
        crate::coach::StepAct::Close => Some((9, 0)),
        crate::coach::StepAct::None => None,
    };
    match v {
        CoachView::Line {
            title,
            intro,
            steps,
            plans,
        } => {
            ui.horizontal(|ui| {
                ui.label(theme::caps("Penjelasan langkah terbaik").color(pal.accent));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✕").on_hover_text("Tutup penjelasan").clicked() {
                        click = Some((9, 0));
                    }
                });
            });
            ui.label(theme::h3(title.as_str()));
            // Intro lain (tujuan & balasan) sudah ada di kartu langkah 1 dan 2
            if active.is_none() {
                if let Some(l) = intro.first() {
                    ui.label(theme::sub(l.as_str()));
                }
            }
            ui.add_space(8.0);
            let act = active.and_then(|(x, i)| (x == 0).then_some(i));
            if let Some(c) = map(crate::coach::step_card(ui, steps, me, act, false, true), 0) {
                click = Some(c);
            }
            if !plans.is_empty() {
                ui.add_space(8.0);
                ui.label(theme::caps("Rencana dari struktur pion"));
                for p in plans {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new("•").color(pal.warn));
                        ui.label(p.as_str());
                    });
                }
            }
        }
        CoachView::Compare(c) => {
            ui.horizontal(|ui| {
                ui.label(theme::caps("Perbandingan langkah").color(pal.warn));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("✕").on_hover_text("Tutup penjelasan").clicked() {
                        click = Some((9, 0));
                    }
                });
            });
            ui.label(theme::h2(format!("{} lebih baik daripada {}", c.a_label, c.b_label)));
            for l in &c.verdict {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("•").color(pal.warn));
                    ui.label(l.as_str());
                });
            }
            ui.add_space(8.0);
            let id = ui.id().with("cmp_which");
            let mut which: u8 = active.map(|(w, _)| w).unwrap_or_else(|| ui.data(|d| d.get_temp(id)).unwrap_or(0));
            let la = format!("A · {}", c.a_label);
            let lb = format!("B · {}", c.b_label);
            theme::seg(ui, &mut which, &[(0u8, la.as_str()), (1u8, lb.as_str())]);
            ui.data_mut(|d| d.insert_temp(id, which));
            ui.add_space(6.0);
            let steps = if which == 0 { &c.a_steps } else { &c.b_steps };
            let act = active.and_then(|(x, i)| (x == which).then_some(i));
            if let Some(cl) = map(crate::coach::step_card(ui, steps, me, act, false, true), which) {
                click = Some(cl);
            }
        }
    }
    click
}

const ARROW_ALT: [Color32; 4] = [
    Color32::from_rgba_premultiplied(40, 110, 200, 170),
    Color32::from_rgba_premultiplied(40, 110, 200, 140),
    Color32::from_rgba_premultiplied(40, 110, 200, 115),
    Color32::from_rgba_premultiplied(40, 110, 200, 95),
];

impl App {
    /// Minta penjelasan pelatih: kandidat "*" = langkah terbaik bebas.
    fn coach_request(&mut self, candidates: Vec<String>) {
        let start = self.board.pos().clone();
        if start.is_game_over() {
            return;
        }
        let depth = self.settings.live_depth.max(14);
        let id = self
            .engine
            .explain(&features::fen_of(&start), candidates, depth, start.turn());
        self.board.coach_pending = Some(CoachPending {
            id,
            start,
            plies: self.settings.explain_plies.clamp(2, 20) as usize,
        });
        self.board.coach = None;
        self.board.coach_error.clear();
        self.board.coach_node = self.board.cur;
        self.board.coach_start = self.board.cur;
    }

    /// Penjelasan "kenapa langkah terbaik ≠ langkah yang dimainkan" dari posisi sebelum langkah aktif.
    fn coach_why_move(&mut self) {
        let here = self.board.cur;
        let node = &self.board.nodes[here];
        let (Some(parent), Some(m)) = (node.parent, node.mv.clone()) else {
            return;
        };
        let played = features::move_to_uci(&m);
        self.board.cur = parent;
        self.coach_request(vec!["*".into(), played]);
        self.board.cur = here;
        self.board.coach_node = here;
        self.board.coach_start = parent;
    }

    pub fn ui_board(&mut self, ctx: &egui::Context) {
        if !self.board.initialized {
            self.board.multipv = self.settings.free_multipv.clamp(1, 10);
            self.board.depth_limit = self.settings.free_depth;
            self.board.initialized = true;
        }
        // Engine streaming untuk posisi aktif
        let fen = features::fen_of(self.board.pos());
        let key = format!("{}|{}|{}", fen, self.board.multipv, self.board.depth_limit);
        let game_over = self.board.pos().is_game_over();
        if self.board.engine_on
            && !self.board.editor
            && !game_over
            && self.board.coach_pending.is_none()
        {
            if self.board.stream_key != key {
                let id = self.engine.next_id();
                let turn = self.board.pos().turn();
                self.engine.send(EngReq::Stream {
                    id,
                    fen: fen.clone(),
                    multipv: self.board.multipv,
                    max_depth: self.board.depth_limit,
                    turn,
                });
                self.board.stream_id = Some(id);
                self.board.stream_key = key;
                self.board.lines.clear();
                self.board.depth = 0;
                self.board.done = false;
            }
        } else if self.board.stream_id.is_some() && self.board.coach_pending.is_none() {
            self.engine.send(EngReq::StopStream);
            self.board.stream_id = None;
            self.board.stream_key.clear();
            self.board.lines.clear();
        }
        // Hasil explorer online
        if let Some(rx) = &self.board.explorer_rx {
            if let Ok((k, r)) = rx.try_recv() {
                self.board.explorer_cache.insert(k, r);
                self.board.explorer_rx = None;
            }
        }

        // Navigasi keyboard
        let mut fwd = false;
        if !crate::coach::typing(ctx) && !self.board.editor {
            ctx.input(|i| {
                if i.key_pressed(egui::Key::ArrowLeft) {
                    self.board.back();
                }
                if i.key_pressed(egui::Key::ArrowRight) {
                    fwd = true;
                }
                if i.key_pressed(egui::Key::Home) {
                    self.board.cur = 0;
                }
                if i.key_pressed(egui::Key::End) {
                    self.board.to_end();
                }
                if i.key_pressed(egui::Key::Escape) && self.board.off_main() {
                    self.board.return_to_main();
                }
            });
        }

        if fwd {
            self.step_forward();
        }
        if let Some((from, to)) = self.board.pending_promo {
            let color = self.board.pos().turn();
            match board::promotion_picker(ctx, color) {
                Some(Some(role)) => {
                    self.board.pending_promo = None;
                    if let Some(m) = board::find_promotion(self.board.pos(), from, to, role) {
                        self.board.play(m);
                    }
                }
                Some(None) => self.board.pending_promo = None,
                None => {}
            }
        }

        // Penjelasan untuk posisi lain (sudah pindah di jalur utama) tidak ditempel terus
        if self.board.coach.is_some()
            && !self.board.in_follow("coach")
            && self.board.cur != self.board.coach_node
            && self.board.cur != self.board.coach_start
        {
            self.board.coach = None;
        }
        let pal = theme::pal();
        egui::SidePanel::right("an_panel")
            .exact_width(theme::side_width(ctx))
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(pal.panel)
                    .stroke(egui::Stroke::new(1.0_f32, pal.border)),
            )
            .show(ctx, |ui| {
                let title = match self.board.panel {
                    PanelTab::Review => "Game Review",
                    PanelTab::Explore => "Jelajah Pembukaan",
                    PanelTab::Analysis => "Analisis",
                };
                let sub = match self.board.opening() {
                    Some((eco, name, _)) => {
                        let book = crate::openings::book().contains(self.board.pos());
                        format!("{} {}{}", eco, name, if book { "  ·  teori" } else { "" })
                    }
                    None => match &self.board.game {
                        Some(g) => format!("{} vs {}", g.info.white, g.info.black),
                        _ => "Posisi bebas — mainkan langkah di papan".to_string(),
                    },
                };
                theme::panel_header_sub(ui, title, &sub);
                let mut tab = self.board.panel;
                theme::tabs(
                    ui,
                    &mut tab,
                    &[
                        (PanelTab::Analysis, "Analisis"),
                        (PanelTab::Review, "Review"),
                        (PanelTab::Explore, "Jelajah"),
                    ],
                );
                self.board.panel = tab;
                egui::TopBottomPanel::bottom("an_bottom")
                    .show_separator_line(false)
                    .frame(egui::Frame::new().inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 6,
                        bottom: 12,
                    }))
                    .show_inside(ui, |ui| self.board_bottom(ui));
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 12,
                        bottom: 0,
                    }))
                    .show_inside(ui, |ui| match self.board.panel {
                        PanelTab::Analysis => self.board_analysis_tab(ui),
                        PanelTab::Review => self.board_review_tab(ui),
                        PanelTab::Explore => self.board_explore_tab(ui),
                    });
            });
        egui::CentralPanel::default().show(ctx, |ui| self.board_center(ui));
    }

    /// Navigasi & aksi di dasar panel: tombol kembali ke jalur utama (bila di variasi),
    /// lalu ⏮ ◀ ▶ ⏭ ⇅ dan menu aksi lain.
    fn board_bottom(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal();
        if self.board.off_main() {
            let b = ui
                .add(
                    egui::Button::new(theme::bold("↩  Kembali ke jalur utama   Esc").color(pal.on_accent))
                        .fill(pal.accent)
                        .min_size(egui::vec2(ui.available_width(), 34.0))
                        .corner_radius(8.0),
                )
                .on_hover_text("Keluar dari variasi dan kembali ke posisi partai sebelumnya");
            if b.clicked() {
                self.board.return_to_main();
            }
            ui.add_space(4.0);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = (ui.available_width() - 5.0 * 6.0) / 6.0;
            let btn = |ui: &mut egui::Ui, t: &str, tip: &str| {
                ui.add(egui::Button::new(RichText::new(t).size(16.0)).min_size(egui::vec2(w, 36.0)).corner_radius(8.0))
                    .on_hover_text(tip)
            };
            if btn(ui, "⏮", "Awal (Home)").clicked() {
                self.board.cur = 0;
            }
            if btn(ui, "◀", "Mundur (←)").clicked() {
                self.board.back();
            }
            if btn(ui, "▶", "Maju (→)").clicked() {
                self.step_forward();
            }
            if btn(ui, "⏭", "Akhir (End)").clicked() {
                self.board.to_end();
            }
            if btn(ui, "⇅", "Balik papan").clicked() {
                self.board.flipped = !self.board.flipped;
            }
            ui.add_sized([w, 36.0], egui::Button::new(RichText::new("⋯").size(16.0)).corner_radius(8.0))
                .on_hover_text("Aksi lain");
            let id = ui.make_persistent_id("an_more");
            let resp = ui.response();
            let _ = resp;
            let last = ui.min_rect();
            let r = egui::Rect::from_min_size(egui::pos2(last.right() - w, last.top()), egui::vec2(w, 36.0));
            let click = ui.interact(r, id, egui::Sense::click());
            egui::popup::popup_above_or_below_widget(
                ui,
                id.with("pop"),
                &click,
                egui::AboveOrBelow::Above,
                egui::popup::PopupCloseBehavior::CloseOnClick,
                |ui| {
                    ui.set_min_width(190.0);
                    if ui.button("+  Papan baru").clicked() {
                        self.board.reset(Chess::default());
                    }
                    if ui.button("📋  Salin PGN").clicked() {
                        ui.ctx().copy_text(self.board.mainline_pgn());
                        self.board.message = "PGN disalin.".into();
                    }
                    if ui.button("📋  Salin FEN").clicked() {
                        ui.ctx().copy_text(features::fen_of(self.board.pos()));
                        self.board.message = "FEN disalin.".into();
                    }
                    if ui.button("✎  Editor posisi").clicked() {
                        self.board.editor = true;
                        self.board.editor_board = self.board.pos().board().clone();
                        self.board.editor_turn = self.board.pos().turn();
                    }
                    if ui.button("♟  Main dari posisi ini").clicked() {
                        let pos = self.board.pos().clone();
                        let user = pos.turn();
                        let lvl = self.play.level;
                        self.play_from_position(pos, user, "Lanjutan dari papan analisis", lvl);
                    }
                },
            );
            if click.clicked() {
                ui.memory_mut(|m| m.toggle_popup(id.with("pop")));
            }
        });
        if !self.board.message.is_empty() {
            ui.label(theme::small(&self.board.message));
        }
    }

    fn board_center(&mut self, ui: &mut egui::Ui) {
        if self.board.editor {
            self.board_editor(ui);
            return;
        }
        let b = &self.board;
        let pos = b.pos().clone();
        let main_ply = b.main_ply();
        let review = b.game.as_ref().and_then(|g| g.review.as_ref());
        let mut arrows: Vec<Arrow> = Vec::new();
        let mut badges = Vec::new();
        // Panah kandidat engine
        let in_review = b.panel == PanelTab::Review && review.is_some();
        let fen_here = features::fen_of(&pos);
        let training = b.hint.active_for(&pos) && !b.hint.solved && b.hint.stage < 4;
        let wrong_here =
            (b.hint.wrong.is_some() || b.hint.wrong_req.is_some()) && b.hint.wrong_fen == fen_here;
        let mut marks: Vec<(Square, Color32)> = Vec::new();
        if wrong_here || (b.hint.active_for(&pos) && b.hint.stage > 0) {
            let (a, m) = b.hint.overlay();
            arrows.extend(a);
            marks.extend(m);
        }
        if b.show_arrows && !in_review && !training && !wrong_here && !b.hint.active_for(&pos) {
            let mut seen: Vec<String> = Vec::new();
            for (i, l) in b.lines.iter().take(5).enumerate() {
                if let Some(u) = l.pv.first() {
                    if seen.contains(u) {
                        continue;
                    }
                    seen.push(u.clone());
                    let color = if i == 0 {
                        board::ARROW_BEST
                    } else {
                        ARROW_ALT[(seen.len() - 2).min(3)]
                    };
                    if let Some(a) = board::uci_arrow(&pos, u, color) {
                        arrows.push(a);
                    }
                }
            }
            arrows.reverse();
        }
        // Review: badge klasifikasi & panah langkah terbaik
        if let (Some(r), Some(ply)) = (review, main_ply) {
            if ply > 0 {
                if let Some(rec) = r.moves.get(ply - 1) {
                    if let Some(prev) = features::pos_from_fen(&rec.fen_before) {
                        if let Some(m) = features::uci_to_move(&prev, &rec.uci) {
                            if self.settings.show_badges {
                                badges.push((
                                    board::move_squares(&m).1,
                                    rec.class.badge().to_string(),
                                    class_color(rec.class),
                                ));
                            }
                        }
                        if in_review
                            && !wrong_here
                            && (rec.class.is_error() || b.show_best)
                            && !rec.best_uci.is_empty()
                            && rec.best_uci != rec.uci
                        {
                            if let Some(a) =
                                board::uci_arrow(&prev, &rec.best_uci, board::ARROW_BEST)
                            {
                                arrows.push(a);
                            }
                        }
                    }
                }
            }
        }
        let last = b.nodes[b.cur].mv.as_ref().map(board::move_squares);
        let targets = b
            .selected
            .map(|s| board::legal_targets(&pos, s))
            .unwrap_or_default();
        let side = board::board_side(ui, 44.0, 96.0, 900.0);
        let pad = board::center_pad(ui, side, 30.0, 96.0);
        // Bar pemain
        let (wn, bn) = b
            .game
            .as_ref()
            .map(|g| (g.info.white.clone(), g.info.black.clone()))
            .unwrap_or(("Putih".into(), "Hitam".into()));
        let acc = |c: Color| -> String {
            match review {
                Some(r) => format!(
                    "Akurasi {:.1}",
                    if c == Color::White {
                        r.accuracy_white
                    } else {
                        r.accuracy_black
                    }
                ),
                None => String::new(),
            }
        };
        let you = b.game.as_ref().and_then(|g| g.user_color);
        let label_of = |c: Color| -> (String, String) {
            let name = if c == Color::White {
                wn.clone()
            } else {
                bn.clone()
            };
            let mut info = acc(c);
            if you == Some(c) {
                info = if info.is_empty() {
                    "kamu".into()
                } else {
                    format!("kamu · {}", info)
                };
            }
            (name, info)
        };
        let top = if b.flipped {
            Color::White
        } else {
            Color::Black
        };
        let (tn, ti) = label_of(top);
        ui.horizontal(|ui| {
            ui.add_space(30.0 + pad);
            theme::player_bar(ui, side, &tn, &ti, top == Color::White, None);
        });
        let mut events = Vec::new();
        ui.horizontal_top(|ui| {
            ui.add_space(pad);
            let (wp, lbl) = match (review, main_ply, in_review) {
                _ if training => (50.0, "?".to_string()),
                (Some(r), Some(p), true) => (
                    r.curve.get(p).copied().unwrap_or(50.0),
                    if p == 0 {
                        String::new()
                    } else {
                        r.moves[p - 1].eval_after_text.clone()
                    },
                ),
                _ => (
                    b.lines
                        .first()
                        .map(|l| win_pct_white(l.score))
                        .unwrap_or(50.0),
                    b.lines
                        .first()
                        .map(|l| l.score.display())
                        .unwrap_or_default(),
                ),
            };
            board::eval_bar(ui, wp, side, b.flipped, &lbl);
            let view = BoardView {
                id: "free",
                fade_arrows: true,
                flipped: b.flipped,
                last_move: last,
                selected: b.selected,
                targets,
                arrows,
                badges,
                marks,
                movable: if b.pending_promo.is_none() {
                    Movable::Color(pos.turn())
                } else {
                    Movable::None
                },
                max_size: side,
                ..Default::default()
            };
            events = view.show_pos(ui, &pos);
        });
        let bottom = top.other();
        let (bn2, bi2) = label_of(bottom);
        ui.horizontal(|ui| {
            ui.add_space(30.0 + pad);
            theme::player_bar(ui, side, &bn2, &bi2, bottom == Color::White, None);
        });
        let auto_queen = self.settings.auto_queen;
        let cur_before = self.board.cur;
        let pos_before = pos.clone();
        for ev in events {
            let bs = &mut self.board;
            let attempt = |bs: &mut BoardState, from: Square, to: Square| -> bool {
                let pos = bs.pos().clone();
                if board::matching_moves(&pos, from, to).is_empty() {
                    return false;
                }
                if !auto_queen && board::is_promotion(&pos, from, to) {
                    bs.pending_promo = Some((from, to));
                    bs.selected = None;
                    return true;
                }
                if let Some(m) = board::find_move(&pos, from, to) {
                    bs.play(m);
                    return true;
                }
                false
            };
            match ev {
                BoardEvent::Pick(sq) => bs.selected = Some(sq),
                BoardEvent::Drop { from, to } => {
                    if !attempt(bs, from, to) {
                        bs.selected = None;
                    }
                }
                BoardEvent::Click(sq) => {
                    if let Some(from) = bs.selected {
                        if attempt(bs, from, sq) {
                            continue;
                        }
                    }
                    let turn = bs.pos().turn();
                    let own = bs.pos().board().color_at(sq) == Some(turn);
                    bs.selected = if own && bs.selected != Some(sq) {
                        Some(sq)
                    } else {
                        None
                    };
                }
                BoardEvent::RightClick(_) => {}
            }
        }
        // Mode latihan: nilai langkah yang baru dimainkan dari posisi latihan
        if self.board.cur != cur_before
            && self.board.nodes[self.board.cur].parent == Some(cur_before)
            && training
        {
            if let Some(m) = self.board.nodes[self.board.cur].mv.clone() {
                let best = self.board.hint.best_move();
                if best.as_ref().map(|b| features::move_to_uci(b))
                    == Some(features::move_to_uci(&m))
                    || {
                        let mut a = pos_before.clone();
                        a.play_unchecked(&m);
                        a.is_checkmate()
                    }
                {
                    self.board.hint.solved = true;
                    // XP: menemukan sendiri = bukti analisis; petunjuk memotong setengah
                    let h = &self.board.hint;
                    let (amt, why) = match (h.attempts, h.stage) {
                        (0, 0) => (10, "menemukan langkah terbaik sendiri"),
                        (_, 0) => (6, "memperbaiki setelah salah"),
                        (0, _) => (5, "menemukan langkah (dengan petunjuk)"),
                        _ => (3, "memperbaiki (dengan petunjuk)"),
                    };
                    let key = format!("train:{}:{}", h.fen, crate::koleksi::today());
                    self.gain(amt, why, &key);
                } else {
                    let depth = self.settings.live_depth.max(14);
                    App::coach_wrong(
                        &mut self.engine,
                        &mut self.board.hint,
                        &pos_before,
                        &m,
                        depth,
                    );
                }
            }
        }
    }

    /// Banner setelah partai selesai: hasil + tombol Game Review (satu baris ringkas).
    fn post_game_banner(&mut self, ui: &mut egui::Ui) {
        let Some(g) = &self.board.game else { return };
        if g.banner.is_empty() {
            return;
        }
        let banner = g.banner.clone();
        let id = g.id;
        let reviewed = g.review.is_some();
        let mut start = false;
        let mut again = false;
        let pal = theme::pal();
        theme::callout(ui, pal.info, |ui| {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    ui.label(theme::caps("Partai selesai · tersimpan di Arsip").color(pal.info));
                    ui.add(egui::Label::new(theme::bold(&banner)).truncate());
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Main lagi").clicked() {
                        again = true;
                    }
                    if !reviewed
                        && ui
                            .add(egui::Button::new(theme::bold("★ Review").color(pal.on_accent)).fill(pal.accent))
                            .clicked()
                    {
                        start = true;
                    }
                });
            });
        });
        ui.add_space(8.0);
        if start {
            if let Some(id) = id {
                self.start_review(vec![id]);
            }
            self.board.panel = PanelTab::Review;
        }
        if again {
            self.play.started = false;
            self.play.start = Chess::default();
            self.tab = Tab::Play;
        }
    }

    /// Tab Analisis: engine (ringkas), daftar langkah (tinggi tetap), lalu kartu
    /// Pelatih / Posisi / Alat yang mengisi sisa tinggi — tidak ada gulir halaman.
    fn board_analysis_tab(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal();
        self.post_game_banner(ui);
        let pos = self.board.pos().clone();
        let training_here = self.board.hint.active_for(&pos)
            && !self.board.hint.solved
            && self.board.hint.stage < 4;
        let engine_on0 = self.board.engine_on;
        let eng_name = if self.engine_name.is_empty() { "Stockfish".to_string() } else { self.engine_name.clone() };
        // --- Engine ---
        let history = self.board.history();
        let ending = crate::rules::ending(&history, &self.settings.draw_rules);
        if let Some(e) = &ending {
            let col = if e.is_draw() { pal.info } else { pal.accent };
            theme::callout(ui, col, |ui| {
                ui.label(theme::caps(format!("Partai berakhir · {}", e.result())).color(col));
                ui.label(theme::bold(e.label()));
                if e.is_draw() && !matches!(e, crate::rules::Ending::Stalemate) {
                    ui.label(theme::small("Aturan ini bisa diubah di kartu Alat → Aturan akhir partai."));
                }
            });
            ui.add_space(8.0);
        } else if let Some(w) = crate::rules::warning(&history, &self.settings.draw_rules) {
            theme::pill(ui, &w, pal.warn);
            ui.add_space(6.0);
        }
        let status = if let Some(e) = &ending {
            e.short().to_string()
        } else if !self.board.engine_on {
            "mati".to_string()
        } else {
            format!("d{}{}", self.board.depth, if self.board.done { " ✓" } else { " ·" })
        };
        let mut play_line: Option<(Vec<String>, usize)> = None;
        let mut changed = false;
        // Ringkasan engine satu baris (garis terbaik); semua baris ada di tab Engine.
        egui::Frame::new()
            .fill(pal.sunken)
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(8, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    theme::toggle(ui, &mut self.board.engine_on).on_hover_text("Nyalakan / matikan engine");
                    let right_w = 92.0;
                    let first = self.board.lines.first().cloned();
                    match first.filter(|_| !training_here) {
                        Some(l) => {
                            theme::eval_chip(ui, &l.score.display(), win_pct_white(l.score) >= 50.0);
                            let max = ((ui.available_width() - right_w) / 60.0).floor().max(1.0) as usize;
                            let sans = features::pv_to_san(&pos, &l.pv, max);
                            let mut num = pos.fullmoves().get();
                            let mut turn = pos.turn();
                            for (j, san) in sans.iter().enumerate() {
                                let label = if turn == Color::White {
                                    format!("{}. {}", num, san)
                                } else if j == 0 {
                                    format!("{}… {}", num, san)
                                } else {
                                    san.clone()
                                };
                                let rt = if j == 0 { theme::bold(label) } else { theme::sub(label) };
                                if ui
                                    .add(egui::Label::new(rt).sense(egui::Sense::click()))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    play_line = Some((l.pv.clone(), j + 1));
                                }
                                if turn == Color::Black {
                                    num += 1;
                                }
                                turn = turn.other();
                            }
                        }
                        None => {
                            ui.label(theme::small(if training_here {
                                "Mode latihan — engine disembunyikan"
                            } else if self.board.engine_on && !pos.is_game_over() {
                                "menghitung…"
                            } else {
                                "engine mati"
                            }));
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(RichText::new("⚙").size(13.0), |ui| {
                            ui.label(theme::caps("Baris engine"));
                            changed |= ui.add(egui::Slider::new(&mut self.board.multipv, 1..=10)).changed();
                            ui.label(theme::caps("Batas kedalaman (0 = ∞)"));
                            changed |= ui.add(egui::Slider::new(&mut self.board.depth_limit, 0..=60)).changed();
                            ui.checkbox(&mut self.board.show_arrows, "Panah kandidat di papan");
                        });
                        ui.label(theme::small(&status)).on_hover_text(&eng_name);
                    });
                });
            });
        if changed {
            self.settings.free_multipv = self.board.multipv;
            self.settings.free_depth = self.board.depth_limit;
            self.settings.save();
        }
        if let Some((pv, n)) = play_line {
            for u in pv.iter().take(n) {
                let p = self.board.pos().clone();
                match features::uci_to_move(&p, u) {
                    Some(m) => self.board.play(m),
                    None => break,
                }
            }
        }
        ui.add_space(10.0);

        // --- Daftar langkah (tinggi tetap; 8–10 baris sesuai tinggi layar) ---
        let has_parent = self.board.nodes[self.board.cur].parent.is_some();
        let mut del = false;
        let mut promote = false;
        ui.horizontal(|ui| {
            ui.label(theme::caps("Langkah"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                promote = ui
                    .add_enabled(has_parent, egui::Button::new(RichText::new("⬆").size(12.0)).small())
                    .on_hover_text("Jadikan jalur utama")
                    .clicked();
                del = ui
                    .add_enabled(has_parent, egui::Button::new(RichText::new("🗑").size(12.0)).small())
                    .on_hover_text("Hapus langkah dari sini")
                    .clicked();
            });
        });
        if del {
            self.board.delete_from_here();
        }
        if promote {
            self.board.promote();
        }
        // Sisakan minimal ±240 px untuk kartu Pelatih; daftar langkah 5–10 baris.
        let focus = self.board.coach.is_some()
            || self.board.coach_pending.is_some()
            || (self.board.hint.active_for(&pos) && self.board.hint.stage > 0)
            || self.board.in_follow("hint");
        // Tab Engine butuh ruang lebih (baris engine + ujung variasi)
        let engine_tab = self.board.side_tab == 3 && !focus;
        let reserve = if focus { 360.0 } else if engine_tab { 420.0 } else { 270.0 };
        let rows = tree_rows(&self.board);
        let min_rows = if focus || engine_tab { 3 } else { 4 };
        let rows_fit = (((ui.available_height() - reserve) / 24.0).floor() as usize).clamp(min_rows, 10);
        let goto = crate::movelist::show(ui, "analysis", &rows, Some(self.board.cur), crate::movelist::height_for(rows_fit));
        if let Some(n) = goto {
            self.board.cur = n;
            self.board.selected = None;
        }
        ui.add_space(10.0);

        // --- Kartu Pelatih / Posisi / Alat ---
        // Penjelasan atau latihan baru → tampilkan tab Pelatih
        if self.board.coach_pending.is_some() || self.board.in_follow("coach") || self.board.in_follow("hint") {
            self.board.side_tab = 0;
        }
        let mut tab = self.board.side_tab;
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height((ui.available_height() - 24.0).max(120.0));
            // Saat penjelasan/latihan berjalan, kartu fokus ke pelatih (tanpa tab)
            if !(focus && tab == 0) {
                theme::seg(ui, &mut tab, &[(0u8, "🎓 Pelatih"), (1u8, "📋 Posisi"), (3u8, "⚙ Engine"), (2u8, "🛠 Alat")]);
                ui.add_space(8.0);
            }
            egui::ScrollArea::vertical()
                .id_salt(("an_card", tab))
                .auto_shrink([false, false])
                .show(ui, |ui| match tab {
                    0 => self.coach_section(ui),
                    1 => self.position_section(ui, &pos),
                    3 => self.engine_lines(ui, &pos, training_here, engine_on0),
                    _ => self.board_tools(ui),
                });
        });
        self.board.side_tab = tab;
        let _ = pal;
    }

    /// Tab Engine: semua baris MultiPV, setiap langkah bisa diklik untuk dimainkan.
    /// Muat ulang tanda ★ dan indeks Koleksiku bila koleksi berubah.
    pub fn ensure_koleksi(&mut self) {
        if self.board.koleksi_index.is_some() {
            return;
        }
        let lines = self.db.as_ref().map(crate::koleksi::list).unwrap_or_default();
        self.board.saved_keys = lines.iter().map(|l| l.key()).collect();
        self.board.koleksi_index = Some(crate::koleksi::Index::build(&lines));
    }

    /// Simpan baris engine (atau posisi saat ini bila `pv` kosong) ke Koleksi.
    fn save_to_koleksi(&mut self, pv: &[String], score: Option<crate::engine::Score>, depth: u32, kind: crate::koleksi::Kind) -> bool {
        let Some(db) = self.db.as_ref() else {
            self.notify("Database belum terbuka — tidak bisa menyimpan.");
            return false;
        };
        let start = self.board.nodes[0].pos.clone();
        let prefix = self.board.path_ucis();
        let root = self.board.pos().clone();
        let positions = self.board.history();
        let l = crate::koleksi::SavedLine {
            id: 0,
            folder: crate::koleksi::default_folder(&start, &prefix),
            title: crate::koleksi::default_title(&root, pv, &positions),
            start_fen: features::fen_of(&start),
            prefix,
            moves: pv.to_vec(),
            side: if kind == crate::koleksi::Kind::Point { Some(root.turn()) } else { None },
            kind,
            score,
            depth,
            engine: if self.engine_name.is_empty() { "Stockfish".into() } else { self.engine_name.clone() },
            note: String::new(),
            created: String::new(),
            practiced: 0,
            streak: 0,
            due: String::new(),
        };
        match crate::koleksi::save(db, &l) {
            Ok(_) => {
                self.board.koleksi_index = None;
                true
            }
            Err(e) => {
                self.notify(format!("Gagal menyimpan: {}", e));
                false
            }
        }
    }

    fn engine_lines(&mut self, ui: &mut egui::Ui, pos: &Chess, training_here: bool, engine_on: bool) {
        if training_here {
            theme::empty_state(ui, "🎯", "Mode latihan", "Baris engine disembunyikan sampai kamu menemukan langkahnya atau membuka jawaban.");
            return;
        }
        self.ensure_koleksi();
        let pal = theme::pal();
        // Aksi untuk posisi ini
        let mut save_all = false;
        let mut save_point = false;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            save_all = ui
                .add_enabled(!self.board.lines.is_empty(), egui::Button::new(theme::medium(format!("☆ Simpan {} variasi", self.board.lines.len().max(1)))))
                .on_hover_text("Simpan semua baris engine beserta evaluasi & kedalamannya ke Koleksi")
                .clicked();
            save_point = ui
                .button(theme::medium("⚑ Titik latihan"))
                .on_hover_text("Simpan posisi ini sebagai titik latihan: bisa dimainkan melawan engine dari halaman Main")
                .clicked();
        });
        ui.add_space(6.0);
        if self.board.lines.is_empty() {
            theme::empty_state(ui, "⚙", if engine_on { "Menghitung…" } else { "Engine mati" }, "");
        }
        let mut play_line: Option<(Vec<String>, usize)> = None;
        let mut save_one: Option<usize> = None;
        let mut toggle: Option<u32> = None;
        let lines = self.board.lines.clone();
        for (i, l) in lines.iter().enumerate() {
            let sans = features::pv_to_san(pos, &l.pv, 12);
            let saved = self.board.saved_keys.contains(&crate::koleksi::line_key(pos, &l.pv));
            let open = self.board.ujung == Some(l.multipv);
            ui.horizontal_top(|ui| {
                theme::eval_chip(ui, &l.score.display(), win_pct_white(l.score) >= 50.0);
                let w = (ui.available_width() - 58.0).max(80.0);
                ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::left_to_right(egui::Align::Min).with_main_wrap(true), |ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    let mut num = pos.fullmoves().get();
                    let mut turn = pos.turn();
                    for (j, san) in sans.iter().enumerate() {
                        let label = if turn == Color::White {
                            format!("{}. {}", num, san)
                        } else if j == 0 {
                            format!("{}… {}", num, san)
                        } else {
                            san.clone()
                        };
                        let rt = if j == 0 { theme::bold(label) } else { theme::sub(label) };
                        if ui
                            .add(egui::Label::new(rt).sense(egui::Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            play_line = Some((l.pv.clone(), j + 1));
                        }
                        if turn == Color::Black {
                            num += 1;
                        }
                        turn = turn.other();
                    }
                    if l.pv.len() > sans.len() {
                        ui.label(theme::small(format!("+{}", l.pv.len() - sans.len())));
                    }
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if theme::icon_button(ui, if open { "▴" } else { "▾" }, "Lihat posisi di ujung variasi", 24.0).clicked() {
                        toggle = Some(l.multipv);
                    }
                    let star = if saved { RichText::new("★").color(pal.warn) } else { RichText::new("☆") };
                    if ui
                        .add_enabled(!saved, egui::Button::new(star.size(14.0)).frame(false))
                        .on_hover_text(if saved { "Sudah ada di Koleksi" } else { "Simpan variasi ini ke Koleksi" })
                        .on_disabled_hover_text("Sudah ada di Koleksi")
                        .clicked()
                    {
                        save_one = Some(i);
                    }
                });
            });
            if open {
                self.ujung_card(ui, pos, l, &mut play_line, &mut save_one, i, saved);
            }
            ui.add_space(4.0);
            ui.separator();
        }
        if let Some(m) = toggle {
            self.board.ujung = if self.board.ujung == Some(m) { None } else { Some(m) };
        }
        let mut n_saved = 0;
        if save_all {
            for l in &lines {
                if !self.board.saved_keys.contains(&crate::koleksi::line_key(pos, &l.pv))
                    && self.save_to_koleksi(&l.pv, Some(l.score), l.depth, crate::koleksi::Kind::Line)
                {
                    n_saved += 1;
                }
            }
        }
        if let Some(i) = save_one {
            if let Some(l) = lines.get(i) {
                if self.save_to_koleksi(&l.pv, Some(l.score), l.depth, crate::koleksi::Kind::Line) {
                    n_saved += 1;
                }
            }
        }
        if n_saved > 0 {
            let folder = crate::koleksi::default_folder(&self.board.nodes[0].pos.clone(), &self.board.path_ucis());
            self.notify(format!("★ {} variasi disimpan ke Koleksi › {}", n_saved, folder));
        } else if save_all {
            self.notify("Semua variasi ini sudah ada di Koleksi.");
        }
        if save_point {
            let first = lines.first().cloned();
            let (pv, sc, d) = match &first {
                Some(l) => (l.pv.clone(), Some(l.score), l.depth),
                None => (vec![], None, 0),
            };
            if self.save_to_koleksi(&pv, sc, d, crate::koleksi::Kind::Point) {
                self.notify("⚑ Titik latihan disimpan. Mainkan dari halaman Main › Mulai dari.");
            }
        }
        if let Some((pv, n)) = play_line {
            for u in pv.iter().take(n) {
                let p = self.board.pos().clone();
                match features::uci_to_move(&p, u) {
                    Some(m) => self.board.play(m),
                    None => break,
                }
            }
        }
    }

    /// Kartu ujung variasi: papan kecil posisi akhir + penjelasan + aksi.
    #[allow(clippy::too_many_arguments)]
    fn ujung_card(
        &mut self,
        ui: &mut egui::Ui,
        pos: &Chess,
        l: &PvLine,
        play_line: &mut Option<(Vec<String>, usize)>,
        save_one: &mut Option<usize>,
        i: usize,
        saved: bool,
    ) {
        let pal = theme::pal();
        let (end, n) = crate::koleksi::play_ucis(pos.clone(), &l.pv);
        let last = if n > 0 {
            let (before, _) = crate::koleksi::play_ucis(pos.clone(), &l.pv[..n - 1]);
            features::uci_to_move(&before, &l.pv[n - 1])
                .map(|m| crate::explain::numbered(&before, &shakmaty::san::San::from_move(&before, &m).to_string()))
                .unwrap_or_default()
        } else {
            String::new()
        };
        egui::Frame::new()
            .fill(pal.sunken)
            .corner_radius(8.0)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let side = 132.0_f32.min(ui.available_width() * 0.42);
                    let view = BoardView {
                        id: "ujung",
                        flipped: self.board.flipped,
                        max_size: side,
                        ..Default::default()
                    };
                    view.show_pos(ui, &end);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 3.0;
                        ui.label(theme::caps(format!("Ujung variasi · {} langkah", n)));
                        if !last.is_empty() {
                            ui.label(theme::small(format!("setelah {}", last)));
                        }
                        ui.label(theme::bold(format!("{} · kedalaman {}", l.score.display(), l.depth)));
                        for t in crate::koleksi::describe_end(&end, Some(l.score)) {
                            ui.label(theme::small(t));
                        }
                    });
                });
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("▶ Telusuri sampai ujung").on_hover_text("Mainkan seluruh variasi di papan; engine lalu menganalisis posisi ujungnya").clicked() {
                        *play_line = Some((l.pv.clone(), l.pv.len()));
                    }
                    if !saved && ui.button("☆ Simpan").clicked() {
                        *save_one = Some(i);
                    }
                });
            });
    }

    /// Tab Posisi: komentar otomatis (ancaman, peluang, strategi) + ide pembukaan.
    fn position_section(&mut self, ui: &mut egui::Ui, pos: &Chess) {
        let pal = theme::pal();
        let key = features::fen_of(pos);
        let n = self.board.lines.len().min(3);
        let depth_bucket = (self.board.depth / 4) as usize;
        let fresh = matches!(&self.board.commentary_cache, Some((k, d, _)) if *k == key && *d == depth_bucket * 10 + n);
        if !fresh {
            let lines: Vec<PvLine> = self.board.lines.iter().take(3).cloned().collect();
            let c = commentary::comment(pos, &lines, pos.turn());
            self.board.commentary_cache = Some((key, depth_bucket * 10 + n, c));
        }
        ui.label(theme::small(format!("Dari sudut pandang {} (giliran melangkah)", features::color_name(pos.turn()))));
        ui.add_space(4.0);
        if let Some((_, _, c)) = &self.board.commentary_cache {
            show_commentary(ui, c, "free");
        }
        if let Some((_, name, family)) = self.board.opening() {
            ui.add_space(10.0);
            if let Some(f) = crate::content::content().family_for(&name) {
                let me = pos.turn();
                theme::callout(ui, pal.warn, |ui| {
                    ui.label(theme::caps(format!("Ide pembukaan · {}", f.title)).color(pal.warn));
                    ui.label(&f.idea);
                    ui.label(theme::bold("Arah serangan"));
                    ui.label(format!("Putih: {}", f.attack_white));
                    ui.label(format!("Hitam: {}", f.attack_black));
                    let plans = if me == Color::White { &f.plans_white } else { &f.plans_black };
                    if !plans.is_empty() {
                        ui.label(theme::bold(format!("Rencana untuk {}", features::color_name(me))));
                        for p in plans {
                            ui.label(format!("• {}", p));
                        }
                    }
                    for n in crate::content::content().variation_notes(f, &name) {
                        ui.label(theme::sub(format!("Variasi ini: {}", n.note)).italics());
                    }
                });
            }
            ui.horizontal(|ui| {
                if ui.button("🎓  Pelajari pembukaan ini").clicked() {
                    self.learn.open_family(&family);
                    self.tab = Tab::Learn;
                }
                if ui.button("📖  Langkah teori").clicked() {
                    self.board.panel = PanelTab::Explore;
                }
            });
        }
    }

    /// Pelatih: jelaskan langkah terbaik, bandingkan dua langkah, kenapa langkah yang dimainkan kurang.
    /// Latihan bertahap di posisi aktif (atau umpan balik langkah salah).
    fn training_block(&mut self, ui: &mut egui::Ui) -> bool {
        let pos = self.board.pos().clone();
        let fen = features::fen_of(&pos);
        // Sedang menelusuri variasi jawaban latihan di papan?
        let in_line = self.board.in_follow("hint")
            && self
                .board
                .follow
                .first()
                .map(|&n| features::fen_of(&self.board.nodes[n].pos) == self.board.hint.fen)
                .unwrap_or(false);
        let here = self.board.hint.active_for(&pos) || in_line;
        let wrong_here = (self.board.hint.wrong.is_some() || self.board.hint.wrong_req.is_some())
            && self.board.hint.wrong_fen == fen;
        let hint_start = if in_line {
            self.board.follow[0]
        } else {
            self.board.cur
        };
        let mut show: Option<usize> = None;
        let mut close = false;
        self.board.hint.line_active = self.board.follow_active("hint");
        if !here && !wrong_here {
            return false;
        }
        let pal = theme::pal();
        if self.board.hint.solved && here {
            let me = self
                .board
                .hint
                .pos
                .as_ref()
                .map(|p| p.turn())
                .unwrap_or(pos.turn());
            let active = self.board.hint.line_active;
            ui.label(theme::caps("Latihan selesai").color(pal.accent));
            ui.label(theme::h2("✔ Benar! Itu langkah terbaik."));
            ui.add_space(6.0);
            match crate::coach::step_card(ui, &self.board.hint.answer_steps, me, active, true, true) {
                crate::coach::StepAct::Show(i) => show = Some(i),
                crate::coach::StepAct::Close => close = true,
                crate::coach::StepAct::None => {}
            }
        } else {
            ui.label(theme::caps("Latihan posisi").color(pal.accent));
            ui.label(
                theme::h3(format!(
                    "Giliran {} — mainkan langkah terbaik di papan",
                    features::color_name(
                        self.board
                            .hint
                            .pos
                            .as_ref()
                            .map(|p| p.turn())
                            .unwrap_or(pos.turn())
                    )
                )),
            );
            ui.add_space(6.0);
            match crate::coach::show_panel(ui, &self.board.hint, true) {
                crate::coach::HintAction::Next => {
                    if wrong_here {
                        self.board.back();
                        self.board.hint.retry();
                    }
                    self.board.hint.next_stage();
                }
                crate::coach::HintAction::Retry => {
                    if wrong_here {
                        self.board.back();
                    }
                    let p = self.board.pos().clone();
                    if self.board.hint.pos.is_none() {
                        // umpan balik dari review → mulai latihan di posisi sebelum langkah
                        let plies = self.settings.explain_plies.clamp(2, 20) as usize;
                        let depth = self.settings.live_depth.max(14);
                        App::coach_start(
                            &mut self.engine,
                            &mut self.board.hint,
                            &p,
                            None,
                            plies,
                            depth,
                        );
                    }
                    self.board.hint.retry();
                }
                crate::coach::HintAction::Show(i) => show = Some(i),
                crate::coach::HintAction::Close => self.board.return_to_main(),
                crate::coach::HintAction::None => {}
            }
        }
        if let Some(i) = show {
            let line: Vec<String> = self
                .board
                .hint
                .answer_steps
                .iter()
                .map(|s| s.uci.clone())
                .collect();
            self.board.show_line(hint_start, &line, i + 1, "hint");
        }
        if close && self.board.off_main() {
            self.board.return_to_main();
        }
        ui.add_space(8.0);
        if ui.button("Selesai latihan").clicked() {
            if in_line {
                self.board.return_to_main();
            }
            self.board.hint.clear();
        }
        true
    }

    fn coach_section(&mut self, ui: &mut egui::Ui) {
        let pal = theme::pal();
        let pos = self.board.pos().clone();
        let over = pos.is_game_over();
        let busy = self.board.coach_pending.is_some();
        let has_expl = self.board.coach.is_some();
        // Latihan aktif / umpan balik di posisi ini
        let training = self.training_block(ui);
        if training {
            return;
        }
        if !has_expl && !busy {
            ui.label(theme::sub(format!(
                "Pelatih menelusuri variasi engine ±{} langkah ke depan dan menjelaskan alasannya.",
                self.settings.explain_plies.div_ceil(2)
            )));
            ui.add_space(6.0);
        }
        // Aksi (disembunyikan selama penjelasan tampil agar fokus)
        let w2 = (ui.available_width() - 6.0) / 2.0;
        if !has_expl {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if ui
                .add_enabled(
                    !over && !busy,
                    egui::Button::new(theme::bold("💡  Jelaskan terbaik").color(pal.on_accent))
                        .fill(pal.accent)
                        .min_size(egui::vec2(w2, 32.0)),
                )
                .on_hover_text("Kenapa langkah terbaik engine adalah yang terbaik di posisi ini")
                .clicked()
            {
                self.coach_request(vec!["*".into()]);
            }
            let has_move = self.board.nodes[self.board.cur].mv.is_some();
            if ui
                .add_enabled(has_move && !busy, egui::Button::new(theme::medium("❓  Kenapa bukan ini?")).min_size(egui::vec2(w2, 32.0)))
                .on_hover_text("Bandingkan langkah terakhir di papan dengan langkah terbaik di posisi sebelumnya")
                .clicked()
            {
                self.coach_why_move();
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            if !over
                && ui
                    .add(egui::Button::new(theme::medium("🎯  Latih posisi ini")).min_size(egui::vec2(w2, 30.0)))
                    .on_hover_text("Engine disembunyikan. Mainkan langkahmu di papan; kalau salah, pelatih menunjukkan balasan lawan tanpa membuka jawabannya.")
                    .clicked()
            {
                let plies = self.settings.explain_plies.clamp(2, 20) as usize;
                let depth = self.settings.live_depth.max(14);
                App::coach_start(&mut self.engine, &mut self.board.hint, &pos, None, plies, depth);
                self.board.hint.stage = 0;
            }
            // Bandingkan langkah pilihan dengan langkah terbaik
            if !over {
                let legal = pos.legal_moves();
                let mut opts: Vec<(String, String)> = legal
                    .iter()
                    .map(|m| (features::move_to_uci(m), shakmaty::san::San::from_move(&pos, m).to_string()))
                    .collect();
                opts.sort_by(|a, b| a.1.cmp(&b.1));
                if !opts.iter().any(|(u, _)| *u == self.board.compare_pick) {
                    self.board.compare_pick = opts.first().map(|o| o.0.clone()).unwrap_or_default();
                }
                let cur_label = opts
                    .iter()
                    .find(|(u, _)| *u == self.board.compare_pick)
                    .map(|o| o.1.clone())
                    .unwrap_or_default();
                let mut go = false;
                egui::ComboBox::from_id_salt("cmp_pick")
                    .selected_text(format!("Bandingkan {}", cur_label))
                    .width(w2 - 34.0)
                    .show_ui(ui, |ui| {
                        for (u, s) in &opts {
                            ui.selectable_value(&mut self.board.compare_pick, u.clone(), s);
                        }
                    });
                if ui.add_enabled(!busy, egui::Button::new("▶").min_size(egui::vec2(28.0, 28.0))).on_hover_text("Bandingkan langkah ini dengan langkah terbaik").clicked() {
                    go = true;
                }
                if go {
                    let b = self.board.compare_pick.clone();
                    self.coach_request(vec!["*".into(), b]);
                }
            }
        });
        }
        if busy {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(theme::sub("Pelatih menghitung variasi…"));
            });
        }
        if !self.board.coach_error.is_empty() {
            ui.colored_label(pal.danger, &self.board.coach_error);
        }
        let mut coach_click = None;
        let mut close = false;
        if self.board.coach.is_some() {
            let me = self.coach_side().unwrap_or(pos.turn());
            let active = self.coach_active();
            if let Some(v) = &self.board.coach {
                match show_coach(ui, v, me, active) {
                    Some((9, _)) => close = true,
                    c => coach_click = c,
                }
            }
        }
        if let Some(c) = coach_click {
            self.coach_show(c);
        }
        if close {
            if self.board.in_follow("coach") {
                self.board.return_to_main();
            }
            self.board.coach = None;
        }
    }

    /// Pilih lokasi file lalu susun dokumen review (PDF/Word) di latar belakang.
    /// `ext` = "pdf"/"docx"; None = pengguna memilih lewat ekstensi nama file (bawaan PDF).
    pub fn export_review_dialog(
        &mut self,
        a: GameAnalysis,
        ext: Option<&str>,
        ctx: &egui::Context,
    ) {
        let base = format!(
            "Review {} vs {} {}",
            a.info.white,
            a.info.black,
            a.info.date.replace(['.', '?'], "-").trim_matches('-')
        )
        .replace(['/', '\\', ':', '*', '"', '<', '>', '|'], "_");
        let mut dlg =
            rfd::FileDialog::new().set_file_name(format!("{}.{}", base, ext.unwrap_or("pdf")));
        dlg = match ext {
            Some("docx") => dlg.add_filter("Word", &["docx"]),
            Some(_) => dlg.add_filter("PDF", &["pdf"]),
            None => dlg
                .add_filter("PDF", &["pdf"])
                .add_filter("Word", &["docx"]),
        };
        let Some(mut path) = dlg.save_file() else {
            return;
        };
        let got = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase());
        match (ext, got.as_deref()) {
            (Some(e), g) if g != Some(e) => {
                path.set_extension(e);
            }
            (None, Some("pdf")) | (None, Some("docx")) => {}
            (None, _) => {
                path.set_extension("pdf");
            }
            _ => {}
        }
        let name = if path.extension().and_then(|e| e.to_str()) == Some("docx") {
            "Word"
        } else {
            "PDF"
        };
        let opt = crate::report::Options {
            standard: self.settings.thresholds.style_name().into(),
            focus: crate::report::Focus::from_u8(self.settings.review_focus),
            every_move: self.settings.export_every_move,
        };
        let st = self.board.export_status.clone();
        if let Ok(mut s) = st.lock() {
            *s = format!("⏳ Menyusun dokumen {}…", name);
        }
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let res = crate::report::export(&a, &opt, &path);
            if let Ok(mut s) = st.lock() {
                *s = match res {
                    Ok(()) => format!("✅ Tersimpan: {}", path.display()),
                    Err(e) => format!("❌ {}", e),
                };
            }
            ctx.request_repaint();
        });
    }

    /// Maju satu langkah. Bila ada penjelasan yang belum ditampilkan di posisi ini, ▶ / →
    /// langsung masuk ke variasi penjelasan (papan dan kartu langkah bergerak bersama).
    fn step_forward(&mut self) {
        if self.board.coach.is_some()
            && !self.board.in_follow("coach")
            && self.board.cur == self.board.coach_start
            && self.board.panel == PanelTab::Analysis
        {
            self.coach_show((0, 0));
        } else {
            self.board.forward();
        }
    }

    /// Langkah penjelasan yang sedang tampil di papan.
    fn coach_active(&self) -> Option<CoachClick> {
        self.board
            .follow_active("coach0")
            .map(|i| (0, i))
            .or_else(|| self.board.follow_active("coach1").map(|i| (1, i)))
    }

    /// Mainkan variasi penjelasan di papan sampai langkah yang diklik.
    fn coach_show(&mut self, (which, i): CoachClick) {
        let Some(v) = &self.board.coach else { return };
        let line = coach_line(v, which);
        let start = self.board.coach_start;
        self.board.show_line(
            start,
            &line,
            i + 1,
            if which == 0 { "coach0" } else { "coach1" },
        );
    }

    /// Bilah navigasi saat menelusuri variasi penjelasan.
    fn coach_line_nav(&mut self, ui: &mut egui::Ui) {
        let b = &self.board;
        let i = b.follow.iter().position(|&n| n == b.cur).unwrap_or(0);
        let n = b.follow.len().saturating_sub(1);
        let label = if i == 0 {
            "posisi awal".to_string()
        } else {
            b.nodes[b.cur].san.clone()
        };
        let mut back_to_start = false;
        let mut prev = false;
        let mut next = false;
        let mut end = false;
        let mut ret = false;
        theme::card(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("👁 Variasi di papan:").strong());
                ui.label(format!("{}  ({}/{})", label, i, n));
                back_to_start = ui
                    .button("⏮")
                    .on_hover_text("Posisi awal penjelasan")
                    .clicked();
                prev = ui
                    .button("◀")
                    .on_hover_text("Langkah sebelumnya (←)")
                    .clicked();
                next = ui
                    .button("▶")
                    .on_hover_text("Langkah berikutnya (→)")
                    .clicked();
                end = ui.button("⏭").on_hover_text("Akhir variasi").clicked();
                ret = ui
                    .button(RichText::new("↩ Kembali").strong())
                    .on_hover_text("Kembali ke jalur utama (Esc)")
                    .clicked();
            });
            ui.label(
                RichText::new("Variasi ini juga tercatat sebagai cabang di tabel langkah.")
                    .small()
                    .color(theme::dim()),
            );
        });
        if back_to_start {
            if let Some(&s) = self.board.follow.first() {
                self.board.cur = s;
            }
        }
        if prev {
            self.board.back();
        }
        if next {
            self.board.forward();
        }
        if end {
            self.board.to_end();
        }
        if ret {
            self.board.return_to_main();
        }
    }

    fn coach_side(&self) -> Option<Color> {
        match &self.board.coach {
            Some(CoachView::Line { steps, .. }) => steps.first().map(|s| s.mover),
            Some(CoachView::Compare(c)) => c.a_steps.first().map(|s| s.mover),
            None => None,
        }
    }

    fn board_tools(&mut self, ui: &mut egui::Ui) {
        ui.label(theme::caps("Aturan akhir partai"));
        if crate::rules::rules_ui(ui, &mut self.settings.draw_rules) {
            self.settings.save();
        }
        theme::divider(ui);
        ui.label(theme::caps("Posisi & notasi"));
        ui.horizontal(|ui| {
            if ui.button("Posisi awal").clicked() {
                self.board.reset(Chess::default());
            }
            if ui.button("✎ Editor posisi").clicked() {
                self.board.editor = true;
                self.board.editor_board = self.board.pos().board().clone();
                self.board.editor_turn = self.board.pos().turn();
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.board.fen_input)
                    .hint_text("Tempel FEN…")
                    .desired_width(260.0),
            );
            if ui.button("Muat FEN").clicked() {
                match features::pos_from_fen(self.board.fen_input.trim()) {
                    Some(p) => {
                        self.board.reset(p);
                        self.board.message = "FEN dimuat.".into();
                    }
                    None => self.board.message = "FEN tidak valid.".into(),
                }
            }
        });
        ui.add(
            egui::TextEdit::multiline(&mut self.board.pgn_input)
                .hint_text("Tempel PGN…")
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );
        ui.horizontal(|ui| {
            if ui.button("Muat PGN").clicked() {
                match parse_pgn(&self.board.pgn_input).into_iter().next() {
                    Some(g) => {
                        let names = self.settings.usernames();
                        let color = crate::app::detect_user_color(
                            &g,
                            &names,
                            &self.settings.profile().name,
                        );
                        self.board.load_game(None, &g, color, None);
                        self.board.message = format!(
                            "{} langkah dimuat ({} – {}).",
                            g.sans.len(),
                            g.info.white,
                            g.info.black
                        );
                    }
                    None => self.board.message = "PGN tidak terbaca.".into(),
                }
            }
            if ui.button("Muat & simpan ke Arsip").clicked() {
                let mut n = 0;
                let names = self.settings.usernames();
                let mut last = None;
                for g in parse_pgn(&self.board.pgn_input) {
                    let color =
                        crate::app::detect_user_color(&g, &names, &self.settings.profile().name);
                    if let Some(id) = self.archive_game(&g, color, "") {
                        last = Some(id);
                        n += 1;
                    }
                }
                self.board.message = format!("{} partai disimpan ke Arsip.", n);
                if let Some(id) = last {
                    self.open_game(id, None);
                }
            }
        });
        ui.label(
            RichText::new(format!("FEN: {}", features::fen_of(self.board.pos())))
                .monospace()
                .small()
                .color(theme::dim()),
        );
    }

    // ------------------------------------------------------------------
    // Tab Review
    // ------------------------------------------------------------------
    fn board_review_tab(&mut self, ui: &mut egui::Ui) {
        let ply = self.board.main_ply();
        let Some(mut g) = self.board.game.take() else {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("Belum ada partai yang dibuka")
                        .size(16.0)
                        .strong(),
                );
                ui.label("Selesaikan partai di Main, atau buka partai dari Arsip.");
                if ui.button("📁 Buka Arsip").clicked() {
                    self.tab = Tab::Archive;
                }
            });
            return;
        };
        let id = g.id;
        if g.review.is_none() {
            let running = id.map(|i| self.review_running_for(i)).unwrap_or(false);
            theme::card(ui, |ui| {
                ui.label(RichText::new("Game Review").size(17.0).strong());
                ui.label("Engine menilai setiap langkah: akurasi, langkah brilian/terbaik, kesalahan, peluang terlewat, dan momen penting.");
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.label("Kecepatan:");
                    for (v, t) in [(0u8, "Cepat"), (1, "Standar"), (2, "Mendalam")] {
                        if ui
                            .selectable_label(self.settings.review_speed == v, t)
                            .clicked()
                        {
                            self.settings.review_speed = v;
                            self.settings.save();
                        }
                    }
                });
            });
            ui.add_space(6.0);
            if running {
                if let Some(j) = &self.job {
                    let (_, _, d, t) = j.progress;
                    let frac = if t > 0 { d as f32 / t as f32 } else { 0.0 };
                    ui.add(
                        egui::ProgressBar::new(frac)
                            .text(format!("Menganalisis langkah {}/{}", d, t))
                            .animate(true),
                    );
                }
                ui.label(RichText::new("Kamu tetap bisa menganalisis bebas di tab Analisis selama review berjalan.").small().color(theme::dim()));
            } else if theme::primary_button(ui, "★ Mulai Game Review", 0.0).clicked() {
                let mut gpgn = String::new();
                if id.is_none() {
                    self.board.game = Some(GameCtx {
                        id: None,
                        info: g.info.clone(),
                        user_color: g.user_color,
                        review: None,
                        banner: String::new(),
                        main: g.main.clone(),
                    });
                    gpgn = self.board.mainline_pgn();
                    self.board.game = None;
                }
                match id {
                    Some(i) => self.start_review(vec![i]),
                    None => {
                        // Partai dari PGN yang belum diarsip: simpan dulu
                        let pgn = format!(
                            "[White \"{}\"]\n[Black \"{}\"]\n[Result \"{}\"]\n[Date \"{}\"]\n{}",
                            g.info.white, g.info.black, g.info.result, g.info.date, gpgn
                        );
                        if let Some(gi) = parse_pgn(&pgn).into_iter().next() {
                            let color = g.user_color;
                            if let Some(new_id) = self.archive_game(&gi, color, "") {
                                g.id = Some(new_id);
                                self.start_review(vec![new_id]);
                            }
                        }
                    }
                }
            }
            self.board.game = Some(g);
            return;
        }
        let r = g.review.as_ref().unwrap();
        let user = r.user_color;
        let mut nav: Option<usize> = None;
        let mut retry: Option<usize> = None;
        let mut explain: Option<(Chess, String, String)> = None;
        let mut why: Option<(Chess, Move)> = None;
        let mut try_self: Option<usize> = None;

        let mut rereview = false;
        let mut export: Option<&str> = None;
        // Navigasi momen penting
        ui.add_space(6.0);
        // Fokus analisis: langkahku, langkah lawan, atau keduanya
        if user.is_some() {
            let mut f = self.settings.review_focus;
            let fw = ui.available_width();
            theme::seg_w(ui, &mut f, &[(0u8, "Fokus: langkahku"), (1u8, "Langkah lawan"), (2u8, "Keduanya")], fw)
                .then(|| ())
                .unwrap_or(());
            if f != self.settings.review_focus {
                self.settings.review_focus = f;
                self.settings.save();
            }
        }
        let focus = crate::report::Focus::from_u8(self.settings.review_focus);
        let key_moves: Vec<usize> = r
            .moves
            .iter()
            .filter(|m| {
                focus.includes(user, m.color())
                    && (m.class.is_error()
                        || matches!(m.class, MoveClass::Brilliant | MoveClass::Great))
            })
            .map(|m| m.ply)
            .collect();
        ui.horizontal(|ui| {
            let cur = ply.unwrap_or(0);
            ui.label(theme::caps("Langkah"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                if ui.small_button("▶").on_hover_text("Momen penting berikutnya").clicked() {
                    nav = key_moves.iter().find(|&&p| p > cur).copied();
                }
                if ui.small_button("◀").on_hover_text("Momen penting sebelumnya").clicked() {
                    nav = key_moves.iter().rev().find(|&&p| p < cur).copied();
                }
                ui.label(theme::small(format!("{} momen penting", key_moves.len())));
            });
        });
        // Daftar langkah (compact, berklasifikasi)
        {
            let sans: Vec<(String, Option<Color32>)> = r
                .moves
                .iter()
                .map(|m| {
                    let c = if matches!(m.class, MoveClass::Good | MoveClass::Excellent) {
                        None
                    } else {
                        Some(class_color(m.class))
                    };
                    (format!("{}{}", m.san, m.class.symbol()), c)
                })
                .collect();
            let first_black = r.moves.first().map(|m| !m.white).unwrap_or(false);
            let base = r.moves.first().map(|m| m.move_number as u32).unwrap_or(1);
            let rows = crate::movelist::rows_from_sans(&sans, first_black, base);
            let sel = ply.filter(|p| *p > 0);
            let rows_fit = (((ui.available_height() - 400.0) / 24.0).floor() as usize).clamp(4, 10);
            if let Some(k) = crate::movelist::show(ui, "review", &rows, sel, crate::movelist::height_for(rows_fit)) {
                nav = Some(k);
            }
        }
        // Grafik
        let pts: PlotPoints = r
            .curve
            .iter()
            .enumerate()
            .map(|(i, v)| [i as f64, *v])
            .collect();
        let marks: Vec<(usize, Color32)> = key_moves
            .iter()
            .map(|&p| (p, class_color(r.moves[p - 1].class)))
            .collect();
        let cur = ply.unwrap_or(0);
        ui.add_space(4.0);
        let resp = Plot::new("review_curve")
            .height(50.0)
            .include_y(0.0)
            .include_y(100.0)
            .allow_drag(false)
            .allow_zoom(false)
            .allow_scroll(false)
            .show_axes([false, false])
            .show_grid(false)
            .show(ui, |pu| {
                pu.line(
                    Line::new(pts)
                        .color(theme::dim())
                        .fill(50.0_f32),
                );
                for (p, c) in &marks {
                    pu.vline(
                        VLine::new(*p as f64)
                            .color(c.gamma_multiply(0.7))
                            .width(1.5_f32),
                    );
                }
                pu.vline(VLine::new(cur as f64).color(theme::accent()).width(2.0_f32));
                pu.pointer_coordinate()
            });
        if resp.response.clicked() {
            if let Some(c) = resp.inner {
                nav = Some((c.x.round().max(0.0) as usize).min(r.moves.len()));
            }
        }
        ui.add_space(8.0);
        let rid = egui::Id::new("review_card_tab");
        let mut rtab: u8 = ui.data(|d| d.get_temp(rid)).unwrap_or(0);
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height((ui.available_height() - 24.0).max(120.0));
            theme::seg(ui, &mut rtab, &[(0u8, "Langkah ini"), (1u8, "Ringkasan & ekspor")]);
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .id_salt(("rv_card", rtab, ply))
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if rtab == 0 {
        // Gelembung pelatih untuk langkah aktif
        match ply {
            None => {
                ui.label(RichText::new("Kamu sedang di variasi sampingan. Tekan ↩ Kembali ke jalur utama (atau Esc) untuk kembali ke partai.").color(theme::dim()));
            }
            Some(0) => {
                theme::coach_bubble(ui, theme::accent(), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{} – {}  {}",
                            r.info.white, r.info.black, r.info.result
                        ))
                        .strong()
                        .size(16.0),
                    );
                    let focus = crate::report::Focus::from_u8(self.settings.review_focus);
                    let errs = r
                        .moves
                        .iter()
                        .filter(|m| focus.includes(user, m.color()) && m.class.is_serious())
                        .count();
                    let whose = match (user.is_some(), focus) {
                        (false, _) | (true, crate::report::Focus::Both) => "",
                        (true, crate::report::Focus::Me) => " milikmu",
                        (true, crate::report::Focus::Opponent) => " milik lawan",
                    };
                    ui.label(format!(
                        "Akurasi Putih {:.1} · Hitam {:.1}. {} kesalahan serius{}. Tekan ▶ untuk menelusuri langkah demi langkah, atau klik momen penting di bawah.",
                        r.accuracy_white,
                        r.accuracy_black,
                        errs,
                        whose
                    ));
                });
            }
            Some(p) => {
                let m = &r.moves[p - 1];
                let col = class_color(m.class);
                theme::coach_bubble(ui, col, |ui| {
                    ui.horizontal(|ui| {
                        let (rc, _) =
                            ui.allocate_exact_size(egui::vec2(24.0, 24.0), egui::Sense::hover());
                        ui.painter().circle_filled(rc.center(), 11.0, col);
                        ui.painter().text(
                            rc.center(),
                            egui::Align2::CENTER_CENTER,
                            m.class.badge(),
                            egui::FontId::proportional(11.0),
                            Color32::WHITE,
                        );
                        ui.label(
                            RichText::new(format!(
                                "{}{} {} — {}",
                                m.move_number,
                                if m.white { "." } else { "..." },
                                m.san,
                                m.class.label()
                            ))
                            .strong()
                            .size(16.0)
                            .color(col),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(&m.eval_after_text).monospace().strong());
                        });
                    });
                    if m.best_uci == m.uci {
                        ui.label(format!("{} adalah pilihan engine.", m.san));
                    } else if !m.best_san.is_empty() {
                        ui.label(
                            RichText::new(format!("Langkah terbaik: {}", m.best_san))
                                .strong()
                                .color(theme::accent()),
                        );
                        ui.label(RichText::new(&m.best_line).small().monospace());
                    }
                    ui.label(
                        RichText::new(format!(
                            "Nilai engine — peluang menang {} {:.0}% → {:.0}%{}",
                            features::color_name(m.color()),
                            m.wp_before,
                            m.wp_after,
                            if m.loss > 0.5 {
                                format!(" (−{:.1})", m.loss)
                            } else {
                                String::new()
                            }
                        ))
                        .small(),
                    );
                    if !m.explanation.is_empty() {
                        ui.add_space(3.0);
                        ui.label(&m.explanation);
                    }
                    if let Some(cat) = m.category {
                        ui.add_space(3.0);
                        ui.label(
                            RichText::new(format!(
                                "Kategori: {} · {}",
                                cat.label(),
                                m.phase.label()
                            ))
                            .strong(),
                        );
                        ui.label(RichText::new(cat.advice()).italics());
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if m.class.is_error() && ui.button(RichText::new("❓ Kenapa salah? (di papan)").strong()).on_hover_text("Tunjukkan balasan lawan dan apa yang rusak, dengan panah").clicked() {
                            if let Some(prev) = features::pos_from_fen(&m.fen_before) {
                                if let Some(mv) = features::uci_to_move(&prev, &m.uci) {
                                    why = Some((prev, mv));
                                }
                            }
                        }
                        if m.class.is_error() && ui.button("🎯 Cari sendiri").on_hover_text("Kembali ke posisi sebelum langkah ini dan latih dengan petunjuk bertahap").clicked() {
                            try_self = Some(p);
                        }
                        if m.best_uci != m.uci && !m.best_uci.is_empty() {
                            if ui.button("💡 Jelaskan").on_hover_text("Bandingkan langkah terbaik dengan langkah ini, ±beberapa langkah ke depan").clicked() {
                                if let Some(prev) = features::pos_from_fen(&m.fen_before) {
                                    explain = Some((prev, m.best_uci.clone(), m.uci.clone()));
                                }
                            }
                        }
                        if m.class.is_error() && id.is_some() && ui.button("🔁 Coba lagi").clicked() {
                            retry = Some(p);
                        }
                        let t = if self.board.show_best { "Sembunyikan terbaik" } else { "Tampilkan terbaik" };
                        if !m.class.is_error() && m.best_uci != m.uci && ui.button(t).clicked() {
                            self.board.show_best = !self.board.show_best;
                        }
                    });
                });
            }
        }
        if let Some((prev, mv)) = why {
            let depth = self.settings.live_depth.max(14);
            self.board.hint.clear();
            App::coach_wrong(&mut self.engine, &mut self.board.hint, &prev, &mv, depth);
        }
        // Umpan balik "kenapa salah" untuk posisi ini
        let fen_here = features::fen_of(self.board.pos());
        if (self.board.hint.wrong.is_some() || self.board.hint.wrong_req.is_some())
            && self.board.hint.wrong_fen == fen_here
        {
            if crate::coach::show_panel(ui, &self.board.hint, false)
                != crate::coach::HintAction::None
            {
                try_self = ply;
            }
        }
        if let Some((prev, best, played)) = explain {
            let depth = self.settings.live_depth.max(14);
            let id = self.engine.explain(
                &features::fen_of(&prev),
                vec![best, played],
                depth,
                prev.turn(),
            );
            self.board.coach_pending = Some(CoachPending {
                id,
                start: prev,
                plies: self.settings.explain_plies.clamp(2, 20) as usize,
            });
            self.board.coach = None;
            self.board.coach_node = self.board.cur;
            self.board.coach_start = self.board.nodes[self.board.cur]
                .parent
                .unwrap_or(self.board.cur);
        }
        if self.board.coach_pending.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Pelatih menghitung variasi…");
            });
        }
        let mut coach_click = None;
        if self.board.coach.is_some()
            && (self.board.coach_node == self.board.cur || self.board.in_follow("coach"))
        {
            let me = self.coach_side().unwrap_or(Color::White);
            let active = self.coach_active();
            if let Some(v) = &self.board.coach {
                coach_click = show_coach(ui, v, me, active);
            }
        }
        if let Some(c) = coach_click {
            self.coach_show(c);
        }
                    } else {
        // Ringkasan
        {
                egui::Grid::new("rv_table")
                    .num_columns(3)
                    .spacing([14.0, 3.0])
                    .show(ui, |ui| {
                        ui.label("");
                        ui.label(theme::bold(&r.info.white));
                        ui.label(theme::bold(&r.info.black));
                        ui.end_row();
                        ui.label(RichText::new("Akurasi").strong());
                        for acc in [r.accuracy_white, r.accuracy_black] {
                            ui.label(theme::number(format!("{:.1}", acc), 20.0, theme::accent()));
                        }
                        ui.end_row();
                        ui.label(RichText::new("Performa setara").strong())
                            .on_hover_text("Perkiraan rating dari kehilangan centipawn & persentase blunder di partai ini. Satu partai saja kurang akurat (±400); lihat Rapor untuk perkiraan dari banyak partai.");
                        for white in [true, false] {
                            let m = crate::rapor::game_metric(0, "", "", &r.info.result, r, white);
                            let txt = if m.user_moves >= 8 { format!("≈ {:.0}", (m.elo() / 50.0).round() * 50.0) } else { "–".into() };
                            ui.label(theme::bold(txt)).on_hover_text(format!("{:.0} cp rata-rata · {:.0}% blunder", m.acpl(), m.blunder_pct()));
                        }
                        ui.end_row();
                        for k in REVIEW_CLASSES {
                            let nw = r.moves.iter().filter(|m| m.white && m.class == k).count();
                            let nb = r.moves.iter().filter(|m| !m.white && m.class == k).count();
                            ui.horizontal(|ui| {
                                let (rc, _) = ui.allocate_exact_size(
                                    egui::vec2(18.0, 18.0),
                                    egui::Sense::hover(),
                                );
                                ui.painter().circle_filled(rc.center(), 8.5, class_color(k));
                                ui.painter().text(
                                    rc.center(),
                                    egui::Align2::CENTER_CENTER,
                                    k.badge(),
                                    egui::FontId::proportional(9.0),
                                    Color32::WHITE,
                                );
                                ui.label(RichText::new(k.label()).color(class_color(k)));
                            });
                            for n in [nw, nb] {
                                let t = RichText::new(n.to_string()).strong();
                                ui.label(if n > 0 {
                                    t.color(class_color(k))
                                } else {
                                    t.color(theme::dim())
                                });
                            }
                            ui.end_row();
                        }
                        for (pi, name) in ["Pembukaan", "Middlegame", "Endgame"].iter().enumerate()
                        {
                            ui.label(*name);
                            for c in 0..2 {
                                ui.label(
                                    r.phase_acc[c][pi]
                                        .map(|v| format!("{:.0}%", v))
                                        .unwrap_or_else(|| "–".into()),
                                );
                            }
                            ui.end_row();
                        }
                    });
        }
        ui.add_space(10.0);
        ui.label(theme::caps("Dokumen & review ulang"));
        ui.horizontal_wrapped(|ui| {
            if ui.button("🔁 Review ulang").on_hover_text("Jalankan review lagi dengan kecepatan yang dipilih").clicked() {
                rereview = true;
            }
            let busy = self.board.export_status.lock().map(|s| s.starts_with('⏳')).unwrap_or(false);
            for (label, ext, name) in [("📄 Ekspor PDF", "pdf", "PDF"), ("📝 Ekspor Word", "docx", "Word")] {
                let _ = name;
                let b = ui.add_enabled(!busy, egui::Button::new(label)).on_hover_text(format!(
                    "Simpan review sebagai dokumen {} berwarna: ringkasan, grafik, momen penting dengan diagram & penjelasan, lalu posisi setiap langkah. Bisa dibaca tanpa aplikasi.",
                    name
                ));
                if b.clicked() {
                    export = Some(ext);
                }
            }
        });
        if let Some(ext) = export {
            let a = r.clone();
            self.export_review_dialog(a, Some(ext), ui.ctx());
        }
        if ui
            .checkbox(
                &mut self.settings.export_every_move,
                "Sertakan diagram setiap langkah di dokumen",
            )
            .on_hover_text(
                "Matikan untuk dokumen yang lebih ringkas (hanya ringkasan & momen penting)",
            )
            .changed()
        {
            self.settings.save();
        }
        if let Ok(s) = self.board.export_status.lock() {
            if !s.is_empty() {
                ui.label(RichText::new(s.as_str()).small().color(theme::dim()));
            }
        }
                    }
                });
        });
        ui.data_mut(|d| d.insert_temp(rid, rtab));
        if rereview {
            g.review = None;
        }
        self.board.game = Some(g);
        if rereview {
            if let Some(i) = id {
                self.start_review(vec![i]);
            }
        }
        if let Some(p) = nav {
            self.board.goto_main(p);
        }
        if let Some(p) = try_self {
            if p > 0 {
                self.board.goto_main(p - 1);
                let pos = self.board.pos().clone();
                let plies = self.settings.explain_plies.clamp(2, 20) as usize;
                let depth = self.settings.live_depth.max(14);
                App::coach_start(
                    &mut self.engine,
                    &mut self.board.hint,
                    &pos,
                    None,
                    plies,
                    depth,
                );
                self.board.panel = PanelTab::Analysis;
            }
        }
        if let (Some(p), Some(gid)) = (retry, id) {
            if let Some(row) = self.db.as_ref().and_then(|db| db.move_at(gid, p)) {
                self.drill.load_specific(row);
                self.learn.section = crate::ui_learn::Section::Drill;
                self.tab = Tab::Learn;
            }
        }
    }

    // ------------------------------------------------------------------
    // Tab Jelajah
    // ------------------------------------------------------------------
    fn board_explore_tab(&mut self, ui: &mut egui::Ui) {
        let pos = self.board.pos().clone();
        let h = ui.available_height();
        theme::fixed_section(ui, "Statistik partai", h * 0.56, |_| {}, |ui| {
            self.explorer_section(ui, &pos);
        });
        let pos = self.board.pos().clone();
        ui.add_space(10.0);
        let children = crate::openings::book().children(&pos);
        let mut play = None;
        theme::fill_section(ui, "Langkah teori · 3.800+ variasi bernama", 12.0, |_| {}, |ui| {
        if children.is_empty() {
            ui.label(theme::small("Tidak ada lanjutan teori yang tercatat dari posisi ini."));
        } else {
            let nw = (ui.available_width() - 130.0).max(120.0);
            egui::Grid::new("book_children")
                .num_columns(3)
                .striped(true)
                .spacing([10.0, 4.0])
                .show(ui, |ui| {
                    ui.label(theme::caps("Langkah"));
                    ui.label(theme::caps("Nama"));
                    ui.label(theme::caps("Variasi"));
                    ui.end_row();
                    for c in children.iter() {
                        if ui.button(theme::bold(&c.san)).clicked() {
                            play = Some(c.uci.clone());
                        }
                        let nm = c
                            .name
                            .clone()
                            .map(|n| format!("{} {}", c.eco.clone().unwrap_or_default(), n))
                            .unwrap_or_else(|| "—".into());
                        theme::cell(ui, nw, nm.clone()).on_hover_text(nm);
                        ui.label(theme::sub(c.lines.to_string()));
                        ui.end_row();
                    }
                });
        }
        });
        if let Some(u) = play {
            if let Some(m) = features::uci_to_move(&pos, &u) {
                self.board.play(m);
            }
        }
    }

    /// Statistik partai: Master / Lichess / Pemain Lichess (online) dan Partai saya (arsip lokal).
    /// Hasil dimuat otomatis setiap kali posisi berubah dan disimpan, jadi kembali ke posisi lama tampil seketika.
    /// Sumber Jelajah "Koleksiku": pohon dari variasi yang disimpan.
    fn koleksi_explorer(&mut self, ui: &mut egui::Ui, pos: &Chess) -> Option<String> {
        self.ensure_koleksi();
        let pal = theme::pal();
        let mut play = None;
        let mut explore: Option<i64> = None;
        let mut remove: Option<i64> = None;
        let Some(idx) = self.board.koleksi_index.as_ref() else { return None };
        if idx.lines == 0 {
            theme::empty_state(ui, "☆", "Koleksi masih kosong", "Di tab Analisis › Engine, tekan ☆ pada baris engine untuk menyimpan variasinya di sini.");
            return None;
        }
        let kids = idx.children(pos);
        if kids.is_empty() {
            ui.label(theme::small(format!("Tidak ada variasi tersimpan yang melewati posisi ini ({} variasi di Koleksi).", idx.lines)));
        } else {
            ui.horizontal(|ui| {
                theme::cell(ui, 70.0, theme::caps("Langkah"));
                theme::cell(ui, 64.0, theme::caps("Variasi"));
                theme::cell(ui, 70.0, theme::caps("Ujung"));
                ui.label(theme::caps("Judul"));
            });
            for k in &kids {
                let r = ui.horizontal(|ui| {
                    let r = theme::cell(ui, 70.0, theme::bold(crate::explain::numbered(pos, &k.san)));
                    theme::cell(ui, 64.0, theme::sub(format!("{}", k.count)));
                    let ev = k
                        .avg_cp()
                        .map(|c| format!("{:+.2}", c as f64 / 100.0))
                        .unwrap_or_else(|| "–".into());
                    theme::cell(ui, 70.0, theme::sub(ev));
                    ui.add(egui::Label::new(theme::small(k.titles.join(" · "))).truncate());
                    r
                });
                if r.inner.interact(egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
                    || r.response.interact(egui::Sense::click()).clicked()
                {
                    play = Some(k.uci.clone());
                }
            }
        }
        let here = idx.starting_here(pos);
        if !here.is_empty() {
            ui.add_space(8.0);
            ui.label(theme::caps(format!("Disimpan dari posisi ini · {}", here.len())));
            for id in here {
                let Some(l) = idx.by_id.get(&id) else { continue };
                egui::Frame::new().fill(pal.sunken).corner_radius(8.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        if let Some(s) = l.score {
                            theme::eval_chip(ui, &s.display(), win_pct_white(s) >= 50.0);
                        }
                        ui.add(egui::Label::new(theme::medium(&l.title)).truncate());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if theme::icon_button(ui, "🗑", "Hapus dari Koleksi", 22.0).clicked() {
                                remove = Some(id);
                            }
                            if ui.button("▶ Telusuri").clicked() {
                                explore = Some(id);
                            }
                        });
                    });
                    if !l.moves.is_empty() {
                        ui.label(theme::small(l.line_text(16)));
                    }
                    let mut meta = vec![l.folder.clone()];
                    if l.depth > 0 {
                        meta.push(format!("d{} {}", l.depth, l.engine));
                    }
                    if l.kind == crate::koleksi::Kind::Point {
                        meta.push("titik latihan".into());
                    }
                    ui.label(theme::small(meta.join(" · ")).color(theme::muted()));
                });
                ui.add_space(4.0);
            }
        }
        if let Some(id) = explore {
            let moves = self.board.koleksi_index.as_ref().and_then(|i| i.by_id.get(&id)).map(|l| l.moves.clone()).unwrap_or_default();
            for u in &moves {
                let p = self.board.pos().clone();
                match features::uci_to_move(&p, u) {
                    Some(m) => self.board.play(m),
                    None => break,
                }
            }
        }
        if let Some(id) = remove {
            if let Some(db) = self.db.as_ref() {
                crate::koleksi::delete(db, id);
            }
            self.board.koleksi_index = None;
            self.notify("Variasi dihapus dari Koleksi.");
        }
        play
    }

    fn explorer_section(&mut self, ui: &mut egui::Ui, pos: &Chess) {
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            for (k, label, tip) in [
                (
                    "masters",
                    "Master",
                    "Partai master papan (rating 2200+), Lichess Masters database",
                ),
                (
                    "lichess",
                    "Lichess",
                    "Jutaan partai online di Lichess, bisa difilter kecepatan & rating",
                ),
                (
                    "player",
                    "Pemain Lichess",
                    "Partai seorang pemain Lichess (mis. akunmu atau calon lawan)",
                ),
                (
                    "local",
                    "Partai saya",
                    "Partai di arsipmu sendiri — tanpa internet & tanpa token",
                ),
                (
                    "koleksi",
                    "Koleksiku",
                    "Variasi engine dan titik latihan yang kamu simpan",
                ),
            ] {
                if ui
                    .selectable_label(self.settings.explorer_db == k, label)
                    .on_hover_text(tip)
                    .clicked()
                    && self.settings.explorer_db != k
                {
                    self.settings.explorer_db = k.to_string();
                    changed = true;
                }
            }
        });
        // Filter
        let db = self.settings.explorer_db.clone();
        if db == "lichess" || db == "player" {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Kecepatan:").small().color(theme::dim()));
                for (k, l) in [
                    ("bullet", "Bullet"),
                    ("blitz", "Blitz"),
                    ("rapid", "Rapid"),
                    ("classical", "Klasik"),
                ] {
                    changed |= toggle_chip(ui, &mut self.settings.explorer_speeds, k, l);
                }
            });
        }
        if db == "lichess" {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Rating:").small().color(theme::dim()));
                for k in [
                    "1000", "1200", "1400", "1600", "1800", "2000", "2200", "2500",
                ] {
                    changed |= toggle_chip(ui, &mut self.settings.explorer_ratings, k, k);
                }
            });
        }
        if db == "player" {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Pemain:").small().color(theme::dim()));
                let r = ui.add(
                    egui::TextEdit::singleline(&mut self.settings.explorer_player)
                        .hint_text("nama Lichess")
                        .desired_width(140.0),
                );
                changed |= r.lost_focus();
                for (k, l) in [("white", "sebagai Putih"), ("black", "sebagai Hitam")] {
                    if ui
                        .selectable_label(self.settings.explorer_color == k, l)
                        .clicked()
                        && self.settings.explorer_color != k
                    {
                        self.settings.explorer_color = k.into();
                        changed = true;
                    }
                }
            });
        }
        if db == "local" {
            ui.horizontal(|ui| {
                for (v, l) in [
                    (0u8, "Semua partai"),
                    (1u8, "Saat saya Putih"),
                    (2u8, "Saat saya Hitam"),
                ] {
                    if ui
                        .selectable_label(self.settings.explorer_side == v, l)
                        .clicked()
                        && self.settings.explorer_side != v
                    {
                        self.settings.explorer_side = v;
                        changed = true;
                    }
                }
            });
        }
        if changed {
            self.settings.save();
        }

        let mut play: Option<String> = None;
        if db == "koleksi" {
            play = self.koleksi_explorer(ui, pos);
        } else if db == "local" {
            // Indeks lokal: dibangun ulang bila arsip bertambah/berkurang atau sisi berubah
            let count = self.db.as_ref().map(|d| d.game_count()).unwrap_or(0);
            let side = self.settings.explorer_side;
            let stale = self
                .board
                .explorer_local
                .as_ref()
                .map(|(n, s, _)| *n != count || *s != side)
                .unwrap_or(true);
            if stale {
                let games = self.db.as_ref().map(|d| d.all_pgns()).unwrap_or_default();
                let sd = match side {
                    1 => crate::explorer::Side::MeWhite,
                    2 => crate::explorer::Side::MeBlack,
                    _ => crate::explorer::Side::All,
                };
                self.board.explorer_local =
                    Some((count, side, crate::explorer::LocalIndex::build(&games, sd)));
            }
            if let Some((_, _, idx)) = &self.board.explorer_local {
                let r = idx.lookup(pos);
                if r.moves.is_empty() {
                    ui.label(RichText::new(format!("Belum ada partai di arsipmu yang melewati posisi ini ({} partai di arsip).", count)).color(theme::dim()));
                } else {
                    play = explorer_table(ui, &r, |uci| idx.mine(pos, uci));
                }
            }
        } else {
            let q = crate::online::ExplorerQuery {
                db: db.clone(),
                speeds: self.settings.explorer_speeds.clone(),
                ratings: self.settings.explorer_ratings.clone(),
                player: self.settings.explorer_player.clone(),
                color: self.settings.explorer_color.clone(),
            };
            let fen = features::fen_of(pos);
            let key = q.key(&fen);
            let cached = self.board.explorer_cache.contains_key(&key);
            let loading = self.board.explorer_rx.is_some();
            ui.horizontal(|ui| {
                ui.checkbox(&mut self.settings.explorer_auto, "Muat otomatis").on_hover_text("Ambil statistik setiap kali langkah berganti (seperti di chess.com & Lichess)");
                if ui.add_enabled(!loading, egui::Button::new(if cached { "↻ Muat ulang" } else { "Muat" })).clicked() {
                    self.board.explorer_cache.remove(&key);
                    self.board.explorer_want = Some((key.clone(), std::time::Instant::now() - std::time::Duration::from_secs(1)));
                }
                if loading {
                    ui.spinner();
                }
            });
            let token = self.settings.lichess_token.clone();
            if token.trim().is_empty() {
                ui.label(RichText::new("Database online butuh token Lichess gratis (isi di Pengaturan). \"Partai saya\" dan langkah teori di bawah tetap jalan tanpa internet.").small().color(theme::dim()));
            }
            // Jadwalkan permintaan: posisi harus diam sebentar (mis. saat menahan tombol panah) agar tidak membanjiri server
            let auto = self.settings.explorer_auto;
            if !self.board.explorer_cache.contains_key(&key) && !token.trim().is_empty() {
                match &self.board.explorer_want {
                    Some((k, _)) if *k == key => {}
                    _ if auto => {
                        self.board.explorer_want = Some((key.clone(), std::time::Instant::now()))
                    }
                    _ => {}
                }
            }
            if let Some((k, t)) = self.board.explorer_want.clone() {
                if k == key
                    && self.board.explorer_rx.is_none()
                    && !self.board.explorer_cache.contains_key(&key)
                {
                    let wait = std::time::Duration::from_millis(350);
                    if t.elapsed() >= wait {
                        self.board.explorer_want = None;
                        let (tx, rx) = mpsc::channel();
                        let ctx = ui.ctx().clone();
                        let q2 = q.clone();
                        let k2 = key.clone();
                        std::thread::spawn(move || {
                            let r = crate::online::explorer(&fen, &q2, &token);
                            let _ = tx.send((k2, r));
                            ctx.request_repaint();
                        });
                        self.board.explorer_rx = Some(rx);
                    } else {
                        ui.ctx().request_repaint_after(wait - t.elapsed());
                    }
                } else if k != key {
                    self.board.explorer_want = None;
                }
            }
            match self.board.explorer_cache.get(&key) {
                Some(Ok(r)) if r.moves.is_empty() => {
                    ui.label(
                        RichText::new("Tidak ada partai di database ini untuk posisi ini.")
                            .color(theme::dim()),
                    );
                }
                Some(Ok(r)) => {
                    play = explorer_table(ui, r, |_| None);
                }
                Some(Err(e)) => {
                    ui.colored_label(Color32::from_rgb(230, 120, 90), e);
                }
                None if loading || self.board.explorer_want.is_some() => {
                    ui.label(RichText::new("Memuat…").color(theme::dim()));
                }
                None => {}
            }
        }
        ui.label(
            RichText::new("Chess.com tidak menyediakan database pembukaan untuk aplikasi lain, jadi yang tersedia: Master, Lichess, Pemain Lichess (online), dan Partai saya (offline).")
                .small()
                .color(theme::dim()),
        );
        if let Some(u) = play {
            if let Some(m) = features::uci_to_move(pos, &u) {
                self.board.play(m);
            }
        }
    }

    fn board_editor(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.heading("Editor posisi");
            ui.label(RichText::new("Klik petak untuk menaruh buah · seret untuk memindah · klik kanan untuk menghapus").weak());
        });
        // Palet
        ui.horizontal(|ui| {
            for color in [Color::White, Color::Black] {
                for role in [
                    Role::King,
                    Role::Queen,
                    Role::Rook,
                    Role::Bishop,
                    Role::Knight,
                    Role::Pawn,
                ] {
                    let piece = Piece { color, role };
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::Vec2::splat(44.0), egui::Sense::click());
                    let sel = self.board.editor_piece == Some(piece);
                    ui.painter().rect_filled(
                        rect,
                        4.0,
                        if sel {
                            Color32::from_rgb(90, 160, 230)
                        } else {
                            theme::board_light()
                        },
                    );
                    board::draw_piece(ui.painter(), rect.center(), 44.0, color, role);
                    if resp.clicked() {
                        self.board.editor_piece = Some(piece);
                    }
                }
                ui.add_space(8.0);
            }
            if ui
                .selectable_label(self.board.editor_piece.is_none(), "🧽 Hapus")
                .clicked()
            {
                self.board.editor_piece = None;
            }
        });
        let side = board::board_side(ui, 0.0, 90.0, 760.0);
        let view = BoardView {
            id: "editor",
            flipped: self.board.flipped,
            movable: Movable::Both,
            max_size: side,
            ..Default::default()
        };
        let events = view.show(ui, &self.board.editor_board.clone(), None);
        for ev in events {
            let b = &mut self.board.editor_board;
            match ev {
                BoardEvent::Click(sq) => match self.board.editor_piece {
                    Some(p) => {
                        if b.piece_at(sq) == Some(p) {
                            b.discard_piece_at(sq);
                        } else {
                            b.set_piece_at(sq, p);
                        }
                    }
                    None => b.discard_piece_at(sq),
                },
                BoardEvent::Drop { from, to } => {
                    if let Some(p) = b.remove_piece_at(from) {
                        b.set_piece_at(to, p);
                    }
                }
                BoardEvent::RightClick(sq) => b.discard_piece_at(sq),
                BoardEvent::Pick(_) => {}
            }
        }
        ui.horizontal(|ui| {
            ui.label("Giliran:");
            ui.radio_value(&mut self.board.editor_turn, Color::White, "Putih");
            ui.radio_value(&mut self.board.editor_turn, Color::Black, "Hitam");
            if ui.button("Kosongkan").clicked() {
                self.board.editor_board = Board::empty();
            }
            if ui.button("Posisi awal").clicked() {
                self.board.editor_board = Board::default();
            }
            if ui.button(RichText::new("✔ Selesai & analisis").strong()).clicked() {
                let fen = editor_fen(&self.board.editor_board, self.board.editor_turn);
                match features::pos_from_fen(&fen) {
                    Some(p) => {
                        self.board.reset(p);
                        self.board.editor = false;
                        self.board.message = "Posisi dari editor dimuat.".into();
                    }
                    None => {
                        self.board.message = "Posisi tidak sah (cek: tepat 1 raja per sisi, raja yang tidak melangkah tidak boleh sedang diskak, tidak ada pion di baris 1/8).".into();
                    }
                }
            }
            if ui.button("Batal").clicked() {
                self.board.editor = false;
            }
        });
        if !self.board.message.is_empty() {
            ui.label(RichText::new(&self.board.message).color(Color32::from_rgb(230, 150, 80)));
        }
        let _ = (File::A, Rank::First);
    }
}

/// Tampilkan jalur dari `node` (anak-anaknya) dengan variasi dalam kurung.
/// Warna klasifikasi review untuk node jalur utama.
fn node_class(b: &BoardState, id: usize) -> Option<MoveClass> {
    let g = b.game.as_ref()?;
    let r = g.review.as_ref()?;
    let i = g.main.iter().position(|&n| n == id)?;
    r.moves.get(i).map(|m| m.class)
}

fn node_cell(b: &BoardState, id: usize) -> crate::movelist::Cell {
    let node = &b.nodes[id];
    let (san, color) = match node_class(b, id) {
        Some(c) => (
            format!("{}{}", node.san, c.symbol()),
            if matches!(c, MoveClass::Good | MoveClass::Excellent) {
                None
            } else {
                Some(class_color(c))
            },
        ),
        None => (node.san.clone(), None),
    };
    crate::movelist::Cell {
        key: id,
        san,
        color,
    }
}

/// Token variasi (datar, sub-variasi dalam kurung).
fn variation_tokens(
    b: &BoardState,
    start: usize,
    depth: usize,
    out: &mut Vec<crate::movelist::Token>,
) {
    use crate::movelist::Token;
    let mut n = start;
    let mut force = true;
    loop {
        let node = &b.nodes[n];
        let parent = &b.nodes[node.parent.unwrap_or(0)].pos;
        let mut c = node_cell(b, n);
        if let Some(num) = move_number_label(parent, force) {
            c.san = format!("{} {}", num, c.san);
        }
        out.push(Token::Move(c));
        force = false;
        let Some(&first) = node.children.first() else {
            break;
        };
        // Sub-variasi dari node ini (saudara dari `first`)
        let subs: Vec<usize> = node.children.iter().skip(1).copied().collect();
        if !subs.is_empty() && depth < 4 {
            // langkah utama variasi dulu, lalu cabangnya
            let fnode = &b.nodes[first];
            let mut fc = node_cell(b, first);
            if let Some(num) = move_number_label(&node.pos, false) {
                fc.san = format!("{} {}", num, fc.san);
            }
            out.push(Token::Move(fc));
            for v in subs {
                out.push(Token::Text("(".into()));
                variation_tokens(b, v, depth + 1, out);
                out.push(Token::Text(")".into()));
            }
            force = true;
            match fnode.children.first() {
                Some(&nx) => {
                    n = nx;
                    continue;
                }
                None => break,
            }
        }
        n = first;
    }
}

/// Baris tabel langkah untuk pohon variasi papan analisis.
pub fn tree_rows(b: &BoardState) -> Vec<crate::movelist::Row> {
    use crate::movelist::Row;
    let mut rows: Vec<Row> = Vec::new();
    let mut n = 0usize;
    let mut open = false; // baris terakhir masih bisa diisi langkah Hitam
    while let Some(&c) = b.nodes[n].children.first() {
        let parent = &b.nodes[n].pos;
        let num = parent.fullmoves().get();
        let cell = node_cell(b, c);
        if parent.turn() == Color::White {
            rows.push(Row {
                num,
                white: Some(cell),
                ..Default::default()
            });
            open = true;
        } else {
            match rows.last_mut() {
                Some(r) if open && r.num == num && r.black.is_none() => r.black = Some(cell),
                _ => rows.push(Row {
                    num,
                    black: Some(cell),
                    ..Default::default()
                }),
            }
            open = false;
        }
        let subs: Vec<usize> = b.nodes[n].children.iter().skip(1).copied().collect();
        if !subs.is_empty() {
            if let Some(r) = rows.last_mut() {
                for v in subs {
                    let mut t = Vec::new();
                    variation_tokens(b, v, 0, &mut t);
                    r.sub.push(t);
                }
            }
            open = false;
        }
        n = c;
    }
    rows
}

/// Chip pilihan ganda untuk daftar dipisah koma (mis. kecepatan, rating). Minimal satu tetap terpilih.
fn toggle_chip(ui: &mut egui::Ui, list: &mut String, key: &str, label: &str) -> bool {
    let mut items: Vec<String> = list
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    let on = items.iter().any(|x| x == key);
    if ui.selectable_label(on, label).clicked() {
        if on {
            if items.len() > 1 {
                items.retain(|x| x != key);
            }
        } else {
            items.push(key.to_string());
        }
        let new = items.join(",");
        if new != *list {
            *list = new;
            return true;
        }
    }
    false
}

/// Tabel statistik langkah (gaya explorer chess.com/Lichess). `mine` = skor pengguna untuk langkah itu.
/// Mengembalikan langkah (UCI) yang diklik.
fn explorer_table(
    ui: &mut egui::Ui,
    r: &ExplorerResult,
    mine: impl Fn(&str) -> Option<(u64, u64, u64)>,
) -> Option<String> {
    let mut play = None;
    let total = (r.white + r.draws + r.black).max(1);
    ui.label(
        RichText::new(format!("{} partai", r.white + r.draws + r.black)).color(theme::dim()),
    );
    let has_mine = r.moves.iter().any(|m| mine(&m.uci).is_some());
    let has_rating = r.moves.iter().any(|m| m.average_rating.is_some());
    egui::Grid::new("explorer_rows")
        .num_columns(3 + has_rating as usize + has_mine as usize)
        .spacing([8.0, 4.0])
        .striped(true)
        .show(ui, |ui| {
            ui.label(RichText::new("Langkah").small().color(theme::dim()));
            ui.label(RichText::new("Partai").small().color(theme::dim()));
            ui.label(
                RichText::new("Putih / Seri / Hitam")
                    .small()
                    .color(theme::dim()),
            );
            if has_rating {
                ui.label(RichText::new("Rating").small().color(theme::dim()));
            }
            if has_mine {
                ui.label(RichText::new("Skormu").small().color(theme::dim()));
            }
            ui.end_row();
            for m in r.moves.iter().take(15) {
                if ui
                    .add_sized(
                        [58.0, 22.0],
                        egui::Button::new(RichText::new(&m.san).strong()),
                    )
                    .on_hover_text("Mainkan langkah ini")
                    .clicked()
                {
                    play = Some(m.uci.clone());
                }
                let t = m.total().max(1);
                ui.label(format!(
                    "{}  ({:.0}%)",
                    m.total(),
                    100.0 * m.total() as f64 / total as f64
                ));
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(170.0, 16.0), egui::Sense::hover());
                let p = ui.painter();
                let wf = m.white as f32 / t as f32;
                let df = m.draws as f32 / t as f32;
                let segs = [
                    (wf, Color32::from_rgb(238, 238, 238), Color32::BLACK),
                    (df, Color32::from_rgb(150, 150, 150), Color32::BLACK),
                    (1.0 - wf - df, Color32::from_rgb(45, 45, 45), Color32::WHITE),
                ];
                let mut x = rect.min.x;
                for (f, c, tc) in segs {
                    let w = rect.width() * f;
                    let rr = egui::Rect::from_min_size(
                        egui::pos2(x, rect.min.y),
                        egui::vec2(w, rect.height()),
                    );
                    p.rect_filled(rr, 0.0, c);
                    if f >= 0.18 {
                        p.text(
                            rr.center(),
                            egui::Align2::CENTER_CENTER,
                            format!("{:.0}%", f * 100.0),
                            egui::FontId::proportional(10.5),
                            tc,
                        );
                    }
                    x += w;
                }
                resp.on_hover_text(format!(
                    "Putih menang {} · seri {} · Hitam menang {}",
                    m.white, m.draws, m.black
                ));
                if has_rating {
                    ui.label(
                        m.average_rating
                            .map(|a| a.to_string())
                            .unwrap_or_else(|| "–".into()),
                    );
                }
                if has_mine {
                    match mine(&m.uci) {
                        Some((w, d, l)) => ui.label(format!("+{} ={} −{}", w, d, l)),
                        None => ui.label(""),
                    };
                }
                ui.end_row();
            }
        });
    play
}
