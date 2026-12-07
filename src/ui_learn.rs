//! Halaman Belajar:
//! - **Pembukaan**: 3.800+ varian bernama (Lichess, CC0) dikelompokkan per keluarga, dengan
//!   pengetahuan per keluarga (ide, arah serangan, rencana, taktik, jebakan, kesalahan umum, sumber),
//!   penampil varian langkah-demi-langkah dengan alasan tiap langkah, dan kuis hafalan.
//! - **Middlegame & Endgame**: kursus berbasis JSON (text / line / find / compare / play).
//! - **Latihan kesalahan**: drill dari kesalahanmu sendiri.
//!
//! Konten tambahan bisa ditaruh sebagai *.json di folder konten pengguna tanpa kompilasi ulang.

use eframe::egui::{self, Color32, RichText};
use shakmaty::{Chess, Color, Position, Square};

use crate::analysis::win_pct;
use crate::app::App;
use crate::board::{self, BoardEvent, BoardView, Movable};
use crate::content::{self, Step};
use crate::engine::PvLine;
use crate::explain;
use crate::features;
use crate::openings::{self, Opening};
use crate::theme;
use crate::ui_board::{build_coach, show_coach, CoachView};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Section {
    /// Jalur belajar terarah (bawaan)
    #[default]
    Path,
    Openings,
    Courses,
    Drill,
}

#[derive(Default)]
pub struct LearnState {
    pub section: Section,
    // Pembukaan
    pub search: String,
    pub family: Option<String>,
    pub var_filter: String,
    pub opening: Option<usize>,
    pub var_ply: usize,
    pub quiz: bool,
    pub quiz_side: Option<Color>,
    pub quiz_msg: String,
    pub quiz_score: (u32, u32),
    pub quiz_recorded: bool,
    /// Kunci pelajaran yang sudah selesai ("kursus/pelajaran"), dimuat dari database
    pub done: Vec<String>,
    pub done_loaded: bool,
    // Kursus
    pub course: Option<usize>,
    pub lesson: Option<usize>,
    pub step: usize,
    pub line_ply: usize,
    pub find_msg: String,
    pub find_ok: Option<bool>,
    pub user_move: Option<String>,
    pub explain_req: Option<(u64, Chess, usize, bool)>,
    pub coach: Option<CoachView>,
    pub coach_note: String,
    /// Pratinjau variasi penjelasan di papan pelajaran
    pub preview: Option<crate::coach::LinePreview>,
    // Papan
    pub selected: Option<Square>,
    pub flipped: bool,
    // XP langkah "temukan": kunci langkah, jumlah salah, jawaban dibuka, sudah diberi XP
    pub xp_key: String,
    pub xp_tries: u32,
    pub xp_hint: bool,
    pub xp_done: bool,
    pub xp_judged: Option<String>,
    // Penjelajah pembukaan (gaya lichess.org/opening)
    pub ex_path: Vec<String>,
    pub ex_ply: usize,
    /// 0 = penjelajah, 1 = daftar nama
    pub ex_mode: u8,
    pub ex_local: Option<(usize, crate::explorer::LocalIndex)>,
    /// Petak/langkah yang disorot dari teks pelajaran (hover/klik pada notasi)
    pub text_hl: Vec<Square>,
    pub text_arrow: Option<(Square, Square)>,
    /// Token notasi yang sedang disorot (untuk gaya chip)
    pub text_pin: bool,
    pub text_token: String,
    /// Tur bertahap keluarga pembukaan
    pub tour: crate::ui_tur::TourState,
    /// Potongan teks langkah pelajaran yang sedang dibacakan (penjelasan bertahap)
    pub chunk: usize,
    pub chunk_marks: Vec<Square>,
    pub chunk_arrows: Vec<(Square, Square, Color32)>,
}

impl LearnState {
    /// Buka halaman keluarga pembukaan (dipanggil dari papan analisis).
    pub fn open_family(&mut self, family: &str) {
        self.section = Section::Openings;
        self.family = Some(family.to_string());
        self.opening = None;
        self.var_filter.clear();
        self.tour.read = false;
    }

    pub fn on_explain(&mut self, id: u64, lines: &[PvLine]) {
        let Some((rid, start, plies, judge)) = self.explain_req.as_ref() else {
            return;
        };
        if *rid != id {
            return;
        }
        let (start, plies, judge) = (start.clone(), *plies, *judge);
        self.explain_req = None;
        self.coach = build_coach(&start, lines, plies);
        if judge && lines.len() >= 2 {
            // lines[0] = jawaban pelajaran, lines[1] = langkah pengguna
            let me = start.turn();
            let diff = win_pct(lines[0].score, me) - win_pct(lines[1].score, me);
            if diff <= 4.0 {
                self.find_ok = Some(true);
                self.find_msg = format!(
                    "Bukan jawaban yang diharapkan, tetapi engine menilai langkahmu hampir sama baik (selisih {:.1} poin persen). Bandingkan rencananya di bawah.",
                    diff.max(0.0)
                );
            } else {
                self.find_ok = Some(false);
                self.find_msg = format!("Langkahmu kehilangan ±{:.0} poin persen peluang menang. Lihat penjelasan kenapa jawaban lebih baik:", diff);
            }
        }
    }

    /// Tidak dipakai lagi (penilaian lewat Explain), dipertahankan untuk antarmuka App.
    pub fn on_check(&mut self, _id: u64, _lines: Vec<PvLine>, _thr: f64) {}

    fn reset_step(&mut self) {
        self.line_ply = 0;
        self.find_msg.clear();
        self.find_ok = None;
        self.user_move = None;
        self.explain_req = None;
        self.coach = None;
        self.preview = None;
        self.coach_note.clear();
        self.selected = None;
        self.text_hl.clear();
        self.text_arrow = None;
        self.text_pin = false;
        self.text_token.clear();
        self.chunk = 0;
        self.chunk_marks.clear();
        self.chunk_arrows.clear();
    }
}

fn opening_index(o: &Opening) -> Option<usize> {
    openings::book()
        .list
        .iter()
        .position(|x| std::ptr::eq(x, o))
}

fn positions_of(o: &Opening) -> Vec<(Chess, Option<shakmaty::Move>)> {
    let mut v = vec![(Chess::default(), None)];
    let mut p = Chess::default();
    for u in &o.ucis {
        match features::uci_to_move(&p, u) {
            Some(m) => {
                p.play_unchecked(&m);
                v.push((p.clone(), Some(m)));
            }
            None => break,
        }
    }
    v
}

impl App {
    pub fn ui_learn(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("learn_top")
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::panel())
                    .stroke(egui::Stroke::new(1.0_f32, theme::pal().border))
                    .inner_margin(egui::Margin { left: 12, right: 12, top: 4, bottom: 0 }),
            )
            .show(ctx, |ui| {
                let due = self.db.as_ref().map(|d| d.drill_counts().1).unwrap_or(0);
                let drill = if due > 0 {
                    format!("🔁  Latihan kesalahanku · {}", due)
                } else {
                    "🔁  Latihan kesalahanku".into()
                };
                let mut s = self.learn.section;
                theme::tabs(
                    ui,
                    &mut s,
                    &[
                        (Section::Path, "◎  Jalur"),
                        (Section::Openings, "📖  Pembukaan"),
                        (Section::Courses, "♞  Middlegame & Endgame"),
                        (Section::Drill, &drill),
                    ],
                );
                self.learn.section = s;
            });
        match self.learn.section {
            Section::Path => self.ui_jalur(ctx),
            Section::Drill => self.ui_drill(ctx),
            Section::Openings => self.learn_openings(ctx),
            Section::Courses => self.learn_courses(ctx),
        }
    }

    // ------------------------------------------------------------------
    // Pembukaan
    // ------------------------------------------------------------------
    fn learn_openings(&mut self, ctx: &egui::Context) {
        if self.learn.opening.is_none() && self.learn.family.is_none() && self.learn.ex_mode == 0 {
            self.learn_explorer(ctx);
            return;
        }
        if let (Some(fam), None, false) = (self.learn.family.clone(), self.learn.opening, self.learn.tour.read) {
            if self.learn_family_tour(ctx, &fam) {
                return;
            }
        }
        let book = openings::book();
        // Posisi papan untuk varian terpilih
        let sel = self.learn.opening.and_then(|i| book.list.get(i));
        let seq = sel
            .map(positions_of)
            .unwrap_or_else(|| vec![(Chess::default(), None)]);
        let ply = self.learn.var_ply.min(seq.len() - 1);
        if self.learn.opening.is_some() && !crate::coach::typing(ctx) && !self.learn.quiz {
            ctx.input(|i| {
                if i.key_pressed(egui::Key::ArrowLeft) && self.learn.var_ply > 0 {
                    self.learn.var_ply = ply - 1;
                }
                if i.key_pressed(egui::Key::ArrowRight) && ply + 1 < seq.len() {
                    self.learn.var_ply = ply + 1;
                }
            });
        }
        egui::SidePanel::right("learn_open_panel")
            .exact_width(theme::side_width(ctx))
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::panel())
                    .stroke(egui::Stroke::new(1.0_f32, theme::pal().border))
                    .inner_margin(egui::Margin { left: 16, right: 16, top: 14, bottom: 12 }),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("learn_open_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.learn.opening.is_some() {
                            self.learn_variation_panel(ui, &seq, ply);
                        } else if self.learn.family.is_some() {
                            self.learn_family_panel(ui);
                        } else {
                            self.learn_family_list(ui);
                        }
                    });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            let (pos, mv) = seq[ply].clone();
            let quiz = self.learn.quiz && ply + 1 < seq.len();
            let side = board::board_side(ui, 0.0, 30.0, 860.0);
            let view = BoardView {
                id: "learn_open",
                flipped: self.learn.flipped,
                last_move: mv.as_ref().map(board::move_squares),
                selected: self.learn.selected,
                targets: if quiz {
                    self.learn
                        .selected
                        .map(|s| board::legal_targets(&pos, s))
                        .unwrap_or_default()
                } else {
                    vec![]
                },
                movable: if quiz {
                    Movable::Color(pos.turn())
                } else {
                    Movable::None
                },
                max_size: side,
                ..Default::default()
            };
            let pad = board::center_pad(ui, side, 0.0, 0.0);
            let events = ui.horizontal(|ui| {
                ui.add_space(pad);
                view.show_pos(ui, &pos)
            })
            .inner;
            if quiz {
                for ev in events {
                    let tried = match ev {
                        BoardEvent::Pick(sq) => {
                            self.learn.selected = Some(sq);
                            None
                        }
                        BoardEvent::Drop { from, to } => board::find_move(&pos, from, to),
                        BoardEvent::Click(sq) => match self.learn.selected {
                            Some(from) => {
                                let m = board::find_move(&pos, from, sq);
                                if m.is_none() {
                                    self.learn.selected =
                                        if pos.board().color_at(sq) == Some(pos.turn()) {
                                            Some(sq)
                                        } else {
                                            None
                                        };
                                }
                                m
                            }
                            None => {
                                if pos.board().color_at(sq) == Some(pos.turn()) {
                                    self.learn.selected = Some(sq);
                                }
                                None
                            }
                        },
                        _ => None,
                    };
                    if let Some(m) = tried {
                        self.learn.selected = None;
                        let expected = seq[ply + 1].1.clone();
                        let ok = expected.as_ref().map(features::move_to_uci)
                            == Some(features::move_to_uci(&m));
                        self.learn.quiz_score.1 += 1;
                        if ok {
                            self.learn.quiz_score.0 += 1;
                            // langkah benar; lawan menjawab otomatis
                            let next = (ply + 2).min(seq.len() - 1);
                            self.learn.var_ply = next;
                            self.learn.quiz_msg = "✔ Benar — sesuai teori.".into();
                        } else if let Some(exp) = expected {
                            let san = shakmaty::san::San::from_move(&pos, &exp).to_string();
                            let why = explain::describe_move(&pos, &exp);
                            self.learn.quiz_msg = format!(
                                "✘ Teori memainkan {}{}",
                                explain::numbered(&pos, &san),
                                if why.is_empty() {
                                    String::new()
                                } else {
                                    format!(" — {}.", why.join("; "))
                                }
                            );
                        }
                    }
                }
            }
        });
    }

    fn learn_family_list(&mut self, ui: &mut egui::Ui) {
        if ui.button("← Penjelajah posisi").on_hover_text("Kembali belajar dari posisi & langkah").clicked() {
            self.learn.ex_mode = 0;
        }
        ui.label(RichText::new("Daftar nama pembukaan").size(20.0).strong());
        ui.label(RichText::new("Database 3.800+ varian bernama (ECO A00–E99). ★ = ada penjelasan arah serangan, rencana, dan taktik.").small().color(theme::dim()));
        ui.add(
            egui::TextEdit::singleline(&mut self.learn.search)
                .hint_text("🔍 Cari nama atau kode ECO (mis. Najdorf, C42)…")
                .desired_width(f32::INFINITY),
        );
        ui.add_space(6.0);
        let book = openings::book();
        let cont = content::content();
        if !self.learn.search.trim().is_empty() {
            let res = book.search(&self.learn.search, 80);
            if res.is_empty() {
                ui.label("Tidak ditemukan.");
            }
            let mut open = None;
            for o in res {
                if ui
                    .add(egui::Button::new(format!("{}  {}", o.eco, o.name)).wrap())
                    .clicked()
                {
                    open = Some(o);
                }
            }
            if let Some(o) = open {
                self.learn.family = Some(o.family.clone());
                self.learn.opening = opening_index(o);
                self.learn.var_ply = o.ucis.len();
                self.learn.quiz = false;
            }
            return;
        }
        let fams = book.families();
        let (with, without): (Vec<_>, Vec<_>) = fams
            .into_iter()
            .partition(|(n, _, _)| cont.family_for(n).is_some());
        let mut pick = None;
        ui.label(RichText::new("Dengan penjelasan lengkap").strong());
        for (name, n, eco) in &with {
            theme::card(ui, |ui| {
                let r = ui.horizontal(|ui| {
                    ui.label(RichText::new("★").color(theme::accent()));
                    ui.label(RichText::new(name).strong());
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} · {} varian", eco, n))
                                .small()
                                .color(theme::dim()),
                        );
                    });
                });
                if let Some(f) = cont.family_for(name) {
                    let short: String = f.idea.chars().take(140).collect();
                    ui.label(RichText::new(format!("{}…", short)).small());
                }
                if r.response.interact(egui::Sense::click()).clicked()
                    || ui.small_button("Buka").clicked()
                {
                    pick = Some(name.clone());
                }
            });
        }
        ui.add_space(8.0);
        egui::CollapsingHeader::new(
            RichText::new(format!("Semua keluarga lain ({})", without.len())).strong(),
        )
        .default_open(false)
        .show(ui, |ui| {
            for (name, n, eco) in &without {
                if ui
                    .selectable_label(false, format!("{}  {}  ({} varian)", eco, name, n))
                    .clicked()
                {
                    pick = Some(name.clone());
                }
            }
        });
        if let Some(n) = pick {
            self.learn.open_family(&n);
        }
    }

    fn learn_family_panel(&mut self, ui: &mut egui::Ui) {
        let fam_name = self.learn.family.clone().unwrap_or_default();
        if ui.button("← Semua pembukaan").clicked() {
            self.learn.family = None;
            return;
        }
        ui.label(RichText::new(&fam_name).size(20.0).strong());
        let cont = content::content();
        if cont.family_for(&fam_name).is_some()
            && theme::primary_button(ui, "▶ Tur bertahap di papan", ui.available_width()).clicked()
        {
            self.learn.tour.read = false;
        }
        if let Some(f) = cont.family_for(&fam_name) {
            theme::card(ui, |ui| {
                ui.label(RichText::new("Ide utama").strong());
                ui.label(&f.idea);
                if !f.structure.is_empty() {
                    ui.add_space(4.0);
                    ui.label(RichText::new("Struktur pion").strong());
                    ui.label(&f.structure);
                }
            });
            ui.add_space(4.0);
            theme::card(ui, |ui| {
                ui.label(RichText::new("Arah serangan").strong());
                ui.label(RichText::new("Putih").color(theme::text()).strong());
                ui.label(&f.attack_white);
                ui.label(RichText::new("Hitam").color(theme::text()).strong());
                ui.label(&f.attack_black);
            });
            let list = |ui: &mut egui::Ui, title: &str, items: &Vec<String>, open: bool| {
                if items.is_empty() {
                    return;
                }
                egui::CollapsingHeader::new(RichText::new(title).strong())
                    .id_salt(title)
                    .default_open(open)
                    .show(ui, |ui| {
                        for it in items {
                            ui.horizontal_wrapped(|ui| {
                                ui.label("•");
                                ui.label(it);
                            });
                        }
                    });
            };
            list(ui, "Rencana Putih", &f.plans_white, true);
            list(ui, "Rencana Hitam", &f.plans_black, true);
            list(ui, "Taktik khas", &f.tactics, false);
            list(ui, "Jebakan", &f.traps, false);
            list(ui, "Kesalahan umum", &f.mistakes, false);
            if !f.sources.is_empty() {
                egui::CollapsingHeader::new(RichText::new("Sumber").strong())
                    .id_salt("fam_src")
                    .default_open(false)
                    .show(ui, |ui| {
                        for s in &f.sources {
                            ui.hyperlink(s);
                        }
                    });
            }
        } else {
            ui.label(RichText::new("Belum ada penjelasan tertulis untuk keluarga ini. Kamu tetap bisa menelusuri variasinya; setiap langkah dijelaskan otomatis (perkembangan, pusat, ancaman, struktur pion).").color(theme::dim()));
            ui.label(
                RichText::new(format!(
                    "Tambahkan sendiri: buat file .json di {}",
                    content::user_content_dir().display()
                ))
                .small()
                .color(theme::dim()),
            );
        }
        ui.add_space(8.0);
        let vars = openings::book().in_family(&fam_name);
        ui.label(RichText::new(format!("Varian ({})", vars.len())).strong());
        ui.add(
            egui::TextEdit::singleline(&mut self.learn.var_filter)
                .hint_text("Saring varian…")
                .desired_width(f32::INFINITY),
        );
        let q = self.learn.var_filter.to_lowercase();
        let mut open = None;
        for o in vars
            .iter()
            .filter(|o| q.is_empty() || o.name.to_lowercase().contains(&q))
            .take(300)
        {
            let label = if o.variation.is_empty() {
                o.name.clone()
            } else {
                o.variation.clone()
            };
            let r = ui.add(
                egui::Button::new(format!(
                    "{}  {}  ·  {} langkah",
                    o.eco,
                    label,
                    o.ucis.len().div_ceil(2)
                ))
                .wrap(),
            );
            if r.clicked() {
                open = Some(*o);
            }
        }
        if let Some(o) = open {
            self.learn.opening = opening_index(o);
            self.learn.var_ply = 0;
            self.learn.quiz = false;
            self.learn.quiz_msg.clear();
        }
    }

    fn learn_variation_panel(
        &mut self,
        ui: &mut egui::Ui,
        seq: &[(Chess, Option<shakmaty::Move>)],
        ply: usize,
    ) {
        let Some(o) = self
            .learn
            .opening
            .and_then(|i| openings::book().list.get(i))
        else {
            return;
        };
        if ui.button(format!("← {}", o.family)).clicked() {
            self.learn.opening = None;
            self.learn.quiz = false;
            return;
        }
        ui.label(
            RichText::new(format!("{} {}", o.eco, o.name))
                .size(18.0)
                .strong(),
        );
        ui.label(
            RichText::new(o.pgn())
                .monospace()
                .small()
                .color(theme::dim()),
        );
        if let Some(f) = content::content().family_for(&o.name) {
            for n in content::content().variation_notes(f, &o.name) {
                theme::card(ui, |ui| {
                    ui.label(RichText::new("Catatan varian").strong());
                    ui.label(&n.note);
                });
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if ui.button("⏮").clicked() {
                self.learn.var_ply = 0;
            }
            if ui.button("◀").clicked() && ply > 0 {
                self.learn.var_ply = ply - 1;
            }
            if ui.button("▶").clicked() && ply + 1 < seq.len() {
                self.learn.var_ply = ply + 1;
            }
            if ui.button("⏭").clicked() {
                self.learn.var_ply = seq.len() - 1;
            }
            if ui.button("⇅").clicked() {
                self.learn.flipped = !self.learn.flipped;
            }
        });
        // Penjelasan per langkah
        egui::Frame::new()
            .fill(theme::sunken())
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for i in 1..seq.len() {
                    let (before, _) = &seq[i - 1];
                    let m = seq[i].1.clone().unwrap();
                    let san = shakmaty::san::San::from_move(before, &m).to_string();
                    let label = explain::numbered(before, &san);
                    let cur = i == ply;
                    let r = ui.selectable_label(cur, RichText::new(&label).strong());
                    if r.clicked() {
                        self.learn.var_ply = i;
                    }
                    if i <= ply || !self.learn.quiz {
                        let why = explain::describe_move(before, &m);
                        if !why.is_empty() {
                            ui.label(RichText::new(why.join("; ")).small().color(if cur {
                                theme::text()
                            } else {
                                theme::dim()
                            }));
                        }
                    }
                }
            });
        ui.add_space(6.0);
        // Rencana dari posisi akhir
        let (endp, _) = &seq[seq.len() - 1];
        let plans_w = explain::structure_plans(endp, Color::White);
        if !plans_w.is_empty() {
            egui::CollapsingHeader::new(
                RichText::new("Struktur pion & rencana di akhir varian").strong(),
            )
            .default_open(false)
            .show(ui, |ui| {
                for p in plans_w {
                    ui.label(format!("• {}", p));
                }
                for c in [Color::White, Color::Black] {
                    for l in explain::pawn_levers(endp, c) {
                        ui.label(format!("• {}: {}", features::color_name(c), l));
                    }
                }
            });
        }
        ui.add_space(6.0);
        // Kuis hafalan
        theme::card(ui, |ui| {
            ui.label(RichText::new("Kuis hafalan").strong());
            ui.label(RichText::new("Pilih sisi, lalu mainkan langkah teori untuk sisimu di papan. Langkah lawan dijalankan otomatis.").small());
            ui.horizontal(|ui| {
                for (c, t) in [
                    (Color::White, "Sebagai Putih"),
                    (Color::Black, "Sebagai Hitam"),
                ] {
                    if ui.button(t).clicked() {
                        self.learn.quiz = true;
                        self.learn.quiz_side = Some(c);
                        self.learn.flipped = c == Color::Black;
                        self.learn.var_ply = if c == Color::White { 0 } else { 1 };
                        self.learn.quiz_msg.clear();
                        self.learn.quiz_score = (0, 0);
                        self.learn.quiz_recorded = false;
                    }
                }
                if self.learn.quiz && ui.button("Selesai").clicked() {
                    self.learn.quiz = false;
                }
            });
            if self.learn.quiz {
                if ply + 1 >= seq.len() && !self.learn.quiz_recorded {
                    self.learn.quiz_recorded = true;
                    if let Some(db) = &self.db {
                        db.record_quiz(&o.name, self.learn.quiz_score.0, self.learn.quiz_score.1);
                    }
                    self.progress.dirty = true;
                }
                if ply + 1 >= seq.len() {
                    ui.label(
                        RichText::new(format!(
                            "Varian selesai! Skor {}/{}",
                            self.learn.quiz_score.0, self.learn.quiz_score.1
                        ))
                        .strong()
                        .color(theme::accent()),
                    );
                } else {
                    ui.label(format!(
                        "Giliranmu ({}). Skor {}/{}",
                        features::color_name(seq[ply].0.turn()),
                        self.learn.quiz_score.0,
                        self.learn.quiz_score.1
                    ));
                }
                if !self.learn.quiz_msg.is_empty() {
                    ui.label(RichText::new(&self.learn.quiz_msg).strong());
                }
            }
        });
        ui.add_space(6.0);
        let start = Chess::default();
        let moves: Vec<shakmaty::Move> =
            seq.iter().skip(1).filter_map(|(_, m)| m.clone()).collect();
        let mut go_analysis = false;
        let mut go_play: Option<Color> = None;
        ui.horizontal(|ui| {
            if ui.button("🔍 Analisis varian ini").clicked() {
                go_analysis = true;
            }
            if ui.button("♟ Main sebagai Putih").clicked() {
                go_play = Some(Color::White);
            }
            if ui.button("♟ sebagai Hitam").clicked() {
                go_play = Some(Color::Black);
            }
        });
        if go_analysis {
            self.board.load_line(start, &moves);
            self.board.go_to_ply(ply);
            self.tab = crate::app::Tab::Analysis;
        }
        if let Some(c) = go_play {
            let endp = seq[seq.len() - 1].0.clone();
            let lvl = self.play.level;
            let name = o.name.clone();
            self.play_from_position(endp, c, &format!("Latihan dari {}", name), lvl);
        }
    }

    // ------------------------------------------------------------------
    // Kursus middlegame & endgame
    // ------------------------------------------------------------------
    /// XP langkah "temukan": benar tanpa bantuan 10, benar setelah salah 6 (memperbaiki),
    /// jawaban dibuka 0. Sekali per langkah pelajaran.
    fn learn_xp_tick(&mut self, key: String, is_find: bool) {
        if self.learn.xp_key != key {
            self.learn.xp_key = key;
            self.learn.xp_tries = 0;
            self.learn.xp_hint = false;
            self.learn.xp_done = false;
            self.learn.xp_judged = None;
        }
        if !is_find || self.learn.xp_done {
            return;
        }
        match self.learn.find_ok {
            Some(false) if self.learn.explain_req.is_none() && self.learn.xp_judged != self.learn.user_move => {
                if self.learn.user_move.as_deref() == Some("") {
                    self.learn.xp_hint = true;
                } else {
                    self.learn.xp_tries += 1;
                }
                self.learn.xp_judged = self.learn.user_move.clone();
            }
            Some(true) => {
                self.learn.xp_done = true;
                let k = format!("step:{}", self.learn.xp_key);
                if self.learn.xp_hint {
                    // tanpa hadiah: jawabannya sudah dibuka
                } else if self.learn.xp_tries == 0 {
                    self.gain(10, "langkah pelajaran benar", &k);
                } else {
                    self.gain(6, "berhasil memperbaiki setelah salah", &k);
                }
            }
            _ => {}
        }
    }

    fn learn_courses(&mut self, ctx: &egui::Context) {
        let cont = content::content();
        if let (Some(c), Some(l)) = (self.learn.course, self.learn.lesson) {
            let key = format!("{}:{}:{}", c, l, self.learn.step);
            let key = cont
                .courses
                .get(c)
                .and_then(|co| co.lessons.get(l).map(|le| format!("{}/{}/{}", co.id, le.id, self.learn.step)))
                .unwrap_or(key);
            let is_find = cont
                .courses
                .get(c)
                .and_then(|co| co.lessons.get(l))
                .and_then(|le| le.steps.get(self.learn.step))
                .map(|s| s.kind == "find")
                .unwrap_or(false);
            self.learn_xp_tick(key, is_find);
        }
        let step: Option<&Step> = self
            .learn
            .course
            .and_then(|c| cont.courses.get(c))
            .and_then(|c| self.learn.lesson.and_then(|l| c.lessons.get(l)))
            .and_then(|l| l.steps.get(self.learn.step));
        // Posisi papan
        let base = step
            .and_then(|s| features::pos_from_fen(&s.fen))
            .unwrap_or_default();
        let mut shown = base.clone();
        let mut last = None;
        let mut arrows = Vec::new();
        // Pratinjau variasi penjelasan (klik langkah di panel)
        if self
            .learn
            .preview
            .as_ref()
            .map(|p| !p.starts_at(&base))
            .unwrap_or(false)
        {
            self.learn.preview = None;
        }
        if let Some(p) = self.learn.preview.as_mut() {
            if let crate::coach::PreviewNav::Close = p.keys(ctx) {
                self.learn.preview = None;
            }
        }
        let previewing = self.learn.preview.is_some();
        if let Some(p) = &self.learn.preview {
            let (pp, l, _) = p.position();
            shown = pp;
            last = l;
        }
        if let Some(s) = step.filter(|_| !previewing) {
            match s.kind.as_str() {
                "line" => {
                    for u in s.move_list().iter().take(self.learn.line_ply) {
                        if let Some(m) = features::uci_to_move(&shown, u) {
                            last = Some(board::move_squares(&m));
                            shown.play_unchecked(&m);
                        }
                    }
                }
                "find" => {
                    if let Some(u) = &self.learn.user_move {
                        if let Some(m) = features::uci_to_move(&base, u) {
                            last = Some(board::move_squares(&m));
                            shown.play_unchecked(&m);
                        }
                    }
                    if self.learn.find_ok == Some(false) {
                        if let Some(a) = s
                            .answers
                            .first()
                            .and_then(|u| board::uci_arrow(&base, u, board::ARROW_BEST))
                        {
                            arrows.push(a);
                        }
                    }
                }
                "compare" => {
                    let ms = s.move_list();
                    let cols = [
                        board::ARROW_BEST,
                        Color32::from_rgba_premultiplied(40, 110, 200, 180),
                    ];
                    for (i, u) in ms.iter().enumerate().take(2) {
                        if let Some(a) = board::uci_arrow(&base, u, cols[i]) {
                            arrows.push(a);
                        }
                    }
                }
                _ => {}
            }
        }
        egui::SidePanel::right("learn_course_panel")
            .exact_width(theme::side_width(ctx))
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::panel())
                    .stroke(egui::Stroke::new(1.0_f32, theme::pal().border))
                    .inner_margin(egui::Margin { left: 16, right: 16, top: 14, bottom: 12 }),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("learn_course_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.learn.lesson.is_some() {
                            self.learn_step_panel(ui);
                        } else {
                            self.learn_course_list(ui);
                        }
                    });
            });
        let interactive = !previewing
            && step
                .map(|s| {
                    s.kind == "find"
                        && self.learn.user_move.is_none()
                        && self.learn.explain_req.is_none()
                })
                .unwrap_or(false);
        // Sorotan dari teks pelajaran (notasi yang diarahkan/diklik)
        if let Some((f, t)) = self.learn.text_arrow {
            arrows.push(board::Arrow { from: f, to: t, color: Color32::from_rgba_unmultiplied(240, 180, 60, 200), label: None });
        }
        for (a, b, c) in &self.learn.chunk_arrows {
            arrows.push(board::Arrow { from: *a, to: *b, color: *c, label: None });
        }
        let mut text_marks: Vec<(Square, Color32)> = self
            .learn
            .chunk_marks
            .iter()
            .map(|s| (*s, Color32::from_rgba_unmultiplied(240, 200, 70, 90)))
            .collect();
        text_marks.extend(
            self.learn
                .text_hl
                .iter()
                .map(|s| (*s, Color32::from_rgba_unmultiplied(240, 200, 70, 140))),
        );
        egui::CentralPanel::default().show(ctx, |ui| {
            let side = board::board_side(ui, 0.0, 30.0, 860.0);
            let view = BoardView {
                id: "learn_course",
                marks: text_marks.clone(),
                flipped: base.turn() == Color::Black,
                last_move: last,
                selected: self.learn.selected,
                targets: if interactive {
                    self.learn
                        .selected
                        .map(|s| board::legal_targets(&base, s))
                        .unwrap_or_default()
                } else {
                    vec![]
                },
                arrows,
                movable: if interactive {
                    Movable::Color(base.turn())
                } else {
                    Movable::None
                },
                max_size: side,
                ..Default::default()
            };
            let pad = board::center_pad(ui, side, 0.0, 0.0);
            let events = ui.horizontal(|ui| {
                ui.add_space(pad);
                view.show_pos(ui, &shown)
            })
            .inner;
            if !interactive {
                return;
            }
            for ev in events {
                let tried = match ev {
                    BoardEvent::Pick(sq) => {
                        self.learn.selected = Some(sq);
                        None
                    }
                    BoardEvent::Drop { from, to } => board::find_move(&base, from, to),
                    BoardEvent::Click(sq) => match self.learn.selected {
                        Some(from) => {
                            let m = board::find_move(&base, from, sq);
                            if m.is_none() {
                                self.learn.selected =
                                    if base.board().color_at(sq) == Some(base.turn()) {
                                        Some(sq)
                                    } else {
                                        None
                                    };
                            }
                            m
                        }
                        None => {
                            if base.board().color_at(sq) == Some(base.turn()) {
                                self.learn.selected = Some(sq);
                            }
                            None
                        }
                    },
                    _ => None,
                };
                if let Some(m) = tried {
                    self.learn.selected = None;
                    let uci = features::move_to_uci(&m);
                    self.learn.user_move = Some(uci.clone());
                    let answers = step.map(|s| s.answers.clone()).unwrap_or_default();
                    if answers.contains(&uci) {
                        self.learn.find_ok = Some(true);
                        self.learn.find_msg = "✔ Benar!".into();
                    } else if let Some(a) = answers.first() {
                        // Nilai dengan engine sambil membangun perbandingan jawaban vs langkahmu
                        let depth = self.settings.live_depth.max(14);
                        let id = self.engine.explain(
                            &features::fen_of(&base),
                            vec![a.clone(), uci],
                            depth,
                            base.turn(),
                        );
                        self.learn.explain_req = Some((
                            id,
                            base.clone(),
                            self.settings.explain_plies.clamp(2, 20) as usize,
                            true,
                        ));
                        self.learn.find_msg = "Mengecek langkahmu dengan engine…".into();
                    }
                }
            }
        });
    }

    fn learn_course_list(&mut self, ui: &mut egui::Ui) {
        let cont = content::content();
        if !self.learn.done_loaded {
            self.learn.done = self
                .db
                .as_ref()
                .map(|d| d.lessons_done())
                .unwrap_or_default();
            self.learn.done_loaded = true;
        }
        ui.label(RichText::new("Middlegame & Endgame").size(20.0).strong());
        ui.label(
            RichText::new("Fokus pelajaran: cara menilai kenapa satu langkah lebih baik dari yang lain, dengan variasi engine yang dijelaskan langkah demi langkah.")
                .small()
                .color(theme::dim()),
        );
        if !cont.errors.is_empty() {
            for e in &cont.errors {
                ui.colored_label(Color32::from_rgb(230, 120, 90), e);
            }
        }
        let mut pick = None;
        for (ci, c) in cont.courses.iter().enumerate() {
            ui.add_space(6.0);
            theme::card(ui, |ui| {
                ui.label(RichText::new(&c.title).size(16.0).strong());
                ui.label(RichText::new(&c.summary).small());
                for (li, l) in c.lessons.iter().enumerate() {
                    let done = self.learn.done.contains(&format!("{}/{}", c.id, l.id));
                    let label = format!(
                        "{} {}. {}  ·  {} langkah",
                        if done { "✔" } else { "○" },
                        li + 1,
                        l.title,
                        l.steps.len()
                    );
                    if ui.add(egui::Button::new(label).wrap()).clicked() {
                        pick = Some((ci, li));
                    }
                }
            });
        }
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!(
                "Tambah kursus sendiri: taruh file .json di {}",
                content::user_content_dir().display()
            ))
            .small()
            .color(theme::dim()),
        );
        if let Some((c, l)) = pick {
            self.learn.course = Some(c);
            self.learn.lesson = Some(l);
            self.learn.step = 0;
            self.learn.reset_step();
        }
    }

    fn learn_step_panel(&mut self, ui: &mut egui::Ui) {
        let cont = content::content();
        let (Some(ci), Some(li)) = (self.learn.course, self.learn.lesson) else {
            return;
        };
        let Some(lesson) = cont.courses.get(ci).and_then(|c| c.lessons.get(li)) else {
            return;
        };
        if ui.button("← Daftar pelajaran").clicked() {
            self.learn.lesson = None;
            return;
        }
        ui.label(RichText::new(&lesson.title).size(18.0).strong());
        let n = lesson.steps.len();
        let si = self.learn.step.min(n.saturating_sub(1));
        ui.horizontal(|ui| {
            ui.label(theme::small(format!("Langkah {} dari {}", si + 1, n)));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.learn.xp_tries > 0 && !self.learn.xp_done {
                    ui.label(theme::small(format!("{}× salah — coba lagi, perbaikan tetap dapat XP", self.learn.xp_tries)).color(theme::warn()));
                }
            });
        });
        let w = ui.available_width();
        theme::progress(ui, (si + 1) as f32 / n.max(1) as f32, w, theme::accent());
        let Some(s) = lesson.steps.get(si) else {
            return;
        };
        let base = features::pos_from_fen(&s.fen).unwrap_or_default();
        ui.add_space(4.0);
        if !s.text.is_empty() {
            let active = self.learn.text_token.clone();
            // Mentor sesuai kursus menjelaskan langkah ini
            let course = &cont.courses[ci];
            let who = match (course.id.as_str(), course.category.as_str()) {
                (id, _) if id.contains("taktik") => crate::mascot::Who::Lompa,
                (_, "endgame") => crate::mascot::Who::Teguh,
                (id, _) if id.starts_with("eg") => crate::mascot::Who::Teguh,
                _ => crate::mascot::Who::Dirga,
            };
            let mood = match s.kind.as_str() {
                "find" if self.learn.find_ok == Some(true) => crate::mascot::Mood::Bangga,
                "find" if self.learn.find_ok == Some(false) => crate::mascot::Mood::Bertekad,
                "find" => crate::mascot::Mood::Berpikir,
                _ => crate::mascot::Mood::Senang,
            };
            // Penjelasan bertahap: teks dipotong 1–2 kalimat; papan menyorot isi potongan saat ini
            let secs = [crate::tur::Section { heading: "", text: &s.text, who, mood, side: None, advance: false }];
            let parts = crate::tur::build_from(&secs, base.clone(), &[]);
            let nparts = parts.len().max(1);
            let ck = self.learn.chunk.min(nparts - 1);
            self.learn.chunk_marks = parts.get(ck).map(|p| {
                let mut v = p.marks.clone();
                for fl in &p.files {
                    for r in shakmaty::Rank::ALL {
                        v.push(Square::from_coords(*fl, r));
                    }
                }
                v
            }).unwrap_or_default();
            self.learn.chunk_arrows = parts
                .get(ck)
                .map(|p| {
                    p.arrows
                        .iter()
                        .map(|(a, b, k)| {
                            let c = match k {
                                crate::tur::ArrowKind::White => Color32::from_rgba_unmultiplied(70, 140, 220, 190),
                                crate::tur::ArrowKind::Black => Color32::from_rgba_unmultiplied(235, 150, 60, 190),
                                crate::tur::ArrowKind::Alt => Color32::from_rgba_unmultiplied(220, 80, 70, 170),
                            };
                            (*a, *b, c)
                        })
                        .collect()
                })
                .unwrap_or_default();
            let (hover, clicked) = theme::card(ui, |ui| {
                let mut out = (None, false);
                ui.horizontal_top(|ui| {
                    crate::mascot::show(ui, who, mood, 56.0).on_hover_text(format!("{} · {}", who.name(), who.role()));
                    let w = ui.available_width();
                    ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(theme::caps(who.name()).color(who.color()));
                            if nparts > 1 {
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(theme::small(format!("{} / {}", ck + 1, nparts)));
                                });
                            }
                        });
                        // potongan sebelumnya diringkas redup, potongan sekarang tegas
                        for (k, p) in parts.iter().enumerate().take(ck) {
                            let _ = k;
                            ui.add(egui::Label::new(theme::small(&p.text)).wrap());
                        }
                        let cur_text = parts.get(ck).map(|p| p.text.clone()).unwrap_or_else(|| s.text.clone());
                        out = notation_text(ui, &cur_text, &base, &active);
                    });
                });
                out
            });
            match hover {
                Some((w, sqs, arrow)) => {
                    if clicked {
                        // klik = sematkan / lepas
                        self.learn.text_pin = !(self.learn.text_pin && self.learn.text_token == w);
                    }
                    if clicked || !self.learn.text_pin {
                        self.learn.text_token = w;
                        self.learn.text_hl = sqs;
                        self.learn.text_arrow = arrow;
                    }
                }
                None => {
                    if !self.learn.text_pin {
                        self.learn.text_token.clear();
                        self.learn.text_hl.clear();
                        self.learn.text_arrow = None;
                    }
                }
            }
            ui.label(theme::small("Arahkan kursor ke notasi berwarna untuk melihatnya di papan; klik untuk menyematkan."));
        }
        ui.add_space(4.0);
        match s.kind.as_str() {
            "line" => {
                let ms = s.move_list();
                ui.horizontal(|ui| {
                    if ui.button("◀").clicked() && self.learn.line_ply > 0 {
                        self.learn.line_ply -= 1;
                    }
                    if ui.button("▶ Langkah berikutnya").clicked() && self.learn.line_ply < ms.len()
                    {
                        self.learn.line_ply += 1;
                    }
                    ui.label(format!("{}/{}", self.learn.line_ply, ms.len()));
                });
                let mut p = base.clone();
                for (i, u) in ms.iter().enumerate() {
                    let Some(m) = features::uci_to_move(&p, u) else {
                        break;
                    };
                    if i < self.learn.line_ply {
                        let san = shakmaty::san::San::from_move(&p, &m).to_string();
                        let lbl = explain::numbered(&p, &san);
                        let cur = i + 1 == self.learn.line_ply;
                        theme::coach_bubble(
                            ui,
                            if cur {
                                theme::accent()
                            } else {
                                Color32::from_rgb(180, 180, 180)
                            },
                            |ui| {
                                ui.label(RichText::new(lbl).strong());
                                if let Some(note) = s.notes.get(i) {
                                    if !note.is_empty() {
                                        ui.label(note);
                                    }
                                }
                                let why = explain::describe_move(&p, &m);
                                if !why.is_empty() {
                                    ui.label(RichText::new(why.join("; ")).small().italics());
                                }
                            },
                        );
                    }
                    p.play_unchecked(&m);
                }
            }
            "find" => {
                ui.label(
                    RichText::new(format!(
                        "Giliran {}: temukan langkah terbaik di papan.",
                        features::color_name(base.turn())
                    ))
                    .strong(),
                );
                if self.learn.explain_req.is_some() {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(&self.learn.find_msg);
                    });
                } else if !self.learn.find_msg.is_empty() {
                    let col = if self.learn.find_ok == Some(true) {
                        theme::accent()
                    } else {
                        Color32::from_rgb(230, 120, 90)
                    };
                    ui.label(RichText::new(&self.learn.find_msg).strong().color(col));
                }
                if self.learn.find_ok == Some(true) && !s.after.is_empty() {
                    theme::coach_bubble(ui, theme::accent(), |ui| {
                        let _ = notation_text(ui, &s.after, &base, "");
                    });
                }
                ui.horizontal(|ui| {
                    if self.learn.user_move.is_some() && ui.button("↺ Coba lagi").clicked() {
                        self.learn.reset_step();
                    }
                    if self.learn.find_ok.is_none() && ui.button("Tunjukkan jawaban").clicked() {
                        self.learn.find_ok = Some(false);
                        self.learn.user_move = Some(String::new());
                        if let Some(a) = s.answers.first() {
                            if let Some(m) = features::uci_to_move(&base, a) {
                                let san = shakmaty::san::San::from_move(&base, &m).to_string();
                                self.learn.find_msg = format!(
                                    "Jawaban: {} — {}",
                                    explain::numbered(&base, &san),
                                    explain::describe_move(&base, &m).join("; ")
                                );
                            }
                        }
                    }
                });
            }
            "compare" => {
                let ms = s.move_list();
                let lbl: Vec<String> = ms
                    .iter()
                    .filter_map(|u| {
                        features::uci_to_move(&base, u)
                            .map(|m| shakmaty::san::San::from_move(&base, &m).to_string())
                    })
                    .collect();
                ui.label(
                    RichText::new(format!(
                        "Panah hijau = {} · panah biru = {}",
                        lbl.first().cloned().unwrap_or_default(),
                        lbl.get(1).cloned().unwrap_or_default()
                    ))
                    .small(),
                );
                let busy = self.learn.explain_req.is_some();
                if ui
                    .add_enabled(
                        !busy,
                        egui::Button::new("💡 Bandingkan dengan engine (variasi ±5 langkah)"),
                    )
                    .clicked()
                {
                    let depth = self.settings.live_depth.max(16);
                    let id = self.engine.explain(
                        &features::fen_of(&base),
                        ms.clone(),
                        depth,
                        base.turn(),
                    );
                    self.learn.explain_req = Some((
                        id,
                        base.clone(),
                        self.settings.explain_plies.clamp(2, 20) as usize,
                        false,
                    ));
                    self.learn.coach = None;
                }
                if busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Engine menghitung kedua variasi…");
                    });
                }
            }
            "play" => {
                if !s.goal.is_empty() {
                    ui.label(RichText::new(format!("Tujuan: {}", s.goal)).strong());
                }
                if theme::primary_button(ui, "♟ Mainkan melawan Stockfish", 0.0).clicked() {
                    let goal = if s.goal.is_empty() {
                        lesson.title.clone()
                    } else {
                        s.goal.clone()
                    };
                    self.play_from_position(base.clone(), base.turn(), &goal, 20);
                }
                ui.label(RichText::new("Stockfish bermain penuh (level 20) agar kamu belajar teknik melawan pertahanan terbaik.").small().color(theme::dim()));
            }
            _ => {}
        }
        if self.learn.coach.is_some() {
            ui.add_space(6.0);
            if let Some(p) = self.learn.preview.as_mut() {
                if let crate::coach::PreviewNav::Close = p.nav(ui) {
                    self.learn.preview = None;
                }
            }
            let active = self.learn.preview.as_ref().and_then(|p| {
                p.active("a")
                    .map(|i| (0u8, i))
                    .or_else(|| p.active("b").map(|i| (1u8, i)))
            });
            let mut click = None;
            if let Some(v) = &self.learn.coach {
                click = show_coach(ui, v, base.turn(), active);
            }
            if let (Some((w, i)), Some(v)) = (click, &self.learn.coach) {
                let line = crate::ui_board::coach_line(v, w);
                self.learn.preview = Some(crate::coach::LinePreview::from_ucis(
                    if w == 0 { "a" } else { "b" },
                    &base,
                    line,
                    i,
                ));
            }
        }
        if !lesson.sources.is_empty() {
            egui::CollapsingHeader::new(RichText::new("Sumber").small())
                .id_salt("lesson_src")
                .default_open(false)
                .show(ui, |ui| {
                    for s in &lesson.sources {
                        ui.hyperlink(s);
                    }
                });
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if ui
                .add_enabled(si > 0 || self.learn.chunk > 0, egui::Button::new("◀ Sebelumnya"))
                .clicked()
            {
                if self.learn.chunk > 0 {
                    self.learn.chunk -= 1;
                } else {
                    self.learn.step = si - 1;
                    self.learn.reset_step();
                }
            }
            let more_text = crate::tur::chunks(&s.text).len() > self.learn.chunk + 1;
            if more_text {
                if theme::primary_button(ui, "Lanjut penjelasan ▶", 200.0).clicked() {
                    self.learn.chunk += 1;
                    self.learn.text_pin = false;
                    self.learn.text_hl.clear();
                    self.learn.text_arrow = None;
                }
            } else if si + 1 < n {
                if theme::primary_button(ui, "Lanjut ▶", 160.0).clicked() {
                    self.learn.step = si + 1;
                    self.learn.reset_step();
                }
            } else if theme::primary_button(ui, "Selesai ✔", 160.0).clicked() {
                let key = format!("{}/{}", cont.courses[ci].id, lesson.id);
                if let Some(db) = &self.db {
                    db.mark_lesson(&key);
                }
                self.gain(20, "pelajaran tuntas", &format!("lesson:{}", key));
                self.learn.done_loaded = false;
                self.progress.dirty = true;
                // ke pelajaran berikutnya bila ada
                let next = li + 1;
                if cont
                    .courses
                    .get(ci)
                    .map(|c| next < c.lessons.len())
                    .unwrap_or(false)
                {
                    self.learn.lesson = Some(next);
                } else {
                    self.learn.lesson = None;
                }
                self.learn.step = 0;
                self.learn.reset_step();
            }
        });
    }
}


/// Arti sebuah kata di teks pelajaran: petak ("c5") atau langkah ("6.cxd4", "...O-O", "Bxh7+").
/// Mengembalikan (petak yang disorot, panah) relatif terhadap posisi `pos`.
pub fn notation_target(word: &str, pos: &Chess) -> Option<(Vec<Square>, Option<(Square, Square)>)> {
    let w = word.trim_matches(|c: char| ",.;:()!?\"'«»“”‘’[]".contains(c));
    // buang nomor langkah: "6.", "6...", "6…"
    let core = w
        .trim_start_matches(|c: char| c.is_ascii_digit())
        .trim_start_matches('.')
        .trim_start_matches('.')
        .trim_start_matches('.')
        .trim_start_matches('…');
    if core.is_empty() {
        return None;
    }
    // "g4-g5", "b5-b4": rencana pion dari → ke
    if let Some((a, b)) = core.split_once('-') {
        if a != "O" {
            let x = a.get(a.len().saturating_sub(2)..).and_then(|t| t.parse::<Square>().ok());
            let y = b.get(..2).and_then(|t| t.parse::<Square>().ok());
            if let (Some(x), Some(y)) = (x, y) {
                return Some((vec![y], Some((x, y))));
            }
        }
    }
    // petak tunggal
    if core.len() == 2 {
        if let Ok(sq) = core.parse::<Square>() {
            return Some((vec![sq], None));
        }
    }
    let san_txt = core.trim_end_matches(['+', '#', '!', '?']);
    if san_txt.len() < 2 || san_txt.chars().all(|c| c.is_ascii_lowercase()) && san_txt.len() > 2 {
        return None;
    }
    let san: shakmaty::san::San = san_txt.parse().ok()?;
    // langkah yang sah di posisi ini → panah
    if let Ok(m) = san.to_move(pos) {
        let (f, t) = board::move_squares(&m);
        return Some((vec![t], Some((f, t))));
    }
    // langkah dari masa lalu/masa depan → sorot petak tujuannya saja
    match san {
        shakmaty::san::San::Normal { to, .. } => Some((vec![to], None)),
        shakmaty::san::San::Castle(side) => {
            let back = if pos.turn() == Color::White { shakmaty::Rank::First } else { shakmaty::Rank::Eighth };
            let file = if side == shakmaty::CastlingSide::KingSide { shakmaty::File::G } else { shakmaty::File::C };
            Some((vec![Square::from_coords(file, back)], None))
        }
        _ => None,
    }
}

/// Tampilkan teks pelajaran dengan notasi yang bisa diarahkan/diklik: petak dan langkah disorot
/// di papan. Mengembalikan sorotan (hover) dan apakah sebuah notasi diklik.
pub fn notation_text(ui: &mut egui::Ui, text: &str, pos: &Chess, active: &str) -> (Option<(String, Vec<Square>, Option<(Square, Square)>)>, bool) {
    let p = theme::pal();
    let mut hover = None;
    let mut clicked = false;
    for (pi, para) in text.split('\n').enumerate() {
        if pi > 0 {
            ui.add_space(4.0);
        }
        if para.trim().is_empty() {
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
            // "d5/e5" → dua notasi dipisah garis miring
            let words: Vec<String> = para
                .split(' ')
                .flat_map(|w| {
                    let parts: Vec<&str> = w.split('/').collect();
                    if parts.len() > 1 && parts.iter().all(|x| notation_target(x, pos).is_some()) {
                        let mut v = Vec::new();
                        for (i, x) in parts.iter().enumerate() {
                            if i > 0 {
                                v.push("/".to_string());
                            }
                            v.push(x.to_string());
                        }
                        v
                    } else {
                        vec![w.to_string()]
                    }
                })
                .collect();
            for word in words.iter().map(|w| w.as_str()) {
                if word.is_empty() {
                    continue;
                }
                match notation_target(word, pos) {
                    Some((sqs, arrow)) => {
                        let on = active == word;
                        let rt = RichText::new(word)
                            .color(if on { p.on_accent } else { p.accent_hi })
                            .background_color(if on { p.accent } else { p.accent_soft })
                            .strong();
                        let r = ui
                            .add(egui::Label::new(rt).sense(egui::Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if r.hovered() {
                            hover = Some((word.to_string(), sqs.clone(), arrow));
                        }
                        if r.clicked() {
                            hover = Some((word.to_string(), sqs, arrow));
                            clicked = true;
                        }
                    }
                    None => {
                        ui.label(word);
                    }
                }
            }
        });
    }
    (hover, clicked)
}
