#!/usr/bin/env python3
"""Rebuild the embedded menu fallback with fonttools 4.69.1.

Pass the original variable font as the only argument. Its OFL is in vendor/LICENSE-menu-font.
https://github.com/google/fonts/tree/a85815a42757630ce188fdad368c2dfc444d4773/ofl/notosanssc
"""
import hashlib
from pathlib import Path
import sys

from fontTools import subset
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont

root = Path(__file__).resolve().parents[1]
source = Path(sys.argv[1])
if hashlib.sha256(source.read_bytes()).hexdigest() != "a3041811a78c361b1de50f953c805e0244951c21c5bd412f7232ef0d899af0da":
    raise SystemExit("Expected NotoSansSC[wght].ttf from the pinned Google Fonts revision")
font = TTFont(source, recalcTimestamp=False)
chars = {ord(c) for c in (root / "vendor/dagda-host/src/i18n.rs").read_text(encoding="utf-8") if not c.isascii()}
missing = chars.difference(font.getBestCmap())
if missing:
    raise SystemExit(f"Missing code points {sorted(missing)}")
opts = subset.Options()
opts.layout_features = []
opts.name_IDs = [0, 1, 2, 3, 4, 5, 6, 13, 14]
subsetter = subset.Subsetter(options=opts)
subsetter.populate(unicodes=sorted(chars))
subsetter.subset(font)
instantiateVariableFont(font, {"wght": 550}, inplace=True)
names = {1: "Dagda Menu", 2: "Regular", 3: "DagdaMenu-Regular",
         4: "Dagda Menu Regular", 6: "DagdaMenu-Regular", 17: "Regular"}
for record in font["name"].names:
    if record.nameID in names:
        record.string = names[record.nameID].encode(record.getEncoding())
font.save(root / "vendor/menu-font.ttf")
print(f"Included {len(chars)} non-ASCII menu characters")
