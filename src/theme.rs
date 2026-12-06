//! Tema visual: gelap dengan aksen hijau dan papan hijau-krem (tata letak mirip chess.com),
//! plus komponen kecil yang dipakai di semua halaman.

use std::sync::atomic::{AtomicU8, Ordering};

use eframe::egui::{self, Color32, CornerRadius, FontId, RichText, Stroke, TextStyle};

use crate::app::Settings;

pub const BG: Color32 = Color32::from_rgb(0x31, 0x2e, 0x2b);
pub const NAV_BG: Color32 = Color32::from_rgb(0x26, 0x24, 0x21);
pub const PANEL: Color32 = Color32::from_rgb(0x26, 0x25, 0x22);
pub const PANEL_HEAD: Color32 = Color32::from_rgb(0x1f, 0x1e, 0x1b);
pub const CARD: Color32 = Color32::from_rgb(0x3c, 0x3a, 0x37);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x4a, 0x47, 0x44);
pub const GREEN: Color32 = Color32::from_rgb(0x81, 0xb6, 0x4c);
pub const GREEN_HOVER: Color32 = Color32::from_rgb(0x95, 0xc8, 0x5e);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0xba, 0xba, 0xba);

static BOARD_THEME: AtomicU8 = AtomicU8::new(0);

pub fn board_light() -> Color32 {
    match BOARD_THEME.load(Ordering::Relaxed) {
        1 => Color32::from_rgb(240, 217, 181),
        _ => Color32::from_rgb(0xeb, 0xec, 0xd0),
    }
}

pub fn board_dark() -> Color32 {
    match BOARD_THEME.load(Ordering::Relaxed) {
        1 => Color32::from_rgb(181, 136, 99),
        _ => Color32::from_rgb(0x73, 0x95, 0x52),
    }
}

pub fn apply(ctx: &egui::Context, s: &Settings) {
    BOARD_THEME.store(s.board_theme, Ordering::Relaxed);
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = PANEL;
    v.extreme_bg_color = PANEL_HEAD;
    v.faint_bg_color = Color32::from_rgb(0x2b, 0x29, 0x26);
    v.selection.bg_fill = Color32::from_rgb(0x5d, 0x86, 0x35);
    v.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    v.hyperlink_color = GREEN_HOVER;
    v.window_corner_radius = CornerRadius::same(8);
    v.widgets.noninteractive.bg_fill = PANEL;
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xdd, 0xdd, 0xdd));
    v.widgets.inactive.weak_bg_fill = CARD;
    v.widgets.inactive.bg_fill = CARD;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, Color32::from_rgb(0xee, 0xee, 0xee));
    v.widgets.hovered.weak_bg_fill = CARD_HOVER;
    v.widgets.hovered.bg_fill = CARD_HOVER;
    v.widgets.active.weak_bg_fill = Color32::from_rgb(0x56, 0x53, 0x50);
    for w in [
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
    ] {
        w.corner_radius = CornerRadius::same(5);
    }
    ctx.set_visuals(v);
    ctx.style_mut(|st| {
        st.spacing.button_padding = egui::vec2(10.0, 5.0);
        st.spacing.item_spacing = egui::vec2(8.0, 6.0);
        st.text_styles
            .insert(TextStyle::Body, FontId::proportional(14.5));
        st.text_styles
            .insert(TextStyle::Button, FontId::proportional(14.5));
        st.text_styles
            .insert(TextStyle::Heading, FontId::proportional(20.0));
        st.text_styles
            .insert(TextStyle::Small, FontId::proportional(12.0));
    });
}

/// Item navigasi samping (ikon + label), disorot saat aktif.
pub fn nav_item(ui: &mut egui::Ui, icon: &str, label: &str, selected: bool) -> egui::Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 38.0), egui::Sense::click());
    let bg = if selected {
        Color32::from_rgb(0x1b, 0x1a, 0x18)
    } else if resp.hovered() {
        Color32::from_rgb(0x30, 0x2e, 0x2b)
    } else {
        Color32::TRANSPARENT
    };
    let p = ui.painter();
    p.rect_filled(rect, 6.0, bg);
    p.text(
        rect.left_center() + egui::vec2(12.0, 0.0),
        egui::Align2::LEFT_CENTER,
        icon,
        FontId::proportional(18.0),
        Color32::WHITE,
    );
    p.text(
        rect.left_center() + egui::vec2(42.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        FontId::proportional(15.5),
        if selected {
            Color32::WHITE
        } else {
            Color32::from_rgb(0xdd, 0xdd, 0xdd)
        },
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tombol hijau besar (aksi utama), seperti tombol "Play"/"Game Review".
pub fn primary_button(ui: &mut egui::Ui, text: &str, width: f32) -> egui::Response {
    let h = 44.0;
    let w = if width > 0.0 {
        width
    } else {
        ui.available_width()
    };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), egui::Sense::click());
    let fill = if resp.hovered() { GREEN_HOVER } else { GREEN };
    let p = ui.painter();
    p.rect_filled(
        rect.translate(egui::vec2(0.0, 3.0)),
        8.0,
        Color32::from_rgb(0x45, 0x75, 0x30),
    );
    p.rect_filled(rect, 8.0, fill);
    p.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        FontId::proportional(18.0),
        Color32::WHITE,
    );
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tombol abu-abu lebar.
pub fn wide_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add_sized(
        [ui.available_width(), 34.0],
        egui::Button::new(RichText::new(text).size(15.0)),
    )
}

/// Judul panel kanan (bar gelap).
pub fn panel_header(ui: &mut egui::Ui, title: &str) {
    egui::Frame::new()
        .fill(PANEL_HEAD)
        .inner_margin(egui::Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new(title)
                        .size(17.0)
                        .strong()
                        .color(Color32::WHITE),
                );
            });
        });
}

/// Tab di bawah header panel.
pub fn tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, items: &[(T, &str)]) {
    let n = items.len().max(1) as f32;
    let w = ui.available_width() / n;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        for (t, label) in items {
            let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 36.0), egui::Sense::click());
            let sel = *current == *t;
            let p = ui.painter();
            p.rect_filled(rect, 0.0, if sel { PANEL } else { PANEL_HEAD });
            if sel {
                p.line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    Stroke::new(3.0_f32, GREEN),
                );
            }
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                *label,
                FontId::proportional(14.5),
                if sel { Color32::WHITE } else { TEXT_DIM },
            );
            if resp.clicked() {
                *current = *t;
            }
        }
    });
}

/// Kartu dengan latar sedikit lebih terang.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(CARD)
        .corner_radius(6.0)
        .inner_margin(egui::Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Tombol & kotak centang harus kontras dengan latar kartu
            let v = ui.visuals_mut();
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0x57, 0x54, 0x50);
            v.widgets.inactive.bg_fill = Color32::from_rgb(0x57, 0x54, 0x50);
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x66, 0x63, 0x5f);
            v.widgets.hovered.bg_fill = Color32::from_rgb(0x66, 0x63, 0x5f);
            add(ui)
        })
        .inner
}

/// Gelembung "Pelatih" (coach) untuk penjelasan.
pub fn coach_bubble<R>(
    ui: &mut egui::Ui,
    accent: Color32,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::new()
        .fill(Color32::from_rgb(0xf4, 0xf4, 0xf2))
        .corner_radius(8.0)
        .stroke(Stroke::new(2.0_f32, accent))
        .inner_margin(egui::Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let dark = Color32::from_rgb(0x22, 0x22, 0x22);
            let v = ui.visuals_mut();
            v.widgets.noninteractive.fg_stroke.color = dark;
            v.widgets.active.fg_stroke.color = Color32::BLACK;
            v.widgets.inactive.fg_stroke.color = dark;
            v.widgets.hovered.fg_stroke.color = Color32::BLACK;
            v.widgets.inactive.weak_bg_fill = Color32::from_rgb(0xdd, 0xdd, 0xd8);
            v.widgets.inactive.bg_fill = Color32::from_rgb(0xdd, 0xdd, 0xd8);
            v.widgets.hovered.weak_bg_fill = Color32::from_rgb(0xcc, 0xcc, 0xc6);
            v.widgets.hovered.bg_fill = Color32::from_rgb(0xcc, 0xcc, 0xc6);
            v.widgets.active.weak_bg_fill = Color32::from_rgb(0xbb, 0xbb, 0xb5);
            v.hyperlink_color = Color32::from_rgb(0x2a, 0x6a, 0x1a);
            add(ui)
        })
        .inner
}

/// Chip skor seperti di panel analisis (putih bila Putih unggul, gelap bila Hitam unggul).
pub fn eval_chip(ui: &mut egui::Ui, text: &str, white_better: bool) -> egui::Response {
    let (bg, fg) = if white_better {
        (
            Color32::from_rgb(0xf0, 0xf0, 0xf0),
            Color32::from_rgb(0x20, 0x20, 0x20),
        )
    } else {
        (Color32::from_rgb(0x40, 0x3e, 0x3b), Color32::WHITE)
    };
    egui::Frame::new()
        .fill(bg)
        .corner_radius(3.0)
        .inner_margin(egui::Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.set_min_width(46.0);
            ui.label(RichText::new(text).monospace().strong().color(fg));
        })
        .response
}

/// Baris pemain di atas/bawah papan: kotak avatar, nama, info, dan jam (opsional).
pub fn player_bar(
    ui: &mut egui::Ui,
    width: f32,
    name: &str,
    info: &str,
    white: bool,
    clock: Option<(String, bool, bool)>,
) {
    ui.horizontal(|ui| {
        ui.set_width(width);
        let (r, _) = ui.allocate_exact_size(egui::vec2(34.0, 34.0), egui::Sense::hover());
        ui.painter().rect_filled(
            r,
            4.0,
            if white {
                Color32::from_rgb(0xe8, 0xe8, 0xe8)
            } else {
                Color32::from_rgb(0x55, 0x55, 0x55)
            },
        );
        crate::board::draw_piece(
            ui.painter(),
            r.center(),
            34.0,
            if white {
                shakmaty::Color::White
            } else {
                shakmaty::Color::Black
            },
            shakmaty::Role::King,
        );
        ui.vertical(|ui| {
            ui.label(RichText::new(name).strong().color(Color32::WHITE));
            if !info.is_empty() {
                ui.label(RichText::new(info).small().color(TEXT_DIM));
            }
        });
        if let Some((txt, running, low)) = clock {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (bg, fg) = if running {
                    if low {
                        (Color32::from_rgb(0xa7, 0x2b, 0x2b), Color32::WHITE)
                    } else {
                        (
                            Color32::from_rgb(0xf0, 0xf0, 0xf0),
                            Color32::from_rgb(0x20, 0x20, 0x20),
                        )
                    }
                } else {
                    (
                        Color32::from_rgb(0x3a, 0x38, 0x35),
                        Color32::from_rgb(0xa0, 0xa0, 0xa0),
                    )
                };
                egui::Frame::new()
                    .fill(bg)
                    .corner_radius(4.0)
                    .inner_margin(egui::Margin::symmetric(12, 4))
                    .show(ui, |ui| {
                        ui.label(RichText::new(txt).monospace().size(22.0).strong().color(fg));
                    });
            });
        }
    });
}
