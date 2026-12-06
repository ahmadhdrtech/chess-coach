//! Gambar PNG untuk dokumen ekspor (Word/PDF): papan catur dengan panah & badge kelas,
//! kartu ringkasan berwarna, dan grafik evaluasi. Digambar dengan tiny-skia; buah catur
//! dan teks memakai glyph font DejaVu Sans yang sudah tertanam di aplikasi.

use ab_glyph::{Font, FontRef, OutlineCurve};
use shakmaty::{Board, Color, Role, Square};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Stroke, Transform};

static REGULAR: &[u8] = include_bytes!("../assets/DejaVuSans.ttf");
static BOLD: &[u8] = include_bytes!("../assets/DejaVuSans-Bold.ttf");

pub type Rgba = [u8; 4];

pub use tiny_skia::Pixmap as Image;

/// PNG dari gambar (untuk Word).
pub fn png(pm: &Pixmap) -> Vec<u8> {
    pm.encode_png().unwrap_or_default()
}

/// Piksel RGB (latar putih, alfa dicampur) untuk PDF.
pub fn rgb(pm: &Pixmap) -> Vec<u8> {
    let mut out = Vec::with_capacity((pm.width() * pm.height() * 3) as usize);
    for p in pm.pixels() {
        let c = p.demultiply();
        let a = c.alpha() as u32;
        for v in [c.red(), c.green(), c.blue()] {
            out.push(((v as u32 * a + 255 * (255 - a)) / 255) as u8);
        }
    }
    out
}

pub const LIGHT: Rgba = [0xeb, 0xec, 0xd0, 255];
pub const DARK: Rgba = [0x73, 0x95, 0x52, 255];
pub const HIGHLIGHT: Rgba = [245, 246, 110, 150];
pub const GREEN: Rgba = [40, 160, 60, 200];
pub const RED: Rgba = [210, 50, 50, 200];
pub const BLUE: Rgba = [40, 110, 200, 190];

fn font(bold: bool) -> FontRef<'static> {
    FontRef::try_from_slice(if bold { BOLD } else { REGULAR }).expect("font tertanam")
}

fn paint(c: Rgba) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(c[0], c[1], c[2], c[3]);
    p.anti_alias = true;
    p
}

/// Path satu glyph, diskalakan ke tinggi `px`, dengan titik asal (x, baseline y).
fn glyph_outline(f: &FontRef, ch: char, px: f32, x: f32, y: f32, pb: &mut PathBuilder) -> f32 {
    let id = f.glyph_id(ch);
    let upem = f.units_per_em().unwrap_or(2048.0);
    let s = px / upem;
    if let Some(o) = f.outline(id) {
        let mut last: Option<(f32, f32)> = None;
        let tx = |p: ab_glyph::Point| (x + p.x * s, y - p.y * s);
        for c in &o.curves {
            let (start, end) = match c {
                OutlineCurve::Line(a, b) => (*a, *b),
                OutlineCurve::Quad(a, _, b) => (*a, *b),
                OutlineCurve::Cubic(a, _, _, b) => (*a, *b),
            };
            let st = tx(start);
            if last
                .map(|l| (l.0 - st.0).abs() > 0.01 || (l.1 - st.1).abs() > 0.01)
                .unwrap_or(true)
            {
                if last.is_some() {
                    pb.close();
                }
                pb.move_to(st.0, st.1);
            }
            match c {
                OutlineCurve::Line(_, b) => {
                    let p = tx(*b);
                    pb.line_to(p.0, p.1);
                }
                OutlineCurve::Quad(_, c1, b) => {
                    let (p1, p) = (tx(*c1), tx(*b));
                    pb.quad_to(p1.0, p1.1, p.0, p.1);
                }
                OutlineCurve::Cubic(_, c1, c2, b) => {
                    let (p1, p2, p) = (tx(*c1), tx(*c2), tx(*b));
                    pb.cubic_to(p1.0, p1.1, p2.0, p2.1, p.0, p.1);
                }
            }
            last = Some(tx(end));
        }
        if last.is_some() {
            pb.close();
        }
    }
    f.h_advance_unscaled(id) * s
}

pub fn text_width(s: &str, px: f32, bold: bool) -> f32 {
    let f = font(bold);
    let upem = f.units_per_em().unwrap_or(2048.0);
    s.chars()
        .map(|c| f.h_advance_unscaled(f.glyph_id(c)) * px / upem)
        .sum()
}

/// Gambar teks. `align`: 0 = kiri, 1 = tengah, 2 = kanan. `y` = garis dasar.
pub fn draw_text(
    pm: &mut Pixmap,
    s: &str,
    px: f32,
    x: f32,
    y: f32,
    align: u8,
    color: Rgba,
    bold: bool,
) {
    let f = font(bold);
    let w = text_width(s, px, bold);
    let mut cx = match align {
        1 => x - w / 2.0,
        2 => x - w,
        _ => x,
    };
    let mut pb = PathBuilder::new();
    for ch in s.chars() {
        cx += glyph_outline(&f, ch, px, cx, y, &mut pb);
    }
    if let Some(path) = pb.finish() {
        pm.fill_path(
            &path,
            &paint(color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// Glyph tunggal dipusatkan pada (cx, cy) berdasarkan kotak batasnya.
fn draw_glyph_centered(pm: &mut Pixmap, ch: char, px: f32, cx: f32, cy: f32, color: Rgba) {
    let f = font(false);
    let id = f.glyph_id(ch);
    let upem = f.units_per_em().unwrap_or(2048.0);
    let s = px / upem;
    let Some(o) = f.outline(id) else { return };
    let b = o.bounds;
    let gx = (b.min.x + b.max.x) / 2.0 * s;
    let gy = (b.min.y + b.max.y) / 2.0 * s;
    let mut pb = PathBuilder::new();
    glyph_outline(&f, ch, px, cx - gx, cy + gy, &mut pb);
    if let Some(path) = pb.finish() {
        pm.fill_path(
            &path,
            &paint(color),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn glyphs(role: Role) -> (char, char) {
    match role {
        Role::King => ('\u{265A}', '\u{2654}'),
        Role::Queen => ('\u{265B}', '\u{2655}'),
        Role::Rook => ('\u{265C}', '\u{2656}'),
        Role::Bishop => ('\u{265D}', '\u{2657}'),
        Role::Knight => ('\u{265E}', '\u{2658}'),
        Role::Pawn => ('\u{265F}', '\u{2659}'),
    }
}

fn fill_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, c: Rgba) {
    if let Some(r) = Rect::from_xywh(x, y, w, h) {
        pm.fill_rect(r, &paint(c), Transform::identity(), None);
    }
}

fn fill_circle(pm: &mut Pixmap, cx: f32, cy: f32, r: f32, c: Rgba) {
    if let Some(p) = PathBuilder::from_circle(cx, cy, r) {
        pm.fill_path(
            &p,
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

fn rounded_rect(pm: &mut Pixmap, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgba) {
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(x + w - r, y);
    pb.quad_to(x + w, y, x + w, y + r);
    pb.line_to(x + w, y + h - r);
    pb.quad_to(x + w, y + h, x + w - r, y + h);
    pb.line_to(x + r, y + h);
    pb.quad_to(x, y + h, x, y + h - r);
    pb.line_to(x, y + r);
    pb.quad_to(x, y, x + r, y);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(
            &p,
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

#[derive(Clone)]
pub struct BoardArrow {
    pub from: Square,
    pub to: Square,
    pub color: Rgba,
    pub label: Option<String>,
}

#[derive(Clone, Default)]
pub struct BoardSpec {
    pub flipped: bool,
    pub last_move: Option<(Square, Square)>,
    pub arrows: Vec<BoardArrow>,
    pub marks: Vec<(Square, Rgba)>,
    /// (petak, teks, warna) — badge klasifikasi di pojok kanan atas petak
    pub badge: Option<(Square, String, Rgba)>,
}

fn sq_xy(sq: Square, flipped: bool, s: f32, off: f32) -> (f32, f32) {
    let f = sq.file() as i32 as f32;
    let r = sq.rank() as i32 as f32;
    if flipped {
        (off + (7.0 - f) * s, off + r * s)
    } else {
        (off + f * s, off + (7.0 - r) * s)
    }
}

fn draw_arrow(pm: &mut Pixmap, a: (f32, f32), b: (f32, f32), s: f32, c: Rgba) {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let len = (dx * dx + dy * dy).sqrt().max(1.0);
    let (ux, uy) = (dx / len, dy / len);
    let (nx, ny) = (-uy, ux);
    let w = s * 0.1;
    let head_len = s * 0.42;
    let head_w = s * 0.2;
    let start = (a.0 + ux * s * 0.18, a.1 + uy * s * 0.18);
    let tip = (b.0 - ux * s * 0.08, b.1 - uy * s * 0.08);
    let shaft_end = (tip.0 - ux * head_len, tip.1 - uy * head_len);
    let mut pb = PathBuilder::new();
    pb.move_to(start.0 + nx * w, start.1 + ny * w);
    pb.line_to(shaft_end.0 + nx * w, shaft_end.1 + ny * w);
    pb.line_to(shaft_end.0 + nx * head_w, shaft_end.1 + ny * head_w);
    pb.line_to(tip.0, tip.1);
    pb.line_to(shaft_end.0 - nx * head_w, shaft_end.1 - ny * head_w);
    pb.line_to(shaft_end.0 - nx * w, shaft_end.1 - ny * w);
    pb.line_to(start.0 - nx * w, start.1 - ny * w);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(
            &p,
            &paint(c),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
}

/// Papan catur sebagai PNG. `px` = lebar gambar (termasuk bingkai tipis).
pub fn board_img(board: &Board, spec: &BoardSpec, px: u32) -> Pixmap {
    let border = (px as f32 * 0.012).max(2.0);
    let s = (px as f32 - 2.0 * border) / 8.0;
    let mut pm = Pixmap::new(px, px).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(0x31, 0x2e, 0x2b, 255));
    for r in 0..8u32 {
        for f in 0..8u32 {
            let sq = Square::from_coords(shakmaty::File::new(f), shakmaty::Rank::new(r));
            let (x, y) = sq_xy(sq, spec.flipped, s, border);
            let light = (f + r) % 2 == 1;
            fill_rect(&mut pm, x, y, s, s, if light { LIGHT } else { DARK });
        }
    }
    if let Some((a, b)) = spec.last_move {
        for sq in [a, b] {
            let (x, y) = sq_xy(sq, spec.flipped, s, border);
            fill_rect(&mut pm, x, y, s, s, HIGHLIGHT);
        }
    }
    for (sq, c) in &spec.marks {
        let (x, y) = sq_xy(*sq, spec.flipped, s, border);
        fill_rect(&mut pm, x, y, s, s, *c);
    }
    // Koordinat di dalam petak
    let fs = s * 0.2;
    for i in 0..8u32 {
        let file = shakmaty::File::new(if spec.flipped { 7 - i } else { i });
        let bottom_rank = if spec.flipped {
            shakmaty::Rank::Eighth
        } else {
            shakmaty::Rank::First
        };
        let sq = Square::from_coords(file, bottom_rank);
        let (x, y) = sq_xy(sq, spec.flipped, s, border);
        let light = (sq.file() as u32 + sq.rank() as u32) % 2 == 1;
        draw_text(
            &mut pm,
            &file.char().to_string(),
            fs,
            x + s - 3.0,
            y + s - 3.0,
            2,
            if light { DARK } else { LIGHT },
            true,
        );
        let rank = shakmaty::Rank::new(if spec.flipped { i } else { 7 - i });
        let left_file = if spec.flipped {
            shakmaty::File::H
        } else {
            shakmaty::File::A
        };
        let sq = Square::from_coords(left_file, rank);
        let (x, y) = sq_xy(sq, spec.flipped, s, border);
        let light = (sq.file() as u32 + sq.rank() as u32) % 2 == 1;
        draw_text(
            &mut pm,
            &rank.char().to_string(),
            fs,
            x + 3.0,
            y + fs + 1.0,
            0,
            if light { DARK } else { LIGHT },
            true,
        );
    }
    // Buah
    for (sq, piece) in board.clone().into_iter() {
        let (x, y) = sq_xy(sq, spec.flipped, s, border);
        crate::pieces::draw_on(&mut pm, piece.color, piece.role, x, y, s);
    }
    // Panah
    for a in &spec.arrows {
        let (x1, y1) = sq_xy(a.from, spec.flipped, s, border);
        let (x2, y2) = sq_xy(a.to, spec.flipped, s, border);
        draw_arrow(
            &mut pm,
            (x1 + s / 2.0, y1 + s / 2.0),
            (x2 + s / 2.0, y2 + s / 2.0),
            s,
            a.color,
        );
    }
    for a in &spec.arrows {
        let Some(l) = &a.label else { continue };
        let (x1, y1) = sq_xy(a.from, spec.flipped, s, border);
        let (x2, y2) = sq_xy(a.to, spec.flipped, s, border);
        let (ax, ay) = (x1 + s / 2.0, y1 + s / 2.0);
        let (dx, dy) = (x2 - x1, y2 - y1);
        let len = (dx * dx + dy * dy).sqrt().max(1.0);
        let (px_, py_) = (ax + dx / len * s * 0.42, ay + dy / len * s * 0.42);
        let solid = [a.color[0], a.color[1], a.color[2], 255];
        fill_circle(&mut pm, px_, py_, s * 0.19, [255, 255, 255, 255]);
        fill_circle(&mut pm, px_, py_, s * 0.16, solid);
        draw_text(
            &mut pm,
            l,
            s * 0.2,
            px_,
            py_ + s * 0.07,
            1,
            [255, 255, 255, 255],
            true,
        );
    }
    // Badge klasifikasi
    if let Some((sq, t, c)) = &spec.badge {
        let (x, y) = sq_xy(*sq, spec.flipped, s, border);
        let (cx, cy) = (
            (x + s - s * 0.12).min(px as f32 - s * 0.2),
            (y + s * 0.12).max(s * 0.2),
        );
        fill_circle(&mut pm, cx, cy, s * 0.24, [255, 255, 255, 255]);
        fill_circle(&mut pm, cx, cy, s * 0.21, *c);
        let tp = if t.chars().count() >= 2 {
            s * 0.2
        } else {
            s * 0.26
        };
        draw_text(
            &mut pm,
            t,
            tp,
            cx,
            cy + tp * 0.36,
            1,
            [255, 255, 255, 255],
            true,
        );
    }
    pm
}

/// Grafik peluang menang Putih per ply (gaya "game arc"): area putih = keunggulan Putih.
/// `marks` = (ply, warna) untuk titik kesalahan/langkah hebat.
pub fn eval_chart_img(curve: &[f64], marks: &[(usize, Rgba)], w: u32, h: u32) -> Pixmap {
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(0x40, 0x3e, 0x3b, 255));
    let n = curve.len().max(2);
    let (wf, hf) = (w as f32, h as f32);
    let xy = |i: usize, v: f64| -> (f32, f32) {
        (
            i as f32 / (n - 1) as f32 * wf,
            hf - (v.clamp(0.0, 100.0) as f32 / 100.0) * hf,
        )
    };
    let mut pb = PathBuilder::new();
    pb.move_to(0.0, hf);
    for (i, v) in curve.iter().enumerate() {
        let (x, y) = xy(i, *v);
        pb.line_to(x, y);
    }
    pb.line_to(wf, hf);
    pb.close();
    if let Some(p) = pb.finish() {
        pm.fill_path(
            &p,
            &paint([245, 245, 245, 255]),
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    // Garis tengah 50%
    let mut mid = PathBuilder::new();
    mid.move_to(0.0, hf / 2.0);
    mid.line_to(wf, hf / 2.0);
    if let Some(p) = mid.finish() {
        let st = Stroke {
            width: 1.0,
            ..Default::default()
        };
        pm.stroke_path(
            &p,
            &paint([150, 150, 150, 160]),
            &st,
            Transform::identity(),
            None,
        );
    }
    for (ply, c) in marks {
        if let Some(v) = curve.get(*ply) {
            let (x, y) = xy(*ply, *v);
            fill_rect(&mut pm, x - 1.0, 0.0, 2.0, hf, [c[0], c[1], c[2], 90]);
            fill_circle(&mut pm, x, y, 6.0, [255, 255, 255, 255]);
            fill_circle(&mut pm, x, y, 4.5, *c);
        }
    }
    pm
}

/// Satu baris statistik kelas untuk kartu ringkasan.
pub struct ClassRow {
    pub label: String,
    pub badge: String,
    pub color: Rgba,
    pub white: usize,
    pub black: usize,
}

/// Kartu ringkasan berwarna: nama pemain, akurasi, dan jumlah tiap klasifikasi.
pub fn summary_img(
    white: &str,
    black: &str,
    acc_w: f64,
    acc_b: f64,
    rows: &[ClassRow],
    you: Option<Color>,
    w: u32,
) -> Pixmap {
    let row_h = 34.0;
    let head = 150.0;
    let h = (head + rows.len() as f32 * row_h + 20.0) as u32;
    let mut pm = Pixmap::new(w, h).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(0, 0, 0, 0));
    let wf = w as f32;
    rounded_rect(
        &mut pm,
        0.0,
        0.0,
        wf,
        h as f32,
        18.0,
        [0x26, 0x25, 0x22, 255],
    );
    let col_w = wf * 0.62;
    let col_b = wf * 0.85;
    let name = |n: &str, c: Color| {
        if you == Some(c) {
            format!("{} (kamu)", n)
        } else {
            n.to_string()
        }
    };
    draw_text(
        &mut pm,
        &name(white, Color::White),
        20.0,
        col_w,
        40.0,
        1,
        [235, 235, 235, 255],
        true,
    );
    draw_text(
        &mut pm,
        &name(black, Color::Black),
        20.0,
        col_b,
        40.0,
        1,
        [235, 235, 235, 255],
        true,
    );
    draw_text(
        &mut pm,
        "Akurasi",
        22.0,
        28.0,
        100.0,
        0,
        [200, 200, 200, 255],
        true,
    );
    for (x, acc, light) in [(col_w, acc_w, true), (col_b, acc_b, false)] {
        rounded_rect(
            &mut pm,
            x - 62.0,
            64.0,
            124.0,
            54.0,
            10.0,
            if light {
                [245, 245, 245, 255]
            } else {
                [0x40, 0x3e, 0x3b, 255]
            },
        );
        draw_text(
            &mut pm,
            &format!("{:.1}", acc),
            32.0,
            x,
            103.0,
            1,
            if light {
                [30, 30, 30, 255]
            } else {
                [255, 255, 255, 255]
            },
            true,
        );
    }
    let mut y = head;
    for (i, r) in rows.iter().enumerate() {
        if i % 2 == 0 {
            fill_rect(
                &mut pm,
                14.0,
                y - 4.0,
                wf - 28.0,
                row_h,
                [0x2e, 0x2c, 0x29, 255],
            );
        }
        fill_circle(&mut pm, 42.0, y + row_h / 2.0 - 4.0, 13.0, r.color);
        let tp = if r.badge.chars().count() >= 2 {
            13.0
        } else {
            16.0
        };
        draw_text(
            &mut pm,
            &r.badge,
            tp,
            42.0,
            y + row_h / 2.0 - 4.0 + tp * 0.36,
            1,
            [255, 255, 255, 255],
            true,
        );
        draw_text(
            &mut pm,
            &r.label,
            19.0,
            70.0,
            y + row_h / 2.0 + 2.0,
            0,
            [r.color[0], r.color[1], r.color[2], 255],
            true,
        );
        for (x, n) in [(col_w, r.white), (col_b, r.black)] {
            let c = if n > 0 {
                [r.color[0], r.color[1], r.color[2], 255]
            } else {
                [120, 120, 120, 255]
            };
            draw_text(
                &mut pm,
                &n.to_string(),
                21.0,
                x,
                y + row_h / 2.0 + 3.0,
                1,
                c,
                true,
            );
        }
        y += row_h;
    }
    pm
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::{Chess, Position};

    #[test]
    fn renders_images() {
        let pos = crate::features::pos_from_fen(
            "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4",
        )
        .unwrap();
        let spec = BoardSpec {
            flipped: false,
            last_move: Some((Square::F8, Square::C5)),
            arrows: vec![
                BoardArrow {
                    from: Square::F3,
                    to: Square::G5,
                    color: RED,
                    label: Some("1".into()),
                },
                BoardArrow {
                    from: Square::E1,
                    to: Square::G1,
                    color: GREEN,
                    label: None,
                },
            ],
            marks: vec![(Square::F7, [200, 40, 40, 90])],
            badge: Some((Square::C5, "??".into(), [220, 50, 50, 255])),
        };
        let png = png(&board_img(pos.board(), &spec, 480));
        assert!(png.len() > 1000);
        std::fs::write(std::env::temp_dir().join("board_test.png"), &png).unwrap();
        let curve: Vec<f64> = (0..60)
            .map(|i| 50.0 + 40.0 * ((i as f64) / 8.0).sin())
            .collect();
        std::fs::write(
            std::env::temp_dir().join("chart_test.png"),
            super::png(&eval_chart_img(
                &curve,
                &[(10, [220, 50, 50, 255]), (25, [27, 172, 166, 255])],
                900,
                200,
            )),
        )
        .unwrap();
        let rows = vec![
            ClassRow {
                label: "Brilian".into(),
                badge: "!!".into(),
                color: [27, 172, 166, 255],
                white: 1,
                black: 0,
            },
            ClassRow {
                label: "Blunder".into(),
                badge: "??".into(),
                color: [220, 50, 50, 255],
                white: 0,
                black: 2,
            },
        ];
        std::fs::write(
            std::env::temp_dir().join("summary_test.png"),
            super::png(&summary_img(
                "geen",
                "rina",
                88.4,
                91.7,
                &rows,
                Some(Color::White),
                760,
            )),
        )
        .unwrap();
        let _ = Chess::default().turn();
    }
}
