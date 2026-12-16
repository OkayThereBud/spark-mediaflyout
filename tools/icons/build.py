#!/usr/bin/env python3
"""Builds the flyout's icon fonts in assets/fonts/icons.

Each icon set and weight becomes one small font holding only the icons the
flyout draws (FLYOUT in src/ui/icons.rs). Every set is fitted to Phosphor's
em box and placed at Phosphor's code points, so the program draws any set
with the same characters.

Needs fontTools and brotli (pip install fonttools brotli). The sources are
pinned and their checksums checked:

    python tools/icons/build.py --cache /some/folder
"""

import argparse
import hashlib
import io
import json
import re
import sys
import tarfile
import urllib.request
from pathlib import Path

from fontTools import subset
from fontTools.fontBuilder import FontBuilder
from fontTools.pens.recordingPen import DecomposingRecordingPen
from fontTools.pens.transformPen import TransformPen
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "assets/fonts/icons"
LICENSES = ROOT / "assets/fonts/licenses"
# Phosphor's metrics; every set is scaled into this box.
UPM, ASC, DESC = 1024, 960, -64

PHOSPHOR = "https://registry.npmjs.org/@phosphor-icons/web/-/web-2.1.2.tgz"
LUCIDE = "https://registry.npmjs.org/lucide-static/-/lucide-static-1.91.0.tgz"
TABLER = "https://registry.npmjs.org/@tabler/icons-webfont/-/icons-webfont-3.59.0.tgz"
BOOTSTRAP = "https://registry.npmjs.org/bootstrap-icons/-/bootstrap-icons-1.13.2.tgz"
FLUENT = "https://raw.githubusercontent.com/microsoft/fluentui-system-icons/acc9fdaa5aa29883ff9acf9b5c944c18d2eb7331/"
MATERIAL = "https://raw.githubusercontent.com/google/material-design-icons/10ecc14790612ca8fd164e3f4ffe9c16fc50d5b7/"

SHA256 = {
    PHOSPHOR: "40e3096099ca818c047979cece6a3764944d5200c67b64092f7bcd8bcd1d2b08",
    LUCIDE: "98e0b4bf2995f4fcf356442c6dc6e66980c4d5d45f71a2635d01be1a0b327b5d",
    TABLER: "06597cb8cd1aeb43b2469c5534b017265c425c169669b6658cea3837743263a4",
    BOOTSTRAP: "7b5960145e1ab14a49a117f96a9e5a54a94fdf07f21e302d9e4f88d73dd19f9c",
    FLUENT + "fonts/FluentSystemIcons-Regular.ttf": "8a8a6a93c3a41540ff88dfea6e070791f4513a0e26a72753cf55b5275fd7e1da",
    FLUENT + "fonts/FluentSystemIcons-Regular.json": "bf354f6606f1809858a05d69a99498f7fae28ffc1b5bd7b1df7b74fa8a36bac5",
    FLUENT + "fonts/FluentSystemIcons-Filled.ttf": "0a3025d4ffe3fd403935ddc82528ba016bd0edcb7acf5288a9c8d49e752b9a8f",
    FLUENT + "fonts/FluentSystemIcons-Filled.json": "eeb34a2a4783d55cd44f592f22cf944e7870b1b5f7dadb35562c6e57e6f120fb",
    FLUENT + "LICENSE": "69bc45dc42b9acb96a69823adbc6ae538374e3c0bde169b855b32c48eaaef52f",
    MATERIAL + "variablefont/MaterialSymbolsOutlined%5BFILL,GRAD,opsz,wght%5D.ttf":
        "f7837ba8573d9a7a74931618ced8307bc81f96d49af296bf6c8052c772ed5282",
    MATERIAL + "variablefont/MaterialSymbolsRounded%5BFILL,GRAD,opsz,wght%5D.ttf":
        "7e74e36533ccee12c2b81e75bfcf3ccf123d3bb7e7e46d65d94445f23db0c97c",
    MATERIAL + "variablefont/MaterialSymbolsOutlined%5BFILL,GRAD,opsz,wght%5D.codepoints":
        "a7404d9e5a1b63f496cf05ace45d386075886b5a7f123fba9f29527cb6006fde",
    MATERIAL + "LICENSE": "58d1e17ffe5109a7ae296caafcadfdbe6a7d176f0bc4ab01e12a689b0499d8bd",
}


class Sources:
    def __init__(self, cache, report):
        self.cache = cache
        self.report = report
        self.tars = {}

    def get(self, url, member=None):
        """The bytes of `url`, or of `member` inside the tarball at `url`."""
        path = self.cache / hashlib.sha256(url.encode()).hexdigest()[:24]
        if not path.exists():
            print(f"downloading {url}", file=sys.stderr)
            with urllib.request.urlopen(url) as r:
                path.write_bytes(r.read())
        data = path.read_bytes()
        digest = hashlib.sha256(data).hexdigest()
        if self.report:
            print(f'    {url!r}: "{digest}",')
        elif SHA256.get(url) != digest:
            sys.exit(f"{url} has checksum {digest}, not the pinned one")
        if member is None:
            return data
        if url not in self.tars:
            self.tars[url] = tarfile.open(fileobj=io.BytesIO(data))
        return self.tars[url].extractfile(member).read()

    def text(self, url, member=None):
        return self.get(url, member).decode("utf-8")


def css_codes(text):
    """Icon name to code point, from a web font's style sheet."""
    pattern = r"\.(?:ph-|icon-|ti-)([a-z0-9-]+):+before\s*\{\s*content:\s*\"\\([0-9a-fA-F]+)\""
    return {name: int(code, 16) for name, code in re.findall(pattern, text)}


def flyout_icons():
    """(name, code point) of each icon the flyout draws."""
    src = (ROOT / "src/ui/icons.rs").read_text("utf-8")
    codes = {n: int(c, 16) for n, c in re.findall(r"pub const (\w+): char = '\\u\{([0-9a-f]+)\}';", src)}
    block = re.search(r"pub const FLYOUT: &\[char\] = &\[(.*?)\];", src, re.S).group(1)
    return [(n, codes[n]) for n in re.findall(r"\w+", block)]


# The source icon for each flyout icon, per set.
PHOSPHOR_NAMES = {
    "PLAY": "play", "PAUSE": "pause", "SKIP_BACK": "skip-back", "SKIP_FORWARD": "skip-forward",
    "REWIND": "rewind", "FAST_FORWARD": "fast-forward", "SHUFFLE": "shuffle", "REPEAT": "repeat",
    "REPEAT_ONCE": "repeat-once", "SPEAKER_HIGH": "speaker-high", "SPEAKER_LOW": "speaker-low",
    "SPEAKER_X": "speaker-x", "GEAR_SIX": "gear-six", "X": "x", "PUSH_PIN": "push-pin",
    "MUSIC_NOTE": "music-note", "CARET_DOWN": "caret-down",
}
FLUENT_NAMES = {
    "PLAY": "play", "PAUSE": "pause", "SKIP_BACK": "previous", "SKIP_FORWARD": "next",
    "REWIND": "rewind", "FAST_FORWARD": "fast_forward", "SHUFFLE": "arrow_shuffle", "REPEAT": "arrow_repeat_all",
    "REPEAT_ONCE": "arrow_repeat_1", "SPEAKER_HIGH": "speaker_2", "SPEAKER_LOW": "speaker_1",
    "SPEAKER_X": "speaker_mute", "GEAR_SIX": "settings", "X": "dismiss", "PUSH_PIN": "pin",
    "MUSIC_NOTE": "music_note_2", "CARET_DOWN": "chevron_down",
}
LUCIDE_NAMES = {
    "PLAY": "play", "PAUSE": "pause", "SKIP_BACK": "skip-back", "SKIP_FORWARD": "skip-forward",
    "REWIND": "rewind", "FAST_FORWARD": "fast-forward", "SHUFFLE": "shuffle", "REPEAT": "repeat",
    "REPEAT_ONCE": "repeat-1", "SPEAKER_HIGH": "volume-2", "SPEAKER_LOW": "volume-1",
    "SPEAKER_X": "volume-x", "GEAR_SIX": "settings", "X": "x", "PUSH_PIN": "pin",
    "MUSIC_NOTE": "music", "CARET_DOWN": "chevron-down",
}
TABLER_NAMES = {
    "PLAY": "player-play", "PAUSE": "player-pause", "SKIP_BACK": "player-skip-back",
    "SKIP_FORWARD": "player-skip-forward", "REWIND": "player-track-prev", "FAST_FORWARD": "player-track-next",
    "SHUFFLE": "arrows-shuffle", "REPEAT": "repeat", "REPEAT_ONCE": "repeat-once", "SPEAKER_HIGH": "volume",
    "SPEAKER_LOW": "volume-2", "SPEAKER_X": "volume-3", "GEAR_SIX": "settings", "X": "x", "PUSH_PIN": "pin",
    "MUSIC_NOTE": "music", "CARET_DOWN": "chevron-down",
}
BOOTSTRAP_NAMES = {
    "PLAY": "play", "PAUSE": "pause", "SKIP_BACK": "skip-start", "SKIP_FORWARD": "skip-end",
    "REWIND": "skip-backward", "FAST_FORWARD": "skip-forward", "SHUFFLE": "shuffle", "REPEAT": "repeat",
    "REPEAT_ONCE": "repeat-1", "SPEAKER_HIGH": "volume-up", "SPEAKER_LOW": "volume-down",
    "SPEAKER_X": "volume-mute", "GEAR_SIX": "gear", "X": "x-lg", "PUSH_PIN": "pin-angle",
    "MUSIC_NOTE": "music-note-beamed", "CARET_DOWN": "chevron-down",
}
MATERIAL_NAMES = {
    "PLAY": "play_arrow", "PAUSE": "pause", "SKIP_BACK": "skip_previous", "SKIP_FORWARD": "skip_next",
    "REWIND": "fast_rewind", "FAST_FORWARD": "fast_forward", "SHUFFLE": "shuffle", "REPEAT": "repeat",
    "REPEAT_ONCE": "repeat_one", "SPEAKER_HIGH": "volume_up", "SPEAKER_LOW": "volume_down",
    "SPEAKER_X": "volume_off", "GEAR_SIX": "settings", "X": "close", "PUSH_PIN": "keep",
    "MUSIC_NOTE": "music_note", "CARET_DOWN": "expand_more",
}


class Face:
    """One source font: its glyphs by flyout icon name, and its icon box."""

    def __init__(self, font, codes, names, box, y0, fallback=None, scale=1.0):
        self.font, self.codes, self.names, self.box, self.y0 = font, codes, names, box, y0
        # Sets draw at different sizes inside their boxes; this evens them out
        # against Phosphor, measured by the median icon.
        self.scale = scale
        # Icons this face lacks come from here (a filled set's outline icons).
        self.fallback = fallback

    def glyph(self, icon):
        """(glyph set, glyph name, face) for `icon`, or None."""
        name = self.names.get(icon)
        code = self.codes.get(name) if name else None
        glyph = self.font.getBestCmap().get(code) if code is not None else None
        if glyph is not None:
            return self.font.getGlyphSet(), glyph, self
        return self.fallback.glyph(icon) if self.fallback else None


def build(path, faces, title, icons, overrides=None):
    """Writes one icon font. `overrides` names icons to take from another face."""
    overrides = overrides or {}
    order = [".notdef"] + [f"uni{code:04X}" for _, code in icons]
    glyphs = {".notdef": TTGlyphPen(None).glyph()}
    cmap = {}
    for (icon, code), gname in zip(icons, order[1:]):
        found = overrides.get(icon, faces).glyph(icon)
        if found is None:
            sys.exit(f"{title} has no {icon}")
        gs, src, face = found
        rec = DecomposingRecordingPen(gs)
        gs[src].draw(rec)
        s = UPM / face.box
        k = face.scale
        # Into Phosphor's box, then scaled by k around its middle.
        cx, cy = UPM / 2, (ASC + DESC) / 2
        pen = TTGlyphPen(None)
        rec.replay(TransformPen(pen, (s * k, 0, 0, s * k, cx * (1 - k), k * (DESC - face.y0 * s) + cy * (1 - k))))
        glyphs[gname] = pen.glyph()
        cmap[code] = gname
    fb = FontBuilder(UPM, isTTF=True)
    fb.setupGlyphOrder(order)
    fb.setupCharacterMap(cmap)
    fb.setupGlyf(glyphs)
    glyf = fb.font["glyf"]
    fb.setupHorizontalMetrics({n: (UPM, getattr(glyf[n], "xMin", 0)) for n in order})
    fb.setupHorizontalHeader(ascent=ASC, descent=DESC)
    fb.setupNameTable({"familyName": title, "styleName": "Regular"})
    fb.setupOS2(sTypoAscender=ASC, sTypoDescender=DESC, usWinAscent=ASC, usWinDescent=-DESC)
    fb.setupPost()
    fb.save(path)


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--cache", type=Path, required=True, help="folder for the downloads")
    ap.add_argument("--report", action="store_true", help="print checksums instead of checking them")
    args = ap.parse_args()
    args.cache.mkdir(parents=True, exist_ok=True)
    src = Sources(args.cache, args.report)
    icons = flyout_icons()
    # Built aside, so that a failure leaves the old fonts in place.
    work = args.cache / "out"
    work.mkdir(parents=True, exist_ok=True)
    for old in work.glob("*.ttf"):
        old.unlink()

    def font(data):
        return TTFont(io.BytesIO(data))

    def write(name, faces, title, overrides=None):
        build(work / f"{name}.ttf", faces, title, icons, overrides)

    # Phosphor: one font per weight. Its filled cross is a box, so Filled
    # takes the bold one.
    ph = {}
    for weight, folder, file in [
        ("thin", "thin", "Phosphor-Thin"), ("light", "light", "Phosphor-Light"), ("regular", "regular", "Phosphor"),
        ("bold", "bold", "Phosphor-Bold"), ("fill", "fill", "Phosphor-Fill"),
    ]:
        f = font(src.get(PHOSPHOR, f"package/src/{folder}/{file}.ttf"))
        codes = css_codes(src.text(PHOSPHOR, f"package/src/{folder}/style.css"))
        ph[weight] = Face(f, codes, PHOSPHOR_NAMES, 1024, -64)
    for weight, face in ph.items():
        write(f"phosphor-{weight}", face, f"Spark Icons Phosphor {weight}",
              {"X": ph["bold"]} if weight == "fill" else None)

    # Fluent: the 24 pixel icons, in Regular and Filled.
    for weight, file, suffix in [("regular", "Regular", "regular"), ("fill", "Filled", "filled")]:
        f = font(src.get(FLUENT + f"fonts/FluentSystemIcons-{file}.ttf"))
        codes = json.loads(src.text(FLUENT + f"fonts/FluentSystemIcons-{file}.json"))
        names = {k: f"ic_fluent_{v}_24_{suffix}" for k, v in FLUENT_NAMES.items()}
        write(f"fluent-{weight}", Face(f, codes, names, 500, 0, scale=1.03), f"Spark Icons Fluent {weight}")

    # Lucide comes in one weight.
    f = font(src.get(LUCIDE, "package/font/lucide.ttf"))
    write("lucide-regular", Face(f, css_codes(src.text(LUCIDE, "package/font/lucide.css")), LUCIDE_NAMES, 1000, 0, scale=0.89),
          "Spark Icons Lucide regular")

    # Tabler: three line weights, and filled icons where there are some.
    tabler = {}
    for weight, stem in [("thin", "tabler-icons-200"), ("light", "tabler-icons-300"), ("regular", "tabler-icons")]:
        f = font(src.get(TABLER, f"package/dist/fonts/{stem}.ttf"))
        tabler[weight] = Face(f, css_codes(src.text(TABLER, f"package/dist/{stem}.css")), TABLER_NAMES, 1000, -100, scale=1.07)
    f = font(src.get(TABLER, "package/dist/fonts/tabler-icons-filled.ttf"))
    codes = css_codes(src.text(TABLER, "package/dist/tabler-icons-filled.css"))
    tabler["fill"] = Face(f, codes, TABLER_NAMES, 1000, -100, fallback=tabler["regular"], scale=1.07)
    for weight, face in tabler.items():
        write(f"tabler-{weight}", face, f"Spark Icons Tabler {weight}")

    # Bootstrap: filled icons are named with -fill, where there are some.
    f = font(src.get(BOOTSTRAP, "package/font/fonts/bootstrap-icons.woff2"))
    codes = json.loads(src.text(BOOTSTRAP, "package/font/bootstrap-icons.json"))
    regular = Face(f, codes, BOOTSTRAP_NAMES, 300, 0)
    filled = Face(f, codes, {k: v + "-fill" for k, v in BOOTSTRAP_NAMES.items()}, 300, 0, fallback=regular)
    write("bootstrap-regular", regular, "Spark Icons Bootstrap regular")
    write("bootstrap-fill", filled, "Spark Icons Bootstrap fill")

    # Material Symbols: fixed instances of the variable fonts at 24 px.
    mcodes = {}
    for line in src.text(MATERIAL + "variablefont/MaterialSymbolsOutlined%5BFILL,GRAD,opsz,wght%5D.codepoints").split("\n"):
        if line.strip():
            name, code = line.split()
            mcodes[name] = int(code, 16)
    wanted = [mcodes[n] for n in MATERIAL_NAMES.values()]
    # Sharp is left out: for these icons it is the same as Outlined.
    for style in ["Outlined", "Rounded"]:
        f = font(src.get(MATERIAL + f"variablefont/MaterialSymbols{style}%5BFILL,GRAD,opsz,wght%5D.ttf"))
        options = subset.Options()
        options.layout_features = []
        options.notdef_outline = True
        sub = subset.Subsetter(options)
        sub.populate(unicodes=wanted)
        sub.subset(f)
        for weight, wght, fill in [("thin", 100, 0), ("light", 300, 0), ("regular", 400, 0), ("bold", 700, 0),
                                   ("fill", 400, 1)]:
            inst = instancer.instantiateVariableFont(f, {"wght": wght, "FILL": fill, "GRAD": 0, "opsz": 24})
            write(f"material-{style.lower()}-{weight}", Face(inst, mcodes, MATERIAL_NAMES, 960, 0, scale=1.08),
                  f"Spark Icons Material {style} {weight}")

    OUT.mkdir(parents=True, exist_ok=True)
    for old in OUT.glob("*.ttf"):
        old.unlink()
    for new in work.glob("*.ttf"):
        new.replace(OUT / new.name)
    LICENSES.mkdir(parents=True, exist_ok=True)
    for file, text in [
        ("MIT-Phosphor.txt", src.text(PHOSPHOR, "package/LICENSE")),
        ("MIT-Fluent.txt", src.text(FLUENT + "LICENSE")),
        ("ISC-Lucide.txt", src.text(LUCIDE, "package/LICENSE")),
        ("MIT-Tabler.txt", src.text(TABLER, "package/LICENSE")),
        ("MIT-Bootstrap.txt", src.text(BOOTSTRAP, "package/LICENSE")),
        ("Apache-MaterialSymbols.txt", src.text(MATERIAL + "LICENSE")),
    ]:
        (LICENSES / file).write_text(text.strip() + "\n", "utf-8", newline="\n")
    print(f"wrote {len(list(OUT.glob('*.ttf')))} fonts to {OUT}", file=sys.stderr)


if __name__ == "__main__":
    main()
