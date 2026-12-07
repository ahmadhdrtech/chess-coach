//! Belajar › Pembukaan › Penjelajah — gaya lichess.org/opening: POSISI DULU, NAMA MENYUSUL.
//! Pengguna memainkan langkah di papan (atau klik langkah berikutnya), melihat langkah teori yang
//! umum beserta seberapa "teoretis"-nya, dan nama pembukaan baru muncul ketika posisinya tercapai.
//! Dari sini bisa: mengulang baris (kuis), main melawan engine dari posisi ini, atau menyimpannya
//! sebagai titik latihan.

use eframe::egui::{self, Color32, RichText};
use shakmaty::{san::San, Chess, Color, Position};

use crate::app::{App, Tab};
use crate::board::{self, BoardEvent, BoardView, Movable};
use crate::features;
use crate::mascot::{Mood, Who};
use crate::openings;
use crate::theme;

/// Posisi populer untuk memulai (langkah UCI) — gambar papan kecil di halaman awal.
const POPULAR: [(&str, &[&str]); 8] = [
    ("1.e4 e5", &["e2e4", "e7e5"]),
    ("1.e4 c5", &["e2e4", "c7c5"]),
    ("1.e4 e6", &["e2e4", "e7e6"]),
    ("1.e4 c6", &["e2e4", "c7c6"]),
    ("1.d4 d5", &["d2d4", "d7d5"]),
    ("1.d4 Nf6", &["d2d4", "g8f6"]),
    ("1.c4", &["c2c4"]),
    ("1.Nf3", &["g1f3"]),
];
const THUMB_IDS: [&str; 8] = ["th0", "th1", "th2", "th3", "th4", "th5", "th6", "th7"];

fn positions(path: &[String]) -> Vec<(Chess, Option<shakmaty::Move>)> {
    let mut v = vec![(Chess::default(), None)];
    let mut p = Chess::default();
    for u in path {
        match features::uci_to_move(&p, u) {
            Some(m) => {
                p.play_unchecked(&m);
                v.push((p.clone(), Some(m)));
            }
            None => break,
        }
    }
    v
}

impl App {
    pub fn learn_explorer(&mut self, ctx: &egui::Context) {
        let book = openings::book();
        let seq = positions(&self.learn.ex_path);
        self.learn.ex_path.truncate(seq.len() - 1);
        let ply = self.learn.ex_ply.min(seq.len() - 1);
        self.learn.ex_ply = ply;
        let (pos, last) = seq[ply].clone();
        if !crate::coach::typing(ctx) {
            ctx.input(|i| {
                if i.key_pressed(egui::Key::ArrowLeft) && ply > 0 {
                    self.learn.ex_ply = ply - 1;
                }
                if i.key_pressed(egui::Key::ArrowRight) && ply + 1 < seq.len() {
                    self.learn.ex_ply = ply + 1;
                }
                if i.key_pressed(egui::Key::Home) {
                    self.learn.ex_ply = 0;
                }
            });
        }
        // Statistik partai pengguna sendiri (dibangun sekali per jumlah partai)
        let count = self.db.as_ref().map(|d| d.game_count()).unwrap_or(0);
        if self.learn.ex_local.as_ref().map(|(n, _)| *n != count).unwrap_or(true) {
            let games = self.db.as_ref().map(|d| d.all_pgns()).unwrap_or_default();
            self.learn.ex_local = Some((count, crate::explorer::LocalIndex::build(&games, crate::explorer::Side::All)));
        }
        let mine = self.learn.ex_local.as_ref().map(|(_, idx)| idx.lookup(&pos)).unwrap_or_default();
        let kids = book.children(&pos).to_vec();
        let total: u32 = kids.iter().map(|c| c.lines).sum::<u32>().max(1);
        // Nama: tepat di posisi ini, atau nama terakhir di jalur
        let here = book.at(&pos).cloned();
        let path_pos: Vec<Chess> = seq[..=ply].iter().map(|(p, _)| p.clone()).collect();
        let last_named = book.identify(&path_pos).map(|(o, i)| (o.clone(), i));
        let in_book = ply == 0 || book.contains(&pos);

        let mut play_uci: Option<String> = None;
        let mut goto_ply: Option<usize> = None;
        let mut set_path: Option<Vec<String>> = None;
        let mut act_quiz: Option<usize> = None;
        let mut act_play = false;
        let mut act_save = false;
        let mut to_list = false;

        egui::SidePanel::right("learn_ex_panel")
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
                // Tombol aksi di bawah (selalu terlihat)
                egui::TopBottomPanel::bottom("learn_ex_actions")
                    .show_separator_line(false)
                    .frame(egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 0, top: 8, bottom: 0 }))
                    .show_inside(ui, |ui| {
                        let w = (ui.available_width() - 12.0) / 3.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            let named = here.as_ref().and_then(|o| book.list.iter().position(|x| x.name == o.name && x.ucis == o.ucis));
                            if ui
                                .add_enabled(named.is_some(), egui::Button::new(theme::bold("↻ Ulangi baris ini").color(p.on_accent)).fill(p.accent).min_size(egui::vec2(w, 32.0)))
                                .on_hover_text("Kuis: mainkan sendiri langkah-langkah baris ini dari awal sampai posisi ini")
                                .on_disabled_hover_text("Tersedia di posisi yang punya nama pembukaan")
                                .clicked()
                            {
                                act_quiz = named;
                            }
                            if ui
                                .add_enabled(ply > 0, egui::Button::new(theme::medium("♟ Main dari sini")).min_size(egui::vec2(w, 32.0)))
                                .on_hover_text("Main melawan engine mulai dari posisi ini")
                                .clicked()
                            {
                                act_play = true;
                            }
                            if ui
                                .add_enabled(ply > 0, egui::Button::new(theme::medium("⚑ Titik latihan")).min_size(egui::vec2(w, 32.0)))
                                .on_hover_text("Simpan ke Koleksi; muncul di Main › Mulai dari › Titik latihan")
                                .clicked()
                            {
                                act_save = true;
                            }
                        });
                    });
                egui::CentralPanel::default().frame(egui::Frame::new()).show_inside(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("learn_ex_scroll").auto_shrink([false, false]).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        ui.horizontal(|ui| {
                            ui.label(theme::h2("Pembukaan"));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.button("Daftar nama ▸").on_hover_text("Cari pembukaan berdasarkan nama / kode ECO").clicked() {
                                    to_list = true;
                                }
                            });
                        });
                        // Jejak langkah
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = egui::vec2(4.0, 4.0);
                            if theme::chip(ui, "⟲ Awal", ply == 0, None).clicked() {
                                goto_ply = Some(0);
                            }
                            for (i, (bp, m)) in seq.iter().enumerate().skip(1) {
                                let Some(m) = m else { continue };
                                let before = &seq[i - 1].0;
                                let san = San::from_move(before, m).to_string();
                                let label = if before.turn() == Color::White {
                                    format!("{}.{}", before.fullmoves(), san)
                                } else {
                                    san
                                };
                                let _ = bp;
                                if theme::chip(ui, &label, i == ply, None).clicked() {
                                    goto_ply = Some(i);
                                }
                            }
                        });
                        // Nama (muncul setelah posisinya tercapai)
                        theme::card_frame().show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            match (&here, &last_named) {
                                (Some(o), _) => {
                                    let fam = crate::content::content().family_for(&o.name).cloned();
                                    crate::mascot::speech(ui, Who::Sri, Mood::Senang, 46.0, |ui| {
                                        ui.horizontal_wrapped(|ui| {
                                            ui.label(theme::h3(&o.name));
                                            ui.label(theme::small(&o.eco));
                                        });
                                        match fam {
                                            Some(f) => {
                                                ui.add(egui::Label::new(theme::small(&f.idea)).wrap());
                                            }
                                            None => {
                                                ui.label(theme::small("Posisi ini punya nama. Ulangi barisnya beberapa kali sampai langkahnya terasa wajar."));
                                            }
                                        }
                                    });
                                }
                                (None, Some((o, i))) if *i > 0 && in_book => {
                                    crate::mascot::speech(ui, Who::Sri, Mood::Berpikir, 46.0, |ui| {
                                        ui.label(theme::medium(format!("Masih dalam {}", o.name)));
                                        ui.label(theme::small("Lanjutkan — nama varian berikutnya muncul ketika posisinya tercapai."));
                                    });
                                }
                                _ if ply == 0 => {
                                    crate::mascot::speech(ui, Who::Sri, Mood::Senang, 46.0, |ui| {
                                        ui.label(theme::medium("Mulai dari posisi, bukan dari nama."));
                                        ui.label(theme::small("Mainkan langkah di papan atau pilih langkah di bawah. Namanya akan muncul sendiri — hafal karena sering melihat, bukan karena menghafal daftar."));
                                    });
                                }
                                _ => {
                                    crate::mascot::speech(ui, Who::Sri, Mood::Cemas, 46.0, |ui| {
                                        ui.label(theme::medium("Di luar buku teori"));
                                        ui.label(theme::small("Langkah ini tidak ada di 3.800 varian bernama. Bukan berarti salah — cek di Analisis apa kata engine."));
                                    });
                                }
                            }
                        });
                        // Posisi populer (halaman awal)
                        if ply == 0 {
                            ui.label(theme::caps("Mulai dari posisi populer"));
                            let tw = ((ui.available_width() - 3.0 * 8.0) / 4.0).floor();
                            for row in 0..2 {
                                ui.horizontal(|ui| {
                                    ui.spacing_mut().item_spacing.x = 8.0;
                                    for col in 0..4 {
                                        let k = row * 4 + col;
                                        let (label, ucis) = POPULAR[k];
                                        let path: Vec<String> = ucis.iter().map(|s| s.to_string()).collect();
                                        let bp = positions(&path).last().map(|x| x.0.clone()).unwrap_or_default();
                                        ui.vertical(|ui| {
                                            ui.spacing_mut().item_spacing.y = 2.0;
                                            let view = BoardView { id: THUMB_IDS[k], max_size: tw, ..Default::default() };
                                            let ev = view.show_pos(ui, &bp);
                                            let clicked = ev.iter().any(|e| matches!(e, BoardEvent::Click(_) | BoardEvent::Pick(_)));
                                            if ui.add(egui::Label::new(theme::small(label)).sense(egui::Sense::click())).clicked() || clicked {
                                                set_path = Some(path.clone());
                                            }
                                        });
                                    }
                                });
                            }
                        }
                        // Langkah berikutnya
                        if !kids.is_empty() {
                            ui.horizontal(|ui| {
                                ui.label(theme::caps("Langkah berikutnya"));
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    ui.label(theme::small("varian teori · partaimu"));
                                });
                            });
                            let w = ui.available_width();
                            let (mw, bw, cw, yw) = (58.0, 70.0, 34.0, 30.0);
                            let nw = (w - mw - bw - cw - yw - 4.0 * 6.0).max(60.0);
                            let mut sorted = kids.clone();
                            sorted.sort_by(|a, b| b.lines.cmp(&a.lines));
                            for c in sorted.iter().take(if ply == 0 { 5 } else { 9 }) {
                                let child_name = c.name.as_ref().map(|n| n.split(':').next_back().unwrap_or(n).trim().to_string()).unwrap_or_default();
                                let my = mine.moves.iter().find(|m| m.uci == c.uci).map(|m| m.total()).unwrap_or(0);
                                let num = crate::explain::numbered(&pos, &c.san);
                                let r = egui::Frame::new()
                                    .fill(p.card)
                                    .corner_radius(6.0)
                                    .inner_margin(egui::Margin::symmetric(6, 4))
                                    .show(ui, |ui| {
                                        ui.horizontal(|ui| {
                                            ui.spacing_mut().item_spacing.x = 6.0;
                                            theme::cell(ui, mw, theme::bold(&num));
                                            theme::cell(ui, nw, theme::small(&child_name));
                                            let (rect, _) = ui.allocate_exact_size(egui::vec2(bw, 8.0), egui::Sense::hover());
                                            ui.painter().rect_filled(rect, 4.0, p.sunken);
                                            let mut f = rect;
                                            f.set_width(rect.width() * (c.lines as f32 / total as f32).clamp(0.04, 1.0));
                                            ui.painter().rect_filled(f, 4.0, p.accent);
                                            theme::cell(ui, cw, theme::small(format!("{}", c.lines)));
                                            theme::cell(ui, yw, if my > 0 { RichText::new(format!("{}", my)).color(p.info) } else { theme::small("–") });
                                        });
                                    })
                                    .response
                                    .interact(egui::Sense::click())
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .on_hover_text(format!(
                                        "{}{} · {} varian bernama lewat langkah ini{}",
                                        num,
                                        c.name.as_ref().map(|n| format!(" → {}", n)).unwrap_or_default(),
                                        c.lines,
                                        if my > 0 { format!(" · {} partaimu", my) } else { String::new() }
                                    ));
                                if r.clicked() {
                                    play_uci = Some(c.uci.clone());
                                }
                            }
                            ui.label(theme::small("Bar = seberapa banyak teori bercabang dari langkah itu (banyak varian bernama ≈ sering dimainkan & dipelajari). Popularitas asli ada di Analisis › Jelajah dengan token Lichess."));
                        } else if ply > 0 {
                            ui.label(theme::small("Tidak ada langkah teori lanjutan dari posisi ini."));
                        }
                    });
                });
            });

        // Papan
        egui::CentralPanel::default().show(ctx, |ui| {
            let side = board::board_side(ui, 0.0, 30.0, 860.0);
            let mut arrows = Vec::new();
            let mut sorted = kids.clone();
            sorted.sort_by(|a, b| b.lines.cmp(&a.lines));
            let cols = [
                Color32::from_rgba_unmultiplied(90, 170, 60, 170),
                Color32::from_rgba_unmultiplied(70, 140, 220, 150),
                Color32::from_rgba_unmultiplied(235, 150, 60, 140),
            ];
            for (i, c) in sorted.iter().take(3).enumerate() {
                if let Some(a) = board::uci_arrow(&pos, &c.uci, cols[i]) {
                    arrows.push(a);
                }
            }
            let view = BoardView {
                id: "learn_explorer",
                flipped: self.learn.flipped,
                last_move: last.as_ref().map(board::move_squares),
                selected: self.learn.selected,
                targets: self.learn.selected.map(|s| board::legal_targets(&pos, s)).unwrap_or_default(),
                arrows,
                movable: Movable::Color(pos.turn()),
                max_size: side,
                ..Default::default()
            };
            let pad = board::center_pad(ui, side, 0.0, 0.0);
            let events = ui
                .horizontal(|ui| {
                    ui.add_space(pad);
                    view.show_pos(ui, &pos)
                })
                .inner;
            for ev in events {
                let tried = match ev {
                    BoardEvent::Pick(sq) => {
                        self.learn.selected = Some(sq);
                        None
                    }
                    BoardEvent::Drop { from, to } => board::find_move(&pos, from, to),
                    BoardEvent::Click(sq) => match self.learn.selected {
                        Some(from) => {
                            let m = board::find_move(&pos, from, sq);
                            if m.is_none() {
                                self.learn.selected = if pos.board().color_at(sq) == Some(pos.turn()) { Some(sq) } else { None };
                            }
                            m
                        }
                        None => {
                            if pos.board().color_at(sq) == Some(pos.turn()) {
                                self.learn.selected = Some(sq);
                            }
                            None
                        }
                    },
                    _ => None,
                };
                if let Some(m) = tried {
                    self.learn.selected = None;
                    play_uci = Some(features::move_to_uci(&m));
                }
            }
            ui.horizontal(|ui| {
                ui.add_space(pad);
                if ui.button("⇅ Balik papan").clicked() {
                    self.learn.flipped = !self.learn.flipped;
                }
                ui.label(theme::small("← → untuk menelusuri langkah · klik langkah di kanan atau mainkan di papan"));
            });
        });

        // --- Terapkan aksi ---
        if let Some(u) = play_uci {
            self.learn.ex_path.truncate(ply);
            self.learn.ex_path.push(u);
            self.learn.ex_ply = ply + 1;
        }
        if let Some(i) = goto_ply {
            self.learn.ex_ply = i;
        }
        if let Some(p) = set_path {
            self.learn.ex_ply = p.len();
            self.learn.ex_path = p;
        }
        if to_list {
            self.learn.ex_mode = 1;
        }
        if let Some(i) = act_quiz {
            self.learn.opening = Some(i);
            let side = pos.turn().other();
            self.learn.quiz = true;
            self.learn.quiz_side = Some(side);
            self.learn.flipped = side == Color::Black;
            self.learn.var_ply = if side == Color::White { 0 } else { 1 };
            self.learn.quiz_msg.clear();
            self.learn.quiz_score = (0, 0);
            self.learn.quiz_recorded = false;
        }
        let path: Vec<String> = self.learn.ex_path.iter().take(ply).cloned().collect();
        if act_play {
            self.play.start = Chess::default();
            self.play.prefix = path.clone();
            self.play.practice_id = None;
            self.play.start_from = 0;
            self.play.goal = format!(
                "Dari penjelajah pembukaan: {}",
                last_named.as_ref().map(|(o, _)| o.name.clone()).unwrap_or_else(|| "posisi kustom".into())
            );
            self.play.side_choice = if pos.turn() == Color::White { crate::ui_play::SideChoice::White } else { crate::ui_play::SideChoice::Black };
            self.tab = Tab::Play;
            self.start_play_now();
        }
        if act_save {
            let Some(db) = self.db.as_ref() else { return };
            let start = Chess::default();
            let title = last_named
                .as_ref()
                .map(|(o, _)| if o.variation.is_empty() { o.family.clone() } else { o.variation.clone() })
                .unwrap_or_else(|| "Posisi pembukaan".into());
            let l = crate::koleksi::SavedLine {
                id: 0,
                folder: crate::koleksi::default_folder(&start, &path),
                title: format!("{} · langkah {}", title, pos.fullmoves()),
                start_fen: features::fen_of(&start),
                prefix: path,
                moves: vec![],
                kind: crate::koleksi::Kind::Point,
                side: Some(pos.turn()),
                score: None,
                depth: 0,
                engine: String::new(),
                note: String::new(),
                created: String::new(),
                practiced: 0,
                streak: 0,
                due: String::new(),
            };
            match crate::koleksi::save(db, &l) {
                Ok(_) => {
                    self.board.koleksi_index = None;
                    self.play.koleksi = None;
                    self.notify("⚑ Titik latihan disimpan — ada di Main › Mulai dari › Titik latihan.");
                }
                Err(e) => self.notify(format!("Gagal menyimpan: {}", e)),
            }
        }
    }
}
