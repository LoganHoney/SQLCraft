#!/usr/bin/env python3
"""Draws flatpak/io.github.loganhoney.SQLCraft.svg as PNGs in flatpak/icons/.

The SVG is a handful of simple shapes, so they are drawn again here with
Pillow (8x oversampled, then scaled down) instead of needing an SVG renderer.
Keep this in step with the SVG when the icon changes.

    python3 tools/render-icon.py
"""

from pathlib import Path

from PIL import Image, ImageDraw

S = 8  # oversampling
PLUM = "#7b2d8e"
CREAM = "#eee8dd"
BLACK = "#000000"
SIZES = [256, 128, 64, 48, 32]


def p(*v):
    return [x * S for x in v]


def ellipse(d, cx, cy, rx, ry, fill):
    d.ellipse(p(cx - rx, cy - ry, cx + rx, cy + ry), fill=fill)


def stroked_ellipse(d, cx, cy, rx, ry, w, fill):
    ellipse(d, cx, cy, rx + w / 2, ry + w / 2, BLACK)
    ellipse(d, cx, cy, rx - w / 2, ry - w / 2, fill)


def line(d, x1, y1, x2, y2, w):
    d.line(p(x1, y1, x2, y2), fill=BLACK, width=round(w * S))
    for x, y in ((x1, y1), (x2, y2)):
        ellipse(d, x, y, w / 2, w / 2, BLACK)


def lower_arc(d, cx, cy, rx, ry, w):
    """The lower half of an ellipse outline, with round ends."""
    h = w / 2
    d.arc(p(cx - rx - h, cy - ry - h, cx + rx + h, cy + ry + h), 0, 180, fill=BLACK, width=round(w * S))
    for x in (cx - rx, cx + rx):
        ellipse(d, x, cy, h, h, BLACK)


def art():
    img = Image.new("RGBA", (256 * S, 256 * S), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    # Database body: a box with a rounded bottom, outlined 8 wide.
    d.rectangle(p(46, 58, 178, 184), fill=BLACK)
    ellipse(d, 112, 184, 66, 23, BLACK)
    d.rectangle(p(54, 66, 170, 184), fill=CREAM)
    ellipse(d, 112, 184, 58, 15, CREAM)
    # Lid.
    stroked_ellipse(d, 112, 62, 62, 19, 8, CREAM)
    # Bands between the layers.
    lower_arc(d, 112, 103, 62, 19, 8)
    lower_arc(d, 112, 144, 62, 19, 8)
    # Rows of data, two lit in the app colour.
    for y in (120, 161, 200):
        line(d, 66, y, 80, y, 7)
    for y in (114, 155):
        d.rounded_rectangle(p(87.5, y - 2.5, 116.5, y + 14.5), radius=2.5 * S, fill=BLACK)
        d.rectangle(p(92.5, y + 2.5, 111.5, y + 9.5), fill=PLUM)
    # Query lens.
    line(d, 196, 196, 224, 224, 18)
    stroked_ellipse(d, 170, 170, 38, 38, 8, CREAM)
    line(d, 152, 161, 188, 161, 7)
    line(d, 152, 179, 174, 179, 7)
    # SVG rotate(-6) turns anticlockwise on screen; so does a positive PIL angle.
    return img.rotate(6, resample=Image.BICUBIC, center=(128 * S, 128 * S))


def main():
    root = Path(__file__).resolve().parent.parent
    out = root / "flatpak" / "icons"
    out.mkdir(exist_ok=True)
    big = Image.new("RGBA", (256 * S, 256 * S), (0, 0, 0, 0))
    ImageDraw.Draw(big).rounded_rectangle((0, 0, 256 * S - 1, 256 * S - 1), radius=56 * S, fill=PLUM)
    big.alpha_composite(art())
    for n in SIZES:
        path = out / f"{n}x{n}.png"
        big.resize((n, n), Image.LANCZOS).save(path, optimize=True)
        print(f"wrote {path.relative_to(root)}")


if __name__ == "__main__":
    main()
