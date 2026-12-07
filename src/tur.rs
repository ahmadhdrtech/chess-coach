//! Tur bertahap: mengubah penjelasan tertulis (ide pembukaan, struktur, arah serangan, rencana,
//! taktik, jebakan, kesalahan umum) menjadi langkah-langkah pendek yang MENGGERAKKAN PAPAN.
//!
//! Setiap potongan teks dibaca notasinya:
//! - langkah bernomor ("2.Nf3", "3.d4 cxd4 4.Nxd4", "5...a6") dimainkan berurutan di papan
//!   (dianimasikan), lalu posisinya berlanjut ke langkah tur berikutnya;
//! - langkah bernomor yang menunjuk ke posisi sebelumnya dan berbeda dari jalur ("1...e5" di
//!   Sicilian) digambar sebagai panah "alternatif" di posisi itu;
//! - langkah rencana tanpa nomor ("f3, Qd2", "...a6", "...Rxc3", "g4-g5") digambar sebagai panah
//!   untuk sisi yang dimaksud, tanpa mengubah posisi;
//! - petak ("d5", "petak d4") disorot, "file c"/"kolom c" disorot satu kolom.

use shakmaty::fen::Fen;
use shakmaty::san::San;
use shakmaty::{CastlingMode, Chess, Color, EnPassantMode, File, Move, Position, Square};

use crate::features;
use crate::mascot::{Mood, Who};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArrowKind {
    /// Rencana / langkah ide untuk Putih
    White,
    /// Rencana / langkah ide untuk Hitam
    Black,
    /// Alternatif yang TIDAK dipilih (mis. "tidak meniru 1...e5")
    Alt,
}

#[derive(Clone, Debug)]
pub struct TourStep {
    pub who: Who,
    pub mood: Mood,
    pub heading: String,
    pub text: String,
    /// Posisi awal langkah tur
    pub start: Chess,
    /// Langkah yang dimainkan (dianimasikan) dari `start`
    pub moves: Vec<Move>,
    /// Indeks langkah di `moves` yang DITAMBAHKAN tur (teks melewatkannya)
    pub fillers: Vec<usize>,
    /// Panah di posisi akhir
    pub arrows: Vec<(Square, Square, ArrowKind)>,
    pub marks: Vec<Square>,
    pub files: Vec<File>,
}

impl TourStep {
    /// Posisi setelah `n` langkah animasi (n dibatasi panjang `moves`).
    pub fn position_at(&self, n: usize) -> Chess {
        let mut p = self.start.clone();
        for m in self.moves.iter().take(n) {
            p.play_unchecked(m);
        }
        p
    }
    pub fn end(&self) -> Chess {
        self.position_at(self.moves.len())
    }
}

/// Satu bagian teks sumber.
pub struct Section<'a> {
    pub heading: &'a str,
    pub text: &'a str,
    pub who: Who,
    pub mood: Mood,
    /// Sisi yang dibicarakan (untuk panah rencana tanpa penanda "...")
    pub side: Option<Color>,
    /// Langkah bernomor di bagian ini memajukan posisi tur (hanya bagian "Ide utama");
    /// bagian lain memainkan langkahnya secara lokal saja.
    pub advance: bool,
}

/// Pecah teks menjadi potongan pendek (1–2 kalimat, ±230 karakter) tanpa memotong notasi
/// seperti "1...e5" atau "2.Nf3".
pub fn chunks(text: &str) -> Vec<String> {
    let mut sentences: Vec<String> = Vec::new();
    let mut cur = String::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        cur.push(c);
        let end = (c == '.' || c == '!' || c == '?')
            && i + 1 < chars.len()
            && chars[i + 1] == ' '
            && i > 0
            && !chars[i - 1].is_ascii_digit()
            && chars[i - 1] != '.'
            && chars.get(i + 2).map(|n| n.is_uppercase() || *n == '(' || n.is_ascii_digit()).unwrap_or(false);
        if end {
            sentences.push(cur.trim().to_string());
            cur.clear();
        }
        i += 1;
    }
    if !cur.trim().is_empty() {
        sentences.push(cur.trim().to_string());
    }
    // kalimat yang memuat langkah bernomor ("2.Nf3", "1...e5") berdiri sendiri agar papannya jelas
    let numbered = |t: &str| {
        let b = t.as_bytes();
        b.windows(2).any(|w| w[0].is_ascii_digit() && (w[1] == b'.' || t.contains('…')))
    };
    let mut out: Vec<String> = Vec::new();
    for s in sentences {
        match out.last_mut() {
            Some(last)
                if last.chars().count() + s.chars().count() < 230
                    && last.chars().count() < 120
                    && !numbered(last)
                    && !numbered(&s) =>
            {
                last.push(' ');
                last.push_str(&s);
            }
            _ => out.push(s),
        }
    }
    out
}

/// Token notasi dalam teks.
#[derive(Debug, Clone, PartialEq)]
enum Tok {
    /// Langkah bernomor: (nomor langkah, sisi, SAN)
    Numbered(u32, Color, String),
    /// Langkah tanpa nomor; `Some(Black)` bila diawali "..."
    Plain(Option<Color>, String),
    /// "g4-g5", "Nbd2-f1-g3": rute (≥ 2 petak)
    Route(Vec<Square>),
    Square(Square),
    File(File),
}

fn clean(w: &str) -> &str {
    w.trim_matches(|c: char| ",;:()!?\"'«»“”‘’[]".contains(c)).trim_end_matches('.')
}

fn looks_like_san(s: &str) -> bool {
    let core = s.trim_end_matches(['+', '#', '!', '?']);
    if core == "O-O" || core == "O-O-O" {
        return true;
    }
    if core.len() < 2 || core.len() > 7 {
        return false;
    }
    let first = core.chars().next().unwrap_or(' ');
    let has_sq = core
        .as_bytes()
        .windows(2)
        .any(|w| (b'a'..=b'h').contains(&w[0]) && (b'1'..=b'8').contains(&w[1]));
    has_sq && (matches!(first, 'K' | 'Q' | 'R' | 'B' | 'N') || first.is_ascii_lowercase()) && core.parse::<San>().is_ok()
}

fn tokens(text: &str) -> Vec<Tok> {
    let mut out = Vec::new();
    let words: Vec<&str> = text.split_whitespace().collect();
    for (i, raw) in words.iter().enumerate() {
        let prev = if i > 0 { clean(words[i - 1]).to_lowercase() } else { String::new() };
        for part in clean(raw).split('/') {
            let w = part.trim();
            if w.is_empty() {
                continue;
            }
            // "file c" / "kolom c"
            if (prev == "file" || prev == "kolom") && w.len() == 1 {
                if let Some(f) = w.chars().next().and_then(|c| File::from_char(c)) {
                    out.push(Tok::File(f));
                    continue;
                }
            }
            // "g4-g5", "...b5-b4", "Ne5-c4", "Nbd2-f1-g3", rantai "c3-d4-e4"
            let w2 = w.trim_start_matches('.').trim_start_matches('…');
            if w2.contains('-') && !w2.starts_with("O-O") {
                let segs: Vec<&str> = w2.split('-').collect();
                let sqs: Vec<Square> = segs
                    .iter()
                    .enumerate()
                    .filter_map(|(k, seg)| {
                        let t = if k == 0 { seg.get(seg.len().saturating_sub(2)..) } else { seg.get(..2) };
                        t.and_then(|x| x.parse::<Square>().ok())
                    })
                    .collect();
                if sqs.len() == segs.len() && sqs.len() >= 2 {
                    out.push(Tok::Route(sqs));
                    continue;
                }
            }
            // langkah bernomor: "2.Nf3", "1...e5", "5…a6"
            let digits: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !digits.is_empty() && w.len() > digits.len() {
                let rest = &w[digits.len()..];
                let black = rest.starts_with("...") || rest.starts_with('…');
                let san = rest.trim_start_matches('.').trim_start_matches('…');
                if rest.starts_with('.') || rest.starts_with('…') {
                    if looks_like_san(san) {
                        let n: u32 = digits.parse().unwrap_or(1);
                        out.push(Tok::Numbered(n, if black { Color::Black } else { Color::White }, san.to_string()));
                    }
                    continue;
                }
            }
            // "...a6", "...Rxc3"
            if w.starts_with("...") || w.starts_with('…') {
                let san = w.trim_start_matches('.').trim_start_matches('…');
                if looks_like_san(san) {
                    out.push(Tok::Plain(Some(Color::Black), san.to_string()));
                }
                continue;
            }
            // petak tunggal
            if w.len() == 2 {
                if let Ok(sq) = w.parse::<Square>() {
                    out.push(Tok::Square(sq));
                    continue;
                }
            }
            let first_up = w.chars().next().map(|c| c.is_ascii_uppercase()).unwrap_or(false);
            if looks_like_san(w) && (first_up || w.contains('x') || w.contains('=')) {
                out.push(Tok::Plain(None, w.to_string()));
            } else if (w == "O-O" || w == "O-O-O") && !prev.is_empty() {
                out.push(Tok::Plain(None, w.to_string()));
            }
        }
    }
    out
}

/// Posisi yang sama dengan `pos` tetapi giliran `side` (untuk menggambar rencana satu sisi).
fn with_turn(pos: &Chess, side: Color) -> Option<Chess> {
    if pos.turn() == side {
        return Some(pos.clone());
    }
    let fen = Fen::from_position(pos.clone(), EnPassantMode::Legal).to_string();
    let mut parts: Vec<String> = fen.split(' ').map(|s| s.to_string()).collect();
    if parts.len() < 4 {
        return None;
    }
    parts[1] = if side == Color::White { "w".into() } else { "b".into() };
    parts[3] = "-".into();
    let f: Fen = parts.join(" ").parse().ok()?;
    f.into_position(CastlingMode::Standard).ok()
}

/// Langkah buku (paling banyak varian) dari `pos` yang membuat `san` sah untuk sisi berikutnya.
fn gap_fill(pos: &Chess, san: &str) -> Option<Move> {
    let mut kids = crate::openings::book().children(pos).to_vec();
    kids.sort_by(|a, b| b.lines.cmp(&a.lines));
    for c in kids {
        let Some(m) = features::uci_to_move(pos, &c.uci) else { continue };
        let mut q = pos.clone();
        q.play_unchecked(&m);
        if san_move(&q, san).is_some() {
            return Some(m);
        }
    }
    None
}

fn san_move(pos: &Chess, san: &str) -> Option<Move> {
    let s: San = san.trim_end_matches(['+', '#', '!', '?']).parse().ok()?;
    s.to_move(pos).ok()
}

/// Bangun tur dari bagian-bagian teks. `line` = langkah UCI jalur utama dari posisi awal
/// (mis. 1.e4 c5 untuk Sicilian) — tur dimulai di ujung jalur itu.
pub fn build(sections: &[Section], line: &[String]) -> Vec<TourStep> {
    build_from(sections, Chess::default(), line)
}

/// Seperti [`build`], tetapi dimulai dari posisi `start` (mis. posisi langkah pelajaran).
pub fn build_from(sections: &[Section], start_pos: Chess, line: &[String]) -> Vec<TourStep> {
    // riwayat posisi jalur utama (bisa bertambah ketika teks memainkan langkah bernomor)
    let mut history: Vec<Chess> = vec![start_pos];
    for u in line {
        let p = history.last().unwrap().clone();
        match features::uci_to_move(&p, u) {
            Some(m) => {
                let mut q = p.clone();
                q.play_unchecked(&m);
                history.push(q);
            }
            None => break,
        }
    }
    let mut steps = Vec::new();
    for sec in sections {
        for chunk in chunks(sec.text) {
            let toks = tokens(&chunk);
            let cur = history.last().unwrap().clone();
            let mut start = cur.clone();
            let mut moves: Vec<Move> = Vec::new();
            let mut fillers: Vec<usize> = Vec::new();
            let mut arrows = Vec::new();
            let mut marks = Vec::new();
            let mut files = Vec::new();
            let mut rewound = false;
            let mut in_seq = false;
            let movey = |t: Option<&Tok>| matches!(t, Some(Tok::Plain(..) | Tok::Numbered(..) | Tok::Route(..)));
            for (k, t) in toks.iter().enumerate() {
                let near_move = movey(k.checked_sub(1).and_then(|j| toks.get(j))) || movey(toks.get(k + 1));
                let end = {
                    let mut p = start.clone();
                    for m in &moves {
                        p.play_unchecked(m);
                    }
                    p
                };
                match t {
                    Tok::Numbered(n, side, san) => {
                        let idx = (*n as usize - 1) * 2 + usize::from(*side == Color::Black);
                        // langkah berikutnya di ujung jalur → mainkan
                        if !rewound {
                            if let Some(m) = san_move(&end, san).filter(|_| end.turn() == *side) {
                                moves.push(m);
                                in_seq = true;
                                continue;
                            }
                            // Teks sering melewatkan langkah lawan ("2.Nf3 dan 3.d4"): isi dengan
                            // langkah buku terpopuler yang membuat langkah yang disebut menjadi sah.
                            if in_seq && end.turn() != *side {
                                if let Some(fill) = gap_fill(&end, san) {
                                    let mut q = end.clone();
                                    q.play_unchecked(&fill);
                                    if let Some(m) = san_move(&q, san) {
                                        fillers.push(moves.len());
                                        moves.push(fill);
                                        moves.push(m);
                                        continue;
                                    }
                                }
                            }
                        }
                        // menunjuk ke posisi lebih awal: alternatif / langkah yang sudah dimainkan
                        if idx < history.len().saturating_sub(1) && moves.is_empty() {
                            let before = &history[idx];
                            if let Some(m) = san_move(before, san) {
                                let played = history[idx + 1].clone();
                                let mut tmp = before.clone();
                                tmp.play_unchecked(&m);
                                let (f, to) = crate::board::move_squares(&m);
                                if features::fen_of(&tmp) == features::fen_of(&played) {
                                    marks.push(to);
                                } else {
                                    start = before.clone();
                                    rewound = true;
                                    arrows.push((f, to, ArrowKind::Alt));
                                    // tampilkan juga langkah yang benar-benar dipilih jalur ini
                                    if let Some(real) = line.get(idx).and_then(|u| features::uci_to_move(before, u)) {
                                        let (rf, rt) = crate::board::move_squares(&real);
                                        let k = if before.turn() == Color::White { ArrowKind::White } else { ArrowKind::Black };
                                        arrows.push((rf, rt, k));
                                    }
                                }
                                continue;
                            }
                        }
                        // selain itu: tampilkan sebagai panah rencana sisi itu
                        if let Some(p) = with_turn(&end, *side) {
                            if let Some(m) = san_move(&p, san) {
                                let (f, to) = crate::board::move_squares(&m);
                                arrows.push((f, to, if *side == Color::White { ArrowKind::White } else { ArrowKind::Black }));
                            }
                        }
                        in_seq = false;
                    }
                    Tok::Plain(side, san) => {
                        // lanjutan urutan bernomor ("3.d4 cxd4") → mainkan
                        if in_seq && !rewound {
                            if let Some(m) = san_move(&end, san).filter(|_| side.map(|s| s == end.turn()).unwrap_or(true)) {
                                moves.push(m);
                                continue;
                            }
                        }
                        in_seq = false;
                        let sides: Vec<Color> = match side.or(sec.side) {
                            Some(s) => vec![s],
                            None => vec![end.turn(), end.turn().other()],
                        };
                        for s in sides {
                            if let Some(m) = with_turn(&end, s).and_then(|p| san_move(&p, san)) {
                                let (f, to) = crate::board::move_squares(&m);
                                arrows.push((f, to, if s == Color::White { ArrowKind::White } else { ArrowKind::Black }));
                                break;
                            }
                        }
                    }
                    Tok::Route(sqs) => {
                        in_seq = false;
                        // rantai pion (langkah diagonal bertetangga) → sorot petaknya saja
                        let chain = sqs.windows(2).all(|w| {
                            let df = (w[0].file() as i32 - w[1].file() as i32).abs();
                            let dr = (w[0].rank() as i32 - w[1].rank() as i32).abs();
                            (df == 1 && dr == 1) || (df == 1 && dr == 0)
                        });
                        if chain {
                            for q in sqs {
                                if !marks.contains(q) {
                                    marks.push(*q);
                                }
                            }
                            continue;
                        }
                        let kind = match end.board().color_at(sqs[0]).or(sec.side) {
                            Some(Color::White) => ArrowKind::White,
                            Some(Color::Black) => ArrowKind::Black,
                            None => ArrowKind::White,
                        };
                        for w in sqs.windows(2) {
                            arrows.push((w[0], w[1], kind));
                        }
                    }
                    Tok::Square(s) => {
                        // dalam urutan bernomor, "e5" bisa berarti langkah pion
                        if in_seq && !rewound {
                            if let Some(m) = san_move(&end, &s.to_string()) {
                                moves.push(m);
                                continue;
                            }
                        }
                        in_seq = false;
                        // di bagian rencana satu sisi, "f3" (dalam daftar langkah) = langkah pion sisi itu
                        if let Some(side) = sec.side.filter(|_| near_move || sec.heading.starts_with("Rencana")) {
                            if let Some(m) = with_turn(&end, side).and_then(|p| san_move(&p, &s.to_string())) {
                                let (f, to) = crate::board::move_squares(&m);
                                arrows.push((f, to, if side == Color::White { ArrowKind::White } else { ArrowKind::Black }));
                                continue;
                            }
                        }
                        if !marks.contains(s) {
                            marks.push(*s);
                        }
                    }
                    Tok::File(f) => {
                        in_seq = false;
                        if !files.contains(f) {
                            files.push(*f);
                        }
                    }
                }
            }
            // posisi berlanjut ke langkah berikutnya bila langkah dimainkan dari ujung jalur
            if sec.advance && !rewound && !moves.is_empty() {
                let mut p = start.clone();
                for m in &moves {
                    p.play_unchecked(m);
                    history.push(p.clone());
                }
            }
            let mut seen = std::collections::HashSet::new();
            arrows.retain(|a| seen.insert((a.0, a.1)));
            steps.push(TourStep {
                who: sec.who,
                mood: sec.mood,
                heading: sec.heading.to_string(),
                text: chunk,
                start,
                moves,
                fillers,
                arrows,
                marks,
                files,
            });
        }
    }
    steps
}

/// Tur untuk satu keluarga pembukaan.
pub fn family_tour(f: &crate::content::Family, line: &[String]) -> Vec<TourStep> {
    let mut secs: Vec<Section> = Vec::new();
    secs.push(Section { heading: "Ide utama", text: &f.idea, who: Who::Sri, mood: Mood::Senang, side: None, advance: true });
    if !f.structure.is_empty() {
        secs.push(Section { heading: "Struktur pion", text: &f.structure, who: Who::Dirga, mood: Mood::Berpikir, side: None, advance: false });
    }
    if !f.attack_white.is_empty() {
        secs.push(Section { heading: "Arah serangan Putih", text: &f.attack_white, who: Who::Dirga, mood: Mood::Bertekad, side: Some(Color::White), advance: false });
    }
    if !f.attack_black.is_empty() {
        secs.push(Section { heading: "Arah serangan Hitam", text: &f.attack_black, who: Who::Dirga, mood: Mood::Bertekad, side: Some(Color::Black), advance: false });
    }
    for p in &f.plans_white {
        secs.push(Section { heading: "Rencana Putih", text: p, who: Who::Dirga, mood: Mood::Senang, side: Some(Color::White), advance: false });
    }
    for p in &f.plans_black {
        secs.push(Section { heading: "Rencana Hitam", text: p, who: Who::Dirga, mood: Mood::Senang, side: Some(Color::Black), advance: false });
    }
    for t in &f.tactics {
        secs.push(Section { heading: "Taktik khas", text: t, who: Who::Lompa, mood: Mood::Bangga, side: None, advance: false });
    }
    for t in &f.traps {
        secs.push(Section { heading: "Jebakan", text: t, who: Who::Lompa, mood: Mood::Cemas, side: None, advance: false });
    }
    for t in &f.mistakes {
        secs.push(Section { heading: "Kesalahan umum", text: t, who: Who::Wira, mood: Mood::Kaget, side: None, advance: false });
    }
    build(&secs, line)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(ucis: &[&str]) -> Vec<String> {
        ucis.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn chunks_keep_notation_together() {
        let c = chunks("Hitam tidak meniru 1...e5, tetapi melawan d4. Setelah 2.Nf3 dan 3.d4 cxd4 4.Nxd4, Hitam menukar pion. Hasilnya tidak seimbang.");
        assert!(c.iter().any(|s| s.contains("1...e5")));
        assert!(c.iter().all(|s| !s.ends_with("1.")));
    }

    #[test]
    fn tokens_parse_notation() {
        let t = tokens("Setelah 2.Nf3 dan 3.d4 cxd4 4.Nxd4, file c terbuka; petak d5 lemah. Lalu g4-g5 dan ...Rxc3, 5...a6");
        assert!(t.contains(&Tok::Numbered(2, Color::White, "Nf3".into())));
        assert!(t.contains(&Tok::Plain(None, "cxd4".into())) || t.iter().any(|x| matches!(x, Tok::Plain(_, s) if s == "cxd4")));
        assert!(t.contains(&Tok::File(File::C)));
        assert!(t.contains(&Tok::Square(Square::D5)));
        assert!(t.contains(&Tok::Route(vec![Square::G4, Square::G5])));
        assert!(t.contains(&Tok::Plain(Some(Color::Black), "Rxc3".into())));
        assert!(t.contains(&Tok::Numbered(5, Color::Black, "a6".into())));
    }

    #[test]
    fn sicilian_tour_moves_the_board() {
        let fam = crate::content::content().family_for("Sicilian Defense").cloned().expect("sicilian");
        let steps = family_tour(&fam, &line(&["e2e4", "c7c5"]));
        assert!(steps.len() >= 8, "{}", steps.len());
        // Langkah pertama: alternatif 1...e5 digambar dari posisi setelah 1.e4
        let s0 = &steps[0];
        assert!(s0.arrows.iter().any(|a| a.2 == ArrowKind::Alt && a.0 == Square::E7 && a.1 == Square::E5), "{:?}", s0.arrows);
        // Ada langkah yang memainkan 2.Nf3 3.d4 cxd4 4.Nxd4 di papan
        let played = steps.iter().find(|s| s.moves.len() >= 4).expect("urutan dimainkan");
        let end = played.end();
        assert!(end.board().piece_at(Square::D4).is_some());
        // Langkah setelahnya mulai dari posisi Open Sicilian (posisi berlanjut)
        let idx = steps.iter().position(|s| s.moves.len() >= 4).unwrap();
        if let Some(next) = steps.get(idx + 1) {
            assert_eq!(features::fen_of(&next.start), features::fen_of(&end));
        }
        // Arah serangan Putih: panah rencana (f3, Qd2, g4-g5)
        let atk = steps.iter().find(|s| s.heading == "Arah serangan Putih").unwrap();
        assert!(atk.arrows.iter().any(|a| a.2 == ArrowKind::White), "{:?}", atk.arrows);
        // Setiap langkah tur punya teks
        assert!(steps.iter().all(|s| !s.text.is_empty()));
    }

    #[test]
    fn every_family_builds_a_tour() {
        let cont = crate::content::content();
        let book = crate::openings::book();
        for f in &cont.families {
            let base = f
                .patterns
                .first()
                .and_then(|p| book.list.iter().filter(|o| o.name.starts_with(p.as_str())).min_by_key(|o| o.sans.len()))
                .map(|o| o.ucis.clone())
                .unwrap_or_default();
            let steps = family_tour(f, &base);
            assert!(!steps.is_empty(), "{}", f.id);
        }
    }
}
#[cfg(test)]
mod dbg {
    #[test]
    #[ignore]
    fn print_sicilian() {
        let name = std::env::var("FAM").unwrap_or("Sicilian Defense".into());
        let fam = crate::content::content().family_for(&name).cloned().unwrap();
        let line = crate::ui_tur::family_line(&fam, &name);
        let steps = super::family_tour(&fam, &line);
        for s in steps {
            println!("[{}] {} | moves={} arrows={:?} marks={:?} files={:?}\n  start={}", s.heading, s.text, s.moves.len(), s.arrows, s.marks, s.files, crate::features::fen_of(&s.start));
        }
    }
}
