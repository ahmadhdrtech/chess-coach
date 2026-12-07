//! Belajar › Jalur: unit belajar per fase sesuai rentang rating (dari Rapor + kurikulum),
//! antrian perbaikan (kesalahan lama, titik latihan, partai belum direview), dan duel Bayang.
//! Prinsip: sistem belajar dulu — setiap simpul di jalur adalah pelajaran/latihan nyata.

use eframe::egui::{self, RichText};

use crate::app::{App, Tab};
use crate::mascot::{Mood, Who};
use crate::theme;

struct Unit {
    key: &'static str,
    title: &'static str,
    who: Who,
    topic: String,
    lessons: Vec<String>,
}

enum Go {
    Lesson(String),
    Drill,
    Practice,
    Review,
    Openings(Option<String>),
    Duel(u32),
    Report,
}

fn lesson_title(key: &str) -> String {
    let cont = crate::content::content();
    let mut parts = key.splitn(2, '/');
    let (c, l) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    cont.courses
        .iter()
        .find(|x| x.id == c)
        .and_then(|co| co.lessons.iter().find(|x| x.id == l))
        .map(|x| x.title.clone())
        .unwrap_or_else(|| key.to_string())
}

impl App {
    pub fn ui_jalur(&mut self, ctx: &egui::Context) {
        if !self.learn.done_loaded {
            self.learn.done = self.db.as_ref().map(|d| d.lessons_done()).unwrap_or_default();
            self.learn.done_loaded = true;
        }
        // Rentang dari Rapor (bila ada partai direview); kalau belum, mulai dari rentang pemula
        if self.rapor.report.is_none() {
            if let Some(db) = self.db.as_ref() {
                let ms = crate::rapor::collect(db, 20);
                self.rapor.report = Some(crate::rapor::build(&ms));
            }
        }
        let report = self.rapor.report.clone().unwrap_or_default();
        let cur = crate::rapor::curriculum();
        if cur.bands.is_empty() {
            return;
        }
        let bi = if report.games > 0 { report.band } else { 0 };
        let band = &cur.bands[bi.min(cur.bands.len() - 1)];
        let next = &cur.bands[(bi + 1).min(cur.bands.len() - 1)];
        // Domain terlemah dari Rapor (untuk penanda "fokus")
        let weakest = report
            .domains
            .iter()
            .filter(|d| d.status != crate::rapor::Status::Kurang)
            .min_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal))
            .map(|d| d.key);
        // Pelajaran per domain: yang terlewat dari rentang di bawahmu dulu, lalu rentangmu, lalu
        // rentang berikutnya — jalur tidak pernah kosong dan celah dasar ikut tertutup.
        let done_now = self.learn.done.clone();
        let gather = |pick: &dyn Fn(&crate::rapor::Band) -> &Vec<String>| -> Vec<String> {
            let mut v: Vec<String> = Vec::new();
            for (i, b) in cur.bands.iter().enumerate() {
                if i > bi + 1 {
                    break;
                }
                for x in pick(b) {
                    let skip_done_low = i < bi && done_now.contains(x);
                    if !v.contains(x) && !skip_done_low {
                        v.push(x.clone());
                    }
                }
            }
            v
        };
        let units = vec![
            Unit { key: "opening", title: "Pembukaan", who: Who::Sri, topic: band.topics.opening.clone(), lessons: vec![] },
            Unit { key: "tactics", title: "Taktik", who: Who::Lompa, topic: band.topics.tactics.clone(), lessons: gather(&|b| &b.lessons.tactics) },
            Unit { key: "strategy", title: "Strategi", who: Who::Dirga, topic: band.topics.strategy.clone(), lessons: gather(&|b| &b.lessons.strategy) },
            Unit { key: "endgame", title: "Endgame", who: Who::Teguh, topic: band.topics.endgame.clone(), lessons: gather(&|b| &b.lessons.endgame) },
        ];
        let _ = next;
        // Antrian perbaikan
        let (drill_total, drill_due) = self.db.as_ref().map(|d| d.drill_counts()).unwrap_or((0, 0));
        let overdue: i64 = self
            .db
            .as_ref()
            .and_then(|d| {
                d.conn()
                    .query_row("SELECT COUNT(*) FROM drills WHERE due <= date('now','localtime','-7 days')", [], |r| r.get(0))
                    .ok()
            })
            .unwrap_or(0);
        let points = self.db.as_ref().map(crate::koleksi::list).unwrap_or_default();
        let points_due = points.iter().filter(|l| l.kind == crate::koleksi::Kind::Point && l.is_due()).count();
        let unreviewed = self.db.as_ref().map(|d| d.unreviewed_ids().len()).unwrap_or(0);
        // Repertoar (untuk unit pembukaan): pembukaan yang paling sering kamu mainkan
        let reps: Vec<crate::rapor::OpeningRow> = report.openings.iter().take(3).cloned().collect();
        let mut go: Option<Go> = None;
        let duel_level = ((band.min as f32 / 2900.0) * 20.0).round().clamp(1.0, 18.0) as u32;

        egui::SidePanel::right("jalur_side")
            .exact_width(theme::side_width(ctx).min(380.0))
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
                ui.spacing_mut().item_spacing.y = 8.0;
                if overdue > 0 {
                    egui::Frame::new()
                        .fill(p.sunken)
                        .stroke(egui::Stroke::new(1.0_f32, Who::Bayang.color()))
                        .corner_radius(10.0)
                        .inner_margin(egui::Margin::same(10))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            crate::mascot::speech(ui, Who::Bayang, Mood::Bertekad, 46.0, |ui| {
                                ui.label(theme::caps("Bayang").color(Who::Bayang.color()));
                                ui.label(RichText::new(format!(
                                    "\"{} kesalahanmu sudah lebih dari seminggu tak kau sentuh. Sekarang milikku — rebut kembali kalau berani.\"",
                                    overdue
                                )).italics().color(p.text));
                            });
                        });
                }
                ui.horizontal(|ui| {
                    ui.label(theme::caps("Antrian perbaikan"));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(theme::small(format!("{} item", drill_due as usize + points_due + unreviewed)));
                    });
                });
                let mut row = |ui: &mut egui::Ui, title: &str, note: &str, badge: Option<(String, egui::Color32)>, act: Go| {
                    let r = egui::Frame::new()
                        .fill(p.card)
                        .stroke(egui::Stroke::new(1.0_f32, p.border))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(10, 7))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal(|ui| {
                                ui.label(theme::medium(title));
                                if let Some((b, c)) = &badge {
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        theme::pill(ui, b, *c);
                                    });
                                }
                            });
                            ui.add(egui::Label::new(theme::small(note)).wrap());
                        })
                        .response
                        .interact(egui::Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    if r.clicked() {
                        go = Some(act);
                    }
                };
                row(
                    ui,
                    "Kesalahan dari partaimu",
                    &format!("{} posisi di drill · benar tanpa bantuan +12 XP", drill_total),
                    (drill_due > 0).then(|| (format!("{} jatuh tempo", drill_due), p.warn)),
                    Go::Drill,
                );
                row(
                    ui,
                    "Titik latihan (Koleksi)",
                    &format!("{} tersimpan · dipertahankan +15 XP", points.iter().filter(|l| l.kind == crate::koleksi::Kind::Point).count()),
                    (points_due > 0).then(|| (format!("{} jatuh tempo", points_due), p.warn)),
                    Go::Practice,
                );
                row(
                    ui,
                    "Partai belum direview",
                    "Review = sumber data Rapor · +15 XP per partai",
                    (unreviewed > 0).then(|| (format!("{}", unreviewed), p.info)),
                    Go::Review,
                );
                ui.add_space(4.0);
                ui.label(theme::small("Memperbaiki kesalahan memberi XP lebih besar daripada benar pertama kali. Petunjuk boleh dipakai, tetapi XP-nya hilang."));
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    if theme::primary_button(ui, "Lihat Rapor lengkap", ui.available_width()).clicked() {
                        go = Some(Go::Report);
                    }
                    let x = self.xp.unwrap_or_default();
                    ui.add_space(4.0);
                    crate::mascot::speech(ui, Who::Bidu, if x.today >= crate::xp::DAILY_GOAL { Mood::Pesta } else { Mood::Bertekad }, 54.0, |ui| {
                        ui.label(theme::bold(format!("Baris {} dari 8", x.progress.rank)));
                        ui.label(theme::small(format!(
                            "{} XP lagi menuju baris berikutnya. Hari ini {} / {} XP.",
                            (x.progress.need - x.progress.into).max(0),
                            x.today,
                            crate::xp::DAILY_GOAL
                        )));
                    });
                });
            });

        egui::CentralPanel::default().frame(theme::page_frame()).show(ctx, |ui| {
            let p = theme::pal();
            let est = if report.games > 0 {
                format!("Perkiraan ratingmu ≈ {:.0} ({} partai direview).", (report.elo / 10.0).round() * 10.0, report.games)
            } else {
                "Belum ada partai yang direview — jalur dimulai dari dasar. Review partai agar jalurnya menyesuaikan.".to_string()
            };
            theme::page_header(ui, &format!("Jalur belajar · {} ({}–{})", band.label, band.min, band.max), &est, |_| {});
            // Fokus minggu ini
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(theme::caps("Fokus"));
                    ui.add_space(6.0);
                    let focus = report
                        .conclusions
                        .first()
                        .cloned()
                        .unwrap_or_else(|| band.focus.clone());
                    ui.add(egui::Label::new(RichText::new(focus).color(p.text)).truncate());
                });
            });
            ui.add_space(12.0);
            let lessons_done = self.learn.done.clone();
            let row_h = ((ui.available_height() - 12.0) / 2.0).max(200.0);
            for rowi in 0..2usize {
            if rowi == 1 {
                ui.add_space(12.0);
            }
            theme::columns_h(ui, &[1.0, 1.0], 12.0, row_h, |ci, ui| {
                let i = rowi * 2 + ci;
                let u = &units[i];
                let focus = weakest == Some(u.key);
                let accent = u.who.color();
                theme::card_frame()
                    .stroke(egui::Stroke::new(if focus { 2.0 } else { 1.0 }, if focus { accent } else { p.border }))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.set_height(ui.available_height() - 26.0);
                        ui.horizontal(|ui| {
                            crate::mascot::show(ui, u.who, if focus { Mood::Bertekad } else { Mood::Senang }, 40.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                ui.label(theme::h3(u.title));
                                ui.label(theme::small(format!("bersama {}", u.who.name())));
                            });
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                // Duel Bayang: main lalu review
                                let r = ui
                                    .add(egui::Button::new(RichText::new("⚔ Duel Bayang").color(Who::Bayang.color())).small())
                                    .on_hover_text(format!("Main melawan engine level {} lalu REVIEW partainya — XP datang dari review, bukan dari bermain.", duel_level));
                                if r.clicked() {
                                    go = Some(Go::Duel(duel_level));
                                }
                            });
                        });
                        if focus {
                            theme::pill(ui, "Fokus dari Rapor", accent);
                        }
                        ui.add(egui::Label::new(theme::small(&u.topic)).wrap());
                        ui.add_space(6.0);
                        // Simpul jalur
                        let mut first_open = true;
                        let mut node = |ui: &mut egui::Ui, label: String, done: bool, act: Go| {
                            let now = !done && first_open;
                            if now {
                                first_open = false;
                            }
                            let (fill, fg, mark) = if done {
                                (p.accent, p.on_accent, "✓")
                            } else if now {
                                (p.warn, p.on_accent, "★")
                            } else {
                                (p.sunken, p.dim, "·")
                            };
                            let r = ui
                                .horizontal(|ui| {
                                    let (rect, _) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::hover());
                                    ui.painter().circle_filled(rect.center(), 11.0, fill);
                                    if now {
                                        ui.painter().circle_stroke(rect.center(), 13.5, egui::Stroke::new(2.0_f32, p.warn.gamma_multiply(0.4)));
                                    }
                                    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, mark, egui::FontId::proportional(13.0), fg);
                                    let w = ui.available_width();
                                    ui.allocate_ui_with_layout(egui::vec2(w, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        ui.add(egui::Label::new(if now { theme::bold(&label) } else if done { theme::sub(&label) } else { theme::medium(&label) }).truncate());
                                    });
                                })
                                .response
                                .interact(egui::Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text(&label);
                            if r.clicked() {
                                go = Some(act);
                            }
                        };
                        if u.key == "opening" {
                            if reps.is_empty() {
                                node(ui, "Prinsip pembukaan: pusat, kembangkan, rokade".into(), false, Go::Openings(None));
                            }
                            for o in &reps {
                                node(
                                    ui,
                                    format!("{} ({}-{}-{})", o.name, o.w, o.d, o.l),
                                    o.score_pct() >= 55.0 && o.games >= 2,
                                    Go::Openings(Some(o.name.clone())),
                                );
                            }
                            node(ui, "Jelajahi langkah & nama pembukaan".into(), false, Go::Openings(None));
                        } else {
                            // Tampilkan sekitar simpul berikutnya: 1 yang sudah selesai + 3 berikutnya
                            let next_i = u.lessons.iter().position(|l| !lessons_done.contains(l)).unwrap_or(u.lessons.len());
                            let from = next_i.saturating_sub(1);
                            let cap = if focus { 3 } else { 4 };
                            let shown: Vec<&String> = u.lessons.iter().skip(from).take(cap).collect();
                            if from > 0 {
                                ui.label(theme::small(format!("✓ {} pelajaran sebelumnya selesai", from)));
                            }
                            for l in shown {
                                node(ui, lesson_title(l), lessons_done.contains(l), Go::Lesson(l.clone()));
                            }
                            let rest = u.lessons.len().saturating_sub(from + cap);
                            if rest > 0 {
                                ui.label(theme::small(format!("+{} lagi di Middlegame & Endgame", rest)));
                            }
                        }
                    });
            });
            }
        });

        match go {
            Some(Go::Lesson(k)) => self.open_lesson(&k),
            Some(Go::Drill) => {
                self.learn.section = crate::ui_learn::Section::Drill;
            }
            Some(Go::Practice) => {
                self.play.started = false;
                self.play.start_from = 2;
                self.play.fold[0] = true;
                self.play.koleksi = None;
                self.tab = Tab::Play;
            }
            Some(Go::Review) => {
                let ids = self.db.as_ref().map(|d| d.unreviewed_ids()).unwrap_or_default();
                if !ids.is_empty() {
                    self.start_review(ids);
                }
                self.tab = Tab::Archive;
            }
            Some(Go::Openings(f)) => {
                self.learn.section = crate::ui_learn::Section::Openings;
                if let Some(f) = f {
                    self.learn.open_family(&f);
                }
            }
            Some(Go::Duel(level)) => {
                self.play.started = false;
                self.play.start_from = 0;
                self.play.level = level;
                self.play.show_commentary = true;
                self.play.threat_warning = true;
                self.settings.opp_varied = true;
                self.tab = Tab::Play;
                self.notify(format!("Duel Bayang: level {}. Setelah selesai, review partainya untuk XP.", level));
            }
            Some(Go::Report) => {
                self.rapor.view = 0;
                self.tab = Tab::Report;
            }
            None => {}
        }
    }
}
