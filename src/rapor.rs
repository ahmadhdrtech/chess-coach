//! Rapor: perkiraan rating, penilaian per fase (pembukaan → endgame) terhadap kurikulum di
//! rentang rating pengguna, simpulan, dan arah belajar.
//!
//! Perkiraan rating memakai dua sinyal dari analisis engine yang sudah ada:
//! - rata-rata kehilangan centipawn (ACPL) langkah pengguna, evaluasi dibatasi ±1000 cp;
//! - persentase blunder (kehilangan > 100 cp).
//! Kalibrasi: kelompok 800–899 rata-rata 85,6 cp & 24,6% blunder, kelompok 2800–2899 29,2 cp &
//! 7,3% (analisis 336 juta langkah blitz). Kurva log-linear ditarik dari dua titik itu.
//! Per partai korelasinya lemah (R² ≈ 0,05–0,07 di data Lichess), jadi angka utama memakai
//! banyak partai sekaligus dan selalu ditampilkan dengan rentang.

use std::collections::HashMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::analysis::{Category, GameAnalysis, MoveClass};
use crate::features::Phase;

// ---------------------------------------------------------------------------
// Kurikulum
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Topics {
    pub opening: String,
    pub tactics: String,
    pub strategy: String,
    pub endgame: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Targets {
    pub acpl: f64,
    pub blunder_pct: f64,
    pub opening_acc: f64,
    pub middlegame_acc: f64,
    pub endgame_acc: f64,
    pub tactic_err: f64,
    pub king_err: f64,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Lessons {
    pub opening: Vec<String>,
    pub tactics: Vec<String>,
    pub strategy: Vec<String>,
    pub endgame: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Band {
    pub id: String,
    pub min: u32,
    pub max: u32,
    pub label: String,
    pub class: String,
    pub focus: String,
    pub topics: Topics,
    pub targets: Targets,
    pub lessons: Lessons,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Curriculum {
    pub note: String,
    pub sources: Vec<String>,
    pub bands: Vec<Band>,
}

pub fn curriculum() -> &'static Curriculum {
    static C: OnceLock<Curriculum> = OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("../assets/content/curriculum.json")).unwrap_or_default())
}

/// Indeks rentang untuk sebuah rating.
pub fn band_index(elo: f64) -> usize {
    let c = curriculum();
    let e = elo.max(0.0) as u32;
    c.bands
        .iter()
        .position(|b| e >= b.min && e <= b.max)
        .unwrap_or(if e < 1000 { 0 } else { c.bands.len().saturating_sub(1) })
}

// ---------------------------------------------------------------------------
// Perkiraan rating
// ---------------------------------------------------------------------------

/// Rating dari ACPL (kurva log-linear melalui 85,6 cp → 850 dan 29,2 cp → 2850).
pub fn elo_from_acpl(acpl: f64) -> f64 {
    9123.0 - 1859.0 * acpl.clamp(8.0, 400.0).ln()
}

/// Rating dari persentase blunder (garis lurus melalui 24,6% → 850 dan 7,3% → 2850).
pub fn elo_from_blunders(pct: f64) -> f64 {
    850.0 + (24.6 - pct) * (2000.0 / 17.3)
}

/// Gabungan kedua sinyal, dibatasi ke rentang yang masuk akal.
pub fn estimate(acpl: f64, blunder_pct: f64) -> f64 {
    (0.6 * elo_from_acpl(acpl) + 0.4 * elo_from_blunders(blunder_pct)).clamp(400.0, 2900.0)
}

/// Rentang ketidakpastian (±) menurut jumlah partai.
pub fn margin(games: usize) -> f64 {
    (420.0 / (games.max(1) as f64).sqrt()).max(100.0)
}

// ---------------------------------------------------------------------------
// Metrik per partai
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct GameMetric {
    pub id: i64,
    pub date: String,
    pub opening: String,
    pub user_white: bool,
    /// 1 menang, 0,5 remis, 0 kalah, None = tidak diketahui
    pub score: Option<f64>,
    pub user_moves: usize,
    pub cp_loss_sum: f64,
    pub blunders: usize,
    pub phase_acc: [Option<f64>; 3],
    pub tactic_err: usize,
    pub king_err: usize,
    pub positional_err: usize,
    pub endgame_err: usize,
    pub time_err: usize,
    /// Sampai endgame dalam posisi menang (≥ 70% peluang menang)
    pub endgame_winning: bool,
    pub endgame_drawish_or_worse: bool,
}

impl GameMetric {
    pub fn acpl(&self) -> f64 {
        if self.user_moves == 0 {
            0.0
        } else {
            self.cp_loss_sum / self.user_moves as f64
        }
    }
    pub fn blunder_pct(&self) -> f64 {
        if self.user_moves == 0 {
            0.0
        } else {
            100.0 * self.blunders as f64 / self.user_moves as f64
        }
    }
    pub fn elo(&self) -> f64 {
        estimate(self.acpl(), self.blunder_pct())
    }
}

fn score_for(result: &str, user_white: bool) -> Option<f64> {
    match (result, user_white) {
        ("1-0", true) | ("0-1", false) => Some(1.0),
        ("1-0", false) | ("0-1", true) => Some(0.0),
        ("1/2-1/2", _) => Some(0.5),
        _ => None,
    }
}

/// Hitung metrik pengguna dari satu partai yang sudah dianalisis.
pub fn game_metric(id: i64, date: &str, opening: &str, result: &str, g: &GameAnalysis, user_white: bool) -> GameMetric {
    let mut m = GameMetric {
        id,
        date: date.to_string(),
        opening: opening.to_string(),
        user_white,
        score: score_for(result, user_white),
        phase_acc: g.phase_acc[if user_white { 0 } else { 1 }],
        ..Default::default()
    };
    let mut first_endgame = true;
    for r in &g.moves {
        if r.white != user_white {
            continue;
        }
        // centipawn dari sudut pandang pemain yang melangkah, dibatasi ±1000
        let sign = if user_white { 1.0 } else { -1.0 };
        let before = (r.eval_before * 100.0 * sign).clamp(-1000.0, 1000.0);
        let after = (r.eval_after * 100.0 * sign).clamp(-1000.0, 1000.0);
        let loss = (before - after).max(0.0);
        m.user_moves += 1;
        m.cp_loss_sum += loss;
        if loss > 100.0 {
            m.blunders += 1;
        }
        if r.phase == Phase::Endgame && first_endgame {
            first_endgame = false;
            m.endgame_winning = r.wp_before >= 70.0;
            m.endgame_drawish_or_worse = r.wp_before < 70.0;
        }
        let serious = matches!(r.class, MoveClass::Mistake | MoveClass::Blunder | MoveClass::Miss);
        if !serious {
            continue;
        }
        if r.time_pressure {
            m.time_err += 1;
        }
        match r.category {
            Some(Category::HangingPiece | Category::FailedDefense | Category::AllowedTactic | Category::MissedTactic | Category::MissedMate) => m.tactic_err += 1,
            Some(Category::KingSafety | Category::AllowedMate) => m.king_err += 1,
            Some(Category::Positional) => m.positional_err += 1,
            Some(Category::Endgame) => m.endgame_err += 1,
            None => {}
        }
    }
    m
}

// ---------------------------------------------------------------------------
// Rapor
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Kuat,
    Cukup,
    Perlu,
    Kurang,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Kuat => "Kuat",
            Status::Cukup => "Cukup",
            Status::Perlu => "Perlu latihan",
            Status::Kurang => "Data kurang",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Domain {
    pub key: &'static str,
    pub title: &'static str,
    /// Nama mentor (karakter) untuk domain ini
    pub mentor: &'static str,
    /// Nilai 0–100 relatif terhadap target rentang (50 = tepat di target)
    pub score: f64,
    pub value_text: String,
    pub target_text: String,
    pub status: Status,
    pub evidence: String,
    pub topic: String,
    pub lessons: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct OpeningRow {
    pub name: String,
    pub white: bool,
    pub games: usize,
    pub w: usize,
    pub d: usize,
    pub l: usize,
    pub acc: Option<f64>,
}

impl OpeningRow {
    pub fn score_pct(&self) -> f64 {
        if self.games == 0 {
            0.0
        } else {
            100.0 * (self.w as f64 + 0.5 * self.d as f64) / self.games as f64
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub games: usize,
    pub elo: f64,
    pub margin: f64,
    pub acpl: f64,
    pub blunder_pct: f64,
    pub band: usize,
    /// (tanggal, perkiraan per partai) — urut lama → baru
    pub per_game: Vec<(String, f64)>,
    pub domains: Vec<Domain>,
    pub conclusions: Vec<String>,
    pub openings: Vec<OpeningRow>,
    /// Endgame yang dicapai dalam posisi menang, dan yang berhasil dimenangkan
    pub eg_winning: usize,
    pub eg_converted: usize,
}

/// Peta nilai ke 0–100: `at_target` → 50, `at_next` (target rentang berikutnya) → 85.
/// `higher_better` = nilai lebih besar lebih baik.
fn scale(v: f64, target: f64, next: f64, prev: f64, higher_better: bool) -> f64 {
    let (v, t) = if higher_better { (v, target) } else { (-v, -target) };
    // jarak antar-rentang; untuk rentang teratas/terbawah pakai jarak ke tetangga yang ada
    let step = (next - target).abs().max((target - prev).abs()).max(1e-3);
    (50.0 + 35.0 * (v - t) / step).clamp(0.0, 100.0)
}

fn status_of(score: f64) -> Status {
    if score >= 70.0 {
        Status::Kuat
    } else if score >= 45.0 {
        Status::Cukup
    } else {
        Status::Perlu
    }
}

fn mean(v: &[f64]) -> Option<f64> {
    if v.is_empty() {
        None
    } else {
        Some(v.iter().sum::<f64>() / v.len() as f64)
    }
}

pub fn build(metrics: &[GameMetric]) -> Report {
    let mut r = Report { games: metrics.len(), ..Default::default() };
    if metrics.is_empty() {
        return r;
    }
    let moves: usize = metrics.iter().map(|m| m.user_moves).sum();
    let cp: f64 = metrics.iter().map(|m| m.cp_loss_sum).sum();
    let bl: usize = metrics.iter().map(|m| m.blunders).sum();
    r.acpl = if moves > 0 { cp / moves as f64 } else { 0.0 };
    r.blunder_pct = if moves > 0 { 100.0 * bl as f64 / moves as f64 } else { 0.0 };
    r.elo = estimate(r.acpl, r.blunder_pct);
    r.margin = margin(metrics.len());
    r.band = band_index(r.elo);
    let mut pg: Vec<(String, f64)> = metrics.iter().rev().map(|m| (m.date.clone(), m.elo())).collect();
    pg.retain(|(_, e)| e.is_finite());
    r.per_game = pg;

    let c = curriculum();
    let band = &c.bands[r.band.min(c.bands.len() - 1)];
    let next = &c.bands[(r.band + 1).min(c.bands.len() - 1)];
    let prev = &c.bands[r.band.saturating_sub(1)];
    let n = metrics.len() as f64;

    // --- Pembukaan: akurasi fase pembukaan + hasil per pembukaan ---
    let open_acc: Vec<f64> = metrics.iter().filter_map(|m| m.phase_acc[0]).collect();
    let mut by_open: HashMap<(String, bool), OpeningRow> = HashMap::new();
    for m in metrics {
        let name = if m.opening.is_empty() { "Tanpa nama".to_string() } else { family(&m.opening) };
        let e = by_open.entry((name.clone(), m.user_white)).or_insert(OpeningRow { name, white: m.user_white, ..Default::default() });
        e.games += 1;
        match m.score {
            Some(s) if s >= 1.0 => e.w += 1,
            Some(s) if s > 0.0 => e.d += 1,
            Some(_) => e.l += 1,
            None => {}
        }
        if let Some(a) = m.phase_acc[0] {
            e.acc = Some(match e.acc {
                Some(x) => x + (a - x) / e.games as f64,
                None => a,
            });
        }
    }
    let mut openings: Vec<OpeningRow> = by_open.into_values().collect();
    openings.sort_by(|a, b| b.games.cmp(&a.games).then(a.name.cmp(&b.name)));
    r.openings = openings;

    let lesson_list = |v: &Vec<String>| v.clone();
    let mut domains = Vec::new();
    match mean(&open_acc) {
        Some(a) => {
            let sc = scale(a, band.targets.opening_acc, next.targets.opening_acc, prev.targets.opening_acc, true);
            let worst = r
                .openings
                .iter()
                .filter(|o| o.games >= 2)
                .min_by(|a, b| a.score_pct().partial_cmp(&b.score_pct()).unwrap_or(std::cmp::Ordering::Equal));
            let ev = match worst {
                Some(o) if o.score_pct() < 40.0 => format!(
                    "Akurasi 10–12 langkah pertama {:.0}%. Hasil terlemah: {} sebagai {} ({}-{}-{}).",
                    a,
                    o.name,
                    if o.white { "Putih" } else { "Hitam" },
                    o.w,
                    o.d,
                    o.l
                ),
                _ => format!("Akurasi fase pembukaan {:.0}% dari {} partai.", a, open_acc.len()),
            };
            domains.push(Domain {
                key: "opening",
                title: "Pembukaan",
                mentor: "sri",
                score: sc,
                value_text: format!("{:.0}%", a),
                target_text: format!("{:.0}%", band.targets.opening_acc),
                status: status_of(sc),
                evidence: ev,
                topic: band.topics.opening.clone(),
                lessons: lesson_list(&band.lessons.opening),
            });
        }
        None => domains.push(empty_domain("opening", "Pembukaan", "sri", &band.topics.opening)),
    }

    // --- Taktik: kesalahan taktik serius per partai ---
    let tac = metrics.iter().map(|m| m.tactic_err as f64).sum::<f64>() / n;
    let sc = scale(tac, band.targets.tactic_err, next.targets.tactic_err, prev.targets.tactic_err, false);
    domains.push(Domain {
        key: "tactics",
        title: "Taktik",
        mentor: "lompa",
        score: sc,
        value_text: format!("{:.1}", tac),
        target_text: format!("≤ {:.1}", band.targets.tactic_err),
        status: status_of(sc),
        evidence: format!("{:.1} kesalahan taktik serius per partai (buah menggantung, ancaman terlewat, taktik dilewatkan).", tac),
        topic: band.topics.tactics.clone(),
        lessons: lesson_list(&band.lessons.tactics),
    });

    // --- Strategi: akurasi middlegame ---
    let mg: Vec<f64> = metrics.iter().filter_map(|m| m.phase_acc[1]).collect();
    match mean(&mg) {
        Some(a) => {
            let pos = metrics.iter().map(|m| m.positional_err as f64).sum::<f64>() / n;
            let sc = scale(a, band.targets.middlegame_acc, next.targets.middlegame_acc, prev.targets.middlegame_acc, true);
            domains.push(Domain {
                key: "strategy",
                title: "Strategi",
                mentor: "dirga",
                score: sc,
                value_text: format!("{:.0}%", a),
                target_text: format!("{:.0}%", band.targets.middlegame_acc),
                status: status_of(sc),
                evidence: format!("Akurasi middlegame {:.0}%; {:.1} kesalahan posisional per partai.", a, pos),
                topic: band.topics.strategy.clone(),
                lessons: lesson_list(&band.lessons.strategy),
            });
        }
        None => domains.push(empty_domain("strategy", "Strategi", "dirga", &band.topics.strategy)),
    }

    // --- Endgame: akurasi + konversi posisi menang ---
    let eg: Vec<f64> = metrics.iter().filter_map(|m| m.phase_acc[2]).collect();
    r.eg_winning = metrics.iter().filter(|m| m.endgame_winning).count();
    r.eg_converted = metrics.iter().filter(|m| m.endgame_winning && m.score == Some(1.0)).count();
    match mean(&eg) {
        Some(a) => {
            let mut sc = scale(a, band.targets.endgame_acc, next.targets.endgame_acc, prev.targets.endgame_acc, true);
            let mut ev = format!("Akurasi endgame {:.0}% di {} partai.", a, eg.len());
            if r.eg_winning >= 2 {
                let conv = r.eg_converted as f64 / r.eg_winning as f64;
                ev = format!("{} Dari {} endgame dalam posisi menang, {} dimenangkan.", ev, r.eg_winning, r.eg_converted);
                if conv < 0.6 {
                    sc = sc.min(40.0);
                }
            }
            domains.push(Domain {
                key: "endgame",
                title: "Endgame",
                mentor: "teguh",
                score: sc,
                value_text: format!("{:.0}%", a),
                target_text: format!("{:.0}%", band.targets.endgame_acc),
                status: status_of(sc),
                evidence: ev,
                topic: band.topics.endgame.clone(),
                lessons: lesson_list(&band.lessons.endgame),
            });
        }
        None => domains.push(empty_domain("endgame", "Endgame", "teguh", &band.topics.endgame)),
    }

    // --- Keselamatan raja ---
    let king = metrics.iter().map(|m| m.king_err as f64).sum::<f64>() / n;
    let sc = scale(king, band.targets.king_err, next.targets.king_err, prev.targets.king_err, false);
    domains.push(Domain {
        key: "king",
        title: "Keselamatan raja",
        mentor: "wira",
        score: sc,
        value_text: format!("{:.2}", king),
        target_text: format!("≤ {:.2}", band.targets.king_err),
        status: status_of(sc),
        evidence: format!("{:.2} kesalahan keselamatan raja / membiarkan mat per partai.", king),
        topic: "Perisai pion utuh, jangan buka kolom di depan raja sendiri, waspada mat baris belakang.".into(),
        lessons: vec!["mg-keputusan/kapan-rokade".into(), "mg-pola-taktik/baris-belakang".into()],
    });
    r.domains = domains;
    r.conclusions = conclusions(&r, band, next);
    r
}

fn empty_domain(key: &'static str, title: &'static str, mentor: &'static str, topic: &str) -> Domain {
    Domain {
        key,
        title,
        mentor,
        score: 50.0,
        value_text: "–".into(),
        target_text: "–".into(),
        status: Status::Kurang,
        evidence: "Belum ada partai yang mencapai fase ini.".into(),
        topic: topic.to_string(),
        lessons: vec![],
    }
}

/// Nama keluarga pembukaan ("Ruy Lopez: Morphy Defense" → "Ruy Lopez").
pub fn family(name: &str) -> String {
    name.split(':').next().unwrap_or(name).trim().to_string()
}

fn conclusions(r: &Report, band: &Band, next: &Band) -> Vec<String> {
    let mut out = Vec::new();
    let known: Vec<&Domain> = r.domains.iter().filter(|d| d.status != Status::Kurang).collect();
    if let Some(w) = known.iter().min_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal)) {
        if w.status != Status::Kuat {
            out.push(format!("Prioritas pertama: {}. {}", w.title.to_lowercase(), w.evidence));
        }
    }
    // Pembukaan dengan hasil terburuk per warna
    for white in [true, false] {
        let bad = r
            .openings
            .iter()
            .filter(|o| o.white == white && o.games >= 2 && o.score_pct() <= 35.0)
            .max_by_key(|o| o.games);
        if let Some(o) = bad {
            out.push(format!(
                "Sebagai {}, {} belum menghasilkan ({} menang dari {} partai). Pelajari rencana tengahnya, atau coba pembukaan lain yang lebih cocok.",
                if white { "Putih" } else { "Hitam" },
                o.name,
                o.w,
                o.games
            ));
        }
    }
    if r.eg_winning >= 2 && (r.eg_converted as f64) < 0.6 * r.eg_winning as f64 {
        out.push(format!(
            "Keunggulan sering lepas di endgame: {} dari {} posisi menang yang berakhir menang. Latih teknik konversi.",
            r.eg_converted, r.eg_winning
        ));
    }
    if let Some(s) = known.iter().max_by(|a, b| a.score.partial_cmp(&b.score).unwrap_or(std::cmp::Ordering::Equal)) {
        if s.status == Status::Kuat {
            out.push(format!("Kekuatanmu: {} ({}), sudah di atas target rentang ini.", s.title.to_lowercase(), s.value_text));
        }
    }
    if band.id != next.id {
        out.push(format!(
            "Untuk naik ke {} ({}–{}), turunkan rata-rata kehilangan centipawn ke ±{:.0} (sekarang {:.0}) dan blunder ke ±{:.0}% (sekarang {:.0}%).",
            next.label, next.min, next.max, next.targets.acpl, r.acpl, next.targets.blunder_pct, r.blunder_pct
        ));
    }
    out
}

/// Kumpulkan metrik dari partai yang sudah direview (terbaru dulu, maks `limit`).
pub fn collect(db: &crate::db::Db, limit: usize) -> Vec<GameMetric> {
    let mut out = Vec::new();
    for g in db.games(400) {
        if out.len() >= limit {
            break;
        }
        let Some(uw) = g.user_white else { continue };
        if !g.reviewed {
            continue;
        }
        let Some(a) = db.load_analysis(g.id) else { continue };
        if a.moves.is_empty() {
            continue;
        }
        out.push(game_metric(g.id, &g.date, &g.opening, &g.result, &a, uw));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calibration_matches_anchors() {
        assert!((elo_from_acpl(85.6) - 850.0).abs() < 15.0);
        assert!((elo_from_acpl(29.2) - 2850.0).abs() < 15.0);
        assert!((elo_from_blunders(24.6) - 850.0).abs() < 1.0);
        assert!((elo_from_blunders(7.3) - 2850.0).abs() < 1.0);
        // lebih sedikit kesalahan → rating lebih tinggi
        assert!(estimate(40.0, 10.0) > estimate(80.0, 20.0));
        assert!(margin(1) > margin(16));
    }

    #[test]
    fn curriculum_loads_and_bands_cover_range() {
        let c = curriculum();
        assert!(c.bands.len() >= 6);
        for w in c.bands.windows(2) {
            assert_eq!(w[0].max + 1, w[1].min, "rentang harus bersambung");
            assert!(w[1].targets.acpl < w[0].targets.acpl);
            assert!(w[1].targets.opening_acc > w[0].targets.opening_acc);
        }
        assert_eq!(c.bands[band_index(1450.0)].label, "Kelas C");
        assert_eq!(band_index(300.0), 0);
        // semua pelajaran yang dirujuk ada
        let all: Vec<String> = crate::content::content()
            .courses
            .iter()
            .flat_map(|co| co.lessons.iter().map(move |l| format!("{}/{}", co.id, l.id)))
            .collect();
        for b in &c.bands {
            for k in b.lessons.opening.iter().chain(&b.lessons.tactics).chain(&b.lessons.strategy).chain(&b.lessons.endgame) {
                assert!(all.contains(k), "pelajaran {} tidak ada", k);
            }
        }
    }

    #[test]
    fn report_from_metrics() {
        let mk = |id: i64, white: bool, score: f64, opening: &str, cp: f64, moves: usize, bl: usize, tac: usize| GameMetric {
            id,
            date: format!("2026-12-0{}", id),
            opening: opening.into(),
            user_white: white,
            score: Some(score),
            user_moves: moves,
            cp_loss_sum: cp * moves as f64,
            blunders: bl,
            phase_acc: [Some(80.0), Some(70.0), Some(65.0)],
            tactic_err: tac,
            endgame_winning: id % 2 == 0,
            ..Default::default()
        };
        let ms = vec![
            mk(1, false, 0.0, "Petrov's Defense: Classical", 70.0, 30, 6, 2),
            mk(2, false, 0.0, "Petrov's Defense", 60.0, 30, 5, 1),
            mk(3, true, 1.0, "Italian Game", 50.0, 30, 3, 1),
            mk(4, false, 0.5, "French Defense", 55.0, 30, 4, 2),
        ];
        let r = build(&ms);
        assert_eq!(r.games, 4);
        assert!(r.elo > 900.0 && r.elo < 2200.0, "{}", r.elo);
        assert_eq!(r.domains.len(), 5);
        let petrov = r.openings.iter().find(|o| o.name == "Petrov's Defense").unwrap();
        assert_eq!((petrov.games, petrov.l), (2, 2));
        assert!(r.conclusions.iter().any(|c| c.contains("Petrov")), "{:?}", r.conclusions);
        assert!(!r.conclusions.is_empty());
    }
}
