#!/usr/bin/env python3
"""Genera core/src/glyphs.rs desde Bravura.otf (requiere fonttools).

Uso: gen_glyphs.py Bravura.otf glyphnames.json > core/src/glyphs.rs
Las coordenadas quedan en espacios de pentagrama, con el eje y hacia abajo.
"""
import json, sys
from fontTools.ttLib import TTFont
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen

NAMES = """gClef fClef noteheadWhole noteheadHalf noteheadBlack flag8thUp flag8thDown
flag16thUp flag16thDown restWhole restHalf restQuarter rest8th rest16th accidentalSharp
accidentalFlat accidentalNatural augmentationDot repeatDot tuplet3 metNoteQuarterUp""".split()
NAMES += [f"timeSig{i}" for i in range(10)]

font = TTFont(sys.argv[1])
meta = json.load(open(sys.argv[2]))
cmap, glyphs = font.getBestCmap(), font.getGlyphSet()
scale = 4 / font["head"].unitsPerEm
print("// Generado por tools/gen_glyphs.py a partir de Bravura (SIL OFL 1.1, ver licenses/).")
print("pub const GLYPHS: &[(&str, f32, &str)] = &[")
for name in NAMES:
    gname = cmap[int(meta[name]["codepoint"][2:], 16)]
    pen = SVGPathPen(glyphs, lambda v: f"{v:.3f}".rstrip("0").rstrip("."))
    glyphs[gname].draw(TransformPen(pen, (scale, 0, 0, -scale, 0, 0)))
    print(f'    ("{name}", {glyphs[gname].width * scale:.3f}, "{pen.getCommands()}"),')
print("];")
