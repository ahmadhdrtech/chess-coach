//! Aturan akhir partai (FIDE Laws of Chess, pasal 5 & 9): skakmat, pat, pengulangan posisi,
//! aturan 50/75 langkah, dan materi tidak cukup. Bisa diatur di Analisis → Alat dan Pengaturan.

use serde::{Deserialize, Serialize};
use shakmaty::{Chess, Color, Position};

/// Pengaturan aturan remis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DrawRules {
    /// 0 = mati, 3 = pengulangan tiga kali (klaim), 5 = lima kali (otomatis FIDE)
    pub repetition: u8,
    /// 0 = mati, 50 = aturan 50 langkah (klaim), 75 = 75 langkah (otomatis FIDE)
    pub fifty: u8,
    /// Remis bila kedua pihak tidak punya materi untuk mat
    pub insufficient: bool,
}

impl Default for DrawRules {
    fn default() -> Self {
        DrawRules {
            repetition: 3,
            fifty: 50,
            insufficient: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ending {
    Checkmate { winner: Color },
    Stalemate,
    Repetition(usize),
    MoveRule(u32),
    Insufficient,
}

impl Ending {
    pub fn is_draw(&self) -> bool {
        !matches!(self, Ending::Checkmate { .. })
    }

    /// Hasil PGN ("1-0", "0-1", "1/2-1/2").
    pub fn result(&self) -> &'static str {
        match self {
            Ending::Checkmate { winner: Color::White } => "1-0",
            Ending::Checkmate { winner: Color::Black } => "0-1",
            _ => "1/2-1/2",
        }
    }

    /// Kalimat singkat untuk banner / status.
    pub fn label(&self) -> String {
        match self {
            Ending::Checkmate { winner } => format!("Skakmat — {} menang", crate::features::color_name(*winner)),
            Ending::Stalemate => "Remis — pat (tidak ada langkah sah, raja tidak diskak)".into(),
            Ending::Repetition(n) => format!("Remis — posisi yang sama terulang {} kali", n),
            Ending::MoveRule(n) => format!("Remis — aturan {} langkah (tanpa makan & tanpa langkah pion)", n),
            Ending::Insufficient => "Remis — materi tidak cukup untuk skakmat".into(),
        }
    }

    pub fn short(&self) -> &'static str {
        match self {
            Ending::Checkmate { .. } => "Skakmat",
            Ending::Stalemate => "Pat",
            Ending::Repetition(_) => "Pengulangan",
            Ending::MoveRule(_) => "Aturan langkah",
            Ending::Insufficient => "Materi tidak cukup",
        }
    }
}

/// Kunci posisi untuk pengulangan: penempatan buah, giliran, hak rokade, petak en passant.
fn key(p: &Chess) -> String {
    let fen = crate::features::fen_of(p);
    fen.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
}

/// Berapa kali posisi terakhir di `history` (posisi awal … posisi sekarang) sudah muncul.
pub fn repetitions(history: &[Chess]) -> usize {
    let Some(last) = history.last() else { return 0 };
    let k = key(last);
    // Pengulangan hanya mungkin sejak langkah ireversibel terakhir (halfmove clock)
    let span = (last.halfmoves() as usize + 1).min(history.len());
    history[history.len() - span..].iter().filter(|p| key(p) == k).count()
}

/// Apakah partai berakhir di posisi terakhir `history` menurut aturan `r`?
pub fn ending(history: &[Chess], r: &DrawRules) -> Option<Ending> {
    let pos = history.last()?;
    if pos.is_checkmate() {
        return Some(Ending::Checkmate { winner: !pos.turn() });
    }
    if pos.is_stalemate() {
        return Some(Ending::Stalemate);
    }
    if r.insufficient && pos.is_insufficient_material() {
        return Some(Ending::Insufficient);
    }
    if r.repetition > 0 {
        let n = repetitions(history);
        if n >= r.repetition as usize {
            return Some(Ending::Repetition(n));
        }
    }
    if r.fifty > 0 && pos.halfmoves() >= r.fifty as u32 * 2 {
        return Some(Ending::MoveRule(r.fifty as u32));
    }
    None
}

/// Peringatan dini (belum berakhir): mis. "posisi ini sudah muncul 2 kali".
pub fn warning(history: &[Chess], r: &DrawRules) -> Option<String> {
    let pos = history.last()?;
    if r.repetition > 0 {
        let n = repetitions(history);
        if n >= 2 && n < r.repetition as usize {
            return Some(format!(
                "Posisi ini sudah muncul {} kali — {} kali = remis",
                n, r.repetition
            ));
        }
    }
    if r.fifty > 0 {
        let left = (r.fifty as u32 * 2).saturating_sub(pos.halfmoves());
        if left > 0 && left <= 20 {
            return Some(format!(
                "Aturan {} langkah: {} langkah lagi tanpa makan/gerak pion = remis",
                r.fifty,
                left.div_ceil(2)
            ));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use shakmaty::{fen::Fen, CastlingMode};

    fn play(start: &str, ucis: &[&str]) -> Vec<Chess> {
        let pos: Chess = start
            .parse::<Fen>()
            .unwrap()
            .into_position(CastlingMode::Standard)
            .unwrap();
        let mut h = vec![pos.clone()];
        let mut p = pos;
        for u in ucis {
            let m = crate::features::uci_to_move(&p, u).unwrap();
            p.play_unchecked(&m);
            h.push(p.clone());
        }
        h
    }

    const START: &str = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";

    #[test]
    fn threefold_and_fivefold() {
        let shuffle = ["g1f3", "g8f6", "f3g1", "f6g8"];
        let two: Vec<&str> = shuffle.iter().chain(shuffle.iter()).copied().collect();
        let h = play(START, &two);
        assert_eq!(repetitions(&h), 3);
        let r3 = DrawRules::default();
        assert_eq!(ending(&h, &r3), Some(Ending::Repetition(3)));
        let r5 = DrawRules { repetition: 5, ..r3 };
        assert_eq!(ending(&h, &r5), None);
        assert!(warning(&h, &r5).is_some());
        let off = DrawRules { repetition: 0, ..r3 };
        assert_eq!(ending(&h, &off), None);
    }

    #[test]
    fn move_rules_and_material() {
        let h = play("8/8/4k3/8/8/3RK3/8/8 w - - 99 80", &["d3d4"]);
        assert_eq!(ending(&h, &DrawRules::default()), Some(Ending::MoveRule(50)));
        assert_eq!(ending(&h, &DrawRules { fifty: 75, ..Default::default() }), None);
        let kk = play("8/8/4k3/8/8/4K3/8/8 w - - 0 1", &[]);
        assert_eq!(ending(&kk, &DrawRules::default()), Some(Ending::Insufficient));
        assert_eq!(ending(&kk, &DrawRules { insufficient: false, ..Default::default() }), None);
        // Skakmat menang atas aturan 50 langkah
        let mate = play("6k1/5ppp/8/8/8/8/8/R5K1 w - - 99 80", &["a1a8"]);
        assert_eq!(ending(&mate, &DrawRules::default()), Some(Ending::Checkmate { winner: Color::White }));
    }
}

/// Kontrol pengaturan aturan remis (dipakai di Analisis → Alat dan Pengaturan). True bila berubah.
pub fn rules_ui(ui: &mut eframe::egui::Ui, r: &mut DrawRules) -> bool {
    use crate::theme;
    let mut changed = false;
    let w = ui.available_width().min(420.0);
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.label(theme::medium("Pengulangan posisi"))
        .on_hover_text("Posisi yang sama (buah, giliran, hak rokade, en passant) muncul beberapa kali. FIDE: 3 kali = remis bila diklaim, 5 kali = remis otomatis.");
    changed |= theme::seg_w(ui, &mut r.repetition, &[(3u8, "3 kali"), (5u8, "5 kali"), (0u8, "Mati")], w);
    ui.add_space(4.0);
    ui.label(theme::medium("Tanpa makan & tanpa langkah pion"))
        .on_hover_text("Tidak ada makan buah dan tidak ada langkah pion selama N langkah (tiap pihak). FIDE: 50 langkah = remis bila diklaim, 75 langkah = otomatis.");
    changed |= theme::seg_w(ui, &mut r.fifty, &[(50u8, "50 langkah"), (75u8, "75 langkah"), (0u8, "Mati")], w);
    ui.add_space(4.0);
    ui.label(theme::medium("Materi tidak cukup untuk mat"))
        .on_hover_text("Raja vs Raja, Raja+Gajah atau Raja+Kuda vs Raja, Raja+Gajah vs Raja+Gajah dengan gajah sewarna petak.");
    changed |= theme::seg_w(ui, &mut r.insufficient, &[(true, "Remis otomatis"), (false, "Abaikan")], w);
    ui.add_space(4.0);
    ui.label(theme::small(
        "Skakmat dan pat selalu mengakhiri partai. Aturan ini berlaku di tab Main dan penanda akhir partai di papan Analisis.",
    ));
    changed
}
