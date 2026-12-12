#!/usr/bin/env python3
"""Draw assets/icon.png (1024 px) to match assets/icon.svg, using Pillow only.

Then: npx tauri icon assets/icon.png -o src-tauri/icons   (makes the .ico, .icns and PNG sizes)
"""
from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
S = 4  # draw at 4x and shrink, for smooth edges
N = 1024 * S


def hexrgb(h):
    return tuple(int(h[i:i + 2], 16) for i in (1, 3, 5))


def main():
    bg = Image.new("RGBA", (N, N))
    a, b = hexrgb("#2c140e"), hexrgb("#5c2615")
    px = bg.load()
    for y in range(0, N, S):
        for x in range(0, N, S):
            t = (x + y) / (2 * N)
            c = tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(3)) + (255,)
            for dy in range(S):
                for dx in range(S):
                    px[x + dx, y + dy] = c
    mask = Image.new("L", (N, N), 0)
    ImageDraw.Draw(mask).rounded_rectangle([32 * S, 32 * S, 992 * S, 992 * S], radius=200 * S, fill=255)
    img = Image.new("RGBA", (N, N), (0, 0, 0, 0))
    img.paste(bg, (0, 0), mask)
    d = ImageDraw.Draw(img)
    s = lambda pts: [(x * S, y * S) for x, y in pts]
    d.polygon(s([(272, 160), (640, 160), (784, 304), (784, 864), (272, 864)]), fill="#f7ebdf")
    d.polygon(s([(640, 160), (640, 304), (784, 304)]), fill="#e5573b")
    d.rounded_rectangle([344 * S, 372 * S, 712 * S, 436 * S], radius=10 * S, fill="#d9a441")
    for y, w in ((482, 352), (556, 352), (630, 240)):
        d.rounded_rectangle([352 * S, y * S, (352 + w) * S, (y + 28) * S], radius=14 * S, fill="#8a6a55")
    pts = s([(352, 780), (400, 724), (432, 784), (476, 716), (512, 780), (560, 744), (704, 744)])
    d.line(pts, fill="#e5573b", width=30 * S, joint="curve")
    for x, y in (pts[0], pts[-1]):
        r = 15 * S
        d.ellipse([x - r, y - r, x + r, y + r], fill="#e5573b")
    out = img.resize((1024, 1024), Image.LANCZOS)
    out.save(ROOT / "assets" / "icon.png")
    out.resize((256, 256), Image.LANCZOS).save(ROOT / "public" / "icon.png")
    print("wrote assets/icon.png and public/icon.png")


if __name__ == "__main__":
    main()
