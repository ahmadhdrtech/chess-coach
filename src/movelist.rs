//! Daftar langkah compact ala chess.com: satu baris = nomor · langkah Putih · langkah Hitam,
//! tinggi tetap dengan scroll, otomatis menggulir ke langkah aktif. Variasi ditampilkan
//! sebagai baris sisipan kecil di bawah baris tempat variasi itu bercabang.

use eframe::egui::{self, Color32, FontId, RichText, Sense};

use crate::theme;

#[derive(Clone)]
pub struct Cell {
    /// Kunci yang dikembalikan saat diklik (id node / ply)
    pub key: usize,
    pub san: String,
    pub color: Option<Color32>,
}

#[derive(Clone)]
pub enum Token {
    Move(Cell),
    Text(String),
}

#[derive(Clone, Default)]
pub struct Row {
    pub num: u32,
    pub white: Option<Cell>,
    pub black: Option<Cell>,
    /// Variasi yang bercabang di baris ini
    pub sub: Vec<Vec<Token>>,
}

const ROW_H: f32 = 26.0;
const NUM_W: f32 = 44.0;

fn cell_ui(
    ui: &mut egui::Ui,
    c: Option<&Cell>,
    width: f32,
    selected: Option<usize>,
    clicked: &mut Option<usize>,
    scroll: bool,
) {
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(width, ROW_H - 4.0),
        if c.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    let Some(c) = c else {
        ui.painter().text(
            rect.left_center() + egui::vec2(8.0, 0.0),
            egui::Align2::LEFT_CENTER,
            "…",
            FontId::proportional(14.0),
            theme::TEXT_DIM,
        );
        return;
    };
    let sel = selected == Some(c.key);
    if sel {
        ui.painter()
            .rect_filled(rect, 4.0, Color32::from_rgb(0x4b, 0x48, 0x47));
        ui.painter().line_segment(
            [
                rect.left_bottom() + egui::vec2(2.0, 0.0),
                rect.right_bottom() - egui::vec2(2.0, 0.0),
            ],
            egui::Stroke::new(2.0_f32, theme::GREEN),
        );
        if scroll {
            resp.scroll_to_me(Some(egui::Align::Center));
        }
    } else if resp.hovered() {
        ui.painter()
            .rect_filled(rect, 4.0, Color32::from_rgb(0x3a, 0x38, 0x35));
    }
    let col = c.color.unwrap_or(if sel {
        Color32::WHITE
    } else {
        Color32::from_rgb(0xe6, 0xe6, 0xe6)
    });
    ui.painter().text(
        rect.left_center() + egui::vec2(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        &c.san,
        FontId::proportional(14.5),
        col,
    );
    if resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .clicked()
    {
        *clicked = Some(c.key);
    }
}

/// Tampilkan tabel langkah. Mengembalikan kunci yang diklik.
pub fn show(
    ui: &mut egui::Ui,
    id: &str,
    rows: &[Row],
    selected: Option<usize>,
    height: f32,
) -> Option<usize> {
    let mut clicked = None;
    // Gulir hanya saat langkah aktif berubah (agar pengguna tetap bisa menggulir bebas)
    let mem_id = egui::Id::new(("movelist_sel", id));
    let prev: Option<usize> = ui.data(|d| d.get_temp(mem_id)).flatten();
    let scroll = prev != selected;
    ui.data_mut(|d| d.insert_temp(mem_id, selected));
    egui::Frame::new()
        .fill(theme::PANEL_HEAD)
        .corner_radius(4.0)
        .inner_margin(egui::Margin::symmetric(4, 4))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if rows.is_empty() {
                ui.label(RichText::new("Belum ada langkah.").color(theme::TEXT_DIM));
                return;
            }
            egui::ScrollArea::vertical()
                .id_salt(("movelist", id))
                .max_height(height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                    let w = ui.available_width();
                    let cell_w = ((w - NUM_W) / 2.0).min(140.0);
                    for (i, r) in rows.iter().enumerate() {
                        let (row_rect, _) =
                            ui.allocate_exact_size(egui::vec2(w, ROW_H), Sense::hover());
                        if i % 2 == 1 {
                            ui.painter().rect_filled(
                                row_rect,
                                0.0,
                                Color32::from_rgb(0x23, 0x22, 0x1f),
                            );
                        }
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(row_rect)
                                .layout(egui::Layout::left_to_right(egui::Align::Center)),
                        );
                        child.spacing_mut().item_spacing = egui::vec2(0.0, 0.0);
                        let (nr, _) =
                            child.allocate_exact_size(egui::vec2(NUM_W, ROW_H), Sense::hover());
                        child.painter().text(
                            nr.left_center() + egui::vec2(8.0, 0.0),
                            egui::Align2::LEFT_CENTER,
                            format!("{}.", r.num),
                            FontId::proportional(13.5),
                            theme::TEXT_DIM,
                        );
                        cell_ui(
                            &mut child,
                            r.white.as_ref(),
                            cell_w,
                            selected,
                            &mut clicked,
                            scroll,
                        );
                        if r.black.is_some() || r.white.is_none() {
                            cell_ui(
                                &mut child,
                                r.black.as_ref(),
                                cell_w,
                                selected,
                                &mut clicked,
                                scroll,
                            );
                        }
                        for line in &r.sub {
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing = egui::vec2(4.0, 2.0);
                                ui.add_space(NUM_W - 8.0);
                                for t in line {
                                    match t {
                                        Token::Text(s) => {
                                            ui.label(
                                                RichText::new(s).small().color(theme::TEXT_DIM),
                                            );
                                        }
                                        Token::Move(c) => {
                                            let sel = selected == Some(c.key);
                                            let rt = RichText::new(&c.san).small().color(if sel {
                                                Color32::WHITE
                                            } else {
                                                c.color.unwrap_or(Color32::from_rgb(140, 175, 215))
                                            });
                                            let resp = ui.selectable_label(sel, rt);
                                            if sel && scroll {
                                                resp.scroll_to_me(Some(egui::Align::Center));
                                            }
                                            if resp.clicked() {
                                                clicked = Some(c.key);
                                            }
                                        }
                                    }
                                }
                            });
                            ui.add_space(2.0);
                        }
                    }
                });
        });
    clicked
}

/// Baris dari daftar SAN berurutan (partai / review). `key` = ply (1-based).
/// `first_black` = langkah pertama dimainkan Hitam; `base` = nomor langkah awal.
pub fn rows_from_sans(
    sans: &[(String, Option<Color32>)],
    first_black: bool,
    base: u32,
) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    for (i, (san, col)) in sans.iter().enumerate() {
        let k = i + first_black as usize;
        let num = base + (k / 2) as u32;
        let cell = Cell {
            key: i + 1,
            san: san.clone(),
            color: *col,
        };
        if k % 2 == 0 {
            rows.push(Row {
                num,
                white: Some(cell),
                ..Default::default()
            });
        } else {
            match rows.last_mut() {
                Some(r) if r.num == num && r.black.is_none() => r.black = Some(cell),
                _ => rows.push(Row {
                    num,
                    black: Some(cell),
                    ..Default::default()
                }),
            }
        }
    }
    rows
}
