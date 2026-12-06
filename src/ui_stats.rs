//! Tab Statistik: kategori kesalahan yang paling sering, fase, serangan vs pertahanan,
//! tren akurasi, daftar kesalahan terbesar, dan rekomendasi latihan.

use eframe::egui::{self, Color32, RichText};
use egui_plot::{Line, Plot, PlotPoints, Points};

use crate::analysis::{Category, Situation, ALL_CATEGORIES};
use crate::app::{class_color, hbar, App, Tab};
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
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("stats_scroll")
                .show(ui, |ui| {
                    self.stats_body(ui);
                });
        });
    }

    fn stats_body(&mut self, ui: &mut egui::Ui) {
        // Filter
        let mut changed = false;
        ui.horizontal(|ui| {
            ui.heading("Statistik Kesalahan");
            ui.add_space(20.0);
            ui.label("Periode:");
            for (n, l) in [
                (0, "Semua"),
                (10, "10 partai"),
                (25, "25 partai"),
                (50, "50 partai"),
            ] {
                if ui
                    .selectable_label(self.stats.filter.last_games == n, l)
                    .clicked()
                {
                    self.stats.filter.last_games = n;
                    changed = true;
                }
            }
            if ui
                .checkbox(
                    &mut self.stats.filter.serious_only,
                    "Hanya kesalahan & blunder",
                )
                .changed()
            {
                changed = true;
            }
            if ui.button("⟳").on_hover_text("Muat ulang").clicked() {
                changed = true;
            }
        });
        if changed {
            self.reload_stats();
        }
        let s = &self.stats;
        if s.summary.games == 0 {
            ui.add_space(30.0);
            ui.label("Belum ada data. Mainkan partai di tab Latihan lalu analisis, atau impor PGN di tab Analisis.");
            return;
        }

        // Ringkasan
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            stat_card(ui, "Partai", format!("{}", s.summary.games));
            stat_card(
                ui,
                "Akurasi rata-rata",
                format!("{:.1}%", s.summary.avg_accuracy),
            );
            stat_card(
                ui,
                "Kesalahan / partai",
                format!(
                    "{:.1}",
                    s.summary.errors as f64 / s.summary.games.max(1) as f64
                ),
            );
            stat_card(ui, "Blunder", format!("{}", s.summary.blunders));
            stat_card(ui, "Kesalahan", format!("{}", s.summary.mistakes));
            stat_card(ui, "Kurang tepat", format!("{}", s.summary.inaccuracies));
            if s.summary.time_pressure_errors > 0 {
                stat_card(
                    ui,
                    "Salah saat waktu mepet",
                    format!("{}", s.summary.time_pressure_errors),
                );
            }
        });

        egui::CollapsingHeader::new(RichText::new("📚 Dasar pembagian kategori & motif").strong())
            .id_salt("cat_basis")
            .default_open(false)
            .show(ui, |ui| {
                ui.label("Setiap kesalahan diberi tiga label yang saling melengkapi:");
                ui.label("• Kelas (Kurang tepat/Kesalahan/Blunder): SEBERAPA BESAR — turunnya peluang menang menurut engine (cara chess.com & Lichess).");
                ui.label("• Kategori (9): KENAPA terjadi, dilihat dari proses berpikir. Diperiksa berurutan: membiarkan mat → melewatkan mat → buah menggantung (langkahmu sendiri meninggalkan buah tak terjaga) → gagal bertahan (ancaman lawan SUDAH ada sebelum langkahmu) → mengizinkan taktik (balasan lawan menciptakan ancaman ganda) → keselamatan raja → melewatkan taktik/serangan → teknik endgame → posisional.");
                ui.label("  Pembagian ini mengikuti dua kebiasaan yang diajarkan pelatih amatir (mis. Dan Heisman, 'Is Your Move Safe?'): cek ancaman lawan sebelum melangkah (pertahanan) dan cek skak–makan–ancaman milikmu (serangan). Karena itu kategori dikelompokkan menjadi Serangan, Pertahanan, dan Strategi.");
                ui.label("• Motif (14): POLA KONKRET di papan — garpu, paku, tusuk sate, serangan tersingkap, penjaga pergi, buah tak terjaga, mat baris belakang, pola mat, promosi, serangan raja, perkembangan terlambat, struktur pion rusak, raja tertahan di tengah, buah pasif. Nama motif mengikuti tema taktik yang umum dipakai (seperti tema puzzle Lichess) dan 'seeds of tactical destruction' Heisman (buah lepas, baris belakang lemah, buah segaris).");
                ui.label(RichText::new("Semua label dideteksi otomatis dengan aturan + variasi engine, jadi bisa meleset di posisi rumit. Motif terisi untuk partai yang direview dengan versi ini.").small().italics());
            });
        // Insight utama
        ui.add_space(8.0);
        // Kelemahan utama = dampak terbesar (jumlah × rata-rata kerugian peluang menang)
        let impact = |r: &CountRow| r.count as f64 * r.avg_loss;
        let total_impact: f64 = s.by_category.iter().map(impact).sum();
        if let Some(top) = s
            .by_category
            .iter()
            .max_by(|a, b| impact(a).partial_cmp(&impact(b)).unwrap())
        {
            let cat = Category::from_key(&top.key);
            let pct = impact(top) * 100.0 / total_impact.max(1.0);
            // fase dominan untuk kategori ini
            let phase = s
                .cat_phase
                .iter()
                .filter(|(c, _, _)| *c == top.key)
                .max_by_key(|(_, _, n)| *n)
                .map(|(_, p, _)| Phase::from_key(p).label())
                .unwrap_or("-");
            egui::Frame::group(ui.style()).fill(ui.visuals().faint_bg_color).show(ui, |ui| {
                ui.label(RichText::new("Kelemahan utama kamu").strong().size(16.0));
                ui.label(RichText::new(format!("{} — {:.0}% dari total kerugian ({} kali), paling sering di fase {}.", cat.label(), pct, top.count, phase)).size(15.0).color(category_color(cat)));
                ui.label(cat.advice());
                // perbandingan serangan vs pertahanan
                let mut att = 0;
                let mut def = 0;
                let mut strat = 0;
                for r in &s.by_category {
                    match Category::from_key(&r.key).side() {
                        "Serangan" => att += r.count,
                        "Pertahanan" => def += r.count,
                        _ => strat += r.count,
                    }
                }
                ui.add_space(4.0);
                let verdict = if def > att * 2 {
                    "Fokus utama: PERTAHANAN — kamu lebih sering kalah karena tidak melihat ancaman lawan daripada karena melewatkan peluang."
                } else if att > def * 2 {
                    "Fokus utama: SERANGAN — kamu sering melewatkan taktik/peluang yang tersedia."
                } else {
                    "Kesalahan serangan dan pertahanan cukup berimbang — latih keduanya dengan C-C-T di setiap langkah."
                };
                ui.label(format!("Serangan: {} · Pertahanan: {} · Strategi: {}", att, def, strat));
                ui.label(RichText::new(verdict).italics());
                ui.horizontal(|ui| {
                    if ui.button(format!("▶ Latih posisi '{}' di Drill", cat.label())).clicked() {
                        self.drill.category = Some(cat);
                        self.drill.dirty = true;
                        self.learn.section = crate::ui_learn::Section::Drill;
                        self.tab = Tab::Learn;
                    }
                });
            });
        }

        let s = &self.stats;
        ui.add_space(8.0);
        ui.columns(2, |cols| {
            let ui = &mut cols[0];
            ui.label(RichText::new("Kategori kesalahan").strong().size(15.0));
            let max = s.by_category.iter().map(|r| r.count).max().unwrap_or(1) as f64;
            for c in ALL_CATEGORIES {
                let r = s.by_category.iter().find(|r| r.key == c.key());
                let n = r.map(|r| r.count).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let avg = r.map(|r| r.avg_loss).unwrap_or(0.0);
                hbar(ui, c.label(), n as f64, max, category_color(c), &format!("{}  (rata-rata −{:.0}%)", n, avg))
                    .on_hover_text(c.advice());
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Per situasi").strong().size(15.0));
            let max = s.by_situation.iter().map(|r| r.count).max().unwrap_or(1) as f64;
            for sit in [Situation::Attacking, Situation::Balanced, Situation::Defending] {
                let n = s.by_situation.iter().find(|r| r.key == sit.key()).map(|r| r.count).unwrap_or(0);
                hbar(ui, sit.label(), n as f64, max, Color32::from_rgb(100, 150, 210), &n.to_string());
            }

            let ui = &mut cols[1];
            ui.label(RichText::new("Per fase permainan").strong().size(15.0));
            let max = s.by_phase.iter().map(|r| r.count).max().unwrap_or(1) as f64;
            for ph in [Phase::Opening, Phase::Middlegame, Phase::Endgame] {
                let n = s.by_phase.iter().find(|r| r.key == ph.key()).map(|r| r.count).unwrap_or(0);
                hbar(ui, ph.label(), n as f64, max, Color32::from_rgb(150, 120, 200), &n.to_string());
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Buah yang digerakkan saat salah").strong().size(15.0));
            let max = s.by_piece.iter().map(|r| r.count).max().unwrap_or(1) as f64;
            for r in &s.by_piece {
                hbar(ui, &r.key, r.count as f64, max, Color32::from_rgb(180, 150, 90), &r.count.to_string());
            }
            ui.add_space(8.0);
            ui.label(RichText::new("Motif / pola kesalahan").strong().size(15.0))
                .on_hover_text("Pola konkret di balik kesalahan: garpu, paku, penjaga yang pergi, mat baris belakang, raja tertahan di tengah, dll. Terisi untuk partai yang direview dengan versi ini.");
            if s.by_motif.is_empty() {
                ui.label(RichText::new("Belum ada data motif — review ulang partai lama (Arsip → Review ulang) untuk mengisinya.").small().weak());
            }
            let max = s.by_motif.iter().map(|r| r.count).max().unwrap_or(1) as f64;
            for r in &s.by_motif {
                let (label, tactical) = crate::coach::Motif::from_key(&r.key).map(|m| (m.label(), m.tactical())).unwrap_or((r.key.as_str(), true));
                let col = if tactical { Color32::from_rgb(220, 120, 80) } else { Color32::from_rgb(110, 160, 200) };
                hbar(ui, label, r.count as f64, max, col, &r.count.to_string());
            }
        });

        // Tabel silang kategori x fase
        ui.add_space(10.0);
        ui.label(RichText::new("Kategori × fase").strong().size(15.0));
        egui::Grid::new("catphase")
            .striped(true)
            .num_columns(4)
            .show(ui, |ui| {
                ui.label("");
                for ph in [Phase::Opening, Phase::Middlegame, Phase::Endgame] {
                    ui.label(RichText::new(ph.label()).strong());
                }
                ui.end_row();
                for c in ALL_CATEGORIES {
                    let row: Vec<i64> = [Phase::Opening, Phase::Middlegame, Phase::Endgame]
                        .iter()
                        .map(|ph| {
                            s.cat_phase
                                .iter()
                                .find(|(k, p, _)| *k == c.key() && *p == ph.key())
                                .map(|x| x.2)
                                .unwrap_or(0)
                        })
                        .collect();
                    if row.iter().sum::<i64>() == 0 {
                        continue;
                    }
                    ui.colored_label(category_color(c), c.label());
                    for n in row {
                        ui.label(if n > 0 { n.to_string() } else { "·".into() });
                    }
                    ui.end_row();
                }
            });

        // Tren
        if s.trend.len() >= 2 {
            ui.add_space(10.0);
            ui.label(
                RichText::new("Tren akurasi per partai (kiri = lama, kanan = terbaru)")
                    .strong()
                    .size(15.0),
            );
            let acc: PlotPoints = s
                .trend
                .iter()
                .enumerate()
                .map(|(i, t)| [i as f64 + 1.0, t.1])
                .collect();
            let errs: PlotPoints = s
                .trend
                .iter()
                .enumerate()
                .map(|(i, t)| [i as f64 + 1.0, t.2 as f64 * 10.0])
                .collect();
            // rata-rata bergerak 5 partai
            let ma: PlotPoints = (0..s.trend.len())
                .map(|i| {
                    let lo = i.saturating_sub(4);
                    let w = &s.trend[lo..=i];
                    [
                        i as f64 + 1.0,
                        w.iter().map(|t| t.1).sum::<f64>() / w.len() as f64,
                    ]
                })
                .collect();
            Plot::new("trend")
                .height(170.0)
                .include_y(0.0)
                .include_y(100.0)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .legend(egui_plot::Legend::default())
                .show(ui, |pu| {
                    pu.line(
                        Line::new(acc)
                            .name("Akurasi %")
                            .color(Color32::from_rgb(120, 180, 230)),
                    );
                    pu.line(
                        Line::new(ma)
                            .name("Rata-rata 5 partai")
                            .color(Color32::from_rgb(90, 200, 120))
                            .width(2.5_f32),
                    );
                    pu.points(
                        Points::new(errs)
                            .name("Kesalahan serius ×10")
                            .color(Color32::from_rgb(230, 100, 80))
                            .radius(3.0_f32),
                    );
                });
        }

        // Daftar kesalahan terbesar
        ui.add_space(10.0);
        let mut reload = false;
        let mut open_game: Option<i64> = None;
        let mut drill_one: Option<MistakeRow> = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Kesalahan terbesar").strong().size(15.0));
            egui::ComboBox::from_id_salt("mist_filter")
                .selected_text(
                    self.stats
                        .mistake_filter
                        .map(|c| c.label())
                        .unwrap_or("Semua kategori"),
                )
                .show_ui(ui, |ui| {
                    if ui
                        .selectable_value(&mut self.stats.mistake_filter, None, "Semua kategori")
                        .clicked()
                    {
                        reload = true;
                    }
                    for c in ALL_CATEGORIES {
                        if ui
                            .selectable_value(&mut self.stats.mistake_filter, Some(c), c.label())
                            .clicked()
                        {
                            reload = true;
                        }
                    }
                });
        });
        egui::Grid::new("mistakes")
            .striped(true)
            .num_columns(6)
            .show(ui, |ui| {
                for h in ["Langkah", "Terbaik", "Kategori", "Fase", "Lawan", ""] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for m in &self.stats.mistakes {
                    ui.colored_label(
                        class_color(m.class),
                        format!(
                            "{}{} {} (−{:.0}%)",
                            m.move_number,
                            if m.white { "." } else { "..." },
                            m.san,
                            m.loss
                        ),
                    )
                    .on_hover_text(&m.explanation);
                    ui.label(&m.best_san);
                    ui.colored_label(category_color(m.category), m.category.label());
                    ui.label(m.phase.label());
                    ui.label(format!("{} {}", m.opponent, m.date));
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

        // Riwayat partai
        ui.add_space(10.0);
        ui.label(RichText::new("Riwayat partai").strong().size(15.0));
        let mut delete: Option<i64> = None;
        egui::Grid::new("games")
            .striped(true)
            .num_columns(6)
            .show(ui, |ui| {
                for h in ["Partai", "Hasil", "Akurasi", "B / K / KT", "Dianalisis", ""] {
                    ui.label(RichText::new(h).strong());
                }
                ui.end_row();
                for g in &self.stats.games {
                    let side = match g.user_white {
                        Some(true) => " (Putih)",
                        Some(false) => " (Hitam)",
                        None => "",
                    };
                    ui.label(format!("{} – {}{}", g.white, g.black, side));
                    ui.label(&g.result);
                    ui.label(format!("{:.1}%", g.accuracy));
                    ui.label(format!(
                        "{} / {} / {}",
                        g.blunders, g.mistakes, g.inaccuracies
                    ));
                    ui.label(&g.analysed_at);
                    ui.horizontal(|ui| {
                        if ui.small_button("Buka").clicked() {
                            open_game = Some(g.id);
                        }
                        if ui
                            .small_button("🗑")
                            .on_hover_text("Hapus partai dari statistik")
                            .clicked()
                        {
                            delete = Some(g.id);
                        }
                    });
                    ui.end_row();
                }
            });

        if reload {
            self.reload_stats();
        }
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
        if let Some(m) = drill_one {
            self.drill.load_specific(m);
            self.learn.section = crate::ui_learn::Section::Drill;
            self.tab = Tab::Learn;
        }
    }
}

fn stat_card(ui: &mut egui::Ui, title: &str, value: String) {
    egui::Frame::group(ui.style())
        .inner_margin(egui::Margin::symmetric(14, 8))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(title).weak().small());
                ui.label(RichText::new(value).strong().size(22.0));
            });
        });
}
