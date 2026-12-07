//! Koleksi: variasi engine dan titik latihan yang disimpan pengguna.
//!
//! - Variasi ("line"): posisi awal + deretan langkah (biasanya PV engine) + evaluasi & kedalaman.
//!   Bisa dijelajah seperti Opening Explorer (sumber "Koleksiku") dan ujungnya bisa ditelusuri.
//! - Titik latihan ("point"): posisi awal (beserta langkah menuju ke sana) yang bisa dimainkan
//!   melawan engine dari halaman Main, dengan jadwal ulang berjarak (1-3-7-14 hari).

use std::collections::HashMap;

use rusqlite::params;
use shakmaty::{san::San, Chess, Color, Position, Role};

use crate::db::Db;
use crate::engine::Score;
use crate::features;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    Line,
    Point,
}

impl Kind {
    fn key(&self) -> &'static str {
        match self {
            Kind::Line => "line",
            Kind::Point => "point",
        }
    }
    fn parse(s: &str) -> Kind {
        if s == "point" {
            Kind::Point
        } else {
            Kind::Line
        }
    }
}

#[derive(Clone, Debug)]
pub struct SavedLine {
    pub id: i64,
    pub folder: String,
    pub title: String,
    /// FEN posisi awal partai/variasi
    pub start_fen: String,
    /// Langkah menuju posisi utama (titik latihan) — UCI
    pub prefix: Vec<String>,
    /// Variasi dari posisi utama — UCI
    pub moves: Vec<String>,
    pub kind: Kind,
    /// Sisi yang dilatih (titik latihan)
    pub side: Option<Color>,
    pub score: Option<Score>,
    pub depth: u32,
    pub engine: String,
    pub note: String,
    pub created: String,
    pub practiced: i64,
    pub streak: i64,
    pub due: String,
}

impl SavedLine {
    /// Posisi awal (sebelum prefix).
    pub fn start(&self) -> Chess {
        features::pos_from_fen(&self.start_fen).unwrap_or_default()
    }

    /// Posisi utama: setelah prefix dimainkan.
    pub fn root(&self) -> Chess {
        play_ucis(self.start(), &self.prefix).0
    }

    /// Posisi di ujung variasi.
    pub fn end(&self) -> Chess {
        play_ucis(self.root(), &self.moves).0
    }

    pub fn key(&self) -> String {
        line_key(&self.root(), &self.moves)
    }

    pub fn is_due(&self) -> bool {
        self.due.as_str() <= today().as_str()
    }

    /// Teks langkah variasi dalam notasi bernomor (mis. "18. Qc3 Qxc6 19. Qxc6 …").
    pub fn line_text(&self, max: usize) -> String {
        features::format_line(&self.root(), &self.moves, max)
    }
}

/// Kunci unik variasi: posisi + langkah (untuk menandai baris engine yang sudah tersimpan).
pub fn line_key(root: &Chess, moves: &[String]) -> String {
    format!("{}|{}", crate::explorer::pos_key(root), moves.join(" "))
}

/// Mainkan deretan UCI; berhenti di langkah ilegal. Mengembalikan (posisi, jumlah yang sah).
pub fn play_ucis(mut pos: Chess, ucis: &[String]) -> (Chess, usize) {
    let mut n = 0;
    for u in ucis {
        match features::uci_to_move(&pos, u) {
            Some(m) => {
                pos.play_unchecked(&m);
                n += 1;
            }
            None => break,
        }
    }
    (pos, n)
}

pub fn today() -> String {
    // Tanggal lokal "YYYY-MM-DD" lewat SQLite agar sama dengan kolom default; di-cache 60 detik.
    use std::sync::Mutex;
    static CACHE: Mutex<Option<(std::time::Instant, String)>> = Mutex::new(None);
    let mut g = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((t, d)) = g.as_ref() {
        if t.elapsed().as_secs() < 60 {
            return d.clone();
        }
    }
    let d = rusqlite::Connection::open_in_memory()
        .ok()
        .and_then(|c| c.query_row("SELECT date('now','localtime')", [], |r| r.get::<_, String>(0)).ok())
        .unwrap_or_default();
    *g = Some((std::time::Instant::now(), d.clone()));
    d
}

/// Nama folder bawaan: keluarga pembukaan terdalam yang dilewati, atau fase permainan.
pub fn default_folder(start: &Chess, prefix: &[String]) -> String {
    let mut positions = vec![start.clone()];
    let mut p = start.clone();
    for u in prefix {
        match features::uci_to_move(&p, u) {
            Some(m) => {
                p.play_unchecked(&m);
                positions.push(p.clone());
            }
            None => break,
        }
    }
    if let Some((o, _)) = crate::openings::book().identify(&positions) {
        return o.family.clone();
    }
    match features::phase(&p) {
        features::Phase::Endgame => "Endgame".into(),
        features::Phase::Middlegame => "Middlegame".into(),
        features::Phase::Opening => "Pembukaan".into(),
    }
}

/// Judul bawaan: nama varian di posisi utama (bila ada) + langkah pertama variasi.
/// `history` = posisi dari awal sampai posisi utama.
pub fn default_title(root: &Chess, moves: &[String], history: &[Chess]) -> String {
    let base = crate::openings::book()
        .identify(history)
        .map(|(o, _)| {
            if o.variation.is_empty() {
                o.family.clone()
            } else {
                o.variation.clone()
            }
        })
        .unwrap_or_else(|| {
            if history.len() <= 1 && *root == Chess::default() {
                "Posisi awal".to_string()
            } else {
                format!("Posisi langkah {}", root.fullmoves())
            }
        });
    let first = moves
        .first()
        .and_then(|u| features::uci_to_move(root, u))
        .map(|m| crate::explain::numbered(root, &San::from_move(root, &m).to_string()))
        .unwrap_or_default();
    if first.is_empty() {
        base
    } else {
        format!("{} · {}", base, first)
    }
}

// ---------------------------------------------------------------------------
// Penyimpanan
// ---------------------------------------------------------------------------

pub fn init(db: &Db) {
    let _ = db.conn().execute_batch(
        "CREATE TABLE IF NOT EXISTS saved_lines (
            id INTEGER PRIMARY KEY,
            folder TEXT, title TEXT, start_fen TEXT, prefix TEXT, moves TEXT, kind TEXT, side TEXT,
            score_cp INTEGER, score_mate INTEGER, depth INTEGER, engine TEXT,
            note TEXT DEFAULT '',
            created TEXT DEFAULT (datetime('now','localtime')),
            practiced INTEGER DEFAULT 0, streak INTEGER DEFAULT 0,
            due TEXT DEFAULT (date('now','localtime'))
        );",
    );
}

pub fn save(db: &Db, l: &SavedLine) -> Result<i64, String> {
    let (cp, mate) = match l.score {
        Some(Score::Cp(c)) => (Some(c as i64), None),
        Some(Score::Mate(m)) => (None, Some(m as i64)),
        None => (None, None),
    };
    let side = l.side.map(|c| if c == Color::White { "w" } else { "b" }).unwrap_or("");
    db.conn()
        .execute(
            "INSERT INTO saved_lines (folder,title,start_fen,prefix,moves,kind,side,score_cp,score_mate,depth,engine,note)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
            params![
                l.folder,
                l.title,
                l.start_fen,
                l.prefix.join(" "),
                l.moves.join(" "),
                l.kind.key(),
                side,
                cp,
                mate,
                l.depth as i64,
                l.engine,
                l.note
            ],
        )
        .map_err(|e| e.to_string())?;
    Ok(db.conn().last_insert_rowid())
}

pub fn list(db: &Db) -> Vec<SavedLine> {
    let mut st = match db.conn().prepare(
        "SELECT id,COALESCE(folder,''),COALESCE(title,''),start_fen,COALESCE(prefix,''),COALESCE(moves,''),kind,COALESCE(side,''),
                score_cp,score_mate,COALESCE(depth,0),COALESCE(engine,''),COALESCE(note,''),COALESCE(created,''),
                COALESCE(practiced,0),COALESCE(streak,0),COALESCE(due,'')
         FROM saved_lines ORDER BY folder COLLATE NOCASE, id",
    ) {
        Ok(s) => s,
        Err(_) => return vec![],
    };
    let split = |s: String| -> Vec<String> { s.split_whitespace().map(|x| x.to_string()).collect() };
    st.query_map([], |r| {
        let cp: Option<i64> = r.get(8)?;
        let mate: Option<i64> = r.get(9)?;
        let side: String = r.get(7)?;
        Ok(SavedLine {
            id: r.get(0)?,
            folder: r.get(1)?,
            title: r.get(2)?,
            start_fen: r.get(3)?,
            prefix: split(r.get(4)?),
            moves: split(r.get(5)?),
            kind: Kind::parse(&r.get::<_, String>(6)?),
            side: match side.as_str() {
                "w" => Some(Color::White),
                "b" => Some(Color::Black),
                _ => None,
            },
            score: match (cp, mate) {
                (_, Some(m)) => Some(Score::Mate(m as i32)),
                (Some(c), None) => Some(Score::Cp(c as i32)),
                _ => None,
            },
            depth: r.get::<_, i64>(10)? as u32,
            engine: r.get(11)?,
            note: r.get(12)?,
            created: r.get(13)?,
            practiced: r.get(14)?,
            streak: r.get(15)?,
            due: r.get(16)?,
        })
    })
    .map(|it| it.flatten().collect())
    .unwrap_or_default()
}

pub fn delete(db: &Db, id: i64) {
    let _ = db.conn().execute("DELETE FROM saved_lines WHERE id=?1", params![id]);
}

pub fn update_meta(db: &Db, id: i64, folder: &str, title: &str, note: &str) {
    let _ = db.conn().execute(
        "UPDATE saved_lines SET folder=?2, title=?3, note=?4 WHERE id=?1",
        params![id, folder, title, note],
    );
}

pub fn set_kind(db: &Db, id: i64, kind: Kind, side: Option<Color>) {
    let side = side.map(|c| if c == Color::White { "w" } else { "b" }).unwrap_or("");
    let _ = db.conn().execute(
        "UPDATE saved_lines SET kind=?2, side=?3 WHERE id=?1",
        params![id, kind.key(), side],
    );
}

/// Catat latihan dari titik ini; jadwal ulang berjarak 1-3-7-14-30 hari bila berhasil.
pub fn record_practice(db: &Db, id: i64, success: bool) {
    let streak: i64 = db
        .conn()
        .query_row("SELECT COALESCE(streak,0) FROM saved_lines WHERE id=?1", params![id], |r| r.get(0))
        .unwrap_or(0);
    let new_streak = if success { streak + 1 } else { 0 };
    let days = match new_streak {
        0 => 1,
        1 => 3,
        2 => 7,
        3 => 14,
        _ => 30,
    };
    let _ = db.conn().execute(
        "UPDATE saved_lines SET practiced=COALESCE(practiced,0)+1, streak=?2, due=date('now','localtime', ?3) WHERE id=?1",
        params![id, new_streak, format!("+{} days", days)],
    );
}

// ---------------------------------------------------------------------------
// Ujung variasi: penjelasan singkat posisi akhir
// ---------------------------------------------------------------------------

fn piece_words(pos: &Chess, c: Color) -> String {
    let b = pos.board();
    let mut parts = Vec::new();
    for (role, name) in [
        (Role::Queen, "Ratu"),
        (Role::Rook, "Benteng"),
        (Role::Bishop, "Gajah"),
        (Role::Knight, "Kuda"),
        (Role::Pawn, "pion"),
    ] {
        let n = (b.by_color(c) & b.by_role(role)).count();
        if n == 1 {
            parts.push(name.to_string());
        } else if n > 1 {
            parts.push(format!("{} {}", n, name));
        }
    }
    if parts.is_empty() {
        "hanya Raja".into()
    } else {
        parts.join(", ")
    }
}

/// Kalimat-kalimat singkat tentang posisi di ujung variasi.
pub fn describe_end(pos: &Chess, score: Option<Score>) -> Vec<String> {
    let mut out = Vec::new();
    let b = pos.board();
    let diff = features::material_diff(b, Color::White);
    let (w, bl) = (piece_words(pos, Color::White), piece_words(pos, Color::Black));
    if w == bl {
        out.push(format!("Materi sama: {}.", w));
    } else {
        out.push(format!("Putih: {}. Hitam: {}.", w, bl));
        if diff != 0 {
            out.push(format!(
                "{} unggul {} poin materi.",
                if diff > 0 { "Putih" } else { "Hitam" },
                diff.abs()
            ));
        } else {
            out.push("Nilai materi seimbang meski bidaknya berbeda.".into());
        }
    }
    for c in [Color::White, Color::Black] {
        let ps = features::pawn_structure(b, c);
        let mut bits = Vec::new();
        if !ps.passed.is_empty() {
            bits.push(format!("{} pion bebas", ps.passed.len()));
        }
        if !ps.doubled_files.is_empty() {
            bits.push(format!("pion ganda di {} kolom", ps.doubled_files.len()));
        }
        if !ps.isolated.is_empty() {
            bits.push(format!("{} pion terisolasi", ps.isolated.len()));
        }
        if !bits.is_empty() {
            out.push(format!("{}: {}.", features::color_name(c), bits.join(", ")));
        }
    }
    if features::has_bishop_pair(b, Color::White) != features::has_bishop_pair(b, Color::Black) {
        let who = if features::has_bishop_pair(b, Color::White) { "Putih" } else { "Hitam" };
        out.push(format!("{} memegang pasangan Gajah.", who));
    }
    let verdict = match score {
        Some(Score::Mate(m)) => format!(
            "Engine melihat mat dalam {} langkah untuk {}.",
            m.abs(),
            if m > 0 { "Putih" } else { "Hitam" }
        ),
        Some(s) => {
            let cp = s.cp();
            let side = if cp > 0 { "Putih" } else { "Hitam" };
            match cp.abs() {
                0..=30 => "Seimbang: tidak ada pihak yang punya rencana menang jelas di ujung variasi ini.".to_string(),
                31..=90 => format!("{} sedikit lebih enak, tapi belum cukup untuk menang.", side),
                91..=200 => format!("{} unggul jelas; perlu teknik untuk mengubahnya jadi kemenangan.", side),
                _ => format!("{} unggul menentukan.", side),
            }
        }
        None => String::new(),
    };
    if !verdict.is_empty() {
        out.push(verdict);
    }
    if pos.is_checkmate() {
        out.push("Posisi akhir: skakmat.".into());
    } else if pos.is_stalemate() {
        out.push("Posisi akhir: pat (remis).".into());
    } else if pos.is_insufficient_material() {
        out.push("Materi tidak cukup untuk mat (remis).".into());
    }
    out
}

// ---------------------------------------------------------------------------
// Indeks penjelajah "Koleksiku"
// ---------------------------------------------------------------------------

#[derive(Clone, Default)]
pub struct ChildStat {
    pub uci: String,
    pub san: String,
    /// Banyaknya variasi tersimpan yang melewati langkah ini
    pub count: u32,
    /// Skor (dari sudut pandang Putih) dari variasi-variasi tersebut
    pub scores: Vec<Score>,
    pub titles: Vec<String>,
}

impl ChildStat {
    /// Rata-rata evaluasi ujung (centipawn, sudut pandang Putih) — mat dibatasi ±1000.
    pub fn avg_cp(&self) -> Option<i32> {
        if self.scores.is_empty() {
            return None;
        }
        let s: i64 = self.scores.iter().map(|s| s.cp().clamp(-1000, 1000) as i64).sum();
        Some((s / self.scores.len() as i64) as i32)
    }
}

#[derive(Default)]
pub struct Index {
    pub lines: usize,
    map: HashMap<String, HashMap<String, ChildStat>>,
    /// Variasi yang dimulai (posisi utama) di sebuah posisi
    starts: HashMap<String, Vec<i64>>,
    pub by_id: HashMap<i64, SavedLine>,
}

impl Index {
    pub fn build(lines: &[SavedLine]) -> Index {
        let mut idx = Index { lines: lines.len(), ..Default::default() };
        for l in lines {
            idx.by_id.insert(l.id, l.clone());
            let mut pos = l.start();
            let all: Vec<String> = l.prefix.iter().chain(l.moves.iter()).cloned().collect();
            let root_ply = l.prefix.len();
            for (i, u) in all.iter().enumerate() {
                if i == root_ply {
                    idx.starts.entry(crate::explorer::pos_key(&pos)).or_default().push(l.id);
                }
                let Some(m) = features::uci_to_move(&pos, u) else { break };
                let st = idx
                    .map
                    .entry(crate::explorer::pos_key(&pos))
                    .or_default()
                    .entry(u.clone())
                    .or_default();
                if st.san.is_empty() {
                    st.san = San::from_move(&pos, &m).to_string();
                    st.uci = u.clone();
                }
                st.count += 1;
                if let Some(s) = l.score {
                    st.scores.push(s);
                }
                if !l.title.is_empty() && !st.titles.contains(&l.title) {
                    st.titles.push(l.title.clone());
                }
                pos.play_unchecked(&m);
            }
            if all.len() == root_ply {
                idx.starts.entry(crate::explorer::pos_key(&pos)).or_default().push(l.id);
            }
        }
        idx
    }

    pub fn children(&self, pos: &Chess) -> Vec<ChildStat> {
        let mut v: Vec<ChildStat> = self
            .map
            .get(&crate::explorer::pos_key(pos))
            .map(|m| m.values().cloned().collect())
            .unwrap_or_default();
        v.sort_by(|a, b| b.count.cmp(&a.count).then(a.san.cmp(&b.san)));
        v
    }

    pub fn starting_here(&self, pos: &Chess) -> Vec<i64> {
        self.starts.get(&crate::explorer::pos_key(pos)).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(db: &Db) -> i64 {
        let start = Chess::default();
        let prefix: Vec<String> = ["e2e4", "e7e5", "g1f3", "b8c6", "f1b5"].iter().map(|s| s.to_string()).collect();
        let moves: Vec<String> = ["a7a6", "b5a4", "g8f6"].iter().map(|s| s.to_string()).collect();
        let l = SavedLine {
            id: 0,
            folder: default_folder(&start, &prefix),
            title: "Morphy".into(),
            start_fen: features::fen_of(&start),
            prefix,
            moves,
            kind: Kind::Line,
            side: None,
            score: Some(Score::Cp(25)),
            depth: 30,
            engine: "Stockfish".into(),
            note: String::new(),
            created: String::new(),
            practiced: 0,
            streak: 0,
            due: String::new(),
        };
        save(db, &l).unwrap()
    }

    #[test]
    fn save_list_index_and_practice() {
        let db = Db::open_in_memory().unwrap();
        let id = sample(&db);
        let all = list(&db);
        assert_eq!(all.len(), 1);
        let l = &all[0];
        assert_eq!(l.folder, "Ruy Lopez");
        assert_eq!(l.moves.len(), 3);
        assert_eq!(l.score, Some(Score::Cp(25)));
        assert!(l.is_due());
        // Indeks: di posisi awal ada langkah e4 dari variasi ini; di posisi utama ada a6
        let idx = Index::build(&all);
        assert_eq!(idx.children(&Chess::default())[0].san, "e4");
        let root = l.root();
        assert_eq!(idx.children(&root)[0].san, "a6");
        assert_eq!(idx.starting_here(&root), vec![id]);
        // Ujung variasi bisa dijelaskan
        let d = describe_end(&l.end(), l.score);
        assert!(d.iter().any(|s| s.contains("seimbang") || s.contains("Seimbang")));
        // Latihan berhasil → jadwal mundur, tidak jatuh tempo hari ini
        record_practice(&db, id, true);
        let l2 = &list(&db)[0];
        assert_eq!(l2.practiced, 1);
        assert_eq!(l2.streak, 1);
        assert!(!l2.is_due());
        delete(&db, id);
        assert!(list(&db).is_empty());
    }
}
