//! Tur bertahap di Belajar › Pembukaan › keluarga: mentor menjelaskan sepotong demi sepotong,
//! papan menyesuaikan (langkah dianimasikan, panah rencana, petak & kolom disorot).

use eframe::egui::{self, Color32, RichText};
use shakmaty::{san::San, Chess, Color, Position};

use crate::app::App;
use crate::board::{self, Arrow, BoardView, Movable};
use crate::content;
use crate::openings;
use crate::theme;
use crate::tur::{self, ArrowKind, TourStep};

const ANIM_MS: u64 = 750;

#[derive(Default)]
pub struct TourState {
    /// Keluarga yang turnya sedang dimuat
    pub family: String,
    pub steps: Vec<TourStep>,
    pub i: usize,
    /// Langkah animasi yang sudah ditampilkan & kapan terakhir maju
    pub shown: usize,
    pub last: Option<std::time::Instant>,
    /// Mode baca semua teks (tanpa tur)
    pub read: bool,
}

/// Jalur dasar keluarga: varian bernama terpendek yang cocok dengan pola keluarga.
pub fn family_line(f: &content::Family, fallback_name: &str) -> Vec<String> {
    let book = openings::book();
    let pats: Vec<&str> = if f.patterns.is_empty() { vec![fallback_name] } else { f.patterns.iter().map(|s| s.as_str()).collect() };
    pats.iter()
        .filter_map(|p| book.list.iter().filter(|o| o.name.starts_with(p)).min_by_key(|o| o.sans.len()))
        .min_by_key(|o| o.sans.len())
        .map(|o| o.ucis.clone())
        .unwrap_or_default()
}

fn arrow_color(k: ArrowKind) -> Color32 {
    match k {
        ArrowKind::White => Color32::from_rgba_unmultiplied(70, 140, 220, 190),
        ArrowKind::Black => Color32::from_rgba_unmultiplied(235, 150, 60, 190),
        ArrowKind::Alt => Color32::from_rgba_unmultiplied(220, 80, 70, 170),
    }
}

impl App {
    /// Tampilkan tur keluarga pembukaan (papan + panel). Mengembalikan false bila keluarga ini
    /// tidak punya teks penjelasan (pemanggil memakai tampilan biasa).
    pub fn learn_family_tour(&mut self, ctx: &egui::Context, fam_name: &str) -> bool {
        let Some(f) = content::content().family_for(fam_name).cloned() else { return false };
        if self.learn.tour.family != fam_name {
            let line = family_line(&f, fam_name);
            self.learn.tour = TourState { family: fam_name.to_string(), steps: tur::family_tour(&f, &line), read: self.learn.tour.read, ..Default::default() };
            self.learn.tour.last = Some(std::time::Instant::now());
        }
        if self.learn.tour.steps.is_empty() {
            return false;
        }
        let n = self.learn.tour.steps.len();
        let i = self.learn.tour.i.min(n - 1);
        let step = self.learn.tour.steps[i].clone();
        // Animasi langkah
        if self.learn.tour.shown < step.moves.len() {
            let due = self.learn.tour.last.map(|t| t.elapsed().as_millis() as u64 >= ANIM_MS).unwrap_or(true);
            if due {
                self.learn.tour.shown += 1;
                self.learn.tour.last = Some(std::time::Instant::now());
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
        let shown = self.learn.tour.shown.min(step.moves.len());
        let pos = step.position_at(shown);
        let done_anim = shown >= step.moves.len();
        let mut go: Option<usize> = None;
        let mut replay = false;
        let mut to_read = false;
        let mut back = false;
        if !crate::coach::typing(ctx) {
            ctx.input(|inp| {
                if inp.key_pressed(egui::Key::ArrowRight) && i + 1 < n {
                    go = Some(i + 1);
                }
                if inp.key_pressed(egui::Key::ArrowLeft) && i > 0 {
                    go = Some(i - 1);
                }
            });
        }

        egui::SidePanel::right("learn_tour_panel")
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
                let p = theme::pal();
                // Navigasi bawah (selalu terlihat)
                egui::TopBottomPanel::bottom("learn_tour_nav")
                    .show_separator_line(false)
                    .frame(egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 0, top: 8, bottom: 0 }))
                    .show_inside(ui, |ui| {
                        let w = (ui.available_width() - 12.0) / 3.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            if ui.add_enabled(i > 0, egui::Button::new(theme::medium("◀ Sebelumnya")).min_size(egui::vec2(w, 34.0))).clicked() {
                                go = Some(i - 1);
                            }
                            if ui
                                .add_enabled(!step.moves.is_empty(), egui::Button::new(theme::medium("↻ Putar ulang")).min_size(egui::vec2(w, 34.0)))
                                .on_hover_text("Ulangi animasi langkah di papan")
                                .clicked()
                            {
                                replay = true;
                            }
                            let label = if i + 1 < n { "Lanjut ▶" } else { "Selesai ✔" };
                            if ui.add(egui::Button::new(theme::bold(label).color(p.on_accent)).fill(p.accent).min_size(egui::vec2(w, 34.0))).clicked() {
                                if i + 1 < n {
                                    go = Some(i + 1);
                                } else {
                                    to_read = true;
                                }
                            }
                        });
                    });
                egui::CentralPanel::default().frame(egui::Frame::new()).show_inside(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("learn_tour_scroll").auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.horizontal(|ui| {
                            if ui.button("← Semua pembukaan").clicked() {
                                back = true;
                            }
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("📖 Baca semua").on_hover_text("Teks lengkap + daftar varian").clicked() {
                                    to_read = true;
                                }
                            });
                        });
                        ui.label(theme::h2(&f.title));
                        // Bagian & kemajuan
                        let heads: Vec<String> = {
                            let mut v: Vec<String> = Vec::new();
                            for s in &self.learn.tour.steps {
                                if !v.contains(&s.heading) {
                                    v.push(s.heading.clone());
                                }
                            }
                            v
                        };
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            for h in &heads {
                                let first = self.learn.tour.steps.iter().position(|s| &s.heading == h).unwrap_or(0);
                                if theme::chip(ui, h, *h == step.heading, None).clicked() {
                                    go = Some(first);
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            ui.label(theme::small(format!("Bagian {} dari {}", i + 1, n)));
                        });
                        let w = ui.available_width();
                        theme::progress(ui, (i + 1) as f32 / n as f32, w, step.who.color());
                        // Mentor menjelaskan
                        theme::card_frame()
                            .stroke(egui::Stroke::new(1.0_f32, step.who.color().gamma_multiply(0.6)))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal_top(|ui| {
                                    crate::mascot::show(ui, step.who, step.mood, 64.0).on_hover_text(format!("{} · {}", step.who.name(), step.who.role()));
                                    let w = ui.available_width();
                                    ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                                        ui.label(theme::caps(format!("{} · {}", step.who.name(), step.heading)).color(step.who.color()));
                                        let active = self.learn.text_token.clone();
                                        let (hover, clicked) = crate::ui_learn::notation_text(ui, &step.text, &pos, &active);
                                        match hover {
                                            Some((wd, sqs, arrow)) => {
                                                if clicked {
                                                    self.learn.text_pin = !(self.learn.text_pin && self.learn.text_token == wd);
                                                }
                                                if clicked || !self.learn.text_pin {
                                                    self.learn.text_token = wd;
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
                                    });
                                });
                            });
                        // Langkah yang dimainkan di papan
                        if !step.moves.is_empty() {
                            ui.label(theme::caps("Di papan"));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                                let mut q = step.start.clone();
                                for (k, m) in step.moves.iter().enumerate() {
                                    let san = San::from_move(&q, m).to_string();
                                    let label = if q.turn() == Color::White {
                                        format!("{}.{}", q.fullmoves(), san)
                                    } else if k == 0 {
                                        format!("{}…{}", q.fullmoves(), san)
                                    } else {
                                        san
                                    };
                                    let filler = step.fillers.contains(&k);
                                    let label = if filler { format!("({})", label) } else { label };
                                    if theme::chip(ui, &label, k + 1 == shown, None)
                                        .on_hover_text(if filler { "Ditambahkan agar urutannya sah — teks melewatkan langkah ini (dipilih langkah buku yang paling umum)." } else { "Klik untuk melihat posisi setelah langkah ini" })
                                        .clicked()
                                    {
                                        self.learn.tour.shown = k + 1;
                                        self.learn.tour.last = Some(std::time::Instant::now() + std::time::Duration::from_secs(3600));
                                    }
                                    q.play_unchecked(m);
                                }
                            });
                        }
                        // Legenda panah
                        if done_anim && !step.arrows.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                let mut leg = |ui: &mut egui::Ui, c: Color32, t: &str| {
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(18.0, 6.0), egui::Sense::hover());
                                    ui.painter().rect_filled(r, 3.0, c);
                                    ui.label(theme::small(t));
                                };
                                if step.arrows.iter().any(|a| a.2 == ArrowKind::White) {
                                    leg(ui, arrow_color(ArrowKind::White), "rencana Putih");
                                }
                                if step.arrows.iter().any(|a| a.2 == ArrowKind::Black) {
                                    leg(ui, arrow_color(ArrowKind::Black), "rencana Hitam");
                                }
                                if step.arrows.iter().any(|a| a.2 == ArrowKind::Alt) {
                                    leg(ui, arrow_color(ArrowKind::Alt), "yang TIDAK dipilih");
                                }
                            });
                        }
                        ui.label(theme::small("← → untuk berpindah bagian. Arahkan kursor ke notasi berwarna untuk menyorotnya di papan."));
                    });
                });
            });

        // Papan
        egui::CentralPanel::default().show(ctx, |ui| {
            let side = board::board_side(ui, 0.0, 30.0, 860.0);
            let mut arrows: Vec<Arrow> = Vec::new();
            if done_anim {
                for (a, b, k) in &step.arrows {
                    arrows.push(Arrow { from: *a, to: *b, color: arrow_color(*k), label: None });
                }
            }
            if let Some((a, b)) = self.learn.text_arrow {
                arrows.push(Arrow { from: a, to: b, color: Color32::from_rgba_unmultiplied(240, 180, 60, 210), label: None });
            }
            let mut marks: Vec<(shakmaty::Square, Color32)> = Vec::new();
            for fl in &step.files {
                for r in shakmaty::Rank::ALL {
                    marks.push((shakmaty::Square::from_coords(*fl, r), Color32::from_rgba_unmultiplied(100, 170, 230, 55)));
                }
            }
            for s in &step.marks {
                marks.push((*s, Color32::from_rgba_unmultiplied(240, 200, 70, 120)));
            }
            for s in &self.learn.text_hl {
                marks.push((*s, Color32::from_rgba_unmultiplied(240, 200, 70, 150)));
            }
            let last = if shown > 0 { step.moves.get(shown - 1).map(board::move_squares) } else { None };
            let view = BoardView {
                id: "learn_tour",
                flipped: self.learn.flipped,
                last_move: last,
                arrows,
                marks,
                movable: Movable::None,
                max_size: side,
                ..Default::default()
            };
            let pad = board::center_pad(ui, side, 0.0, 0.0);
            ui.horizontal(|ui| {
                ui.add_space(pad);
                view.show_pos(ui, &pos);
            });
            ui.horizontal(|ui| {
                ui.add_space(pad);
                if ui.button("⇅ Balik papan").clicked() {
                    self.learn.flipped = !self.learn.flipped;
                }
                ui.label(theme::small(format!("Giliran {} · {}", crate::features::color_name(pos.turn()), step.heading)));
            });
        });

        if let Some(k) = go {
            self.learn.tour.i = k;
            self.learn.tour.shown = 0;
            self.learn.tour.last = Some(std::time::Instant::now());
            self.learn.text_pin = false;
            self.learn.text_hl.clear();
            self.learn.text_arrow = None;
            self.learn.text_token.clear();
        }
        if replay {
            self.learn.tour.shown = 0;
            self.learn.tour.last = Some(std::time::Instant::now());
        }
        if to_read {
            self.learn.tour.read = true;
        }
        if back {
            self.learn.family = None;
        }
        let _: Option<Chess> = None;
        let _ = RichText::new("");
        true
    }
}
