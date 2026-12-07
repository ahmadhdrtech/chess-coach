//! Penyimpanan SQLite: partai, langkah yang salah, jadwal drill, dan statistik.

use rusqlite::{params, Connection};

use crate::analysis::{Category, GameAnalysis, MoveClass, MoveRecord, Situation};
use crate::features::Phase;

pub struct Db {
    conn: Connection,
}

#[derive(Clone, Debug)]
pub struct MistakeRow {
    pub id: i64,
    pub game_id: i64,
    pub ply: i64,
    pub move_number: i64,
    pub white: bool,
    pub san: String,
    pub best_san: String,
    pub best_uci: String,
    pub best_line: String,
    pub fen: String,
    pub loss: f64,
    pub class: MoveClass,
    pub category: Category,
    pub phase: Phase,
    pub situation: Situation,
    pub explanation: String,
    pub opponent: String,
    pub date: String,
    pub wp_before: f64,
}

#[derive(Clone, Debug, Default)]
pub struct CountRow {
    pub key: String,
    pub count: i64,
    pub avg_loss: f64,
}

#[derive(Clone, Debug, Default)]
pub struct GameRow {
    pub id: i64,
    pub date: String,
    pub white: String,
    pub black: String,
    pub result: String,
    pub user_white: Option<bool>,
    pub accuracy: f64,
    pub blunders: i64,
    pub mistakes: i64,
    pub inaccuracies: i64,
    pub moves: i64,
    pub analysed_at: String,
    pub reviewed: bool,
    pub opening: String,
    pub eco: String,
    pub time_control: String,
    pub source: String,
    pub ply_count: i64,
}

/// Data untuk mengarsipkan partai (belum direview).
#[derive(Clone, Debug, Default)]
pub struct ArchiveInput {
    pub info: crate::analysis::GameInfo,
    pub pgn: String,
    pub start_fen: String,
    pub user_white: Option<bool>,
    pub opening: String,
    pub eco: String,
    pub time_control: String,
    pub source_url: String,
    pub ply_count: i64,
}

fn fnv64(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

#[derive(Clone, Debug, Default)]
pub struct Summary {
    pub games: i64,
    pub user_moves: i64,
    pub errors: i64,
    pub blunders: i64,
    pub mistakes: i64,
    pub inaccuracies: i64,
    pub avg_accuracy: f64,
    pub time_pressure_errors: i64,
}

#[derive(Clone, Debug, Default)]
pub struct Filter {
    /// Hanya N partai terakhir (0 = semua)
    pub last_games: i64,
    /// Hanya kesalahan (mistake+blunder), tanpa inaccuracy
    pub serious_only: bool,
}

impl Db {
    /// Akses koneksi untuk modul lain yang punya tabel sendiri (koleksi, xp, …).
    pub fn conn(&self) -> &Connection {
        &self.conn
    }

    pub fn open(path: &std::path::Path) -> Result<Db, String> {
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let conn = Connection::open(path).map_err(|e| e.to_string())?;
        let db = Db { conn };
        db.init()?;
        Ok(db)
    }

    pub fn open_in_memory() -> Result<Db, String> {
        let conn = Connection::open_in_memory().map_err(|e| e.to_string())?;
        let db = Db { conn };
        db.init()?;
        Ok(db)
    }

    fn init(&self) -> Result<(), String> {
        self.conn
            .execute_batch(
                "
            PRAGMA journal_mode=WAL;
            CREATE TABLE IF NOT EXISTS games (
                id INTEGER PRIMARY KEY,
                date TEXT, white TEXT, black TEXT, result TEXT, event TEXT, source TEXT,
                user_white INTEGER, accuracy REAL, acc_white REAL, acc_black REAL,
                pgn TEXT, start_fen TEXT, analysis_json TEXT, analysed_at TEXT DEFAULT (datetime('now','localtime'))
            );
            CREATE TABLE IF NOT EXISTS moves (
                id INTEGER PRIMARY KEY,
                game_id INTEGER REFERENCES games(id) ON DELETE CASCADE,
                ply INTEGER, move_number INTEGER, white INTEGER, is_user INTEGER,
                san TEXT, uci TEXT, best_san TEXT, best_uci TEXT, best_line TEXT, reply_line TEXT,
                fen TEXT, wp_before REAL, wp_after REAL, loss REAL, accuracy REAL,
                class TEXT, category TEXT, phase TEXT, situation TEXT, piece TEXT,
                time_pressure INTEGER, explanation TEXT
            );
            CREATE INDEX IF NOT EXISTS idx_moves_game ON moves(game_id);
            CREATE INDEX IF NOT EXISTS idx_moves_user ON moves(is_user, class);
            CREATE TABLE IF NOT EXISTS drills (
                move_id INTEGER PRIMARY KEY REFERENCES moves(id) ON DELETE CASCADE,
                attempts INTEGER DEFAULT 0, successes INTEGER DEFAULT 0,
                streak INTEGER DEFAULT 0,
                due TEXT DEFAULT (date('now','localtime'))
            );
            ",
            )
            .map_err(|e| e.to_string())?;
        // Migrasi kolom arsip (versi lama hanya menyimpan partai yang sudah dianalisis)
        let existing: Vec<String> = {
            let mut st = self
                .conn
                .prepare("PRAGMA table_info(games)")
                .map_err(|e| e.to_string())?;
            let v = st
                .query_map([], |r| r.get::<_, String>(1))
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            v
        };
        for (col, ty) in [
            ("reviewed", "INTEGER DEFAULT 1"),
            ("opening", "TEXT"),
            ("eco", "TEXT"),
            ("time_control", "TEXT"),
            ("source_url", "TEXT"),
            ("pgn_hash", "TEXT"),
            ("ply_count", "INTEGER"),
        ] {
            if !existing.iter().any(|c| c == col) {
                self.conn
                    .execute(&format!("ALTER TABLE games ADD COLUMN {} {}", col, ty), [])
                    .map_err(|e| e.to_string())?;
            }
        }
        let _ = self.conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_games_hash ON games(pgn_hash)",
            [],
        );
        // Kolom motif di tabel moves
        let mcols: Vec<String> = {
            let mut st = self
                .conn
                .prepare("PRAGMA table_info(moves)")
                .map_err(|e| e.to_string())?;
            let v = st
                .query_map([], |r| r.get::<_, String>(1))
                .map_err(|e| e.to_string())?
                .flatten()
                .collect();
            v
        };
        if !mcols.iter().any(|c| c == "motif") {
            self.conn
                .execute("ALTER TABLE moves ADD COLUMN motif TEXT DEFAULT ''", [])
                .map_err(|e| e.to_string())?;
        }
        // Progres belajar: pelajaran selesai, kuis pembukaan, fokus belajar
        self.conn
            .execute_batch(
                "CREATE TABLE IF NOT EXISTS lesson_done (lesson TEXT PRIMARY KEY, done_at TEXT DEFAULT (date('now','localtime')));
                 CREATE TABLE IF NOT EXISTS opening_quiz (id INTEGER PRIMARY KEY, opening TEXT, correct INTEGER, total INTEGER, at TEXT DEFAULT (date('now','localtime')));
                 CREATE TABLE IF NOT EXISTS drill_log (id INTEGER PRIMARY KEY, move_id INTEGER, success INTEGER, at TEXT DEFAULT (date('now','localtime')));
                 CREATE TABLE IF NOT EXISTS focus (key TEXT PRIMARY KEY, note TEXT, added TEXT DEFAULT (date('now','localtime')));",
            )
            .map_err(|e| e.to_string())?;
        crate::koleksi::init(self);
        crate::xp::init(self);
        Ok(())
    }

    /// Simpan partai ke arsip (tanpa review). Mengembalikan (id, baru?). Duplikat dideteksi
    /// dari pemain + tanggal + langkah.
    pub fn archive_game(
        &mut self,
        a: &ArchiveInput,
        sans_key: &str,
    ) -> Result<(i64, bool), String> {
        let hash = fnv64(&format!(
            "{}|{}|{}|{}",
            a.info.white, a.info.black, a.info.date, sans_key
        ));
        if let Ok(id) = self.conn.query_row(
            "SELECT id FROM games WHERE pgn_hash=?1",
            params![hash],
            |r| r.get::<_, i64>(0),
        ) {
            return Ok((id, false));
        }
        self.conn
            .execute(
                "INSERT INTO games (date, white, black, result, event, source, user_white, pgn, start_fen, reviewed,
                    opening, eco, time_control, source_url, pgn_hash, ply_count, analysed_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,0,?10,?11,?12,?13,?14,?15, NULL)",
                params![
                    a.info.date, a.info.white, a.info.black, a.info.result, a.info.event, a.info.source,
                    a.user_white.map(|b| b as i64), a.pgn, a.start_fen, a.opening, a.eco, a.time_control,
                    a.source_url, hash, a.ply_count
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok((self.conn.last_insert_rowid(), true))
    }

    /// Simpan hasil review ke partai yang sudah diarsipkan (menggantikan review lama).
    pub fn save_review(&mut self, game_id: i64, g: &GameAnalysis) -> Result<(), String> {
        let tx = self.conn.transaction().map_err(|e| e.to_string())?;
        let user_white = g.user_color.map(|c| c == shakmaty::Color::White);
        let acc = match user_white {
            Some(true) => g.accuracy_white,
            Some(false) => g.accuracy_black,
            None => (g.accuracy_white + g.accuracy_black) / 2.0,
        };
        tx.execute(
            "DELETE FROM drills WHERE move_id IN (SELECT id FROM moves WHERE game_id=?1)",
            params![game_id],
        )
        .map_err(|e| e.to_string())?;
        tx.execute("DELETE FROM moves WHERE game_id=?1", params![game_id])
            .map_err(|e| e.to_string())?;
        tx.execute(
            "UPDATE games SET reviewed=1, user_white=?2, accuracy=?3, acc_white=?4, acc_black=?5, analysis_json=?6,
                analysed_at=datetime('now','localtime') WHERE id=?1",
            params![
                game_id,
                user_white.map(|b| b as i64),
                acc,
                g.accuracy_white,
                g.accuracy_black,
                serde_json::to_string(&g.to_stored()).unwrap_or_default()
            ],
        )
        .map_err(|e| e.to_string())?;
        for m in &g.moves {
            let is_user = match user_white {
                Some(w) => w == m.white,
                None => true,
            };
            insert_move(&tx, game_id, m, is_user)?;
            let mid = tx.last_insert_rowid();
            if is_user && m.class.is_serious() {
                tx.execute(
                    "INSERT OR IGNORE INTO drills (move_id) VALUES (?1)",
                    params![mid],
                )
                .map_err(|e| e.to_string())?;
            }
        }
        tx.commit().map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Ambil input partai (PGN) dari arsip.
    pub fn game_input(&self, id: i64) -> Option<(crate::analysis::GameInput, Option<bool>)> {
        let (pgn, uw): (String, Option<bool>) = self
            .conn
            .query_row(
                "SELECT pgn, user_white FROM games WHERE id=?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        r.get::<_, Option<i64>>(1)?.map(|v| v != 0),
                    ))
                },
            )
            .ok()?;
        let g = crate::analysis::parse_pgn(&pgn).into_iter().next()?;
        Some((g, uw))
    }

    pub fn set_user_white(&self, id: i64, w: Option<bool>) {
        let _ = self.conn.execute(
            "UPDATE games SET user_white=?2 WHERE id=?1",
            params![id, w.map(|b| b as i64)],
        );
    }

    pub fn unreviewed_ids(&self) -> Vec<i64> {
        let mut st = match self
            .conn
            .prepare("SELECT id FROM games WHERE reviewed=0 ORDER BY id")
        {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        st.query_map([], |r| r.get(0))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    /// Simpan hasil analisis. Hanya langkah pemain (user_color) yang dihitung statistiknya;
    /// bila user_color None, kedua sisi dianggap milik pemain.
    /// Arsipkan sekaligus simpan review (dipakai CLI dan impor+review sekaligus).
    pub fn save_game(&mut self, g: &GameAnalysis) -> Result<i64, String> {
        let sans: Vec<String> = g.moves.iter().map(|m| m.san.clone()).collect();
        let a = ArchiveInput {
            info: g.info.clone(),
            pgn: g.pgn.clone(),
            start_fen: g.start_fen.clone(),
            user_white: g.user_color.map(|c| c == shakmaty::Color::White),
            ply_count: g.moves.len() as i64,
            ..Default::default()
        };
        let (id, _) = self.archive_game(&a, &sans.join(" "))?;
        self.save_review(id, g)?;
        Ok(id)
    }

    fn game_scope(f: &Filter) -> String {
        if f.last_games > 0 {
            format!(
                " AND m.game_id IN (SELECT id FROM games ORDER BY id DESC LIMIT {})",
                f.last_games
            )
        } else {
            String::new()
        }
    }

    fn class_scope(f: &Filter) -> &'static str {
        if f.serious_only {
            " AND m.class IN ('mistake','miss','blunder')"
        } else {
            " AND m.class IN ('inaccuracy','mistake','miss','blunder')"
        }
    }

    pub fn summary(&self, f: &Filter) -> Summary {
        let scope = Self::game_scope(f);
        let q = format!(
            "SELECT COUNT(DISTINCT m.game_id), COUNT(*),
                SUM(m.class IN ('inaccuracy','mistake','miss','blunder')),
                SUM(m.class='blunder'), SUM(m.class IN ('mistake','miss')), SUM(m.class='inaccuracy'),
                AVG(m.accuracy),
                SUM(m.time_pressure AND m.class IN ('mistake','miss','blunder'))
             FROM moves m WHERE m.is_user=1{}",
            scope
        );
        self.conn
            .query_row(&q, [], |r| {
                Ok(Summary {
                    games: r.get(0).unwrap_or(0),
                    user_moves: r.get(1).unwrap_or(0),
                    errors: r.get::<_, Option<i64>>(2)?.unwrap_or(0),
                    blunders: r.get::<_, Option<i64>>(3)?.unwrap_or(0),
                    mistakes: r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                    inaccuracies: r.get::<_, Option<i64>>(5)?.unwrap_or(0),
                    avg_accuracy: r.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
                    time_pressure_errors: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                })
            })
            .unwrap_or_default()
    }

    /// Hitung kesalahan per kolom (category/phase/situation/piece).
    pub fn counts_by(&self, column: &str, f: &Filter) -> Vec<CountRow> {
        let col = match column {
            "category" | "phase" | "situation" | "piece" | "class" | "motif" => column,
            _ => "category",
        };
        let q = format!(
            "SELECT m.{col}, COUNT(*), AVG(m.loss) FROM moves m
             WHERE m.is_user=1{}{} GROUP BY m.{col} ORDER BY COUNT(*) DESC",
            Self::class_scope(f),
            Self::game_scope(f)
        );
        let mut stmt = match self.conn.prepare(&q) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |r| {
            Ok(CountRow {
                key: r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                count: r.get(1)?,
                avg_loss: r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
            })
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    /// Tabel silang kategori × fase (untuk melihat "di fase mana kategori X sering terjadi").
    pub fn category_by_phase(&self, f: &Filter) -> Vec<(String, String, i64)> {
        let q = format!(
            "SELECT m.category, m.phase, COUNT(*) FROM moves m
             WHERE m.is_user=1{}{} GROUP BY m.category, m.phase",
            Self::class_scope(f),
            Self::game_scope(f)
        );
        let mut stmt = match self.conn.prepare(&q) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    /// Lengkapi metadata partai lama (dari versi sebelumnya) yang belum punya pembukaan/jumlah ply.
    pub fn update_meta(
        &self,
        id: i64,
        opening: &str,
        eco: &str,
        time_control: &str,
        ply_count: i64,
    ) {
        let _ = self.conn.execute(
            "UPDATE games SET opening=?2, eco=?3, time_control=?4, ply_count=?5 WHERE id=?1",
            params![id, opening, eco, time_control, ply_count],
        );
    }

    // ------------------------------------------------------------------
    // Progres & rencana belajar
    // ------------------------------------------------------------------

    /// (total, dikuasai streak≥3, sedang dipelajari streak 1–2, belum pernah benar)
    pub fn drill_mastery(&self) -> (i64, i64, i64, i64) {
        let q = |sql: &str| -> i64 { self.conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
        (
            q("SELECT COUNT(*) FROM drills"),
            q("SELECT COUNT(*) FROM drills WHERE streak>=3"),
            q("SELECT COUNT(*) FROM drills WHERE streak BETWEEN 1 AND 2"),
            q("SELECT COUNT(*) FROM drills WHERE streak=0"),
        )
    }

    /// Aktivitas drill per hari: (tanggal, percobaan, berhasil), `days` hari terakhir.
    pub fn drill_activity(&self, days: i64) -> Vec<(String, i64, i64)> {
        let mut st = match self.conn.prepare(
            "SELECT at, COUNT(*), SUM(success) FROM drill_log WHERE at >= date('now','localtime', ?1) GROUP BY at ORDER BY at",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        st.query_map(params![format!("-{} days", days)], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, i64>(2)?,
            ))
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    /// Aktivitas hari ini: (drill, partai diarsipkan/dimainkan, pelajaran selesai)
    pub fn today_activity(&self) -> (i64, i64, i64) {
        let q = |sql: &str| -> i64 { self.conn.query_row(sql, [], |r| r.get(0)).unwrap_or(0) };
        (
            q("SELECT COUNT(*) FROM drill_log WHERE at = date('now','localtime')"),
            q("SELECT COUNT(*) FROM games WHERE replace(date,'.','-') = date('now','localtime')"),
            q("SELECT COUNT(*) FROM lesson_done WHERE done_at = date('now','localtime')"),
        )
    }

    /// Ringkasan per minggu: (minggu 'YYYY-Www', partai direview, rata-rata akurasi, kesalahan serius per partai)
    pub fn weekly(&self, weeks: i64) -> Vec<(String, i64, f64, f64)> {
        let sql = format!(
            "SELECT strftime('%Y-W%W', d) wk, COUNT(*), AVG(g.accuracy),
                    AVG((SELECT COUNT(*) FROM moves m WHERE m.game_id=g.id AND m.is_user=1 AND m.class IN ('mistake','blunder','miss')))
             FROM (SELECT *, replace(date,'.','-') d FROM games WHERE reviewed=1 AND date(replace(date,'.','-')) IS NOT NULL) g
             WHERE d >= date('now','localtime','-{} days')
             GROUP BY wk ORDER BY wk",
            weeks * 7
        );
        let mut st = match self.conn.prepare(&sql) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        st.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
                r.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
            ))
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    /// Kesalahan per partai untuk tiap kategori: (kategori, rata-rata N partai terbaru, rata-rata N sebelumnya)
    pub fn category_change(&self, n: i64) -> (i64, i64, Vec<(String, f64, f64)>) {
        let ids: Vec<i64> = {
            let mut st = match self.conn.prepare("SELECT id FROM games WHERE reviewed=1 ORDER BY replace(date,'.','-') DESC, id DESC LIMIT ?1") {
                Ok(s) => s,
                Err(_) => return (0, 0, vec![]),
            };
            st.query_map(params![n * 2], |r| r.get(0))
                .map(|it| it.flatten().collect())
                .unwrap_or_default()
        };
        let (recent, prev): (Vec<i64>, Vec<i64>) = (
            ids.iter().take(n as usize).copied().collect(),
            ids.iter().skip(n as usize).copied().collect(),
        );
        let count = |set: &[i64]| -> std::collections::HashMap<String, i64> {
            let mut m = std::collections::HashMap::new();
            if set.is_empty() {
                return m;
            }
            let list = set
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>()
                .join(",");
            let sql = format!(
                "SELECT category, COUNT(*) FROM moves WHERE is_user=1 AND category IS NOT NULL AND class IN ('mistake','blunder','miss','inaccuracy') AND game_id IN ({}) GROUP BY category",
                list
            );
            if let Ok(mut st) = self.conn.prepare(&sql) {
                if let Ok(it) =
                    st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))
                {
                    for (k, v) in it.flatten() {
                        m.insert(k, v);
                    }
                }
            }
            m
        };
        let (a, b) = (count(&recent), count(&prev));
        let mut keys: Vec<String> = a.keys().chain(b.keys()).cloned().collect();
        keys.sort();
        keys.dedup();
        let nr = recent.len().max(1) as f64;
        let np = prev.len().max(1) as f64;
        let rows = keys
            .into_iter()
            .map(|k| {
                let x = *a.get(&k).unwrap_or(&0) as f64 / nr;
                let y = *b.get(&k).unwrap_or(&0) as f64 / np;
                (k, x, y)
            })
            .collect();
        (recent.len() as i64, prev.len() as i64, rows)
    }

    /// Statistik pembukaan milikmu: (nama keluarga, partai, menang, seri, kalah, rata-rata akurasi)
    pub fn opening_stats(&self) -> Vec<(String, i64, i64, i64, i64, f64)> {
        let mut st = match self.conn.prepare("SELECT opening, result, user_white, accuracy, reviewed FROM games WHERE opening IS NOT NULL AND opening <> ''") {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        let rows: Vec<(String, String, Option<i64>, Option<f64>, i64)> = st
            .query_map([], |r| {
                Ok((
                    r.get(0)?,
                    r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    r.get(2)?,
                    r.get(3)?,
                    r.get::<_, Option<i64>>(4)?.unwrap_or(0),
                ))
            })
            .map(|it| it.flatten().collect())
            .unwrap_or_default();
        let mut map: std::collections::BTreeMap<String, (i64, i64, i64, i64, f64, i64)> =
            Default::default();
        for (op, res, uw, acc, rev) in rows {
            let fam = op.split(':').next().unwrap_or(&op).trim().to_string();
            let e = map.entry(fam).or_default();
            e.0 += 1;
            match (res.as_str(), uw) {
                ("1-0", Some(1)) | ("0-1", Some(0)) => e.1 += 1,
                ("1/2-1/2", _) => e.2 += 1,
                ("1-0", Some(0)) | ("0-1", Some(1)) => e.3 += 1,
                _ => {}
            }
            if rev == 1 {
                if let Some(a) = acc {
                    e.4 += a;
                    e.5 += 1;
                }
            }
        }
        let mut v: Vec<_> = map
            .into_iter()
            .map(|(k, (n, w, d, l, acc, nr))| {
                (k, n, w, d, l, if nr > 0 { acc / nr as f64 } else { 0.0 })
            })
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1));
        v
    }

    pub fn mark_lesson(&self, key: &str) {
        let _ = self.conn.execute(
            "INSERT OR IGNORE INTO lesson_done (lesson) VALUES (?1)",
            params![key],
        );
    }

    pub fn lessons_done(&self) -> Vec<String> {
        let mut st = match self.conn.prepare("SELECT lesson FROM lesson_done") {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        st.query_map([], |r| r.get(0))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    pub fn record_quiz(&self, opening: &str, correct: u32, total: u32) {
        let _ = self.conn.execute(
            "INSERT INTO opening_quiz (opening, correct, total) VALUES (?1,?2,?3)",
            params![opening, correct, total],
        );
    }

    /// (pembukaan, jumlah kuis, skor terbaik %)
    pub fn quiz_summary(&self) -> Vec<(String, i64, f64)> {
        let mut st = match self.conn.prepare("SELECT opening, COUNT(*), MAX(100.0*correct/MAX(total,1)) FROM opening_quiz GROUP BY opening ORDER BY MAX(at) DESC") {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        st.query_map([], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
            ))
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    pub fn set_focus(&self, key: &str, note: &str) {
        let _ = self.conn.execute(
            "INSERT OR REPLACE INTO focus (key, note) VALUES (?1, ?2)",
            params![key, note],
        );
    }

    pub fn remove_focus(&self, key: &str) {
        let _ = self
            .conn
            .execute("DELETE FROM focus WHERE key=?1", params![key]);
    }

    pub fn focus_list(&self) -> Vec<(String, String)> {
        let mut st = match self
            .conn
            .prepare("SELECT key, COALESCE(note,'') FROM focus ORDER BY added")
        {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    pub fn games(&self, limit: i64) -> Vec<GameRow> {
        let q = "SELECT g.id, g.date, g.white, g.black, g.result, g.user_white, g.accuracy,
                    SUM(m.is_user AND m.class='blunder'), SUM(m.is_user AND m.class IN ('mistake','miss')),
                    SUM(m.is_user AND m.class='inaccuracy'), COUNT(m.id), g.analysed_at,
                    COALESCE(g.reviewed,1), g.opening, g.eco, g.time_control, g.source, g.ply_count
                 FROM games g LEFT JOIN moves m ON m.game_id=g.id
                 GROUP BY g.id ORDER BY g.id DESC LIMIT ?1";
        let mut stmt = match self.conn.prepare(q) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map(params![limit], |r| {
            Ok(GameRow {
                id: r.get(0)?,
                date: r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                white: r.get::<_, Option<String>>(2)?.unwrap_or_default(),
                black: r.get::<_, Option<String>>(3)?.unwrap_or_default(),
                result: r.get::<_, Option<String>>(4)?.unwrap_or_default(),
                user_white: r.get::<_, Option<i64>>(5)?.map(|v| v != 0),
                accuracy: r.get::<_, Option<f64>>(6)?.unwrap_or(0.0),
                blunders: r.get::<_, Option<i64>>(7)?.unwrap_or(0),
                mistakes: r.get::<_, Option<i64>>(8)?.unwrap_or(0),
                inaccuracies: r.get::<_, Option<i64>>(9)?.unwrap_or(0),
                moves: r.get::<_, Option<i64>>(10)?.unwrap_or(0),
                analysed_at: r.get::<_, Option<String>>(11)?.unwrap_or_default(),
                reviewed: r.get::<_, i64>(12)? != 0,
                opening: r.get::<_, Option<String>>(13)?.unwrap_or_default(),
                eco: r.get::<_, Option<String>>(14)?.unwrap_or_default(),
                time_control: r.get::<_, Option<String>>(15)?.unwrap_or_default(),
                source: r.get::<_, Option<String>>(16)?.unwrap_or_default(),
                ply_count: r.get::<_, Option<i64>>(17)?.unwrap_or(0),
            })
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    pub fn delete_game(&self, id: i64) -> Result<(), String> {
        self.conn
            .execute(
                "DELETE FROM drills WHERE move_id IN (SELECT id FROM moves WHERE game_id=?1)",
                params![id],
            )
            .map_err(|e| e.to_string())?;
        self.conn
            .execute("DELETE FROM moves WHERE game_id=?1", params![id])
            .map_err(|e| e.to_string())?;
        self.conn
            .execute("DELETE FROM games WHERE id=?1", params![id])
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn load_analysis(&self, id: i64) -> Option<GameAnalysis> {
        let (json, pgn): (String, String) = self
            .conn
            .query_row(
                "SELECT analysis_json, pgn FROM games WHERE id=?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    ))
                },
            )
            .ok()?;
        let stored: crate::analysis::StoredAnalysis = serde_json::from_str(&json).ok()?;
        Some(GameAnalysis::from_stored(stored, pgn))
    }

    #[allow(dead_code)]
    /// Semua PGN di arsip beserta warna pengguna (untuk explorer lokal).
    pub fn all_pgns(&self) -> Vec<(String, Option<bool>)> {
        let mut stmt = match self
            .conn
            .prepare("SELECT pgn, user_white FROM games WHERE pgn IS NOT NULL AND pgn != ''")
        {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<i64>>(1)?.map(|v| v != 0),
            ))
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    /// Partai yang sudah direview dengan versi lama (variasi engine belum tersimpan).
    pub fn outdated_review_ids(&self) -> Vec<i64> {
        let mut stmt = match self.conn.prepare(
            "SELECT id FROM games WHERE COALESCE(reviewed,1)=1 AND pgn IS NOT NULL AND pgn != ''
               AND (analysis_json IS NULL OR analysis_json NOT LIKE '%\"best_pv\":[\"%') ORDER BY id DESC",
        ) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |r| r.get::<_, i64>(0))
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    /// Jumlah partai di arsip.
    pub fn game_count(&self) -> usize {
        self.conn
            .query_row("SELECT COUNT(*) FROM games", [], |r| r.get::<_, i64>(0))
            .unwrap_or(0) as usize
    }

    pub fn game_pgn(&self, id: i64) -> Option<(String, Option<bool>)> {
        self.conn
            .query_row(
                "SELECT pgn, user_white FROM games WHERE id=?1",
                params![id],
                |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?.unwrap_or_default(),
                        r.get::<_, Option<i64>>(1)?.map(|v| v != 0),
                    ))
                },
            )
            .ok()
    }

    fn mistake_select() -> &'static str {
        "SELECT m.id, m.game_id, m.ply, m.move_number, m.white, m.san, m.best_san, m.best_uci,
                m.best_line, m.fen, m.loss, m.class, m.category, m.phase, m.situation, m.explanation,
                CASE WHEN g.user_white=1 THEN g.black WHEN g.user_white=0 THEN g.white ELSE '' END,
                g.date, m.wp_before
         FROM moves m JOIN games g ON g.id=m.game_id"
    }

    fn map_mistake(r: &rusqlite::Row) -> rusqlite::Result<MistakeRow> {
        Ok(MistakeRow {
            id: r.get(0)?,
            game_id: r.get(1)?,
            ply: r.get(2)?,
            move_number: r.get(3)?,
            white: r.get::<_, i64>(4)? != 0,
            san: r.get(5)?,
            best_san: r.get(6)?,
            best_uci: r.get(7)?,
            best_line: r.get(8)?,
            fen: r.get(9)?,
            loss: r.get(10)?,
            class: MoveClass::from_key(&r.get::<_, String>(11)?),
            category: Category::from_key(&r.get::<_, Option<String>>(12)?.unwrap_or_default()),
            phase: Phase::from_key(&r.get::<_, String>(13)?),
            situation: Situation::from_key(&r.get::<_, String>(14)?),
            explanation: r.get::<_, Option<String>>(15)?.unwrap_or_default(),
            opponent: r.get::<_, Option<String>>(16)?.unwrap_or_default(),
            date: r.get::<_, Option<String>>(17)?.unwrap_or_default(),
            wp_before: r.get::<_, Option<f64>>(18)?.unwrap_or(50.0),
        })
    }

    /// Daftar kesalahan, opsional difilter kategori.
    pub fn mistakes(&self, category: Option<Category>, f: &Filter, limit: i64) -> Vec<MistakeRow> {
        let cat = category
            .map(|c| format!(" AND m.category='{}'", c.key()))
            .unwrap_or_default();
        let q = format!(
            "{} WHERE m.is_user=1{}{}{} ORDER BY m.loss DESC LIMIT {}",
            Self::mistake_select(),
            Self::class_scope(f),
            Self::game_scope(f),
            cat,
            limit
        );
        let mut stmt = match self.conn.prepare(&q) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], Self::map_mistake)
            .map(|it| it.flatten().collect())
            .unwrap_or_default()
    }

    /// Ambil satu langkah (untuk "Coba lagi" dari layar review).
    pub fn move_at(&self, game_id: i64, ply: usize) -> Option<MistakeRow> {
        let q = format!("{} WHERE m.game_id=?1 AND m.ply=?2", Self::mistake_select());
        self.conn
            .query_row(&q, params![game_id, ply as i64], Self::map_mistake)
            .ok()
    }

    /// Posisi drill yang jatuh tempo (spaced repetition).
    pub fn due_drills(
        &self,
        category: Option<Category>,
        limit: i64,
    ) -> Vec<(MistakeRow, i64, i64, i64)> {
        let cat = category
            .map(|c| format!(" AND m.category='{}'", c.key()))
            .unwrap_or_default();
        // Kolom 0..18 sama dengan mistake_select(), ditambah 19..21 dari tabel drills.
        let select = Self::mistake_select().replacen(
            "m.wp_before\n",
            "m.wp_before, d.attempts, d.successes, d.streak\n",
            1,
        );
        let q = format!(
            "{} JOIN drills d ON d.move_id=m.id
             WHERE d.due <= date('now','localtime'){} ORDER BY d.due, m.loss DESC LIMIT {}",
            select, cat, limit
        );
        let mut stmt = match self.conn.prepare(&q) {
            Ok(s) => s,
            Err(_) => return vec![],
        };
        stmt.query_map([], |r| {
            let m = Self::map_mistake(r)?;
            Ok((m, r.get(19)?, r.get(20)?, r.get(21)?))
        })
        .map(|it| it.flatten().collect())
        .unwrap_or_default()
    }

    pub fn drill_counts(&self) -> (i64, i64) {
        let total = self
            .conn
            .query_row("SELECT COUNT(*) FROM drills", [], |r| r.get(0))
            .unwrap_or(0);
        let due = self
            .conn
            .query_row(
                "SELECT COUNT(*) FROM drills WHERE due <= date('now','localtime')",
                [],
                |r| r.get(0),
            )
            .unwrap_or(0);
        (total, due)
    }

    /// Catat hasil drill. Benar -> interval diperpanjang (1,3,7,14,30 hari); salah -> besok lagi.
    pub fn record_drill(&self, move_id: i64, success: bool) -> Result<(), String> {
        let _ = self.conn.execute(
            "INSERT INTO drill_log (move_id, success) VALUES (?1, ?2)",
            params![move_id, success as i64],
        );
        let streak: i64 = self
            .conn
            .query_row(
                "SELECT streak FROM drills WHERE move_id=?1",
                params![move_id],
                |r| r.get(0),
            )
            .unwrap_or(0);
        let new_streak = if success { streak + 1 } else { 0 };
        let days = match new_streak {
            0 => 1,
            1 => 3,
            2 => 7,
            3 => 14,
            _ => 30,
        };
        self.conn
            .execute(
                "UPDATE drills SET attempts=attempts+1, successes=successes+?2, streak=?3,
                    due=date('now','localtime', ?4) WHERE move_id=?1",
                params![
                    move_id,
                    success as i64,
                    new_streak,
                    format!("+{} days", days)
                ],
            )
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    /// Tren per partai (urutan kronologis): akurasi & jumlah kesalahan serius.
    pub fn trend(&self, limit: i64) -> Vec<(i64, f64, i64)> {
        let mut games: Vec<GameRow> = self
            .games(limit * 3)
            .into_iter()
            .filter(|g| g.reviewed)
            .take(limit as usize)
            .collect();
        games.reverse();
        games
            .into_iter()
            .map(|g| (g.id, g.accuracy, g.blunders + g.mistakes))
            .collect()
    }
}

fn insert_move(
    tx: &rusqlite::Transaction,
    gid: i64,
    m: &MoveRecord,
    is_user: bool,
) -> Result<(), String> {
    tx.execute(
        "INSERT INTO moves (game_id, ply, move_number, white, is_user, san, uci, best_san, best_uci, best_line,
            reply_line, fen, wp_before, wp_after, loss, accuracy, class, category, phase, situation, piece,
            time_pressure, explanation, motif)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,?18,?19,?20,?21,?22,?23,?24)",
        params![
            gid,
            m.ply as i64,
            m.move_number as i64,
            m.white as i64,
            is_user as i64,
            m.san,
            m.uci,
            m.best_san,
            m.best_uci,
            m.best_line,
            m.reply_line,
            m.fen_before,
            m.wp_before,
            m.wp_after,
            m.loss,
            m.accuracy,
            m.class.key(),
            m.category.map(|c| c.key()),
            m.phase.key(),
            m.situation.key(),
            m.piece,
            m.time_pressure as i64,
            m.explanation,
            m.motif
        ],
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
