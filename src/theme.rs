//! Sistem desain Chess Coach: palet gelap/terang, tipografi (Poppins untuk judul, Inter untuk isi),
//! dan komponen yang dipakai di semua halaman (kartu bersection, tab, chip, pill, tile angka, dll.).
//!
//! Prinsip tata letak: satu layar desktop (minimal 1280×720) tanpa gulir halaman. Konten panjang
//! hanya boleh menggulir di dalam kartunya sendiri (`fixed_section` / `fill_section`).

use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontFamily, FontId, Margin, RichText, Sense, Stroke,
    TextStyle,
};

use crate::app::Settings;

// ---------------------------------------------------------------------------
// Palet
// ---------------------------------------------------------------------------

pub struct Pal {
    /// Latar halaman (area papan / konten)
    pub bg: Color32,
    /// Navigasi samping
    pub nav: Color32,
    /// Panel kanan
    pub panel: Color32,
    /// Area cekung (daftar langkah, kolom input)
    pub sunken: Color32,
    pub card: Color32,
    pub card_hi: Color32,
    pub border: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub accent_hi: Color32,
    /// Latar lembut beraksen (tab/chip aktif)
    pub accent_soft: Color32,
    pub on_accent: Color32,
    pub danger: Color32,
    pub danger_soft: Color32,
    pub warn: Color32,
    pub warn_soft: Color32,
    pub info: Color32,
    pub info_soft: Color32,
    pub row_alt: Color32,
    pub widget: Color32,
    pub widget_hi: Color32,
}

const DARK_PAL: Pal = Pal {
    bg: Color32::from_rgb(0x1a, 0x1c, 0x1f),
    nav: Color32::from_rgb(0x12, 0x14, 0x16),
    panel: Color32::from_rgb(0x20, 0x23, 0x27),
    sunken: Color32::from_rgb(0x17, 0x19, 0x1c),
    card: Color32::from_rgb(0x27, 0x2b, 0x30),
    card_hi: Color32::from_rgb(0x30, 0x35, 0x3b),
    border: Color32::from_rgb(0x34, 0x39, 0x40),
    text: Color32::from_rgb(0xec, 0xee, 0xf0),
    dim: Color32::from_rgb(0xa7, 0xad, 0xb5),
    muted: Color32::from_rgb(0x74, 0x7b, 0x84),
    accent: Color32::from_rgb(0x84, 0xb8, 0x4e),
    accent_hi: Color32::from_rgb(0x9a, 0xcb, 0x63),
    accent_soft: Color32::from_rgb(0x2c, 0x3a, 0x26),
    on_accent: Color32::from_rgb(0x10, 0x1a, 0x08),
    danger: Color32::from_rgb(0xec, 0x61, 0x58),
    danger_soft: Color32::from_rgb(0x42, 0x26, 0x26),
    warn: Color32::from_rgb(0xe8, 0xa6, 0x40),
    warn_soft: Color32::from_rgb(0x3f, 0x32, 0x1d),
    info: Color32::from_rgb(0x5c, 0xa4, 0xec),
    info_soft: Color32::from_rgb(0x1f, 0x31, 0x45),
    row_alt: Color32::from_rgb(0x1d, 0x20, 0x23),
    widget: Color32::from_rgb(0x34, 0x39, 0x40),
    widget_hi: Color32::from_rgb(0x41, 0x47, 0x4f),
};

/// Tema terang: pastel hijau sage & krem — cerah tapi tidak menyilaukan (tanpa putih murni
/// di bidang luas, teks hijau-abu tua alih-alih hitam pekat).
const LIGHT_PAL: Pal = Pal {
    bg: Color32::from_rgb(0xe9, 0xee, 0xe4),
    nav: Color32::from_rgb(0xdf, 0xe7, 0xd9),
    panel: Color32::from_rgb(0xf1, 0xf4, 0xec),
    sunken: Color32::from_rgb(0xe4, 0xea, 0xdf),
    card: Color32::from_rgb(0xf8, 0xf9, 0xf4),
    card_hi: Color32::from_rgb(0xec, 0xf1, 0xe6),
    border: Color32::from_rgb(0xd2, 0xda, 0xcb),
    text: Color32::from_rgb(0x2c, 0x35, 0x2b),
    dim: Color32::from_rgb(0x5a, 0x66, 0x58),
    muted: Color32::from_rgb(0x88, 0x93, 0x85),
    accent: Color32::from_rgb(0x5a, 0x8c, 0x3a),
    accent_hi: Color32::from_rgb(0x6b, 0x9e, 0x48),
    accent_soft: Color32::from_rgb(0xd8, 0xe8, 0xc9),
    on_accent: Color32::from_rgb(0xfb, 0xfd, 0xf7),
    danger: Color32::from_rgb(0xbf, 0x55, 0x4c),
    danger_soft: Color32::from_rgb(0xf5, 0xdd, 0xd8),
    warn: Color32::from_rgb(0xa8, 0x76, 0x22),
    warn_soft: Color32::from_rgb(0xf4, 0xe7, 0xcd),
    info: Color32::from_rgb(0x3c, 0x74, 0xa8),
    info_soft: Color32::from_rgb(0xd9, 0xe6, 0xf2),
    row_alt: Color32::from_rgb(0xed, 0xf1, 0xe8),
    widget: Color32::from_rgb(0xe0, 0xe7, 0xda),
    widget_hi: Color32::from_rgb(0xd4, 0xdd, 0xcd),
};

static DARK: AtomicBool = AtomicBool::new(true);
static BOARD_THEME: AtomicU8 = AtomicU8::new(0);

pub fn is_dark() -> bool {
    DARK.load(Ordering::Relaxed)
}

pub fn pal() -> &'static Pal {
    if is_dark() {
        &DARK_PAL
    } else {
        &LIGHT_PAL
    }
}

// Singkatan yang dipakai di seluruh UI
pub fn dim() -> Color32 {
    pal().dim
}
pub fn muted() -> Color32 {
    pal().muted
}
pub fn text() -> Color32 {
    pal().text
}
pub fn accent() -> Color32 {
    pal().accent
}
pub fn accent_hi() -> Color32 {
    pal().accent_hi
}
pub fn danger() -> Color32 {
    pal().danger
}
pub fn warn() -> Color32 {
    pal().warn
}
pub fn info() -> Color32 {
    pal().info
}
pub fn panel() -> Color32 {
    pal().panel
}
pub fn sunken() -> Color32 {
    pal().sunken
}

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

// ---------------------------------------------------------------------------
// Tipografi
// ---------------------------------------------------------------------------

/// Daftarkan font: Inter (isi), Poppins (judul), DejaVu (simbol & glyph catur).
pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let add = |f: &mut egui::FontDefinitions, name: &str, data: &'static [u8]| {
        f.font_data
            .insert(name.to_owned(), Arc::new(egui::FontData::from_static(data)));
    };
    add(&mut fonts, "dejavu", include_bytes!("../assets/DejaVuSans.ttf"));
    add(&mut fonts, "inter", include_bytes!("../assets/fonts/Inter-Regular.otf"));
    add(&mut fonts, "inter-md", include_bytes!("../assets/fonts/Inter-Medium.otf"));
    add(&mut fonts, "inter-sb", include_bytes!("../assets/fonts/Inter-SemiBold.otf"));
    add(&mut fonts, "poppins-md", include_bytes!("../assets/fonts/Poppins-Medium.ttf"));
    add(&mut fonts, "poppins-sb", include_bytes!("../assets/fonts/Poppins-SemiBold.ttf"));
    add(&mut fonts, "poppins-b", include_bytes!("../assets/fonts/Poppins-Bold.ttf"));
    let emoji = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    let chain = |main: &str| {
        let mut v = vec![main.to_owned(), "dejavu".to_owned()];
        v.extend(emoji.iter().filter(|n| n.contains("moji") || n.contains("icon")).cloned());
        v
    };
    fonts
        .families
        .insert(FontFamily::Proportional, chain("inter"));
    let mono = fonts
        .families
        .entry(FontFamily::Monospace)
        .or_default();
    mono.push("dejavu".to_owned());
    for (fam, main) in [
        ("medium", "inter-md"),
        ("semibold", "inter-sb"),
        ("head", "poppins-sb"),
        ("head-md", "poppins-md"),
        ("display", "poppins-b"),
    ] {
        fonts
            .families
            .insert(FontFamily::Name(fam.into()), chain(main));
    }
    fonts
        .families
        .insert(FontFamily::Name("chess".into()), vec!["dejavu".to_owned()]);
    ctx.set_fonts(fonts);
}

pub fn fam(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

/// Judul halaman (Poppins SemiBold 22)
pub fn h1(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).family(fam("head")).size(22.0).color(text())
}
/// Judul kartu/section besar (Poppins SemiBold 16)
pub fn h2(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).family(fam("head")).size(16.0).color(text())
}
/// Sub-judul (Inter SemiBold 14)
pub fn h3(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).family(fam("semibold")).size(14.0).color(text())
}
/// Label kecil berhuruf kapital untuk kepala kartu
pub fn caps(t: impl Into<String>) -> RichText {
    RichText::new(t.into().to_uppercase())
        .family(fam("semibold"))
        .size(10.5)
        .extra_letter_spacing(0.9)
        .color(muted())
}
/// Teks tebal ukuran isi
pub fn bold(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).family(fam("semibold")).color(text())
}
pub fn medium(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).family(fam("medium")).color(text())
}
/// Teks pendukung (redup)
pub fn sub(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).color(dim())
}
pub fn small(t: impl Into<String>) -> RichText {
    RichText::new(t.into()).size(12.0).color(dim())
}
/// Angka besar (Poppins Bold)
pub fn number(t: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(t.into()).family(fam("display")).size(size).color(color)
}

// ---------------------------------------------------------------------------
// Gaya egui
// ---------------------------------------------------------------------------

pub fn apply(ctx: &egui::Context, s: &Settings) {
    BOARD_THEME.store(s.board_theme, Ordering::Relaxed);
    DARK.store(s.dark_mode, Ordering::Relaxed);
    let p = pal();
    let mut v = if s.dark_mode {
        egui::Visuals::dark()
    } else {
        egui::Visuals::light()
    };
    v.panel_fill = p.bg;
    v.window_fill = p.card;
    v.window_stroke = Stroke::new(1.0_f32, p.border);
    v.extreme_bg_color = p.sunken;
    v.code_bg_color = p.sunken;
    v.faint_bg_color = p.row_alt;
    v.selection.bg_fill = p.accent_soft;
    v.selection.stroke = Stroke::new(1.0_f32, p.accent);
    v.hyperlink_color = p.accent_hi;
    v.warn_fg_color = p.warn;
    v.error_fg_color = p.danger;
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.window_shadow = egui::epaint::Shadow {
        offset: [0, 8],
        blur: 24,
        spread: 0,
        color: Color32::from_black_alpha(if s.dark_mode { 120 } else { 40 }),
    };
    v.popup_shadow = egui::epaint::Shadow {
        offset: [0, 4],
        blur: 12,
        spread: 0,
        color: Color32::from_black_alpha(if s.dark_mode { 100 } else { 30 }),
    };
    v.widgets.noninteractive.bg_fill = p.card;
    v.widgets.noninteractive.weak_bg_fill = p.card;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.inactive.weak_bg_fill = p.widget;
    v.widgets.inactive.bg_fill = p.widget;
    v.widgets.inactive.bg_stroke = Stroke::NONE;
    v.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.hovered.weak_bg_fill = p.widget_hi;
    v.widgets.hovered.bg_fill = p.widget_hi;
    v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.border);
    v.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.active.weak_bg_fill = p.accent_soft;
    v.widgets.active.bg_fill = p.accent_soft;
    v.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.0_f32, p.text);
    v.widgets.open.weak_bg_fill = p.widget_hi;
    v.widgets.open.bg_fill = p.widget_hi;
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(7);
    }
    ctx.set_visuals(v);
    ctx.style_mut(|st| {
        st.spacing.button_padding = egui::vec2(11.0, 5.0);
        st.spacing.item_spacing = egui::vec2(8.0, 6.0);
        st.spacing.interact_size.y = 26.0;
        st.spacing.scroll = egui::style::ScrollStyle::thin();
        st.text_styles.insert(TextStyle::Body, FontId::proportional(14.0));
        st.text_styles.insert(TextStyle::Button, FontId::proportional(13.5));
        st.text_styles
            .insert(TextStyle::Heading, FontId::new(20.0, fam("head")));
        st.text_styles.insert(TextStyle::Small, FontId::proportional(12.0));
        st.text_styles
            .insert(TextStyle::Monospace, FontId::monospace(13.0));
    });
}

/// Lebar panel kanan yang responsif: ±34% layar, 380–480 px.
pub fn side_width(ctx: &egui::Context) -> f32 {
    let w = ctx.screen_rect().width();
    (w * 0.34).clamp(380.0, 480.0)
}

/// Lebar navigasi: ringkas (ikon saja) bila layar < 1180 px.
pub fn nav_width(ctx: &egui::Context) -> f32 {
    if nav_compact(ctx) {
        64.0
    } else {
        188.0
    }
}

pub fn nav_compact(ctx: &egui::Context) -> bool {
    ctx.screen_rect().width() < 1180.0
}

// ---------------------------------------------------------------------------
// Komponen
// ---------------------------------------------------------------------------

/// Item navigasi samping (ikon + label + lencana), dengan bilah aksen saat aktif.
pub fn nav_item(
    ui: &mut egui::Ui,
    icon: &str,
    label: &str,
    badge: Option<usize>,
    selected: bool,
    compact: bool,
) -> egui::Response {
    let p = pal();
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 40.0), Sense::click());
    let bg = if selected {
        p.accent_soft
    } else if resp.hovered() {
        p.card
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, bg);
    if selected {
        let bar = egui::Rect::from_min_size(rect.left_top() + egui::vec2(0.0, 9.0), egui::vec2(3.0, 22.0));
        painter.rect_filled(bar, 2.0, p.accent);
    }
    let fg = if selected { p.text } else { p.dim };
    let icon_x = if compact { rect.center().x } else { rect.left() + 22.0 };
    painter.text(
        egui::pos2(icon_x, rect.center().y),
        Align2::CENTER_CENTER,
        icon,
        FontId::proportional(17.0),
        if selected { p.accent_hi } else { fg },
    );
    if !compact {
        painter.text(
            rect.left_center() + egui::vec2(44.0, 0.0),
            Align2::LEFT_CENTER,
            label,
            FontId::new(14.0, fam(if selected { "semibold" } else { "medium" })),
            fg,
        );
    }
    if let Some(n) = badge.filter(|n| *n > 0) {
        let t = if n > 99 { "99+".to_string() } else { n.to_string() };
        let c = if compact {
            egui::pos2(rect.center().x + 13.0, rect.top() + 10.0)
        } else {
            egui::pos2(rect.right() - 20.0, rect.center().y)
        };
        let galley = painter.layout_no_wrap(t, FontId::new(10.5, fam("semibold")), p.on_accent);
        let bw = (galley.size().x + 10.0).max(18.0);
        let r = egui::Rect::from_center_size(c, egui::vec2(bw, 17.0));
        painter.rect_filled(r, 8.5, p.accent);
        painter.galley(r.center() - galley.size() / 2.0, galley, p.on_accent);
    }
    let resp = if compact { resp.on_hover_text(label) } else { resp };
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tombol aksi utama (hijau penuh).
pub fn primary_button(ui: &mut egui::Ui, text: &str, width: f32) -> egui::Response {
    big_button(ui, text, width, 42.0, true, true)
}

/// Tombol sekunder bergaris.
pub fn secondary_button(ui: &mut egui::Ui, text: &str, width: f32) -> egui::Response {
    big_button(ui, text, width, 36.0, false, true)
}

fn big_button(
    ui: &mut egui::Ui,
    label: &str,
    width: f32,
    h: f32,
    primary: bool,
    enabled: bool,
) -> egui::Response {
    let p = pal();
    let w = if width > 0.0 { width } else { ui.available_width() };
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), sense);
    let painter = ui.painter();
    let hov = enabled && resp.hovered();
    if primary {
        painter.rect_filled(rect, 9.0, if hov { p.accent_hi } else { p.accent });
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(15.5, fam("head")),
            p.on_accent,
        );
    } else {
        painter.rect_filled(rect, 9.0, if hov { p.widget_hi } else { p.widget });
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            FontId::new(13.5, fam("semibold")),
            if enabled { p.text } else { p.muted },
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Tombol abu-abu selebar kolom.
pub fn wide_button(ui: &mut egui::Ui, text: &str) -> egui::Response {
    secondary_button(ui, text, 0.0)
}

/// Tombol aksi kecil dengan ikon + label, lebar seragam.
pub fn action(ui: &mut egui::Ui, label: &str, width: f32, enabled: bool) -> egui::Response {
    ui.add_enabled(
        enabled,
        egui::Button::new(RichText::new(label).family(fam("medium")).size(13.0))
            .min_size(egui::vec2(width, 32.0))
            .corner_radius(8.0),
    )
}

/// Tombol ikon persegi.
pub fn icon_button(ui: &mut egui::Ui, icon: &str, tip: &str, size: f32) -> egui::Response {
    ui.add(
        egui::Button::new(RichText::new(icon).size(size * 0.5))
            .min_size(egui::vec2(size, size))
            .corner_radius(8.0),
    )
    .on_hover_text(tip)
}

/// Kepala panel kanan: judul besar + sub-judul opsional.
pub fn panel_header_sub(ui: &mut egui::Ui, title: &str, subtitle: &str) {
    let p = pal();
    egui::Frame::new()
        .inner_margin(Margin {
            left: 18,
            right: 18,
            top: 14,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(h2(title).size(17.0));
            if !subtitle.is_empty() {
                ui.add(egui::Label::new(RichText::new(subtitle).size(12.5).color(p.dim)).truncate());
            }
        });
}

pub fn panel_header(ui: &mut egui::Ui, title: &str) {
    panel_header_sub(ui, title, "");
}

/// Tab bergaris bawah di kepala panel.
pub fn tabs<T: PartialEq + Copy>(ui: &mut egui::Ui, current: &mut T, items: &[(T, &str)]) {
    let p = pal();
    let n = items.len().max(1) as f32;
    let full = ui.available_width();
    let w = (full - 24.0) / n;
    let (strip, _) = ui.allocate_exact_size(egui::vec2(full, 38.0), Sense::hover());
    ui.painter().line_segment(
        [strip.left_bottom() - egui::vec2(0.0, 0.5), strip.right_bottom() - egui::vec2(0.0, 0.5)],
        Stroke::new(1.0_f32, p.border),
    );
    for (i, (t, label)) in items.iter().enumerate() {
        let rect = egui::Rect::from_min_size(
            strip.left_top() + egui::vec2(12.0 + i as f32 * w, 0.0),
            egui::vec2(w, 38.0),
        );
        let resp = ui.interact(rect, ui.id().with(("tab", i)), Sense::click());
        let sel = *current == *t;
        let painter = ui.painter();
        if sel {
            painter.rect_filled(
                egui::Rect::from_min_max(rect.left_bottom() - egui::vec2(-10.0, 3.0), rect.right_bottom() - egui::vec2(10.0, 0.0)),
                1.5,
                p.accent,
            );
        }
        painter.text(
            rect.center() - egui::vec2(0.0, 1.0),
            Align2::CENTER_CENTER,
            *label,
            FontId::new(13.5, fam(if sel { "semibold" } else { "medium" })),
            if sel {
                p.text
            } else if resp.hovered() {
                p.text
            } else {
                p.dim
            },
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            *current = *t;
        }
    }
}

/// Kontrol segmen (pilihan dalam satu jalur membulat).
pub fn seg<T: PartialEq + Clone>(ui: &mut egui::Ui, current: &mut T, items: &[(T, &str)]) -> bool {
    seg_w(ui, current, items, ui.available_width())
}

pub fn seg_w<T: PartialEq + Clone>(
    ui: &mut egui::Ui,
    current: &mut T,
    items: &[(T, &str)],
    width: f32,
) -> bool {
    let p = pal();
    let n = items.len().max(1) as f32;
    let (track, _) = ui.allocate_exact_size(egui::vec2(width, 30.0), Sense::hover());
    ui.painter().rect_filled(track, 8.0, p.sunken);
    let w = (width - 4.0) / n;
    let mut changed = false;
    for (i, (t, label)) in items.iter().enumerate() {
        let r = egui::Rect::from_min_size(track.left_top() + egui::vec2(2.0 + i as f32 * w, 2.0), egui::vec2(w, 26.0));
        let resp = ui.interact(r, ui.id().with(("seg", label, i)), Sense::click());
        let sel = *current == *t;
        let painter = ui.painter();
        if sel {
            painter.rect_filled(r, 6.5, p.card_hi);
            painter.rect_stroke(r, 6.5, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
        } else if resp.hovered() {
            painter.rect_filled(r, 6.5, p.card);
        }
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            *label,
            FontId::new(12.5, fam(if sel { "semibold" } else { "medium" })),
            if sel { p.text } else { p.dim },
        );
        if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !sel {
            *current = t.clone();
            changed = true;
        }
    }
    changed
}

/// Chip pilihan kecil, dengan lencana angka opsional.
pub fn chip(ui: &mut egui::Ui, label: &str, selected: bool, badge: Option<(usize, Color32)>) -> egui::Response {
    let p = pal();
    let font = FontId::new(12.5, fam(if selected { "semibold" } else { "medium" }));
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, p.text);
    let extra = if badge.is_some() { 24.0 } else { 0.0 };
    let size = egui::vec2(galley.size().x + 22.0 + extra, 28.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let painter = ui.painter();
    let (bg, stroke, fg) = if selected {
        (p.accent_soft, p.accent, p.text)
    } else if resp.hovered() {
        (p.card_hi, p.border, p.text)
    } else {
        (Color32::TRANSPARENT, p.border, p.dim)
    };
    painter.rect_filled(rect, 14.0, bg);
    painter.rect_stroke(rect, 14.0, Stroke::new(1.0_f32, stroke), egui::StrokeKind::Inside);
    painter.galley(rect.left_center() + egui::vec2(11.0, -galley.size().y / 2.0), galley, fg);
    if let Some((n, c)) = badge {
        let center = egui::pos2(rect.right() - 16.0, rect.center().y);
        painter.circle_filled(center, 8.5, if n > 0 { c } else { p.widget });
        painter.text(
            center,
            Align2::CENTER_CENTER,
            n.min(9).to_string(),
            FontId::new(10.5, fam("semibold")),
            if n > 0 { Color32::WHITE } else { p.muted },
        );
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Pill status: titik warna + teks di latar lembut.
pub fn pill(ui: &mut egui::Ui, text: &str, color: Color32) -> egui::Response {
    let p = pal();
    let font = FontId::new(12.5, fam("medium"));
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, p.text);
    let size = egui::vec2(galley.size().x + 30.0, 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 13.0, color.gamma_multiply(0.16));
    painter.circle_filled(rect.left_center() + egui::vec2(13.0, 0.0), 4.0, color);
    painter.galley(rect.left_center() + egui::vec2(22.0, -galley.size().y / 2.0), galley, p.text);
    resp
}

/// Frame kartu standar.
pub fn card_frame() -> egui::Frame {
    let p = pal();
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(10.0)
        .inner_margin(Margin::same(12))
}

/// Kartu tanpa judul.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Kepala kartu: label kapital di kiri, isi tambahan di kanan.
fn section_head(ui: &mut egui::Ui, title: &str, right: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(20.0);
        ui.label(caps(title));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            right(ui)
        });
    });
    ui.add_space(4.0);
}

/// Kartu bersection (judul kapital) yang tingginya mengikuti isi.
pub fn section<R>(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    section_r(ui, title, |_| {}, add)
}

pub fn section_r<R>(
    ui: &mut egui::Ui,
    title: &str,
    right: impl FnOnce(&mut egui::Ui),
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    card_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            section_head(ui, title, right);
            add(ui)
        })
        .inner
}

/// Kartu yang bisa dilipat: kepala (judul + ringkasan satu baris) selalu terlihat, isi hanya
/// saat terbuka. Klik kepala untuk membuka/menutup.
pub fn fold_section(ui: &mut egui::Ui, title: &str, summary: &str, open: &mut bool, add: impl FnOnce(&mut egui::Ui)) {
    let p = pal();
    card_frame()
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let resp = ui
                .horizontal(|ui| {
                    ui.label(caps(format!("{}  {}", if *open { "▾" } else { "▸" }, title)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add(egui::Label::new(medium(summary).color(p.text)).truncate());
                    });
                })
                .response
                .interact(egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if resp.clicked() {
                *open = !*open;
            }
            if *open {
                ui.add_space(6.0);
                add(ui);
            }
        });
}

/// Kartu bersection dengan tinggi tetap; isi menggulir di dalam kartu.
pub fn fixed_section<R>(
    ui: &mut egui::Ui,
    title: &str,
    height: f32,
    right: impl FnOnce(&mut egui::Ui),
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let id = ui.id().with(("fixed_section", title));
    let height = height.max(60.0);
    card_frame()
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let inner_h = height - 24.0;
            ui.set_height(inner_h);
            if !title.is_empty() {
                section_head(ui, title, right);
            }
            egui::ScrollArea::vertical()
                .id_salt(id)
                .auto_shrink([false, false])
                .max_height(ui.available_height())
                .show(ui, add)
                .inner
        })
        .inner
}

/// Kartu bersection yang mengisi sisa tinggi kolom dikurangi `reserve` (px) untuk elemen di bawahnya.
pub fn fill_section<R>(
    ui: &mut egui::Ui,
    title: &str,
    reserve: f32,
    right: impl FnOnce(&mut egui::Ui),
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let h = (ui.available_height() - reserve).max(80.0);
    fixed_section(ui, title, h, right, add)
}

/// Kotak berbilah aksen di kiri (penjelasan pelatih, peringatan, info).
pub fn callout<R>(ui: &mut egui::Ui, color: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let p = pal();
    let resp = egui::Frame::new()
        .fill(color.gamma_multiply(if is_dark() { 0.10 } else { 0.08 }))
        .corner_radius(8.0)
        .inner_margin(Margin {
            left: 14,
            right: 10,
            top: 9,
            bottom: 9,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.visuals_mut().override_text_color = Some(p.text);
            add(ui)
        });
    let r = resp.response.rect;
    ui.painter().rect_filled(
        egui::Rect::from_min_size(r.left_top(), egui::vec2(3.0, r.height())),
        CornerRadius { nw: 8, sw: 8, ne: 0, se: 0 },
        color,
    );
    resp.inner
}

/// Dipertahankan untuk kode lama: sekarang sama dengan `callout`.
pub fn coach_bubble<R>(ui: &mut egui::Ui, accent: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    callout(ui, accent, add)
}

/// Tile angka (statistik ringkas).
pub fn stat(ui: &mut egui::Ui, width: f32, label: &str, value: &str, note: &str, color: Color32) {
    let p = pal();
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0_f32, p.border))
        .corner_radius(10.0)
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(width - 30.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.add(egui::Label::new(caps(label)).truncate());
                ui.label(number(value, 24.0, color));
                if !note.is_empty() {
                    ui.add(egui::Label::new(small(note)).truncate());
                }
            });
        });
}

/// Kepala halaman penuh: judul + sub-judul di kiri, aksi di kanan.
pub fn page_header(ui: &mut egui::Ui, title: &str, subtitle: &str, right: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(h1(title));
            if !subtitle.is_empty() {
                ui.label(sub(subtitle));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
    });
    ui.add_space(10.0);
}

/// Frame halaman penuh (tab non-papan): latar + margin standar.
pub fn page_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(pal().bg)
        .inner_margin(Margin {
            left: 24,
            right: 24,
            top: 18,
            bottom: 16,
        })
}

/// Bagi sisa area menjadi kolom berlebar tetap (berbobot) dengan jarak `gap`.
/// Setiap kolom terpotong pada lebarnya sendiri sehingga tidak mendorong kolom lain.
pub fn columns(ui: &mut egui::Ui, weights: &[f32], gap: f32, add: impl FnMut(usize, &mut egui::Ui)) {
    let h = ui.available_height();
    columns_h(ui, weights, gap, h, add)
}

/// Seperti [`columns`], tetapi dengan tinggi baris tetap `h` (untuk beberapa baris kolom).
pub fn columns_h(ui: &mut egui::Ui, weights: &[f32], gap: f32, h: f32, mut add: impl FnMut(usize, &mut egui::Ui)) {
    let total: f32 = weights.iter().sum();
    let avail_w = ui.available_width();
    let h = h.min(ui.available_height()).max(0.0);
    let w = avail_w - gap * (weights.len() as f32 - 1.0);
    let origin = ui.cursor().min;
    let mut x = origin.x;
    for (i, wt) in weights.iter().enumerate() {
        let cw = w * wt / total;
        let rect = egui::Rect::from_min_size(egui::pos2(x, origin.y), egui::vec2(cw, h));
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::top_down(egui::Align::Min)),
        );
        child.set_clip_rect(rect.expand(1.0).intersect(ui.clip_rect()));
        add(i, &mut child);
        x += cw + gap;
    }
    ui.allocate_rect(egui::Rect::from_min_size(origin, egui::vec2(avail_w, h)), Sense::hover());
}

/// Chip skor (putih bila Putih unggul, gelap bila Hitam unggul).
pub fn eval_chip(ui: &mut egui::Ui, text: &str, white_better: bool) -> egui::Response {
    let (bg, fg) = if white_better {
        (Color32::from_rgb(0xf2, 0xf2, 0xf0), Color32::from_rgb(0x1a, 0x1a, 0x1a))
    } else {
        (Color32::from_rgb(0x30, 0x33, 0x37), Color32::WHITE)
    };
    let font = FontId::new(12.5, fam("semibold"));
    let galley = ui.painter().layout_no_wrap(text.to_owned(), font, fg);
    let size = egui::vec2((galley.size().x + 12.0).max(50.0), 22.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 5.0, bg);
    if !white_better && !is_dark() {
        ui.painter().rect_stroke(rect, 5.0, Stroke::new(1.0_f32, pal().border), egui::StrokeKind::Inside);
    }
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
    resp
}

/// Baris pemain di atas/bawah papan: avatar, nama, info, dan jam (opsional).
pub fn player_bar(
    ui: &mut egui::Ui,
    width: f32,
    name: &str,
    info: &str,
    white: bool,
    clock: Option<(String, bool, bool)>,
) {
    let p = pal();
    ui.horizontal(|ui| {
        ui.set_width(width);
        ui.set_height(36.0);
        let (r, _) = ui.allocate_exact_size(egui::vec2(32.0, 32.0), Sense::hover());
        ui.painter().rect_filled(
            r,
            7.0,
            if white {
                Color32::from_rgb(0xec, 0xec, 0xe8)
            } else {
                Color32::from_rgb(0x3a, 0x3e, 0x44)
            },
        );
        crate::board::draw_piece(
            ui.painter(),
            r.center(),
            30.0,
            if white { shakmaty::Color::White } else { shakmaty::Color::Black },
            shakmaty::Role::King,
        );
        ui.add_space(2.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(bold(name).size(14.0));
            if !info.is_empty() {
                ui.label(small(info));
            }
        });
        if let Some((txt, running, low)) = clock {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (bg, fg) = if running {
                    if low {
                        (p.danger, Color32::WHITE)
                    } else {
                        (Color32::from_rgb(0xf2, 0xf2, 0xf0), Color32::from_rgb(0x1a, 0x1a, 0x1a))
                    }
                } else {
                    (p.card, p.muted)
                };
                let font = FontId::new(20.0, fam("display"));
                let galley = ui.painter().layout_no_wrap(txt, font, fg);
                let size = egui::vec2(galley.size().x + 24.0, 34.0);
                let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                ui.painter().rect_filled(rect, 7.0, bg);
                if !running {
                    ui.painter().rect_stroke(rect, 7.0, Stroke::new(1.0_f32, p.border), egui::StrokeKind::Inside);
                }
                ui.painter().galley(rect.center() - galley.size() / 2.0, galley, fg);
            });
        }
    });
}

/// Garis pemisah tipis.
pub fn divider(ui: &mut egui::Ui) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(egui::vec2(w, 9.0), Sense::hover());
    ui.painter().line_segment(
        [egui::pos2(r.left(), r.center().y), egui::pos2(r.right(), r.center().y)],
        Stroke::new(1.0_f32, pal().border),
    );
}

/// Bilah kemajuan tipis beraksen.
pub fn progress(ui: &mut egui::Ui, frac: f32, width: f32, color: Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(width, 6.0), Sense::hover());
    ui.painter().rect_filled(r, 3.0, pal().sunken);
    let mut f = r;
    f.set_width(r.width() * frac.clamp(0.0, 1.0));
    ui.painter().rect_filled(f, 3.0, color);
}

/// Titik-titik penanda langkah (posisi dalam variasi), bisa diklik.
pub fn step_dots(ui: &mut egui::Ui, n: usize, cur: Option<usize>, colors: &[Color32]) -> Option<usize> {
    let p = pal();
    let mut clicked = None;
    let avail = ui.available_width();
    let gap = 5.0;
    let d = ((avail - gap * (n as f32 - 1.0)) / n.max(1) as f32).clamp(6.0, 22.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for i in 0..n {
            let (r, resp) = ui.allocate_exact_size(egui::vec2(d, 8.0), Sense::click());
            let c = colors.get(i).copied().unwrap_or(p.accent);
            let on = cur == Some(i);
            let past = cur.map(|c| i < c).unwrap_or(false);
            let fill = if on {
                c
            } else if past {
                c.gamma_multiply(0.55)
            } else if resp.hovered() {
                p.widget_hi
            } else {
                p.widget
            };
            let rr = if on { r } else { r.shrink2(egui::vec2(0.0, 1.5)) };
            ui.painter().rect_filled(rr, 3.0, fill);
            if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// Teks kosong di tengah area (placeholder).
pub fn empty_state(ui: &mut egui::Ui, icon: &str, title: &str, note: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(14.0);
        ui.label(RichText::new(icon).size(26.0).color(muted()));
        ui.label(h3(title));
        if !note.is_empty() {
            ui.label(small(note));
        }
        ui.add_space(10.0);
    });
}

/// Sakelar on/off kecil.
pub fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let p = pal();
    let size = egui::vec2(32.0, 18.0);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let bg = if *on { p.accent } else { p.widget_hi };
    ui.painter().rect_filled(rect, 9.0, bg);
    let x = egui::lerp((rect.left() + 9.0)..=(rect.right() - 9.0), t);
    ui.painter().circle_filled(egui::pos2(x, rect.center().y), 6.5, Color32::WHITE);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Baris menu yang bisa diklik: judul tebal + keterangan, panah di kanan.
pub fn tile(ui: &mut egui::Ui, title: &str, desc: &str) -> egui::Response {
    let p = pal();
    let w = ui.available_width();
    let h = if desc.is_empty() { 36.0 } else { 48.0 };
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, h), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, 8.0, if resp.hovered() { p.card_hi } else { p.sunken });
    let x = rect.left() + 12.0;
    if desc.is_empty() {
        painter.text(egui::pos2(x, rect.center().y), Align2::LEFT_CENTER, title, FontId::new(13.5, fam("semibold")), p.text);
    } else {
        painter.text(egui::pos2(x, rect.top() + 15.0), Align2::LEFT_CENTER, title, FontId::new(13.5, fam("semibold")), p.text);
        let galley = painter.layout(desc.to_owned(), FontId::proportional(12.0), p.dim, w - 44.0);
        let line = galley.rows.first().map(|r| r.text()).unwrap_or_default();
        painter.text(egui::pos2(x, rect.top() + 33.0), Align2::LEFT_CENTER, line, FontId::proportional(12.0), p.dim);
    }
    painter.text(egui::pos2(rect.right() - 14.0, rect.center().y), Align2::CENTER_CENTER, "›", FontId::proportional(18.0), if resp.hovered() { p.accent } else { p.muted });
    resp.on_hover_text(desc).on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Label rata kiri dengan lebar tetap; teks kepanjangan dipotong "…".
pub fn cell(ui: &mut egui::Ui, width: f32, text: impl Into<egui::WidgetText>) -> egui::Response {
    ui.allocate_ui_with_layout(
        egui::vec2(width, 20.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            ui.add(egui::Label::new(text).truncate())
        },
    )
    .inner
}
