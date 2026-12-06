//! Widget papan catur untuk egui (gaya chess.com):
//! - klik atau seret-lepas (drag & drop) untuk melangkah
//! - klik-kanan + seret = panah; klik kanan = tandai petak
//!   (tanpa tombol: oranye, Shift: hijau, Ctrl: merah, Alt: biru); klik kiri menghapus anotasi
//! - sorotan langkah terakhir, skak, premove, titik langkah legal, panah engine, badge klasifikasi

use eframe::egui::{
    self, Align2, Color32, FontId, PointerButton, Pos2, Rect, Sense, Shape, Stroke, Vec2,
};
use shakmaty::{Board, Chess, Color, File, Move, Piece, Position, Rank, Role, Square};

pub const ARROW_BEST: Color32 = Color32::from_rgba_premultiplied(30, 150, 60, 200);
pub const ARROW_THREAT: Color32 = Color32::from_rgba_premultiplied(200, 40, 40, 200);

const ANNOT_COLORS: [Color32; 4] = [
    Color32::from_rgba_premultiplied(230, 150, 0, 210), // oranye (default)
    Color32::from_rgba_premultiplied(60, 160, 60, 210), // hijau (Shift)
    Color32::from_rgba_premultiplied(200, 50, 50, 210), // merah (Ctrl)
    Color32::from_rgba_premultiplied(40, 110, 210, 210), // biru (Alt)
];

#[derive(Clone, Debug)]
pub struct Arrow {
    pub from: Square,
    pub to: Square,
    pub color: Color32,
    /// Label kecil (mis. urutan langkah "1", "2") yang digambar di pangkal panah
    pub label: Option<String>,
}

impl Arrow {
    pub fn new(from: Square, to: Square, color: Color32) -> Arrow {
        Arrow {
            from,
            to,
            color,
            label: None,
        }
    }
    pub fn labeled(mut self, l: impl Into<String>) -> Arrow {
        self.label = Some(l.into());
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Movable {
    #[default]
    None,
    Color(Color),
    Both,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardEvent {
    /// Klik kiri pada petak (tanpa seret)
    Click(Square),
    /// Mulai menyeret buah dari petak ini
    Pick(Square),
    /// Buah dilepas: dari -> ke
    Drop { from: Square, to: Square },
    /// Klik kanan tanpa seret
    RightClick(Square),
}

#[derive(Default)]
pub struct BoardView {
    /// Id unik per papan (anotasi & status seret disimpan per id)
    pub id: &'static str,
    pub flipped: bool,
    pub last_move: Option<(Square, Square)>,
    pub selected: Option<Square>,
    pub targets: Vec<Square>,
    pub arrows: Vec<Arrow>,
    pub marks: Vec<(Square, Color32)>,
    pub badges: Vec<(Square, String, Color32)>,
    pub premoves: Vec<(Square, Square)>,
    pub movable: Movable,
    pub max_size: f32,
    /// Panah engine bertingkat ketebalannya (panah terakhir paling tebal)
    pub fade_arrows: bool,
}

#[derive(Clone, Default)]
struct DragState {
    left_from: Option<Square>,
    right_from: Option<Square>,
}

#[derive(Clone, Default)]
struct Annotations {
    arrows: Vec<(Square, Square, usize)>,
    marks: Vec<(Square, usize)>,
}

fn glyphs(role: Role) -> (&'static str, &'static str) {
    // (isi/filled, kontur/outline)
    match role {
        Role::King => ("\u{265A}", "\u{2654}"),
        Role::Queen => ("\u{265B}", "\u{2655}"),
        Role::Rook => ("\u{265C}", "\u{2656}"),
        Role::Bishop => ("\u{265D}", "\u{2657}"),
        Role::Knight => ("\u{265E}", "\u{2658}"),
        Role::Pawn => ("\u{265F}", "\u{2659}"),
    }
}

fn square_rect(origin: Pos2, size: f32, sq: Square, flipped: bool) -> Rect {
    let f = sq.file() as i32;
    let r = sq.rank() as i32;
    let (col, row) = if flipped { (7 - f, r) } else { (f, 7 - r) };
    Rect::from_min_size(
        Pos2::new(origin.x + col as f32 * size, origin.y + row as f32 * size),
        Vec2::splat(size),
    )
}

fn square_at(origin: Pos2, size: f32, p: Pos2, flipped: bool) -> Option<Square> {
    let col = ((p.x - origin.x) / size).floor() as i32;
    let row = ((p.y - origin.y) / size).floor() as i32;
    if !(0..8).contains(&col) || !(0..8).contains(&row) {
        return None;
    }
    let (f, r) = if flipped {
        (7 - col, row)
    } else {
        (col, 7 - row)
    };
    Some(Square::from_coords(
        File::new(f as u32),
        Rank::new(r as u32),
    ))
}

/// Tekstur bidak (gambar vektor cburnett yang dirasterisasi sekali, dengan mipmap agar tajam di semua ukuran).
fn piece_texture(ctx: &egui::Context, color: Color, role: Role) -> egui::TextureHandle {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static TEX: OnceLock<Mutex<HashMap<(bool, Role), egui::TextureHandle>>> = OnceLock::new();
    let map = TEX.get_or_init(Default::default);
    let key = (color == Color::White, role);
    let mut m = map.lock().unwrap();
    m.entry(key)
        .or_insert_with(|| {
            const PX: u32 = 192;
            let img = egui::ColorImage::from_rgba_unmultiplied(
                [PX as usize, PX as usize],
                &crate::pieces::rgba_unpremultiplied(color, role, PX),
            );
            let opt =
                egui::TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
            ctx.load_texture(
                format!("piece-{}-{:?}", if key.0 { "w" } else { "b" }, role),
                img,
                opt,
            )
        })
        .clone()
}

pub fn draw_piece(painter: &egui::Painter, center: Pos2, size: f32, color: Color, role: Role) {
    let tex = piece_texture(painter.ctx(), color, role);
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    painter.image(tex.id(), rect, uv, Color32::WHITE);
}

fn draw_arrow(painter: &egui::Painter, a: Pos2, b: Pos2, size: f32, color: Color32, scale: f32) {
    let dir = (b - a).normalized();
    let width = size * 0.16 * scale;
    let head_len = size * 0.42 * scale.max(0.7);
    let head_w = size * 0.38 * scale.max(0.7);
    let start = a + dir * size * 0.18;
    let shaft_end = b - dir * head_len;
    painter.line_segment([start, shaft_end], Stroke::new(width, color));
    let normal = Vec2::new(-dir.y, dir.x);
    let tip = b - dir * size * 0.08;
    painter.add(Shape::convex_polygon(
        vec![
            tip,
            shaft_end + normal * head_w,
            shaft_end - normal * head_w,
        ],
        color,
        Stroke::NONE,
    ));
}

fn modifier_color(m: egui::Modifiers) -> usize {
    if m.shift {
        1
    } else if m.ctrl || m.command {
        2
    } else if m.alt {
        3
    } else {
        0
    }
}

/// Petak raja yang sedang di-skak (untuk sorotan merah).
pub fn check_square(pos: &Chess) -> Option<Square> {
    if pos.is_check() {
        pos.board().king_of(pos.turn())
    } else {
        None
    }
}

/// Hapus semua panah/tanda pengguna pada papan `id`.
pub fn clear_annotations(ctx: &egui::Context, id: &str) {
    let aid = egui::Id::new(("board_annot", id));
    ctx.data_mut(|d| d.insert_temp(aid, Annotations::default()));
}

impl BoardView {
    /// Gambar posisi catur biasa.
    pub fn show_pos(&self, ui: &mut egui::Ui, pos: &Chess) -> Vec<BoardEvent> {
        self.show(ui, pos.board(), check_square(pos))
    }

    /// Gambar papan dari `Board` (bisa papan "bayangan" untuk premove).
    pub fn show(&self, ui: &mut egui::Ui, board: &Board, check: Option<Square>) -> Vec<BoardEvent> {
        let mut events = Vec::new();
        let label_w = 0.0;
        let side = if self.max_size > 0.0 {
            self.max_size
        } else {
            board_side(ui, 0.0, 0.0, 720.0)
        };
        let (resp, painter) = ui.allocate_painter(
            Vec2::new(side + label_w, side + label_w),
            Sense::click_and_drag(),
        );
        let origin = resp.rect.min + Vec2::new(label_w, 0.0);
        let sq_size = side / 8.0;
        let ctx = ui.ctx().clone();
        let drag_id = egui::Id::new(("board_drag", self.id));
        let annot_id = egui::Id::new(("board_annot", self.id));
        let mut drag: DragState = ctx.data(|d| d.get_temp(drag_id)).unwrap_or_default();
        let mut annot: Annotations = ctx.data(|d| d.get_temp(annot_id)).unwrap_or_default();
        let pointer = ctx.input(|i| i.pointer.interact_pos().or(i.pointer.hover_pos()));
        let press_origin = ctx.input(|i| i.pointer.press_origin());
        let modifiers = ctx.input(|i| i.modifiers);
        let sq_at = |p: Option<Pos2>| p.and_then(|p| square_at(origin, sq_size, p, self.flipped));
        let can_move = |sq: Square| -> bool {
            match (self.movable, board.color_at(sq)) {
                (Movable::None, _) | (_, None) => false,
                (Movable::Both, Some(_)) => true,
                (Movable::Color(c), Some(pc)) => c == pc,
            }
        };

        // ---------------- Input ----------------
        if resp.drag_started_by(PointerButton::Primary) {
            if let Some(sq) = sq_at(press_origin) {
                if can_move(sq) {
                    drag.left_from = Some(sq);
                    events.push(BoardEvent::Pick(sq));
                }
            }
        }
        if resp.drag_started_by(PointerButton::Secondary) {
            drag.right_from = sq_at(press_origin);
        }
        if resp.drag_stopped_by(PointerButton::Primary) {
            if let Some(from) = drag.left_from.take() {
                match sq_at(pointer) {
                    Some(to) if to != from => {
                        annot = Annotations::default();
                        events.push(BoardEvent::Drop { from, to });
                    }
                    _ => events.push(BoardEvent::Click(from)),
                }
            }
        }
        if resp.drag_stopped_by(PointerButton::Secondary) {
            if let (Some(from), Some(to)) = (drag.right_from.take(), sq_at(pointer)) {
                let c = modifier_color(modifiers);
                if from != to {
                    if let Some(i) = annot.arrows.iter().position(|a| a.0 == from && a.1 == to) {
                        let same = annot.arrows[i].2 == c;
                        annot.arrows.remove(i);
                        if !same {
                            annot.arrows.push((from, to, c));
                        }
                    } else {
                        annot.arrows.push((from, to, c));
                    }
                } else {
                    toggle_mark(&mut annot, from, c);
                    events.push(BoardEvent::RightClick(from));
                }
            }
        }
        if resp.clicked() {
            if let Some(sq) = sq_at(pointer) {
                annot = Annotations::default();
                events.push(BoardEvent::Click(sq));
            }
        }
        if resp.secondary_clicked() {
            if let Some(sq) = sq_at(pointer) {
                toggle_mark(&mut annot, sq, modifier_color(modifiers));
                events.push(BoardEvent::RightClick(sq));
            }
        }
        if !ctx.input(|i| i.pointer.primary_down()) && !resp.drag_stopped() {
            drag.left_from = None;
        }
        if !ctx.input(|i| i.pointer.secondary_down()) && !resp.drag_stopped() {
            drag.right_from = None;
        }

        // ---------------- Gambar ----------------
        for idx in 0..64u32 {
            let sq = Square::new(idx);
            let rect = square_rect(origin, sq_size, sq, self.flipped);
            let light = (sq.file() as u32 + sq.rank() as u32) % 2 == 1;
            painter.rect_filled(
                rect,
                0.0,
                if light {
                    crate::theme::board_light()
                } else {
                    crate::theme::board_dark()
                },
            );
        }
        if let Some((a, b)) = self.last_move {
            for s in [a, b] {
                painter.rect_filled(
                    square_rect(origin, sq_size, s, self.flipped),
                    0.0,
                    Color32::from_rgba_unmultiplied(245, 246, 110, 120),
                );
            }
        }
        for (a, b) in &self.premoves {
            for s in [*a, *b] {
                painter.rect_filled(
                    square_rect(origin, sq_size, s, self.flipped),
                    0.0,
                    Color32::from_rgba_unmultiplied(220, 60, 60, 110),
                );
            }
        }
        for (s, c) in &self.marks {
            painter.rect_filled(square_rect(origin, sq_size, *s, self.flipped), 0.0, *c);
        }
        for (s, c) in &annot.marks {
            let col = ANNOT_COLORS[*c];
            painter.rect_filled(
                square_rect(origin, sq_size, *s, self.flipped),
                0.0,
                Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 120),
            );
        }
        if let Some(k) = check {
            let r = square_rect(origin, sq_size, k, self.flipped);
            painter.circle_filled(
                r.center(),
                sq_size * 0.48,
                Color32::from_rgba_unmultiplied(230, 30, 30, 120),
            );
        }
        let selected = drag.left_from.or(self.selected);
        if let Some(s) = selected {
            painter.rect_filled(
                square_rect(origin, sq_size, s, self.flipped),
                0.0,
                Color32::from_rgba_unmultiplied(90, 160, 230, 120),
            );
        }
        // Sorot petak di bawah buah yang sedang diseret
        if drag.left_from.is_some() {
            if let Some(h) = sq_at(pointer) {
                painter.rect_stroke(
                    square_rect(origin, sq_size, h, self.flipped).shrink(1.5),
                    0.0,
                    Stroke::new(3.0_f32, Color32::from_white_alpha(180)),
                    egui::StrokeKind::Inside,
                );
            }
        }
        // Koordinat di dalam petak (angka kiri-atas di file paling kiri, huruf kanan-bawah di baris bawah)
        for i in 0..8u32 {
            let file = File::new(if self.flipped { 7 - i } else { i });
            let rank = Rank::new(if self.flipped { i } else { 7 - i });
            let bottom_sq = Square::from_coords(
                file,
                if self.flipped {
                    Rank::Eighth
                } else {
                    Rank::First
                },
            );
            let left_sq = Square::from_coords(if self.flipped { File::H } else { File::A }, rank);
            let col_of = |sq: Square| {
                if (sq.file() as u32 + sq.rank() as u32) % 2 == 1 {
                    crate::theme::board_dark()
                } else {
                    crate::theme::board_light()
                }
            };
            let rb = square_rect(origin, sq_size, bottom_sq, self.flipped);
            painter.text(
                rb.right_bottom() + Vec2::new(-3.0, -1.0),
                Align2::RIGHT_BOTTOM,
                file.char().to_string(),
                FontId::proportional((sq_size * 0.17).max(10.0)),
                col_of(bottom_sq),
            );
            let rl = square_rect(origin, sq_size, left_sq, self.flipped);
            painter.text(
                rl.left_top() + Vec2::new(3.0, 2.0),
                Align2::LEFT_TOP,
                rank.char().to_string(),
                FontId::proportional((sq_size * 0.17).max(10.0)),
                col_of(left_sq),
            );
        }
        let dragging = drag
            .left_from
            .filter(|_| ctx.input(|i| i.pointer.primary_down()));
        for sq in board.occupied() {
            if Some(sq) == dragging {
                continue;
            }
            if let Some(p) = board.piece_at(sq) {
                let r = square_rect(origin, sq_size, sq, self.flipped);
                draw_piece(&painter, r.center(), sq_size, p.color, p.role);
            }
        }
        for t in &self.targets {
            let r = square_rect(origin, sq_size, *t, self.flipped);
            if board.piece_at(*t).is_some() {
                painter.circle_stroke(
                    r.center(),
                    sq_size * 0.44,
                    Stroke::new(sq_size * 0.07, Color32::from_black_alpha(70)),
                );
            } else {
                painter.circle_filled(r.center(), sq_size * 0.15, Color32::from_black_alpha(70));
            }
        }
        for (i, a) in self.arrows.iter().enumerate() {
            if a.from == a.to {
                continue;
            }
            let pa = square_rect(origin, sq_size, a.from, self.flipped).center();
            let pb = square_rect(origin, sq_size, a.to, self.flipped).center();
            // Panah terakhir (paling atas) = utama; yang lain sedikit lebih tipis
            let rank = self.arrows.len() - 1 - i;
            let scale = if rank == 0 || !self.fade_arrows {
                1.0
            } else {
                (1.0 - 0.12 * rank as f32).max(0.5)
            };
            draw_arrow(&painter, pa, pb, sq_size, a.color, scale);
        }
        // Label panah digambar terakhir agar tidak tertutup panah lain
        for a in self.arrows.iter() {
            let Some(l) = &a.label else { continue };
            let pa = square_rect(origin, sq_size, a.from, self.flipped).center();
            let pb = square_rect(origin, sq_size, a.to, self.flipped).center();
            let p = if a.from == a.to {
                pa
            } else {
                pa + (pb - pa).normalized() * sq_size * 0.42
            };
            let solid = a.color.to_opaque();
            painter.circle_filled(p, sq_size * 0.17, solid);
            painter.circle_stroke(p, sq_size * 0.17, Stroke::new(1.5_f32, Color32::WHITE));
            painter.text(
                p,
                Align2::CENTER_CENTER,
                l,
                FontId::proportional(sq_size * 0.2),
                Color32::WHITE,
            );
        }
        for (from, to, c) in &annot.arrows {
            let pa = square_rect(origin, sq_size, *from, self.flipped).center();
            let pb = square_rect(origin, sq_size, *to, self.flipped).center();
            draw_arrow(&painter, pa, pb, sq_size, ANNOT_COLORS[*c], 1.0);
        }
        // Pratinjau panah yang sedang diseret
        if let (Some(from), Some(to)) = (drag.right_from, sq_at(pointer)) {
            if from != to && ctx.input(|i| i.pointer.secondary_down()) {
                let pa = square_rect(origin, sq_size, from, self.flipped).center();
                let pb = square_rect(origin, sq_size, to, self.flipped).center();
                let c = ANNOT_COLORS[modifier_color(modifiers)];
                draw_arrow(&painter, pa, pb, sq_size, c.gamma_multiply(0.7), 1.0);
            }
        }
        for (sq, text, color) in &self.badges {
            let r = square_rect(origin, sq_size, *sq, self.flipped);
            let c = Pos2::new(r.max.x - sq_size * 0.16, r.min.y + sq_size * 0.16);
            painter.circle_filled(c, sq_size * 0.17, *color);
            painter.circle_stroke(c, sq_size * 0.17, Stroke::new(1.5_f32, Color32::WHITE));
            painter.text(
                c,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(sq_size * 0.2),
                Color32::WHITE,
            );
        }
        // Buah yang diseret digambar paling atas, mengikuti kursor
        if let (Some(from), Some(p)) = (dragging, pointer) {
            if let Some(piece) = board.piece_at(from) {
                draw_piece(&painter, p, sq_size * 1.08, piece.color, piece.role);
            }
            ctx.request_repaint();
        }

        ctx.data_mut(|d| {
            d.insert_temp(drag_id, drag);
            d.insert_temp(annot_id, annot);
        });
        events
    }
}

fn toggle_mark(annot: &mut Annotations, sq: Square, c: usize) {
    if let Some(i) = annot.marks.iter().position(|m| m.0 == sq) {
        let same = annot.marks[i].1 == c;
        annot.marks.remove(i);
        if !same {
            annot.marks.push((sq, c));
        }
    } else {
        annot.marks.push((sq, c));
    }
}

/// Hitung sisi papan dari ruang yang tersedia (dikurangi ruang cadangan).
pub fn board_side(ui: &egui::Ui, reserve_w: f32, reserve_h: f32, max: f32) -> f32 {
    let a = ui.available_size();
    (a.x - reserve_w - 16.0)
        .min(a.y - reserve_h - 16.0)
        .min(max)
        .max(240.0)
}

/// Pusatkan papan di area tengah: menambah jarak atas, mengembalikan jarak kiri.
/// `extra_w` = lebar tambahan di kiri papan (bar evaluasi), `extra_h` = tinggi baris pemain dll.
pub fn center_pad(ui: &mut egui::Ui, side: f32, extra_w: f32, extra_h: f32) -> f32 {
    let a = ui.available_size();
    let top = ((a.y - side - extra_h) / 2.0).clamp(0.0, 60.0);
    ui.add_space(top);
    ((a.x - side - extra_w) / 2.0).max(0.0)
}

/// Bar evaluasi vertikal (peluang menang Putih 0..100).
pub fn eval_bar(ui: &mut egui::Ui, white_pct: f64, height: f32, flipped: bool, label: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(22.0, height), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 3.0, Color32::from_rgb(40, 40, 40));
    let frac = (white_pct / 100.0).clamp(0.0, 1.0) as f32;
    let white_rect = if flipped {
        Rect::from_min_max(
            rect.min,
            Pos2::new(rect.max.x, rect.min.y + rect.height() * frac),
        )
    } else {
        Rect::from_min_max(
            Pos2::new(rect.min.x, rect.max.y - rect.height() * frac),
            rect.max,
        )
    };
    p.rect_filled(white_rect, 3.0, Color32::from_rgb(235, 235, 235));
    let mid = rect.center().y;
    p.line_segment(
        [Pos2::new(rect.min.x, mid), Pos2::new(rect.max.x, mid)],
        Stroke::new(1.0_f32, Color32::from_rgb(200, 60, 60)),
    );
    p.text(
        Pos2::new(
            rect.center().x,
            if (white_pct >= 50.0) != flipped {
                rect.max.y - 4.0
            } else {
                rect.min.y + 4.0
            },
        ),
        if (white_pct >= 50.0) != flipped {
            Align2::CENTER_BOTTOM
        } else {
            Align2::CENTER_TOP
        },
        label,
        FontId::proportional(9.5),
        Color32::from_rgb(120, 120, 120),
    );
}

/// Bantuan: target legal dari petak `from`.
pub fn legal_targets(pos: &Chess, from: Square) -> Vec<Square> {
    pos.legal_moves()
        .iter()
        .filter(|m| m.from() == Some(from))
        .map(|m| match m {
            Move::Castle { king, rook } => {
                // Tampilkan tujuan raja (g/c) bukan petak benteng
                let file = if rook.file() > king.file() {
                    File::G
                } else {
                    File::C
                };
                Square::from_coords(file, king.rank())
            }
            _ => m.to(),
        })
        .collect()
}

/// Semua langkah legal dari `from` ke `to` (bisa >1 bila promosi).
pub fn matching_moves(pos: &Chess, from: Square, to: Square) -> Vec<Move> {
    pos.legal_moves()
        .iter()
        .filter(|m| {
            m.from() == Some(from)
                && match m {
                    Move::Castle { king, rook } => {
                        let file = if rook.file() > king.file() {
                            File::G
                        } else {
                            File::C
                        };
                        to == Square::from_coords(file, king.rank()) || to == *rook
                    }
                    _ => m.to() == to,
                }
        })
        .cloned()
        .collect()
}

/// Cari langkah legal dari `from` ke `to` (promosi default Ratu).
pub fn find_move(pos: &Chess, from: Square, to: Square) -> Option<Move> {
    let mut candidates = matching_moves(pos, from, to);
    candidates.sort_by_key(|m| match m.promotion() {
        Some(Role::Queen) => 0,
        Some(_) => 1,
        None => 0,
    });
    candidates.into_iter().next()
}

/// Apakah langkah dari->ke adalah promosi (butuh pilihan buah)?
pub fn is_promotion(pos: &Chess, from: Square, to: Square) -> bool {
    matching_moves(pos, from, to)
        .iter()
        .any(|m| m.is_promotion())
}

pub fn find_promotion(pos: &Chess, from: Square, to: Square, role: Role) -> Option<Move> {
    matching_moves(pos, from, to)
        .into_iter()
        .find(|m| m.promotion() == Some(role))
}

/// Petak (from,to) untuk sorotan langkah terakhir, termasuk rokade.
pub fn move_squares(m: &Move) -> (Square, Square) {
    match m {
        Move::Castle { king, rook } => {
            let file = if rook.file() > king.file() {
                File::G
            } else {
                File::C
            };
            (*king, Square::from_coords(file, king.rank()))
        }
        _ => (m.from().unwrap_or(m.to()), m.to()),
    }
}

pub fn uci_arrow(pos: &Chess, uci: &str, color: Color32) -> Option<Arrow> {
    let m = crate::features::uci_to_move(pos, uci)?;
    let (from, to) = move_squares(&m);
    Some(Arrow {
        from,
        to,
        color,
        label: None,
    })
}

/// Jendela kecil pemilihan buah promosi. Mengembalikan pilihan bila diklik,
/// `Some(None)` bila dibatalkan.
pub fn promotion_picker(ctx: &egui::Context, color: Color) -> Option<Option<Role>> {
    let mut out = None;
    egui::Window::new("Promosi")
        .collapsible(false)
        .resizable(false)
        .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label("Pilih buah promosi:");
            ui.horizontal(|ui| {
                for role in [Role::Queen, Role::Rook, Role::Bishop, Role::Knight] {
                    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(64.0), Sense::click());
                    let bg = if resp.hovered() {
                        crate::theme::board_dark()
                    } else {
                        crate::theme::board_light()
                    };
                    ui.painter().rect_filled(rect, 6.0, bg);
                    draw_piece(ui.painter(), rect.center(), 64.0, color, role);
                    if resp.clicked() {
                        out = Some(Some(role));
                    }
                }
            });
            if ui.button("Batal").clicked() {
                out = Some(None);
            }
        });
    out
}

// ---------------------------------------------------------------------------
// Premove: papan "bayangan" dan target pseudo-legal
// ---------------------------------------------------------------------------

/// Terapkan premove ke papan bayangan (abaikan langkah lawan yang belum terjadi).
pub fn apply_premove(board: &mut Board, from: Square, to: Square) {
    let Some(piece) = board.remove_piece_at(from) else {
        return;
    };
    // Rokade: raja melangkah dua petak -> pindahkan benteng juga
    if piece.role == Role::King && (from.file() as i32 - to.file() as i32).abs() == 2 {
        let (rook_from, rook_to) = if to.file() > from.file() {
            (
                Square::from_coords(File::H, from.rank()),
                Square::from_coords(File::F, from.rank()),
            )
        } else {
            (
                Square::from_coords(File::A, from.rank()),
                Square::from_coords(File::D, from.rank()),
            )
        };
        if let Some(r) = board.remove_piece_at(rook_from) {
            board.set_piece_at(rook_to, r);
        }
    }
    let last_rank = if piece.color == Color::White {
        Rank::Eighth
    } else {
        Rank::First
    };
    let piece = if piece.role == Role::Pawn && to.rank() == last_rank {
        Piece {
            color: piece.color,
            role: Role::Queen,
        }
    } else {
        piece
    };
    board.set_piece_at(to, piece);
}

/// Target premove untuk buah di `from` pada papan bayangan. Buah lawan dianggap bisa
/// berpindah, jadi garis serang hanya dihalangi buah sendiri.
pub fn premove_targets(board: &Board, from: Square, castling: bool) -> Vec<Square> {
    let Some(piece) = board.piece_at(from) else {
        return vec![];
    };
    let own = board.by_color(piece.color);
    let mut out: Vec<Square> = Vec::new();
    match piece.role {
        Role::Pawn => {
            let dir: i32 = if piece.color == Color::White { 1 } else { -1 };
            let r = from.rank() as i32 + dir;
            if (0..8).contains(&r) {
                for df in [-1, 0, 1] {
                    let f = from.file() as i32 + df;
                    if (0..8).contains(&f) {
                        out.push(Square::from_coords(
                            File::new(f as u32),
                            Rank::new(r as u32),
                        ));
                    }
                }
                let start = if piece.color == Color::White {
                    Rank::Second
                } else {
                    Rank::Seventh
                };
                if from.rank() == start {
                    out.push(Square::from_coords(
                        from.file(),
                        Rank::new((r + dir) as u32),
                    ));
                }
            }
        }
        _ => {
            for sq in shakmaty::attacks::attacks(from, piece, own) {
                out.push(sq);
            }
            if piece.role == Role::King && castling {
                let home = if piece.color == Color::White {
                    Rank::First
                } else {
                    Rank::Eighth
                };
                if from == Square::from_coords(File::E, home) {
                    out.push(Square::from_coords(File::G, home));
                    out.push(Square::from_coords(File::C, home));
                }
            }
        }
    }
    out.retain(|s| !own.contains(*s));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn premove_ghost_and_targets() {
        let pos = Chess::default();
        let mut b = pos.board().clone();
        // Premove berantai: e2-e4 lalu Bf1-c4
        let t = premove_targets(&b, Square::E2, true);
        assert!(t.contains(&Square::E4) && t.contains(&Square::D3));
        apply_premove(&mut b, Square::E2, Square::E4);
        let t2 = premove_targets(&b, Square::F1, true);
        assert!(t2.contains(&Square::C4) && t2.contains(&Square::A6));
        apply_premove(&mut b, Square::F1, Square::C4);
        apply_premove(&mut b, Square::G1, Square::F3);
        // Rokade premove memindahkan benteng
        assert!(premove_targets(&b, Square::E1, true).contains(&Square::G1));
        apply_premove(&mut b, Square::E1, Square::G1);
        assert_eq!(
            b.piece_at(Square::F1),
            Some(Piece {
                color: Color::White,
                role: Role::Rook
            })
        );
        assert_eq!(
            b.piece_at(Square::G1),
            Some(Piece {
                color: Color::White,
                role: Role::King
            })
        );
    }
}
