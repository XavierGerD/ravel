"""Measure how Windows GDI (which REAPER's gfx text uses) places Leland glyphs: for a font
height, draw a glyph with TextOutW at y=pad and report its ink rows relative to pad, plus the
text metrics. Used to understand the fonts as the script's gfx drew them (until 2026-12-23).
usage: python tools/gdi_probe.py [size ...]"""
import ctypes
import sys
from ctypes import wintypes as W

gdi32, user32 = ctypes.windll.gdi32, ctypes.windll.user32


class BITMAPINFOHEADER(ctypes.Structure):
    _fields_ = [("biSize", W.DWORD), ("biWidth", W.LONG), ("biHeight", W.LONG), ("biPlanes", W.WORD),
                ("biBitCount", W.WORD), ("biCompression", W.DWORD), ("biSizeImage", W.DWORD),
                ("biXPelsPerMeter", W.LONG), ("biYPelsPerMeter", W.LONG), ("biClrUsed", W.DWORD),
                ("biClrImportant", W.DWORD)]


class TEXTMETRICW(ctypes.Structure):
    _fields_ = [("tmHeight", W.LONG), ("tmAscent", W.LONG), ("tmDescent", W.LONG), ("tmInternalLeading", W.LONG),
                ("tmExternalLeading", W.LONG), ("tmAveCharWidth", W.LONG), ("tmMaxCharWidth", W.LONG),
                ("tmWeight", W.LONG), ("tmOverhang", W.LONG), ("tmDigitizedAspectX", W.LONG),
                ("tmDigitizedAspectY", W.LONG), ("tmFirstChar", W.WCHAR), ("tmLastChar", W.WCHAR),
                ("tmDefaultChar", W.WCHAR), ("tmBreakChar", W.WCHAR), ("tmItalic", W.BYTE), ("tmUnderlined", W.BYTE),
                ("tmStruckOut", W.BYTE), ("tmPitchAndFamily", W.BYTE), ("tmCharSet", W.BYTE)]


gdi32.CreateFontW.restype = W.HFONT
gdi32.CreateFontW.argtypes = [ctypes.c_int] * 5 + [W.DWORD] * 8 + [W.LPCWSTR]
gdi32.CreateCompatibleDC.restype = W.HDC
gdi32.CreateDIBSection.restype = W.HBITMAP
gdi32.CreateDIBSection.argtypes = [W.HDC, ctypes.c_void_p, W.UINT, ctypes.POINTER(ctypes.c_void_p), W.HANDLE, W.DWORD]
gdi32.SelectObject.restype = W.HGDIOBJ
gdi32.SelectObject.argtypes = [W.HDC, W.HGDIOBJ]
gdi32.TextOutW.argtypes = [W.HDC, ctypes.c_int, ctypes.c_int, W.LPCWSTR, ctypes.c_int]
gdi32.GetTextMetricsW.argtypes = [W.HDC, ctypes.POINTER(TEXTMETRICW)]
gdi32.DeleteObject.argtypes = [W.HGDIOBJ]
gdi32.DeleteDC.argtypes = [W.HDC]
gdi32.SetBkMode.argtypes = [W.HDC, ctypes.c_int]
gdi32.SetTextColor.argtypes = [W.HDC, W.DWORD]


def ink(face, height, text, quality=4):
    pad = abs(height) // 2 + 4
    w, h = int(abs(height) * 1.2) + 2 * pad, int(abs(height) * 2.4) + 2 * pad
    dc = gdi32.CreateCompatibleDC(None)
    bmi = BITMAPINFOHEADER(ctypes.sizeof(BITMAPINFOHEADER), w, -h, 1, 32, 0, 0, 0, 0, 0, 0)
    bits = ctypes.c_void_p()
    bmp = gdi32.CreateDIBSection(dc, ctypes.byref(bmi), 0, ctypes.byref(bits), None, 0)
    gdi32.SelectObject(dc, bmp)
    font = gdi32.CreateFontW(height, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, quality, 0, face)
    gdi32.SelectObject(dc, font)
    gdi32.SetBkMode(dc, 1)
    gdi32.SetTextColor(dc, 0xFFFFFF)
    gdi32.TextOutW(dc, pad, pad, text, len(text))
    tm = TEXTMETRICW()
    gdi32.GetTextMetricsW(dc, ctypes.byref(tm))
    buf = (ctypes.c_uint32 * (w * h)).from_address(bits.value)
    rows = [y for y in range(h) if any((buf[y * w + x] >> 16) & 0xFF > 127 for x in range(w))]
    gdi32.DeleteObject(font); gdi32.DeleteObject(bmp); gdi32.DeleteDC(dc)
    return (rows[0] - pad, rows[-1] - pad) if rows else (None, None), tm


if __name__ == "__main__":
    sizes = [int(a) for a in sys.argv[1:]] or [40, 70, 80, 160]
    for size in sizes:
        for label, ch in (("notehead", "Å“"), ("clefF", "?"), ("time4", "4")):
            (top, bot), tm = ink("Leland", size, ch)
            print(f"size {size:4d} {label:9s} ink rows {top}..{bot} (h {bot - top + 1})  tmAscent {tm.tmAscent} "
                  f"tmHeight {tm.tmHeight} intLeading {tm.tmInternalLeading}")
