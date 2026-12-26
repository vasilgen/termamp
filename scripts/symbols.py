#!/usr/bin/env python3
"""Makes the desktop app's assets/symbols.ttf: the symbols that JetBrains Mono hasn't
(SYMBOLS in canvas.rs), taken from JuliaMono, each level with the middle of the text.

    pip install fonttools
    scripts/symbols.py JuliaMono-Medium.ttf

JuliaMono: https://github.com/cormullion/juliamono. Its licence (assets/symbols-OFL.txt)
wants a changed copy to have another name.
"""
import re
import sys
from pathlib import Path

from fontTools.subset import Options, Subsetter
from fontTools.ttLib import TTFont

DESKTOP = Path(__file__).parent.parent / "crates/desktop"
NAME = "termamp symbols"
MIDDLE = 0.365  # half as high as a capital letter, for a text size of 1

symbols = re.search(r'SYMBOLS: &str = "(.+?)"', (DESKTOP / "src/canvas.rs").read_text())[1]
font = TTFont(sys.argv[1])
subsetter = Subsetter(Options(layout_features=[], hinting=False))
subsetter.populate(text=symbols)
subsetter.subset(font)

for symbol in symbols:
    glyph = font["glyf"][font.getBestCmap()[ord(symbol)]]
    up = round(MIDDLE * font["head"].unitsPerEm - (glyph.yMin + glyph.yMax) / 2)
    glyph.coordinates.translate((0, up))
    glyph.recalcBounds(font["glyf"])

for entry in font["name"].names:
    if entry.nameID != 0:  # 0 is the copyright
        entry.string = {2: "Regular", 6: NAME.replace(" ", "-")}.get(entry.nameID, NAME)
font["OS/2"].usWeightClass = 400
font.save(DESKTOP / "assets/symbols.ttf")
