"""Draws the icon, a Bodoni R standing on a staff that ends in a final barline: the app's on macOS
(hosts/app/appkit/Ravel.icns), Windows (hosts/app/src/win/ravel.ico) and Linux (hosts/app/installer/linux/ravel.png),
the site's (the favicon in docs/index.html), and the button's in REAPER's toolbar (assets/toolbar_icons), from the
same shapes.
Run with a Python that has Pillow (python3 -m pip install pillow), on macOS for iconutil, after a change here."""
import re
import subprocess
import tempfile
from pathlib import Path
from urllib.parse import quote
from PIL import Image, ImageDraw

GROUND, INK = "#ff5f42", "#2a1030"
LINES = "#c3493d"                       # (the ink at 28% on the ground: the staff's lines stay behind the R)
# In a square 100 wide: the staff's five lines, 1.6 thick and 12 apart, from 25 to 74.6, edge to edge; the final
# barline (thin, then thick) as high as the staff.
STAFF = [(0, y, 100, 1.6) for y in (25, 37, 49, 61, 73)]
BAR = [(72.5, 25, 1.6, 49.6), (76.5, 25, 4.6, 49.6)]
# The R: Bodoni Moda's (SIL Open Font License), at weight 500 and optical size 65, in its own units (2000 to the em,
# y up). Its cap is 0.75 em and it goes 0.0057 em below the baseline, so at SIZE it fills the staff from the top of
# the top line to the bottom of the bottom one. It's drawn again THICK higher, in steps finer than its hairlines: the
# horizontal hairlines gain THICK (they went grey at small sizes) and the stems keep their width; SIZE is smaller by
# as much, so it still fills the staff.
R = "M397.2 767.3L397.2 772.4L694.4 772.4Q790.4 772.4 856.7 814.9Q923 857.5 957.3 937.5Q991.6 1017.6 991.6 1129.4Q991.6 1241.2 957.3 1323.1Q923 1405 856.5 1449.6Q790 1494.1 694.4 1494.1L37.2 1494.1L37.2 1500L708.4 1500Q863.6 1500 979.9 1461.4Q1096.3 1422.7 1160.7 1341.1Q1225.2 1259.4 1225.2 1129.4Q1225.2 999.4 1164.7 919.7Q1104.3 840.1 988.9 803.7Q873.5 767.3 708.4 767.3ZM37.2 0L37.2 5.9L689.6 5.9L689.6 0ZM250.7 3L250.7 1496.8L475.2 1496.8L475.2 3ZM1198.4 -11.4Q1107.2 -11.4 1055.9 21.3Q1004.7 54 981.2 109.6Q957.6 165.3 951.4 234.4Q945.2 303.6 944.3 377.4Q943.4 451.3 936.8 520.4Q930.2 589.6 906.8 645.3Q883.3 701 831.2 733.8Q779.1 766.5 687.1 766.5L397.2 766.5L397.2 771.4L760.8 771.4Q905.8 771.4 990.9 729.6Q1076.1 687.8 1117.9 619.5Q1159.7 551.2 1173.3 469.1Q1186.8 386.9 1187.2 304.8Q1187.6 222.6 1189.7 154.3Q1191.8 86 1210.8 44.2Q1229.9 2.4 1282.7 2.4Q1314.7 2.4 1343.1 9.7Q1371.6 16.9 1392.5 26.9L1395.2 23.1Q1371.2 10.1 1321 -0.7Q1270.8 -11.4 1198.4 -11.4Z"
THICK, STEPS = 0.36, 4
SIZE = (49.6 - THICK) / (0.75 + 0.0057)
R_X, R_BASE = 16.5, 74.6 - 0.0057 * SIZE

def contours():
    """The R's outlines, each a list of points in the square, its curves made into short lines."""
    out, at = [], None
    for op, nums in re.findall(r"([MLQZ])([^MLQZ]*)", R):
        n = [float(v) for v in nums.split()]
        if op == "M":
            out.append([(n[0], n[1])])
        elif op == "L":
            out[-1].append((n[0], n[1]))
        elif op == "Q":
            (ax, ay), (cx, cy, bx, by) = out[-1][-1], n
            out[-1] += [((1 - t) ** 2 * ax + 2 * t * (1 - t) * cx + t * t * bx, (1 - t) ** 2 * ay + 2 * t * (1 - t) * cy + t * t * by)
                        for t in (i / 8 for i in range(1, 9))]
    k = SIZE / 2000
    return [[(R_X + x * k, R_BASE - y * k) for x, y in c] for c in out]

BIG, OVER = 1024, 4                                              # (drawn larger, then shrunk: smooth edges)
def icon(full=False):
    """The icon, BIG wide: on macOS's grid (a rounded square 824 wide in 1024), or filling it (full)."""
    k = OVER
    box, side, rx = (0, BIG, 230) if full else (100, 824, 185)
    im = Image.new("RGBA", (BIG * k,) * 2)
    d = ImageDraw.Draw(im)
    d.rounded_rectangle([box * k, box * k, (box + side) * k - 1, (box + side) * k - 1], rx * k, fill=GROUND)
    u = side / 100 * k
    at = lambda x, y: (box * k + x * u, box * k + y * u)
    rect = lambda x, y, w, h: [at(x, y), (at(x + w, y + h)[0] - 1, at(x + w, y + h)[1] - 1)]
    for r in STAFF:
        d.rectangle(rect(*r), fill=LINES)
    for r in BAR:
        d.rectangle(rect(*r), fill=INK)
    shape = Image.new("L", im.size)
    for i in range(STEPS + 1):                                   # (the R, and its copies higher up)
        copy = ImageDraw.Draw(shape)
        for c in contours():
            copy.polygon([at(x, y - THICK * i / STEPS) for x, y in c], fill=255)
    im.paste(INK, mask=shape)
    return im.resize((BIG, BIG), Image.LANCZOS)

def toolbar(full):
    """REAPER's toolbar image of the icon, for the size it's drawn at (1, 1.5, 2): its three looks side by side, 30
    square each at 1, as REAPER's own are: as it is, the pointer over it (brighter), pressed or the editor open
    (darker). The icon fills 22 of the 30, as REAPER's own do."""
    def at(scale):
        side, glyph = round(30 * scale), round(22 * scale)
        small = full.resize((glyph, glyph), Image.LANCZOS)
        out = Image.new("RGBA", (side * 3, side))
        for i, (k, alpha) in enumerate(((1.0, 0.85), (1.12, 1.0), (0.8, 1.0))):
            r, g, b, a = small.split()
            look = Image.merge("RGB", (r, g, b)).point(lambda v: min(255, round(v * k)))
            look.putalpha(a.point(lambda v: round(v * alpha)))
            out.alpha_composite(look, (i * side + (side - glyph) // 2, (side - glyph) // 2))
        return out
    return at

def svg():
    rects = lambda rs, fill: "".join(f"<rect x='{x}' y='{y}' width='{w}' height='{h}' fill='{fill}'/>" for x, y, w, h in rs)
    k = SIZE / 2000
    uses = "".join(f"<use href='%23r' y='{-THICK * i / STEPS:.2f}'/>" for i in range(1, STEPS + 1))
    return (f"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 100 100'><rect width='100' height='100' rx='22' fill='{GROUND}'/>"
            f"{rects(STAFF, LINES)}{rects(BAR, INK)}<g fill='{INK}'>"
            f"<path id='r' transform='matrix({k:.6f} 0 0 {-k:.6f} {R_X} {R_BASE:.3f})' d='{R}'/>{uses}</g></svg>")

if __name__ == "__main__":
    ravel = Path(__file__).resolve().parent.parent
    big, full = icon(), icon(full=True)
    out = ravel / "hosts" / "app" / "appkit" / "Ravel.icns"
    with tempfile.TemporaryDirectory() as t:
        folder = Path(t) / "Ravel.iconset"
        folder.mkdir()
        for n in (16, 32, 128, 256, 512):
            for scale in (1, 2):
                big.resize((n * scale,) * 2, Image.LANCZOS).save(folder / f"icon_{n}x{n}{'@2x' if scale == 2 else ''}.png")
        subprocess.run(["/usr/bin/iconutil", "-c", "icns", "-o", str(out), str(folder)], check=True)
    print(out, out.stat().st_size, "bytes")
    # Windows: 32 filling its square (the taskbar's, small), the larger ones on the grid
    ico = ravel / "hosts" / "app" / "src" / "win" / "ravel.ico"
    sizes = [(32, 32), (64, 64), (128, 128), (256, 256)]
    big.save(ico, sizes=sizes, append_images=[full.resize((32, 32), Image.LANCZOS)])
    print(ico, ico.stat().st_size, "bytes")
    png = ravel / "hosts" / "app" / "installer" / "linux" / "ravel.png"
    big.resize((256, 256), Image.LANCZOS).save(png)
    print(png, png.stat().st_size, "bytes")
    # REAPER's toolbar: Data/toolbar_icons in its resource folder, where the editor writes them (score_ffi's app.rs)
    look = toolbar(full)
    for scale, folder in ((1, ""), (1.5, "150"), (2, "200")):
        at = ravel / "assets" / "toolbar_icons" / folder / "ravel.png"
        at.parent.mkdir(parents=True, exist_ok=True)
        look(scale).save(at)
        print(at, at.stat().st_size, "bytes")
    page = ravel / "docs" / "index.html"
    link = f'<link rel="icon" href="data:image/svg+xml,{quote(svg(), safe=" =:/()\'%")}">'
    text, found = re.subn(r'<link rel="icon" href="[^"]*">', lambda _: link, page.read_bytes().decode())
    assert found == 1, "the site's favicon isn't where it was"
    page.write_bytes(text.encode())
    print(page, "favicon,", len(link), "bytes")
