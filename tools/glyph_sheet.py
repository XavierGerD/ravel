"""Render a labelled sheet of every glyph in a font (development aid)."""
import sys
from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFont
fontfile, out = sys.argv[1], sys.argv[2]
cols = int(sys.argv[3]) if len(sys.argv) > 3 else 12
size = int(sys.argv[4]) if len(sys.argv) > 4 else 44
tt = TTFont(fontfile)
cmap = tt["cmap"].getcmap(3, 1).cmap
seen, cells = set(), []
for cp, g in sorted(cmap.items()):
    if cp >= 0x20 and g not in seen:
        seen.add(g); cells.append((cp, g))
cw, ch = 110, 150
rows = (len(cells) + cols - 1) // cols
img = Image.new("RGB", (cols * cw, rows * ch), "white")
d = ImageDraw.Draw(img)
music = ImageFont.truetype(fontfile, size)
label = ImageFont.truetype(r"C:\Windows\Fonts\arial.ttf", 11)
for i, (cp, g) in enumerate(cells):
    x, y = (i % cols) * cw, (i // cols) * ch
    d.rectangle([x, y, x + cw - 1, y + ch - 1], outline=(200, 200, 200))
    d.line([x + 10, y + 85, x + cw - 10, y + 85], fill=(255, 160, 160))
    d.text((x + 30, y + 85), chr(cp), font=music, fill="black", anchor="ls")
    d.text((x + 4, y + 124), f"U+{cp:04X}", font=label, fill=(0, 0, 160))
    d.text((x + 4, y + 137), g[:16], font=label, fill=(90, 90, 90))
img.save(out)
print(len(cells), "glyphs ->", out)
