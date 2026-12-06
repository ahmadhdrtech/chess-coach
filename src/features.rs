//! Fitur statis posisi: materi, SEE (static exchange), buah menggantung, ancaman,
//! peluang taktik (garpu, mat 1 langkah), keselamatan raja, struktur pion, fase.

use shakmaty::san::San;
use shakmaty::{
    attacks, Bitboard, Board, CastlingMode, Chess, Color, File, Move, Position, Rank, Role, Square,
};

pub fn value(role: Role) -> i32 {
    match role {
        Role::Pawn => 1,
        Role::Knight => 3,
        Role::Bishop => 3,
        Role::Rook => 5,
        Role::Queen => 9,
        Role::King => 100,
    }
}

pub fn role_name(role: Role) -> &'static str {
    match role {
        Role::Pawn => "Pion",
        Role::Knight => "Kuda",
        Role::Bishop => "Gajah",
        Role::Rook => "Benteng",
        Role::Queen => "Ratu",
        Role::King => "Raja",
    }
}

pub fn color_name(c: Color) -> &'static str {
    match c {
        Color::White => "Putih",
        Color::Black => "Hitam",
    }
}

/// Total materi (tanpa raja) untuk satu warna.
pub fn material(board: &Board, c: Color) -> i32 {
    let mut total = 0;
    for role in [
        Role::Pawn,
        Role::Knight,
        Role::Bishop,
        Role::Rook,
        Role::Queen,
    ] {
        total += (board.by_color(c) & board.by_role(role)).count() as i32 * value(role);
    }
    total
}

/// Materi non-pion kedua pihak.
pub fn non_pawn_material(board: &Board) -> i32 {
    let mut total = 0;
    for role in [Role::Knight, Role::Bishop, Role::Rook, Role::Queen] {
        total += board.by_role(role).count() as i32 * value(role);
    }
    total
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub enum Phase {
    Opening,
    Middlegame,
    Endgame,
}

impl Phase {
    pub fn label(self) -> &'static str {
        match self {
            Phase::Opening => "Pembukaan",
            Phase::Middlegame => "Middlegame",
            Phase::Endgame => "Endgame",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Phase::Opening => "opening",
            Phase::Middlegame => "middlegame",
            Phase::Endgame => "endgame",
        }
    }
    pub fn from_key(k: &str) -> Phase {
        match k {
            "opening" => Phase::Opening,
            "endgame" => Phase::Endgame,
            _ => Phase::Middlegame,
        }
    }
}

pub fn phase(pos: &Chess) -> Phase {
    let npm = non_pawn_material(pos.board());
    let queens = pos.board().by_role(Role::Queen).count();
    if npm <= 26 || (queens == 0 && npm <= 32) {
        Phase::Endgame
    } else if pos.fullmoves().get() <= 12 && npm >= 54 {
        Phase::Opening
    } else {
        Phase::Middlegame
    }
}

fn least_valuable_attacker(
    board: &Board,
    sq: Square,
    side: Color,
    occupied: Bitboard,
) -> Option<(Square, Role)> {
    let attackers = board.attacks_to(sq, side, occupied) & occupied;
    for role in [
        Role::Pawn,
        Role::Knight,
        Role::Bishop,
        Role::Rook,
        Role::Queen,
        Role::King,
    ] {
        if let Some(from) = (attackers & board.by_role(role)).first() {
            if role == Role::King {
                let rest = occupied ^ Bitboard::from_square(from);
                let defenders = board.attacks_to(sq, side.other(), rest) & rest;
                if defenders.any() {
                    return None;
                }
            }
            return Some((from, role));
        }
    }
    None
}

/// Static Exchange Evaluation untuk langkah makan `m` (dalam satuan pion).
/// Positif = pihak yang melangkah untung materi dari rangkaian tukar-menukar di kotak tujuan.
pub fn see(board: &Board, m: &Move) -> i32 {
    let (from, to) = match m {
        Move::Normal { from, to, .. } => (*from, *to),
        Move::EnPassant { from, to } => (*from, *to),
        _ => return 0,
    };
    let mover = match board.color_at(from) {
        Some(c) => c,
        None => return 0,
    };
    let mut occupied = board.occupied();
    let mut gain = [0i32; 40];
    gain[0] = m.capture().map(value).unwrap_or(0);
    if let Some(p) = m.promotion() {
        gain[0] += value(p) - 1;
    }
    if let Move::EnPassant { .. } = m {
        let cap_sq = Square::from_coords(to.file(), from.rank());
        occupied ^= Bitboard::from_square(cap_sq);
    }
    let mut a_role = m.promotion().unwrap_or(m.role());
    let mut from_bb = Bitboard::from_square(from);
    let mut side = mover;
    let mut d = 0usize;
    loop {
        d += 1;
        if d >= gain.len() {
            break;
        }
        side = side.other();
        gain[d] = value(a_role) - gain[d - 1];
        occupied ^= from_bb;
        match least_valuable_attacker(board, to, side, occupied) {
            Some((sq, role)) => {
                from_bb = Bitboard::from_square(sq);
                a_role = role;
            }
            None => break,
        }
    }
    while d > 1 {
        d -= 1;
        gain[d - 1] = -((-gain[d - 1]).max(gain[d]));
    }
    gain[0]
}

/// Buah warna `c` yang bisa dimakan lawan dengan untung (berdasarkan SEE, abaikan giliran).
#[derive(Clone, Debug)]
pub struct Hanging {
    pub square: Square,
    pub role: Role,
    pub gain: i32,
    pub attacker: Role,
}

pub fn hanging_pieces(board: &Board, c: Color) -> Vec<Hanging> {
    let mut out = Vec::new();
    let occ = board.occupied();
    for sq in board.by_color(c) & !board.by_role(Role::King) {
        let role = board.role_at(sq).unwrap();
        if let Some((from, a_role)) = least_valuable_attacker(board, sq, c.other(), occ) {
            let m = Move::Normal {
                role: a_role,
                from,
                capture: Some(role),
                to: sq,
                promotion: None,
            };
            let g = see(board, &m);
            if g > 0 {
                out.push(Hanging {
                    square: sq,
                    role,
                    gain: g,
                    attacker: a_role,
                });
            }
        }
    }
    out.sort_by(|a, b| b.gain.cmp(&a.gain));
    out
}

/// Satu ancaman/peluang konkret.
#[derive(Clone, Debug)]
pub struct Tactic {
    pub mv: Move,
    pub san: String,
    pub kind: TacticKind,
    /// Perkiraan keuntungan materi (pion); 1000 = mat.
    pub gain: i32,
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TacticKind {
    Mate,
    WinMaterial,
    Fork,
    Promotion,
}

/// Peluang taktis untuk pihak yang mendapat giliran di `pos`.
pub fn opportunities(pos: &Chess) -> Vec<Tactic> {
    let mut out: Vec<Tactic> = Vec::new();
    let board = pos.board();
    let us = pos.turn();
    for m in pos.legal_moves() {
        let san = San::from_move(pos, &m).to_string();
        let mut after = pos.clone();
        after.play_unchecked(&m);
        if after.is_checkmate() {
            out.push(Tactic {
                mv: m.clone(),
                san: san.clone(),
                kind: TacticKind::Mate,
                gain: 1000,
                text: format!("{} langsung mat!", san),
            });
            continue;
        }
        if m.is_capture() {
            let g = see(board, &m);
            if g > 0 {
                let cap = m.capture().map(role_name).unwrap_or("buah");
                out.push(Tactic {
                    mv: m.clone(),
                    san: san.clone(),
                    kind: TacticKind::WinMaterial,
                    gain: g,
                    text: format!("{} memakan {} dan untung ±{} poin materi", san, cap, g),
                });
                continue;
            }
        }
        if let Some(p) = m.promotion() {
            // promosi yang aman
            if hanging_square_gain(after.board(), m.to(), us) <= 0 {
                out.push(Tactic {
                    mv: m.clone(),
                    san: san.clone(),
                    kind: TacticKind::Promotion,
                    gain: value(p) - 1,
                    text: format!("{} promosi dengan aman", san),
                });
                continue;
            }
        }
        // Garpu: buah yang baru melangkah menyerang >= 2 sasaran bernilai,
        // dan buah itu sendiri tidak bisa dimakan dengan untung.
        let to = m.to();
        let mover_role = m.promotion().unwrap_or(m.role());
        if hanging_square_gain(after.board(), to, us) > 0 {
            continue;
        }
        let ab = after.board();
        let targets_bb = attacks::attacks(
            to,
            shakmaty::Piece {
                color: us,
                role: mover_role,
            },
            ab.occupied(),
        ) & ab.by_color(us.other());
        let mut targets = Vec::new();
        for t in targets_bb {
            let tr = ab.role_at(t).unwrap();
            let defended = (ab.attacks_to(t, us.other(), ab.occupied()) & ab.occupied()).any();
            if tr == Role::King || value(tr) > value(mover_role) || (!defended && value(tr) >= 3) {
                targets.push((t, tr));
            }
        }
        if targets.len() >= 2 {
            let names: Vec<String> = targets
                .iter()
                .map(|(sq, r)| format!("{} {}", role_name(*r), sq))
                .collect();
            let min_val = targets
                .iter()
                .map(|(_, r)| if *r == Role::King { 100 } else { value(*r) })
                .min()
                .unwrap_or(0);
            out.push(Tactic {
                mv: m.clone(),
                san: san.clone(),
                kind: TacticKind::Fork,
                gain: min_val.min(9),
                text: format!(
                    "{}: garpu — {} menyerang {} sekaligus",
                    san,
                    role_name(mover_role),
                    names.join(" & ")
                ),
            });
        }
    }
    out.sort_by(|a, b| b.gain.cmp(&a.gain));
    out.truncate(6);
    out
}

/// Keuntungan lawan jika memakan buah di `sq` (milik `owner`) sekarang.
fn hanging_square_gain(board: &Board, sq: Square, owner: Color) -> i32 {
    let role = match board.role_at(sq) {
        Some(r) => r,
        None => return 0,
    };
    match least_valuable_attacker(board, sq, owner.other(), board.occupied()) {
        Some((from, a_role)) => see(
            board,
            &Move::Normal {
                role: a_role,
                from,
                capture: Some(role),
                to: sq,
                promotion: None,
            },
        ),
        None => 0,
    }
}

/// Ancaman lawan terhadap pihak yang melangkah: "kalau aku diam (null move), apa yang lawan lakukan?"
pub fn threats_against_side_to_move(pos: &Chess) -> Vec<Tactic> {
    if pos.is_check() {
        // Saat skak, ancaman utamanya adalah skak itu sendiri.
        return Vec::new();
    }
    match pos.clone().swap_turn() {
        Ok(null) => opportunities(&null)
            .into_iter()
            .filter(|t| t.kind != TacticKind::Promotion || t.gain >= 3)
            .collect(),
        Err(_) => Vec::new(),
    }
}

#[derive(Clone, Debug, Default)]
pub struct KingSafety {
    pub shield: u32,
    pub open_files: u32,
    pub zone_attacks: u32,
    pub castled: bool,
    pub in_center: bool,
}

impl KingSafety {
    pub fn danger(&self) -> i32 {
        let mut d = 0i32;
        d += (3 - self.shield.min(3) as i32) * 2;
        d += self.open_files as i32 * 2;
        d += self.zone_attacks as i32;
        if self.in_center && !self.castled {
            d += 2;
        }
        d
    }
}

pub fn king_safety(board: &Board, c: Color) -> KingSafety {
    let ksq = match board.king_of(c) {
        Some(k) => k,
        None => return KingSafety::default(),
    };
    let kf = ksq.file() as i32;
    let dir = if c == Color::White { 1 } else { -1 };
    let own_pawns = board.by_color(c) & board.by_role(Role::Pawn);
    let mut shield = 0;
    let mut open_files = 0;
    for df in -1..=1 {
        let f = kf + df;
        if !(0..8).contains(&f) {
            continue;
        }
        let file = File::new(f as u32);
        let mut has_pawn_on_file = false;
        for sq in own_pawns {
            if sq.file() == file {
                has_pawn_on_file = true;
            }
        }
        if !has_pawn_on_file {
            open_files += 1;
        }
        for dr in 1..=2 {
            let r = ksq.rank() as i32 + dir * dr;
            if (0..8).contains(&r) {
                let sq = Square::from_coords(file, Rank::new(r as u32));
                if own_pawns.contains(sq) {
                    shield += 1;
                    break;
                }
            }
        }
    }
    let zone = attacks::king_attacks(ksq) | Bitboard::from_square(ksq);
    let mut zone_attacks = 0;
    for sq in zone {
        zone_attacks += (board.attacks_to(sq, c.other(), board.occupied())
            & !board.by_role(Role::Pawn))
        .count() as u32;
    }
    let back_rank = if c == Color::White {
        Rank::First
    } else {
        Rank::Eighth
    };
    let castled = ksq.rank() == back_rank && (kf >= 6 || kf <= 2);
    let in_center = (3..=5).contains(&kf);
    KingSafety {
        shield,
        open_files,
        zone_attacks,
        castled,
        in_center,
    }
}

#[derive(Clone, Debug, Default)]
pub struct PawnStructure {
    pub isolated: Vec<Square>,
    pub doubled_files: Vec<File>,
    pub passed: Vec<Square>,
}

pub fn pawn_structure(board: &Board, c: Color) -> PawnStructure {
    let own = board.by_color(c) & board.by_role(Role::Pawn);
    let enemy = board.by_color(c.other()) & board.by_role(Role::Pawn);
    let mut ps = PawnStructure::default();
    let mut file_count = [0u32; 8];
    for sq in own {
        file_count[sq.file() as usize] += 1;
    }
    for (f, n) in file_count.iter().enumerate() {
        if *n >= 2 {
            ps.doubled_files.push(File::new(f as u32));
        }
    }
    for sq in own {
        let f = sq.file() as i32;
        let left = if f > 0 {
            file_count[(f - 1) as usize]
        } else {
            0
        };
        let right = if f < 7 {
            file_count[(f + 1) as usize]
        } else {
            0
        };
        if left == 0 && right == 0 {
            ps.isolated.push(sq);
        }
        // Pion bebas: tidak ada pion lawan di depan pada file yang sama/berdekatan.
        let mut blocked = false;
        for e in enemy {
            let ef = e.file() as i32;
            if (ef - f).abs() <= 1 {
                let ahead = if c == Color::White {
                    e.rank() > sq.rank()
                } else {
                    e.rank() < sq.rank()
                };
                if ahead {
                    blocked = true;
                    break;
                }
            }
        }
        if !blocked {
            ps.passed.push(sq);
        }
    }
    ps
}

/// Jumlah buah minor yang belum dikembangkan dari petak awalnya.
pub fn undeveloped_minors(board: &Board, c: Color) -> u32 {
    let squares: [Square; 4] = if c == Color::White {
        [Square::B1, Square::G1, Square::C1, Square::F1]
    } else {
        [Square::B8, Square::G8, Square::C8, Square::F8]
    };
    let mut n = 0;
    for (i, sq) in squares.iter().enumerate() {
        let want = if i < 2 { Role::Knight } else { Role::Bishop };
        if board.piece_at(*sq)
            == Some(shakmaty::Piece {
                color: c,
                role: want,
            })
        {
            n += 1;
        }
    }
    n
}

/// File terbuka (tanpa pion sama sekali) dan semi-terbuka untuk warna c.
pub fn open_files(board: &Board) -> Vec<File> {
    let pawns = board.by_role(Role::Pawn);
    (0..8)
        .map(File::new)
        .filter(|f| !(pawns & Bitboard::from_file(*f)).any())
        .collect()
}

pub fn has_bishop_pair(board: &Board, c: Color) -> bool {
    (board.by_color(c) & board.by_role(Role::Bishop)).count() >= 2
}

/// Ubah PV (UCI) ke daftar SAN mulai dari `pos`.
pub fn pv_to_san(pos: &Chess, pv: &[String], max: usize) -> Vec<String> {
    let mut p = pos.clone();
    let mut out = Vec::new();
    for u in pv.iter().take(max) {
        let m = match uci_to_move(&p, u) {
            Some(m) => m,
            None => break,
        };
        out.push(shakmaty::san::SanPlus::from_move_and_play_unchecked(&mut p, &m).to_string());
    }
    out
}

/// Format PV dengan nomor langkah, mis. "18. Nf3 Qd7 19. O-O".
pub fn format_line(pos: &Chess, pv: &[String], max: usize) -> String {
    let sans = pv_to_san(pos, pv, max);
    let mut s = String::new();
    let mut num = pos.fullmoves().get();
    let mut turn = pos.turn();
    for (i, san) in sans.iter().enumerate() {
        if turn == Color::White {
            s.push_str(&format!("{}. ", num));
        } else if i == 0 {
            s.push_str(&format!("{}... ", num));
        }
        s.push_str(san);
        s.push(' ');
        if turn == Color::Black {
            num += 1;
        }
        turn = turn.other();
    }
    s.trim_end().to_string()
}

pub fn uci_to_move(pos: &Chess, uci: &str) -> Option<Move> {
    shakmaty::uci::UciMove::from_ascii(uci.as_bytes())
        .ok()?
        .to_move(pos)
        .ok()
}

pub fn move_to_uci(m: &Move) -> String {
    m.to_uci(CastlingMode::Standard).to_string()
}

pub fn fen_of(pos: &Chess) -> String {
    shakmaty::fen::Fen::from_position(pos.clone(), shakmaty::EnPassantMode::Legal).to_string()
}

pub fn pos_from_fen(fen: &str) -> Option<Chess> {
    shakmaty::fen::Fen::from_ascii(fen.as_bytes())
        .ok()?
        .into_position(CastlingMode::Standard)
        .ok()
}

/// Materi selisih (c dikurangi lawan).
pub fn material_diff(board: &Board, c: Color) -> i32 {
    material(board, c) - material(board, c.other())
}

/// Mainkan PV sampai `plies` langkah dan kembalikan perubahan selisih materi untuk `c`.
pub fn material_swing(pos: &Chess, pv: &[String], plies: usize, c: Color) -> i32 {
    let start = material_diff(pos.board(), c);
    let mut p = pos.clone();
    let mut best_end = start;
    for (i, u) in pv.iter().take(plies).enumerate() {
        match uci_to_move(&p, u) {
            Some(m) => p.play_unchecked(&m),
            None => break,
        }
        // Ukur setelah respon lawan (jumlah ply genap) agar tidak menghitung "setengah tukar".
        if i % 2 == 1 {
            best_end = material_diff(p.board(), c);
        }
        if p.is_checkmate() {
            return if p.turn() == c { -50 } else { 50 };
        }
    }
    best_end - start
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn see_basic() {
        // Putih: Bxe5? dipertahankan pion d6 -> rugi.
        let pos = pos_from_fen("4k3/8/3p4/4n3/8/2B5/8/4K3 w - - 0 1").unwrap();
        let m = uci_to_move(&pos, "c3e5").unwrap();
        assert_eq!(see(pos.board(), &m), 0); // B(3) makan N(3), dibalas pion: 3-3=0
        let pos = pos_from_fen("4k3/8/8/4n3/8/2B5/8/4K3 w - - 0 1").unwrap();
        let m = uci_to_move(&pos, "c3e5").unwrap();
        assert_eq!(see(pos.board(), &m), 3);
        let pos = pos_from_fen("4k3/8/3p4/4r3/8/2B5/8/4K3 w - - 0 1").unwrap();
        let m = uci_to_move(&pos, "c3e5").unwrap();
        assert_eq!(see(pos.board(), &m), 2);
    }

    #[test]
    fn fork_detected() {
        // Nc7+ garpu Raja e8 dan Benteng a8
        let pos = pos_from_fen("r3k3/8/8/1N6/8/8/8/4K3 w - - 0 1").unwrap();
        let ops = opportunities(&pos);
        assert!(
            ops.iter()
                .any(|t| t.kind == TacticKind::Fork && t.san.starts_with("Nc7")),
            "{:?}",
            ops.iter().map(|t| &t.text).collect::<Vec<_>>()
        );
    }

    #[test]
    fn mate_in_one_threat() {
        // Hitam mengancam Qxh2# ? Putih melangkah; null move -> hitam punya mat
        let pos = pos_from_fen("6k1/5ppp/8/8/8/6Pq/5P1P/5BKR w - - 0 1").unwrap();
        let _ = threats_against_side_to_move(&pos);
        let pos =
            pos_from_fen("r1bqkb1r/pppp1ppp/2n2n2/4p2Q/2B1P3/8/PPPP1PPP/RNB1K1NR w KQkq - 4 4")
                .unwrap();
        let ops = opportunities(&pos);
        assert!(ops
            .iter()
            .any(|t| t.kind == TacticKind::Mate && t.san.contains("Qxf7")));
    }
}
