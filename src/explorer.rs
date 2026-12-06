//! Opening Explorer lokal: statistik langkah dari partai-partai di arsip pengguna sendiri.
//! Tidak butuh internet maupun token. Indeks dibangun sekali lalu di-cache; dibangun ulang bila
//! jumlah partai di arsip berubah.

use std::collections::HashMap;

use shakmaty::{san::San, Chess, Color, Position};

use crate::features;
use crate::online::{ExplorerMove, ExplorerResult};

/// Kunci posisi: 4 kolom pertama FEN (tanpa penghitung langkah) agar transposisi tergabung.
pub fn pos_key(pos: &Chess) -> String {
    features::fen_of(pos)
        .split(' ')
        .take(4)
        .collect::<Vec<_>>()
        .join(" ")
}

#[derive(Default, Clone)]
struct MoveStat {
    san: String,
    white: u64,
    draws: u64,
    black: u64,
    /// Partai yang dimainkan pengguna dengan langkah ini: (menang, seri, kalah)
    mine: (u64, u64, u64),
}

#[derive(Default)]
pub struct LocalIndex {
    /// Jumlah partai saat indeks dibangun (untuk deteksi perubahan arsip)
    pub games: usize,
    map: HashMap<String, HashMap<String, MoveStat>>,
}

/// Sisi yang dihitung.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Side {
    All,
    MeWhite,
    MeBlack,
}

impl LocalIndex {
    /// `games` = (pgn, pengguna main putih?)
    pub fn build(games: &[(String, Option<bool>)], side: Side) -> LocalIndex {
        let mut idx = LocalIndex {
            games: games.len(),
            map: HashMap::new(),
        };
        for (pgn, user_white) in games {
            match (side, user_white) {
                (Side::MeWhite, Some(false)) | (Side::MeBlack, Some(true)) => continue,
                (Side::MeWhite | Side::MeBlack, None) => continue,
                _ => {}
            }
            for g in crate::analysis::parse_pgn(pgn) {
                let (w, d, b) = match g.info.result.as_str() {
                    "1-0" => (1, 0, 0),
                    "0-1" => (0, 0, 1),
                    "1/2-1/2" => (0, 1, 0),
                    _ => continue,
                };
                let mut pos = g
                    .start_fen
                    .as_deref()
                    .and_then(features::pos_from_fen)
                    .unwrap_or_default();
                for san in g.sans.iter().take(40) {
                    let Ok(s) = san.parse::<San>() else { break };
                    let Ok(m) = s.to_move(&pos) else { break };
                    let st = idx
                        .map
                        .entry(pos_key(&pos))
                        .or_default()
                        .entry(features::move_to_uci(&m))
                        .or_default();
                    if st.san.is_empty() {
                        st.san = San::from_move(&pos, &m).to_string();
                    }
                    st.white += w;
                    st.draws += d;
                    st.black += b;
                    if let Some(uw) = user_white {
                        let mover_is_user = (pos.turn() == Color::White) == *uw;
                        if mover_is_user {
                            let user_won = if *uw { w == 1 } else { b == 1 };
                            let user_lost = if *uw { b == 1 } else { w == 1 };
                            st.mine.0 += user_won as u64;
                            st.mine.1 += d;
                            st.mine.2 += user_lost as u64;
                        }
                    }
                    pos.play_unchecked(&m);
                }
            }
        }
        idx
    }

    /// Statistik untuk posisi `pos`, dalam bentuk yang sama dengan hasil Lichess.
    pub fn lookup(&self, pos: &Chess) -> ExplorerResult {
        let mut r = ExplorerResult::default();
        if let Some(m) = self.map.get(&pos_key(pos)) {
            let mut moves: Vec<ExplorerMove> = m
                .iter()
                .map(|(uci, s)| ExplorerMove {
                    uci: uci.clone(),
                    san: s.san.clone(),
                    average_rating: None,
                    white: s.white,
                    draws: s.draws,
                    black: s.black,
                })
                .collect();
            moves.sort_by(|a, b| b.total().cmp(&a.total()).then(a.san.cmp(&b.san)));
            for mv in &moves {
                r.white += mv.white;
                r.draws += mv.draws;
                r.black += mv.black;
            }
            r.moves = moves;
        }
        r
    }

    /// Skor pengguna dengan langkah `uci` di posisi `pos`: (menang, seri, kalah)
    pub fn mine(&self, pos: &Chess, uci: &str) -> Option<(u64, u64, u64)> {
        let st = self.map.get(&pos_key(pos))?.get(uci)?;
        let t = st.mine.0 + st.mine.1 + st.mine.2;
        (t > 0).then_some(st.mine)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn counts_moves_from_archive() {
        let g1 = "[White \"a\"]\n[Black \"b\"]\n[Result \"1-0\"]\n\n1. e4 e5 2. Nf3 Nc6 1-0\n"
            .to_string();
        let g2 = "[White \"a\"]\n[Black \"b\"]\n[Result \"0-1\"]\n\n1. e4 c5 0-1\n".to_string();
        let g3 =
            "[White \"a\"]\n[Black \"b\"]\n[Result \"1/2-1/2\"]\n\n1. d4 d5 1/2-1/2\n".to_string();
        let idx = LocalIndex::build(
            &[(g1, Some(true)), (g2, Some(true)), (g3, Some(false))],
            Side::All,
        );
        let r = idx.lookup(&Chess::default());
        assert_eq!(r.moves[0].san, "e4");
        assert_eq!(r.moves[0].total(), 2);
        assert_eq!((r.white, r.draws, r.black), (1, 1, 1));
        assert_eq!(idx.mine(&Chess::default(), "e2e4"), Some((1, 0, 1)));
        let only_white = LocalIndex::build(&[], Side::MeWhite);
        assert_eq!(only_white.lookup(&Chess::default()).moves.len(), 0);
    }
}
