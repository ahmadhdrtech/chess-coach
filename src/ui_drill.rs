//! Tab Drill: posisi kesalahanmu sendiri dijadikan latihan (spaced repetition).
//! Benar = langkahmu hampir sebaik langkah terbaik engine (selisih peluang menang kecil).

use eframe::egui::{self, Color32, RichText};
use shakmaty::{Chess, Color, Position, Square};

use crate::analysis::{win_pct, Category, ALL_CATEGORIES};
use crate::app::App;
use crate::board::{self, BoardEvent, BoardView, Movable};
use crate::db::MistakeRow;
use crate::engine::PvLine;
use crate::features;
use crate::ui_stats::category_color;

#[derive(Default)]
pub struct DrillState {
    pub dirty: bool,
    pub loaded: bool,
    pub category: Option<Category>,
    pub queue: Vec<MistakeRow>,
    pub current: Option<MistakeRow>,
    pub pos: Option<Chess>,
    pub selected: Option<Square>,
    /// Langkah pemain yang sedang dinilai / terakhir (uci, san)
    pub user_move: Option<(String, String)>,
    pub after: Option<Chess>,
    pub check_req: Option<u64>,
    /// Selesai: (benar?, pesan)
    pub result: Option<(bool, String)>,
    pub show_hint: bool,
    pub specific: bool,
    pub session_ok: u32,
    pub session_total: u32,
    pub coach: crate::coach::CoachSession,
    /// Pratinjau variasi jawaban di papan (setelah selesai)
    pub preview: Option<crate::coach::LinePreview>,
    pub recorded: bool,
    pub needs_start: bool,
}

impl DrillState {
    pub fn load_specific(&mut self, m: MistakeRow) {
        self.specific = true;
        self.queue = vec![m];
        self.next();
    }

    fn next(&mut self) {
        self.current = None;
        self.pos = None;
        self.selected = None;
        self.user_move = None;
        self.after = None;
        self.check_req = None;
        self.result = None;
        self.show_hint = false;
        self.recorded = false;
        self.coach.clear();
        if !self.queue.is_empty() {
            let m = self.queue.remove(0);
            self.pos = features::pos_from_fen(&m.fen);
            self.current = Some(m);
            self.needs_start = true;
        }
    }

    /// Selesaikan drill: return (move_id, berhasil) sekali saja untuk dicatat.
    fn finish(&mut self, ok: bool, msg: String) -> Option<(i64, bool)> {
        self.result = Some((ok, msg));
        if self.recorded {
            return None;
        }
        self.recorded = true;
        // Dihitung "berhasil" hanya bila tanpa salah dan tanpa membuka petunjuk buah/jawaban
        let success = ok && self.coach.attempts == 0 && self.coach.stage <= 2;
        self.session_total += 1;
        if success {
            self.session_ok += 1;
        }
        self.current.as_ref().map(|m| (m.id, success))
    }

    /// Tidak dipakai lagi (penilaian lewat sesi pelatih); dipertahankan untuk antarmuka App.
    pub fn on_check(
        &mut self,
        _id: u64,
        _lines: Vec<PvLine>,
        _threshold: f64,
    ) -> Option<(i64, bool)> {
        None
    }

    /// Dipanggil setelah pelatih menerima balasan lawan atas langkah pemain.
    /// Bila langkahnya ternyata hampir sama baik dengan langkah terbaik → dianggap benar.
    pub fn after_coach(&mut self, threshold: f64) -> Option<(i64, bool)> {
        if self.coach.wrong.is_none() || self.result.is_some() {
            return None;
        }
        let pos = self.pos.clone()?;
        let mover = pos.turn();
        let m = self.current.clone()?;
        let reply = self.coach.last_reply.clone()?;
        let wp_user = win_pct(reply.score, mover);
        let wp_best = self
            .coach
            .best
            .as_ref()
            .filter(|b| b.depth > 0)
            .map(|b| win_pct(b.score, mover))
            .unwrap_or(m.wp_before);
        if wp_best - wp_user < threshold.max(3.0) {
            let (_, san) = self.user_move.clone().unwrap_or_default();
            self.coach.wrong = None;
            self.coach.attempts = self.coach.attempts.saturating_sub(1);
            return self.finish(
                true,
                format!(
                    "{} juga bagus — engine menilainya hampir sama kuat dengan langkah terbaik.",
                    san
                ),
            );
        }
        None
    }
}

impl App {
    fn reload_drills(&mut self) {
        let Some(db) = &self.db else { return };
        let rows = db.due_drills(self.drill.category, 50);
        self.drill.queue = rows.into_iter().map(|r| r.0).collect();
        self.drill.loaded = true;
        self.drill.dirty = false;
        self.drill.specific = false;
        self.drill.next();
    }

    pub fn ui_drill(&mut self, ctx: &egui::Context) {
        if self.drill.result.is_none() {
            self.drill.preview = None;
        }
        if let Some(p) = self.drill.preview.as_mut() {
            if let crate::coach::PreviewNav::Close = p.keys(ctx) {
                self.drill.preview = None;
            }
        }
        if (!self.drill.loaded || self.drill.dirty) && !self.drill.specific {
            self.reload_drills();
        }
        // Siapkan pelatih untuk posisi baru (langkah terbaik engine + rencana lawan)
        if self.drill.needs_start {
            self.drill.needs_start = false;
            if let Some(pos) = self.drill.pos.clone() {
                let plies = self.settings.explain_plies.clamp(2, 20) as usize;
                let depth = self.settings.live_depth.max(14);
                App::coach_start(
                    &mut self.engine,
                    &mut self.drill.coach,
                    &pos,
                    None,
                    plies,
                    depth,
                );
            }
        }
        egui::SidePanel::right("drill_side")
            .exact_width(crate::theme::side_width(ctx))
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().fill(crate::theme::panel()).stroke(egui::Stroke::new(1.0_f32, crate::theme::pal().border)))
            .show(ctx, |ui| {
                crate::theme::panel_header_sub(ui, "Latihan kesalahanku", "Posisi dari partaimu sendiri — dihitung berhasil hanya tanpa bantuan");
                egui::ScrollArea::vertical()
                    .id_salt("drill_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin { left: 16, right: 16, top: 0, bottom: 12 })
                            .show(ui, |ui| self.drill_panel(ui));
                    });
            });
        egui::CentralPanel::default().show(ctx, |ui| {
            let Some(pos) = self.drill.pos.clone() else {
                ui.vertical_centered(|ui| {
                    ui.add_space(50.0);
                    ui.heading("Tidak ada drill yang jatuh tempo 🎉");
                    ui.label("Drill dibuat otomatis dari kesalahan & blunder di partai yang kamu review.");
                    ui.label("Posisi yang kamu jawab benar akan muncul lagi 3, 7, 14, lalu 30 hari kemudian.");
                });
                return;
            };
            let d = &self.drill;
            // Setelah langkah salah: tampilkan posisi setelah langkahmu + balasan lawan
            let showing_wrong = d.coach.wrong.is_some() || d.coach.wrong_req.is_some();
            let show_pos = if showing_wrong || d.result.is_some() { d.after.clone().unwrap_or(pos.clone()) } else { pos.clone() };
            let (mut arrows, marks) = if d.result.is_some() {
                // Selesai: tampilkan variasi terbaik
                let mut c = crate::coach::CoachSession::default();
                c.pos = d.coach.pos.clone();
                c.best = d.coach.best.clone();
                c.stage = 4;
                c.explain_plies = d.coach.explain_plies;
                c.overlay()
            } else {
                d.coach.overlay()
            };
            if d.result.is_some() {
                // panah variasi terbaik relatif terhadap posisi awal → tampilkan posisi awal
                arrows.retain(|_| true);
            }
            // Pratinjau variasi hanya berlaku untuk posisi drill ini
            let preview = d.preview.as_ref().filter(|p| d.result.is_some() && features::fen_of(&p.start) == features::fen_of(&pos)).map(|p| p.position());
            if preview.is_some() {
                arrows.clear();
            }
            let board_pos = match &preview {
                Some((p, _, _)) => p.clone(),
                None if d.result.is_some() => pos.clone(),
                None => show_pos,
            };
            let interactive = d.user_move.is_none() && d.result.is_none() && !showing_wrong;
            let targets = match (interactive, d.selected) {
                (true, Some(s)) => board::legal_targets(&pos, s),
                _ => vec![],
            };
            let last = if let Some((_, l, _)) = &preview {
                *l
            } else if showing_wrong {
                d.user_move.as_ref().and_then(|(u, _)| features::uci_to_move(&pos, u)).map(|m| board::move_squares(&m))
            } else {
                None
            };
            let side = board::board_side(ui, 0.0, 30.0, 860.0);
            let view = BoardView {
                id: "drill",
                flipped: pos.turn() == Color::Black,
                last_move: last,
                selected: d.selected,
                targets,
                arrows,
                marks: if preview.is_some() { vec![] } else { marks },
                movable: if interactive { Movable::Color(pos.turn()) } else { Movable::None },
                max_size: side,
                ..Default::default()
            };
            let pad = board::center_pad(ui, side, 0.0, 0.0);
            let evs = ui.horizontal(|ui| {
                ui.add_space(pad);
                view.show_pos(ui, &board_pos)
            })
            .inner;
            for ev in evs {
                match ev {
                    BoardEvent::Pick(sq) => self.drill.selected = Some(sq),
                    BoardEvent::Drop { from, to } => {
                        self.drill.selected = Some(from);
                        self.on_drill_click(to);
                    }
                    BoardEvent::Click(sq) if interactive => self.on_drill_click(sq),
                    _ => {}
                }
            }
        });
    }

    fn on_drill_click(&mut self, sq: Square) {
        let Some(pos) = self.drill.pos.clone() else {
            return;
        };
        if let Some(from) = self.drill.selected {
            if let Some(m) = board::find_move(&pos, from, sq) {
                let uci = features::move_to_uci(&m);
                let san = shakmaty::san::San::from_move(&pos, &m).to_string();
                let mut after = pos.clone();
                after.play_unchecked(&m);
                self.drill.selected = None;
                self.drill.user_move = Some((uci.clone(), san.clone()));
                self.drill.after = Some(after.clone());
                let stored_best = self
                    .drill
                    .current
                    .as_ref()
                    .map(|c| c.best_uci.clone())
                    .unwrap_or_default();
                let engine_best = self
                    .drill
                    .coach
                    .best
                    .as_ref()
                    .and_then(|b| b.pv.first().cloned())
                    .unwrap_or_default();
                if uci == stored_best || uci == engine_best || after.is_checkmate() {
                    let r = self
                        .drill
                        .finish(true, format!("✔ Benar! {} adalah langkah terbaik.", san));
                    self.record_drill_result(r);
                } else {
                    let depth = self.settings.live_depth.max(14);
                    App::coach_wrong(&mut self.engine, &mut self.drill.coach, &pos, &m, depth);
                }
                return;
            }
        }
        let own = pos.board().color_at(sq) == Some(pos.turn());
        self.drill.selected = if own && self.drill.selected != Some(sq) {
            Some(sq)
        } else {
            None
        };
    }

    fn record_drill_result(&mut self, r: Option<(i64, bool)>) {
        if let Some((mid, ok)) = r {
            if let Some(db) = &self.db {
                let _ = db.record_drill(mid, ok);
            }
            self.stats.dirty = true;
            self.progress.dirty = true;
        }
    }

    fn drill_panel(&mut self, ui: &mut egui::Ui) {
        use crate::theme;
        let (total, due) = self.db.as_ref().map(|d| d.drill_counts()).unwrap_or((0, 0));
        ui.label(
            RichText::new(format!(
                "{} posisi tersimpan · {} jatuh tempo hari ini",
                total, due
            ))
            .color(theme::dim()),
        );
        if self.drill.session_total > 0 {
            ui.label(format!(
                "Sesi ini: {}/{} benar tanpa bantuan",
                self.drill.session_ok, self.drill.session_total
            ));
        }
        let mut reload = false;
        egui::ComboBox::from_id_salt("drill_cat")
            .width(300.0)
            .selected_text(
                self.drill
                    .category
                    .map(|c| c.label())
                    .unwrap_or("Semua kategori"),
            )
            .show_ui(ui, |ui| {
                if ui
                    .selectable_value(&mut self.drill.category, None, "Semua kategori")
                    .clicked()
                {
                    reload = true;
                }
                for c in ALL_CATEGORIES {
                    if ui
                        .selectable_value(&mut self.drill.category, Some(c), c.label())
                        .clicked()
                    {
                        reload = true;
                    }
                }
            });
        if reload {
            self.drill.specific = false;
            self.reload_drills();
        }
        ui.add_space(6.0);
        let Some(m) = self.drill.current.clone() else {
            return;
        };
        let turn = self
            .drill
            .pos
            .as_ref()
            .map(|p| p.turn())
            .unwrap_or(Color::White);
        ui.label(
            RichText::new(format!(
                "Giliran {} — temukan langkah terbaik",
                features::color_name(turn)
            ))
            .strong()
            .size(17.0),
        );
        ui.label(
            RichText::new(format!(
                "Dari partai melawan {} ({}), langkah {}{} — di partai kamu memainkan {} ({}).",
                if m.opponent.is_empty() {
                    "-"
                } else {
                    &m.opponent
                },
                m.date,
                m.move_number,
                if m.white { "." } else { "..." },
                m.san,
                m.class.label().to_lowercase()
            ))
            .color(theme::dim()),
        );
        if self.drill.coach.attempts > 0 && self.drill.result.is_none() {
            ui.label(
                RichText::new(format!("Percobaan ke-{}", self.drill.coach.attempts + 1)).small(),
            );
        }
        ui.add_space(6.0);

        // Selesai
        let mut preview_click: Option<(Chess, usize)> = None;
        if let Some(p) = self.drill.preview.as_mut() {
            if let crate::coach::PreviewNav::Close = p.nav(ui) {
                self.drill.preview = None;
            }
        }
        if let Some((ok, msg)) = self.drill.result.clone() {
            theme::coach_bubble(
                ui,
                if ok {
                    theme::accent()
                } else {
                    Color32::from_rgb(220, 90, 70)
                },
                |ui| {
                    ui.label(RichText::new(&msg).strong().size(15.5));
                    if let Some(pos) = &self.drill.coach.pos {
                        ui.add_space(4.0);
                        ui.label(RichText::new("Kenapa langkah ini bekerja (panah hijau = langkahmu, merah = lawan):").strong());
                        let active = self.drill.preview.as_ref().and_then(|p| p.active("hint"));
                        if let Some(i) = crate::coach::step_list(
                            ui,
                            &self.drill.coach.answer_steps,
                            pos.turn(),
                            active,
                            true,
                        ) {
                            preview_click = Some((pos.clone(), i));
                        }
                        crate::coach::step_list_hint(ui);
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!("Yang terjadi di partai ({}):", m.san)).strong(),
                    );
                    ui.label(&m.explanation);
                    ui.label(
                        RichText::new(format!(
                            "Jenis kesalahan: {} · {}",
                            m.category.label(),
                            m.phase.label()
                        ))
                        .small()
                        .color(category_color(m.category)),
                    );
                },
            );
        } else {
            let allow_reveal = true;
            let act = crate::coach::show_panel(ui, &self.drill.coach, allow_reveal);
            match act {
                crate::coach::HintAction::Next => {
                    if self.drill.coach.wrong.is_some() {
                        self.drill.coach.retry();
                        self.drill.user_move = None;
                        self.drill.after = None;
                    }
                    self.drill.coach.next_stage();
                    if self.drill.coach.stage >= 4 {
                        // Jawaban dibuka → drill dihitung belum berhasil
                        let pos = self.drill.pos.clone();
                        self.drill.coach.retry();
                        self.drill.user_move = None;
                        self.drill.after = pos;
                        let first = self
                            .drill
                            .coach
                            .answer_steps
                            .first()
                            .map(|s| s.label.clone())
                            .unwrap_or_else(|| m.best_san.clone());
                        let r = self.drill.finish(
                            false,
                            format!("Jawabannya {}. Posisi ini akan muncul lagi besok.", first),
                        );
                        self.record_drill_result(r);
                    }
                }
                crate::coach::HintAction::Retry => {
                    self.drill.coach.retry();
                    self.drill.user_move = None;
                    self.drill.after = None;
                }
                crate::coach::HintAction::Show(_) | crate::coach::HintAction::Close | crate::coach::HintAction::None => {}
            }
        }
        if let Some((start, i)) = preview_click {
            self.drill.preview = Some(crate::coach::LinePreview::new(
                "hint",
                &start,
                &self.drill.coach.answer_steps,
                i,
            ));
        }
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            if self.drill.result.is_some() && ui.button("↺ Ulangi posisi ini").clicked() {
                let keep = self.drill.current.clone();
                if let Some(k) = keep {
                    self.drill.queue.insert(0, k);
                    self.drill.next();
                    self.drill.recorded = true; // tidak dicatat dua kali
                }
            }
            let label = if self.drill.result.is_some() {
                "Berikutnya ⟶"
            } else {
                "Lewati ⟶"
            };
            if ui.button(label).clicked() {
                if self.drill.specific {
                    self.drill.specific = false;
                    self.reload_drills();
                } else {
                    if self.drill.result.is_none() {
                        if let Some(c) = self.drill.current.clone() {
                            self.drill.queue.push(c);
                        }
                    }
                    self.drill.next();
                }
            }
        });
        ui.label(
            RichText::new(format!("{} posisi lagi di antrean", self.drill.queue.len()))
                .weak()
                .small(),
        );
        ui.add_space(6.0);
        egui::CollapsingHeader::new(RichText::new("Cara kerja latihan ini").small()).default_open(false).show(ui, |ui| {
            ui.label(RichText::new("Salah langkah tidak langsung diberi jawaban: pelatih menunjukkan balasan lawan dan apa yang rusak di papan, lalu kamu coba lagi. Petunjuk dibuka bertahap (situasi → strategi → buah → jawaban). Drill dihitung berhasil hanya bila benar tanpa salah dan tanpa membuka petunjuk 3/4.").small());
        });
    }
}
