//! Pelatih bertahap — dipakai di Drill, Analisis, Review, dan Main.
//!
//! Petunjuk dibuka satu per satu, tidak langsung memberi jawaban:
//!  1. **Situasi**  — ancaman lawan (panah merah, bernomor bila rencana 2–5 langkah) dan
//!                    penjagaanmu (panah hijau), petak/buah yang sedang diperebutkan.
//!  2. **Strategi** — jenis langkah yang dibutuhkan: antisipasi, bertahan, menghindar,
//!                    balas serang, menyerang, atau memperbaiki posisi.
//!  3. **Buah**     — buah mana yang perlu digerakkan (petaknya disorot).
//!  4. **Jawaban**  — langkah terbaik + variasinya, dijelaskan langkah demi langkah dengan panah.
//!
//! Saat langkah pemain salah, `why_wrong` menjelaskan *apa yang terjadi di papan*
//! (penjaga yang pergi, buah yang jadi tak terjaga, ancaman yang diabaikan, balasan lawan)
//! tanpa membuka jawabannya dan tanpa angka persentase.

use eframe::egui::{self, Color32, RichText};
use shakmaty::{san::San, Bitboard, Board, Chess, Color, Move, Position, Role, Square};

use crate::board::Arrow;
use crate::engine::PvLine;
use crate::explain::{self, StepExpl};
use crate::features::{self, role_name, TacticKind};

pub const RED: Color32 = Color32::from_rgba_premultiplied(205, 40, 40, 215);
pub const RED_SOFT: Color32 = Color32::from_rgba_premultiplied(170, 40, 40, 150);
pub const GREEN: Color32 = Color32::from_rgba_premultiplied(35, 150, 60, 215);
pub const GREEN_SOFT: Color32 = Color32::from_rgba_premultiplied(30, 120, 50, 140);
pub const BLUE: Color32 = Color32::from_rgba_premultiplied(40, 110, 200, 190);
pub const GREY: Color32 = Color32::from_rgba_premultiplied(110, 110, 110, 160);
pub const MARK_PIECE: Color32 = Color32::from_rgba_premultiplied(240, 200, 40, 120);
pub const MARK_DANGER: Color32 = Color32::from_rgba_premultiplied(200, 40, 40, 90);

// ---------------------------------------------------------------------------
// Strategi
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    Antisipasi,
    Bertahan,
    Menghindar,
    BalasSerang,
    Menyerang,
    Memperbaiki,
}

impl Strategy {
    pub fn label(self) -> &'static str {
        match self {
            Strategy::Antisipasi => "Antisipasi (profilaksis)",
            Strategy::Bertahan => "Bertahan",
            Strategy::Menghindar => "Menghindar",
            Strategy::BalasSerang => "Balas serang (counter-attack)",
            Strategy::Menyerang => "Menyerang",
            Strategy::Memperbaiki => "Memperbaiki posisi",
        }
    }
    pub fn idea(self) -> &'static str {
        match self {
            Strategy::Antisipasi => "Belum ada ancaman langsung, tapi lawan punya rencana berbahaya. Cegah rencana itu SEBELUM terjadi.",
            Strategy::Bertahan => "Ada ancaman nyata. Tambah penjaga, tutup jalurnya, atau singkirkan buah penyerangnya.",
            Strategy::Menghindar => "Buahmu diserang dan tidak cukup dijaga. Pindahkan ke petak yang aman (lebih baik lagi kalau sambil mengancam).",
            Strategy::BalasSerang => "Jangan sekadar bertahan: buat ancaman yang LEBIH BESAR (skak, serang buah bernilai) sehingga lawan harus menanggapimu dulu.",
            Strategy::Menyerang => "Lawan tidak mengancam apa-apa. Saatnya memaksa: skak, makan, atau serang buah/raja lawan.",
            Strategy::Memperbaiki => "Tidak ada yang mendesak bagi kedua pihak. Perbaiki buah terburukmu, ambil ruang, atau siapkan pukulan pion.",
        }
    }
}

// ---------------------------------------------------------------------------
// Utilitas papan
// ---------------------------------------------------------------------------

fn attackers(b: &Board, sq: Square, c: Color) -> Vec<Square> {
    (b.attacks_to(sq, c, b.occupied()) & b.by_color(c))
        .into_iter()
        .collect()
}

fn piece_name(b: &Board, s: Square) -> String {
    b.role_at(s)
        .map(|r| format!("{} {}", role_name(r), s))
        .unwrap_or_else(|| s.to_string())
}

fn names(b: &Board, sqs: &[Square]) -> String {
    sqs.iter()
        .map(|s| piece_name(b, *s))
        .collect::<Vec<_>>()
        .join(", ")
}

fn san_of(pos: &Chess, m: &Move) -> String {
    San::from_move(pos, m).to_string()
}

fn arrow_of(m: &Move, color: Color32) -> Arrow {
    let (f, t) = crate::board::move_squares(m);
    Arrow::new(f, t, color)
}

/// Posisi "lawan boleh melangkah dua kali" (null move) — untuk melihat rencana lawan.
pub fn null_move_fen(pos: &Chess) -> Option<(String, Color)> {
    if pos.is_check() {
        return None;
    }
    let p = pos.clone().swap_turn().ok()?;
    Some((features::fen_of(&p), p.turn()))
}

// ---------------------------------------------------------------------------
// Tahap 1: Situasi
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
pub struct Situation {
    pub lines: Vec<String>,
    pub arrows: Vec<Arrow>,
    pub marks: Vec<(Square, Color32)>,
}

/// Gambaran situasi dari sudut pandang pihak yang melangkah.
/// `opp_plan` = variasi engine bila lawan boleh melangkah (null move), dimulai dengan langkah lawan.
pub fn situation(pos: &Chess, opp_plan: Option<&[String]>) -> Situation {
    let me = pos.turn();
    let opp = me.other();
    let b = pos.board();
    let mut s = Situation::default();
    let mut covered: Vec<Square> = Vec::new();

    // Skak
    if pos.is_check() {
        let k = b.king_of(me).unwrap();
        let ch: Vec<Square> = pos.checkers().into_iter().collect();
        for c in &ch {
            s.arrows.push(Arrow::new(*c, k, RED).labeled("+"));
        }
        s.lines.push(format!("Rajamu sedang di-skak oleh {}. Semua langkah lain tidak sah — pilih: Raja menyingkir, tutup garis skak, atau makan buah pemberi skak.", names(b, &ch)));
        return s;
    }

    // Ancaman langsung (kalau kamu diam, lawan bisa…)
    let mut threats: Vec<features::Tactic> = features::threats_against_side_to_move(pos)
        .into_iter()
        .filter(|t| t.kind == TacticKind::Mate || t.gain >= 1 || t.kind == TacticKind::Fork)
        .collect();
    threats.sort_by_key(|t| {
        if t.kind == TacticKind::Mate {
            -100
        } else {
            -t.gain
        }
    });
    let mut seen_targets: Vec<Square> = Vec::new();
    for t in threats
        .iter()
        .filter(|t| {
            let new = !seen_targets.contains(&t.mv.to());
            seen_targets.push(t.mv.to());
            new
        })
        .take(2)
    {
        let tgt = t.mv.to();
        s.arrows.push(arrow_of(&t.mv, RED).labeled("!"));
        match t.kind {
            TacticKind::Mate => s
                .lines
                .push(format!("BAHAYA: lawan mengancam mat dengan {}.", t.san)),
            TacticKind::Fork => s.lines.push(format!("Lawan mengancam garpu: {}.", t.text)),
            _ => {
                if b.color_at(tgt) == Some(me) {
                    let atk = attackers(b, tgt, opp);
                    let def = attackers(b, tgt, me);
                    for d in &def {
                        s.arrows.push(Arrow::new(*d, tgt, GREEN));
                    }
                    for a in &atk {
                        if *a != t.mv.from().unwrap_or(*a) {
                            s.arrows.push(Arrow::new(*a, tgt, RED_SOFT));
                        }
                    }
                    s.marks.push((tgt, MARK_DANGER));
                    covered.push(tgt);
                    s.lines.push(format!(
                        "{} diserang {}× ({}) dan {}{} — lawan mengancam {}.",
                        capital(&piece_name(b, tgt)),
                        atk.len(),
                        names(b, &atk),
                        guard_text(def.len()),
                        if def.is_empty() {
                            String::new()
                        } else {
                            format!(" ({})", names(b, &def))
                        },
                        t.text
                    ));
                } else {
                    s.lines.push(format!("Ancaman lawan: {}.", t.text));
                }
            }
        }
    }
    // Buah menggantung lain (belum disebut)
    for h in features::hanging_pieces(b, me)
        .iter()
        .filter(|h| !covered.contains(&h.square))
        .take(2)
    {
        let atk = attackers(b, h.square, opp);
        let def = attackers(b, h.square, me);
        for a in &atk {
            s.arrows.push(Arrow::new(*a, h.square, RED_SOFT));
        }
        for d in &def {
            s.arrows.push(Arrow::new(*d, h.square, GREEN));
        }
        s.marks.push((h.square, MARK_DANGER));
        s.lines.push(format!(
            "{} kurang terjaga: diserang {}× ({}) dan {}. Penyerang termurahnya {} — kalau ditukar kamu rugi.",
            capital(&piece_name(b, h.square)),
            atk.len(),
            names(b, &atk),
            guard_text(def.len()),
            role_name(h.attacker)
        ));
    }

    // Rencana lawan 2–5 langkah (null move)
    if let Some(plan) = opp_plan.filter(|p| !p.is_empty()) {
        if let Ok(null) = pos.clone().swap_turn() {
            let mut p = null.clone();
            let mut steps: Vec<String> = Vec::new();
            let mut n = 0;
            for (i, u) in plan.iter().take(5).enumerate() {
                let Some(m) = features::uci_to_move(&p, u) else {
                    break;
                };
                let san = san_of(&p, &m);
                if i % 2 == 0 {
                    n += 1;
                    if !threats
                        .iter()
                        .take(2)
                        .any(|t| i == 0 && features::move_to_uci(&t.mv) == *u)
                    {
                        s.arrows.push(
                            arrow_of(&m, if n == 1 { RED } else { RED_SOFT })
                                .labeled(n.to_string()),
                        );
                    }
                    let why = explain::describe_move(&p, &m);
                    let why: Vec<String> = why
                        .into_iter()
                        .filter(|w| !w.starts_with("langkah tenang"))
                        .take(2)
                        .map(|w| opp_view(w.trim_end_matches('.')))
                        .collect();
                    steps.push(format!(
                        "{}) {}{}",
                        n,
                        san,
                        if why.is_empty() {
                            String::new()
                        } else {
                            format!(" — {}", why.join("; "))
                        }
                    ));
                }
                p.play_unchecked(&m);
            }
            let swing = features::material_swing(&null, plan, 5, opp);
            let mates = p.is_checkmate();
            let danger = swing >= 1
                || plan
                    .first()
                    .and_then(|u| features::uci_to_move(&null, u))
                    .map(|m| gives_check(&null, &m))
                    .unwrap_or(false);
            if !steps.is_empty() {
                s.lines.push(format!(
                    "{} rencana lawan kalau kamu tidak berbuat apa-apa (panah merah bernomor): {}{}",
                    if danger { "Perhatikan" } else { "Arah permainan lawan —" },
                    steps.join(" · "),
                    if mates {
                        ". Ini berujung MAT — ancamannya sangat serius.".to_string()
                    } else if swing >= 1 {
                        format!(". Hasilnya lawan untung ±{} poin materi.", swing)
                    } else {
                        ".".into()
                    }
                ));
            }
        }
    }

    if s.lines.is_empty() {
        s.lines
            .push("Lawan tidak punya ancaman langsung terhadap buahmu atau rajamu.".into());
        // Titik lemah lawan yang bisa jadi sasaran
        let weak = features::hanging_pieces(b, opp);
        if let Some(w) = weak.first() {
            s.marks.push((w.square, MARK_PIECE));
            s.lines.push(format!(
                "Perhatikan {}: kurang terjaga — bisa jadi sasaranmu.",
                piece_name(b, w.square)
            ));
        }
    }
    s
}

/// Ubah sudut pandang kalimat penjelasan langkah LAWAN agar "lawan" berarti kamu.
pub fn opp_view(s: &str) -> String {
    s.replace("Raja lawan", "Rajamu")
        .replace("ancaman lawan", "ancamanmu")
        .replace("buah lawan", "buahmu")
        .replace("pion lawan", "pionmu")
        .replace("Raja sendiri", "Raja mereka")
        .replace("lawan wajib", "kamu wajib")
}

fn guard_text(n: usize) -> String {
    if n == 0 {
        "tidak dijaga sama sekali".into()
    } else {
        format!("hanya dijaga {}×", n)
    }
}

fn gives_check(pos: &Chess, m: &Move) -> bool {
    let mut p = pos.clone();
    p.play_unchecked(m);
    p.is_check()
}

fn capital(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Tahap 2: Strategi
// ---------------------------------------------------------------------------

pub fn classify(pos: &Chess, best: &Move, opp_plan: Option<&[String]>) -> (Strategy, String) {
    let me = pos.turn();
    let opp = me.other();
    let b = pos.board();
    let mut after = pos.clone();
    after.play_unchecked(best);
    let is_check_after = after.is_check();
    let my_threats_after: Vec<features::Tactic> = features::threats_against_side_to_move(&after)
        .into_iter()
        .filter(|t| t.kind == TacticKind::Mate || t.gain >= 2 || t.kind == TacticKind::Fork)
        .collect();
    let creates = is_check_after
        || !my_threats_after.is_empty()
        || (best.is_capture() && features::see(b, best) > 0);

    if pos.is_check() {
        if best.role() == Role::King {
            return (
                Strategy::Menghindar,
                "Raja harus keluar dari skak ke petak yang aman.".into(),
            );
        }
        if best.is_capture() && pos.checkers().contains(best.to()) {
            return (
                Strategy::Bertahan,
                "Singkirkan buah yang memberi skak.".into(),
            );
        }
        return (
            Strategy::Bertahan,
            "Tutup garis skaknya dengan sebuah buah.".into(),
        );
    }

    let threats: Vec<features::Tactic> = features::threats_against_side_to_move(pos)
        .into_iter()
        .filter(|t| t.kind == TacticKind::Mate || t.gain >= 1 || t.kind == TacticKind::Fork)
        .collect();
    if !threats.is_empty() {
        let targets: Vec<Square> = threats.iter().map(|t| t.mv.to()).collect();
        let attackers_sq: Vec<Square> = threats.iter().filter_map(|t| t.mv.from()).collect();
        // Apakah ancaman masih ada setelah langkah terbaik?
        let opp_ops = features::opportunities(&after);
        let still = threats.iter().any(|t| {
            opp_ops.iter().any(|o| {
                (o.gain >= 1 || o.kind == TacticKind::Mate)
                    && (o.mv.to() == t.mv.to()
                        || features::move_to_uci(&o.mv) == features::move_to_uci(&t.mv))
            })
        });
        if best.from().map(|f| targets.contains(&f)).unwrap_or(false) {
            let extra = if creates {
                " — sekaligus menciptakan ancaman sendiri"
            } else {
                ""
            };
            return (
                Strategy::Menghindar,
                format!("Buah yang diserang dipindahkan ke tempat aman{}.", extra),
            );
        }
        if best.is_capture() && attackers_sq.contains(&best.to()) {
            let extra = if features::see(b, best) > 0 {
                " — sekaligus memenangkan materi"
            } else {
                ""
            };
            return (
                Strategy::Bertahan,
                format!(
                    "Cara bertahan terbaik di sini adalah menyingkirkan buah penyerangnya{}.",
                    extra
                ),
            );
        }
        if still && creates {
            return (
                Strategy::BalasSerang,
                "Ancaman lawan tidak perlu ditangkis langsung: kamu punya pukulan yang lebih kuat sehingga lawan harus menanggapimu dulu.".into(),
            );
        }

        if !still {
            let def_before: usize = targets.iter().map(|t| attackers(b, *t, me).len()).sum();
            let def_after: usize = targets
                .iter()
                .map(|t| attackers(after.board(), *t, me).len())
                .sum();
            let how = if def_after > def_before {
                "menambah penjaga pada sasaran ancaman"
            } else {
                "menutup jalur serangan lawan"
            };
            return (
                Strategy::Bertahan,
                format!("Ancaman dinetralkan dengan {}.", how),
            );
        }
        if creates {
            return (
                Strategy::BalasSerang,
                "Balas dengan ancaman yang lebih besar.".into(),
            );
        }
    }

    // Tidak ada ancaman langsung
    let plan_first = opp_plan.and_then(|p| p.first()).and_then(|u| {
        pos.clone()
            .swap_turn()
            .ok()
            .and_then(|n| features::uci_to_move(&n, u).map(|m| (n, m)))
    });
    let plan_danger = match (opp_plan, &plan_first) {
        (Some(p), Some((n, m))) => features::material_swing(n, p, 5, opp) >= 1 || gives_check(n, m),
        _ => false,
    };
    if creates && !plan_danger {
        let what = if is_check_after {
            "memberi skak".to_string()
        } else if best.is_capture() {
            "memakan materi".to_string()
        } else {
            my_threats_after
                .first()
                .map(|t| format!("mengancam {}", t.text))
                .unwrap_or_else(|| "menciptakan ancaman".into())
        };
        return (
            Strategy::Menyerang,
            format!(
                "Lawan tidak mengancam apa-apa; langkah terbaik langsung {}.",
                what
            ),
        );
    }
    if plan_danger {
        if let Some((_, pm)) = &plan_first {
            let blocks = best.to() == pm.to()
                || attackers(after.board(), pm.to(), me).len() > attackers(b, pm.to(), me).len()
                || pm.from().map(|f| best.to() == f).unwrap_or(false);
            let txt = if blocks {
                format!("Lawan berencana ke petak {} — langkah terbaik mengendalikan/menutup petak itu lebih dulu.", pm.to())
            } else {
                "Lawan punya rencana berbahaya (lihat panah bernomor di tahap 1). Langkah terbaik membuat rencana itu tidak berjalan.".into()
            };
            if creates {
                return (
                    Strategy::BalasSerang,
                    format!("{} Sekaligus kamu menciptakan ancaman sendiri.", txt),
                );
            }
            return (Strategy::Antisipasi, txt);
        }
    }
    if creates {
        return (
            Strategy::Menyerang,
            "Saatnya memaksa dengan langkah yang menciptakan ancaman.".into(),
        );
    }
    let why = explain::describe_move(pos, best);
    let hint = if why.iter().any(|w| w.contains("mengembangkan")) {
        "Kembangkan buah yang belum keluar."
    } else if best.is_castle() {
        "Amankan Raja dulu sebelum membuka permainan."
    } else if why.iter().any(|w| w.contains("pusat")) {
        "Perkuat kendali pusat."
    } else if why.iter().any(|w| w.contains("file")) {
        "Taruh Benteng di file terbuka/setengah terbuka."
    } else if best.role() == Role::Pawn {
        "Gunakan pion untuk mengambil ruang atau membuka garis."
    } else {
        "Pindahkan buah yang paling pasif ke petak yang lebih aktif."
    };
    (Strategy::Memperbaiki, hint.into())
}

// ---------------------------------------------------------------------------
// Kenapa langkah ini salah (tanpa membuka jawaban)
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
pub struct WrongFeedback {
    pub headline: String,
    pub lines: Vec<String>,
    pub arrows: Vec<Arrow>,
    pub marks: Vec<(Square, Color32)>,
}

/// Jelaskan apa yang salah dengan `user` (dimainkan di `pos`), memakai variasi balasan lawan
/// `reply_pv` (dimulai dari langkah lawan setelah `user`).
pub fn why_wrong(pos: &Chess, user: &Move, reply_pv: &[String]) -> WrongFeedback {
    let me = pos.turn();
    let opp = me.other();
    let b0 = pos.board();
    let mut after = pos.clone();
    after.play_unchecked(user);
    let b1 = after.board();
    let user_san = san_of(pos, user);
    let mut fb = WrongFeedback::default();
    let Some(reply) = reply_pv
        .first()
        .and_then(|u| features::uci_to_move(&after, u))
    else {
        fb.headline = format!("{} bukan langkah terbaik di posisi ini.", user_san);
        return fb;
    };
    let reply_san = san_of(&after, &reply);
    fb.headline = format!("Kalau {}, lawan menjawab {}.", user_san, reply_san);
    fb.arrows.push(arrow_of(user, GREY));

    // Panah variasi lawan bernomor (langkah lawan merah, langkahmu abu-abu)
    let mut p = after.clone();
    let mut n = 0;
    let mut mate_line = false;
    for (i, u) in reply_pv.iter().take(5).enumerate() {
        let Some(m) = features::uci_to_move(&p, u) else {
            break;
        };
        if i % 2 == 0 {
            n += 1;
            fb.arrows
                .push(arrow_of(&m, if n == 1 { RED } else { RED_SOFT }).labeled(n.to_string()));
        }
        p.play_unchecked(&m);
        if p.is_checkmate() {
            mate_line = true;
            break;
        }
    }

    // 1. Mat
    if mate_line {
        fb.lines.push(format!(
            "Ini berujung mat: {}.",
            features::format_line(&after, reply_pv, 6)
        ));
    }
    // 2. Ancaman lama yang diabaikan
    let threats_before = features::threats_against_side_to_move(pos);
    if let Some(t) = threats_before.iter().find(|t| {
        features::move_to_uci(&t.mv) == features::move_to_uci(&reply)
            || (t.mv.to() == reply.to() && reply.is_capture())
    }) {
        if user.from() != Some(t.mv.to()) {
            fb.lines.push(format!(
                "Ancaman lawan sudah ada SEBELUM langkahmu ({}), dan {} tidak menanganinya.",
                t.text, user_san
            ));
        }
    }
    // 3. Buah yang baru dipindah tidak aman
    let hanging_after = features::hanging_pieces(b1, me);
    let hanging_before: Vec<Square> = features::hanging_pieces(b0, me)
        .iter()
        .map(|h| h.square)
        .collect();
    if let Some(h) = hanging_after.iter().find(|h| h.square == user.to()) {
        let atk = attackers(b1, h.square, opp);
        let def = attackers(b1, h.square, me);
        for a in &atk {
            fb.arrows.push(Arrow::new(*a, h.square, RED_SOFT));
        }
        fb.marks.push((h.square, MARK_DANGER));
        fb.lines.push(format!(
            "{} yang kamu pindahkan ke {} diserang {}× ({}) dan {} — tidak cukup.",
            role_name(h.role),
            h.square,
            atk.len(),
            names(b1, &atk),
            guard_text(def.len())
        ));
    }
    // 4. Penjaga yang pergi
    if let Some(from) = user.from() {
        for h in hanging_after
            .iter()
            .filter(|h| h.square != user.to() && !hanging_before.contains(&h.square))
        {
            let def_before = attackers(b0, h.square, me);
            if def_before.contains(&from) {
                let def_after = attackers(b1, h.square, me);
                let atk = attackers(b1, h.square, opp);
                fb.arrows
                    .push(Arrow::new(from, h.square, GREEN_SOFT).labeled("×"));
                for a in &atk {
                    fb.arrows.push(Arrow::new(*a, h.square, RED_SOFT));
                }
                fb.marks.push((h.square, MARK_DANGER));
                fb.lines.push(format!(
                    "{} di {} tadinya menjaga {} {}. Setelah ia pindah, {} itu {} padahal diserang {}× ({}).",
                    role_name(user.role()),
                    from,
                    role_name(h.role).to_lowercase(),
                    h.square,
                    role_name(h.role).to_lowercase(),
                    guard_text(def_after.len()),
                    atk.len(),
                    names(b1, &atk)
                ));
            }
        }
    }
    // 5. Apa yang dilakukan balasan lawan
    let reasons: Vec<String> = explain::describe_move(&after, &reply)
        .into_iter()
        .filter(|w| !w.starts_with("langkah tenang"))
        .take(3)
        .map(|w| opp_view(w.trim_end_matches('.')))
        .collect();
    if !reasons.is_empty() {
        fb.lines
            .push(format!("Balasan {}: {}.", reply_san, reasons.join("; ")));
    }
    // 6. Akibat materi / raja
    if !mate_line {
        let swing = features::material_swing(&after, reply_pv, 6, me);
        if swing <= -1 {
            fb.lines.push(format!(
                "Setelah rangkaian {} kamu kehilangan ±{} poin materi (pion 1, Kuda/Gajah 3, Benteng 5, Ratu 9).",
                features::format_line(&after, reply_pv, 6),
                -swing
            ));
        } else {
            let ks0 = features::king_safety(b0, me);
            let mut end = after.clone();
            for u in reply_pv.iter().take(4) {
                match features::uci_to_move(&end, u) {
                    Some(m) => end.play_unchecked(&m),
                    None => break,
                }
            }
            let ks1 = features::king_safety(end.board(), me);
            if ks1.danger() > ks0.danger() + 2 {
                fb.lines.push("Tidak langsung rugi materi, tetapi Rajamu jadi jauh lebih terbuka untuk diserang.".into());
            } else {
                let mob = |p: &Chess, c: Color| -> usize {
                    let bb = p.board();
                    (bb.by_color(c) & !bb.by_role(Role::Pawn) & !bb.by_role(Role::King))
                        .into_iter()
                        .map(|s| {
                            (shakmaty::attacks::attacks(s, bb.piece_at(s).unwrap(), bb.occupied())
                                & !bb.by_color(c))
                            .count()
                        })
                        .sum()
                };
                let (m_me, m_opp) = (mob(&end, me), mob(&end, opp));
                fb.lines.push(format!(
                    "Tidak ada kerugian materi langsung, tetapi lawan mendapat inisiatif: setelah {} buah lawan menjangkau {} petak, buahmu {}.",
                    features::format_line(&after, reply_pv, 4),
                    m_opp,
                    m_me
                ));
            }
        }
    }
    fb
}

// ---------------------------------------------------------------------------
// Motif taktik (dimensi tambahan statistik)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Motif {
    Mate,
    BackRank,
    Fork,
    Pin,
    Skewer,
    Discovered,
    LostGuard,
    Undefended,
    Promotion,
    KingAttack,
    Development,
    PawnStructure,
    KingInCenter,
    Passive,
}

pub const ALL_MOTIFS: [Motif; 14] = [
    Motif::Mate,
    Motif::BackRank,
    Motif::Fork,
    Motif::Pin,
    Motif::Skewer,
    Motif::Discovered,
    Motif::LostGuard,
    Motif::Undefended,
    Motif::Promotion,
    Motif::KingAttack,
    Motif::Development,
    Motif::PawnStructure,
    Motif::KingInCenter,
    Motif::Passive,
];

impl Motif {
    pub fn key(self) -> &'static str {
        match self {
            Motif::Mate => "mate",
            Motif::BackRank => "back_rank",
            Motif::Fork => "fork",
            Motif::Pin => "pin",
            Motif::Skewer => "skewer",
            Motif::Discovered => "discovered",
            Motif::LostGuard => "lost_guard",
            Motif::Undefended => "undefended",
            Motif::Promotion => "promotion",
            Motif::KingAttack => "king_attack",
            Motif::Development => "development",
            Motif::PawnStructure => "pawn_structure",
            Motif::KingInCenter => "king_center",
            Motif::Passive => "passive",
        }
    }
    pub fn from_key(k: &str) -> Option<Motif> {
        ALL_MOTIFS.iter().copied().find(|m| m.key() == k)
    }
    pub fn label(self) -> &'static str {
        match self {
            Motif::Mate => "Pola mat",
            Motif::BackRank => "Mat baris belakang",
            Motif::Fork => "Garpu (serangan ganda)",
            Motif::Pin => "Paku (pin)",
            Motif::Skewer => "Tusuk sate (skewer)",
            Motif::Discovered => "Serangan tersingkap",
            Motif::LostGuard => "Penjaga pergi / kelebihan tugas",
            Motif::Undefended => "Buah tak terjaga dimakan",
            Motif::Promotion => "Promosi pion",
            Motif::KingAttack => "Serangan ke raja",
            Motif::Development => "Perkembangan terlambat",
            Motif::PawnStructure => "Struktur pion rusak",
            Motif::KingInCenter => "Raja tertahan di tengah",
            Motif::Passive => "Buah pasif / kehilangan inisiatif",
        }
    }
    pub fn tactical(self) -> bool {
        !matches!(
            self,
            Motif::Development | Motif::PawnStructure | Motif::KingInCenter | Motif::Passive
        )
    }
}

/// Motif dari sebuah langkah kunci `m` di `pos` (dimainkan oleh pihak yang menang dari pukulan itu).
fn motif_of_key(pos: &Chess, m: &Move, pv: &[String]) -> Option<Motif> {
    let mover = pos.turn();
    let mut after = pos.clone();
    after.play_unchecked(m);
    // Mat dalam variasi?
    let mut p = pos.clone();
    for u in pv.iter().take(9) {
        let Some(x) = features::uci_to_move(&p, u) else {
            break;
        };
        p.play_unchecked(&x);
        if p.is_checkmate() {
            let k = p.board().king_of(p.turn());
            let back = if p.turn() == Color::White {
                shakmaty::Rank::First
            } else {
                shakmaty::Rank::Eighth
            };
            if k.map(|k| k.rank() == back).unwrap_or(false)
                && matches!(x.role(), Role::Rook | Role::Queen)
                && x.to().rank() == back
            {
                return Some(Motif::BackRank);
            }
            return Some(Motif::Mate);
        }
    }
    if m.is_promotion() {
        return Some(Motif::Promotion);
    }
    let reasons = explain::describe_move(pos, m);
    if reasons
        .iter()
        .any(|r| r.contains("garpu") || r.contains("skak ganda"))
    {
        return Some(Motif::Fork);
    }
    // Garpu: buah yang melangkah menyerang ≥2 sasaran bernilai (atau raja + sasaran)
    let b1 = after.board();
    let piece = b1.piece_at(m.to());
    if let Some(pc) = piece {
        let atk =
            shakmaty::attacks::attacks(m.to(), pc, b1.occupied()) & b1.by_color(mover.other());
        let valuable = atk
            .into_iter()
            .filter(|s| {
                b1.role_at(*s)
                    .map(|r| {
                        r == Role::King || features::value(r) > features::value(pc.role).min(3)
                    })
                    .unwrap_or(false)
            })
            .count();
        if valuable >= 2 {
            return Some(Motif::Fork);
        }
    }
    if reasons.iter().any(|r| r.starts_with("memaku")) {
        return Some(Motif::Pin);
    }
    if reasons.iter().any(|r| r.starts_with("tusuk sate")) {
        return Some(Motif::Skewer);
    }
    if reasons.iter().any(|r| r.contains("tersingkap")) {
        return Some(Motif::Discovered);
    }
    if after.is_check() {
        return Some(Motif::KingAttack);
    }
    if m.is_capture() && features::see(pos.board(), m) > 0 {
        return Some(Motif::Undefended);
    }
    if reasons.iter().any(|r| r.contains("zona Raja")) {
        return Some(Motif::KingAttack);
    }
    None
}

/// Motif sebuah kesalahan. `best` = variasi terbaik dari `before`; `reply` = variasi lawan setelah langkah pemain.
pub fn mistake_motif(
    before: &Chess,
    played: &Move,
    best: Option<&PvLine>,
    reply: Option<&PvLine>,
    missed: bool,
) -> Option<Motif> {
    let me = before.turn();
    let mut after = before.clone();
    after.play_unchecked(played);
    if missed {
        // Melewatkan peluang: motif dari langkah terbaik sendiri
        if let Some(l) = best {
            if let Some(m) = l.pv.first().and_then(|u| features::uci_to_move(before, u)) {
                if let Some(x) = motif_of_key(before, &m, &l.pv) {
                    return Some(x);
                }
            }
        }
    } else if let Some(l) = reply {
        if let Some(rm) = l.pv.first().and_then(|u| features::uci_to_move(&after, u)) {
            // Penjaga pergi: buah yang tadinya dijaga oleh buah yang baru melangkah kini dimakan
            if rm.is_capture() && rm.to() != played.to() {
                if let Some(from) = played.from() {
                    let b0 = before.board();
                    if attackers(b0, rm.to(), me).contains(&from)
                        && !attackers(after.board(), rm.to(), me).contains(&played.to())
                    {
                        return Some(Motif::LostGuard);
                    }
                }
            }
            if let Some(x) = motif_of_key(&after, &rm, &l.pv) {
                return Some(x);
            }
        }
    }
    // Posisional
    let b0 = before.board();
    let b1 = after.board();
    let ph = features::phase(before);
    if ph == features::Phase::Opening
        && features::undeveloped_minors(b1, me) >= 2
        && played.role() != Role::Knight
        && played.role() != Role::Bishop
        && !played.is_castle()
    {
        if let Some(bm) = best
            .and_then(|l| l.pv.first())
            .and_then(|u| features::uci_to_move(before, u))
        {
            if matches!(bm.role(), Role::Knight | Role::Bishop) || bm.is_castle() {
                return Some(Motif::Development);
            }
        }
    }
    let ps0 = features::pawn_structure(b0, me);
    let ps1 = features::pawn_structure(b1, me);
    if ps1.isolated.len() > ps0.isolated.len() || ps1.doubled_files.len() > ps0.doubled_files.len()
    {
        return Some(Motif::PawnStructure);
    }
    let ks = features::king_safety(b1, me);
    if ks.in_center && !ks.castled && ph != features::Phase::Endgame {
        if let Some(bm) = best
            .and_then(|l| l.pv.first())
            .and_then(|u| features::uci_to_move(before, u))
        {
            if bm.is_castle() || bm.role() == Role::King {
                return Some(Motif::KingInCenter);
            }
        }
    }
    let _ = Bitboard::EMPTY;
    Some(Motif::Passive)
}

// ---------------------------------------------------------------------------
// Sesi petunjuk bertahap
// ---------------------------------------------------------------------------

#[derive(Default)]
pub struct CoachSession {
    /// FEN posisi yang dilatih (kosong = tidak aktif)
    pub fen: String,
    pub pos: Option<Chess>,
    /// 0 = belum dibuka; 1 situasi; 2 strategi; 3 buah; 4 jawaban
    pub stage: u8,
    pub best: Option<PvLine>,
    pub opp_plan: Option<Vec<String>>,
    pub req_best: Option<u64>,
    pub req_plan: Option<u64>,
    pub plan_done: bool,
    pub situation: Option<Situation>,
    pub strategy: Option<(Strategy, String)>,
    pub answer_steps: Vec<StepExpl>,
    /// Umpan balik langkah salah terakhir
    pub wrong: Option<WrongFeedback>,
    pub wrong_req: Option<(u64, Chess, Move)>,
    pub attempts: u32,
    pub explain_plies: usize,
    /// Variasi balasan lawan terakhir (setelah langkah salah), dengan skornya
    pub last_reply: Option<PvLine>,
    /// FEN posisi setelah langkah salah (panah umpan balik relatif ke posisi ini)
    pub wrong_fen: String,
    /// Pemain menemukan langkah terbaik
    pub solved: bool,
    /// Indeks langkah jawaban yang sedang ditampilkan di papan (disorot di daftar)
    pub line_active: Option<usize>,
}

impl CoachSession {
    pub fn active_for(&self, pos: &Chess) -> bool {
        self.pos.is_some() && self.fen == features::fen_of(pos)
    }

    pub fn clear(&mut self) {
        *self = CoachSession::default();
    }

    /// Mulai lagi dari posisi yang sama (setelah langkah salah), tahap petunjuk tetap.
    pub fn retry(&mut self) {
        self.wrong = None;
        self.wrong_req = None;
        self.last_reply = None;
        self.wrong_fen.clear();
    }

    /// Siapkan sesi untuk `pos`. `best_pv` bila sudah diketahui (mis. dari review).
    /// Mengembalikan permintaan engine yang perlu dikirim: (fen, kandidat, giliran, jenis)
    pub fn start(
        &mut self,
        pos: &Chess,
        best_pv: Option<Vec<String>>,
        plies: usize,
    ) -> Vec<(String, Color, bool)> {
        self.clear();
        self.fen = features::fen_of(pos);
        self.pos = Some(pos.clone());
        self.explain_plies = plies;
        let mut reqs = Vec::new();
        match best_pv {
            Some(pv) if !pv.is_empty() => {
                self.best = Some(PvLine {
                    score: crate::engine::Score::Cp(0),
                    pv,
                    depth: 0,
                    multipv: 1,
                });
            }
            _ => reqs.push((self.fen.clone(), pos.turn(), true)),
        }
        match null_move_fen(pos) {
            Some((f, t)) => reqs.push((f, t, false)),
            None => self.plan_done = true,
        }
        reqs
    }

    /// Daftarkan id permintaan sesuai urutan dari `start`.
    pub fn set_req(&mut self, is_best: bool, id: u64) {
        if is_best {
            self.req_best = Some(id);
        } else {
            self.req_plan = Some(id);
        }
    }

    pub fn ready(&self) -> bool {
        self.best.is_some() && self.plan_done
    }

    /// Hasil Explain dari engine. Return true bila id milik sesi ini.
    pub fn on_explain(&mut self, id: u64, lines: &[PvLine]) -> bool {
        if self.req_best == Some(id) {
            self.req_best = None;
            if let Some(l) = lines.first() {
                // Jaga skor yang sudah ada (mis. dari partai) bila engine kosong
                self.best = Some(l.clone());
            }
            self.rebuild();
            return true;
        }
        if self.req_plan == Some(id) {
            self.req_plan = None;
            self.plan_done = true;
            self.opp_plan = lines.first().map(|l| l.pv.clone());
            self.rebuild();
            return true;
        }
        if let Some((rid, pos, m)) = &self.wrong_req {
            if *rid == id {
                let reply: Vec<String> = lines.first().map(|l| l.pv.clone()).unwrap_or_default();
                self.last_reply = lines.first().cloned();
                self.wrong = Some(why_wrong(pos, m, &reply));
                self.wrong_req = None;
                return true;
            }
        }
        false
    }

    fn rebuild(&mut self) {
        let Some(pos) = &self.pos else { return };
        if !self.plan_done {
            return;
        }
        self.situation = Some(situation(pos, self.opp_plan.as_deref()));
        if let Some(bm) = self.best_move() {
            self.strategy = Some(classify(pos, &bm, self.opp_plan.as_deref()));
            let pv = self.best.as_ref().map(|l| l.pv.clone()).unwrap_or_default();
            self.answer_steps = explain::explain_line(pos, &pv, self.explain_plies.max(2), &[]);
        }
    }

    pub fn best_move(&self) -> Option<Move> {
        let pos = self.pos.as_ref()?;
        self.best
            .as_ref()
            .and_then(|l| l.pv.first())
            .and_then(|u| features::uci_to_move(pos, u))
    }

    pub fn next_stage(&mut self) {
        if self.stage < 4 {
            self.stage += 1;
        }
    }

    /// Panah & tanda untuk papan sesuai tahap yang sudah dibuka.
    pub fn overlay(&self) -> (Vec<Arrow>, Vec<(Square, Color32)>) {
        let mut arrows = Vec::new();
        let mut marks = Vec::new();
        if let Some(w) = &self.wrong {
            arrows.extend(w.arrows.iter().cloned());
            marks.extend(w.marks.iter().cloned());
            return (arrows, marks);
        }
        if self.stage >= 1 && self.stage < 4 {
            if let Some(s) = &self.situation {
                arrows.extend(s.arrows.iter().cloned());
                marks.extend(s.marks.iter().cloned());
            }
        }
        if self.stage >= 3 {
            if let Some(bm) = self.best_move() {
                let sq = match bm {
                    Move::Castle { king, .. } => king,
                    _ => bm.from().unwrap_or(bm.to()),
                };
                marks.push((sq, MARK_PIECE));
            }
        }
        if self.stage >= 4 {
            if let (Some(pos), Some(l)) = (&self.pos, &self.best) {
                let mut p = pos.clone();
                let mut n_me = 0;
                let mut n_op = 0;
                let mut list = Vec::new();
                for (i, u) in l.pv.iter().take(self.explain_plies.clamp(2, 6)).enumerate() {
                    let Some(m) = features::uci_to_move(&p, u) else {
                        break;
                    };
                    let (c, lab) = if i % 2 == 0 {
                        n_me += 1;
                        (if i == 0 { GREEN } else { GREEN_SOFT }, n_me.to_string())
                    } else {
                        n_op += 1;
                        (RED_SOFT, n_op.to_string())
                    };
                    list.push(arrow_of(&m, c).labeled(lab));
                    p.play_unchecked(&m);
                }
                list.reverse(); // langkah pertama digambar paling atas
                arrows.extend(list);
            }
        }
        (arrows, marks)
    }
}

/// Aksi dari panel petunjuk.
#[derive(PartialEq, Eq)]
pub enum HintAction {
    None,
    Next,
    Retry,
    /// Tampilkan variasi jawaban di papan sampai langkah ke-i (indeks 0)
    Show(usize),
    /// Tutup variasi jawaban di papan
    Close,
}

// ---------------------------------------------------------------------------
// Variasi yang bisa diklik & pratinjau di papan
// ---------------------------------------------------------------------------

/// Aksi dari kartu langkah variasi.
pub enum StepAct {
    None,
    /// Tampilkan posisi setelah langkah ke-i di papan
    Show(usize),
    /// Tutup pratinjau / kembali ke jalur utama
    Close,
}

/// Kartu langkah variasi: satu langkah tampil penuh (siapa, langkah, alasannya), penanda posisi,
/// dan navigasi ⏮ ◀ ▶ ⏭ yang menggerakkan papan. Tidak menumpuk semua langkah ke bawah.
/// `active` = langkah yang sedang tampil di papan. `persp` = ubah kalimat langkah lawan ke sudut
/// pandang `me`. `closable` = tampilkan tombol tutup saat variasi sedang tampil.
pub fn step_card(
    ui: &mut egui::Ui,
    steps: &[StepExpl],
    me: Color,
    active: Option<usize>,
    persp: bool,
    closable: bool,
) -> StepAct {
    let p = crate::theme::pal();
    let n = steps.len();
    if n == 0 {
        return StepAct::None;
    }
    let mut act = StepAct::None;
    let cur = active.unwrap_or(0).min(n - 1);
    let colors: Vec<Color32> = steps
        .iter()
        .map(|s| if s.mover == me { p.accent } else { p.danger })
        .collect();
    if let Some(i) = crate::theme::step_dots(ui, n, active, &colors) {
        act = StepAct::Show(i);
    }
    ui.add_space(6.0);
    let st = &steps[cur];
    let mine = st.mover == me;
    let col = colors[cur];
    crate::theme::callout(ui, col, |ui| {
        ui.horizontal(|ui| {
            ui.label(crate::theme::caps(format!("Langkah {} dari {}", cur + 1, n)).color(col));
            ui.label(crate::theme::small(if persp {
                if mine { "· langkahmu" } else { "· balasan lawan" }
            } else if st.mover == Color::White {
                "· Putih"
            } else {
                "· Hitam"
            }));
        });
        ui.label(crate::theme::h2(&st.label).size(18.0));
        let rs: Vec<String> = st
            .reasons
            .iter()
            .map(|x| if mine || !persp { x.clone() } else { opp_view(x) })
            .collect();
        if rs.is_empty() {
            ui.label(crate::theme::sub("Langkah tenang — memperbaiki posisi buah."));
        }
        for r in rs {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                ui.label(RichText::new("•").color(col));
                ui.label(capital(&r));
            });
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let b = |ui: &mut egui::Ui, t: &str, tip: &str, en: bool| {
            ui.add_enabled(en, egui::Button::new(RichText::new(t).size(14.0)).min_size(egui::vec2(36.0, 30.0)))
                .on_hover_text(tip)
                .clicked()
        };
        let shown = active.is_some();
        if b(ui, "⏮", "Langkah pertama", shown && cur > 0) {
            act = StepAct::Show(0);
        }
        if b(ui, "◀", "Langkah sebelumnya (←)", shown && cur > 0) {
            act = StepAct::Show(cur - 1);
        }
        let next_lbl = if shown { "▶" } else { "▶  Lihat di papan" };
        if ui
            .add(
                egui::Button::new(RichText::new(next_lbl).size(14.0).color(p.on_accent))
                    .fill(p.accent)
                    .min_size(egui::vec2(if shown { 36.0 } else { 140.0 }, 30.0)),
            )
            .on_hover_text("Langkah berikutnya (→)")
            .clicked()
        {
            act = StepAct::Show(if shown { (cur + 1).min(n - 1) } else { 0 });
        }
        if b(ui, "⏭", "Langkah terakhir", cur + 1 < n || !shown) {
            act = StepAct::Show(n - 1);
        }
        if closable && shown {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(egui::Button::new(RichText::new("✕  Tutup").size(13.0)).min_size(egui::vec2(0.0, 30.0)))
                    .on_hover_text("Kembali ke posisi semula (Esc)")
                    .clicked()
                {
                    act = StepAct::Close;
                }
            });
        }
    });
    act
}

/// Versi lama (daftar langkah) — kini kartu langkah. Mengembalikan indeks langkah yang dipilih.
pub fn step_list(
    ui: &mut egui::Ui,
    steps: &[StepExpl],
    me: Color,
    active: Option<usize>,
    persp: bool,
) -> Option<usize> {
    match step_card(ui, steps, me, active, persp, false) {
        StepAct::Show(i) => Some(i),
        _ => None,
    }
}

/// Sedang mengetik di kotak teks? (tombol panah dipakai untuk kursor, bukan navigasi papan).
/// Fokus pada tombol/label biasa tidak dihitung, berbeda dengan `ctx.wants_keyboard_input()`.
pub fn typing(ctx: &egui::Context) -> bool {
    ctx.memory(|m| m.focused())
        .map(|id| egui::text_edit::TextEditState::load(ctx, id).is_some())
        .unwrap_or(false)
}

/// Petunjuk cara memakai kartu langkah (kini cukup tooltip pada tombolnya).
pub fn step_list_hint(_ui: &mut egui::Ui) {}

/// Pratinjau variasi di papan yang tidak punya pohon langkah (Belajar, Drill, Main).
#[derive(Clone)]
pub struct LinePreview {
    /// Penanda daftar asal (mis. "a", "b", "hint") untuk menyorot langkah aktif
    pub key: String,
    pub start: Chess,
    pub ucis: Vec<String>,
    /// Jumlah langkah yang sudah dimainkan (0 = posisi awal)
    pub upto: usize,
}

pub enum PreviewNav {
    None,
    Close,
}

impl LinePreview {
    pub fn new(key: &str, start: &Chess, steps: &[StepExpl], idx: usize) -> LinePreview {
        let ucis: Vec<String> = steps.iter().map(|s| s.uci.clone()).collect();
        LinePreview::from_ucis(key, start, ucis, idx)
    }

    pub fn from_ucis(key: &str, start: &Chess, ucis: Vec<String>, idx: usize) -> LinePreview {
        let mut p = LinePreview {
            key: key.to_string(),
            start: start.clone(),
            ucis,
            upto: 0,
        };
        p.upto = (idx + 1).min(p.len());
        p
    }

    /// Pratinjau ini dimulai dari posisi `pos`.
    pub fn starts_at(&self, pos: &Chess) -> bool {
        features::fen_of(&self.start) == features::fen_of(pos)
    }

    /// Jumlah langkah sah dalam variasi.
    pub fn len(&self) -> usize {
        let mut pos = self.start.clone();
        let mut n = 0;
        for u in &self.ucis {
            match features::uci_to_move(&pos, u) {
                Some(m) => {
                    pos.play_unchecked(&m);
                    n += 1;
                }
                None => break,
            }
        }
        n
    }

    /// Posisi saat ini + petak langkah terakhir + label langkah terakhir.
    pub fn position(&self) -> (Chess, Option<(Square, Square)>, String) {
        let mut pos = self.start.clone();
        let mut last = None;
        let mut label = String::new();
        for u in self.ucis.iter().take(self.upto) {
            let Some(m) = features::uci_to_move(&pos, u) else {
                break;
            };
            label = explain::numbered(&pos, &San::from_move(&pos, &m).to_string());
            last = Some(crate::board::move_squares(&m));
            pos.play_unchecked(&m);
        }
        (pos, last, label)
    }

    /// Indeks langkah yang sedang tampil, bila pratinjau berasal dari daftar `key`.
    pub fn active(&self, key: &str) -> Option<usize> {
        (self.key == key && self.upto > 0).then(|| self.upto - 1)
    }

    pub fn back(&mut self) {
        self.upto = self.upto.saturating_sub(1);
    }

    pub fn forward(&mut self) {
        if self.upto < self.len() {
            self.upto += 1;
        }
    }

    /// Bilah navigasi pratinjau (satu baris).
    pub fn nav(&mut self, ui: &mut egui::Ui) -> PreviewNav {
        let mut out = PreviewNav::None;
        let n = self.len();
        let (_, _, label) = self.position();
        let p = crate::theme::pal();
        egui::Frame::new()
            .fill(p.info_soft)
            .corner_radius(8.0)
            .inner_margin(egui::Margin::symmetric(10, 6))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(crate::theme::caps("Pratinjau").color(p.info));
                    ui.label(crate::theme::bold(if self.upto == 0 {
                        "posisi awal".to_string()
                    } else {
                        format!("{}  {}/{}", label, self.upto, n)
                    }));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("✕").on_hover_text("Tutup pratinjau (Esc)").clicked() {
                            out = PreviewNav::Close;
                        }
                        if ui.button("▶").on_hover_text("Langkah berikutnya (→)").clicked() {
                            self.forward();
                        }
                        if ui.button("◀").on_hover_text("Langkah sebelumnya (←)").clicked() {
                            self.back();
                        }
                    });
                });
            });
        out
    }

    /// Tombol panah kiri/kanan dan Esc.
    pub fn keys(&mut self, ctx: &egui::Context) -> PreviewNav {
        if typing(ctx) {
            return PreviewNav::None;
        }
        let (l, r, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft),
                i.key_pressed(egui::Key::ArrowRight),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if l {
            self.back();
        }
        if r {
            self.forward();
        }
        if esc {
            PreviewNav::Close
        } else {
            PreviewNav::None
        }
    }
}

/// Panel petunjuk bertahap: tahap yang sudah dibuka tampil sebagai langkah bernomor,
/// tahap berikutnya hanya satu tombol. Jawaban (tahap 4) memakai kartu langkah.
pub fn show_panel(ui: &mut egui::Ui, s: &CoachSession, allow_reveal: bool) -> HintAction {
    use crate::theme;
    let p = theme::pal();
    let mut act = HintAction::None;
    if let Some(w) = &s.wrong {
        theme::callout(ui, p.danger, |ui| {
            ui.label(theme::caps("Belum tepat").color(p.danger));
            ui.label(theme::h3(&w.headline));
            for l in &w.lines {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(RichText::new("•").color(p.danger));
                    ui.label(l);
                });
            }
            ui.label(theme::small("Panah merah bernomor = balasan lawan · abu-abu = langkahmu · hijau bertanda × = penjagaan yang hilang"));
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui
                .add(egui::Button::new(theme::bold("↺  Coba lagi").color(p.on_accent)).fill(p.accent).min_size(egui::vec2(0.0, 30.0)))
                .clicked()
            {
                act = HintAction::Retry;
            }
            if s.stage < 4 && ui.add(egui::Button::new(next_label(s.stage)).min_size(egui::vec2(0.0, 30.0))).clicked() {
                act = HintAction::Next;
            }
        });
        return act;
    }
    if s.wrong_req.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(theme::sub("Pelatih memeriksa balasan lawan…"));
        });
        return act;
    }
    if s.stage == 0 {
        if ui
            .add(egui::Button::new(theme::bold("💡  Petunjuk 1: lihat situasi")).min_size(egui::vec2(0.0, 32.0)))
            .clicked()
        {
            act = HintAction::Next;
        }
        return act;
    }
    if !s.ready() {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(theme::sub("Pelatih membaca posisi…"));
        });
        return act;
    }
    let stage_head = |ui: &mut egui::Ui, n: u8, title: &str| {
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::hover());
            ui.painter().circle_filled(r.center(), 10.0, p.accent);
            ui.painter().text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                n.to_string(),
                egui::FontId::new(11.0, theme::fam("semibold")),
                p.on_accent,
            );
            ui.label(theme::h3(title));
        });
    };
    if let Some(sit) = &s.situation {
        stage_head(ui, 1, "Situasi di papan");
        for l in &sit.lines {
            ui.horizontal_wrapped(|ui| {
                ui.add_space(26.0);
                ui.label(l);
            });
        }
        ui.horizontal_wrapped(|ui| {
            ui.add_space(26.0);
            ui.label(theme::small("Panah merah = ancaman/rencana lawan · hijau = penjagaanmu · petak merah = sasaran"));
        });
    }
    if s.stage >= 2 {
        if let Some((st, why)) = &s.strategy {
            ui.add_space(6.0);
            stage_head(ui, 2, &format!("Strategi: {}", st.label()));
            ui.horizontal_wrapped(|ui| {
                ui.add_space(26.0);
                ui.label(st.idea());
            });
            ui.horizontal_wrapped(|ui| {
                ui.add_space(26.0);
                ui.label(theme::sub(why.as_str()).italics());
            });
        }
    }
    if s.stage >= 3 {
        if let (Some(pos), Some(bm)) = (&s.pos, s.best_move()) {
            let sq = match bm {
                Move::Castle { king, .. } => king,
                _ => bm.from().unwrap_or(bm.to()),
            };
            ui.add_space(6.0);
            stage_head(ui, 3, &format!("Gerakkan {} (petak kuning)", piece_name(pos.board(), sq)));
        }
    }
    if s.stage >= 4 {
        if let Some(pos) = &s.pos {
            ui.add_space(6.0);
            stage_head(ui, 4, "Jawaban");
            match step_card(ui, &s.answer_steps, pos.turn(), s.line_active, true, true) {
                StepAct::Show(i) => act = HintAction::Show(i),
                StepAct::Close => act = HintAction::Close,
                StepAct::None => {}
            }
        }
    }
    ui.add_space(8.0);
    if s.stage < 4
        && (s.stage < 3 || allow_reveal)
        && ui
            .add(egui::Button::new(next_label(s.stage)).min_size(egui::vec2(0.0, 30.0)))
            .clicked()
    {
        act = HintAction::Next;
    }
    act
}

fn next_label(stage: u8) -> &'static str {
    match stage {
        0 => "💡 Petunjuk 1: situasi",
        1 => "💡 Petunjuk 2: strategi",
        2 => "💡 Petunjuk 3: buah yang digerakkan",
        _ => "👁 Tunjukkan semuanya",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lost_guard_detected() {
        // Putih: pion f3 menjaga e4; Hitam Nf6 menyerang e4. fxg4 meninggalkan e4.
        let pos = features::pos_from_fen("r3k2r/ppp2ppp/5n2/8/4P1b1/5P2/PPP3PP/R3K2R w KQkq - 0 1")
            .unwrap();
        let m = features::uci_to_move(&pos, "f3g4").unwrap();
        let fb = why_wrong(&pos, &m, &["f6e4".to_string()]);
        let all = fb.lines.join(" | ");
        assert!(all.contains("tadinya menjaga"), "{}", all);
        assert!(fb.arrows.iter().any(|a| a.label.as_deref() == Some("1")));
    }

    #[test]
    fn strategy_evade() {
        // Kuda d4 Putih diserang pion e5 Hitam, tidak ada ancaman lain → Menghindar
        let pos = features::pos_from_fen("4k3/8/8/4p3/3N4/8/8/4K3 w - - 0 1").unwrap();
        let m = features::uci_to_move(&pos, "d4f5").unwrap();
        let (st, _) = classify(&pos, &m, None);
        assert_eq!(st, Strategy::Menghindar);
    }

    #[test]
    fn situation_mentions_attacked_piece() {
        let pos = features::pos_from_fen("4k3/8/8/4p3/3N4/8/8/4K3 w - - 0 1").unwrap();
        let s = situation(&pos, None);
        assert!(
            s.lines.iter().any(|l| l.contains("Kuda d4")),
            "{:?}",
            s.lines
        );
        assert!(s.arrows.iter().any(|a| a.color == RED));
    }
}

#[cfg(test)]
mod print_tests {
    use super::*;
    #[test]
    #[ignore]
    fn show_texts() {
        let pos = features::pos_from_fen("r3k2r/ppp2ppp/5n2/8/4P1b1/5P2/PPP3PP/R3K2R w KQkq - 0 1")
            .unwrap();
        let m = features::uci_to_move(&pos, "f3g4").unwrap();
        let fb = why_wrong(
            &pos,
            &m,
            &["f6e4".to_string(), "e1c1".to_string(), "e4f2".to_string()],
        );
        println!("{}\n{}", fb.headline, fb.lines.join("\n"));
        let s = situation(&pos, Some(&["g4f3".to_string(), "h1g1".to_string()]));
        println!("--\n{}", s.lines.join("\n"));
        let best = features::uci_to_move(&pos, "f3g4").unwrap();
        println!("{:?}", classify(&pos, &best, None));
    }
}
