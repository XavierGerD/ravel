"""Draws the icon, a calligraphic R: the app's (hosts/app/appkit/Ravel.icns) and the site's (the favicon in
docs/index.html), from the same strokes.
Run with .venv/bin/python tools/app_icon.py on macOS, after a change here."""
import re
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import quote
from PIL import Image, ImageDraw

GROUND, INK = "#ff5f42", "#2a1030"
# The pen: a flat nib held level, this wide and this high (32 to the icon). So a vertical line is as thick as it's wide,
# a horizontal one as thin as it's high, the others in between, and a line's ends are cut straight.
NIB = (3.4, 0.45)
# Its strokes: the points the nib's middle goes through.
STROKES = [
    [(16.6, 4.7), (15.0, 10.0), (13.4, 15.5), (11.9, 20.4), (10.2, 24.0), (8.0, 26.0), (5.2, 26.5)],           # stem
    [(6.2, 10.4), (7.4, 7.4), (10.6, 5.4), (15.0, 4.6), (19.2, 4.8), (22.4, 6.5), (23.4, 9.6), (22.0, 12.9),
     (18.6, 15.3), (13.8, 16.2)],                                                                          # bowl
    [(14.6, 16.0), (16.6, 17.4), (18.2, 20.2), (20.0, 23.4), (22.0, 25.4), (24.6, 26.3), (27.4, 26.5)],        # leg
]

BIG, OVER = 1024, 4                                              # (drawn larger, then shrunk: smooth edges)
def smooth(stroke, steps):
    """The stroke with points added between its own, on a curve through them (Catmull-Rom)."""
    p = [stroke[0], *stroke, stroke[-1]]
    out = []
    for a, b, c, d in zip(p, p[1:], p[2:], p[3:]):
        for i in range(steps):
            t = i / steps
            out.append(tuple((2 * q + (r - o) * t + (2 * o - 5 * q + 4 * r - s) * t * t + (3 * q - o - 3 * r + s) * t ** 3) / 2
                             for o, q, r, s in zip(a, b, c, d)))
    return [*out, stroke[-1]]

def outline(line):
    """The edge of what the nib covers going along the line."""
    w, h = NIB[0] / 2, NIB[1] / 2
    corners = [(-w, -h), (w, -h), (w, h), (-w, h)]
    def edge(at, dx, dy):                                        # (the nib's corner furthest that way)
        cx, cy = max(corners, key=lambda c: c[0] * dx + c[1] * dy)
        return at[0] + cx, at[1] + cy
    ways = [(bx - ax, by - ay) for (ax, ay), (bx, by) in zip(line, line[1:])]
    left, right = [], []
    for a, b, (dx, dy) in zip(line, line[1:], ways):
        left += [edge(a, -dy, dx), edge(b, -dy, dx)]
        right += [edge(a, dy, -dx), edge(b, dy, -dx)]
    out = [*left, edge(line[-1], *ways[-1]), *right[::-1], edge(line[0], -ways[0][0], -ways[0][1])]
    return [p for p, before in zip(out, [None, *out]) if p != before]

def icon():
    k = OVER
    im = Image.new("RGBA", (BIG * k,) * 2)
    d = ImageDraw.Draw(im)
    # (macOS's grid: a rounded square 824 wide in 1024)
    d.rounded_rectangle([100 * k, 100 * k, 924 * k, 924 * k], 185 * k, fill=GROUND)
    u = 824 / 32 * k
    at = lambda x, y: (100 * k + x * u, 100 * k + y * u)
    for stroke in STROKES:
        line = smooth(stroke, 40)
        for piece in zip(line, line[1:]):
            d.polygon([at(*p) for p in outline(piece)], fill=INK)
    return im.resize((BIG, BIG), Image.LANCZOS)

def svg():
    path = "".join("M" + "L".join(f"{x:.2f} {y:.2f}" for x, y in outline(smooth(s, 6))) + "Z" for s in STROKES)
    return (f"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 32 32'><rect width='32' height='32' rx='6' fill='{GROUND}'/>"
            f"<path fill='{INK}' d='{path}'/></svg>")

if __name__ == "__main__":
    ravel = Path(__file__).resolve().parent.parent
    out = ravel / "hosts" / "app" / "appkit" / "Ravel.icns"
    with tempfile.TemporaryDirectory() as t:
        folder = Path(t) / "Ravel.iconset"
        folder.mkdir()
        big = icon()
        for n in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                big.resize((n * scale,) * 2, Image.LANCZOS).save(folder / f"icon_{n}x{n}{'@2x' if scale == 2 else ''}.png")
        subprocess.run(["/usr/bin/iconutil", "-c", "icns", "-o", str(out), str(folder)], check=True)
    print(out, out.stat().st_size, "bytes")
    page = ravel.parent / "docs" / "index.html"
    link = f'<link rel="icon" href="data:image/svg+xml,{quote(svg(), safe=" =:/()\'")}">'
    text, found = re.subn(r'<link rel="icon" href="[^"]*">', lambda _: link, page.read_bytes().decode())
    assert found == 1, "the site's favicon isn't where it was"
    page.write_bytes(text.encode())
    print(page, "favicon,", len(link), "bytes")
