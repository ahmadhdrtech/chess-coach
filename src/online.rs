//! Impor online & opening explorer.
//! - Chess.com: Published-Data API (arsip bulanan per username, publik)
//! - Lichess: ekspor partai per username (publik), ekspor satu partai dari URL
//! - URL apa pun yang mengembalikan PGN
//! - Lichess Opening Explorer (master/lichess) — sejak 2025 wajib token Lichess gratis
//!
//! Catatan: situs yang tidak menyediakan API (mis. 365chess, Wikipedia) tidak di-scrape.

use std::time::Duration;

use serde::Deserialize;

const UA: &str = "ChessCoach/1.0 (aplikasi latihan pribadi; desktop)";

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(15))
        .timeout(Duration::from_secs(120))
        .user_agent(UA)
        .build()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    ChessCom(String),
    Lichess(String),
    LichessGame(String),
    Url(String),
}

impl Source {
    pub fn describe(&self) -> String {
        match self {
            Source::ChessCom(u) => format!("Chess.com — pengguna {}", u),
            Source::Lichess(u) => format!("Lichess — pengguna {}", u),
            Source::LichessGame(id) => format!("Lichess — partai {}", id),
            Source::Url(u) => format!("URL PGN — {}", u),
        }
    }
}

/// Tebak sumber dari teks bebas: "chess.com/member/nama", "lichess.org/@/nama",
/// "lichess.org/abcd1234", "chess.com nama", "lichess nama", atau URL langsung ke PGN.
pub fn parse_source(input: &str) -> Option<Source> {
    let t = input.trim();
    if t.is_empty() {
        return None;
    }
    let lower = t.to_lowercase();
    let strip = |s: &str| -> String {
        s.trim_start_matches("https://")
            .trim_start_matches("http://")
            .trim_start_matches("www.")
            .to_string()
    };
    let l = strip(&lower);
    let orig = strip(t);
    if l.starts_with("chess.com") {
        let rest: Vec<&str> = orig.split(['/', ' ']).filter(|x| !x.is_empty()).collect();
        // chess.com/member/NAMA, chess.com/NAMA, "chess.com NAMA"
        let name = if rest.len() >= 3 && rest[1].eq_ignore_ascii_case("member") {
            rest[2]
        } else if rest.len() >= 2
            && !["game", "games", "analysis", "play"].contains(&rest[1].to_lowercase().as_str())
        {
            rest[1]
        } else {
            return None;
        };
        return Some(Source::ChessCom(name.to_string()));
    }
    if l.starts_with("lichess.org") || l.starts_with("lichess ") || l == "lichess" {
        let rest: Vec<&str> = orig.split(['/', ' ']).filter(|x| !x.is_empty()).collect();
        if rest.len() >= 3 && rest[1] == "@" {
            return Some(Source::Lichess(rest[2].to_string()));
        }
        if rest.len() >= 2 {
            let x = rest[1];
            // ID partai Lichess = 8 karakter (12 bila dengan sisi)
            if (x.len() == 8 || x.len() == 12)
                && x.chars().all(|c| c.is_ascii_alphanumeric())
                && l.contains('/')
            {
                return Some(Source::LichessGame(x[..8].to_string()));
            }
            return Some(Source::Lichess(x.to_string()));
        }
        return None;
    }
    if l.starts_with("http")
        || lower.starts_with("http")
        || t.contains("://")
        || l.ends_with(".pgn")
    {
        let url = if t.starts_with("http") {
            t.to_string()
        } else {
            format!("https://{}", orig)
        };
        return Some(Source::Url(url));
    }
    None
}

#[derive(Deserialize)]
struct Archives {
    archives: Vec<String>,
}

/// Ambil PGN dari sumber. `limit` = jumlah partai (Lichess) atau bulan (Chess.com).
pub fn fetch(source: &Source, limit: usize) -> Result<String, String> {
    let a = agent();
    let get_text = |url: &str, accept: &str| -> Result<String, String> {
        match a.get(url).set("Accept", accept).call() {
            Ok(r) => r.into_string().map_err(|e| e.to_string()),
            Err(ureq::Error::Status(404, _)) => {
                Err("Tidak ditemukan (periksa username/URL).".into())
            }
            Err(ureq::Error::Status(429, _)) => {
                Err("Terlalu banyak permintaan — tunggu 1 menit lalu coba lagi.".into())
            }
            Err(ureq::Error::Status(code, _)) => Err(format!("Server menjawab HTTP {}", code)),
            Err(e) => Err(format!("Gagal terhubung: {}", e)),
        }
    };
    match source {
        Source::ChessCom(user) => {
            let u = user.to_lowercase();
            let list = get_text(
                &format!("https://api.chess.com/pub/player/{}/games/archives", u),
                "application/json",
            )?;
            let arch: Archives = serde_json::from_str(&list)
                .map_err(|e| format!("Format arsip tidak dikenal: {}", e))?;
            if arch.archives.is_empty() {
                return Err("Pengguna ini belum punya partai publik.".into());
            }
            let mut out = String::new();
            for url in arch.archives.iter().rev().take(limit.max(1)) {
                let pgn = get_text(&format!("{}/pgn", url), "application/x-chess-pgn")?;
                out.push_str(&pgn);
                out.push_str("\n\n");
            }
            Ok(out)
        }
        Source::Lichess(user) => get_text(
            &format!(
                "https://lichess.org/api/games/user/{}?max={}&clocks=true&opening=true&moves=true",
                user,
                limit.clamp(1, 300)
            ),
            "application/x-chess-pgn",
        ),
        Source::LichessGame(id) => get_text(
            &format!(
                "https://lichess.org/game/export/{}?clocks=true&opening=true",
                id
            ),
            "application/x-chess-pgn",
        ),
        Source::Url(url) => {
            let t = get_text(url, "application/x-chess-pgn, text/plain, */*")?;
            if t.contains("[Event") || t.contains("1.") {
                Ok(t)
            } else {
                Err("URL itu tidak berisi PGN. Gunakan tautan unduhan PGN, atau impor lewat username.".into())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Opening Explorer (Lichess)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct ExplorerMove {
    pub uci: String,
    pub san: String,
    #[serde(rename = "averageRating")]
    pub average_rating: Option<u32>,
    pub white: u64,
    pub draws: u64,
    pub black: u64,
}

impl ExplorerMove {
    pub fn total(&self) -> u64 {
        self.white + self.draws + self.black
    }
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct ExplorerOpening {
    pub eco: String,
    pub name: String,
}

#[derive(Clone, Debug, Deserialize, Default)]
#[serde(default)]
pub struct ExplorerResult {
    pub white: u64,
    pub draws: u64,
    pub black: u64,
    pub moves: Vec<ExplorerMove>,
    pub opening: Option<ExplorerOpening>,
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => {
                (b as char).to_string()
            }
            _ => format!("%{:02X}", b),
        })
        .collect()
}

/// Parameter permintaan Opening Explorer Lichess.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ExplorerQuery {
    /// "masters", "lichess" atau "player"
    pub db: String,
    /// Kecepatan untuk db lichess/player, mis. "blitz,rapid,classical"
    pub speeds: String,
    /// Rentang rating untuk db lichess, mis. "1600,1800,2000"
    pub ratings: String,
    /// Nama pengguna Lichess untuk db player
    pub player: String,
    /// "white" / "black" untuk db player
    pub color: String,
}

impl ExplorerQuery {
    pub fn key(&self, fen: &str) -> String {
        format!(
            "{}|{}|{}|{}|{}|{}",
            self.db,
            self.speeds,
            self.ratings,
            self.player.to_lowercase(),
            self.color,
            fen
        )
    }
}

/// Opening Explorer Lichess (master, partai Lichess, atau partai seorang pemain Lichess).
pub fn explorer(fen: &str, q: &ExplorerQuery, token: &str) -> Result<ExplorerResult, String> {
    if token.trim().is_empty() {
        return Err("Explorer Lichess butuh token (gratis). Buat di lichess.org/account/oauth/token/create tanpa centang apa pun, lalu tempel di Pengaturan.".into());
    }
    let url = match q.db.as_str() {
        "lichess" => format!(
            "https://explorer.lichess.ovh/lichess?variant=standard&speeds={}&ratings={}&moves=15&topGames=0&recentGames=0&fen={}",
            enc(&q.speeds),
            enc(&q.ratings),
            enc(fen)
        ),
        "player" => {
            if q.player.trim().is_empty() {
                return Err("Isi nama pengguna Lichess.".into());
            }
            format!(
                "https://explorer.lichess.ovh/player?variant=standard&player={}&color={}&speeds={}&moves=15&recentGames=0&fen={}",
                enc(q.player.trim()),
                enc(&q.color),
                enc(&q.speeds),
                enc(fen)
            )
        }
        _ => format!("https://explorer.lichess.ovh/masters?moves=15&topGames=0&fen={}", enc(fen)),
    };
    match agent()
        .get(&url)
        .set("Authorization", &format!("Bearer {}", token.trim()))
        .call()
    {
        Ok(r) => {
            let text = r.into_string().map_err(|e| e.to_string())?;
            // Database pemain dikirim bertahap (NDJSON): baris terakhir = hasil paling lengkap
            let last = text
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            serde_json::from_str::<ExplorerResult>(last)
                .map_err(|e| format!("Jawaban explorer tidak terbaca: {}", e))
        }
        Err(ureq::Error::Status(401, _)) => Err("Token Lichess ditolak — buat token baru.".into()),
        Err(ureq::Error::Status(404, _)) => Err("Pemain tidak ditemukan di Lichess.".into()),
        Err(ureq::Error::Status(429, _)) => {
            Err("Batas permintaan Lichess tercapai, tunggu sebentar.".into())
        }
        Err(ureq::Error::Status(c, _)) => Err(format!("Explorer menjawab HTTP {}", c)),
        Err(e) => Err(format!("Gagal terhubung: {}", e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sources() {
        assert_eq!(
            parse_source("https://www.chess.com/member/SenopatiBN"),
            Some(Source::ChessCom("SenopatiBN".into()))
        );
        assert_eq!(
            parse_source("chess.com SenopatiBN"),
            Some(Source::ChessCom("SenopatiBN".into()))
        );
        assert_eq!(
            parse_source("lichess.org/@/DrNykterstein"),
            Some(Source::Lichess("DrNykterstein".into()))
        );
        assert_eq!(
            parse_source("lichess DrNykterstein"),
            Some(Source::Lichess("DrNykterstein".into()))
        );
        assert_eq!(
            parse_source("https://lichess.org/q7ZvsdUF"),
            Some(Source::LichessGame("q7ZvsdUF".into()))
        );
        assert_eq!(
            parse_source("https://example.com/games.pgn"),
            Some(Source::Url("https://example.com/games.pgn".into()))
        );
        assert_eq!(parse_source("halo"), None);
        assert_eq!(
            enc("rnbqkbnr/pp w KQkq - 0 1"),
            "rnbqkbnr/pp%20w%20KQkq%20-%200%201"
        );
    }
}
