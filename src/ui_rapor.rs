//! Halaman Rapor: menggabungkan Progres dan Statistik.
//! Ringkasan = perkiraan rating, simpulan, pembukaanmu, penilaian per fase terhadap kurikulum
//! rentang rating, dan arah belajar. Tab lain memakai isi Progres/Statistik yang sudah ada.

use eframe::egui::{self, RichText};

use crate::app::{App, Tab};
use crate::mascot::{Mood, Who};
use crate::rapor::{self, Report, Status};
use crate::theme;

#[derive(Default)]
pub struct RaporState {
    /// 0 Ringkasan · 1 Rencana · 2 Kesalahan · 3 Perkembangan
    pub view: u8,
    pub report: Option<Report>,
    /// (jumlah partai, belum direview) saat rapor dihitung
    key: (usize, usize),
}

impl App {
    /// Buka pelajaran "kursus/pelajaran" di Belajar.
    pub fn open_lesson(&mut self, key: &str) {
        let cont = crate::content::content();
        let mut parts = key.splitn(2, '/');
        let (c, l) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
        if let Some(ci) = cont.courses.iter().position(|x| x.id == c) {
            self.learn.course = Some(ci);
            self.learn.lesson = cont.courses[ci].lessons.iter().position(|x| x.id == l);
            self.learn.step = 0;
        }
        self.learn.section = crate::ui_learn::Section::Courses;
        self.tab = Tab::Learn;
    }

    fn refresh_rapor(&mut self) {
        let Some(db) = self.db.as_ref() else { return };
        let key = (db.game_count(), db.unreviewed_ids().len());
        if self.rapor.report.is_some() && self.rapor.key == key {
            return;
        }
        let ms = rapor::collect(db, 20);
        self.rapor.report = Some(rapor::build(&ms));
        self.rapor.key = key;
    }

    pub fn ui_rapor(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(theme::page_frame()).show(ctx, |ui| {
            let mut view = self.rapor.view;
            theme::page_header(
                ui,
                "Rapor belajar",
                "Dari partai yang sudah direview: seberapa kuat tiap fase permainanmu, dan apa yang perlu dilatih berikutnya.",
                |ui| {
                    theme::seg_w(
                        ui,
                        &mut view,
                        &[(0u8, "Ringkasan"), (1u8, "Rencana"), (2u8, "Kesalahan"), (3u8, "Perkembangan")],
                        460.0,
                    );
                },
            );
            self.rapor.view = view;
            match view {
                1 => self.progress_view(ui, 0),
                2 => self.stats_body(ui),
                3 => self.progress_view(ui, 1),
                _ => {
                    self.refresh_rapor();
                    self.rapor_summary(ui);
                }
            }
        });
    }

    fn rapor_summary(&mut self, ui: &mut egui::Ui) {
        let p = theme::pal();
        let Some(r) = self.rapor.report.clone() else { return };
        let unreviewed = self.rapor.key.1;
        if r.games == 0 {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                crate::mascot::show(ui, Who::Bidu, Mood::Berpikir, 120.0);
                ui.label(theme::h2("Rapor butuh partai yang sudah direview"));
                ui.label(theme::sub(if unreviewed > 0 {
                    format!("Ada {} partai di arsip yang belum direview. Review dulu agar kesalahannya terbaca.", unreviewed)
                } else {
                    "Mainkan partai di Main (otomatis masuk arsip) atau impor PGN di Arsip, lalu review.".to_string()
                }));
                ui.add_space(8.0);
                if unreviewed > 0 && theme::primary_button(ui, "Review semua partai", 240.0).clicked() {
                    let ids = self.db.as_ref().map(|d| d.unreviewed_ids()).unwrap_or_default();
                    self.start_review(ids);
                    self.tab = Tab::Archive;
                }
            });
            return;
        }
        let c = rapor::curriculum();
        let band = &c.bands[r.band.min(c.bands.len() - 1)];
        let gap = 14.0;
        let mut goto_lesson: Option<String> = None;
        let mut goto_family: Option<String> = None;
        let mut goto_tab: Option<(Tab, u8)> = None;

        // --- Baris 1: perkiraan rating · simpulan · pembukaanmu ---
        let row1 = 228.0;
        theme::columns_h(ui, &[0.9, 1.55, 1.15], gap, row1, |i, ui| match i {
            0 => {
                theme::fixed_section(ui, "Perkiraan rating", row1, |_| {}, |ui| {
                    ui.label(theme::number(format!("≈ {:.0}", (r.elo / 10.0).round() * 10.0), 34.0, p.text));
                    ui.label(theme::sub(format!(
                        "rentang {:.0}–{:.0} · {} partai",
                        (r.elo - r.margin).max(100.0),
                        r.elo + r.margin,
                        r.games
                    )));
                    ui.add_space(2.0);
                    theme::pill(ui, &format!("{} · {}", band.label, band.class), p.accent);
                    ui.add_space(4.0);
                    // Tren perkiraan per partai
                    if r.per_game.len() >= 2 {
                        let pts: Vec<[f64; 2]> = r.per_game.iter().enumerate().map(|(i, (_, e))| [i as f64, *e]).collect();
                        egui_plot::Plot::new("rapor_trend")
                            .height(46.0)
                            .show_axes([false, false])
                            .show_grid(false)
                            .allow_drag(false)
                            .allow_zoom(false)
                            .allow_scroll(false)
                            .show_x(false)
                            .show(ui, |pu| {
                                pu.line(egui_plot::Line::new(egui_plot::PlotPoints::from(pts)).color(p.accent).width(2.0));
                            });
                    }
                    ui.label(theme::small(format!(
                        "Dari rata-rata kehilangan {:.0} centipawn dan {:.0}% blunder. Bukan rating resmi — satu partai saja kurang akurat.",
                        r.acpl, r.blunder_pct
                    )));
                });
            }
            1 => {
                theme::fixed_section(ui, "Simpulan", row1, |_| {}, |ui| {
                    ui.horizontal_top(|ui| {
                        let mood = if r.domains.iter().any(|d| d.status == Status::Perlu) { Mood::Berpikir } else { Mood::Bangga };
                        crate::mascot::show(ui, Who::Bidu, mood, 64.0);
                        let w = ui.available_width();
                        ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                            ui.spacing_mut().item_spacing.y = 6.0;
                            for (k, t) in r.conclusions.iter().take(4).enumerate() {
                                ui.add(egui::Label::new(
                                    RichText::new(format!("{}. {}", k + 1, t)).color(p.text),
                                ).wrap());
                            }
                        });
                    });
                });
            }
            _ => {
                theme::fixed_section(ui, "Pembukaanmu", row1, |_| {}, |ui| {
                    let w = ui.available_width();
                    let name_w = (w - 150.0).max(90.0);
                    ui.horizontal(|ui| {
                        theme::cell(ui, name_w, theme::caps("Pembukaan"));
                        theme::cell(ui, 34.0, theme::caps("Main"));
                        theme::cell(ui, 50.0, theme::caps("M-S-K"));
                        theme::cell(ui, 44.0, theme::caps("Skor"));
                    });
                    for o in r.openings.iter().take(6) {
                        let col = if o.games < 2 {
                            p.dim
                        } else if o.score_pct() >= 55.0 {
                            p.accent
                        } else if o.score_pct() >= 35.0 {
                            p.warn
                        } else {
                            p.danger
                        };
                        let resp = ui
                            .horizontal(|ui| {
                                let side = if o.white { "♔" } else { "♚" };
                                theme::cell(ui, name_w, format!("{} {}", side, o.name)).on_hover_text(format!(
                                    "{} sebagai {}{}",
                                    o.name,
                                    if o.white { "Putih" } else { "Hitam" },
                                    o.acc.map(|a| format!(" · akurasi pembukaan {:.0}%", a)).unwrap_or_default()
                                ));
                                theme::cell(ui, 34.0, format!("{}", o.games));
                                theme::cell(ui, 50.0, format!("{}-{}-{}", o.w, o.d, o.l));
                                theme::cell(ui, 44.0, RichText::new(format!("{:.0}%", o.score_pct())).color(col));
                            })
                            .response
                            .interact(egui::Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if resp.clicked() {
                            goto_family = Some(o.name.clone());
                        }
                    }
                    ui.label(theme::small("♔ sebagai Putih · ♚ sebagai Hitam. Klik untuk mempelajari pembukaannya."));
                });
            }
        });
        ui.add_space(gap);

        // --- Baris 2: penilaian per fase ---
        ui.label(theme::caps(format!("Penilaian per fase · target rentang {} ({}–{})", band.label, band.min, band.max)));
        ui.add_space(4.0);
        let n = r.domains.len().max(1);
        let weights = vec![1.0; n];
        let doms = r.domains.clone();
        let row2 = 206.0;
        theme::columns_h(ui, &weights, 10.0, row2 + 26.0, |i, ui| {
            let d = &doms[i];
            let who = Who::from_key(d.mentor);
            let col = match d.status {
                Status::Kuat => p.accent,
                Status::Cukup => p.warn,
                Status::Perlu => p.danger,
                Status::Kurang => p.dim,
            };
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_height(row2);
                ui.horizontal(|ui| {
                    crate::mascot::show(ui, who, if d.status == Status::Perlu { Mood::Cemas } else if d.status == Status::Kuat { Mood::Bangga } else { Mood::Senang }, 34.0)
                        .on_hover_text(format!("{} · {}", who.name(), who.role()));
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(theme::h3(d.title));
                        ui.label(theme::small(format!("{} · target {}", d.value_text, d.target_text)));
                    });
                });
                ui.add_space(4.0);
                // bar dengan penanda target (50 = tepat target)
                let w = ui.available_width();
                let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 8.0), egui::Sense::hover());
                ui.painter().rect_filled(rect, 4.0, p.sunken);
                let mut f = rect;
                f.set_width(rect.width() * (d.score as f32 / 100.0).clamp(0.02, 1.0));
                ui.painter().rect_filled(f, 4.0, col);
                let tx = rect.left() + rect.width() * 0.5;
                ui.painter().line_segment([egui::pos2(tx, rect.top() - 3.0), egui::pos2(tx, rect.bottom() + 3.0)], egui::Stroke::new(2.0_f32, p.text));
                ui.add_space(4.0);
                theme::pill(ui, d.status.label(), col);
                ui.add_space(2.0);
                ui.label(theme::small(&d.evidence));
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    if let Some(l) = d.lessons.first() {
                        if ui.button("Latih →").on_hover_text(&d.topic).clicked() {
                            goto_lesson = Some(l.clone());
                        }
                    } else if d.key == "opening" {
                        if ui.button("Belajar pembukaan →").on_hover_text(&d.topic).clicked() {
                            goto_tab = Some((Tab::Learn, 0));
                        }
                    } else if ui.button("Lihat kesalahan →").clicked() {
                        goto_tab = Some((Tab::Report, 2));
                    }
                });
            });
        });
        ui.add_space(gap);

        // --- Baris 3: arah belajar ---
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(theme::caps("Fokus rentang ini"));
                ui.add_space(8.0);
                ui.label(RichText::new(&band.focus).color(p.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::primary_button(ui, "Lihat rencana minggu ini", 220.0).clicked() {
                        goto_tab = Some((Tab::Report, 1));
                    }
                });
            });
        });

        if let Some(l) = goto_lesson {
            self.open_lesson(&l);
        }
        if let Some(f) = goto_family {
            self.learn.open_family(&f);
            self.tab = Tab::Learn;
        }
        if let Some((t, v)) = goto_tab {
            if t == Tab::Report {
                self.rapor.view = v;
            } else {
                self.learn.section = crate::ui_learn::Section::Openings;
                self.tab = t;
            }
        }
    }
}
