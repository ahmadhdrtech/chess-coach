//! Tab Pengaturan: engine, kedalaman analisis, ambang klasifikasi, nama pengguna.

use eframe::egui::{self, Color32, RichText};

use crate::analysis::Thresholds;
use crate::app::{data_dir, App};
use crate::engine::{autodetect_engine, Engine};

impl App {
    pub fn ui_settings(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().show(ctx, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.heading("Pengaturan");
                ui.add_space(6.0);

                ui.label(RichText::new("Chess engine").strong().size(15.0));
                ui.label(
                    RichText::new("Engine UCI apa pun bisa dipakai (Stockfish, Lc0, Berserk, Ethereal, dll.). Taruh file engine di folder \"engines\" di samping aplikasi agar terdeteksi otomatis.")
                        .weak()
                        .small(),
                );
                let mut activate: Option<String> = None;
                let mut remove: Option<usize> = None;
                egui::Grid::new("engines").num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    ui.label(RichText::new("Aktif").strong());
                    ui.label(RichText::new("Nama").strong());
                    ui.label(RichText::new("File").strong());
                    ui.label("");
                    ui.end_row();
                    for (i, e) in self.settings.engines.iter().enumerate() {
                        let on = e.path == self.settings.engine_path;
                        if ui.radio(on, "").on_hover_text("Pakai engine ini untuk analisis, review, dan lawan main").clicked() && !on {
                            activate = Some(e.path.clone());
                        }
                        ui.label(if on { RichText::new(&e.name).strong() } else { RichText::new(&e.name) });
                        ui.allocate_ui_with_layout(egui::vec2(420.0, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                            ui.set_min_width(420.0);
                            ui.add(egui::Label::new(RichText::new(&e.path).small().weak()).truncate()).on_hover_text(&e.path);
                        });
                        if !on && ui.small_button("✕").on_hover_text("Hapus dari daftar (file tidak dihapus)").clicked() {
                            remove = Some(i);
                        } else if on {
                            ui.label("");
                        }
                        ui.end_row();
                    }
                });
                if let Some(i) = remove {
                    self.settings.engines.remove(i);
                    self.settings.save();
                }
                ui.horizontal(|ui| {
                    if ui.button("+ Tambah engine…").on_hover_text("Pilih file engine UCI (.exe). Engine diuji dulu sebelum ditambahkan.").clicked() {
                        if let Some(p) = rfd::FileDialog::new().pick_file() {
                            let path = p.to_string_lossy().to_string();
                            match Engine::start(&path) {
                                Ok(e) => {
                                    if !self.settings.engines.iter().any(|x| x.path == path) {
                                        self.settings.engines.push(crate::app::EngineEntry { name: e.name.clone(), path: path.clone() });
                                    }
                                    self.engine_error.clear();
                                    self.engine_name = format!("{} ditambahkan ✓", e.name);
                                    self.settings.save();
                                }
                                Err(err) => self.engine_error = format!("Bukan engine UCI yang bisa dipakai: {}", err),
                            }
                        }
                    }
                    if ui.button("🔎 Cari di folder engines").clicked() {
                        let mut added = 0;
                        for path in crate::engine::scan_engines() {
                            if self.settings.engines.iter().any(|x| x.path == path) {
                                continue;
                            }
                            if let Ok(e) = Engine::start(&path) {
                                self.settings.engines.push(crate::app::EngineEntry { name: e.name.clone(), path });
                                added += 1;
                            }
                        }
                        if self.settings.engine_path.is_empty() {
                            if let Some(p) = autodetect_engine() {
                                self.settings.engine_path = p;
                            }
                        }
                        self.engine_error.clear();
                        self.engine_name = if added == 0 { "Tidak ada engine baru di folder engines.".into() } else { format!("{} engine baru ditambahkan.", added) };
                        self.settings.save();
                    }
                    if ui.button("Tes engine aktif").clicked() {
                        match Engine::start(&self.settings.engine_path) {
                            Ok(e) => {
                                self.engine_error.clear();
                                self.engine_name = format!("{} ✓", e.name);
                            }
                            Err(err) => self.engine_error = err,
                        }
                    }
                });
                egui::CollapsingHeader::new("Unduh engine open source populer").id_salt("popular_engines").show(ui, |ui| {
                    ui.label(
                        RichText::new("Unduh versi Windows (biasanya di bagian Releases), ekstrak ke folder \"engines\" di samping Chess Coach, lalu klik \"Cari di folder engines\".")
                            .weak()
                            .small(),
                    );
                    egui::Grid::new("popular_engines_grid").num_columns(2).spacing([12.0, 3.0]).show(ui, |ui| {
                        for (name, desc, url) in crate::engine::POPULAR_ENGINES {
                            ui.hyperlink_to(*name, *url).on_hover_text(*url);
                            ui.label(RichText::new(*desc).small());
                            ui.end_row();
                        }
                    });
                });
                if let Some(p) = activate {
                    self.settings.engine_path = p;
                    self.settings.save();
                    self.restart_engine();
                }
                if !self.engine_error.is_empty() {
                    ui.colored_label(Color32::from_rgb(230, 90, 90), &self.engine_error);
                } else if !self.engine_name.is_empty() {
                    ui.colored_label(Color32::from_rgb(90, 190, 110), format!("Terhubung: {}", self.engine_name));
                }
                ui.add(egui::Slider::new(&mut self.settings.threads, 1..=32).text("Threads"));
                ui.add(egui::Slider::new(&mut self.settings.hash_mb, 16..=2048).logarithmic(true).text("Hash (MB)"));

                ui.add_space(10.0);
                self.gpu_section(ui);
                ui.add_space(10.0);
                ui.label(RichText::new("Analisis").strong().size(15.0));
                ui.horizontal(|ui| {
                    ui.label("Kecepatan Game Review:");
                    for (v, t, tip) in [
                        (0u8, "Cepat", "kedalaman 12, maks 0,25 dtk/posisi — partai 40 langkah ±10–20 dtk"),
                        (1, "Standar", "kedalaman 16, maks 0,8 dtk/posisi"),
                        (2, "Mendalam", "kedalaman 20, maks 3 dtk/posisi"),
                    ] {
                        ui.selectable_value(&mut self.settings.review_speed, v, t).on_hover_text(tip);
                    }
                });
                let cores = std::thread::available_parallelism().map(|n| n.get() as u32).unwrap_or(2);
                ui.add(egui::Slider::new(&mut self.settings.review_workers, 1..=cores.clamp(1, 16)).text("Engine paralel untuk review"))
                    .on_hover_text("Review menjalankan beberapa Stockfish sekaligus (1 thread masing-masing). Disarankan: jumlah inti CPU − 1.");
                ui.add(egui::Slider::new(&mut self.settings.live_depth, 8..=22).text("Kedalaman komentar & Pelatih"));
                ui.add(egui::Slider::new(&mut self.settings.explain_plies, 4..=20).text("Panjang penjelasan Pelatih (ply)"))
                    .on_hover_text("Berapa ply variasi engine yang dijelaskan langkah demi langkah (10 ply = 5 langkah tiap sisi).");

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label("Standar penilaian langkah:");
                    let t = &mut self.settings.thresholds;
                    let r = t.my_rating;
                    if ui.selectable_label(t.style == 0, "Chess.com").on_hover_text("Kurang tepat ≥5, Kesalahan ≥10, Blunder ≥20 poin peluang menang; blunder harus kehilangan materi atau membiarkan mat paksa. 'Miss' = gagal menghukum kesalahan lawan.").clicked() {
                        *t = Thresholds::chesscom();
                        t.my_rating = r;
                    }
                    if ui.selectable_label(t.style == 1, "Lichess").on_hover_text("Kurang tepat ≥5, Kesalahan ≥10, Blunder ≥15 poin peluang menang.").clicked() {
                        *t = Thresholds::lichess();
                        t.my_rating = r;
                    }
                    ui.label(RichText::new(if t.style >= 2 { "(kustom)" } else { "" }).weak());
                });
                ui.label("Ambang klasifikasi (penurunan peluang menang, poin persen):");
                let t = &mut self.settings.thresholds;
                let before = *t;
                ui.add(egui::Slider::new(&mut t.inaccuracy, 2.0..=15.0).text("Kurang tepat ≥"));
                ui.add(egui::Slider::new(&mut t.mistake, 5.0..=25.0).text("Kesalahan ≥"));
                ui.add(egui::Slider::new(&mut t.blunder, 10.0..=40.0).text("Blunder ≥"));
                if t.mistake < t.inaccuracy {
                    t.mistake = t.inaccuracy;
                }
                if t.blunder < t.mistake {
                    t.blunder = t.mistake;
                }
                if *t != before {
                    t.style = 2;
                }
                if ui.small_button("Kembalikan standar chess.com (5 / 10 / 20)").clicked() {
                    let r = t.my_rating;
                    *t = Thresholds::default();
                    t.my_rating = r;
                }
                if t.style == 0 {
                    ui.checkbox(&mut t.by_rating, "Sesuaikan dengan rating pemain (seperti chess.com)").on_hover_text(
                        "Chess.com menghitung peluang menang dari evaluasi DAN rating: pemain berating rendah lebih jarang mengubah keunggulan jadi kemenangan, \
                         jadi kehilangan sejumlah pion dinilai lebih ringan. Rumus chess.com tertutup — ini perkiraan. Rating diambil dari PGN (WhiteElo/BlackElo).",
                    );
                    if t.by_rating {
                        ui.horizontal(|ui| {
                            ui.label("Rating saya bila PGN tidak mencantumkan rating:");
                            ui.add(egui::DragValue::new(&mut t.my_rating).range(0..=3200).speed(10.0));
                            ui.label(RichText::new(if t.my_rating == 0 { "(0 = tidak dipakai)" } else { "" }).weak());
                        });
                    }
                }

                ui.add_space(10.0);
                ui.label(RichText::new("Pengguna").strong().size(15.0));
                ui.label(RichText::new("Setiap pengguna punya database sendiri: partai, statistik kesalahan, dan drill tidak tercampur.").weak().small());
                let mut switch_to = None;
                let mut remove = None;
                let active = self.settings.active_profile;
                let n_profiles = self.settings.profiles.len();
                egui::Grid::new("profiles").num_columns(4).striped(true).spacing([10.0, 4.0]).show(ui, |ui| {
                    ui.label(RichText::new("Nama").strong());
                    ui.label(RichText::new("Username Lichess/Chess.com (pisahkan koma)").strong());
                    ui.label(RichText::new("File data").strong());
                    ui.label("");
                    ui.end_row();
                    for (i, p) in self.settings.profiles.iter_mut().enumerate() {
                        ui.add_sized([130.0, 20.0], egui::TextEdit::singleline(&mut p.name));
                        ui.add_sized([240.0, 20.0], egui::TextEdit::singleline(&mut p.chess_names));
                        ui.label(RichText::new(&p.db_file).monospace().small().weak());
                        ui.horizontal(|ui| {
                            if i == active {
                                ui.label(RichText::new("● aktif").color(Color32::from_rgb(90, 190, 110)));
                            } else {
                                if ui.small_button("Pakai").clicked() {
                                    switch_to = Some(i);
                                }
                                if n_profiles > 1
                                    && ui
                                        .small_button("Hapus dari daftar")
                                        .on_hover_text("File database tidak dihapus — bisa dipulihkan dengan membuat pengguna bernama sama")
                                        .clicked()
                                {
                                    remove = Some(i);
                                }
                            }
                        });
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.new_profile_name).hint_text("Nama pengguna baru").desired_width(160.0));
                    if ui.add_enabled(!self.new_profile_name.trim().is_empty(), egui::Button::new("+ Tambah pengguna")).clicked() {
                        let name = self.new_profile_name.clone();
                        let i = self.settings.add_profile(&name);
                        self.new_profile_name.clear();
                        switch_to = Some(i);
                    }
                });
                ui.label(RichText::new("Username dipakai untuk mendeteksi warnamu saat mengimpor PGN, sehingga hanya kesalahanmu yang masuk statistik.").weak().small());
                if let Some(i) = remove {
                    self.settings.profiles.remove(i);
                    if self.settings.active_profile > i {
                        self.settings.active_profile -= 1;
                    }
                    self.settings.save();
                }
                if let Some(i) = switch_to {
                    self.switch_profile(i);
                }

                ui.add_space(10.0);
                ui.label(RichText::new("Permainan & papan").strong().size(15.0));
                ui.checkbox(&mut self.settings.allow_takeback, "Izinkan ambil kembali (takeback) di Latihan");
                ui.checkbox(&mut self.settings.premove, "Premove (antre langkah saat giliran lawan, bisa lebih dari satu)");
                ui.checkbox(&mut self.settings.auto_queen, "Promosi otomatis ke Ratu (mati: pilih buah)");
                ui.checkbox(&mut self.settings.engine_fast, "Engine cepat saat memakai jam");
                ui.checkbox(&mut self.settings.show_badges, "Tampilkan badge klasifikasi (!!, ?, ??) di papan Review");
                ui.horizontal(|ui| {
                    ui.label("Papan Analisis — jumlah baris engine:");
                    ui.add(egui::DragValue::new(&mut self.settings.free_multipv).range(1..=10));
                });
                ui.label(RichText::new("Panah: klik-kanan + seret (tanpa tombol = oranye, Shift = hijau, Ctrl = merah, Alt = biru). Klik kanan = tandai petak. Klik kiri = hapus anotasi.").weak().small());

                ui.add_space(10.0);
                ui.label(RichText::new("Tampilan").strong().size(15.0));
                ui.horizontal(|ui| {
                    ui.label("Warna papan:");
                    let mut changed = false;
                    changed |= ui.selectable_value(&mut self.settings.board_theme, 0, "Hijau").changed();
                    changed |= ui.selectable_value(&mut self.settings.board_theme, 1, "Cokelat").changed();
                    if changed {
                        crate::theme::apply(ctx, &self.settings);
                    }
                });

                ui.add_space(10.0);
                ui.label(RichText::new("Lichess Opening Explorer (opsional)").strong().size(15.0));
                ui.label(
                    RichText::new("Untuk statistik partai master/Lichess di tab Jelajah. Buat token gratis di lichess.org/account/oauth/token/create (tanpa centang izin apa pun), lalu tempel di sini. Disimpan hanya di komputer ini.")
                        .weak()
                        .small(),
                );
                ui.add(egui::TextEdit::singleline(&mut self.settings.lichess_token).password(true).hint_text("lip_…").desired_width(360.0));

                ui.add_space(14.0);
                if ui.button(RichText::new("💾 Simpan pengaturan").strong()).clicked() {
                    self.settings.save();
                    self.stats.dirty = true;
                }
                ui.label(RichText::new(format!("Data & database disimpan di: {}", data_dir().display())).weak().small());
            });
        });
    }

    /// Kartu grafis: GPU terdeteksi + saran engine.
    fn gpu_section(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Kartu grafis (GPU)").strong().size(15.0));
        let Some(r) = self.gpu.clone() else {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Mendeteksi GPU…");
            });
            return;
        };
        if r.gpus.is_empty() {
            ui.label(RichText::new("Tidak ada GPU terdeteksi.").weak());
        }
        egui::Grid::new("gpus").num_columns(4).striped(true).spacing([12.0, 3.0]).show(ui, |ui| {
            ui.label(RichText::new("GPU").strong());
            ui.label(RichText::new("Brand").strong());
            ui.label(RichText::new("Kelas").strong());
            ui.label(RichText::new("VRAM").strong());
            ui.end_row();
            let best = r.best().map(|g| g.name.clone());
            for g in &r.gpus {
                let star = if Some(&g.name) == best.as_ref() && r.gpus.len() > 1 { " ★" } else { "" };
                ui.label(format!("{}{}", g.name, star)).on_hover_text(if g.driver.is_empty() { String::new() } else { format!("Driver {}", g.driver) });
                ui.label(g.vendor.label());
                ui.label(g.tier.label());
                ui.label(g.vram_mb.map(|m| if m >= 1024 { format!("{:.0} GB", m as f64 / 1024.0) } else { format!("{} MB", m) }).unwrap_or_else(|| "–".into()));
                ui.end_row();
            }
        });
        if !r.renderer.is_empty() {
            ui.label(RichText::new(format!("Tampilan aplikasi digambar oleh: {}  ·  OpenGL {}", r.renderer, r.gl_version)).small().weak());
        }
        for e in &r.errors {
            ui.label(RichText::new(e).small().color(Color32::from_rgb(230, 150, 90)));
        }
        let a = crate::gpu::advice(&r);
        egui::Frame::new().fill(ui.visuals().faint_bg_color).corner_radius(6.0).inner_margin(egui::Margin::same(8)).show(ui, |ui| {
            ui.label(RichText::new(&a.headline).strong());
            for l in &a.lines {
                ui.label(format!("• {}", l));
            }
            ui.horizontal_wrapped(|ui| {
                for (t, u) in &a.links {
                    ui.hyperlink_to(t, u);
                }
            });
        });
        if ui.small_button("🔎 Deteksi ulang").clicked() {
            let (ren, ver) = (r.renderer.clone(), r.gl_version.clone());
            self.gpu = None;
            self.start_gpu_detect(ren, ver, ui.ctx());
        }
    }
}
