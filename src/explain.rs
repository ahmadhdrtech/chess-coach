//! Mesin penjelasan: menerangkan APA yang dilakukan setiap langkah secara konkret
//! (ancaman baru, ancaman yang ditangkis, paku, serangan tersingkap, korban, rokade,
//! perkembangan, file terbuka, pion bebas…) dan MENGAPA langkah A lebih baik dari B,
//! dengan menelusuri variasi engine sampai 5–10 langkah ke depan.

use shakmaty::{attacks, san::San, Bitboard, Board, Chess, Color, Move, Position, Role, Square};

use crate::analysis::win_pct;
use crate::engine::{PvLine, Score};
use crate::features::{self, role_name, Phase, TacticKind};

#[derive(Clone, Debug)]
pub struct StepExpl {
    pub ply: usize,
    /// Langkah dalam notasi UCI (untuk dimainkan di papan)
    pub uci: String,
    pub san: String,
    pub mover: Color,
    pub label: String,
    pub reasons: Vec<String>,
    /// Skor setelah langkah (sudut pandang Putih), bila tersedia
    pub eval: Option<Score>,
}

fn sq_name(s: Square) -> String {
    s.to_string()
}

fn piece_at_name(b: &Board, s: Square) -> String {
    b.role_at(s)
        .map(|r| format!("{} {}", role_name(r), sq_name(s)))
        .unwrap_or_else(|| sq_name(s))
}

/// Langkah dengan nomor, mis. "12. Nf3" / "12... Nf6".
pub fn numbered(pos: &Chess, san: &str) -> String {
    let n = pos.fullmoves().get();
    if pos.turn() == Color::White {
        format!("{}. {}", n, san)
    } else {
        format!("{}... {}", n, san)
    }
}

fn slider_dirs(role: Role) -> &'static [(i32, i32)] {
    match role {
        Role::Bishop => &[(1, 1), (1, -1), (-1, 1), (-1, -1)],
        Role::Rook => &[(1, 0), (-1, 0), (0, 1), (0, -1)],
        Role::Queen => &[
            (1, 1),
            (1, -1),
            (-1, 1),
            (-1, -1),
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
        ],
        _ => &[],
    }
}

/// Paku / tusuk sate yang diciptakan buah di `from` milik `c`.
fn pins_from(b: &Board, from: Square, c: Color) -> Vec<String> {
    let Some(role) = b.role_at(from) else {
        return vec![];
    };
    let mut out = Vec::new();
    for (df, dr) in slider_dirs(role) {
        let (mut f, mut r) = (from.file() as i32, from.rank() as i32);
        let mut first: Option<Square> = None;
        loop {
            f += df;
            r += dr;
            if !(0..8).contains(&f) || !(0..8).contains(&r) {
                break;
            }
            let s =
                Square::from_coords(shakmaty::File::new(f as u32), shakmaty::Rank::new(r as u32));
            match b.piece_at(s) {
                None => continue,
                Some(p) if p.color == c => break,
                Some(p) => {
                    if let Some(fs) = first {
                        if b.role_at(fs) == Some(Role::Pawn) {
                            break;
                        }
                        let fr = b.role_at(fs).unwrap();
                        if p.role == Role::King {
                            out.push(format!(
                                "memaku {} {} ke Raja (buah itu tidak boleh bergerak)",
                                role_name(fr),
                                fs
                            ));
                        } else if features::value(p.role) > features::value(fr)
                            && features::value(p.role) > features::value(role).min(5)
                        {
                            out.push(format!(
                                "memaku {} {} ke {} {}",
                                role_name(fr),
                                fs,
                                role_name(p.role),
                                s
                            ));
                        } else if features::value(fr) > features::value(p.role)
                            && fr != Role::Pawn
                            && features::value(fr) >= 5
                        {
                            out.push(format!(
                                "tusuk sate: {} {} diserang, di belakangnya {} {}",
                                role_name(fr),
                                fs,
                                role_name(p.role),
                                s
                            ));
                        }
                        break;
                    } else {
                        first = Some(s);
                    }
                }
            }
        }
    }
    out
}

/// Buah lawan bernilai yang diserang oleh buah-buah `c` (kecuali `exclude`).
fn attacked_targets(b: &Board, c: Color, exclude: Option<Square>) -> Vec<Square> {
    let mut out = Vec::new();
    for t in b.by_color(c.other()) {
        let Some(tr) = b.role_at(t) else { continue };
        if tr == Role::Pawn {
            continue;
        }
        let mut atk = b.attacks_to(t, c, b.occupied()) & b.by_color(c);
        if let Some(x) = exclude {
            atk &= !Bitboard::from_square(x);
        }
        if atk.any() {
            out.push(t);
        }
    }
    out
}

fn center_control(b: &Board, c: Color) -> u32 {
    [Square::D4, Square::E4, Square::D5, Square::E5]
        .iter()
        .map(|s| (b.attacks_to(*s, c, b.occupied()) & b.by_color(c)).count() as u32)
        .sum()
}

fn mobility(pos: &Chess, c: Color) -> usize {
    // Mobilitas semu: petak yang dijangkau Kuda/Gajah/Benteng/Ratu (tidak terpengaruh skak/giliran)
    let b = pos.board();
    let occ = b.occupied();
    let own = b.by_color(c);
    let mut n = 0;
    for sq in own & !b.by_role(Role::Pawn) & !b.by_role(Role::King) {
        if let Some(piece) = b.piece_at(sq) {
            n += (attacks::attacks(sq, piece, occ) & !own).count();
        }
    }
    n
}

/// Alasan-alasan konkret untuk satu langkah.
pub fn describe_move(before: &Chess, m: &Move) -> Vec<String> {
    let mover = before.turn();
    let opp = mover.other();
    let b0 = before.board();
    let mut after = before.clone();
    after.play_unchecked(m);
    let b1 = after.board();
    let mut r: Vec<String> = Vec::new();
    let to = m.to();
    let moved_role = m.promotion().unwrap_or(m.role());

    if after.is_checkmate() {
        r.push("SKAKMAT.".into());
        return r;
    }
    if let Move::Castle { king, rook } = m {
        let long = rook.file() < king.file();
        r.push(format!(
            "rokade {}: Raja ke tempat yang lebih aman dan Benteng terhubung ke tengah",
            if long {
                "panjang (sayap menteri) — sering berarti siap serangan pion di sayap raja"
            } else {
                "pendek"
            }
        ));
    }
    // Makan / korban
    if let Some(cap) = m.capture() {
        let g = features::see(b0, m);
        if g > 0 {
            r.push(format!(
                "memakan {} di {} dan untung ±{} poin materi",
                role_name(cap),
                to,
                g
            ));
        } else if g == 0 {
            r.push(format!(
                "memakan {} di {} — pertukaran seimbang",
                role_name(cap),
                to
            ));
        } else {
            r.push(format!(
                "memakan {} tetapi menyerahkan ±{} poin (korban demi inisiatif)",
                role_name(cap),
                -g
            ));
        }
    }
    if let Some(p) = m.promotion() {
        r.push(format!("promosi menjadi {}", role_name(p)));
    }
    // Skak
    if after.is_check() {
        let n = after.checkers().count();
        r.push(if n >= 2 {
            "skak ganda — Raja wajib melangkah".into()
        } else {
            "memberi skak (lawan wajib menanggapi)".into()
        });
    }
    // Ancaman baru: apa yang bisa dilakukan penggerak bila lawan "diam"
    let threats_after = features::threats_against_side_to_move(&after);
    let threats_before_set: Vec<String> = features::opportunities(before)
        .iter()
        .map(|t| features::move_to_uci(&t.mv))
        .collect();
    let mut new_threats: Vec<String> = threats_after
        .iter()
        .filter(|t| t.gain >= 2 || t.kind == TacticKind::Mate || t.kind == TacticKind::Fork)
        .filter(|t| !threats_before_set.contains(&features::move_to_uci(&t.mv)))
        .map(|t| match t.kind {
            TacticKind::Mate => format!("mengancam mat: {}", t.san),
            TacticKind::Fork => format!("mengancam garpu {}", t.text),
            _ => format!("mengancam {}", t.text),
        })
        .collect();
    new_threats.truncate(2);
    r.extend(new_threats);
    // Paku / tusuk sate dari buah yang baru bergerak
    if matches!(moved_role, Role::Bishop | Role::Rook | Role::Queen) {
        r.extend(pins_from(b1, to, mover).into_iter().take(1));
    }
    // Serangan tersingkap (buah lain penggerak kini menyerang buah lawan bernilai)
    let before_targets = attacked_targets(b0, mover, m.from());
    let disc: Vec<Square> = attacked_targets(b1, mover, Some(to))
        .into_iter()
        .filter(|t| {
            !before_targets.contains(t)
                && b1
                    .role_at(*t)
                    .map(|r| features::value(r) >= 3)
                    .unwrap_or(false)
        })
        .collect();
    if let Some(t) = disc.first() {
        r.push(format!(
            "membuka garis: serangan tersingkap ke {}",
            piece_at_name(b1, *t)
        ));
    }
    // Ancaman lawan yang ditangkis
    let opp_threats_before = features::threats_against_side_to_move(before);
    let opp_now = features::opportunities(&after);
    let opp_now_targets: Vec<Square> = opp_now
        .iter()
        .filter(|t| t.gain >= 1)
        .map(|t| t.mv.to())
        .collect();
    for t in opp_threats_before
        .iter()
        .filter(|t| t.gain >= 2 || t.kind == TacticKind::Mate)
    {
        let tgt = t.mv.to();
        let still = opp_now
            .iter()
            .any(|x| features::move_to_uci(&x.mv) == features::move_to_uci(&t.mv))
            || (t.kind != TacticKind::Mate
                && opp_now_targets.contains(&tgt)
                && m.from() != Some(tgt));
        if !still {
            r.push(format!("menangkis ancaman lawan ({})", t.text));
            break;
        }
    }
    // Buah yang baru melangkah ternyata tidak aman
    let hung = features::hanging_pieces(b1, mover);
    if let Some(h) = hung.iter().find(|h| h.square == to) {
        if m.capture().map(|c| features::value(c)).unwrap_or(0) < features::value(h.role) {
            r.push(format!(
                "PERHATIAN: {} di {} bisa dimakan (rugi ±{})",
                role_name(h.role),
                to,
                h.gain
            ));
        }
    }
    let phase = features::phase(before);
    // Perkembangan
    let back = if mover == Color::White {
        shakmaty::Rank::First
    } else {
        shakmaty::Rank::Eighth
    };
    if matches!(m.role(), Role::Knight | Role::Bishop)
        && m.from().map(|f| f.rank() == back).unwrap_or(false)
        && phase != Phase::Endgame
    {
        r.push(format!(
            "mengembangkan {} (keluar dari baris belakang)",
            role_name(m.role())
        ));
    }
    // Pusat
    let c0 = center_control(b0, mover);
    let c1 = center_control(b1, mover);
    let centre = [Square::D4, Square::E4, Square::D5, Square::E5];
    if c1 >= c0 + 2 || (m.role() == Role::Pawn && centre.contains(&to)) {
        r.push("memperkuat kendali petak pusat (d4/e4/d5/e5)".into());
    } else if m.role() == Role::Pawn {
        let hit: Vec<String> = (attacks::pawn_attacks(mover, to) & Bitboard::from_iter(centre))
            .into_iter()
            .map(|q| q.to_string())
            .collect();
        if !hit.is_empty() {
            r.push(format!(
                "mengontrol petak pusat {} dari samping",
                hit.join("/")
            ));
        }
    }
    // Pion membuka jalan bagi Gajah/Ratu
    if m.role() == Role::Pawn && phase != Phase::Endgame {
        let sliders = |b: &shakmaty::Board| -> usize {
            let occ = b.occupied();
            let own = b.by_color(mover);
            (b.by_color(mover) & (b.by_role(Role::Bishop) | b.by_role(Role::Queen)))
                .into_iter()
                .map(|q| (attacks::bishop_attacks(q, occ) & !own).count())
                .sum()
        };
        if sliders(b1) >= sliders(b0) + 3 {
            r.push("membuka diagonal untuk Gajah/Ratu".into());
        }
    }
    // Benteng di file terbuka
    if m.role() == Role::Rook && !matches!(m, Move::Castle { .. }) {
        let file_bb = Bitboard::from_file(to.file());
        let own_p = b1.by_color(mover) & b1.by_role(Role::Pawn) & file_bb;
        let opp_p = b1.by_color(opp) & b1.by_role(Role::Pawn) & file_bb;
        if !own_p.any() {
            r.push(if opp_p.any() {
                format!(
                    "Benteng ke file {} yang setengah-terbuka (menekan pion lawan)",
                    to.file().char()
                )
            } else {
                format!("Benteng menguasai file {} yang terbuka", to.file().char())
            });
        }
    }
    // Pion bebas & pukulan pion
    if m.role() == Role::Pawn {
        if features::pawn_structure(b1, mover).passed.contains(&to) {
            r.push("mendorong pion bebas (tidak ada pion lawan yang bisa menghadangnya)".into());
        }
        let pawn_atk = attacks::pawn_attacks(mover, to) & b1.by_color(opp) & b1.by_role(Role::Pawn);
        if pawn_atk.any() && m.capture().is_none() {
            let t: Vec<String> = pawn_atk.into_iter().map(|s| s.to_string()).collect();
            r.push(format!(
                "pukulan pion: menantang pion {} (membuka garis/mengubah struktur)",
                t.join(", ")
            ));
        }
    }
    // Perisai raja
    let ks0 = features::king_safety(b0, mover);
    let ks1 = features::king_safety(b1, mover);
    let king_sq = b0.king_of(mover);
    let king_tucked = king_sq
        .map(|k| !matches!(k.file(), shakmaty::File::D | shakmaty::File::E))
        .unwrap_or(false);
    if ks1.shield < ks0.shield && m.role() == Role::Pawn && phase != Phase::Endgame && king_tucked {
        r.push("melemahkan perisai pion di depan Raja sendiri".into());
    }
    let oks0 = features::king_safety(b0, opp);
    let oks1 = features::king_safety(b1, opp);
    if oks1.zone_attacks >= oks0.zone_attacks + 2 {
        r.push("menambah tekanan ke zona Raja lawan".into());
    }
    // Raja aktif di endgame
    if m.role() == Role::King && phase == Phase::Endgame {
        r.push("mengaktifkan Raja (di endgame Raja adalah buah penyerang)".into());
    }
    if r.is_empty() {
        let mob0 = mobility(before, mover);
        let mob1 = mobility(&after, mover);
        if mob1 > mob0 + 1 {
            r.push(format!(
                "langkah posisional: buah lebih aktif (+{} petak gerak)",
                mob1 - mob0
            ));
        } else {
            r.push("langkah tenang/persiapan — tidak ada perubahan taktis langsung".into());
        }
    }
    r
}

/// Telusuri sebuah variasi (UCI) dan jelaskan setiap langkahnya.
pub fn explain_line(
    start: &Chess,
    ucis: &[String],
    plies: usize,
    evals: &[Score],
) -> Vec<StepExpl> {
    let mut p = start.clone();
    let mut out = Vec::new();
    let mut last_capture: Option<shakmaty::Square> = None;
    for (i, u) in ucis.iter().take(plies).enumerate() {
        let Some(m) = features::uci_to_move(&p, u) else {
            break;
        };
        let san = San::from_move(&p, &m).to_string();
        let label = numbered(&p, &san);
        let mut reasons = describe_move(&p, &m);
        // Rekapturasi: makan di petak yang baru saja dipakai lawan untuk makan → materi kembali seimbang
        if m.is_capture() && last_capture == Some(m.to()) {
            for r in reasons.iter_mut() {
                if r.starts_with("memakan ") && r.contains("dan untung") {
                    let head = r.split(" dan untung").next().unwrap_or("").to_string();
                    *r = format!("{} — merebut kembali, materi kembali seimbang", head);
                }
            }
        }
        last_capture = if m.is_capture() { Some(m.to()) } else { None };
        let mover = p.turn();
        p.play_unchecked(&m);
        out.push(StepExpl {
            ply: i + 1,
            uci: features::move_to_uci(&m),
            san,
            mover,
            label,
            reasons,
            eval: evals.get(i).copied(),
        });
    }
    out
}

/// Ringkasan keadaan di akhir variasi (untuk perbandingan).
#[derive(Clone, Debug)]
pub struct LineEnd {
    pub material: i32,
    pub king_danger_self: i32,
    pub king_danger_opp: i32,
    pub mobility_self: usize,
    pub mobility_opp: usize,
    pub undeveloped_self: u32,
    pub castled_self: bool,
}

fn line_end(start: &Chess, ucis: &[String], plies: usize, me: Color) -> (Chess, LineEnd) {
    let mut p = start.clone();
    for u in ucis.iter().take(plies) {
        match features::uci_to_move(&p, u) {
            Some(m) => p.play_unchecked(&m),
            None => break,
        }
    }
    let b = p.board();
    let ks_me = features::king_safety(b, me);
    let end = LineEnd {
        material: features::material_diff(b, me),
        king_danger_self: ks_me.danger(),
        king_danger_opp: features::king_safety(b, me.other()).danger(),
        mobility_self: mobility(&p, me),
        mobility_opp: mobility(&p, me.other()),
        undeveloped_self: features::undeveloped_minors(b, me),
        castled_self: ks_me.castled,
    };
    (p, end)
}

pub struct Comparison {
    pub a_label: String,
    pub b_label: String,
    pub a_steps: Vec<StepExpl>,
    pub b_steps: Vec<StepExpl>,
    pub verdict: Vec<String>,
}

/// Bandingkan dua kandidat langkah (masing-masing dengan variasi engine-nya).
/// `a` diasumsikan langkah yang lebih baik (skor lebih tinggi untuk pihak yang melangkah).
pub fn compare(
    start: &Chess,
    a: &PvLine,
    b: &PvLine,
    plies: usize,
    a_evals: &[Score],
    b_evals: &[Score],
) -> Comparison {
    let me = start.turn();
    let (a, b, a_evals, b_evals) = if win_pct(a.score, me) >= win_pct(b.score, me) {
        (a, b, a_evals, b_evals)
    } else {
        (b, a, b_evals, a_evals)
    };
    let a_steps = explain_line(start, &a.pv, plies, a_evals);
    let b_steps = explain_line(start, &b.pv, plies, b_evals);
    let a_label = a_steps.first().map(|s| s.label.clone()).unwrap_or_default();
    let b_label = b_steps.first().map(|s| s.label.clone()).unwrap_or_default();
    let a_san = a_steps.first().map(|s| s.san.clone()).unwrap_or_default();
    let b_san = b_steps.first().map(|s| s.san.clone()).unwrap_or_default();
    let wa = win_pct(a.score, me);
    let wb = win_pct(b.score, me);
    let mut v = Vec::new();
    let diff = wa - wb;
    v.push(format!(
        "Dari sudut pandangmu: {} bernilai {} (peluang menang ±{:.0}%), {} bernilai {} (±{:.0}%). Selisih {:.0} poin persen.",
        a_san, a.score.for_color(me).display(), wa, b_san, b.score.for_color(me).display(), wb, diff
    ));
    if diff < 3.0 {
        v.push(format!(
            "Keduanya praktis sama baik. Tidak ada ancaman mendesak yang membedakan, jadi urutan {} atau {} bisa dipilih sesuai rencana.",
            a_san, b_san
        ));
    }
    // Balasan lawan yang menghukum B
    if b_steps.len() >= 2 && diff >= 3.0 {
        let reply = &b_steps[1];
        let rs = reply
            .reasons
            .iter()
            .filter(|x| !x.starts_with("langkah tenang"))
            .cloned()
            .collect::<Vec<_>>();
        if !rs.is_empty() {
            v.push(format!(
                "Masalah {}: lawan menjawab {} — {}.",
                b_san,
                reply.label,
                rs.join("; ")
            ));
        }
    }
    // Materi setelah N langkah
    let (_, ea) = line_end(start, &a.pv, plies, me);
    let (_, eb) = line_end(start, &b.pv, plies, me);
    let mat0 = features::material_diff(start.board(), me);
    if ea.material != eb.material {
        v.push(format!(
            "Setelah ±{} langkah: selisih materi kamu {:+} lewat {} dibanding {:+} lewat {}.",
            plies.div_ceil(2),
            ea.material - mat0,
            a_san,
            eb.material - mat0,
            b_san
        ));
    }
    if ea.king_danger_self + 3 <= eb.king_danger_self {
        v.push(format!(
            "Raja kamu lebih aman di akhir variasi {} (skor bahaya {} vs {}).",
            a_san, ea.king_danger_self, eb.king_danger_self
        ));
    }
    if ea.king_danger_opp >= eb.king_danger_opp + 3 {
        v.push(format!("Variasi {} membuat Raja lawan lebih terbuka (skor bahaya {} vs {}; makin tinggi makin rawan).", a_san, ea.king_danger_opp, eb.king_danger_opp));
    }
    if ea.mobility_self as i32 - ea.mobility_opp as i32
        >= eb.mobility_self as i32 - eb.mobility_opp as i32 + 6
    {
        v.push(format!(
            "Buahmu lebih aktif setelah {}: buahmu menjangkau {} petak vs lawan {}, dibanding {} vs {} setelah {}.",
            a_san, ea.mobility_self, ea.mobility_opp, eb.mobility_self, eb.mobility_opp, b_san
        ));
    }
    if ea.undeveloped_self < eb.undeveloped_self {
        v.push(format!(
            "Perkembangan lebih cepat lewat {} ({} buah minor masih di rumah vs {}).",
            a_san, ea.undeveloped_self, eb.undeveloped_self
        ));
    }
    if b_san.starts_with("O-O") && !a_san.starts_with("O-O") && diff >= 3.0 {
        v.push(format!(
            "Pelajaran: rokade bukan langkah gratis. {} menyelesaikan masalah yang mendesak lebih dulu; rokade bisa menyusul setelahnya.",
            a_san
        ));
    }
    // Yang dicapai langkah A
    if let Some(s) = a_steps.first() {
        let rs: Vec<&String> = s
            .reasons
            .iter()
            .filter(|x| !x.starts_with("langkah tenang"))
            .take(3)
            .collect();
        if !rs.is_empty() {
            v.push(format!(
                "Yang dilakukan {}: {}.",
                a_san,
                rs.iter().map(|x| x.as_str()).collect::<Vec<_>>().join("; ")
            ));
        }
    }
    Comparison {
        a_label,
        b_label,
        a_steps,
        b_steps,
        verdict: v,
    }
}

/// Rencana konkret dari struktur pion: arah rantai pion, dasar rantai lawan, pukulan pion tersedia.
pub fn structure_plans(pos: &Chess, me: Color) -> Vec<String> {
    let b = pos.board();
    let mut out = Vec::new();
    for c in [me, me.other()] {
        let who = if c == me {
            "Rantai pionmu"
        } else {
            "Rantai pion lawan"
        };
        if let Some((base, head)) = pawn_chain(b, c) {
            let dir = if head.file() > base.file() {
                "sayap raja"
            } else {
                "sayap menteri"
            };
            if c == me {
                out.push(format!(
                    "{} {}–{} mengarah ke {} → ruangmu ada di sana; serangan pion di sisi itu sejalan dengan struktur.",
                    who, base, head, dir
                ));
            } else {
                out.push(format!(
                    "{} {}–{} mengarah ke {}; sasaran klasikmu adalah DASAR rantainya di {} (serang dengan pion/buah).",
                    who, base, head, dir, base
                ));
            }
        }
    }
    let levers = pawn_levers(pos, me);
    if !levers.is_empty() {
        out.push(format!(
            "Pukulan pion yang tersedia untukmu: {}.",
            levers.join(", ")
        ));
    }
    out
}

/// Rantai pion terpanjang (dasar, kepala) untuk warna c.
pub fn pawn_chain(b: &Board, c: Color) -> Option<(Square, Square)> {
    let pawns = b.by_color(c) & b.by_role(Role::Pawn);
    let fwd: i32 = if c == Color::White { 1 } else { -1 };
    let mut best: Option<(Square, Square, usize)> = None;
    for start in pawns {
        // start adalah dasar bila tidak ada pion sendiri yang menjaganya
        if (attacks::pawn_attacks(c.other(), start) & pawns).any() {
            continue;
        }
        for df in [-1i32, 1] {
            let mut cur = start;
            let mut len = 1;
            loop {
                let f = cur.file() as i32 + df;
                let r = cur.rank() as i32 + fwd;
                if !(0..8).contains(&f) || !(0..8).contains(&r) {
                    break;
                }
                let n = Square::from_coords(
                    shakmaty::File::new(f as u32),
                    shakmaty::Rank::new(r as u32),
                );
                if pawns.contains(n) {
                    cur = n;
                    len += 1;
                } else {
                    break;
                }
            }
            if len >= 2 && best.map(|b| len > b.2).unwrap_or(true) {
                best = Some((start, cur, len));
            }
        }
    }
    // Hanya rantai yang sudah melewati baris tengah (bermakna strategis)
    best.filter(|(_, head, _)| {
        if c == Color::White {
            head.rank() as u32 >= 3
        } else {
            head.rank() as u32 <= 4
        }
    })
    .map(|(a, h, _)| (a, h))
}

/// Langkah pion yang menantang pion lawan (pawn breaks), legal dan tidak langsung rugi materi.
pub fn pawn_levers(pos: &Chess, me: Color) -> Vec<String> {
    if pos.turn() != me {
        return vec![];
    }
    let b = pos.board();
    let opp_pawns = b.by_color(me.other()) & b.by_role(Role::Pawn);
    let mut out = Vec::new();
    for m in pos.legal_moves() {
        if m.role() != Role::Pawn || m.is_capture() || m.is_promotion() {
            continue;
        }
        let t = attacks::pawn_attacks(me, m.to()) & opp_pawns;
        if t.any() {
            let mut after = pos.clone();
            after.play_unchecked(&m);
            let lose = features::hanging_pieces(after.board(), me)
                .iter()
                .any(|h| h.square == m.to() && h.gain >= 1);
            let san = San::from_move(pos, &m).to_string();
            let targets: Vec<String> = t.into_iter().map(|s| s.to_string()).collect();
            out.push(format!(
                "{} (menyerang pion {}{})",
                san,
                targets.join("/"),
                if lose {
                    ", tetapi pionnya bisa hilang"
                } else {
                    ""
                }
            ));
        }
    }
    out.truncate(4);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_concrete_reasons() {
        // Italian: ...Bb4+ menyelamatkan Gajah dengan skak
        let pos = features::pos_from_fen(
            "r1bqk2r/pppp1ppp/2n2n2/2b5/2BPP3/5N2/PP3PPP/RNBQK2R b KQkq - 0 6",
        )
        .unwrap();
        let m = features::uci_to_move(&pos, "c5b4").unwrap();
        let r = describe_move(&pos, &m);
        assert!(r.iter().any(|x| x.contains("skak")), "{:?}", r);
        assert!(r.iter().any(|x| x.contains("menangkis")), "{:?}", r);
        // O-O tidak menangkis ancaman d4xc5
        let o = features::uci_to_move(&pos, "e8g8").unwrap();
        let r2 = describe_move(&pos, &o);
        assert!(r2.iter().any(|x| x.contains("rokade")));
        assert!(!r2.iter().any(|x| x.contains("menangkis")), "{:?}", r2);
        // Paku: Bb5 memaku Kuda c6 ke Raja e8 (setelah ...d6)
        let pos = features::pos_from_fen(
            "r1bqkbnr/ppp2ppp/2np4/4p3/4P3/5N2/PPPP1PPP/RNBQKB1R w KQkq - 0 3",
        )
        .unwrap();
        let m = features::uci_to_move(&pos, "f1b5").unwrap();
        let r3 = describe_move(&pos, &m);
        assert!(r3.iter().any(|x| x.contains("memaku")), "{:?}", r3);
    }

    #[test]
    fn chain_direction() {
        // French Advance: rantai Putih d4-e5 mengarah ke sayap raja
        let pos = features::pos_from_fen(
            "rnbqkbnr/pp3ppp/4p3/2ppP3/3P4/2P5/PP3PPP/RNBQKBNR b KQkq - 0 4",
        )
        .unwrap();
        let (base, head) = pawn_chain(pos.board(), Color::White).unwrap();
        assert_eq!((base, head), (Square::B2, Square::E5));
        let plans = structure_plans(&pos, Color::Black);
        assert!(plans.iter().any(|p| p.contains("DASAR")), "{:?}", plans);
    }

    #[test]
    fn compare_with_engine() {
        let Some(path) = crate::engine::autodetect_engine() else {
            return;
        };
        let mut e = crate::engine::Engine::start(&path).unwrap();
        let fen = "r1bqk2r/pppp1ppp/2n2n2/2b5/2BPP3/5N2/PP3PPP/RNBQK2R b KQkq - 0 6";
        let pos = features::pos_from_fen(fen).unwrap();
        let a = e
            .analyse_searchmoves(fen, &["c5b4".into()], 16, Color::Black)
            .unwrap();
        let b = e
            .analyse_searchmoves(fen, &["e8g8".into()], 16, Color::Black)
            .unwrap();
        let c = compare(&pos, &a, &b, 10, &[], &[]);
        for l in &c.verdict {
            println!("{}", l);
        }
        for s in &c.b_steps {
            println!("  {} — {}", s.label, s.reasons.join("; "));
        }
        assert!(
            c.verdict.iter().any(|v| v.contains("Masalah O-O")),
            "{:?}",
            c.verdict
        );
    }
}
