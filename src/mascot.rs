//! Karakter maskot: Bidu (pion, sahabat pengguna), lima mentor, dan rival Bayang.
//! SVG dibuat oleh `tools/mascots.py` dan di-embed lewat `mascot_data.rs`; dirender dengan resvg
//! menjadi tekstur egui (di-cache per ukuran).

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use eframe::egui;
use tiny_skia::{Pixmap, Transform};

#[path = "mascot_data.rs"]
mod data;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Who {
    Bidu,
    Lompa,
    Dirga,
    Teguh,
    Sri,
    Wira,
    Bayang,
}

impl Who {
    pub fn key(self) -> &'static str {
        match self {
            Who::Bidu => "bidu",
            Who::Lompa => "lompa",
            Who::Dirga => "dirga",
            Who::Teguh => "teguh",
            Who::Sri => "sri",
            Who::Wira => "wira",
            Who::Bayang => "bayang",
        }
    }
    pub fn from_key(k: &str) -> Who {
        match k {
            "lompa" => Who::Lompa,
            "dirga" => Who::Dirga,
            "teguh" => Who::Teguh,
            "sri" => Who::Sri,
            "wira" => Who::Wira,
            "bayang" => Who::Bayang,
            _ => Who::Bidu,
        }
    }
    /// Nama tampilan + peran.
    pub fn name(self) -> &'static str {
        match self {
            Who::Bidu => "Bidu",
            Who::Lompa => "Lompa",
            Who::Dirga => "Dirga",
            Who::Teguh => "Teguh",
            Who::Sri => "Sri",
            Who::Wira => "Pak Wira",
            Who::Bayang => "Bayang",
        }
    }
    pub fn role(self) -> &'static str {
        match self {
            Who::Bidu => "sahabatmu",
            Who::Lompa => "mentor taktik",
            Who::Dirga => "mentor strategi",
            Who::Teguh => "mentor endgame",
            Who::Sri => "mentor pembukaan",
            Who::Wira => "penjaga raja",
            Who::Bayang => "rival",
        }
    }
    /// Warna khas karakter (untuk aksen kartu).
    pub fn color(self) -> egui::Color32 {
        match self {
            Who::Bidu => egui::Color32::from_rgb(127, 176, 79),
            Who::Lompa => egui::Color32::from_rgb(239, 155, 78),
            Who::Dirga => egui::Color32::from_rgb(100, 163, 220),
            Who::Teguh => egui::Color32::from_rgb(163, 168, 176),
            Who::Sri => egui::Color32::from_rgb(174, 134, 221),
            Who::Wira => egui::Color32::from_rgb(232, 185, 71),
            Who::Bayang => egui::Color32::from_rgb(255, 90, 78),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Mood {
    Senang,
    Bangga,
    Kaget,
    Berpikir,
    Cemas,
    Sedih,
    Bertekad,
    Ngantuk,
    Pesta,
}

impl Mood {
    pub fn key(self) -> &'static str {
        match self {
            Mood::Senang => "senang",
            Mood::Bangga => "bangga",
            Mood::Kaget => "kaget",
            Mood::Berpikir => "berpikir",
            Mood::Cemas => "cemas",
            Mood::Sedih => "sedih",
            Mood::Bertekad => "bertekad",
            Mood::Ngantuk => "ngantuk",
            Mood::Pesta => "pesta",
        }
    }
}

fn svg_of(who: Who, mood: Mood) -> Option<&'static str> {
    let key = format!("{}_{}", who.key(), mood.key());
    data::SVGS.iter().find(|(k, _)| *k == key).map(|(_, s)| *s)
}

/// Raster RGBA (tidak premultiplied) berukuran `w` × `h` piksel.
pub fn raster(who: Who, mood: Mood, w: u32) -> Option<(Vec<u8>, [usize; 2])> {
    static TREES: OnceLock<Mutex<HashMap<(Who, Mood), resvg::usvg::Tree>>> = OnceLock::new();
    let trees = TREES.get_or_init(Default::default);
    let mut guard = trees.lock().ok()?;
    if !guard.contains_key(&(who, mood)) {
        let t = resvg::usvg::Tree::from_str(svg_of(who, mood)?, &resvg::usvg::Options::default()).ok()?;
        guard.insert((who, mood), t);
    }
    let t = guard.get(&(who, mood))?;
    let size = t.size();
    let h = ((w as f32) * size.height() / size.width()).round().max(1.0) as u32;
    let mut pm = Pixmap::new(w.max(1), h)?;
    let s = w as f32 / size.width();
    resvg::render(t, Transform::from_scale(s, s), &mut pm.as_mut());
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for p in pm.pixels() {
        let c = p.demultiply();
        out.extend_from_slice(&[c.red(), c.green(), c.blue(), c.alpha()]);
    }
    Some((out, [w as usize, h as usize]))
}

/// Gambar karakter dengan lebar `width` poin. Tekstur di-cache di memori egui.
pub fn show(ui: &mut egui::Ui, who: Who, mood: Mood, width: f32) -> egui::Response {
    let ppp = ui.ctx().pixels_per_point();
    let px = (width * ppp).round().max(8.0) as u32;
    let id = egui::Id::new(("mascot", who, mood, px));
    let tex: Option<egui::TextureHandle> = ui.ctx().memory_mut(|m| m.data.get_temp(id));
    let tex = match tex {
        Some(t) => Some(t),
        None => raster(who, mood, px).map(|(rgba, size)| {
            let img = egui::ColorImage::from_rgba_unmultiplied(size, &rgba);
            let t = ui.ctx().load_texture(format!("mascot-{}-{}-{}", who.key(), mood.key(), px), img, egui::TextureOptions::LINEAR);
            ui.ctx().memory_mut(|m| m.data.insert_temp(id, t.clone()));
            t
        }),
    };
    match tex {
        Some(t) => {
            let s = t.size_vec2();
            let h = width * s.y / s.x.max(1.0);
            ui.add(egui::Image::new((t.id(), egui::vec2(width, h))))
        }
        None => ui.allocate_response(egui::vec2(width, width), egui::Sense::hover()),
    }
}

/// Gelembung bicara: karakter di kiri, teks di kanan.
pub fn speech(ui: &mut egui::Ui, who: Who, mood: Mood, size: f32, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal_top(|ui| {
        show(ui, who, mood, size);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            add(ui);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_characters_render() {
        for who in [Who::Bidu, Who::Lompa, Who::Dirga, Who::Teguh, Who::Sri, Who::Wira, Who::Bayang] {
            for mood in [Mood::Senang, Mood::Bangga, Mood::Kaget, Mood::Berpikir, Mood::Cemas, Mood::Sedih, Mood::Bertekad, Mood::Ngantuk, Mood::Pesta] {
                let (px, [w, h]) = raster(who, mood, 64).expect("render");
                assert_eq!(px.len(), w * h * 4);
                assert!(px.chunks(4).filter(|p| p[3] > 0).count() > 400, "{:?} {:?} kosong", who, mood);
            }
        }
    }
}
