//! Tab Latihan: bermain melawan Stockfish dengan jam catur, premove berantai,
//! drag & drop, ambil kembali (opsional), komentar langsung, peringatan ancaman,
//! dan petunjuk.

use std::time::{Duration, Instant};

use eframe::egui::{self, Color32};
use shakmaty::{san::SanPlus, Chess, Color, Move, Position, Square};

use crate::analysis::{win_pct_white, GameInfo, GameInput};
use crate::app::{show_commentary, today, App, EngReq, LiveTarget, Settings};
use crate::board::{self, Arrow, BoardEvent, BoardView, Movable};
use crate::commentary::{self, Commentary};
use crate::engine::{Limit, PvLine};
use crate::features;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SideChoice {
    White,
    Black,
    Random,
}

/// Jam catur dua sisi dengan increment.
#[derive(Clone, Debug)]
pub struct Clock {
    /// Sisa waktu [Putih, Hitam]
    pub remaining: [Duration; 2],
    pub increment: Duration,
    pub initial: Duration,
    pub running_since: Option<Instant>,
    pub side: Color,
}

fn idx(c: Color) -> usize {
    if c == Color::White {
        0
    } else {
        1
    }
}

impl Clock {
    pub fn new(minutes: f64, inc_secs: u32) -> Clock {
        let initial = Duration::from_millis((minutes * 60_000.0) as u64);
        Clock {
            remaining: [initial, initial],
            increment: Duration::from_secs(inc_secs as u64),
            initial,
            running_since: None,
            side: Color::White,
        }
    }
    /// Sisa waktu sekarang (memperhitungkan waktu yang sedang berjalan).
    pub fn now(&self, c: Color) -> Duration {
        let base = self.remaining[idx(c)];
        match self.running_since {
            Some(t) if c == self.side => base.saturating_sub(t.elapsed()),
            _ => base,
        }
    }
    pub fn start(&mut self, side: Color) {
        self.side = side;
        self.running_since = Some(Instant::now());
    }
    /// Pihak `c` selesai melangkah: kurangi waktu terpakai, tambah increment, ganti giliran.
    pub fn press(&mut self, c: Color) {
        let left = self.now(c);
        self.remaining[idx(c)] = left + self.increment;
        self.start(c.other());
    }
    pub fn stop(&mut self) {
        let s = self.side;
        self.remaining[idx(s)] = self.now(s);
        self.running_since = None;
    }
    pub fn flagged(&self) -> Option<Color> {
        if self.running_since.is_some() && self.now(self.side).is_zero() {
            Some(self.side)
        } else {
            None
        }
    }
}

pub fn fmt_clock(d: Duration) -> String {
    let ms = d.as_millis() as u64;
    let s = ms / 1000;
    if s < 10 {
        format!("0:{:02}.{}", s, (ms % 1000) / 100)
    } else if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

pub struct PlayState {
    /// Posisi awal partai (bisa posisi pelajaran)
    pub start: Chess,
    pub goal: String,
    pub archived: bool,
    pub opening_cache: (usize, String),
    pub pos: Chess,
    pub moves: Vec<Move>,
    pub sans: Vec<String>,
    /// Sisa waktu (detik) setelah setiap langkah, untuk %clk di PGN
    pub clocks_after: Vec<Option<u32>>,
    pub user_color: Color,
    pub side_choice: SideChoice,
    pub level: u32,
    pub movetime: u64,
    pub tc_minutes: f64,
    pub tc_increment: u32,
    pub clock: Option<Clock>,
    pub selected: Option<Square>,
    pub flipped: bool,
    pub waiting: Option<u64>,
    pub live_req: Option<u64>,
    pub live_lines: Vec<PvLine>,
    pub live_fen: String,
    pub show_commentary: bool,
    pub threat_warning: bool,
    pub show_eval: bool,
    pub hide_answers: bool,
    pub hint: Option<Arrow>,
    pub hint_text: String,
    pub coach: crate::coach::CoachSession,
    /// Pratinjau variasi jawaban petunjuk di papan (partai tidak berubah)
    pub preview: Option<crate::coach::LinePreview>,
    pub resigned: bool,
    pub analysed: bool,
    pub commentary_cache: Option<(String, usize, Commentary)>,
    pub started: bool,
    pub premoves: Vec<(Square, Square)>,
    pub pre_selected: Option<Square>,
    pub pending_promo: Option<(Square, Square)>,
    pub takebacks: u32,
    /// Tab kartu bawah: 0 = Pelatih, 1 = Petunjuk
    pub side_tab: u8,
    /// Nama singkat engine lawan (Stockfish, Lc0, …)
    pub engine_label: String,
    /// Aturan remis yang berlaku (salinan dari pengaturan)
    pub rules: crate::rules::DrawRules,
    /// Setelah galat engine, tunggu sebentar sebelum meminta langkah lagi
    pub retry_at: Option<std::time::Instant>,
    // --- Mulai dari (v5.5) ---
    /// 0 = posisi awal, 1 = pembukaan, 2 = titik latihan (Koleksi)
    pub start_from: u8,
    /// Langkah (UCI) yang langsung dimainkan dari `start` saat partai dimulai
    pub prefix: Vec<String>,
    /// Titik latihan yang sedang dimainkan (hasilnya dicatat ke jadwal ulang)
    pub practice_id: Option<i64>,
    pub start_title: String,
    pub opening_search: String,
    pub opening_pick: Option<usize>,
    /// Seksi setup yang terbuka: Mulai dari, Lawan, Waktu, Bantuan
    pub fold: [bool; 4],
    pub folder_open: std::collections::HashSet<String>,
    pub koleksi: Option<Vec<crate::koleksi::SavedLine>>,
    pub koleksi_pick: Option<i64>,
    /// Langkah buku lawan dijadwalkan (jeda kecil agar terasa wajar)
    pub book_at: Option<std::time::Instant>,
}

impl PlayState {
    pub fn new(s: &Settings) -> PlayState {
        PlayState {
            start: Chess::default(),
            goal: String::new(),
            archived: false,
            opening_cache: (usize::MAX, String::new()),
            pos: Chess::default(),
            moves: Vec::new(),
            sans: Vec::new(),
            clocks_after: Vec::new(),
            user_color: Color::White,
            side_choice: SideChoice::White,
            level: s.play_level,
            movetime: s.play_movetime_ms,
            tc_minutes: s.tc_minutes,
            tc_increment: s.tc_increment,
            clock: None,
            selected: None,
            flipped: false,
            waiting: None,
            live_req: None,
            live_lines: Vec::new(),
            live_fen: String::new(),
            show_commentary: true,
            threat_warning: true,
            show_eval: true,
            hide_answers: true,
            hint: None,
            hint_text: String::new(),
            coach: Default::default(),
            preview: None,
            resigned: false,
            analysed: false,
            commentary_cache: None,
            started: false,
            premoves: Vec::new(),
            pre_selected: None,
            pending_promo: None,
            takebacks: 0,
            side_tab: 0,
            engine_label: "Stockfish".into(),
            rules: Default::default(),
            retry_at: None,
            start_from: 0,
            prefix: Vec::new(),
            practice_id: None,
            start_title: String::new(),
            opening_search: String::new(),
            opening_pick: None,
            fold: [true, false, false, false],
            folder_open: Default::default(),
            koleksi: None,
            koleksi_pick: None,
            book_at: None,
        }
    }

    pub fn on_best_move(&mut self, id: u64, uci: Option<String>) {
        if self.waiting != Some(id) {
            return;
        }
        self.waiting = None;
        if self.game_over().is_some() {
            return;
        }
        if let Some(u) = uci {
            if let Some(m) = features::uci_to_move(&self.pos, &u) {
                self.push_move(m);
                self.run_premove();
            }
        }
    }

    /// Jalankan premove pertama bila masih legal; kalau tidak, batalkan semua premove.
    fn run_premove(&mut self) {
        if self.premoves.is_empty()
            || self.game_over().is_some()
            || self.pos.turn() != self.user_color
        {
            return;
        }
        let (from, to) = self.premoves.remove(0);
        match board::find_move(&self.pos, from, to) {
            Some(m) => self.push_move(m),
            None => {
                self.premoves.clear();
                self.pre_selected = None;
            }
        }
    }

    pub fn on_engine_error(&mut self) {
        if self.waiting.take().is_some() {
            self.retry_at = Some(std::time::Instant::now() + std::time::Duration::from_secs(3));
        }
    }

    pub fn on_live(&mut self, id: u64, lines: Vec<PvLine>) {
        if self.live_req == Some(id) {
            self.live_lines = lines;
            self.live_req = None;
        }
    }

    fn push_move(&mut self, m: Move) {
        let mover = self.pos.turn();
        let san = SanPlus::from_move_and_play_unchecked(&mut self.pos, &m).to_string();
        self.sans.push(san);
        self.moves.push(m);
        let clk = self.clock.as_mut().map(|c| {
            c.press(mover);
            c.remaining[idx(mover)].as_secs() as u32
        });
        self.clocks_after.push(clk);
        if self.game_over().is_some() {
            if let Some(c) = self.clock.as_mut() {
                c.stop();
            }
        }
        self.selected = None;
        self.hint = None;
        self.hint_text.clear();
        self.live_lines.clear();
    }

    pub fn flagged(&self) -> Option<Color> {
        self.clock.as_ref().and_then(|c| c.flagged())
    }

    pub fn game_over(&self) -> Option<String> {
        if self.resigned {
            return Some(format!(
                "Kamu menyerah — {} menang.",
                features::color_name(self.user_color.other())
            ));
        }
        if let Some(f) = self.flagged() {
            let winner = f.other();
            // Pemenang hanya punya raja -> remis
            let only_king = self.pos.board().by_color(winner).count() == 1;
            return Some(if only_king {
                "Waktu habis — remis (lawan tidak punya materi untuk mat).".to_string()
            } else if winner == self.user_color {
                format!("Waktu {} habis — kamu menang!", self.engine_label)
            } else {
                format!("Waktumu habis — {} menang.", self.engine_label)
            });
        }
        match crate::rules::ending(&self.history(), &self.rules)? {
            crate::rules::Ending::Checkmate { winner } => Some(if winner == self.user_color {
                "Skakmat! Kamu menang 🎉".to_string()
            } else {
                format!("Skakmat — {} menang.", self.engine_label)
            }),
            e => Some(format!("{}.", e.label())),
        }
    }

    /// Semua posisi partai dari awal sampai sekarang (untuk aturan pengulangan).
    pub fn history(&self) -> Vec<Chess> {
        let mut p = self.start.clone();
        let mut h = Vec::with_capacity(self.moves.len() + 1);
        h.push(p.clone());
        for m in &self.moves {
            p.play_unchecked(m);
            h.push(p.clone());
        }
        h
    }

    fn result_tag(&self) -> &'static str {
        if self.resigned {
            return if self.user_color == Color::White {
                "0-1"
            } else {
                "1-0"
            };
        }
        if let Some(f) = self.flagged() {
            if self.pos.board().by_color(f.other()).count() == 1 {
                return "1/2-1/2";
            }
            return if f == Color::White { "0-1" } else { "1-0" };
        }
        if self.pos.is_checkmate() {
            return if self.pos.turn() == Color::White {
                "0-1"
            } else {
                "1-0"
            };
        }
        if self.game_over().is_some() {
            "1/2-1/2"
        } else {
            "*"
        }
    }

    pub fn to_game_input(&self, user_name: &str) -> GameInput {
        let engine_name = format!("{} (level {})", self.engine_label, self.level);
        let (white, black) = if self.user_color == Color::White {
            (user_name.to_string(), engine_name)
        } else {
            (engine_name, user_name.to_string())
        };
        let result = self.result_tag().to_string();
        let date = today();
        let tc = match &self.clock {
            Some(c) => format!("{}+{}", c.initial.as_secs(), c.increment.as_secs()),
            None => "-".into(),
        };
        let start_fen = features::fen_of(&self.start);
        let setup = if start_fen != features::fen_of(&Chess::default()) {
            format!("[SetUp \"1\"]\n[FEN \"{}\"]\n", start_fen)
        } else {
            String::new()
        };
        let mut pgn = format!(
            "[Event \"Latihan Chess Coach\"]\n[Site \"Chess Coach\"]\n[Date \"{}\"]\n[White \"{}\"]\n[Black \"{}\"]\n[Result \"{}\"]\n[TimeControl \"{}\"]\n{}\n",
            date, white, black, result, tc, setup
        );
        let first_black = self.start.turn() == Color::Black;
        let base_no = self.start.fullmoves().get() as usize;
        for (i, s) in self.sans.iter().enumerate() {
            let k = i + first_black as usize;
            if k % 2 == 0 {
                pgn.push_str(&format!("{}. ", base_no + k / 2));
            } else if i == 0 {
                pgn.push_str(&format!("{}... ", base_no));
            }
            pgn.push_str(s);
            if let Some(Some(c)) = self.clocks_after.get(i) {
                pgn.push_str(&format!(
                    " {{[%clk {}:{:02}:{:02}]}}",
                    c / 3600,
                    (c / 60) % 60,
                    c % 60
                ));
            }
            pgn.push(' ');
        }
        pgn.push_str(&result);
        GameInput {
            info: GameInfo {
                white,
                black,
                result,
                date,
                event: "Latihan Chess Coach".into(),
                source: "Chess Coach".into(),
                ..Default::default()
            },
            start_fen: {
                let f = features::fen_of(&self.start);
                if f == features::fen_of(&Chess::default()) {
                    None
                } else {
                    Some(f)
                }
            },
            sans: self
                .sans
                .iter()
                .map(|s| s.trim_end_matches(['+', '#']).to_string())
                .collect(),
            clocks: self.clocks_after.clone(),
            pgn,
        }
    }

    /// Papan bayangan: posisi sekarang + premove yang sudah diantrekan.
    fn ghost_board(&self) -> shakmaty::Board {
        let mut b = self.pos.board().clone();
        for (f, t) in &self.premoves {
            board::apply_premove(&mut b, *f, *t);
        }
        b
    }
}

impl App {
    /// Mulai partai sekarang dengan pengaturan `play` saat ini (dipakai dari halaman lain).
    pub fn start_play_now(&mut self) {
        self.new_game();
    }

    fn new_game(&mut self) {
        let color = match self.play.side_choice {
            SideChoice::White => Color::White,
            SideChoice::Black => Color::Black,
            SideChoice::Random => {
                let t = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.subsec_nanos())
                    .unwrap_or(0);
                if t % 2 == 0 {
                    Color::White
                } else {
                    Color::Black
                }
            }
        };
        let p = &mut self.play;
        p.pos = p.start.clone();
        p.archived = false;
        p.moves.clear();
        p.sans.clear();
        p.clocks_after.clear();
        p.book_at = None;
        // Langkah pembuka (pembukaan pilihan / jalan menuju titik latihan)
        for u in p.prefix.clone() {
            let Some(m) = features::uci_to_move(&p.pos, &u) else { break };
            let san = SanPlus::from_move_and_play_unchecked(&mut p.pos, &m).to_string();
            p.sans.push(san);
            p.moves.push(m);
            p.clocks_after.push(None);
        }
        p.user_color = color;
        p.flipped = color == Color::Black;
        p.selected = None;
        p.waiting = None;
        p.live_req = None;
        p.live_lines.clear();
        p.live_fen.clear();
        p.hint = None;
        p.hint_text.clear();
        p.resigned = false;
        p.analysed = false;
        p.started = true;
        p.premoves.clear();
        p.pre_selected = None;
        p.pending_promo = None;
        p.takebacks = 0;
        p.clock = if p.tc_minutes > 0.0 {
            let mut c = Clock::new(p.tc_minutes, p.tc_increment);
            c.start(p.pos.turn());
            Some(c)
        } else {
            None
        };
        self.settings.play_level = p.level;
        self.settings.play_movetime_ms = p.movetime;
        self.settings.tc_minutes = p.tc_minutes;
        self.settings.tc_increment = p.tc_increment;
        self.settings.save();
        self.engine.send(EngReq::NewGame);
        board::clear_annotations(&self.ctx.clone(), "play");
    }

    fn takeback(&mut self) {
        let p = &mut self.play;
        p.waiting = None;
        p.premoves.clear();
        p.pre_selected = None;
        // kembali ke giliran pemain
        let mut n = if p.pos.turn() == p.user_color { 2 } else { 1 };
        n = n.min(p.moves.len());
        if n == 0 {
            return;
        }
        for _ in 0..n {
            p.moves.pop();
            p.sans.pop();
            p.clocks_after.pop();
        }
        let mut pos = p.start.clone();
        for m in &p.moves {
            pos.play_unchecked(m);
        }
        p.pos = pos;
        p.selected = None;
        p.hint = None;
        p.live_lines.clear();
        p.live_fen.clear();
        p.resigned = false;
        p.takebacks += 1;
        let turn = p.pos.turn();
        if let Some(c) = p.clock.as_mut() {
            c.stop();
            c.start(turn);
        }
    }

    /// Mulai partai melawan Stockfish dari posisi tertentu (dipakai pelajaran 'play').
    pub fn play_from_position(&mut self, pos: Chess, user: Color, goal: &str, level: u32) {
        self.play.start = pos;
        self.play.prefix.clear();
        self.play.practice_id = None;
        self.play.start_from = 0;
        self.play.goal = goal.to_string();
        self.play.side_choice = if user == Color::White {
            SideChoice::White
        } else {
            SideChoice::Black
        };
        self.play.level = level;
        self.play.tc_minutes = 0.0;
        self.new_game();
        self.tab = crate::app::Tab::Play;
    }

    pub fn ui_play(&mut self, ctx: &egui::Context) {
        self.play.engine_label = self.engine_short();
        self.play.rules = self.settings.draw_rules;
        if self.play.retry_at.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
        }
        if let Some(v) = self.play.preview.as_mut() {
            if let crate::coach::PreviewNav::Close = v.keys(ctx) {
                self.play.preview = None;
            }
        }
        // Bendera waktu
        if self.play.flagged().is_some() {
            if let Some(c) = self.play.clock.as_mut() {
                c.stop();
            }
            self.play.waiting = None;
            self.play.premoves.clear();
        }
        // Partai selesai → langsung masuk arsip dan berubah jadi papan analisis (tanpa review dulu)
        if self.play.started && !self.play.archived && self.play.game_over().is_some() {
            self.play.archived = true;
            if let (Some(id), Some(db)) = (self.play.practice_id, self.db.as_ref()) {
                let lost = self.play.result_tag() == if self.play.user_color == Color::White { "0-1" } else { "1-0" };
                let ok = !lost && !self.play.resigned;
                crate::koleksi::record_practice(db, id, ok);
                self.play.koleksi = None;
                if ok {
                    let day = crate::koleksi::today();
                    self.gain(15, "titik latihan dipertahankan", &format!("practice:{}:{}", id, day));
                }
            }
            if !self.play.moves.is_empty() {
                let name = self.settings.profile().name.clone();
                let g = self.play.to_game_input(&name);
                let user = self.play.user_color;
                let id = self.archive_game(&g, Some(user), "");
                let banner = self.play.game_over().unwrap_or_default();
                self.board.load_post_game(id, &g, Some(user), banner);
                self.tab = crate::app::Tab::Analysis;
                ctx.request_repaint();
                return;
            }
        }
        // Giliran engine?
        let mut return_after_book = false;
        if self.play.started
            && self.play.game_over().is_none()
            && self.play.pos.turn() != self.play.user_color
            && self.play.waiting.is_none()
            && self.play.retry_at.map(|t| std::time::Instant::now() >= t).unwrap_or(true)
        {
            self.play.retry_at = None;
            // Lawan bervariasi: selama posisi masih di buku pembukaan, pilih langkah buku acak berbobot
            if self.settings.opp_varied && self.play.moves.len() < 30 {
                let seed = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_nanos() as u64)
                    .unwrap_or(7);
                if let Some(u) = crate::openings::book().pick_varied(&self.play.pos, self.play.level, seed) {
                    let at = *self.play.book_at.get_or_insert_with(|| std::time::Instant::now() + std::time::Duration::from_millis(450));
                    if std::time::Instant::now() >= at {
                        self.play.book_at = None;
                        if let Some(m) = features::uci_to_move(&self.play.pos, &u) {
                            self.play.push_move(m);
                            self.play.run_premove();
                        }
                    } else {
                        ctx.request_repaint_after(std::time::Duration::from_millis(60));
                    }
                    return_after_book = true;
                }
            }
        }
        if !return_after_book
            && self.play.started
            && self.play.game_over().is_none()
            && self.play.pos.turn() != self.play.user_color
            && self.play.waiting.is_none()
            && self.play.retry_at.map(|t| std::time::Instant::now() >= t).unwrap_or(true)
        {
            let id = self.engine.next_id();
            let fen = features::fen_of(&self.play.start);
            let moves: Vec<String> = self.play.moves.iter().map(features::move_to_uci).collect();
            let limit = match &self.play.clock {
                Some(c) if self.settings.engine_fast => {
                    let left = c.now(self.play.pos.turn()).as_millis() as u64;
                    Limit::MoveTime(self.play.movetime.min(left / 30).max(50))
                }
                Some(c) => Limit::Clock {
                    wtime: c.now(Color::White).as_millis() as u64,
                    btime: c.now(Color::Black).as_millis() as u64,
                    winc: c.increment.as_millis() as u64,
                    binc: c.increment.as_millis() as u64,
                },
                None => Limit::MoveTime(self.play.movetime),
            };
            self.engine.send(EngReq::BestMove {
                id,
                fen,
                moves,
                limit,
                skill: self.play.level,
                turn: self.play.pos.turn(),
            });
            self.play.waiting = Some(id);
        }
        // Analisis langsung (hanya saat giliran pemain agar jam engine tidak terbuang)
        let fen_now = features::fen_of(&self.play.pos);
        if (self.play.show_commentary || self.play.show_eval)
            && self.play.started
            && self.play.live_fen != fen_now
            && self.play.game_over().is_none()
            && self.play.pos.turn() == self.play.user_color
        {
            self.play.live_fen = fen_now.clone();
            let pos = self.play.pos.clone();
            let depth = self.settings.live_depth;
            let id = self.request_live(&pos, LiveTarget::Play, depth, 3);
            self.play.live_req = Some(id);
        }
        if self
            .play
            .clock
            .as_ref()
            .map(|c| c.running_since.is_some())
            .unwrap_or(false)
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.settings.allow_takeback
            && self.play.started
            && !ctx.wants_keyboard_input()
            && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z))
        {
            self.takeback();
        }
        if let Some((from, to)) = self.play.pending_promo {
            match board::promotion_picker(ctx, self.play.user_color) {
                Some(Some(role)) => {
                    self.play.pending_promo = None;
                    if let Some(m) = board::find_promotion(&self.play.pos, from, to, role) {
                        self.play.push_move(m);
                    }
                }
                Some(None) => self.play.pending_promo = None,
                None => {}
            }
        }
        // Nama pembukaan (cache per jumlah langkah)
        if self.play.opening_cache.0 != self.play.moves.len() {
            let mut positions = vec![self.play.start.clone()];
            let mut p = self.play.start.clone();
            for m in &self.play.moves {
                p.play_unchecked(m);
                positions.push(p.clone());
            }
            let name = crate::openings::book()
                .identify(&positions)
                .map(|(o, _)| format!("{} {}", o.eco, o.name))
                .unwrap_or_default();
            self.play.opening_cache = (self.play.moves.len(), name);
        }

        let p = crate::theme::pal();
        egui::SidePanel::right("play_side")
            .exact_width(crate::theme::side_width(ctx))
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(p.panel)
                    .stroke(egui::Stroke::new(1.0_f32, p.border)),
            )
            .show(ctx, |ui| {
                if self.play.started {
                    let title = format!("Main vs {} · level {}", self.engine_short(), self.play.level);
                    let sub = if !self.play.opening_cache.1.is_empty() {
                        self.play.opening_cache.1.clone()
                    } else if !self.play.goal.is_empty() {
                        self.play.goal.clone()
                    } else {
                        "Posisi awal".to_string()
                    };
                    crate::theme::panel_header_sub(ui, &title, &sub);
                } else {
                    crate::theme::panel_header_sub(
                        ui,
                        "Main vs Komputer",
                        "Atur lawan, waktu, dan warna bidak, lalu mulai.",
                    );
                }
                egui::TopBottomPanel::bottom("play_foot")
                    .show_separator_line(false)
                    .frame(egui::Frame::new().inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 8,
                        bottom: 14,
                    }))
                    .show_inside(ui, |ui| {
                        if self.play.started {
                            self.play_footer(ui);
                        } else {
                            let ready = match self.play.start_from {
                                1 => self.play.opening_pick.is_some(),
                                2 => self.play.koleksi_pick.is_some(),
                                _ => true,
                            };
                            let label = match self.play.start_from {
                                0 => "Mulai main".to_string(),
                                _ if !ready => "Pilih titik mulai dulu".to_string(),
                                _ => format!("Mulai dari {}", self.start_summary()),
                            };
                            ui.add_enabled_ui(ready, |ui| {
                                if crate::theme::primary_button(ui, &label, 0.0).clicked() {
                                    self.apply_start_choice();
                                    self.new_game();
                                }
                            });
                        }
                    });
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().inner_margin(egui::Margin {
                        left: 16,
                        right: 16,
                        top: 2,
                        bottom: 0,
                    }))
                    .show_inside(ui, |ui| {
                        if self.play.started {
                            self.play_controls(ui);
                        } else {
                            self.play_setup(ui);
                        }
                    });
            });

        // Pratinjau titik mulai sebelum partai dimulai
        let setup_preview: Option<Chess> = if self.play.started {
            None
        } else {
            match self.play.start_from {
                1 => self
                    .play
                    .opening_pick
                    .and_then(|i| crate::openings::book().list.get(i))
                    .map(crate::openings::Book::final_position),
                2 => {
                    let pick = self.play.koleksi_pick;
                    self.play.koleksi.as_ref().and_then(|v| v.iter().find(|l| Some(l.id) == pick)).map(|l| l.root())
                }
                _ => None,
            }
        };
        if !self.play.started {
            self.play.flipped = self.play.side_choice == SideChoice::Black;
        }
        egui::CentralPanel::default().show(ctx, |ui| {
            let user_name = self.settings.profile().name.clone();
            let p = &self.play;
            let mut arrows = Vec::new();
            if let Some(h) = &p.hint {
                arrows.push(h.clone());
            }
            let mut marks = Vec::new();
            if p.coach.active_for(&p.pos) && p.coach.stage > 0 {
                let (a, m) = p.coach.overlay();
                arrows.extend(a);
                marks.extend(m);
            }
            let preview = p
                .preview
                .as_ref()
                .filter(|v| v.starts_at(&p.pos))
                .map(|v| v.position());
            if preview.is_some() {
                arrows.clear();
                marks.clear();
            }
            let last = match &preview {
                Some((_, l, _)) => *l,
                None => p.moves.last().map(board::move_squares),
            };
            let active = preview.is_none()
                && p.started
                && p.game_over().is_none()
                && p.pending_promo.is_none();
            let your_turn = active && p.pos.turn() == p.user_color;
            let premove_mode = active && !your_turn && self.settings.premove;
            let ghost = p.ghost_board();
            let targets = if your_turn {
                p.selected
                    .map(|s| board::legal_targets(&p.pos, s))
                    .unwrap_or_default()
            } else if premove_mode {
                p.pre_selected
                    .map(|s| {
                        board::premove_targets(&ghost, s, p.pos.castles().has_color(p.user_color))
                    })
                    .unwrap_or_default()
            } else {
                vec![]
            };
            let side = board::board_side(ui, 44.0, 96.0, 900.0);
            let pad = board::center_pad(ui, side, 30.0, 96.0);
            let top_color = if p.flipped {
                Color::White
            } else {
                Color::Black
            };
            let info_of = |c: Color| -> (String, String) {
                if c == p.user_color && p.started {
                    (user_name.clone(), String::new())
                } else if p.started {
                    (format!("{} · level {}", p.engine_label, p.level), "Komputer".into())
                } else {
                    (features::color_name(c).to_string(), String::new())
                }
            };
            let clock_of = |c: Color| {
                p.clock.as_ref().map(|k| {
                    let left = k.now(c);
                    (
                        fmt_clock(left),
                        k.running_since.is_some() && k.side == c,
                        left < Duration::from_secs(20),
                    )
                })
            };
            let (tn, ti) = info_of(top_color);
            ui.horizontal(|ui| {
                ui.add_space(30.0 + pad);
                crate::theme::player_bar(
                    ui,
                    side,
                    &tn,
                    &ti,
                    top_color == Color::White,
                    clock_of(top_color),
                );
            });
            let mut events = Vec::new();
            ui.horizontal_top(|ui| {
                ui.add_space(pad);
                if p.show_eval {
                    let wp = p
                        .live_lines
                        .first()
                        .map(|l| win_pct_white(l.score))
                        .unwrap_or(50.0);
                    let lbl = p
                        .live_lines
                        .first()
                        .map(|l| l.score.display())
                        .unwrap_or_default();
                    board::eval_bar(ui, wp, side, p.flipped, &lbl);
                } else {
                    ui.add_space(30.0);
                }
                let view = BoardView {
                    id: "play",
                    flipped: p.flipped,
                    last_move: last,
                    selected: if your_turn {
                        p.selected
                    } else {
                        p.pre_selected
                    },
                    targets,
                    arrows,
                    premoves: p.premoves.clone(),
                    marks,
                    movable: if your_turn || premove_mode {
                        Movable::Color(p.user_color)
                    } else {
                        Movable::None
                    },
                    max_size: side,
                    ..Default::default()
                };
                let check = board::check_square(&p.pos);
                events = if let Some(sp) = &setup_preview {
                    view.show_pos(ui, sp)
                } else if let Some((pp, _, _)) = &preview {
                    view.show_pos(ui, pp)
                } else if p.premoves.is_empty() {
                    view.show_pos(ui, &p.pos)
                } else {
                    view.show(ui, &ghost, check)
                };
            });
            let bottom = top_color.other();
            let (bn, bi) = info_of(bottom);
            ui.horizontal(|ui| {
                ui.add_space(30.0 + pad);
                crate::theme::player_bar(
                    ui,
                    side,
                    &bn,
                    &bi,
                    bottom == Color::White,
                    clock_of(bottom),
                );
            });
            for ev in events {
                self.on_play_event(ev, your_turn, premove_mode);
            }
        });
    }
    fn on_play_event(&mut self, ev: BoardEvent, your_turn: bool, premove_mode: bool) {
        let auto_queen = self.settings.auto_queen;
        let p = &mut self.play;
        if premove_mode {
            let ghost = p.ghost_board();
            let castling = p.pos.castles().has_color(p.user_color);
            let try_add = |p: &mut PlayState, from: Square, to: Square| -> bool {
                if board::premove_targets(&ghost, from, castling).contains(&to) {
                    p.premoves.push((from, to));
                    p.pre_selected = None;
                    true
                } else {
                    false
                }
            };
            match ev {
                BoardEvent::RightClick(_) => {
                    p.premoves.clear();
                    p.pre_selected = None;
                }
                BoardEvent::Pick(sq) => p.pre_selected = Some(sq),
                BoardEvent::Drop { from, to } => {
                    if !try_add(p, from, to) {
                        p.pre_selected = None;
                    }
                }
                BoardEvent::Click(sq) => {
                    if let Some(from) = p.pre_selected {
                        if try_add(p, from, sq) {
                            return;
                        }
                    }
                    let own = ghost.color_at(sq) == Some(p.user_color);
                    p.pre_selected = if own && p.pre_selected != Some(sq) {
                        Some(sq)
                    } else {
                        None
                    };
                }
            }
            return;
        }
        if !your_turn {
            return;
        }
        let attempt = |p: &mut PlayState, from: Square, to: Square| -> bool {
            if board::matching_moves(&p.pos, from, to).is_empty() {
                return false;
            }
            if !auto_queen && board::is_promotion(&p.pos, from, to) {
                p.pending_promo = Some((from, to));
                p.selected = None;
                return true;
            }
            if let Some(m) = board::find_move(&p.pos, from, to) {
                p.push_move(m);
                return true;
            }
            false
        };
        match ev {
            BoardEvent::Pick(sq) => p.selected = Some(sq),
            BoardEvent::Drop { from, to } => {
                if !attempt(p, from, to) {
                    p.selected = None;
                }
            }
            BoardEvent::Click(sq) => {
                if let Some(from) = p.selected {
                    if attempt(p, from, sq) {
                        return;
                    }
                }
                let own = p.pos.board().color_at(sq) == Some(p.user_color);
                p.selected = if own && p.selected != Some(sq) {
                    Some(sq)
                } else {
                    None
                };
            }
            BoardEvent::RightClick(_) => {}
        }
    }

    /// Panel pengaturan sebelum bermain (seperti layar pilih bot).
    /// Ringkasan titik mulai untuk tombol & kepala seksi.
    fn start_summary(&self) -> String {
        match self.play.start_from {
            1 => self
                .play
                .opening_pick
                .and_then(|i| crate::openings::book().list.get(i))
                .map(|o| o.name.clone())
                .unwrap_or_else(|| "Pilih pembukaan".into()),
            2 => {
                if self.play.start_title.is_empty() {
                    "Pilih titik latihan".into()
                } else {
                    self.play.start_title.clone()
                }
            }
            _ => {
                if self.play.goal.is_empty() {
                    "Posisi awal".into()
                } else {
                    "Posisi pelajaran".into()
                }
            }
        }
    }

    /// Terapkan pilihan "Mulai dari" ke posisi awal + langkah pembuka sebelum partai dimulai.
    fn apply_start_choice(&mut self) {
        match self.play.start_from {
            1 => {
                if let Some(o) = self.play.opening_pick.and_then(|i| crate::openings::book().list.get(i)) {
                    self.play.start = Chess::default();
                    self.play.prefix = o.ucis.clone();
                    self.play.goal = format!("Pembukaan: {} ({})", o.name, o.pgn());
                }
                self.play.practice_id = None;
            }
            2 => {
                let pick = self.play.koleksi_pick;
                let line = self.play.koleksi.as_ref().and_then(|v| v.iter().find(|l| Some(l.id) == pick)).cloned();
                if let Some(l) = line {
                    self.play.start = l.start();
                    self.play.prefix = l.prefix.clone();
                    self.play.goal = format!("Titik latihan: {}", l.title);
                    self.play.practice_id = Some(l.id);
                }
            }
            _ => {
                if self.play.prefix.is_empty() && self.play.practice_id.is_none() {
                    return; // posisi awal standar atau posisi pelajaran
                }
                self.play.start = Chess::default();
                self.play.prefix.clear();
                self.play.goal.clear();
                self.play.practice_id = None;
            }
        }
    }

    fn play_setup(&mut self, ui: &mut egui::Ui) {
        use crate::theme;
        let p = theme::pal();
        ui.spacing_mut().item_spacing.y = 8.0;
        egui::ScrollArea::vertical().id_salt("play_setup").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            // --- Mulai dari ---
            let summary = self.start_summary();
            let mut open = self.play.fold[0];
            theme::fold_section(ui, "Mulai dari", &summary, &mut open, |ui| self.setup_start(ui));
            self.play.fold[0] = open;
            // --- Lawan ---
            let tier = match self.play.level {
                0..=3 => "Pemula",
                4..=8 => "Menengah",
                9..=14 => "Mahir",
                _ => "Master",
            };
            let summary = format!("{} · level {} · {}", self.engine_short(), self.play.level, tier);
            let mut open = self.play.fold[1];
            theme::fold_section(ui, "Lawan & warna", &summary, &mut open, |ui| {
                ui.spacing_mut().slider_width = ui.available_width() - 60.0;
                ui.add(egui::Slider::new(&mut self.play.level, 0..=20).show_value(true))
                    .on_hover_text("Skill Level UCI: 0 = paling lemah, 20 = kekuatan penuh.");
                if !self.engine_can_limit {
                    ui.label(theme::small(format!(
                        "{} tidak punya pengaturan level; kekuatannya dibatasi lewat jumlah posisi yang dihitung.",
                        self.engine_short()
                    )));
                }
                theme::seg(
                    ui,
                    &mut self.play.side_choice,
                    &[
                        (SideChoice::White, "♔  Putih"),
                        (SideChoice::Random, "⚄  Acak"),
                        (SideChoice::Black, "♚  Hitam"),
                    ],
                );
                ui.label(theme::caps("Pembukaan lawan"));
                let mut v = self.settings.opp_varied;
                if theme::seg(ui, &mut v, &[(true, "Bervariasi"), (false, "Selalu langkah engine")]) {
                    self.settings.opp_varied = v;
                    self.settings.save();
                }
                ui.label(theme::small(if v {
                    "Selama posisi masih teori, lawan memilih acak dari baris pembukaan yang dikenal (level tinggi: baris utama saja). Tiap partai jadi berbeda."
                } else {
                    "Lawan selalu memainkan langkah pilihan engine — pembukaannya cenderung sama setiap partai."
                }));
            });
            self.play.fold[1] = open;
            // --- Waktu ---
            let summary = if self.play.tc_minutes <= 0.0 {
                "Tanpa jam".to_string()
            } else if self.play.tc_increment > 0 {
                format!("{} | {}", self.play.tc_minutes, self.play.tc_increment)
            } else {
                format!("{} menit", self.play.tc_minutes)
            };
            let mut open = self.play.fold[2];
            theme::fold_section(ui, "Waktu", &summary, &mut open, |ui| {
                let presets = [
                    (0.0, 0, "Tanpa jam"),
                    (1.0, 0, "1 menit"),
                    (3.0, 0, "3 menit"),
                    (3.0, 2, "3 | 2"),
                    (5.0, 0, "5 menit"),
                    (10.0, 0, "10 menit"),
                    (10.0, 5, "10 | 5"),
                    (15.0, 10, "15 | 10"),
                    (30.0, 0, "30 menit"),
                ];
                let w = (ui.available_width() - 12.0) / 3.0;
                ui.spacing_mut().interact_size.y = 26.0;
                egui::Grid::new("tc_grid").num_columns(3).spacing([6.0, 6.0]).show(ui, |ui| {
                    for (i, (m, inc, label)) in presets.iter().enumerate() {
                        let sel = (self.play.tc_minutes - m).abs() < 1e-9 && self.play.tc_increment == *inc;
                        let txt = if sel { theme::bold(*label) } else { theme::medium(*label).color(p.dim) };
                        let mut b = egui::Button::new(txt).min_size(egui::vec2(w, 27.0));
                        if sel {
                            b = b.fill(p.accent_soft).stroke(egui::Stroke::new(1.0_f32, p.accent));
                        }
                        if ui.add(b).clicked() {
                            self.play.tc_minutes = *m;
                            self.play.tc_increment = *inc;
                        }
                        if i % 3 == 2 {
                            ui.end_row();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(theme::sub("Kustom"));
                    ui.add(egui::DragValue::new(&mut self.play.tc_minutes).range(0.0..=180.0).speed(0.5).suffix(" mnt"));
                    ui.label(theme::sub("+"));
                    ui.add(egui::DragValue::new(&mut self.play.tc_increment).range(0..=60).suffix(" dtk"));
                    if self.play.tc_minutes <= 0.0 || self.settings.engine_fast {
                        ui.label(theme::sub("· engine ≤"));
                        ui.add(egui::DragValue::new(&mut self.play.movetime).range(100..=5000).speed(20).suffix(" ms"))
                            .on_hover_text("Waktu maksimal engine per langkah");
                    }
                });
            });
            self.play.fold[2] = open;
            // --- Bantuan ---
            let n_on = [
                self.play.show_commentary,
                self.play.threat_warning,
                self.play.show_eval,
                self.play.hide_answers,
                self.settings.allow_takeback,
                self.settings.premove,
                self.settings.auto_queen,
                self.settings.engine_fast,
            ]
            .iter()
            .filter(|b| **b)
            .count();
            let summary = format!("{} dari 8 aktif", n_on);
            let mut open = self.play.fold[3];
            theme::fold_section(ui, "Bantuan saat bermain", &summary, &mut open, |ui| {
                let mut changed = false;
                egui::Grid::new("play_opts").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
                    ui.checkbox(&mut self.play.show_commentary, "Pelatih langsung");
                    ui.checkbox(&mut self.play.threat_warning, "Peringatan ancaman");
                    ui.end_row();
                    ui.checkbox(&mut self.play.show_eval, "Bar evaluasi");
                    ui.checkbox(&mut self.play.hide_answers, "Sembunyikan jawaban");
                    ui.end_row();
                    changed |= ui.checkbox(&mut self.settings.allow_takeback, "Ambil kembali").changed();
                    changed |= ui.checkbox(&mut self.settings.premove, "Premove").changed();
                    ui.end_row();
                    changed |= ui.checkbox(&mut self.settings.auto_queen, "Promosi otomatis Ratu").changed();
                    changed |= ui
                        .checkbox(&mut self.settings.engine_fast, "Engine cepat")
                        .on_hover_text("Saat memakai jam. Mati: engine mengatur waktunya sendiri seperti partai sungguhan.")
                        .changed();
                    ui.end_row();
                });
                if changed {
                    self.settings.save();
                }
            });
            self.play.fold[3] = open;
        });
    }

    /// Isi seksi "Mulai dari": posisi awal, pembukaan pilihan, atau titik latihan dari Koleksi.
    fn setup_start(&mut self, ui: &mut egui::Ui) {
        use crate::theme;
        let p = theme::pal();
        let mut from = self.play.start_from;
        theme::seg(ui, &mut from, &[(0u8, "Posisi awal"), (1u8, "Pembukaan"), (2u8, "Titik latihan")]);
        self.play.start_from = from;
        ui.add_space(2.0);
        match from {
            1 => {
                ui.add(
                    egui::TextEdit::singleline(&mut self.play.opening_search)
                        .hint_text("🔍 Cari pembukaan (mis. Ruy Lopez, Caro-Kann)…")
                        .desired_width(f32::INFINITY),
                );
                let book = crate::openings::book();
                if self.play.opening_search.trim().is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                        for q in ["Ruy Lopez", "Italian Game", "Sicilian Defense", "French Defense", "Caro-Kann Defense", "Queen's Gambit Declined", "King's Indian Defense", "London System"] {
                            if theme::chip(ui, q, false, None).clicked() {
                                self.play.opening_search = q.to_string();
                            }
                        }
                    });
                } else {
                    let res = book.search(&self.play.opening_search, 600);
                    // urutkan: varian terpendek (paling umum) dulu
                    // urutkan dari yang paling "teoretis" (banyak varian lanjutan) — biasanya paling sering dimainkan
                    let mut res: Vec<(u32, &crate::openings::Opening)> = res
                        .into_iter()
                        .map(|o| {
                            let w: u32 = book.children(&crate::openings::Book::final_position(o)).iter().map(|c| c.lines).sum();
                            (w, o)
                        })
                        .collect();
                    res.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.sans.len().cmp(&b.1.sans.len())));
                    let res: Vec<&crate::openings::Opening> = res.into_iter().map(|(_, o)| o).collect();
                    if res.is_empty() {
                        ui.label(theme::small("Tidak ditemukan."));
                    }
                    for o in res.into_iter().take(5) {
                        let idx = book.list.iter().position(|x| std::ptr::eq(x, o));
                        let sel = idx.is_some() && self.play.opening_pick == idx;
                        let r = egui::Frame::new()
                            .fill(if sel { p.accent_soft } else { p.sunken })
                            .stroke(egui::Stroke::new(1.0_f32, if sel { p.accent } else { p.sunken }))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.add(egui::Label::new(theme::medium(&o.name)).truncate());
                                ui.add(egui::Label::new(theme::small(o.pgn())).truncate());
                            })
                            .response
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.clicked() {
                            self.play.opening_pick = idx;
                        }
                    }
                }
                ui.label(theme::small("Partai dimulai setelah langkah-langkah teori pembukaan ini. Setelah itu lawan bebas memilih."));
            }
            2 => {
                if self.play.koleksi.is_none() {
                    self.play.koleksi = Some(self.db.as_ref().map(crate::koleksi::list).unwrap_or_default());
                }
                let items = self.play.koleksi.clone().unwrap_or_default();
                if items.is_empty() {
                    ui.label(theme::small("Belum ada titik latihan. Di Analisis › Engine, tekan ⚑ Titik latihan atau ☆ pada baris engine; posisinya muncul di sini."));
                    return;
                }
                let mut folders: Vec<String> = Vec::new();
                for l in &items {
                    if !folders.contains(&l.folder) {
                        folders.push(l.folder.clone());
                    }
                }
                let due_total = items.iter().filter(|l| l.kind == crate::koleksi::Kind::Point && l.is_due()).count();
                if due_total > 0 {
                    ui.label(theme::small(format!("{} titik latihan jatuh tempo hari ini.", due_total)).color(p.warn));
                }
                for f in folders {
                    let in_f: Vec<&crate::koleksi::SavedLine> = items.iter().filter(|l| l.folder == f).collect();
                    let open = self.play.folder_open.contains(&f) || self.play.koleksi_pick.map(|id| in_f.iter().any(|l| l.id == id)).unwrap_or(false);
                    let r = ui
                        .horizontal(|ui| {
                            ui.label(theme::medium(format!("{} {}", if open { "▾" } else { "▸" }, if f.is_empty() { "Tanpa folder" } else { f.as_str() })));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                ui.label(theme::small(format!("{}", in_f.len())));
                            });
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() {
                        if open {
                            self.play.folder_open.remove(&f);
                            if self.play.koleksi_pick.map(|id| in_f.iter().any(|l| l.id == id)).unwrap_or(false) {
                                self.play.koleksi_pick = None;
                            }
                        } else {
                            self.play.folder_open.insert(f.clone());
                        }
                    }
                    if !open {
                        continue;
                    }
                    for l in in_f {
                        let sel = self.play.koleksi_pick == Some(l.id);
                        let side = l.side.unwrap_or_else(|| l.root().turn());
                        let mut meta = vec![features::color_name(side).to_string()];
                        meta.push(if l.practiced == 0 { "belum dilatih".to_string() } else { format!("{}× dilatih", l.practiced) });
                        if l.kind == crate::koleksi::Kind::Point && l.is_due() {
                            meta.push("jatuh tempo".into());
                        }
                        let r = egui::Frame::new()
                            .fill(if sel { p.accent_soft } else { p.sunken })
                            .stroke(egui::Stroke::new(1.0_f32, if sel { p.accent } else { p.sunken }))
                            .corner_radius(8.0)
                            .inner_margin(egui::Margin::symmetric(8, 5))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    ui.add(egui::Label::new(theme::medium(&l.title)).truncate());
                                });
                                ui.label(theme::small(meta.join(" · ")));
                            })
                            .response
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.clicked() {
                            self.play.koleksi_pick = Some(l.id);
                            self.play.start_title = l.title.clone();
                            self.play.side_choice = if side == Color::White { SideChoice::White } else { SideChoice::Black };
                        }
                    }
                }
            }
            _ => {
                if self.play.goal.is_empty() || self.play.practice_id.is_some() || !self.play.prefix.is_empty() {
                    ui.label(theme::small("Partai biasa dari posisi awal."));
                } else {
                    ui.label(theme::small(&self.play.goal));
                    if ui.small_button("Kembali ke posisi awal standar").clicked() {
                        self.play.start = Chess::default();
                        self.play.goal.clear();
                    }
                }
            }
        }
    }

    /// Kolom kanan saat bermain: status, daftar langkah (10 baris tetap), kartu Pelatih/Petunjuk.
    fn play_controls(&mut self, ui: &mut egui::Ui) {
        use crate::theme;
        let p = theme::pal();
        // Status
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            if let Some(r) = self.play.game_over() {
                theme::pill(ui, &r, p.info);
            } else if self.play.waiting.is_some() {
                theme::pill(ui, &format!("{} berpikir…", self.engine_short()), p.muted);
            } else {
                theme::pill(ui, "Giliranmu", p.accent);
            }
            if let Some(w) = (self.play.pos.turn() == self.play.user_color && self.play.threat_warning)
                .then(|| commentary::quick_warning(&self.play.pos))
                .flatten()
            {
                theme::pill(ui, &w, p.warn).on_hover_text(&w);
            }
            if self.play.game_over().is_none() {
                if let Some(w) = crate::rules::warning(&self.play.history(), &self.play.rules) {
                    theme::pill(ui, &w, p.warn).on_hover_text(&w);
                }
            }
            if !self.play.premoves.is_empty() {
                theme::pill(ui, &format!("Premove ×{}", self.play.premoves.len()), p.danger)
                    .on_hover_text("Klik kanan di papan untuk membatalkan");
            }
            if self.play.takebacks > 0 {
                theme::pill(ui, &format!("Ambil kembali ×{}", self.play.takebacks), p.muted);
            }
        });
        ui.add_space(8.0);
        // Daftar langkah — tinggi tetap 10 baris
        ui.horizontal(|ui| {
            ui.label(theme::caps("Langkah"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let n = self.play.sans.len();
                if n > 0 {
                    ui.label(theme::small(format!("{} ply", n)));
                }
            });
        });
        {
            let sans: Vec<(String, Option<Color32>)> =
                self.play.sans.iter().map(|x| (x.clone(), None)).collect();
            let first_black = self.play.start.turn() == Color::Black;
            let base = self.play.start.fullmoves().get();
            let rows = crate::movelist::rows_from_sans(&sans, first_black, base);
            let n = self.play.sans.len();
            let _ = crate::movelist::show(
                ui,
                "play",
                &rows,
                if n > 0 { Some(n) } else { None },
                crate::movelist::height_for(10),
            );
        }
        ui.add_space(10.0);
        if self
            .play
            .preview
            .as_ref()
            .map(|v| !v.starts_at(&self.play.pos))
            .unwrap_or(false)
        {
            self.play.preview = None;
        }
        // Kartu Pelatih / Petunjuk mengisi sisa tinggi
        let coach_on = self.play.coach.active_for(&self.play.pos) && self.play.coach.stage > 0;
        let mut tab = self.play.side_tab;
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.set_height(ui.available_height() - 24.0);
            theme::seg(ui, &mut tab, &[(0u8, "🎓  Pelatih"), (1u8, "💡  Petunjuk")]);
            ui.add_space(8.0);
            egui::ScrollArea::vertical()
                .id_salt("play_coach_scroll")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if tab == 0 {
                        self.play_commentary(ui);
                    } else if coach_on {
                        self.play.coach.line_active =
                            self.play.preview.as_ref().and_then(|v| v.active("hint"));
                        match crate::coach::show_panel(ui, &self.play.coach, true) {
                            crate::coach::HintAction::Next => self.play.coach.next_stage(),
                            crate::coach::HintAction::Show(i) => {
                                let start = self.play.pos.clone();
                                self.play.preview = Some(crate::coach::LinePreview::new(
                                    "hint",
                                    &start,
                                    &self.play.coach.answer_steps,
                                    i,
                                ));
                            }
                            crate::coach::HintAction::Close => self.play.preview = None,
                            _ => {}
                        }
                    } else if !self.play.hint_text.is_empty() {
                        theme::callout(ui, p.accent, |ui| {
                            ui.label(&self.play.hint_text);
                        });
                    } else {
                        theme::empty_state(
                            ui,
                            "💡",
                            "Butuh bantuan?",
                            "Petunjuk dibuka bertahap: situasi → strategi → buah → jawaban.",
                        );
                        let can = self.play.game_over().is_none() && self.play.pos.turn() == self.play.user_color;
                        ui.vertical_centered(|ui| {
                            if ui.add_enabled(can, egui::Button::new(theme::bold("Minta petunjuk")).min_size(egui::vec2(160.0, 32.0))).clicked() {
                                self.give_hint();
                            }
                        });
                    }
                    if let Some(v) = self.play.preview.as_mut() {
                        if v.key != "hint" || tab != 1 {
                            ui.add_space(6.0);
                            if let crate::coach::PreviewNav::Close = v.nav(ui) {
                                self.play.preview = None;
                            }
                        }
                    }
                });
        });
        self.play.side_tab = tab;
    }

    /// Tombol aksi di dasar panel saat bermain.
    fn play_footer(&mut self, ui: &mut egui::Ui) {
        use crate::theme;
        let started = self.play.started;
        let over = self.play.game_over().is_some();
        let can_tb = started && !self.play.moves.is_empty() && self.settings.allow_takeback && !over;
        let can_hint = started && self.play.pos.turn() == self.play.user_color && !over;
        let gap = 6.0;
        let w4 = (ui.available_width() - 3.0 * gap) / 4.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if theme::action(ui, "↶  Ambil", w4, can_tb).on_hover_text("Ambil kembali langkah (Ctrl+Z)").clicked() {
                self.takeback();
            }
            if theme::action(ui, "💡  Petunjuk", w4, can_hint)
                .on_hover_text("Petunjuk bertahap: situasi → strategi → buah → jawaban")
                .clicked()
            {
                self.give_hint();
                self.play.side_tab = 1;
            }
            if theme::action(ui, "⇅  Balik", w4, true).on_hover_text("Balik papan").clicked() {
                self.play.flipped = !self.play.flipped;
            }
            if theme::action(ui, "⚑  Menyerah", w4, started && !over).clicked() {
                self.play.resigned = true;
                if let Some(c) = self.play.clock.as_mut() {
                    c.stop();
                }
            }
        });
        ui.add_space(4.0);
        let w2 = (ui.available_width() - gap) / 2.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            if theme::action(ui, "+  Partai baru", w2, true).clicked() {
                self.play.started = false;
                self.play.waiting = None;
                if let Some(c) = self.play.clock.as_mut() {
                    c.stop();
                }
            }
            if theme::action(ui, "🔍  Analisis posisi", w2, true).clicked() {
                let start = self.play.start.clone();
                let moves = self.play.moves.clone();
                self.board.load_line(start, &moves);
                self.tab = crate::app::Tab::Analysis;
            }
        });
    }

    /// Petunjuk bertahap: situasi → strategi → buah → jawaban.
    fn give_hint(&mut self) {
        let pos = self.play.pos.clone();
        if self.play.coach.active_for(&pos) {
            self.play.coach.next_stage();
            return;
        }
        let best = self
            .play
            .live_lines
            .first()
            .filter(|l| l.depth >= 10)
            .map(|l| l.pv.clone());
        let plies = self.settings.explain_plies.clamp(2, 20) as usize;
        let depth = self.settings.live_depth.max(12);
        App::coach_start(
            &mut self.engine,
            &mut self.play.coach,
            &pos,
            best,
            plies,
            depth,
        );
        self.play.coach.stage = 1;
    }

    fn play_commentary(&mut self, ui: &mut egui::Ui) {
        if !self.play.show_commentary {
            crate::theme::empty_state(ui, "🎓", "Pelatih langsung dimatikan", "");
            ui.vertical_centered(|ui| {
                if ui.button("Nyalakan pelatih").clicked() {
                    self.play.show_commentary = true;
                }
            });
            return;
        }
        let key = features::fen_of(&self.play.pos);
        let n_lines = self.play.live_lines.len();
        let fresh =
            matches!(&self.play.commentary_cache, Some((k, n, _)) if *k == key && *n == n_lines);
        if !fresh {
            let c =
                commentary::comment(&self.play.pos, &self.play.live_lines, self.play.user_color);
            self.play.commentary_cache = Some((key, n_lines, c));
        }
        if let Some((_, _, c)) = &self.play.commentary_cache {
            let mut c = c.clone();
            let your_turn = self.play.pos.turn() == self.play.user_color;
            if your_turn && self.play.hint.is_none() {
                for s in c.sections.iter_mut() {
                    s.items.retain(|i| !i.starts_with("Kandidat"));
                }
                if self.play.hide_answers {
                    let n_threat = features::threats_against_side_to_move(&self.play.pos)
                        .iter()
                        .filter(|t| t.gain >= 1)
                        .count()
                        + features::hanging_pieces(self.play.pos.board(), self.play.user_color)
                            .len();
                    let n_ops = features::opportunities(&self.play.pos).len();
                    for s in c.sections.iter_mut() {
                        if s.title == "Ancaman lawan" {
                            let check = s.items.iter().find(|i| i.contains("SKAK")).cloned();
                            s.items = vec![if n_threat > 0 {
                                format!("Ada {} ancaman/kelemahan yang perlu kamu tangani. Apa yang diincar langkah terakhir lawan?", n_threat)
                            } else {
                                "Tidak ada ancaman langsung terhadapmu.".to_string()
                            }];
                            if let Some(ch) = check {
                                s.items.insert(0, ch);
                            }
                        } else if s.title == "Peluang" {
                            s.items = vec![if n_ops > 0 {
                                format!("Ada {} peluang taktis (makan untung / garpu / mat). Temukan sendiri — tekan Petunjuk bila buntu.", n_ops)
                            } else {
                                "Belum ada taktik langsung — fokus pada rencana.".to_string()
                            }];
                        }
                    }
                }
            }
            show_commentary(ui, &c, "play");
        }
        if self.play.live_req.is_some() {
            ui.label(crate::theme::small("menghitung…").italics());
        }
        ui.add_space(4.0);
        ui.checkbox(&mut self.play.hide_answers, crate::theme::small("Sembunyikan jawaban saat giliranku"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clock_increment_and_format() {
        let mut c = Clock::new(3.0, 2);
        c.start(Color::White);
        std::thread::sleep(Duration::from_millis(120));
        c.press(Color::White);
        let w = c.remaining[0];
        assert!(
            w > Duration::from_secs(181) && w < Duration::from_secs(182),
            "{:?}",
            w
        );
        assert_eq!(c.side, Color::Black);
        assert_eq!(fmt_clock(Duration::from_secs(185)), "3:05");
        assert_eq!(fmt_clock(Duration::from_millis(9_400)), "0:09.4");
        assert!(c.flagged().is_none());
    }

    #[test]
    fn premove_chain_executes() {
        let s = Settings::default();
        let mut p = PlayState::new(&s);
        p.started = true;
        p.user_color = Color::White;
        p.push_move(features::uci_to_move(&p.pos, "e2e4").unwrap());
        // Antre dua premove saat giliran hitam
        p.premoves = vec![(Square::G1, Square::F3), (Square::F1, Square::C4)];
        p.waiting = Some(7);
        p.on_best_move(7, Some("e7e5".into()));
        assert_eq!(p.sans.last().unwrap(), "Nf3");
        assert_eq!(p.premoves.len(), 1);
        p.waiting = Some(8);
        p.on_best_move(8, Some("b8c6".into()));
        assert_eq!(p.sans.last().unwrap(), "Bc4");
        // Premove ilegal dibatalkan semua
        p.premoves = vec![(Square::D1, Square::D5), (Square::A2, Square::A3)];
        p.waiting = Some(9);
        p.on_best_move(9, Some("g8f6".into()));
        assert!(p.premoves.is_empty());
        assert_eq!(p.sans.len(), 6);
    }
}
