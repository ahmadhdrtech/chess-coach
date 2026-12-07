//! XP & kemajuan Bidu — hanya dari BUKTI BELAJAR, bukan dari sekadar bermain.
//!
//! Sumber XP (lihat `Reason`):
//! - langkah pelajaran benar tanpa bantuan (10), benar setelah salah = memperbaiki (6), dengan
//!   jawaban dibuka (0 — tetap boleh lanjut, tanpa hadiah);
//! - pelajaran tuntas (20, sekali per pelajaran);
//! - drill kesalahan sendiri benar tanpa bantuan (12);
//! - partai direview (15, sekali per partai) — main tanpa review tidak memberi XP;
//! - titik latihan dimainkan tanpa kalah (15, sekali per titik per hari);
//! - variasi tersimpan diberi catatan sendiri (5, sekali per variasi).
//!
//! Target harian 60 XP; streak = hari berturut-turut target tercapai.
//! Bidu maju satu petak di papan (baris 2 → 8) di ambang XP tertentu, lalu promosi.

use rusqlite::params;

use crate::db::Db;

pub const DAILY_GOAL: i64 = 60;
/// Ambang XP kumulatif per siklus untuk baris 2..8 (indeks 0 = baris 2).
pub const RANKS: [i64; 7] = [0, 150, 400, 800, 1400, 2200, 3200];

pub fn init(db: &Db) {
    let _ = db.conn().execute_batch(
        "CREATE TABLE IF NOT EXISTS xp_log (
            id INTEGER PRIMARY KEY,
            day TEXT DEFAULT (date('now','localtime')),
            at TEXT DEFAULT (datetime('now','localtime')),
            amount INTEGER, reason TEXT, key TEXT
        );
        CREATE INDEX IF NOT EXISTS idx_xp_key ON xp_log(key);
        CREATE INDEX IF NOT EXISTS idx_xp_day ON xp_log(day);",
    );
}

/// Catat XP. `key` (bila tidak kosong) mencegah hadiah ganda untuk hal yang sama.
/// Mengembalikan jumlah XP yang benar-benar diberikan (0 bila duplikat).
pub fn award(db: &Db, amount: i64, reason: &str, key: &str) -> i64 {
    if amount <= 0 {
        return 0;
    }
    if !key.is_empty() {
        let n: i64 = db
            .conn()
            .query_row("SELECT COUNT(*) FROM xp_log WHERE key=?1", params![key], |r| r.get(0))
            .unwrap_or(0);
        if n > 0 {
            return 0;
        }
    }
    match db.conn().execute(
        "INSERT INTO xp_log (amount, reason, key) VALUES (?1, ?2, ?3)",
        params![amount, reason, key],
    ) {
        Ok(_) => amount,
        Err(_) => 0,
    }
}

pub fn total(db: &Db) -> i64 {
    db.conn()
        .query_row("SELECT COALESCE(SUM(amount),0) FROM xp_log", [], |r| r.get(0))
        .unwrap_or(0)
}

pub fn today(db: &Db) -> i64 {
    db.conn()
        .query_row(
            "SELECT COALESCE(SUM(amount),0) FROM xp_log WHERE day=date('now','localtime')",
            [],
            |r| r.get(0),
        )
        .unwrap_or(0)
}

/// Hari berturut-turut target harian tercapai (dihitung sampai hari ini, atau kemarin bila
/// hari ini belum tercapai — streak belum putus sebelum hari berganti).
pub fn streak(db: &Db) -> u32 {
    let mut st = match db.conn().prepare(
        "SELECT day, SUM(amount) FROM xp_log GROUP BY day HAVING SUM(amount) >= ?1 ORDER BY day DESC LIMIT 400",
    ) {
        Ok(s) => s,
        Err(_) => return 0,
    };
    let days: Vec<String> = st
        .query_map(params![DAILY_GOAL], |r| r.get::<_, String>(0))
        .map(|it| it.flatten().collect())
        .unwrap_or_default();
    let day = |offset: i64| -> String {
        db.conn()
            .query_row("SELECT date('now','localtime', ?1)", params![format!("{} days", -offset)], |r| r.get(0))
            .unwrap_or_default()
    };
    let mut expect = if days.first() == Some(&day(0)) { 0 } else { 1 };
    let mut n = 0;
    for d in &days {
        if *d == day(expect) {
            n += 1;
            expect += 1;
        } else {
            break;
        }
    }
    n
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// Baris Bidu saat ini (2..=8)
    pub rank: u8,
    /// XP sejak baris ini dicapai, dan XP yang dibutuhkan ke baris berikutnya
    pub into: i64,
    pub need: i64,
    /// Berapa kali Bidu sudah promosi
    pub promotions: u32,
}

pub fn progress(total: i64) -> Progress {
    let cycle = RANKS[6];
    let promotions = (total / cycle) as u32;
    let t = total % cycle;
    let mut i = 0;
    while i + 1 < RANKS.len() && t >= RANKS[i + 1] {
        i += 1;
    }
    let next = if i + 1 < RANKS.len() { RANKS[i + 1] } else { cycle };
    Progress { rank: 2 + i as u8, into: t - RANKS[i], need: next - RANKS[i], promotions }
}

/// Ringkasan untuk tampilan (dibaca beberapa kali per detik → di-cache di App).
#[derive(Clone, Copy, Debug, Default)]
pub struct Snapshot {
    pub total: i64,
    pub today: i64,
    pub streak: u32,
    pub progress: Progress,
}

pub fn snapshot(db: &Db) -> Snapshot {
    let total = total(db);
    Snapshot { total, today: today(db), streak: streak(db), progress: progress(total) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn award_dedupes_and_counts() {
        let db = Db::open_in_memory().unwrap();
        assert_eq!(award(&db, 10, "pelajaran", "step:a"), 10);
        assert_eq!(award(&db, 10, "pelajaran", "step:a"), 0, "kunci sama tidak dihitung dua kali");
        assert_eq!(award(&db, 15, "review", ""), 15);
        assert_eq!(total(&db), 25);
        assert_eq!(today(&db), 25);
        assert_eq!(streak(&db), 0);
        award(&db, 40, "drill", "");
        assert_eq!(streak(&db), 1);
    }

    #[test]
    fn ranks_and_promotion() {
        assert_eq!(progress(0).rank, 2);
        assert_eq!(progress(149).rank, 2);
        assert_eq!(progress(150).rank, 3);
        let p = progress(3300);
        assert_eq!((p.rank, p.promotions), (2, 1));
        assert_eq!(progress(2300).need, 1000);
    }
}
