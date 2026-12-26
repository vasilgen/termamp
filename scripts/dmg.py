#!/usr/bin/env python3
"""Makes assets/dmg.DS_Store: how the Mac's disk image looks when it's opened. Finder keeps
that in a hidden file, .DS_Store: here a small window with large icons, termamp.app on the
left and Applications on the right, to drag one onto the other. `scripts/app.sh dmg` puts
the file in the disk image.

    pip install ds_store
    scripts/dmg.py
"""
from pathlib import Path

from ds_store import DSStore

ASSETS = Path(__file__).parent.parent / "crates/desktop/assets"
WIDTH, HEIGHT, ICON = 540, 320, 128

with DSStore.open(str(ASSETS / "dmg.DS_Store"), "w+") as view:
    view["."]["vSrn"] = ("long", 1)
    view["."]["icvl"] = ("type", b"icnv")  # as icons, not as a list
    view["."]["bwsp"] = {
        "WindowBounds": f"{{{{200, 200}}, {{{WIDTH}, {HEIGHT}}}}}",
        "ShowSidebar": False,
        "ShowStatusBar": False,
        "ShowPathbar": False,
        "ShowTabView": False,
        "ShowToolbar": False,
    }
    view["."]["icvp"] = {
        "viewOptionsVersion": 1,
        "arrangeBy": "none",
        "iconSize": float(ICON),
        "textSize": 13.0,
        "labelOnBottom": True,
        "showIconPreview": True,
        "showItemInfo": False,
        "gridSpacing": 100.0,
        "gridOffsetX": 0.0,
        "gridOffsetY": 0.0,
        "backgroundType": 0,
        "backgroundColorRed": 1.0,
        "backgroundColorGreen": 1.0,
        "backgroundColorBlue": 1.0,
    }
    view["termamp.app"]["Iloc"] = (WIDTH // 4 + 5, 130)
    view["Applications"]["Iloc"] = (WIDTH * 3 // 4 - 5, 130)
