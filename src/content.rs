//! Konten belajar (basis pengetahuan pembukaan + kursus middlegame/endgame) dalam JSON.
//! Konten bawaan di-embed; file .json tambahan di folder `content` milik pengguna
//! (%APPDATA%/ChessCoach/content) ikut dimuat, sehingga materi bisa bertambah tanpa ubah kode.

use std::sync::OnceLock;

use serde::Deserialize;

const OPENINGS_JSON: &str = include_str!("../assets/content/openings.json");
const LESSONS_JSON: &str = include_str!("../assets/content/lessons.json");

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct VariationNote {
    #[serde(rename = "match")]
    pub pattern: String,
    pub note: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Family {
    pub id: String,
    pub title: String,
    #[serde(rename = "match")]
    pub patterns: Vec<String>,
    pub idea: String,
    pub structure: String,
    pub attack_white: String,
    pub attack_black: String,
    pub plans_white: Vec<String>,
    pub plans_black: Vec<String>,
    pub tactics: Vec<String>,
    pub traps: Vec<String>,
    pub mistakes: Vec<String>,
    pub variations: Vec<VariationNote>,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct OpeningsFile {
    families: Vec<Family>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Step {
    pub kind: String,
    pub fen: String,
    pub text: String,
    /// line: langkah UCI dipisah spasi
    pub moves: serde_json::Value,
    pub notes: Vec<String>,
    pub answers: Vec<String>,
    pub after: String,
    pub goal: String,
}

impl Step {
    /// Untuk 'line': daftar UCI; untuk 'compare': dua UCI.
    pub fn move_list(&self) -> Vec<String> {
        match &self.moves {
            serde_json::Value::String(s) => s.split_whitespace().map(|x| x.to_string()).collect(),
            serde_json::Value::Array(a) => a
                .iter()
                .filter_map(|v| v.as_str().map(|s| s.to_string()))
                .collect(),
            _ => vec![],
        }
    }
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Lesson {
    pub id: String,
    pub title: String,
    pub steps: Vec<Step>,
    pub sources: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct Course {
    pub id: String,
    pub title: String,
    /// "middlegame" | "endgame" | "opening" | lainnya
    pub category: String,
    pub summary: String,
    pub lessons: Vec<Lesson>,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
struct LessonsFile {
    courses: Vec<Course>,
}

pub struct Content {
    pub families: Vec<Family>,
    pub courses: Vec<Course>,
    pub errors: Vec<String>,
}

pub fn user_content_dir() -> std::path::PathBuf {
    crate::app::data_dir().join("content")
}

fn load() -> Content {
    let mut families = Vec::new();
    let mut courses = Vec::new();
    let mut errors = Vec::new();
    match serde_json::from_str::<OpeningsFile>(OPENINGS_JSON) {
        Ok(f) => families.extend(f.families),
        Err(e) => errors.push(format!("openings.json bawaan: {}", e)),
    }
    match serde_json::from_str::<LessonsFile>(LESSONS_JSON) {
        Ok(f) => courses.extend(f.courses),
        Err(e) => errors.push(format!("lessons.json bawaan: {}", e)),
    }
    // Konten tambahan pengguna: file apa pun berisi "families" dan/atau "courses"
    let dir = user_content_dir();
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(rd) = std::fs::read_dir(&dir) {
        let mut paths: Vec<_> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().map(|x| x == "json").unwrap_or(false))
            .collect();
        paths.sort();
        for p in paths {
            let Ok(text) = std::fs::read_to_string(&p) else {
                continue;
            };
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            if let Ok(f) = serde_json::from_str::<OpeningsFile>(&text) {
                // Entri pengguna dengan id sama menggantikan bawaan
                for fam in f.families {
                    families.retain(|x: &Family| x.id != fam.id);
                    families.push(fam);
                }
            } else {
                errors.push(format!("{}: format families tidak valid", name));
            }
            if let Ok(f) = serde_json::from_str::<LessonsFile>(&text) {
                for c in f.courses {
                    courses.retain(|x: &Course| x.id != c.id);
                    courses.push(c);
                }
            }
        }
    }
    Content {
        families,
        courses,
        errors,
    }
}

pub fn content() -> &'static Content {
    static C: OnceLock<Content> = OnceLock::new();
    C.get_or_init(load)
}

impl Content {
    /// Cari pengetahuan keluarga pembukaan yang cocok dengan nama lengkap (pola terpanjang menang).
    pub fn family_for(&self, opening_name: &str) -> Option<&Family> {
        let lname = opening_name.to_lowercase();
        let mut best: Option<(&Family, usize)> = None;
        for f in &self.families {
            for p in &f.patterns {
                let lp = p.to_lowercase();
                if !lp.is_empty()
                    && lname.contains(&lp)
                    && best.map(|b| lp.len() > b.1).unwrap_or(true)
                {
                    best = Some((f, lp.len()));
                }
            }
        }
        best.map(|b| b.0)
    }

    /// Catatan varian yang cocok dengan nama pembukaan.
    pub fn variation_notes<'a>(
        &self,
        fam: &'a Family,
        opening_name: &str,
    ) -> Vec<&'a VariationNote> {
        let l = opening_name.to_lowercase();
        fam.variations
            .iter()
            .filter(|v| !v.pattern.is_empty() && l.contains(&v.pattern.to_lowercase()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features;

    #[test]
    fn content_parses_and_is_valid() {
        let c = content();
        assert!(c.errors.is_empty(), "{:?}", c.errors);
        assert!(c.families.len() >= 30);
        assert!(
            c.family_for("Sicilian Defense: Najdorf Variation")
                .unwrap()
                .id
                == "sicilian"
        );
        assert!(c.family_for("Queen's Pawn Game: London System").unwrap().id == "london");
        let f = c
            .family_for("King's Indian Defense: Sämisch Variation")
            .unwrap();
        assert!(!c
            .variation_notes(f, "King's Indian Defense: Sämisch Variation")
            .is_empty());
        // Semua FEN & langkah pelajaran harus sah
        for course in &c.courses {
            for lesson in &course.lessons {
                for (i, s) in lesson.steps.iter().enumerate() {
                    let pos = features::pos_from_fen(&s.fen)
                        .unwrap_or_else(|| panic!("{} langkah {}: FEN tidak sah", lesson.id, i));
                    for a in &s.answers {
                        assert!(
                            features::uci_to_move(&pos, a).is_some(),
                            "{}: jawaban {} ilegal",
                            lesson.id,
                            a
                        );
                    }
                    if s.kind == "line" {
                        let mut p = pos.clone();
                        let ms = s.move_list();
                        assert_eq!(
                            ms.len(),
                            s.notes.len(),
                            "{}: jumlah catatan != langkah",
                            lesson.id
                        );
                        for u in ms {
                            let m = features::uci_to_move(&p, &u)
                                .unwrap_or_else(|| panic!("{}: {} ilegal", lesson.id, u));
                            shakmaty::Position::play_unchecked(&mut p, &m);
                        }
                    }
                    if s.kind == "compare" {
                        let ms = s.move_list();
                        assert_eq!(ms.len(), 2);
                        for u in ms {
                            assert!(
                                features::uci_to_move(&pos, &u).is_some(),
                                "{}: compare {} ilegal",
                                lesson.id,
                                u
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn find_answers_match_engine() {
        // Jawaban 'find' harus termasuk langkah terbaik engine (bila Stockfish tersedia)
        let Some(path) = crate::engine::autodetect_engine() else {
            return;
        };
        let mut e = crate::engine::Engine::start(&path).unwrap();
        for course in &content().courses {
            for lesson in &course.lessons {
                for s in lesson
                    .steps
                    .iter()
                    .filter(|s| s.kind == "find" && !s.answers.is_empty())
                {
                    let pos = features::pos_from_fen(&s.fen).unwrap();
                    let turn = shakmaty::Position::turn(&pos);
                    let (lines, _) = e.analyse(&s.fen, &[], crate::engine::Limit::Depth(18), 4, turn).unwrap();
                    // Jawaban harus langkah terbaik ATAU hampir sama kuat (< 3 poin peluang menang),
                    // karena urutan kandidat yang nyaris setara bisa berbeda antar versi engine.
                    let best = crate::analysis::win_pct(lines[0].score, turn);
                    let ok = lines.iter().any(|l| {
                        l.pv.first().map(|m| s.answers.contains(m)).unwrap_or(false) && best - crate::analysis::win_pct(l.score, turn) < 3.0
                    });
                    assert!(ok, "{}: engine memilih {}, jawaban {:?}", lesson.id, lines[0].pv[0], s.answers);
                }
            }
        }
    }
}
