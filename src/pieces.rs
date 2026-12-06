//! Gambar bidak vektor (set "cburnett", Colin M.L. Burnett — GPLv2+, dipakai juga oleh Lichess).
//! Gajah punya mitra dengan celah diagonal sehingga jelas beda dari pion, di ukuran kecil sekalipun.
//! Dipakai oleh papan di aplikasi (tekstur egui) dan gambar papan di dokumen ekspor (tiny-skia).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use shakmaty::{Color, Role};
use tiny_skia::{Pixmap, Transform};

fn svg(color: Color, role: Role) -> &'static str {
    match (color, role) {
        (Color::White, Role::King) => include_str!("../assets/pieces/wK.svg"),
        (Color::White, Role::Queen) => include_str!("../assets/pieces/wQ.svg"),
        (Color::White, Role::Rook) => include_str!("../assets/pieces/wR.svg"),
        (Color::White, Role::Bishop) => include_str!("../assets/pieces/wB.svg"),
        (Color::White, Role::Knight) => include_str!("../assets/pieces/wN.svg"),
        (Color::White, Role::Pawn) => include_str!("../assets/pieces/wP.svg"),
        (Color::Black, Role::King) => include_str!("../assets/pieces/bK.svg"),
        (Color::Black, Role::Queen) => include_str!("../assets/pieces/bQ.svg"),
        (Color::Black, Role::Rook) => include_str!("../assets/pieces/bR.svg"),
        (Color::Black, Role::Bishop) => include_str!("../assets/pieces/bB.svg"),
        (Color::Black, Role::Knight) => include_str!("../assets/pieces/bN.svg"),
        (Color::Black, Role::Pawn) => include_str!("../assets/pieces/bP.svg"),
    }
}

fn tree(color: Color, role: Role) -> &'static resvg::usvg::Tree {
    static TREES: OnceLock<HashMap<(bool, Role), resvg::usvg::Tree>> = OnceLock::new();
    let map = TREES.get_or_init(|| {
        let mut m = HashMap::new();
        for c in [Color::White, Color::Black] {
            for r in [
                Role::King,
                Role::Queen,
                Role::Rook,
                Role::Bishop,
                Role::Knight,
                Role::Pawn,
            ] {
                let t = resvg::usvg::Tree::from_str(svg(c, r), &resvg::usvg::Options::default())
                    .expect("SVG bidak tidak valid");
                m.insert((c == Color::White, r), t);
            }
        }
        m
    });
    &map[&(color == Color::White, role)]
}

/// Gambar bidak berukuran `px` × `px` (latar transparan). Hasil di-cache.
pub fn raster(color: Color, role: Role, px: u32) -> Pixmap {
    static CACHE: OnceLock<Mutex<HashMap<(bool, Role, u32), Pixmap>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let key = (color == Color::White, role, px);
    if let Some(p) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return p;
    }
    let t = tree(color, role);
    let mut pm = Pixmap::new(px.max(1), px.max(1)).expect("ukuran pixmap");
    let s = px as f32 / t.size().width().max(t.size().height());
    resvg::render(t, Transform::from_scale(s, s), &mut pm.as_mut());
    if let Ok(mut c) = cache.lock() {
        c.insert(key, pm.clone());
    }
    pm
}

/// Gambar ke pixmap lain di posisi (x, y) dengan ukuran `size` (piksel).
pub fn draw_on(dst: &mut Pixmap, color: Color, role: Role, x: f32, y: f32, size: f32) {
    let t = tree(color, role);
    let s = size / t.size().width().max(t.size().height());
    resvg::render(
        t,
        Transform::from_row(s, 0.0, 0.0, s, x, y),
        &mut dst.as_mut(),
    );
}

/// Gambar RGBA (tidak premultiplied) untuk tekstur egui.
pub fn rgba_unpremultiplied(color: Color, role: Role, px: u32) -> Vec<u8> {
    let pm = raster(color, role, px);
    let mut out = Vec::with_capacity((px * px * 4) as usize);
    for p in pm.pixels() {
        let c = p.demultiply();
        out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_pieces_render() {
        for c in [Color::White, Color::Black] {
            for r in [
                Role::King,
                Role::Queen,
                Role::Rook,
                Role::Bishop,
                Role::Knight,
                Role::Pawn,
            ] {
                let p = raster(c, r, 64);
                assert!(
                    p.pixels().iter().filter(|x| x.alpha() > 0).count() > 300,
                    "{:?} {:?} kosong",
                    c,
                    r
                );
            }
        }
    }
}
