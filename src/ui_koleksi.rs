//! Arsip › Koleksi: kelola variasi & titik latihan yang disimpan (judul, folder, catatan),
//! buka di Analisis, atau mainkan dari posisinya.

use eframe::egui::{self, RichText};
use shakmaty::{Chess, Color, Position};

use crate::app::{App, Tab};
use crate::board::BoardView;
use crate::koleksi::{self, Kind, SavedLine};
use crate::theme;

#[derive(Default)]
pub struct KoleksiState {
    pub items: Option<Vec<SavedLine>>,
    pub selected: Option<i64>,
    pub edit_title: String,
    pub edit_folder: String,
    pub edit_note: String,
    pub edit_for: Option<i64>,
    pub search: String,
    pub confirm_delete: bool,
}

impl App {
    pub fn ui_koleksi(&mut self, ctx: &egui::Context) {
        if self.koleksi.items.is_none() {
            self.koleksi.items = Some(self.db.as_ref().map(koleksi::list).unwrap_or_default());
        }
        let items = self.koleksi.items.clone().unwrap_or_default();
        let mut open_analysis: Option<SavedLine> = None;
        let mut play_from: Option<SavedLine> = None;
        let mut delete: Option<i64> = None;
        let mut save_meta = false;
        let mut set_kind: Option<(i64, Kind, Option<Color>)> = None;

        egui::CentralPanel::default().frame(theme::page_frame()).show(ctx, |ui| {
            let p = theme::pal();
            let n_point = items.iter().filter(|l| l.kind == Kind::Point).count();
            theme::page_header(
                ui,
                "Koleksi variasi",
                &format!("{} variasi · {} titik latihan — dari Analisis (☆ / ⚑) dan penjelajah pembukaan", items.len() - n_point, n_point),
                |ui| {
                    ui.add(egui::TextEdit::singleline(&mut self.koleksi.search).hint_text("🔍 Cari judul / folder / catatan").desired_width(240.0));
                },
            );
            if items.is_empty() {
                ui.add_space(30.0);
                ui.vertical_centered(|ui| {
                    crate::mascot::show(ui, crate::mascot::Who::Dirga, crate::mascot::Mood::Berpikir, 110.0);
                    ui.label(theme::h2("Koleksi masih kosong"));
                    ui.label(theme::sub("Di Analisis › Engine, tekan ☆ pada baris engine untuk menyimpan variasi beserta evaluasi & kedalamannya,\natau ⚑ untuk menyimpan posisi sebagai titik latihan."));
                });
                return;
            }
            let q = self.koleksi.search.to_lowercase();
            let shown: Vec<&SavedLine> = items
                .iter()
                .filter(|l| q.is_empty() || l.title.to_lowercase().contains(&q) || l.folder.to_lowercase().contains(&q) || l.note.to_lowercase().contains(&q))
                .collect();
            if self.koleksi.selected.is_none() {
                self.koleksi.selected = shown.first().map(|l| l.id);
            }
            theme::columns(ui, &[1.0, 1.35], 14.0, |i, ui| {
                if i == 0 {
                    theme::fill_section(ui, "Daftar", 0.0, |_| {}, |ui| {
                        let mut folder = String::new();
                        for l in &shown {
                            if l.folder != folder {
                                folder = l.folder.clone();
                                ui.add_space(4.0);
                                ui.label(theme::caps(if folder.is_empty() { "Tanpa folder" } else { folder.as_str() }));
                            }
                            let sel = self.koleksi.selected == Some(l.id);
                            let r = egui::Frame::new()
                                .fill(if sel { p.accent_soft } else { p.sunken })
                                .stroke(egui::Stroke::new(1.0_f32, if sel { p.accent } else { p.sunken }))
                                .corner_radius(8.0)
                                .inner_margin(egui::Margin::symmetric(8, 5))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        if let Some(s) = l.score {
                                            theme::eval_chip(ui, &s.display(), crate::analysis::win_pct_white(s) >= 50.0);
                                        }
                                        ui.add(egui::Label::new(theme::medium(&l.title)).truncate());
                                    });
                                    let mut meta = vec![if l.kind == Kind::Point { "⚑ titik latihan".to_string() } else { format!("{} langkah", l.moves.len()) }];
                                    if l.depth > 0 {
                                        meta.push(format!("d{}", l.depth));
                                    }
                                    if !l.note.is_empty() {
                                        meta.push("✎ catatan".into());
                                    }
                                    ui.label(theme::small(meta.join(" · ")));
                                })
                                .response
                                .interact(egui::Sense::click())
                                .on_hover_cursor(egui::CursorIcon::PointingHand);
                            if r.clicked() {
                                self.koleksi.selected = Some(l.id);
                                self.koleksi.confirm_delete = false;
                            }
                        }
                    });
                } else {
                    let Some(l) = items.iter().find(|l| Some(l.id) == self.koleksi.selected).cloned() else { return };
                    if self.koleksi.edit_for != Some(l.id) {
                        self.koleksi.edit_for = Some(l.id);
                        self.koleksi.edit_title = l.title.clone();
                        self.koleksi.edit_folder = l.folder.clone();
                        self.koleksi.edit_note = l.note.clone();
                    }
                    theme::fill_section(ui, "Detail", 0.0, |_| {}, |ui| {
                        let root = l.root();
                        ui.horizontal_top(|ui| {
                            let side = 200.0_f32.min(ui.available_width() * 0.42);
                            let view = BoardView { id: "koleksi_mini", flipped: l.side == Some(Color::Black), max_size: side, ..Default::default() };
                            view.show_pos(ui, &root);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                ui.label(theme::caps("Judul"));
                                ui.add(egui::TextEdit::singleline(&mut self.koleksi.edit_title).desired_width(f32::INFINITY));
                                ui.label(theme::caps("Folder"));
                                ui.add(egui::TextEdit::singleline(&mut self.koleksi.edit_folder).desired_width(f32::INFINITY));
                                ui.horizontal(|ui| {
                                    let mut k = l.kind.clone();
                                    if theme::seg(ui, &mut k, &[(Kind::Line, "Variasi"), (Kind::Point, "Titik latihan")]) {
                                        set_kind = Some((l.id, k, Some(root.turn())));
                                    }
                                });
                                if let Some(s) = l.score {
                                    ui.label(theme::small(format!(
                                        "{} · kedalaman {} · {} · disimpan {}",
                                        s.display(),
                                        l.depth,
                                        if l.engine.is_empty() { "-" } else { l.engine.as_str() },
                                        l.created.get(..10).unwrap_or("")
                                    )));
                                }
                                if l.kind == Kind::Point {
                                    ui.label(theme::small(format!(
                                        "Dilatih {}× · berikutnya {}",
                                        l.practiced,
                                        if l.is_due() { "hari ini".to_string() } else { l.due.clone() }
                                    )));
                                }
                            });
                        });
                        if !l.moves.is_empty() {
                            ui.add_space(6.0);
                            ui.label(theme::caps("Variasi"));
                            ui.add(egui::Label::new(RichText::new(l.line_text(40)).color(p.text)).wrap());
                            ui.add_space(4.0);
                            ui.label(theme::caps("Ujung variasi"));
                            for t in koleksi::describe_end(&l.end(), l.score) {
                                ui.label(theme::small(t));
                            }
                        }
                        ui.add_space(6.0);
                        ui.label(theme::caps("Catatanmu"));
                        ui.label(theme::small("Tulis kenapa posisi ini menarik dan apa rencananya — catatan pertama per variasi +5 XP."));
                        ui.add(
                            egui::TextEdit::multiline(&mut self.koleksi.edit_note)
                                .desired_rows(3)
                                .desired_width(f32::INFINITY)
                                .hint_text("mis. Remis karena struktur simetris; rencana Putih: Benteng ke kolom c…"),
                        );
                        ui.add_space(6.0);
                        ui.horizontal_wrapped(|ui| {
                            let changed = self.koleksi.edit_title != l.title || self.koleksi.edit_folder != l.folder || self.koleksi.edit_note != l.note;
                            if ui.add_enabled(changed, egui::Button::new(theme::bold("Simpan perubahan").color(p.on_accent)).fill(p.accent)).clicked() {
                                save_meta = true;
                            }
                            if ui.button("🔍 Buka di Analisis").clicked() {
                                open_analysis = Some(l.clone());
                            }
                            if ui.button("♟ Main dari sini").clicked() {
                                play_from = Some(l.clone());
                            }
                            if self.koleksi.confirm_delete {
                                if ui.button(RichText::new("Ya, hapus").color(p.danger)).clicked() {
                                    delete = Some(l.id);
                                }
                                if ui.button("Batal").clicked() {
                                    self.koleksi.confirm_delete = false;
                                }
                            } else if ui.button("🗑 Hapus").clicked() {
                                self.koleksi.confirm_delete = true;
                            }
                        });
                    });
                }
            });
        });

        if save_meta {
            if let (Some(id), Some(db)) = (self.koleksi.edit_for, self.db.as_ref()) {
                let had_note = items.iter().find(|l| l.id == id).map(|l| !l.note.trim().is_empty()).unwrap_or(false);
                koleksi::update_meta(db, id, self.koleksi.edit_folder.trim(), self.koleksi.edit_title.trim(), self.koleksi.edit_note.trim());
                self.koleksi.items = None;
                self.board.koleksi_index = None;
                self.play.koleksi = None;
                if !had_note && self.koleksi.edit_note.trim().chars().count() >= 20 {
                    self.gain(5, "catatan analisis ditulis", &format!("note:{}", id));
                } else {
                    self.notify("Perubahan disimpan.");
                }
            }
        }
        if let Some((id, k, side)) = set_kind {
            if let Some(db) = self.db.as_ref() {
                koleksi::set_kind(db, id, k, side);
            }
            self.koleksi.items = None;
            self.play.koleksi = None;
        }
        if let Some(id) = delete {
            if let Some(db) = self.db.as_ref() {
                koleksi::delete(db, id);
            }
            self.koleksi = KoleksiState::default();
            self.board.koleksi_index = None;
            self.play.koleksi = None;
            self.notify("Dihapus dari Koleksi.");
        }
        if let Some(l) = open_analysis {
            self.board.reset(l.start());
            for u in &l.prefix {
                let p: Chess = self.board.pos().clone();
                match crate::features::uci_to_move(&p, u) {
                    Some(m) => self.board.play(m),
                    None => break,
                }
            }
            let root = self.board.cur;
            for u in &l.moves {
                let p: Chess = self.board.pos().clone();
                match crate::features::uci_to_move(&p, u) {
                    Some(m) => self.board.play(m),
                    None => break,
                }
            }
            self.board.cur = root;
            self.board.panel = crate::ui_board::PanelTab::Analysis;
            self.board.flipped = l.side == Some(Color::Black);
            self.tab = Tab::Analysis;
        }
        if let Some(l) = play_from {
            self.play.start = l.start();
            self.play.prefix = l.prefix.clone();
            self.play.practice_id = if l.kind == Kind::Point { Some(l.id) } else { None };
            self.play.start_from = 0;
            self.play.goal = format!("Dari Koleksi: {}", l.title);
            let side = l.side.unwrap_or_else(|| l.root().turn());
            self.play.side_choice = if side == Color::White { crate::ui_play::SideChoice::White } else { crate::ui_play::SideChoice::Black };
            self.tab = Tab::Play;
            self.start_play_now();
        }
    }
}
