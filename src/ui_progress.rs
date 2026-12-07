//! Menu Progres & Rencana: target harian, rencana belajar otomatis dari kelemahanmu,
//! area yang ingin kamu perdalam, progres (akurasi mingguan, perubahan per kategori,
//! penguasaan drill, pelajaran, pembukaan), dan menu latihan cepat.

use eframe::egui::{self, Color32, RichText};
use egui_plot::{Bar, BarChart, Line, Plot, PlotPoints};

use crate::analysis::{Category, ALL_CATEGORIES};
use crate::app::{App, Tab};
use crate::db::{CountRow, Filter};
use crate::theme;
use crate::ui_learn::Section;

#[derive(Default)]
pub struct ProgressState {
    pub dirty: bool,
    pub loaded: bool,
    pub today: (i64, i64, i64),
    pub weekly: Vec<(String, i64, f64, f64)>,
    pub change: (i64, i64, Vec<(String, f64, f64)>),
    pub mastery: (i64, i64, i64, i64),
    pub activity: Vec<(String, i64, i64)>,
    pub lessons: Vec<String>,
    pub openings: Vec<(String, i64, i64, i64, i64, f64)>,
    pub quiz: Vec<(String, i64, f64)>,
    pub focus: Vec<(String, String)>,
    pub by_category: Vec<CountRow>,
    pub by_motif: Vec<CountRow>,
    pub unreviewed: usize,
    pub add_opening: String,
    pub note_edit: String,
    /// 0 = Rencana, 1 = Perkembangan
    pub view: u8,
}

/// Topik fokus yang bisa dipilih (kunci, label, penjelasan singkat)
const FOCUS_TOPICS: [(&str, &str, &str); 8] = [
    (
        "taktik",
        "Taktik (garpu, paku, serangan tersingkap)",
        "Mengenali pola pukulan dan memakainya",
    ),
    (
        "pertahanan",
        "Melihat ancaman lawan",
        "Kebiasaan cek: skak, makan, ancaman lawan sebelum melangkah",
    ),
    (
        "kalkulasi",
        "Kalkulasi variasi",
        "Menghitung 3–5 langkah ke depan dengan tepat",
    ),
    (
        "pembukaan",
        "Repertoar pembukaan",
        "Memahami ide & rencana pembukaan yang kamu mainkan",
    ),
    (
        "middlegame",
        "Rencana middlegame",
        "Membaca struktur pion dan memilih rencana",
    ),
    (
        "endgame",
        "Teknik endgame",
        "Posisi dasar: oposisi, Lucena, Philidor, mat dasar",
    ),
    (
        "raja",
        "Keselamatan & serangan raja",
        "Kapan rokade, kapan menyerang raja lawan",
    ),
    (
        "waktu",
        "Manajemen waktu",
        "Tidak kehabisan waktu, tidak tergesa di posisi kritis",
    ),
];

/// Pelajaran yang relevan untuk tiap kategori kesalahan / fokus.
fn lessons_for(key: &str) -> &'static [&'static str] {
    match key {
        "king_safety" | "raja" | "allowed_mate" => {
            &["mg-keputusan/kapan-rokade", "mg-keputusan/greek-gift"]
        }
        "missed_tactic" | "missed_mate" | "taktik" => &["mg-keputusan/greek-gift"],
        "positional" | "middlegame" => &[
            "mg-keputusan/arah-serangan",
            "mg-keputusan/iqp",
            "mg-keputusan/carlsbad",
        ],
        "endgame" => &[
            "eg-dasar/kqk",
            "eg-dasar/krk",
            "eg-dasar/kotak",
            "eg-dasar/oposisi",
            "eg-dasar/lucena",
            "eg-dasar/philidor",
        ],
        "hanging_piece" | "failed_defense" | "allowed_tactic" | "pertahanan" | "kalkulasi" => {
            &["mg-keputusan/kapan-rokade"]
        }
        _ => &[],
    }
}

enum Act {
    Drill(Option<Category>),
    Lesson(String),
    Family(String),
    LearnSection(Section),
    ReviewAll,
    PlayCoached,
    Tab(Tab),
}

impl App {
    fn reload_progress(&mut self) {
        let Some(db) = &self.db else { return };
        let p = &mut self.progress;
        p.today = db.today_activity();
        p.weekly = db.weekly(12);
        p.change = db.category_change(10);
        p.mastery = db.drill_mastery();
        p.activity = db.drill_activity(14);
        p.lessons = db.lessons_done();
        p.openings = db.opening_stats();
        p.quiz = db.quiz_summary();
        p.focus = db.focus_list();
        let f = Filter {
            last_games: 20,
            serious_only: false,
        };
        p.by_category = db.counts_by("category", &f);
        p.by_motif = db
            .counts_by("motif", &f)
            .into_iter()
            .filter(|r| !r.key.is_empty())
            .collect();
        p.unreviewed = db.unreviewed_ids().len();
        p.loaded = true;
        p.dirty = false;
    }

    pub fn ui_progress(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default().frame(theme::page_frame()).show(ctx, |ui| {
            let view = self.progress.view;
            self.progress_view(ui, view);
        });
    }

    /// Isi Rencana (view 0) atau Perkembangan (view 1) tanpa kepala halaman — dipakai di Rapor.
    pub fn progress_view(&mut self, ui: &mut egui::Ui, view: u8) {
        if !self.progress.loaded || self.progress.dirty {
            self.reload_progress();
        }
        let mut act: Option<Act> = None;
        let gap = 14.0;
        if view == 0 {
            theme::columns(ui, &[1.0, 1.25, 1.0], gap, |i, ui| match i {
                0 => {
                    theme::section(ui, "Target hari ini", |ui| self.progress_today(ui, &mut act));
                    ui.add_space(gap);
                    theme::fill_section(ui, "Yang ingin kamu perdalam", 0.0, |_| {}, |ui| self.progress_focus(ui));
                }
                1 => {
                    theme::fill_section(ui, "Rencana belajar minggu ini", 0.0, |_| {}, |ui| self.progress_plan(ui, &mut act));
                }
                _ => {
                    theme::fill_section(ui, "Menu latihan", 0.0, |_| {}, |ui| self.progress_training_menu(ui, &mut act));
                }
            });
        } else {
            let h = ui.available_height();
            theme::columns(ui, &[1.1, 1.2, 1.0], gap, |i, ui| match i {
                0 => {
                    theme::fixed_section(ui, "Akurasi per minggu", h * 0.5, |_| {}, |ui| self.progress_weekly(ui));
                    ui.add_space(gap);
                    theme::fill_section(ui, "Penguasaan drill", 0.0, |_| {}, |ui| self.progress_mastery(ui));
                }
                1 => {
                    theme::fixed_section(ui, "Perubahan per kategori", h * 0.5, |_| {}, |ui| self.progress_change(ui));
                    ui.add_space(gap);
                    theme::fill_section(ui, "Pelajaran", 0.0, |_| {}, |ui| self.progress_lessons(ui));
                }
                _ => {
                    theme::fill_section(ui, "Pembukaanmu", 0.0, |_| {}, |ui| self.progress_openings(ui));
                }
            });
        }
        if let Some(a) = act {
            self.progress_act(a);
        }
    }

    fn progress_act(&mut self, a: Act) {
        {
            match a {
                Act::Drill(c) => {
                    self.drill.category = c;
                    self.drill.specific = false;
                    self.drill.dirty = true;
                    self.learn.section = Section::Drill;
                    self.tab = Tab::Learn;
                }
                Act::Lesson(key) => {
                    let cont = crate::content::content();
                    let mut parts = key.splitn(2, '/');
                    let (c, l) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                    if let Some(ci) = cont.courses.iter().position(|x| x.id == c) {
                        self.learn.course = Some(ci);
                        self.learn.lesson = cont.courses[ci].lessons.iter().position(|x| x.id == l);
                        self.learn.step = 0;
                    }
                    self.learn.section = Section::Courses;
                    self.tab = Tab::Learn;
                }
                Act::Family(f) => {
                    self.learn.open_family(&f);
                    self.tab = Tab::Learn;
                }
                Act::LearnSection(s) => {
                    self.learn.section = s;
                    self.learn.lesson = None;
                    self.tab = Tab::Learn;
                }
                Act::ReviewAll => {
                    let ids = self
                        .db
                        .as_ref()
                        .map(|d| d.unreviewed_ids())
                        .unwrap_or_default();
                    self.start_review(ids);
                    self.tab = Tab::Archive;
                }
                Act::PlayCoached => {
                    self.play.threat_warning = true;
                    self.play.show_commentary = true;
                    self.play.hide_answers = true;
                    self.play.started = false;
                    self.tab = Tab::Play;
                }
                Act::Tab(t) => self.tab = t,
            }
        }
    }

    fn progress_today(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        let (d, g, l) = self.progress.today;
        {
            let mut changed = false;
            let mut row = |ui: &mut egui::Ui,
                           label: &str,
                           done: i64,
                           target: &mut u32,
                           a: Act|
             -> Option<Act> {
                let mut out = None;
                let frac = (done as f32 / (*target).max(1) as f32).min(1.0);
                ui.horizontal(|ui| {
                    ui.label(theme::bold(label));
                    ui.label(theme::number(format!("{}/{}", done, target), 15.0, if frac >= 1.0 { theme::accent() } else { theme::text() }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Mulai").clicked() {
                            out = Some(a);
                        }
                        changed |= ui
                            .add(egui::DragValue::new(target).range(0..=100).prefix("target "))
                            .changed();
                    });
                });
                theme::progress(ui, frac, ui.available_width(), theme::accent());
                ui.add_space(4.0);
                out
            };
            let a1 = row(
                ui,
                "Drill",
                d,
                &mut self.settings.daily_drills,
                Act::Drill(None),
            );
            let a2 = row(
                ui,
                "Partai",
                g,
                &mut self.settings.daily_games,
                Act::Tab(Tab::Play),
            );
            let a3 = row(
                ui,
                "Pelajaran",
                l,
                &mut self.settings.daily_lessons,
                Act::LearnSection(Section::Courses),
            );
            if let Some(a) = a1.or(a2).or(a3) {
                *act = Some(a);
            }
            if changed {
                self.settings.save();
            }
        }
    }

    fn progress_plan(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        let p = &self.progress;
        let impact = |r: &CountRow| r.count as f64 * r.avg_loss;
        let mut cats: Vec<&CountRow> = p.by_category.iter().collect();
        cats.sort_by(|a, b| {
            impact(b)
                .partial_cmp(&impact(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        {
            let mut n = 0;
            let mut item = |ui: &mut egui::Ui, title: String, why: String, button: &str, a: Act| {
                n += 1;
                ui.add_space(4.0);
                ui.horizontal_top(|ui| {
                    ui.label(
                        RichText::new(format!("{}.", n))
                            .strong()
                            .color(theme::accent()),
                    );
                    if ui
                        .add_sized([92.0, 26.0], egui::Button::new(button))
                        .clicked()
                    {
                        *act = Some(a);
                    }
                    ui.vertical(|ui| {
                        ui.set_max_width(ui.available_width());
                        ui.add(egui::Label::new(RichText::new(&title).strong()).wrap());
                        ui.add(
                            egui::Label::new(RichText::new(&why).small().color(theme::dim()))
                                .wrap(),
                        );
                    });
                });
            };
            if cats.is_empty() {
                item(
                    ui,
                    "Mainkan & review beberapa partai dulu".into(),
                    "Rencana otomatis butuh data kesalahan dari partai yang sudah direview.".into(),
                    "Main",
                    Act::Tab(Tab::Play),
                );
            }
            for r in cats.iter().take(2) {
                let c = Category::from_key(&r.key);
                item(
                    ui,
                    format!("Kelemahan: {} — drill {} posisi/hari", c.label(), self.settings.daily_drills.max(5)),
                    format!("{} kesalahan di 20 partai terakhir. Latih dengan petunjuk bertahap; dihitung berhasil hanya tanpa bantuan.", r.count),
                    "Drill",
                    Act::Drill(Some(c)),
                );
                for key in lessons_for(c.key())
                    .iter()
                    .filter(|k| !p.lessons.contains(&k.to_string()))
                    .take(1)
                {
                    item(
                        ui,
                        format!("Pelajaran terkait: {}", lesson_title(key)),
                        "Konsep yang langsung berkaitan dengan kesalahan ini.".into(),
                        "Buka",
                        Act::Lesson(key.to_string()),
                    );
                }
            }
            if let Some(m) = p.by_motif.iter().max_by_key(|r| r.count) {
                if let Some(mo) = crate::coach::Motif::from_key(&m.key) {
                    item(
                        ui,
                        format!("Pola tersering: {} ({}×)", mo.label(), m.count),
                        "Di setiap partai, sebelum melangkah cek apakah pola ini bisa terjadi pada buahmu (dan buah lawan).".into(),
                        "Lihat statistik",
                        Act::Tab(Tab::Stats),
                    );
                }
            }
            // Pembukaan: yang paling sering dimainkan dengan hasil terburuk
            if let Some(o) = p
                .openings
                .iter()
                .filter(|o| o.1 >= 2)
                .max_by(|a, b| ((a.4 - a.2) * 10 + a.1).cmp(&((b.4 - b.2) * 10 + b.1)))
            {
                item(
                    ui,
                    format!("Perdalam pembukaan: {}", o.0),
                    format!("{} partai: {} menang, {} seri, {} kalah. Pelajari arah serangan & rencana, lalu kuis varian utamanya.", o.1, o.2, o.3, o.4),
                    "Pelajari",
                    Act::Family(o.0.clone()),
                );
            }
            if p.unreviewed > 0 {
                item(
                    ui,
                    format!("Review {} partai yang belum direview", p.unreviewed),
                    "Kesalahan baru masuk ke drill dan statistik setelah direview.".into(),
                    "Review",
                    Act::ReviewAll,
                );
            }
            // Fokus pilihan pengguna
            for (k, _) in &p.focus {
                if let Some(fam) = k.strip_prefix("opening:") {
                    item(
                        ui,
                        format!("Fokus: pembukaan {}", fam),
                        "Area yang kamu pilih untuk diperdalam.".into(),
                        "Pelajari",
                        Act::Family(fam.to_string()),
                    );
                } else if let Some((_, label, why)) = FOCUS_TOPICS.iter().find(|t| t.0 == k) {
                    let next = lessons_for(k)
                        .iter()
                        .find(|x| !p.lessons.contains(&x.to_string()));
                    match (k.as_str(), next) {
                        ("taktik", _) | ("pertahanan", _) | ("kalkulasi", _) => item(
                            ui,
                            format!("Fokus: {}", label),
                            format!("{}. Latih drill + mode 'Latih posisi ini' di Analisis.", why),
                            "Drill",
                            Act::Drill(None),
                        ),
                        ("waktu", _) => item(ui, format!("Fokus: {}", label), "Main dengan jam 10|5 dan bagi waktu: cek cepat di posisi tenang, waktu lebih di posisi kritis.".into(), "Main", Act::Tab(Tab::Play)),
                        ("pembukaan", _) => item(ui, format!("Fokus: {}", label), why.to_string(), "Buka", Act::LearnSection(Section::Openings)),
                        (_, Some(l)) => item(ui, format!("Fokus: {}", label), format!("Pelajaran berikutnya: {}", lesson_title(l)), "Buka", Act::Lesson(l.to_string())),
                        _ => item(ui, format!("Fokus: {}", label), format!("{} — semua pelajaran terkait sudah selesai; lanjutkan dengan drill & partai.", why), "Drill", Act::Drill(None)),
                    }
                }
            }
            item(ui, "Main 1 partai dengan pelatih aktif".into(), "Peringatan ancaman + petunjuk bertahap; terapkan kebiasaan cek skak–makan–ancaman di tiap langkah.".into(), "Main", Act::PlayCoached);
        }
    }

    fn progress_focus(&mut self, ui: &mut egui::Ui) {
        let mut set: Option<(String, bool)> = None;
        {
            ui.label(
                RichText::new("Pilihanmu masuk ke rencana belajar di atas.")
                    .small()
                    .color(theme::dim()),
            );
            for (k, label, why) in FOCUS_TOPICS {
                let mut on = self.progress.focus.iter().any(|f| f.0 == k);
                if ui.checkbox(&mut on, label).on_hover_text(why).changed() {
                    set = Some((k.to_string(), on));
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let fams = crate::openings::book().families();
                egui::ComboBox::from_id_salt("focus_opening")
                    .width(ui.available_width() - 90.0)
                    .selected_text(if self.progress.add_opening.is_empty() {
                        "Tambah pembukaan…".to_string()
                    } else {
                        self.progress.add_opening.clone()
                    })
                    .show_ui(ui, |ui| {
                        for (name, _, _) in fams.iter() {
                            ui.selectable_value(&mut self.progress.add_opening, name.clone(), name);
                        }
                    });
                if ui
                    .add_enabled(
                        !self.progress.add_opening.is_empty(),
                        egui::Button::new("+ Tambah"),
                    )
                    .clicked()
                {
                    set = Some((format!("opening:{}", self.progress.add_opening), true));
                    self.progress.add_opening.clear();
                }
            });
            let openings: Vec<String> = self
                .progress
                .focus
                .iter()
                .filter_map(|f| f.0.strip_prefix("opening:").map(|x| x.to_string()))
                .collect();
            for o in openings {
                ui.horizontal(|ui| {
                    ui.label(format!("📖 {}", o));
                    if ui.small_button("✕").clicked() {
                        set = Some((format!("opening:{}", o), false));
                    }
                });
            }
        }
        if let Some((k, on)) = set {
            if let Some(db) = &self.db {
                if on {
                    db.set_focus(&k, "");
                } else {
                    db.remove_focus(&k);
                }
            }
            self.progress.dirty = true;
        }
    }

    fn progress_weekly(&mut self, ui: &mut egui::Ui) {
        let p = &self.progress;
        {
            if p.weekly.is_empty() {
                ui.label(
                    RichText::new("Belum ada partai yang direview dalam 12 minggu terakhir.")
                        .color(theme::dim()),
                );
            } else {
                let pts: PlotPoints = p
                    .weekly
                    .iter()
                    .enumerate()
                    .map(|(i, w)| [i as f64, w.2])
                    .collect();
                let bars: Vec<Bar> = p
                    .weekly
                    .iter()
                    .enumerate()
                    .map(|(i, w)| {
                        Bar::new(i as f64, w.3 * 10.0)
                            .width(0.5)
                            .fill(Color32::from_rgb(200, 90, 70))
                    })
                    .collect();
                Plot::new("weekly_acc")
                    .height(150.0)
                    .show_axes([false, true])
                    .include_y(0.0)
                    .include_y(100.0)
                    .allow_drag(false)
                    .allow_zoom(false)
                    .allow_scroll(false)
                    .show_grid(false)
                    .show(ui, |pu| {
                        pu.bar_chart(BarChart::new(bars).name("kesalahan serius/partai ×10"));
                        pu.line(
                            Line::new(pts)
                                .color(theme::accent())
                                .width(2.5_f32)
                                .name("akurasi"),
                        );
                    });
                let last = p.weekly.last().unwrap();
                ui.label(RichText::new(format!("Minggu terakhir ({}): {} partai, akurasi {:.1}%, {:.1} kesalahan serius per partai.", last.0, last.1, last.2, last.3)).small());
            }
        }
    }

    fn progress_change(&mut self, ui: &mut egui::Ui) {
        let p = &self.progress;
        {
            let (nr, np, rows) = &p.change;
            ui.label(
                RichText::new(format!(
                    "Kesalahan per partai: {} partai terbaru vs {} sebelumnya.",
                    nr, np
                ))
                .small()
                .color(theme::dim()),
            );
            if *np == 0 {
                ui.label(
                    RichText::new("Butuh minimal 11 partai yang direview untuk perbandingan.")
                        .color(theme::dim()),
                );
            }
            // Kolom berlebar tetap agar tidak pernah keluar dari kartu
            let w = ui.available_width();
            let (wn, wb, wt) = (44.0, 44.0, 92.0);
            let name_w = (w - wn - wb - wt - 18.0).max(80.0);
            for c in ALL_CATEGORIES {
                let Some((_, now, before)) = rows.iter().find(|r| r.0 == c.key()) else {
                    continue;
                };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    theme::cell(ui, name_w, c.label()).on_hover_text(c.label());
                    theme::cell(ui, wn, theme::medium(format!("{:.2}", now)));
                    theme::cell(ui, wb, if *np > 0 { theme::small(format!("{:.2}", before)) } else { theme::small("") });
                    if *np > 0 {
                        let d = now - before;
                        let (t, col) = if d < -0.05 {
                            ("▼ membaik", theme::accent())
                        } else if d > 0.05 {
                            ("▲ memburuk", theme::danger())
                        } else {
                            ("= tetap", theme::dim())
                        };
                        theme::cell(ui, wt, RichText::new(t).color(col));
                    }
                });
            }
            if *np > 0 {
                ui.label(theme::small("Angka = kesalahan per partai (kiri: terbaru, kanan: sebelumnya). Turun = membaik."));
            }
        }
    }

    fn progress_mastery(&mut self, ui: &mut egui::Ui) {
        let p = &self.progress;
        {
            let (total, mastered, learning, fresh) = p.mastery;
            ui.label(format!("{} posisi · {} dikuasai (benar 3× berturut) · {} sedang dipelajari · {} belum pernah benar", total, mastered, learning, fresh));
            let t = total.max(1) as f32;
            let (rect, _) = ui
                .allocate_exact_size(egui::vec2(ui.available_width(), 14.0), egui::Sense::hover());
            let w1 = rect.width() * mastered as f32 / t;
            let w2 = rect.width() * learning as f32 / t;
            let pnt = ui.painter();
            pnt.rect_filled(rect, 3.0, Color32::from_rgb(70, 66, 62));
            let mut r1 = rect;
            r1.set_width(w1);
            pnt.rect_filled(r1, 3.0, theme::accent());
            let mut r2 = rect;
            r2.min.x += w1;
            r2.set_width(w2);
            pnt.rect_filled(r2, 0.0, Color32::from_rgb(220, 180, 60));
            if !p.activity.is_empty() {
                let bars: Vec<Bar> = p
                    .activity
                    .iter()
                    .enumerate()
                    .map(|(i, a)| {
                        Bar::new(i as f64, a.1 as f64)
                            .width(0.6)
                            .fill(Color32::from_rgb(120, 120, 120))
                    })
                    .collect();
                let ok: Vec<Bar> = p
                    .activity
                    .iter()
                    .enumerate()
                    .map(|(i, a)| Bar::new(i as f64, a.2 as f64).width(0.6).fill(theme::accent()))
                    .collect();
                Plot::new("drill_act")
                    .height(80.0)
                    .allow_drag(false)
                    .allow_zoom(false)
                    .allow_scroll(false)
                    .show_axes([false, true])
                    .show_grid(false)
                    .show(ui, |pu| {
                        pu.bar_chart(BarChart::new(bars));
                        pu.bar_chart(BarChart::new(ok));
                    });
                ui.label(
                    RichText::new("Drill 14 hari terakhir (abu-abu = dicoba, hijau = berhasil)")
                        .small()
                        .color(theme::dim()),
                );
            }
        }
    }

    fn progress_lessons(&mut self, ui: &mut egui::Ui) {
        let p = &self.progress;
        for c in &crate::content::content().courses {
            let done = c
                .lessons
                .iter()
                .filter(|l| p.lessons.contains(&format!("{}/{}", c.id, l.id)))
                .count();
            let n = c.lessons.len().max(1);
            let w = ui.available_width();
            ui.horizontal(|ui| {
                theme::cell(ui, w - 50.0, theme::medium(&c.title)).on_hover_text(&c.title);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(theme::small(format!("{}/{}", done, n)));
                });
            });
            theme::progress(ui, done as f32 / n as f32, w, theme::accent());
            ui.add_space(6.0);
        }
    }

    fn progress_openings(&mut self, ui: &mut egui::Ui) {
        let p = &self.progress;
        {
            if p.openings.is_empty() {
                ui.label(RichText::new("Belum ada partai di arsip.").color(theme::dim()));
            }
            let w = ui.available_width();
            let has_quiz = !p.quiz.is_empty();
            let fixed = 36.0 + 48.0 + 44.0 + if has_quiz { 40.0 } else { 0.0 };
            let gaps = if has_quiz { 4.0 } else { 3.0 } * 8.0;
            let name_w = (w - fixed - gaps).max(80.0);
            let row = |ui: &mut egui::Ui, cells: [RichText; 5]| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    let [a, b, c, d, e] = cells;
                    theme::cell(ui, name_w, a);
                    theme::cell(ui, 36.0, b);
                    theme::cell(ui, 48.0, c);
                    theme::cell(ui, 44.0, d);
                    if has_quiz {
                        theme::cell(ui, 40.0, e);
                    }
                });
            };
            let h = |t: &str| RichText::new(t).small().color(theme::dim());
            row(ui, [h("Pembukaan"), h("Partai"), h("M-S-K"), h("Akurasi"), h("Kuis")]);
            for o in p.openings.iter().take(12) {
                let q = p
                    .quiz
                    .iter()
                    .filter(|q| q.0.starts_with(&o.0))
                    .map(|q| q.2)
                    .fold(None, |a: Option<f64>, x| Some(a.map_or(x, |y| y.max(x))));
                row(
                    ui,
                    [
                        RichText::new(o.0.as_str()),
                        RichText::new(o.1.to_string()),
                        RichText::new(format!("{}-{}-{}", o.2, o.3, o.4)),
                        RichText::new(if o.5 > 0.0 { format!("{:.0}%", o.5) } else { "–".into() }),
                        RichText::new(q.map(|x| format!("{:.0}%", x)).unwrap_or_else(|| "–".into())),
                    ],
                );
            }
        }
    }

    fn progress_training_menu(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        {
            {
                    let items: [(&str, &str, fn() -> Act); 8] = [
                        (
                            "🔁 Drill kesalahanku",
                            "Posisi dari partaimu, spaced repetition",
                            || Act::Drill(None),
                        ),
                        (
                            "🎯 Latih posisi di Analisis",
                            "Mode 'Latih posisi ini' dengan petunjuk bertahap",
                            || Act::Tab(Tab::Analysis),
                        ),
                        (
                            "📖 Kuis pembukaan",
                            "Hafalkan varian dengan alasan tiap langkah",
                            || Act::LearnSection(Section::Openings),
                        ),
                        (
                            "♞ Middlegame & endgame",
                            "Pelajaran: kapan rokade, struktur pion, Lucena…",
                            || Act::LearnSection(Section::Courses),
                        ),
                        (
                            "♟ Main dengan pelatih",
                            "Peringatan ancaman + petunjuk bertahap",
                            || Act::PlayCoached,
                        ),
                        (
                            "★ Review partai",
                            "Review semua partai yang belum direview",
                            || Act::ReviewAll,
                        ),
                        ("📊 Statistik", "Kategori, motif, fase, situasi", || {
                            Act::Tab(Tab::Stats)
                        }),
                        ("📁 Arsip", "Buka/impor partai", || Act::Tab(Tab::Archive)),
                    ];
                    ui.spacing_mut().item_spacing.y = 6.0;
                    for (t, d, f) in items.iter() {
                        if theme::tile(ui, t, d).clicked() {
                            *act = Some(f());
                        }
                    }
                }
        }
    }
}

fn lesson_title(key: &str) -> String {
    let cont = crate::content::content();
    let mut parts = key.splitn(2, '/');
    let (c, l) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    cont.courses
        .iter()
        .find(|x| x.id == c)
        .and_then(|x| x.lessons.iter().find(|y| y.id == l))
        .map(|y| y.title.clone())
        .unwrap_or_else(|| key.to_string())
}
