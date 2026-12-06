//! Halaman Arsip: semua partai (termasuk yang belum direview), filter, buka di papan analisis,
//! review satu/semua, hapus, dan impor (file PGN, tempel teks, atau online: Chess.com / Lichess / URL).

use std::sync::mpsc::{self, Receiver};

use eframe::egui::{self, Color32, RichText};

use crate::analysis::parse_pgn;
use crate::app::{detect_user_color, App};
use crate::db::GameRow;
use crate::online;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Filter {
    #[default]
    All,
    Unreviewed,
    Reviewed,
}

#[derive(Default)]
pub struct ArchiveState {
    pub dirty: bool,
    pub loaded: bool,
    pub rows: Vec<GameRow>,
    pub filter: Filter,
    pub search: String,
    pub paste: String,
    pub online_input: String,
    pub online_limit: usize,
    pub online_rx: Option<Receiver<Result<String, String>>>,
    pub online_src: String,
    pub message: String,
    pub confirm_delete: Option<i64>,
    pub show_import: bool,
    /// Partai yang direview dengan versi lama (tanpa variasi tersimpan)
    pub outdated: Vec<i64>,
}

impl App {
    fn archive_reload(&mut self) {
        if let Some(db) = &self.db {
            self.archive.rows = db.games(5000);
            self.archive.outdated = db.outdated_review_ids();
            // Partai lama tanpa metadata: hitung pembukaan & jumlah langkah sekali saja
            let mut fixed = false;
            for r in self.archive.rows.iter().filter(|r| r.ply_count == 0) {
                if let Some((g, _)) = db.game_input(r.id) {
                    if g.sans.is_empty() {
                        continue;
                    }
                    let (opening, eco) = crate::analysis::game_positions(&g)
                        .ok()
                        .and_then(|(_, ps, _)| {
                            crate::openings::book()
                                .identify(&ps)
                                .map(|(o, _)| (o.name.clone(), o.eco.clone()))
                        })
                        .unwrap_or_default();
                    let tc = g
                        .pgn
                        .lines()
                        .find_map(|l| {
                            l.strip_prefix("[TimeControl \"")
                                .map(|x| x.trim_end_matches("\"]").to_string())
                        })
                        .unwrap_or_default();
                    db.update_meta(r.id, &opening, &eco, &tc, g.sans.len() as i64);
                    fixed = true;
                }
            }
            if fixed {
                self.archive.rows = db.games(5000);
            }
        }
        self.archive.loaded = true;
        self.archive.dirty = false;
    }

    /// Simpan semua partai dari teks PGN ke arsip. Mengembalikan (baru, duplikat).
    fn archive_import_text(&mut self, text: &str, source_url: &str) -> (usize, usize) {
        let names = self.settings.usernames();
        let pname = self.settings.profile().name.clone();
        let mut new = 0;
        let mut dup = 0;
        let games = parse_pgn(text);
        for g in games {
            let color = detect_user_color(&g, &names, &pname);
            match self.archive_game_ex(&g, color, source_url) {
                Some((_, true)) => new += 1,
                Some((_, false)) => dup += 1,
                None => {}
            }
        }
        self.archive.dirty = true;
        (new, dup)
    }

    pub fn ui_archive(&mut self, ctx: &egui::Context) {
        if !self.archive.loaded || self.archive.dirty {
            self.archive_reload();
        }
        // Hasil unduhan online
        if let Some(rx) = &self.archive.online_rx {
            if let Ok(r) = rx.try_recv() {
                self.archive.online_rx = None;
                match r {
                    Ok(text) => {
                        let src = self.archive.online_src.clone();
                        let (n, d) = self.archive_import_text(&text, &src);
                        self.archive.message =
                            format!("Impor online selesai: {} partai baru, {} sudah ada.", n, d);
                    }
                    Err(e) => self.archive.message = format!("Gagal mengunduh: {}", e),
                }
            }
        }

        egui::SidePanel::right("archive_import")
            .exact_width(340.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::PANEL))
            .show(ctx, |ui| {
                theme::panel_header(ui, "Impor partai");
                egui::ScrollArea::vertical()
                    .id_salt("arch_imp")
                    .show(ui, |ui| {
                        egui::Frame::new()
                            .inner_margin(egui::Margin::same(12))
                            .show(ui, |ui| self.archive_import_panel(ui));
                    });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Arsip Partai").size(22.0).strong());
                let total = self.archive.rows.len();
                let unrev = self.archive.rows.iter().filter(|r| !r.reviewed).count();
                ui.label(RichText::new(format!("{} partai · {} belum direview", total, unrev)).color(theme::TEXT_DIM));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let running = self.job.is_some();
                    if ui
                        .add_enabled(unrev > 0 && !running, egui::Button::new(RichText::new(format!("★ Review semua yang belum ({})", unrev)).strong()))
                        .on_hover_text("Review berjalan di latar belakang dengan beberapa engine paralel")
                        .clicked()
                    {
                        let ids = self.db.as_ref().map(|d| d.unreviewed_ids()).unwrap_or_default();
                        self.start_review(ids);
                    }
                    let old = self.archive.outdated.len();
                    if old > 0
                        && ui
                            .add_enabled(!running, egui::Button::new(format!("↻ Review ulang versi lama ({})", old)))
                            .on_hover_text("Partai ini direview sebelum standar penilaian baru & variasi tersimpan. Review ulang agar klasifikasi, penjelasan, dan dokumen ekspor lengkap.")
                            .clicked()
                    {
                        let ids = self.archive.outdated.clone();
                        self.start_review(ids);
                    }
                    if running && ui.button("⏹ Hentikan review").clicked() {
                        if let Some(j) = &self.job {
                            j.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                });
            });
            if let Ok(st) = self.board.export_status.lock() {
                if !st.is_empty() {
                    ui.label(RichText::new(st.as_str()).small().color(theme::TEXT_DIM));
                }
            }
            ui.horizontal(|ui| {
                for (f, t) in [(Filter::All, "Semua"), (Filter::Unreviewed, "Belum direview"), (Filter::Reviewed, "Sudah direview")] {
                    ui.selectable_value(&mut self.archive.filter, f, t);
                }
                ui.add(egui::TextEdit::singleline(&mut self.archive.search).hint_text("🔍 nama, pembukaan, tanggal…").desired_width(260.0));
            });
            if let Some(j) = &self.job {
                let (g, gs, d, t) = j.progress;
                let frac = if t > 0 { d as f32 / t as f32 } else { 0.0 };
                ui.add(egui::ProgressBar::new(frac).text(format!("Review partai {}/{} · langkah {}/{}", g.max(1), gs.max(1), d, t)).animate(true));
            }
            if !self.archive.message.is_empty() {
                ui.label(RichText::new(&self.archive.message).color(theme::GREEN_HOVER));
            }
            ui.add_space(4.0);
            let q = self.archive.search.to_lowercase();
            let rows: Vec<GameRow> = self
                .archive
                .rows
                .iter()
                .filter(|r| match self.archive.filter {
                    Filter::All => true,
                    Filter::Unreviewed => !r.reviewed,
                    Filter::Reviewed => r.reviewed,
                })
                .filter(|r| {
                    q.is_empty()
                        || r.white.to_lowercase().contains(&q)
                        || r.black.to_lowercase().contains(&q)
                        || r.opening.to_lowercase().contains(&q)
                        || r.date.contains(&q)
                        || r.eco.to_lowercase() == q
                })
                .cloned()
                .collect();
            if rows.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new("Belum ada partai").size(16.0).strong());
                    ui.label("Partai yang kamu mainkan di Chess Coach otomatis masuk ke sini begitu selesai.");
                    ui.label("Impor partai Chess.com/Lichess lewat panel kanan.");
                });
                return;
            }
            let mut open = None;
            let mut review = None;
            let mut export: Option<i64> = None;
            let mut delete = None;
            egui::ScrollArea::both().id_salt("arch_rows").auto_shrink([false, false]).show(ui, |ui| {
                egui::Grid::new("arch_grid").striped(true).num_columns(8).spacing([12.0, 6.0]).show(ui, |ui| {
                    for h in ["Tanggal", "Pemain", "Hasil", "Pembukaan", "Waktu", "Langkah", "Review", ""] {
                        ui.label(RichText::new(h).small().color(theme::TEXT_DIM));
                    }
                    ui.end_row();
                    for r in &rows {
                        ui.label(&r.date);
                        let you_w = r.user_white == Some(true);
                        let you_b = r.user_white == Some(false);
                        ui.vertical(|ui| {
                            ui.set_min_width(160.0);
                            ui.label(RichText::new(format!("□ {}", r.white)).strong().color(if you_w { theme::GREEN_HOVER } else { Color32::WHITE }));
                            ui.label(RichText::new(format!("■ {}", r.black)).strong().color(if you_b { theme::GREEN_HOVER } else { Color32::WHITE }));
                        });
                        let res_col = match (r.result.as_str(), r.user_white) {
                            ("1-0", Some(true)) | ("0-1", Some(false)) => theme::GREEN,
                            ("1-0", Some(false)) | ("0-1", Some(true)) => Color32::from_rgb(220, 80, 70),
                            _ => theme::TEXT_DIM,
                        };
                        ui.label(RichText::new(&r.result).strong().color(res_col));
                        ui.add_sized([200.0, 18.0], egui::Label::new(if r.opening.is_empty() { "–".to_string() } else { format!("{} {}", r.eco, r.opening) }).truncate());
                        ui.label(if r.time_control.is_empty() { "–".to_string() } else { r.time_control.clone() });
                        ui.label(format!("{}", (r.ply_count + 1) / 2));
                        if r.reviewed {
                            ui.vertical(|ui| {
                                ui.set_min_width(130.0);
                                ui.label(RichText::new(format!("{:.1}%", r.accuracy)).strong().color(theme::GREEN_HOVER));
                                ui.label(RichText::new(format!("{} blunder · {} kesalahan", r.blunders, r.mistakes)).small().color(theme::TEXT_DIM));
                            })
                            .response
                            .on_hover_text("Akurasimu pada partai ini");
                        } else if self.review_running_for(r.id) {
                            ui.horizontal(|ui| {
                                ui.spinner();
                                ui.label("direview…");
                            });
                        } else {
                            ui.label(RichText::new("belum").color(theme::TEXT_DIM));
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Buka").clicked() {
                                open = Some(r.id);
                            }
                            if !r.reviewed && !self.review_running_for(r.id) && ui.button("★ Review").clicked() {
                                review = Some(r.id);
                            }
                            if r.reviewed && ui.button("📄").on_hover_text("Ekspor review ke PDF atau Word (pilih jenis file di jendela simpan)").clicked() {
                                export = Some(r.id);
                            }
                            if self.archive.confirm_delete == Some(r.id) {
                                if ui.button(RichText::new("Yakin hapus?").color(Color32::from_rgb(230, 90, 80))).clicked() {
                                    delete = Some(r.id);
                                }
                            } else if ui.button("🗑").on_hover_text("Hapus partai ini").clicked() {
                                self.archive.confirm_delete = Some(r.id);
                            }
                        });
                        ui.end_row();
                    }
                });
            });
            if let Some(id) = open {
                self.open_game(id, None);
            }
            if let Some(id) = review {
                self.start_review(vec![id]);
            }
            if let Some(id) = export {
                if let Some(a) = self.db.as_ref().and_then(|d| d.load_analysis(id)) {
                    self.export_review_dialog(a, None, ui.ctx());
                }
            }
            if let Some(id) = delete {
                if let Some(db) = &self.db {
                    let _ = db.delete_game(id);
                }
                if self.board.game.as_ref().and_then(|g| g.id) == Some(id) {
                    self.board.game = None;
                }
                self.archive.confirm_delete = None;
                self.archive.dirty = true;
                self.stats.dirty = true;
                self.drill.dirty = true;
            }
        });
    }

    fn archive_import_panel(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Dari internet").strong());
        ui.label(
            RichText::new("Tulis username atau tempel tautan:\n• chess.com/member/NAMA  atau  chess.com NAMA\n• lichess.org/@/NAMA  atau  lichess NAMA\n• tautan partai Lichess\n• URL file .pgn")
                .small()
                .color(theme::TEXT_DIM),
        );
        ui.add(
            egui::TextEdit::singleline(&mut self.archive.online_input)
                .hint_text("mis. chess.com SenopatiBN")
                .desired_width(f32::INFINITY),
        );
        let parsed = online::parse_source(&self.archive.online_input);
        if let Some(s) = &parsed {
            ui.label(
                RichText::new(format!("→ {}", s.describe()))
                    .small()
                    .color(theme::GREEN_HOVER),
            );
        } else if !self.archive.online_input.trim().is_empty() {
            ui.label(
                RichText::new("Format tidak dikenali.")
                    .small()
                    .color(Color32::from_rgb(230, 120, 90)),
            );
        }
        if self.archive.online_limit == 0 {
            self.archive.online_limit = 50;
        }
        ui.horizontal(|ui| {
            ui.label("Maks. partai:");
            ui.add(egui::DragValue::new(&mut self.archive.online_limit).range(1..=1000));
        });
        let loading = self.archive.online_rx.is_some();
        if ui
            .add_enabled(
                parsed.is_some() && !loading,
                egui::Button::new(RichText::new("⬇ Unduh ke Arsip").strong()),
            )
            .clicked()
        {
            if let Some(src) = parsed {
                let (tx, rx) = mpsc::channel();
                let limit = self.archive.online_limit;
                let ctx = ui.ctx().clone();
                self.archive.online_src = match &src {
                    online::Source::Url(u) => u.clone(),
                    online::Source::LichessGame(id) => format!("https://lichess.org/{}", id),
                    _ => String::new(),
                };
                std::thread::spawn(move || {
                    let r = online::fetch(&src, limit);
                    let _ = tx.send(r);
                    ctx.request_repaint();
                });
                self.archive.online_rx = Some(rx);
                self.archive.message = "Mengunduh…".into();
            }
        }
        if loading {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Mengunduh partai…");
            });
        }
        ui.label(
            RichText::new("Hanya situs dengan API publik (Chess.com, Lichess) atau file PGN langsung. Situs lain tidak di-scrape.")
                .small()
                .color(theme::TEXT_DIM),
        );
        ui.add_space(10.0);
        ui.separator();
        ui.label(RichText::new("Dari file").strong());
        if ui.button("📂 Pilih file PGN…").clicked() {
            if let Some(paths) = rfd::FileDialog::new()
                .add_filter("PGN", &["pgn", "txt"])
                .pick_files()
            {
                let mut n = 0;
                let mut d = 0;
                for p in paths {
                    match std::fs::read_to_string(&p) {
                        Ok(t) => {
                            let (a, b) = self.archive_import_text(&t, "");
                            n += a;
                            d += b;
                        }
                        Err(e) => {
                            self.archive.message = format!("Gagal membaca {}: {}", p.display(), e)
                        }
                    }
                }
                self.archive.message = format!("{} partai baru, {} sudah ada.", n, d);
            }
        }
        ui.add_space(10.0);
        ui.separator();
        ui.label(RichText::new("Tempel teks PGN").strong());
        ui.add(
            egui::TextEdit::multiline(&mut self.archive.paste)
                .desired_rows(6)
                .desired_width(f32::INFINITY)
                .hint_text("[Event \"…\"]\n1. e4 e5 …"),
        );
        if ui.button("Simpan ke Arsip").clicked() {
            let t = std::mem::take(&mut self.archive.paste);
            let (n, d) = self.archive_import_text(&t, "");
            self.archive.message = format!("{} partai baru, {} sudah ada.", n, d);
        }
        ui.add_space(10.0);
        ui.label(
            RichText::new("Warna kamu dikenali dari username di Pengaturan → Profil. Partai yang diimpor belum direview; review kapan saja dari daftar.")
                .small()
                .color(theme::TEXT_DIM),
        );
    }
}
