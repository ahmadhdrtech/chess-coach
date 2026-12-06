//! Komentar otomatis untuk sebuah posisi: evaluasi, ancaman, peluang, kelemahan,
//! dan strategi yang disarankan. Tujuannya melatih kepekaan, bukan menghafal variasi.

use shakmaty::{Chess, Color, Position, Role};

use crate::analysis::win_pct;
use crate::engine::PvLine;
use crate::features::{self, color_name, role_name, Phase, TacticKind};

#[derive(Clone, Debug, Default)]
pub struct Section {
    pub title: String,
    pub items: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Commentary {
    pub headline: String,
    pub sections: Vec<Section>,
}

/// Bangun komentar untuk posisi `pos`. `pvs` opsional (multipv dari engine).
/// `perspective` = warna pemain (komentar ditulis untuk dia).
pub fn comment(pos: &Chess, pvs: &[PvLine], perspective: Color) -> Commentary {
    let mut c = Commentary::default();
    let b = pos.board();
    let me = perspective;
    let opp = me.other();
    let stm = pos.turn();
    let phase = features::phase(pos);

    if pos.is_checkmate() {
        c.headline = format!("Skakmat — {} menang.", color_name(stm.other()));
        return c;
    }
    if pos.is_stalemate() {
        c.headline = "Remis karena pat (stalemate).".into();
        return c;
    }
    if pos.is_insufficient_material() {
        c.headline = "Remis — materi tidak cukup untuk mat.".into();
        return c;
    }

    // ---------------- Evaluasi ----------------
    let mut eval_items = Vec::new();
    let mat = features::material_diff(b, me);
    eval_items.push(match mat {
        0 => "Materi seimbang.".to_string(),
        d if d > 0 => format!("Kamu unggul materi +{}.", d),
        d => format!("Kamu tertinggal materi {}.", d),
    });
    if let Some(top) = pvs.first() {
        let wp = win_pct(top.score, me);
        let verdict = if wp >= 85.0 {
            "kamu menang jelas"
        } else if wp >= 65.0 {
            "kamu unggul"
        } else if wp >= 55.0 {
            "kamu sedikit lebih baik"
        } else if wp > 45.0 {
            "posisi seimbang"
        } else if wp > 35.0 {
            "lawan sedikit lebih baik"
        } else if wp > 15.0 {
            "lawan unggul"
        } else {
            "lawan menang jelas"
        };
        c.headline = format!(
            "{} — {} (peluang menang kamu ±{:.0}%) · {}",
            top.score.display(),
            verdict,
            wp,
            phase.label()
        );
        if mat != 0 && ((mat > 0) != (wp > 50.0)) && (wp - 50.0).abs() > 8.0 {
            eval_items.push(
                "Evaluasi berlawanan dengan materi: ada kompensasi (inisiatif, raja lawan terbuka, atau taktik).".into(),
            );
        }
    } else {
        c.headline = format!("Giliran {} · {}", color_name(stm), phase.label());
    }
    c.sections.push(Section {
        title: "Evaluasi".into(),
        items: eval_items,
    });

    // ---------------- Ancaman ----------------
    let mut threat_items = Vec::new();
    if pos.is_check() {
        threat_items.push(format!(
            "{} sedang di-SKAK! Selamatkan raja dulu.",
            color_name(stm)
        ));
    }
    // Ancaman terhadap saya (apa yang lawan mau lakukan)
    let threats_vs_me: Vec<features::Tactic> = if stm == me {
        features::threats_against_side_to_move(pos)
    } else {
        features::opportunities(pos)
    };
    for t in threats_vs_me.iter().take(3) {
        let txt = match t.kind {
            TacticKind::Mate => format!("Lawan mengancam MAT: {}", t.text),
            _ => format!("Lawan mengancam {}", t.text),
        };
        threat_items.push(txt);
    }
    for h in features::hanging_pieces(b, me).iter().take(3) {
        threat_items.push(format!(
            "{} kamu di {} kurang terlindungi (bisa dimakan {} lawan, rugi ±{}).",
            role_name(h.role),
            h.square,
            role_name(h.attacker),
            h.gain
        ));
    }
    if threat_items.is_empty() {
        threat_items.push("Tidak ada ancaman langsung terhadapmu.".into());
    }
    c.sections.push(Section {
        title: "Ancaman lawan".into(),
        items: dedup(threat_items),
    });

    // ---------------- Peluang ----------------
    let mut opp_items = Vec::new();
    let my_ops: Vec<features::Tactic> = if stm == me {
        features::opportunities(pos)
    } else {
        // Saat giliran lawan: apa yang akan saya ancam jika lawan diam
        features::threats_against_side_to_move(pos)
    };
    for t in my_ops.iter().take(3) {
        opp_items.push(if stm == me {
            t.text.clone()
        } else {
            format!("Kamu mengancam {}", t.text)
        });
    }
    for h in features::hanging_pieces(b, opp).iter().take(2) {
        opp_items.push(format!(
            "{} lawan di {} lemah — bisa jadi sasaran.",
            role_name(h.role),
            h.square
        ));
    }
    if stm == me {
        for (i, l) in pvs.iter().take(3).enumerate() {
            let line = features::format_line(pos, &l.pv, 6);
            opp_items.push(format!(
                "Kandidat {} ({}): {}",
                i + 1,
                l.score.for_color(Color::White).display(),
                line
            ));
        }
    }
    if opp_items.is_empty() {
        opp_items.push("Belum ada taktik langsung — fokus pada rencana.".into());
    }
    c.sections.push(Section {
        title: "Peluang".into(),
        items: dedup(opp_items),
    });

    // ---------------- Keuntungan & kelemahan ----------------
    let mut adv = Vec::new();
    let ks_me = features::king_safety(b, me);
    let ks_opp = features::king_safety(b, opp);
    if ks_me.danger() >= 7 {
        adv.push(format!(
            "Raja kamu rawan (perisai pion {}, file terbuka di sekitar raja {}).",
            ks_me.shield, ks_me.open_files
        ));
    }
    if ks_opp.danger() >= 7 {
        adv.push(format!(
            "Raja lawan rawan (perisai pion {}, file terbuka {}) — peluang serangan.",
            ks_opp.shield, ks_opp.open_files
        ));
    }
    let ps_me = features::pawn_structure(b, me);
    let ps_opp = features::pawn_structure(b, opp);
    if !ps_me.passed.is_empty() {
        adv.push(format!(
            "Kamu punya pion bebas: {}.",
            squares(&ps_me.passed)
        ));
    }
    if !ps_opp.passed.is_empty() {
        adv.push(format!(
            "Lawan punya pion bebas: {} — awasi/blokade.",
            squares(&ps_opp.passed)
        ));
    }
    if !ps_me.isolated.is_empty() {
        adv.push(format!(
            "Pion terisolasi kamu: {}.",
            squares(&ps_me.isolated)
        ));
    }
    if !ps_opp.isolated.is_empty() {
        adv.push(format!(
            "Pion terisolasi lawan: {} — sasaran jangka panjang.",
            squares(&ps_opp.isolated)
        ));
    }
    if !ps_me.doubled_files.is_empty() {
        adv.push(format!(
            "Pion dobel kamu di file {}.",
            files(&ps_me.doubled_files)
        ));
    }
    let bp_me = features::has_bishop_pair(b, me);
    let bp_opp = features::has_bishop_pair(b, opp);
    if bp_me && !bp_opp {
        adv.push("Kamu punya pasangan gajah — keuntungan di posisi terbuka.".into());
    } else if bp_opp && !bp_me {
        adv.push("Lawan punya pasangan gajah — jaga posisi tetap tertutup.".into());
    }
    if phase == Phase::Opening {
        let u_me = features::undeveloped_minors(b, me);
        let u_opp = features::undeveloped_minors(b, opp);
        if u_me > u_opp {
            adv.push(format!(
                "Perkembanganmu tertinggal ({} buah minor belum keluar).",
                u_me
            ));
        } else if u_opp > u_me {
            adv.push(format!(
                "Kamu unggul perkembangan (lawan masih {} buah minor di rumah).",
                u_opp
            ));
        }
    }
    let open = features::open_files(b);
    if !open.is_empty() {
        adv.push(format!(
            "File terbuka: {} — tempat ideal untuk benteng.",
            files(&open)
        ));
    }
    if adv.is_empty() {
        adv.push("Tidak ada ketimpangan struktural yang menonjol.".into());
    }
    c.sections.push(Section {
        title: "Keuntungan & kelemahan".into(),
        items: adv,
    });

    // ---------------- Strategi ----------------
    c.sections.push(Section {
        title: "Strategi yang disarankan".into(),
        items: strategy(pos, me, pvs),
    });
    c
}

fn strategy(pos: &Chess, me: Color, pvs: &[PvLine]) -> Vec<String> {
    let b = pos.board();
    let opp = me.other();
    let phase = features::phase(pos);
    let mut s = Vec::new();
    let wp = pvs.first().map(|l| win_pct(l.score, me)).unwrap_or(50.0);
    let mat = features::material_diff(b, me);
    let ks_me = features::king_safety(b, me);
    let ks_opp = features::king_safety(b, opp);

    match phase {
        Phase::Opening => {
            if features::undeveloped_minors(b, me) >= 2 {
                s.push("Kembangkan Kuda & Gajah ke petak aktif sebelum menyerang.".into());
            }
            if !ks_me.castled && pos.castles().has_color(me) {
                s.push("Rokade segera untuk mengamankan raja dan menghubungkan benteng.".into());
            }
            s.push("Kuasai pusat (d4/e4/d5/e5) dengan pion dan buah; jangan gerakkan buah yang sama dua kali tanpa alasan.".into());
        }
        Phase::Middlegame => {
            let kf_me = b.king_of(me).map(|k| k.file() as i32).unwrap_or(4);
            let kf_opp = b.king_of(opp).map(|k| k.file() as i32).unwrap_or(4);
            if ks_me.castled && ks_opp.castled && (kf_me - kf_opp).abs() >= 4 {
                s.push("Rokade berlawanan arah: yang lebih cepat menyerang menang — dorong pion ke arah raja lawan.".into());
            }
            if ks_opp.danger() >= 7 && wp >= 45.0 {
                s.push("Raja lawan terbuka: bawa Ratu & Benteng ke sana, cari pengorbanan untuk membuka garis.".into());
            }
            if ks_me.danger() >= 7 {
                s.push("Prioritaskan pertahanan raja: tukar buah penyerang lawan, tutup garis ke rajamu.".into());
            }
        }
        Phase::Endgame => {
            s.push("Aktifkan raja — di endgame raja adalah buah penyerang yang kuat.".into());
            if !features::pawn_structure(b, me).passed.is_empty() {
                s.push("Dorong pion bebas didukung raja/benteng; benteng diletakkan DI BELAKANG pion bebas.".into());
            }
            if !features::pawn_structure(b, opp).passed.is_empty() {
                s.push(
                    "Blokade pion bebas lawan (idealnya dengan Kuda) dan bawa raja ke depannya."
                        .into(),
                );
            }
        }
    }

    if mat >= 2 || wp >= 75.0 {
        s.push("Kamu unggul: sederhanakan dengan menukar buah (bukan pion), hindari risiko dan amankan raja.".into());
    } else if mat <= -2 || wp <= 25.0 {
        s.push("Kamu tertinggal: hindari pertukaran, ciptakan komplikasi dan kejar inisiatif/kesempatan remis.".into());
    }

    if features::has_bishop_pair(b, me) && features::open_files(b).len() >= 2 {
        s.push("Buka posisi agar pasangan gajah bekerja maksimal.".into());
    }
    let open = features::open_files(b);
    let my_rooks = b.by_color(me) & b.by_role(Role::Rook);
    if !open.is_empty() && my_rooks.any() {
        let on_open = my_rooks.into_iter().any(|r| open.contains(&r.file()));
        if !on_open {
            s.push(format!(
                "Tempatkan benteng di file terbuka ({}).",
                files(&open)
            ));
        }
    }
    let ps_opp = features::pawn_structure(b, opp);
    if !ps_opp.isolated.is_empty() && phase != Phase::Opening {
        s.push(
            "Blokade petak di depan pion terisolasi lawan dan tekan pion itu dengan buah.".into(),
        );
    }
    if s.is_empty() {
        s.push("Perbaiki buah terburukmu dan cari petak kuat (outpost) untuk Kuda.".into());
    }
    s.truncate(5);
    s
}

fn squares(v: &[shakmaty::Square]) -> String {
    v.iter()
        .map(|s| s.to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn files(v: &[shakmaty::File]) -> String {
    v.iter()
        .map(|f| f.char().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}

fn dedup(v: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for x in v {
        if !out.contains(&x) {
            out.push(x);
        }
    }
    out
}

/// Peringatan singkat sebelum pemain melangkah (mode "Peringatan ancaman").
pub fn quick_warning(pos: &Chess) -> Option<String> {
    if pos.is_check() {
        return Some("Kamu sedang di-skak!".into());
    }
    let threats = features::threats_against_side_to_move(pos);
    let t = threats.first()?;
    if t.kind == TacticKind::Mate || t.gain >= 2 {
        Some(match t.kind {
            TacticKind::Mate => {
                "⚠ Lawan mengancam MAT. Cari dulu ancamannya sebelum melangkah.".to_string()
            }
            TacticKind::Fork => "⚠ Lawan mengancam garpu. Apa langkah terakhirnya?".to_string(),
            _ => format!("⚠ Lawan mengancam memenangkan materi (±{}).", t.gain),
        })
    } else {
        None
    }
}
