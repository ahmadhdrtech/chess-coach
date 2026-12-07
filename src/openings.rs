//! Database nama pembukaan (3.865 varian, kode ECO) dari lichess-org/chess-openings (CC0).
//! Deteksi berdasarkan POSISI (bukan urutan langkah) sehingga transposisi tetap dikenali.

use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use shakmaty::{san::San, Chess, Position};

use crate::features;

const TSV: [&str; 5] = [
    include_str!("../assets/openings/a.tsv"),
    include_str!("../assets/openings/b.tsv"),
    include_str!("../assets/openings/c.tsv"),
    include_str!("../assets/openings/d.tsv"),
    include_str!("../assets/openings/e.tsv"),
];

#[derive(Clone, Debug)]
pub struct Opening {
    pub eco: String,
    pub name: String,
    pub family: String,
    pub variation: String,
    pub sans: Vec<String>,
    pub ucis: Vec<String>,
}

impl Opening {
    pub fn pgn(&self) -> String {
        let mut s = String::new();
        for (i, m) in self.sans.iter().enumerate() {
            if i % 2 == 0 {
                s.push_str(&format!("{}. ", i / 2 + 1));
            }
            s.push_str(m);
            s.push(' ');
        }
        s.trim_end().to_string()
    }
}

/// Langkah lanjutan dari sebuah posisi di dalam buku pembukaan.
#[derive(Clone, Debug)]
pub struct Child {
    pub uci: String,
    pub san: String,
    /// Nama pembukaan bila langkah ini tiba di posisi bernama
    pub name: Option<String>,
    pub eco: Option<String>,
    /// Banyaknya varian bernama yang melewati langkah ini (ukuran "seberapa teoretis")
    pub lines: u32,
}

pub struct Book {
    pub list: Vec<Opening>,
    by_epd: HashMap<String, usize>,
    in_book: HashSet<String>,
    children: HashMap<String, Vec<Child>>,
}

/// Bagian FEN yang menentukan posisi (tanpa penghitung langkah).
pub fn epd(pos: &Chess) -> String {
    let f = features::fen_of(pos);
    f.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
}

fn build() -> Book {
    let mut list = Vec::new();
    let mut by_epd: HashMap<String, usize> = HashMap::new();
    let mut in_book = HashSet::new();
    let mut edges: HashMap<String, HashMap<String, Child>> = HashMap::new();
    for tsv in TSV {
        for line in tsv.lines().skip(1) {
            let cols: Vec<&str> = line.split('\t').collect();
            if cols.len() < 3 {
                continue;
            }
            let (eco, name, pgn) = (cols[0], cols[1], cols[2]);
            let mut pos = Chess::default();
            let mut sans = Vec::new();
            let mut ucis = Vec::new();
            let mut epds = Vec::new();
            let mut ok = true;
            for tok in pgn.split_whitespace() {
                if tok.ends_with('.')
                    || tok
                        .chars()
                        .next()
                        .map(|c| c.is_ascii_digit())
                        .unwrap_or(false)
                        && tok.contains('.')
                {
                    continue;
                }
                let Ok(s) = tok.parse::<San>() else {
                    ok = false;
                    break;
                };
                let Ok(m) = s.to_move(&pos) else {
                    ok = false;
                    break;
                };
                let before = epd(&pos);
                let uci = features::move_to_uci(&m);
                let san = San::from_move(&pos, &m).to_string();
                pos.play_unchecked(&m);
                let after = epd(&pos);
                in_book.insert(after.clone());
                let e = edges.entry(before).or_default();
                let c = e.entry(uci.clone()).or_insert(Child {
                    uci: uci.clone(),
                    san: san.clone(),
                    name: None,
                    eco: None,
                    lines: 0,
                });
                c.lines += 1;
                sans.push(san);
                ucis.push(uci);
                epds.push(after);
            }
            if !ok || sans.is_empty() {
                continue;
            }
            let (family, variation) = match name.split_once(':') {
                Some((f, v)) => (f.trim().to_string(), v.trim().to_string()),
                None => (name.trim().to_string(), String::new()),
            };
            let idx = list.len();
            let last = epds.last().unwrap().clone();
            // Untuk posisi yang sama, simpan nama dengan jalur terpendek (paling "umum")
            match by_epd.get(&last) {
                Some(&j)
                    if list
                        .get(j)
                        .map(|o: &Opening| o.sans.len() <= sans.len())
                        .unwrap_or(false) => {}
                _ => {
                    by_epd.insert(last.clone(), idx);
                }
            }
            list.push(Opening {
                eco: eco.to_string(),
                name: name.to_string(),
                family,
                variation,
                sans,
                ucis,
            });
        }
    }
    // Tandai nama untuk tiap langkah yang tiba di posisi bernama
    let mut children: HashMap<String, Vec<Child>> = HashMap::new();
    for (from, map) in edges {
        let Some(pos) = pos_from_epd(&from) else {
            continue;
        };
        let mut v: Vec<Child> = map
            .into_values()
            .map(|mut c| {
                if let Some(m) = features::uci_to_move(&pos, &c.uci) {
                    let mut p = pos.clone();
                    p.play_unchecked(&m);
                    if let Some(&i) = by_epd.get(&epd(&p)) {
                        c.name = Some(list[i].name.clone());
                        c.eco = Some(list[i].eco.clone());
                    }
                }
                c
            })
            .collect();
        v.sort_by(|a, b| b.lines.cmp(&a.lines).then(a.san.cmp(&b.san)));
        children.insert(from, v);
    }
    Book {
        list,
        by_epd,
        in_book,
        children,
    }
}

fn pos_from_epd(epd: &str) -> Option<Chess> {
    features::pos_from_fen(&format!("{} 0 1", epd))
}

pub fn book() -> &'static Book {
    static BOOK: OnceLock<Book> = OnceLock::new();
    BOOK.get_or_init(build)
}

impl Book {
    /// Pembukaan bernama tepat untuk posisi ini.
    pub fn at(&self, pos: &Chess) -> Option<&Opening> {
        self.by_epd.get(&epd(pos)).map(|&i| &self.list[i])
    }

    /// Nama pembukaan terakhir yang dilewati jalur posisi (posisi paling dalam yang bernama).
    pub fn identify<'a>(&'a self, positions: &[Chess]) -> Option<(&'a Opening, usize)> {
        positions
            .iter()
            .enumerate()
            .rev()
            .find_map(|(i, p)| self.at(p).map(|o| (o, i)))
    }

    /// Apakah posisi ini masih ada di buku pembukaan (dipakai untuk label "Teori").
    pub fn contains(&self, pos: &Chess) -> bool {
        self.in_book.contains(&epd(pos))
    }

    pub fn children(&self, pos: &Chess) -> &[Child] {
        self.children
            .get(&epd(pos))
            .map(|v| v.as_slice())
            .unwrap_or(&[])
    }

    /// Daftar keluarga pembukaan: (nama, jumlah varian, ECO pertama)
    pub fn families(&self) -> Vec<(String, usize, String)> {
        let mut m: HashMap<&str, (usize, &str)> = HashMap::new();
        for o in &self.list {
            let e = m.entry(o.family.as_str()).or_insert((0, o.eco.as_str()));
            e.0 += 1;
            if o.eco.as_str() < e.1 {
                e.1 = o.eco.as_str();
            }
        }
        let mut v: Vec<(String, usize, String)> = m
            .into_iter()
            .map(|(k, (n, e))| (k.to_string(), n, e.to_string()))
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }

    pub fn in_family(&self, family: &str) -> Vec<&Opening> {
        let mut v: Vec<&Opening> = self.list.iter().filter(|o| o.family == family).collect();
        v.sort_by(|a, b| a.sans.len().cmp(&b.sans.len()).then(a.name.cmp(&b.name)));
        v
    }

    pub fn search(&self, q: &str, limit: usize) -> Vec<&Opening> {
        let q = q.trim().to_lowercase();
        if q.is_empty() {
            return vec![];
        }
        self.list
            .iter()
            .filter(|o| o.name.to_lowercase().contains(&q) || o.eco.to_lowercase() == q)
            .take(limit)
            .collect()
    }

    /// Pilih langkah buku secara acak berbobot agar lawan tidak selalu membuka dengan cara yang sama.
    /// Bobot = (jumlah varian bernama yang lewat langkah itu)^0.75. Level tinggi hanya memilih
    /// langkah yang cukup "teoretis" (baris utama), level rendah boleh memilih baris samping.
    /// `seed` = bilangan acak dari pemanggil (mis. waktu sistem).
    pub fn pick_varied(&self, pos: &Chess, level: u32, seed: u64) -> Option<String> {
        let kids = self.children(pos);
        if kids.is_empty() {
            return None;
        }
        let total: u32 = kids.iter().map(|c| c.lines).sum();
        let min_share = match level {
            0..=5 => 0.0,
            6..=11 => 0.02,
            12..=16 => 0.05,
            _ => 0.10,
        };
        let pool: Vec<&Child> = kids
            .iter()
            .filter(|c| c.lines as f64 >= min_share * total as f64 && (level < 12 || c.lines >= 2))
            .collect();
        let pool = if pool.is_empty() { kids.iter().collect() } else { pool };
        let weights: Vec<f64> = pool.iter().map(|c| (c.lines as f64).powf(0.75)).collect();
        let sum: f64 = weights.iter().sum();
        // xorshift sederhana dari seed
        let mut x = seed ^ 0x9E37_79B9_7F4A_7C15;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        let r = (x % 1_000_000) as f64 / 1_000_000.0 * sum;
        let mut acc = 0.0;
        for (c, w) in pool.iter().zip(weights.iter()) {
            acc += w;
            if r < acc {
                return Some(c.uci.clone());
            }
        }
        pool.last().map(|c| c.uci.clone())
    }

    /// Posisi akhir sebuah varian.
    pub fn final_position(o: &Opening) -> Chess {
        let mut p = Chess::default();
        for u in &o.ucis {
            if let Some(m) = features::uci_to_move(&p, u) {
                p.play_unchecked(&m);
            }
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(ucis: &[&str]) -> Vec<Chess> {
        let mut p = Chess::default();
        let mut v = vec![p.clone()];
        for u in ucis {
            let m = features::uci_to_move(&p, u).unwrap();
            p.play_unchecked(&m);
            v.push(p.clone());
        }
        v
    }

    #[test]
    fn varied_picks_differ_and_stay_in_book() {
        let b = book();
        let start = Chess::default();
        let mut seen = std::collections::HashSet::new();
        for seed in 0..200u64 {
            let u = b.pick_varied(&start, 15, seed * 7919).unwrap();
            assert!(b.children(&start).iter().any(|c| c.uci == u));
            seen.insert(u);
        }
        // level tinggi tetap bervariasi tapi hanya baris utama (e4, d4, c4, Nf3, …)
        assert!(seen.len() >= 3, "{:?}", seen);
        assert!(seen.iter().all(|u| ["e2e4", "d2d4", "c2c4", "g1f3", "g2g3", "b2b3", "f2f4", "b1c3", "e2e3"].contains(&u.as_str())), "{:?}", seen);
    }

    #[test]
    fn loads_and_identifies() {
        let b = book();
        assert!(b.list.len() > 3500, "{}", b.list.len());
        let pos = play(&[
            "e2e4", "c7c5", "g1f3", "d7d6", "d2d4", "c5d4", "f3d4", "g8f6", "b1c3", "a7a6",
        ]);
        let (o, _) = b.identify(&pos).unwrap();
        assert!(o.name.contains("Najdorf"), "{}", o.name);
        assert_eq!(o.family, "Sicilian Defense");
        // Transposisi: 1.Nf3 d5 2.d4 ... tetap dikenali sebagai posisi bernama
        let pos2 = play(&["d2d4", "g8f6", "c2c4", "e7e6", "b1c3", "f8b4"]);
        assert!(b
            .identify(&pos2)
            .unwrap()
            .0
            .name
            .starts_with("Nimzo-Indian"));
        // Langkah lanjutan dari posisi awal
        let kids = b.children(&Chess::default());
        assert!(kids.iter().any(|c| c.san == "e4"));
        assert!(b.contains(&pos[3]));
        assert!(b.families().len() > 100);
    }
}
