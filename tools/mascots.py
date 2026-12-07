#!/usr/bin/env python3
"""Generator karakter maskot Chess Coach (SVG).

Semua karakter adalah desain orisinal: bidak catur bergaya kartun dengan wajah ekspresif.
Jalankan:  python3 tools/mascots.py   -> menulis assets/mascot/<karakter>_<ekspresi>.svg

Pemeran
- bidu   : Pion, sahabat pengguna. Perjalanan belajar = pion maju menuju promosi.
- lompa  : Kuda, mentor taktik (jenaka, gesit).
- dirga  : Gajah, mentor strategi (tenang, bijak, berkacamata).
- teguh  : Benteng, mentor endgame (kokoh, disiplin, irit kata).
- sri    : Ratu, mentor pembukaan (anggun, standar tinggi).
- wira   : Raja, penjaga keselamatan raja (sepuh, mudah cemas -> komedi).
- bayang : Rival — bayangan engine (misterius, menantang, menghormati yang menang).
"""
import os

OUT = os.path.join(os.path.dirname(__file__), "..", "assets", "mascot")
INK = "#26262b"
SW = 4.5

CHARS = {
    "bidu":   dict(fill="#f4ecd8", shade="#e0d3b5", accent="#7fb04f"),
    "lompa":  dict(fill="#ef9b4e", shade="#d27a2c", accent="#8a4a14"),
    "dirga":  dict(fill="#64a3dc", shade="#4a86c0", accent="#2f5f8f"),
    "teguh":  dict(fill="#a3a8b0", shade="#878d96", accent="#6b7079"),
    "sri":    dict(fill="#ae86dd", shade="#9068c4", accent="#f2c94c"),
    "wira":   dict(fill="#e8b947", shade="#c99a26", accent="#b07f14"),
    "bayang": dict(fill="#1d1d25", shade="#121218", accent="#ff5a4e"),
}

EXPRS = ["senang", "bangga", "kaget", "berpikir", "cemas", "sedih", "bertekad", "ngantuk", "pesta"]

# ekspresi -> (mata, alis, mulut, ekstra)
FACE = {
    "senang":   ("normal", "neutral", "smile", ["blush"]),
    "bangga":   ("happy", "raised", "grin", ["blush", "sparkles"]),
    "kaget":    ("wide", "high", "bigo", ["sweat"]),
    "berpikir": ("look", "quizzical", "side", ["dots"]),
    "cemas":    ("small", "worried", "wavy", ["sweat"]),
    "sedih":    ("normal", "worried", "frown", ["tear"]),
    "bertekad": ("normal", "determined", "firm", []),
    "ngantuk":  ("closed", "relaxed", "o", ["zzz"]),
    "pesta":    ("happy", "raised", "grin", ["blush", "confetti"]),
}


def eyes(cx, cy, s, kind, glow=None):
    dx = 15 * s
    out = []
    col = glow or INK
    for sx in (-1, 1):
        x = cx + sx * dx
        if kind in ("normal", "look", "small"):
            rx, ry = (5.2 * s, 7.2 * s) if kind != "small" else (4 * s, 5.2 * s)
            ox, oy = (2.2 * s, -2.6 * s) if kind == "look" else (0, 0)
            out.append(f'<ellipse cx="{x+ox:.1f}" cy="{cy+oy:.1f}" rx="{rx:.1f}" ry="{ry:.1f}" fill="{col}"/>')
            if not glow:
                out.append(f'<circle cx="{x+ox+1.8*s:.1f}" cy="{cy+oy-2.6*s:.1f}" r="{1.9*s:.1f}" fill="#fff"/>')
        elif kind == "wide":
            out.append(f'<circle cx="{x:.1f}" cy="{cy:.1f}" r="{9*s:.1f}" fill="#fff" stroke="{INK}" stroke-width="{3*s:.1f}"/>')
            out.append(f'<circle cx="{x:.1f}" cy="{cy+1*s:.1f}" r="{3.6*s:.1f}" fill="{col}"/>')
        elif kind == "happy":
            out.append(f'<path d="M{x-6.5*s:.1f} {cy+2.5*s:.1f} Q{x:.1f} {cy-7*s:.1f} {x+6.5*s:.1f} {cy+2.5*s:.1f}" fill="none" stroke="{col}" stroke-width="{4*s:.1f}" stroke-linecap="round"/>')
        elif kind == "closed":
            out.append(f'<path d="M{x-6*s:.1f} {cy:.1f} Q{x:.1f} {cy+4.5*s:.1f} {x+6*s:.1f} {cy:.1f}" fill="none" stroke="{col}" stroke-width="{3.6*s:.1f}" stroke-linecap="round"/>')
    return out


def brows(cx, cy, s, kind):
    dx = 15 * s
    y = cy - 13 * s
    sh = {
        "neutral": (0, 0, -1.5),
        "relaxed": (1.5, 1.5, -0.5),
        "raised": (-3, -3, -3),
        "high": (-6, -6, -3),
        "worried": (-1, 3.5, 0),   # sisi dalam naik
        "determined": (1, -3.5, 0),  # sisi dalam turun
    }
    out = []
    if kind == "quizzical":
        for sx, lift in ((-1, 1), (1, -5)):
            x = cx + sx * dx
            out.append(f'<path d="M{x-6*s:.1f} {y+lift*s:.1f} Q{x:.1f} {y+(lift-3)*s:.1f} {x+6*s:.1f} {y+lift*s:.1f}" fill="none" stroke="{INK}" stroke-width="{3.4*s:.1f}" stroke-linecap="round"/>')
        return out
    inner, outer, arc = sh[kind]
    for sx in (-1, 1):
        x = cx + sx * dx
        xi, xo = x - sx * 6 * s, x + sx * 6 * s
        yi = y + (inner if kind != "worried" else -inner) * s if kind in ("worried",) else y + inner * s
        # worried: dalam lebih tinggi; determined: dalam lebih rendah
        if kind == "worried":
            yi, yo = y - 3.5 * s, y + 1.5 * s
        elif kind == "determined":
            yi, yo = y + 3 * s, y - 2.5 * s
        else:
            yi, yo = y + inner * s, y + outer * s
        mx = (xi + xo) / 2
        my = (yi + yo) / 2 + arc * s
        out.append(f'<path d="M{xi:.1f} {yi:.1f} Q{mx:.1f} {my:.1f} {xo:.1f} {yo:.1f}" fill="none" stroke="{INK}" stroke-width="{3.4*s:.1f}" stroke-linecap="round"/>')
    return out


def mouth(mx, my, s, kind, glow=None):
    w = 9 * s
    st = f'fill="none" stroke="{INK}" stroke-width="{3.6*s:.1f}" stroke-linecap="round" stroke-linejoin="round"'
    if kind == "smile":
        return [f'<path d="M{mx-w:.1f} {my-1*s:.1f} Q{mx:.1f} {my+8*s:.1f} {mx+w:.1f} {my-1*s:.1f}" {st}/>']
    if kind == "grin":
        return [f'<path d="M{mx-11*s:.1f} {my-3*s:.1f} Q{mx:.1f} {my-1*s:.1f} {mx+11*s:.1f} {my-3*s:.1f} Q{mx+9*s:.1f} {my+11*s:.1f} {mx:.1f} {my+11*s:.1f} Q{mx-9*s:.1f} {my+11*s:.1f} {mx-11*s:.1f} {my-3*s:.1f} Z" fill="{INK}" stroke="{INK}" stroke-width="{2.4*s:.1f}" stroke-linejoin="round"/>',
                f'<path d="M{mx-5*s:.1f} {my+8*s:.1f} Q{mx:.1f} {my+3*s:.1f} {mx+5*s:.1f} {my+8*s:.1f} Q{mx:.1f} {my+10.5*s:.1f} {mx-5*s:.1f} {my+8*s:.1f} Z" fill="#e8737a"/>']
    if kind == "bigo":
        return [f'<ellipse cx="{mx:.1f}" cy="{my+3*s:.1f}" rx="{6.5*s:.1f}" ry="{8.5*s:.1f}" fill="{INK}"/>']
    if kind == "o":
        return [f'<ellipse cx="{mx:.1f}" cy="{my+2*s:.1f}" rx="{3.4*s:.1f}" ry="{4*s:.1f}" fill="{INK}"/>']
    if kind == "frown":
        return [f'<path d="M{mx-w:.1f} {my+5*s:.1f} Q{mx:.1f} {my-4*s:.1f} {mx+w:.1f} {my+5*s:.1f}" {st}/>']
    if kind == "wavy":
        return [f'<path d="M{mx-10*s:.1f} {my+2*s:.1f} q{3.3*s:.1f} {-4*s:.1f} {6.6*s:.1f} 0 q{3.3*s:.1f} {4*s:.1f} {6.6*s:.1f} 0 q{3.3*s:.1f} {-4*s:.1f} {6.6*s:.1f} 0" {st}/>']
    if kind == "side":
        return [f'<path d="M{mx-6*s:.1f} {my+3*s:.1f} Q{mx+2*s:.1f} {my+4*s:.1f} {mx+8*s:.1f} {my-1*s:.1f}" {st}/>']
    if kind == "firm":
        return [f'<path d="M{mx-8*s:.1f} {my+1*s:.1f} Q{mx:.1f} {my+4*s:.1f} {mx+8*s:.1f} {my+1*s:.1f}" {st}/>']
    if kind == "smirk":
        c = glow or INK
        return [f'<path d="M{mx-9*s:.1f} {my+2*s:.1f} Q{mx:.1f} {my+5*s:.1f} {mx+9*s:.1f} {my-3*s:.1f}" fill="none" stroke="{c}" stroke-width="{3.4*s:.1f}" stroke-linecap="round"/>']
    return []


def extras(cx, cy, s, items, top):
    out = []
    for it in items:
        if it == "blush":
            for sx in (-1, 1):
                out.append(f'<ellipse cx="{cx+sx*24*s:.1f}" cy="{cy+9*s:.1f}" rx="{6*s:.1f}" ry="{3.6*s:.1f}" fill="#f08a8a" opacity="0.55"/>')
        elif it == "sweat":
            x, y = cx + 34 * s, cy - 18 * s
            out.append(f'<path d="M{x:.1f} {y-10*s:.1f} C{x+7*s:.1f} {y:.1f} {x+6*s:.1f} {y+8*s:.1f} {x:.1f} {y+8*s:.1f} C{x-6*s:.1f} {y+8*s:.1f} {x-7*s:.1f} {y:.1f} {x:.1f} {y-10*s:.1f} Z" fill="#8cc8f2" stroke="{INK}" stroke-width="2.5"/>')
        elif it == "tear":
            x, y = cx - 17 * s, cy + 9 * s
            out.append(f'<path d="M{x:.1f} {y:.1f} C{x+5*s:.1f} {y+8*s:.1f} {x+4*s:.1f} {y+13*s:.1f} {x:.1f} {y+13*s:.1f} C{x-4*s:.1f} {y+13*s:.1f} {x-5*s:.1f} {y+8*s:.1f} {x:.1f} {y:.1f} Z" fill="#8cc8f2" stroke="{INK}" stroke-width="2"/>')
        elif it == "sparkles":
            for (x, y, r) in ((cx - 52 * s, top + 6, 9), (cx + 54 * s, top + 22, 7), (cx + 40 * s, top - 8, 5)):
                out.append(star(x, y, r, "#f2c94c"))
        elif it == "confetti":
            cols = ["#f2c94c", "#7fb04f", "#64a3dc", "#ef6f6c", "#ae86dd"]
            pts = [(-62, -6), (-48, -26), (52, -20), (66, 4), (-70, 26), (70, 34), (0, -40), (-30, -44), (34, -44)]
            for i, (dx, dy) in enumerate(pts):
                x, y = cx + dx * s, top + dy * s + 20
                out.append(f'<rect x="{x:.1f}" y="{y:.1f}" width="7" height="12" rx="2" fill="{cols[i % 5]}" transform="rotate({(i*37)%90-45} {x:.1f} {y:.1f})"/>')
        elif it == "dots":
            for i, r in enumerate((3.5, 5, 7)):
                out.append(f'<circle cx="{cx+38*s+i*10*s:.1f}" cy="{top+14-i*12*s:.1f}" r="{r*s:.1f}" fill="#ffffff" stroke="{INK}" stroke-width="2.5"/>')
        elif it == "zzz":
            # huruf Z digambar sebagai garis (renderer aplikasi tidak memuat font untuk SVG)
            for i, sz in enumerate((9, 12, 15)):
                x, y = cx + 34 * s + i * 12 * s, top + 8 - i * 15 * s
                out.append(f'<path d="M{x:.1f} {y:.1f} h{sz} l{-sz} {sz} h{sz}" fill="none" stroke="#9fb8e8" stroke-width="3.2" stroke-linecap="round" stroke-linejoin="round"/>')
    return out


def star(x, y, r, col):
    import math
    pts = []
    for i in range(8):
        ang = math.pi / 4 * i - math.pi / 2
        rr = r if i % 2 == 0 else r * 0.38
        pts.append(f"{x+rr*math.cos(ang):.1f},{y+rr*math.sin(ang):.1f}")
    return f'<polygon points="{" ".join(pts)}" fill="{col}" stroke="{INK}" stroke-width="1.6" stroke-linejoin="round"/>'


def base(c):
    return f'<rect x="38" y="200" width="124" height="26" rx="11" fill="{c["shade"]}" stroke="{INK}" stroke-width="{SW}"/>'


def body(name, c):
    f, sh, ac = c["fill"], c["shade"], c["accent"]
    st = f'stroke="{"#6b2b33" if name == "bayang" else INK}" stroke-width="{SW}" stroke-linejoin="round"'
    if name in ("bidu", "bayang"):
        parts = [
            f'<path d="M58 204 C60 166 78 146 84 126 L116 126 C122 146 140 166 142 204 Z" fill="{f}" {st}/>',
            f'<ellipse cx="100" cy="124" rx="32" ry="9" fill="{sh}" {st}/>',
            f'<circle cx="100" cy="78" r="44" fill="{f}" {st}/>',
        ]
        if name == "bidu":
            parts.append(f'<path d="M70 120 Q100 134 130 120 L132 130 Q100 144 68 130 Z" fill="{ac}" {st}/>')
            parts.append(f'<path d="M116 132 Q132 146 124 168 L112 162 Q118 148 106 138 Z" fill="{ac}" {st}/>')
        return parts, (100, 74, 1.3), 34
    if name == "lompa":
        return [
            f'<path d="M58 204 C60 172 72 154 80 140 C66 134 48 126 42 110 C36 94 46 80 60 76 C64 56 80 36 104 30 L110 14 L122 32 C150 42 160 80 154 112 C150 144 138 170 144 204 Z" fill="{f}" {st}/>',
            f'<path d="M124 34 C150 48 158 84 152 116 C148 140 140 164 144 200 L134 200 C130 170 138 142 140 116 C144 88 138 58 118 40 Z" fill="{ac}" opacity="0.85"/>',
            f'<ellipse cx="54" cy="104" rx="5" ry="3.5" fill="{INK}"/>',
        ], (98, 74, 1.05), 30
    if name == "dirga":
        return [
            f'<path d="M64 204 C66 170 82 152 86 134 L114 134 C118 152 134 170 136 204 Z" fill="{f}" {st}/>',
            f'<ellipse cx="100" cy="132" rx="34" ry="9" fill="{sh}" {st}/>',
            f'<path d="M100 24 C70 48 60 74 64 98 C68 118 84 128 100 128 C116 128 132 118 136 98 C140 74 130 48 100 24 Z" fill="{f}" {st}/>',
            f'<path d="M120 44 L104 68" stroke="{ac}" stroke-width="6" stroke-linecap="round"/>',
            f'<circle cx="100" cy="18" r="9" fill="{f}" {st}/>',
        ], (100, 94, 1.05), 22
    if name == "teguh":
        return [
            f'<path d="M64 204 L72 132 L128 132 L136 204 Z" fill="{f}" {st}/>',
            f'<path d="M56 40 L78 40 L78 58 L90 58 L90 40 L110 40 L110 58 L122 58 L122 40 L144 40 L144 128 Q144 136 136 136 L64 136 Q56 136 56 128 Z" fill="{f}" {st}/>',
            f'<path d="M72 160 H96 M104 176 H128 M76 188 H100" stroke="{sh}" stroke-width="4" stroke-linecap="round"/>',
            f'<path d="M58 66 H142" stroke="{sh}" stroke-width="4"/>',
        ], (100, 96, 1.2), 40
    if name == "sri":
        return [
            f'<path d="M62 204 C64 170 80 150 86 134 L114 134 C120 150 136 170 138 204 Z" fill="{f}" {st}/>',
            f'<ellipse cx="100" cy="132" rx="36" ry="9" fill="{sh}" {st}/>',
            f'<path d="M56 70 L68 34 L84 62 L100 24 L116 62 L132 34 L144 70 C146 112 128 130 100 130 C72 130 54 112 56 70 Z" fill="{f}" {st}/>',
            f'<circle cx="68" cy="31" r="7" fill="{ac}" {st}/>',
            f'<circle cx="100" cy="21" r="8" fill="{ac}" {st}/>',
            f'<circle cx="132" cy="31" r="7" fill="{ac}" {st}/>',
            f'<path d="M60 72 Q100 84 140 72" fill="none" stroke="{ac}" stroke-width="5" stroke-linecap="round"/>',
        ], (100, 98, 1.1), 22
    if name == "wira":
        return [
            f'<path d="M62 204 C64 170 80 150 86 134 L114 134 C120 150 136 170 138 204 Z" fill="{f}" {st}/>',
            f'<ellipse cx="100" cy="132" rx="36" ry="9" fill="{sh}" {st}/>',
            f'<path d="M60 66 C60 52 140 52 140 66 C142 104 128 130 100 130 C72 130 58 104 60 66 Z" fill="{f}" {st}/>',
            f'<path d="M94 8 H106 V22 H118 V34 H106 V54 H94 V34 H82 V22 H94 Z" fill="{ac}" {st}/>',
            f'<path d="M62 70 Q100 80 138 70" fill="none" stroke="{ac}" stroke-width="5" stroke-linecap="round"/>',
        ], (100, 90, 1.05), 40
    raise ValueError(name)


def mustache(cx, cy, s):
    return f'<path d="M{cx:.1f} {cy:.1f} C{cx-8*s:.1f} {cy-6*s:.1f} {cx-20*s:.1f} {cy-4*s:.1f} {cx-24*s:.1f} {cy+6*s:.1f} C{cx-14*s:.1f} {cy+2*s:.1f} {cx-6*s:.1f} {cy+6*s:.1f} {cx:.1f} {cy+2*s:.1f} C{cx+6*s:.1f} {cy+6*s:.1f} {cx+14*s:.1f} {cy+2*s:.1f} {cx+24*s:.1f} {cy+6*s:.1f} C{cx+20*s:.1f} {cy-4*s:.1f} {cx+8*s:.1f} {cy-6*s:.1f} {cx:.1f} {cy:.1f} Z" fill="#f4f1ea" stroke="{INK}" stroke-width="2.6" stroke-linejoin="round"/>'


def character(name, expr):
    c = CHARS[name]
    parts = [base(c)] if name != "bayang" else []
    bp, (fx, fy, s), top = body(name, c)
    if name == "bayang":
        parts.append('<defs><filter id="g" x="-50%" y="-50%" width="200%" height="200%"><feGaussianBlur stdDeviation="4"/></filter></defs>')
        parts.append(f'<path d="M40 214 Q60 198 80 212 Q100 196 120 212 Q140 198 160 214 Q150 226 130 222 Q110 232 90 222 Q70 232 50 224 Z" fill="#2a2a35" opacity="0.9"/>')
    parts += bp
    e, b, m, ex = FACE[expr]
    glow = None
    if name == "bayang":
        glow = c["accent"]
        if e in ("normal", "small", "look"):
            for sx in (-1, 1):
                parts.append(f'<ellipse cx="{fx+sx*15*s:.1f}" cy="{fy:.1f}" rx="9" ry="9" fill="{glow}" opacity="0.7" filter="url(#g)"/>')
    # Lompa: mulut di moncong
    if name == "lompa":
        mpos = (60, 116)
    else:
        mpos = (fx, fy + (19 if name == "bidu" else 20) * s)
    face = []
    if name == "dirga":
        for sx in (-1, 1):
            face.append(f'<circle cx="{fx+sx*15*s:.1f}" cy="{fy:.1f}" r="{11.5*s:.1f}" fill="#ffffff" fill-opacity="0.35" stroke="{INK}" stroke-width="3"/>')
        face.append(f'<path d="M{fx-4*s:.1f} {fy:.1f} Q{fx:.1f} {fy-3*s:.1f} {fx+4*s:.1f} {fy:.1f}" fill="none" stroke="{INK}" stroke-width="3"/>')
    face += eyes(fx, fy, s, e, glow)
    if name != "bayang":
        face += brows(fx, fy, s, b)
    else:
        # alis bayang: tajam, selalu sedikit menantang
        for sx in (-1, 1):
            x = fx + sx * 15 * s
            face.append(f'<path d="M{x-sx*7:.1f} {fy-9:.1f} L{x+sx*8:.1f} {fy-15:.1f}" stroke="{glow}" stroke-width="3" stroke-linecap="round"/>')
    if name == "wira":
        face.append(mustache(fx, fy + 15 * s, s))
        mpos = (fx, fy + 26 * s)
    if name == "bayang":
        mk = {"senang": "smirk", "bangga": "smirk", "bertekad": "smirk"}.get(expr, m)
        face += mouth(*mpos, s, mk, glow)
    else:
        face += mouth(*mpos, s, m)
    face += extras(fx, fy, s, [x for x in ex if not (name == "bayang" and x == "blush")], top)
    if expr == "pesta" and name == "bidu":
        face.append(f'<path d="M86 40 L100 2 L114 40 Z" fill="#ef6f6c" stroke="{INK}" stroke-width="3.5" stroke-linejoin="round"/>')
        face.append(f'<circle cx="100" cy="2" r="5" fill="#f2c94c" stroke="{INK}" stroke-width="2.5"/>')
    parts += face
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="-20 -14 240 252" width="240" height="252">' + "".join(parts) + "</svg>"


def main():
    os.makedirs(OUT, exist_ok=True)
    n = 0
    for name in CHARS:
        for expr in EXPRS:
            with open(os.path.join(OUT, f"{name}_{expr}.svg"), "w") as fh:
                fh.write(character(name, expr))
            n += 1
    # Data Rust: semua SVG di-embed ke aplikasi (src/mascot_data.rs)
    rs = os.path.join(os.path.dirname(__file__), "..", "src", "mascot_data.rs")
    with open(rs, "w") as fh:
        fh.write("// Dibuat otomatis oleh tools/mascots.py — jangan diedit manual.\n")
        fh.write("pub const SVGS: &[(&str, &str)] = &[\n")
        for name in CHARS:
            for expr in EXPRS:
                fh.write(f'    ("{name}_{expr}", include_str!("../assets/mascot/{name}_{expr}.svg")),\n')
        fh.write("];\n")
    print(f"{n} file ditulis ke {os.path.abspath(OUT)}")


if __name__ == "__main__":
    main()
