"""Buat thumbnail README/portofolio dari screenshot aplikasi.

    python tools/thumbnail.py
"""
from PIL import Image, ImageDraw, ImageFilter, ImageFont

F = "assets/fonts/"
W, H = 1600, 900
img = Image.new("RGB", (W, H), (0x16, 0x26, 0x10))
d = ImageDraw.Draw(img)
# gradasi + motif papan
for y in range(H):
    t = y / H
    d.line([(0, y), (W, y)], fill=(int(0x1d + 8 * t), int(0x33 - 10 * t), int(0x14 - 4 * t)))
cell = 70
for r in range(14):
    for c in range(24):
        if (r + c) % 2 == 0 and c > 10:
            a = max(0, 18 - abs(c - 18) * 2 - r)
            if a:
                ov = Image.new("RGBA", (cell, cell), (154, 203, 99, a))
                img.paste(ov, (c * cell - 20, r * cell - 30), ov)

icon = Image.open("assets/icon/icon256.png").resize((96, 96), Image.LANCZOS)
img.paste(icon, (90, 110), icon)
bold = ImageFont.truetype(F + "Poppins-Bold.ttf", 70)
semi = ImageFont.truetype(F + "Poppins-SemiBold.ttf", 25)
reg = ImageFont.truetype(F + "Poppins-Regular.ttf", 23)
d.text((90, 230), "Chess Coach", font=bold, fill="white")
d.text((92, 330), "Pelatih catur desktop bertenaga Stockfish", font=semi, fill=(0x9a, 0xcb, 0x63))
y = 410
for t in [
    "Game Review ala chess.com",
    "Pelatih menjelaskan langkah demi langkah",
    "Statistik kesalahan & rencana belajar",
    "Ekspor review ke PDF & Word",
]:
    d.ellipse((94, y + 12, 106, y + 24), fill=(0x84, 0xb8, 0x4e))
    d.text((122, y), t, font=reg, fill=(0xe4, 0xec, 0xdc))
    y += 48
pill = ImageFont.truetype(F + "Poppins-SemiBold.ttf", 19)
x = 90
for t in ["Gratis", "Open source · GPL-3.0", "Windows 10/11"]:
    w = d.textlength(t, font=pill) + 36
    d.rounded_rectangle((x, 640, x + w, 684), 22, fill=(0x2a, 0x45, 0x1d), outline=(0x84, 0xb8, 0x4e), width=2)
    d.text((x + 18, 648), t, font=pill, fill="white")
    x += w + 14

shot = Image.open("docs/screenshots/04-variasi-di-papan.png").convert("RGB")
sw = 800
shot = shot.resize((sw, int(shot.height * sw / shot.width)), Image.LANCZOS)
sx, sy = W - sw - 60, (H - shot.height) // 2 + 20
shadow = Image.new("RGBA", (shot.width + 80, shot.height + 80), (0, 0, 0, 0))
ImageDraw.Draw(shadow).rounded_rectangle((40, 50, shot.width + 40, shot.height + 50), 18, fill=(0, 0, 0, 150))
shadow = shadow.filter(ImageFilter.GaussianBlur(22))
img.paste(shadow, (sx - 40, sy - 40), shadow)
mask = Image.new("L", shot.size, 0)
ImageDraw.Draw(mask).rounded_rectangle((0, 0, shot.width, shot.height), 14, fill=255)
img.paste(shot, (sx, sy), mask)
d.rounded_rectangle((sx - 1, sy - 1, sx + shot.width, sy + shot.height), 14, outline=(0x84, 0xb8, 0x4e), width=2)

img.save("docs/images/thumbnail-1600x900.png", optimize=True)
img.save("docs/images/thumbnail-1600x900.jpg", quality=90)
small = img.resize((1280, 720), Image.LANCZOS)
small.save("docs/images/thumbnail-1280x720.png", optimize=True)
small.save("docs/images/thumbnail-1280x720.jpg", quality=90)
print("ok")
