"""Writes index.xml, Ravel's ReaPack repository (https://reapack.com): REAPER users add
https://github.com/XavierGerD/ravel/raw/main/index.xml to ReaPack (Extensions > ReaPack > Import repositories) and get
the extension, and its updates, from there.

The index is made from the published releases on GitHub (drafts left out), a version each: the extension's files as
each release has them (build.yml puts them beside the packages), the release's notes as its changelog, and each file's
SHA-256 from GitHub's digest of it. A release without the extension's files (those made before this index) isn't
in it.
- macOS: reaper_ScoreEditor.dylib, universal (one file for darwin64 and darwin-arm64), its fonts and action inside
- Linux x86_64: reaper_ScoreEditor.so, likewise
- Windows 64-bit: reaper_score_view.dll, and the action's script (Score Editor.lua, from the release's tag), which
  ReaPack registers in the Action list
Run by .github/workflows/reapack.yml as a release is published, edited or deleted; by hand:
    python3 tools/reapack_index.py [--releases FILE.json] [--out index.xml]
--releases: GitHub's releases as JSON (a list, or one release a line), instead of asking GitHub (GITHUB_TOKEN, if
set, is sent with the request: a higher rate limit)."""
import argparse
import json
import os
import sys
import urllib.request
from pathlib import Path
from urllib.parse import quote
from xml.sax.saxutils import escape, quoteattr

REPO = "XavierGerD/ravel"
ROOT = Path(__file__).resolve().parent.parent
SCRIPT = "hosts/reaper/scripts/ScoreEditor/Score Editor.lua"
# an asset of a release: the ReaPack platforms it's for
ASSETS = {
    "reaper_ScoreEditor.dylib": ["darwin64", "darwin-arm64"],
    "reaper_ScoreEditor.so": ["linux64"],
    "reaper_score_view.dll": ["win64"],
}
ABOUT = ("Ravel is a score editor for your MIDI: it engraves the MIDI of the project's tracks as pages you can edit, "
         "print and play from, and writes your edits and markings back as MIDI. Its action is "
         "\"Ravel: Open/close the score editor\" (on Windows: \"Script: Score Editor.lua\"); on macOS and Linux it opens as REAPER "
         "starts, with a button on the main toolbar. Restart REAPER after installing or updating it.")
LINKS = [("website", "https://xaviergerd.github.io/ravel/"), ("website", f"https://github.com/{REPO}")]


def releases_from_github():
    """every release of the repository's (drafts only with a token that may see them), newest first"""
    out, page = [], 1
    while True:
        req = urllib.request.Request(f"https://api.github.com/repos/{REPO}/releases?per_page=100&page={page}",
                                     headers={"Accept": "application/vnd.github+json", "User-Agent": "reapack-index"})
        if os.environ.get("GITHUB_TOKEN"):
            req.add_header("Authorization", f"Bearer {os.environ['GITHUB_TOKEN']}")
        with urllib.request.urlopen(req, timeout=30) as r:
            got = json.load(r)
        if not got:
            return out
        out += got
        page += 1


def releases_from_file(path):
    text = Path(path).read_text(encoding="utf-8").strip()
    if text.startswith("["):
        return json.loads(text)
    return [json.loads(line) for line in text.splitlines() if line.strip()]


def rtf(text):
    """plain text as the RTF ReaPack shows a description in"""
    body = "".join(c if ord(c) < 128 else f"\\u{ord(c)}?" for c in
                   text.replace("\\", "\\\\").replace("{", "\\{").replace("}", "\\}"))
    return "{\\rtf1\\ansi\\deff0{\\fonttbl{\\f0 \\fswiss Helvetica;}}\\f0\\pard " + body + "\\par}"


def cdata(text):
    return "<![CDATA[" + text.replace("]]>", "]]]]><![CDATA[>") + "]]>"


def source(url, file, platform, type_=None, main=None, digest=None):
    attrs = f' platform="{platform}" file={quoteattr(file)}'
    if type_:
        attrs += f' type="{type_}"'
    if main:
        attrs += f' main="{main}"'
    if digest and digest.startswith("sha256:"):
        attrs += f' hash="1220{digest.removeprefix("sha256:")}"'    # (a multihash: 12 SHA-256, 20 its length, 32)
    return f"        <source{attrs}>{escape(url)}</source>"


def version(rel):
    """a release as a <version> of the package, or None when it has none of the extension's files"""
    assets = {a["name"]: a for a in rel.get("assets", [])}
    lines = []
    for name, platforms in ASSETS.items():
        a = assets.get(name)
        if not a:
            continue
        for p in platforms:
            lines.append(source(a["browser_download_url"], name, p, digest=a.get("digest")))
        if name.endswith(".dll"):
            url = f"https://raw.githubusercontent.com/{REPO}/{quote(rel['tag_name'])}/{quote(SCRIPT)}"
            lines.append(source(url, Path(SCRIPT).name, "win64", type_="script", main="main"))
    if not lines:
        return None
    name = rel["tag_name"].removeprefix("v")
    attrs = f'name={quoteattr(name)}'
    if rel.get("author", {}).get("login"):
        attrs += f' author={quoteattr(rel["author"]["login"])}'
    if rel.get("published_at"):
        attrs += f' time="{rel["published_at"]}"'
    notes = (rel.get("body") or "").strip()
    changelog = [f"        <changelog>{cdata(notes)}</changelog>"] if notes else []
    return "\n".join([f"      <version {attrs}>", *lines, *changelog, "      </version>"])


def index(releases):
    published = [r for r in releases if not r.get("draft")]
    published.sort(key=lambda r: r.get("published_at") or "")      # (oldest first, as reapack-index writes them)
    versions = [v for v in map(version, published) if v]
    links = lambda pad: "\n".join(f'{pad}<link rel="{rel}">{escape(url)}</link>' for rel, url in LINKS)
    out = ['<?xml version="1.0" encoding="utf-8"?>',
           "<!-- Made by tools/reapack_index.py from the releases on GitHub: not edited by hand -->",
           '<index version="1" name="Ravel">']
    if versions:
        out += ['  <category name="Extensions">',
                '    <reapack name="Ravel.ext" type="extension" desc="Ravel: a score editor for your MIDI">',
                "      <metadata>",
                links(" " * 8),
                f"        <description>{cdata(rtf(ABOUT))}</description>",
                "      </metadata>",
                *versions,
                "    </reapack>",
                "  </category>"]
    out += ["  <metadata>", links(" " * 4), f"    <description>{cdata(rtf(ABOUT))}</description>", "  </metadata>", "</index>"]
    return "\n".join(out) + "\n"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--releases", help="GitHub's releases as JSON, instead of asking GitHub")
    ap.add_argument("--out", default=str(ROOT / "index.xml"))
    args = ap.parse_args()
    releases = releases_from_file(args.releases) if args.releases else releases_from_github()
    text = index(releases)
    Path(args.out).write_text(text, encoding="utf-8")
    n = text.count("<version ")
    print(f"Wrote {args.out}: {n} version{'s' if n != 1 else ''} of the extension", file=sys.stderr)


if __name__ == "__main__":
    main()
