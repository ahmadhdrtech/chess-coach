//! Tab Statistik: kategori kesalahan yang paling sering, fase, serangan vs pertahanan,
//! tren akurasi, daftar kesalahan terbesar, dan rekomendasi latihan.

use eframe::egui::{self, Color32, RichText};
use egui_plot::{Line, Plot, PlotPoints, Points};

use crate::analysis::{Category, Situation, ALL_CATEGORIES};
use crate::app::{class_color, hbar, App, Tab};
use crate::theme;
use crate::db::{CountRow, Filter, GameRow, MistakeRow, Summary};
use crate::features::Phase;

#[derive(Default)]
pub struct StatsState {
    pub dirty: bool,
    pub loaded: bool,
    pub filter: Filter,
    pub summary: Summary,
    pub by_category: Vec<CountRow>,
    pub by_phase: Vec<CountRow>,
    pub by_situation: Vec<CountRow>,
    pub by_piece: Vec<CountRow>,
    pub by_motif: Vec<CountRow>,
    pub show_basis: bool,
    pub cat_phase: Vec<(String, String, i64)>,
    pub trend: Vec<(i64, f64, i64)>,
    pub games: Vec<GameRow>,
    pub mistakes: Vec<MistakeRow>,
    pub mistake_filter: Option<Category>,
    /// 0 = Ringkasan, 1 = Kesalahan terbesar, 2 = Tren, 3 = Riwayat partai
    pub view: u8,
}

pub fn category_color(c: Category) -> Color32 {
    match c {
        Category::HangingPiece => Color32::from_rgb(220, 70, 60),
        Category::FailedDefense => Color32::from_rgb(235, 130, 40),
        Category::AllowedTactic => Color32::from_rgb(240, 175, 40),
        Category::AllowedMate => Color32::from_rgb(170, 40, 90),
        Category::MissedMate => Color32::from_rgb(60, 140, 220),
        Category::MissedTactic => Color32::from_rgb(70, 170, 200),
        Category::KingSafety => Color32::from_rgb(160, 90, 200),
        Category::Positional => Color32::from_rgb(120, 170, 90),
        Category::Endgame => Color32::from_rgb(150, 150, 150),
    }
}

impl App {
    fn reload_stats(&mut self) {
        let Some(db) = &self.db else { return };
        let s = &mut self.stats;
        s.summary = db.summary(&s.filter);
        s.by_category = db.counts_by("category", &s.filter);
        s.by_phase = db.counts_by("phase", &s.filter);
        s.by_situation = db.counts_by("situation", &s.filter);
        s.by_piece = db.counts_by("piece", &s.filter);
        s.by_motif = db
            .counts_by("motif", &s.filter)
            .into_iter()
            .filter(|r| !r.key.is_empty())
            .collect();
        s.cat_phase = db.category_by_phase(&s.filter);
        s.trend = db.trend(if s.filter.last_games > 0 {
            s.filter.last_games
        } else {
            100
        });
        s.games = db.games(200);
        s.mistakes = db.mistakes(s.mistake_filter, &s.filter, 40);
        s.loaded = true;
        s.dirty = false;
    }

    pub fn ui_stats(&mut self, ctx: &egui::Context) {
        if !self.stats.loaded || self.stats.dirty {
            self.reload_stats();
        }
        egui::CentralPanel::default()
            .frame(theme::page_frame())
            .show(ctx, |ui| self.stats_body(ui));
    }

    /// Isi statistik kesalahan tanpa kepala halaman (dipakai di Rapor › Kesalahan).
    pub fn stats_body(&mut self, ui: &mut egui::Ui) {
        if !self.stats.loaded || self.stats.dirty {
            self.reload_stats();
        }
        let mut changed = false;
        let mut view = self.stats.view;
        ui.horizontal(|ui| {
            ui.label(theme::caps("Kesalahan dari partai yang sudah direview"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("⟳").on_hover_text("Muat ulang").clicked() {
                    changed = true;
                }
                changed |= ui.checkbox(&mut self.stats.filter.serious_only, "Hanya kesalahan & blunder").changed();
                let mut n = self.stats.filter.last_games;
                if theme::seg_w(ui, &mut n, &[(0, "Semua"), (10, "10"), (25, "25"), (50, "50 partai")], 280.0) {
                    self.stats.filter.last_games = n;
                    changed = true;
                }
            });
        });
        ui.add_space(8.0);
        if changed {
            self.reload_stats();
        }
        let s = &self.stats;
        if s.summary.games == 0 {
            theme::empty_state(
                ui,
                "📊",
                "Belum ada data",
                "Mainkan partai di tab Main lalu review, atau impor PGN di Arsip.",
            );
            return;
        }
        // Tile ringkasan
        let mut tiles: Vec<(&str, String, Color32)> = vec![
            ("Partai", s.summary.games.to_string(), theme::text()),
            ("Akurasi rata-rata", format!("{:.1}%", s.summary.avg_accuracy), theme::accent()),
            ("Kesalahan / partai", format!("{:.1}", s.summary.errors as f64 / s.summary.games.max(1) as f64), theme::text()),
            ("Blunder", s.summary.blunders.to_string(), class_color(crate::analysis::MoveClass::Blunder)),
            ("Kesalahan", s.summary.mistakes.to_string(), class_color(crate::analysis::MoveClass::Mistake)),
            ("Kurang tepat", s.summary.inaccuracies.to_string(), class_color(crate::analysis::MoveClass::Inaccuracy)),
        ];
        if s.summary.time_pressure_errors > 0 {
            tiles.push(("Salah saat waktu mepet", s.summary.time_pressure_errors.to_string(), theme::warn()));
        }
        let gap = 12.0;
        let tw = (ui.available_width() - gap * (tiles.len() as f32 - 1.0)) / tiles.len() as f32;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for (l, v, c) in &tiles {
                theme::stat(ui, tw, l, v, "", *c);
            }
        });
        ui.add_space(12.0);
        theme::seg_w(
            ui,
            &mut view,
            &[(0u8, "Ringkasan"), (1u8, "Kesalahan terbesar"), (2u8, "Tren & fase"), (3u8, "Riwayat partai")],
            560.0,
        );
        self.stats.view = view;
        ui.add_space(12.0);
        match view {
            0 => self.stats_overview(ui),
            1 => self.stats_mistakes(ui),
            2 => self.stats_trend(ui),
            _ => self.stats_games(ui),
        }
    }

    fn stats_overview(&mut self, ui: &mut egui::Ui) {
        let gap = 14.0;
        let mut go_drill: Option<Category> = None;
        let s = &self.stats;
        theme::columns(ui, &[1.1, 1.0, 1.0], gap, |i, ui| match i {
            0 => {
                let impact = |r: &CountRow| r.count as f64 * r.avg_loss;
                let total_impact: f64 = s.by_category.iter().map(impact).sum();
                let top = s.by_category.iter().max_by(|a, b| impact(a).partial_cmp(&impact(b)).unwrap());
                theme::fill_section(
                    ui,
                    "Kelemahan utama kamu",
                    0.0,
                    |ui| {
                        ui.label(RichText::new("ℹ  dasar").size(12.0).color(theme::muted())).on_hover_ui(|ui| {
                            ui.set_max_width(420.0);
                            ui.label(theme::bold("Dasar pembagian kategori & motif"));
                            ui.label("• Kelas (Kurang tepat/Kesalahan/Blunder): seberapa besar peluang menang turun menurut engine.");
                            ui.label("• Kategori (9): kenapa terjadi — membiarkan mat, melewatkan mat, buah menggantung, gagal bertahan, mengizinkan taktik, keselamatan raja, melewatkan taktik, teknik endgame, posisional. Dikelompokkan menjadi Serangan, Pertahanan, dan Strategi (kebiasaan cek ancaman ala Dan Heisman).");
                            ui.label("• Motif (14): pola konkret di papan — garpu, paku, tusuk sate, serangan tersingkap, penjaga pergi, mat baris belakang, dll.");
                            ui.label(theme::small("Dideteksi otomatis dengan aturan + variasi engine; bisa meleset di posisi rumit."));
                        });
                    },
                    |ui| {
                        let Some(top) = top else { return };
                        let cat = Category::from_key(&top.key);
                        let pct = impact(top) * 100.0 / total_impact.max(1.0);
                        let phase = s
                            .cat_phase
                            .iter()
                            .filter(|(c, _, _)| *c == top.key)
                            .max_by_key(|(_, _, n)| *n)
                            .map(|(_, p, _)| Phase::from_key(p).label())
                            .unwrap_or("-");
                        let col = category_color(cat);
                        ui.label(theme::h2(cat.label()).color(col).size(20.0));
                        ui.label(theme::sub(format!("{:.0}% dari total kerugian · {} kali · paling sering di {}", pct, top.count, phase)));
                        ui.add_space(6.0);
                        theme::callout(ui, col, |ui| {
                            ui.label(cat.advice());
                        });
                        ui.add_space(8.0);
                        let (mut att, mut def, mut strat) = (0, 0, 0);
                        for r in &s.by_category {
                            match Category::from_key(&r.key).side() {
                                "Serangan" => att += r.count,
                                "Pertahanan" => def += r.count,
                                _ => strat += r.count,
                            }
                        }
                        let tw = (ui.available_width() - 16.0) / 3.0;
                        ui.horizontal(|ui| {
                            for (l, v) in [("Serangan", att), ("Pertahanan", def), ("Strategi", strat)] {
                                ui.vertical(|ui| {
                                    ui.set_width(tw);
                                    ui.label(theme::caps(l));
                                    ui.label(theme::number(v.to_string(), 20.0, theme::text()));
                                });
                            }
                        });
                        let verdict = if def > att * 2 {
                            "Fokus utama: PERTAHANAN — kamu lebih sering kalah karena tidak melihat ancaman lawan daripada karena melewatkan peluang."
                        } else if att > def * 2 {
                            "Fokus utama: SERANGAN — kamu sering melewatkan taktik/peluang yang tersedia."
                        } else {
                            "Kesalahan serangan dan pertahanan cukup berimbang — latih keduanya dengan cek skak–makan–ancaman di setiap langkah."
                        };
                        ui.add_space(4.0);
                        ui.label(theme::sub(verdict).italics());
                        ui.add_space(8.0);
                        if theme::secondary_button(ui, &format!("▶  Latih '{}' di Drill", cat.label()), 0.0).clicked() {
                            go_drill = Some(cat);
                        }
                    },
                );
            }
            1 => {
                theme::fill_section(ui, "Kategori kesalahan", 0.0, |_| {}, |ui| {
                    let max = s.by_category.iter().map(|r| r.count).max().unwrap_or(1) as f64;
                    for c in ALL_CATEGORIES {
                        let r = s.by_category.iter().find(|r| r.key == c.key());
                        let n = r.map(|r| r.count).unwrap_or(0);
                        if n == 0 {
                            continue;
                        }
                        let avg = r.map(|r| r.avg_loss).unwrap_or(0.0);
                        hbar(ui, c.label(), n as f64, max, category_color(c), &format!("{}  · −{:.0}%", n, avg)).on_hover_text(c.advice());
                    }
                    ui.add_space(10.0);
                    ui.label(theme::caps("Per situasi"));
                    let max = s.by_situation.iter().map(|r| r.count).max().unwrap_or(1) as f64;
                    for sit in [Situation::Attacking, Situation::Balanced, Situation::Defending] {
                        let n = s.by_situation.iter().find(|r| r.key == sit.key()).map(|r| r.count).unwrap_or(0);
                        hbar(ui, sit.label(), n as f64, max, theme::info(), &n.to_string());
                    }
                    ui.add_space(10.0);
                    ui.label(theme::caps("Per fase permainan"));
                    let max = s.by_phase.iter().map(|r| r.count).max().unwrap_or(1) as f64;
                    for ph in [Phase::Opening, Phase::Middlegame, Phase::Endgame] {
                        let n = s.by_phase.iter().find(|r| r.key == ph.key()).map(|r| r.count).unwrap_or(0);
                        hbar(ui, ph.label(), n as f64, max, Color32::from_rgb(150, 120, 200), &n.to_string());
                    }
                });
            }
            _ => {
                theme::fill_section(ui, "Motif / pola kesalahan", 0.0, |_| {}, |ui| {
                    if s.by_motif.is_empty() {
                        ui.label(theme::small("Belum ada data motif — review ulang partai lama (Arsip → Review ulang) untuk mengisinya."));
                    }
                    let max = s.by_motif.iter().map(|r| r.count).max().unwrap_or(1) as f64;
                    for r in &s.by_motif {
                        let (label, tactical) = crate::coach::Motif::from_key(&r.key).map(|m| (m.label(), m.tactical())).unwrap_or((r.key.as_str(), true));
                        let col = if tactical { Color32::from_rgb(220, 120, 80) } else { Color32::from_rgb(110, 160, 200) };
                        hbar(ui, label, r.count as f64, max, col, &r.count.to_string());
                    }
                    ui.add_space(10.0);
                    ui.label(theme::caps("Buah yang digerakkan saat salah"));
                    let max = s.by_piece.iter().map(|r| r.count).max().unwrap_or(1) as f64;
                    for r in &s.by_piece {
                        hbar(ui, &r.key, r.count as f64, max, Color32::from_rgb(180, 150, 90), &r.count.to_string());
                    }
                });
            }
        });
        if let Some(cat) = go_drill {
            self.drill.category = Some(cat);
            self.drill.dirty = true;
            self.learn.section = crate::ui_learn::Section::Drill;
            self.tab = Tab::Learn;
        }
    }

    fn stats_trend(&mut self, ui: &mut egui::Ui) {
        let s = &self.stats;
        theme::columns(ui, &[1.6, 1.0], 14.0, |i, ui| {
            if i == 0 {
                theme::fill_section(ui, "Tren akurasi per partai (kiri = lama, kanan = terbaru)", 0.0, |_| {}, |ui| {
                    if s.trend.len() < 2 {
                        theme::empty_state(ui, "📈", "Belum cukup partai", "Butuh minimal 2 partai yang direview.");
                        return;
                    }
                    let acc: PlotPoints = s.trend.iter().enumerate().map(|(i, t)| [i as f64 + 1.0, t.1]).collect();
                    let errs: PlotPoints = s.trend.iter().enumerate().map(|(i, t)| [i as f64 + 1.0, t.2 as f64 * 10.0]).collect();
                    let ma: PlotPoints = (0..s.trend.len())
                        .map(|i| {
                            let lo = i.saturating_sub(4);
                            let w = &s.trend[lo..=i];
                            [i as f64 + 1.0, w.iter().map(|t| t.1).sum::<f64>() / w.len() as f64]
                        })
                        .collect();
                    Plot::new("trend")
                        .height(ui.available_height() - 8.0)
                        .include_y(0.0)
                        .include_y(100.0)
                        .allow_drag(false)
                        .allow_zoom(false)
                        .allow_scroll(false)
                        .legend(egui_plot::Legend::default())
                        .show(ui, |pu| {
                            pu.line(Line::new(acc).name("Akurasi %").color(theme::info()));
                            pu.line(Line::new(ma).name("Rata-rata 5 partai").color(theme::accent()).width(2.5_f32));
                            pu.points(Points::new(errs).name("Kesalahan serius ×10").color(theme::danger()).radius(3.0_f32));
                        });
                });
            } else {
                theme::fill_section(ui, "Kategori × fase", 0.0, |_| {}, |ui| {
                    egui::Grid::new("catphase").striped(true).num_columns(4).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("");
                        for ph in [Phase::Opening, Phase::Middlegame, Phase::Endgame] {
                            ui.label(theme::caps(ph.label()));
                        }
                        ui.end_row();
                        for c in ALL_CATEGORIES {
                            let row: Vec<i64> = [Phase::Opening, Phase::Middlegame, Phase::Endgame]
                                .iter()
                                .map(|ph| s.cat_phase.iter().find(|(k, p, _)| *k == c.key() && *p == ph.key()).map(|x| x.2).unwrap_or(0))
                                .collect();
                            if row.iter().sum::<i64>() == 0 {
                                continue;
                            }
                            ui.label(RichText::new(c.label()).color(category_color(c)).size(13.0));
                            for n in row {
                                ui.label(if n > 0 { theme::bold(n.to_string()) } else { theme::small("·") });
                            }
                            ui.end_row();
                        }
                    });
                });
            }
        });
    }

    fn stats_mistakes(&mut self, ui: &mut egui::Ui) {
        let mut reload = false;
        let mut open_game: Option<i64> = None;
        let mut drill_one: Option<MistakeRow> = None;
        let filter_label = self.stats.mistake_filter.map(|c| c.label()).unwrap_or("Semua kategori");
        let mut filter = self.stats.mistake_filter;
        theme::fill_section(
            ui,
            "Kesalahan terbesar",
            0.0,
            |ui| {
                egui::ComboBox::from_id_salt("mist_filter").selected_text(filter_label).show_ui(ui, |ui| {
                    reload |= ui.selectable_value(&mut filter, None, "Semua kategori").clicked();
                    for c in ALL_CATEGORIES {
                        reload |= ui.selectable_value(&mut filter, Some(c), c.label()).clicked();
                    }
                });
            },
            |ui| {
                egui::Grid::new("mistakes").striped(true).num_columns(6).spacing([18.0, 6.0]).min_col_width(60.0).show(ui, |ui| {
                    for h in ["Langkah", "Terbaik", "Kategori", "Fase", "Lawan", ""] {
                        ui.label(theme::caps(h));
                    }
                    ui.end_row();
                    for m in &self.stats.mistakes {
                        ui.label(theme::bold(format!("{}{} {}  −{:.0}%", m.move_number, if m.white { "." } else { "…" }, m.san, m.loss)).color(class_color(m.class)))
                            .on_hover_text(&m.explanation);
                        ui.label(theme::bold(&m.best_san));
                        ui.label(RichText::new(m.category.label()).color(category_color(m.category)));
                        ui.label(theme::sub(m.phase.label()));
                        ui.label(theme::sub(format!("{} · {}", m.opponent, m.date)));
                        ui.horizontal(|ui| {
                            if ui.small_button("Buka").clicked() {
                                open_game = Some(m.game_id);
                            }
                            if ui.small_button("Latih").clicked() {
                                drill_one = Some(m.clone());
                            }
                        });
                        ui.end_row();
                    }
                });
            },
        );
        self.stats.mistake_filter = filter;
        if reload {
            self.reload_stats();
        }
        if let Some(id) = open_game {
            self.open_game(id, None);
        }
        if let Some(m) = drill_one {
            self.drill.load_specific(m);
            self.learn.section = crate::ui_learn::Section::Drill;
            self.tab = Tab::Learn;
        }
    }

    fn stats_games(&mut self, ui: &mut egui::Ui) {
        let mut open_game: Option<i64> = None;
        let mut delete: Option<i64> = None;
        theme::fill_section(ui, "Riwayat partai yang direview", 0.0, |_| {}, |ui| {
            egui::Grid::new("games").striped(true).num_columns(6).spacing([18.0, 6.0]).show(ui, |ui| {
                for h in ["Partai", "Hasil", "Akurasi", "B / K / KT", "Dianalisis", ""] {
                    ui.label(theme::caps(h));
                }
                ui.end_row();
                for g in &self.stats.games {
                    let side = match g.user_white {
                        Some(true) => " (Putih)",
                        Some(false) => " (Hitam)",
                        None => "",
                    };
                    ui.label(theme::medium(format!("{} – {}{}", g.white, g.black, side)));
                    ui.label(&g.result);
                    ui.label(theme::bold(format!("{:.1}%", g.accuracy)));
                    ui.label(format!("{} / {} / {}", g.blunders, g.mistakes, g.inaccuracies));
                    ui.label(theme::sub(&g.analysed_at));
                    ui.horizontal(|ui| {
                        if ui.small_button("Buka").clicked() {
                            open_game = Some(g.id);
                        }
                        if ui.small_button("🗑").on_hover_text("Hapus partai dari statistik").clicked() {
                            delete = Some(g.id);
                        }
                    });
                    ui.end_row();
                }
            });
        });
        if let Some(id) = delete {
            if let Some(db) = &self.db {
                let _ = db.delete_game(id);
            }
            self.reload_stats();
            self.drill.dirty = true;
        }
        if let Some(id) = open_game {
            self.open_game(id, None);
        }
    }
}

