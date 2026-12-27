#!/usr/bin/env python3
"""Draws the desktop app's icon, assets/icon.png: the app's globe in pixels, half in the
night, with a station on it. It's painted as the app paints it (crates/ui/src/globe/
sphere.rs), from the same map, in the Classic theme's colours. And assets/icon.ico, the
same for Windows: in its sizes, without the space around it that a Mac's has. And
web/apple-touch-icon.png, for an iPhone's home screen, which rounds the corners itself.

    pip install pillow
    scripts/icon.py
"""
from math import asin, atan2, cos, degrees, hypot, radians, sin, sqrt
from pathlib import Path

from PIL import Image, ImageDraw

CRATES = Path(__file__).parent.parent / "crates"
PLATE, SEA, LAND = (14, 14, 22), (16, 28, 120), (46, 232, 32)
RIM, STATION = (62, 64, 84), (255, 214, 0)
NIGHT = 0.35  # how much of its colour a place keeps at night
DITHER = ((0, 8, 2, 10), (12, 4, 14, 6), (3, 11, 1, 9), (15, 7, 13, 5))
# Latitudes and longitudes: the middle of the globe, and where the sun is overhead.
FACING, SUN = (48.85, 2.28), (-23.37, 60)

SIZE, SMOOTH = 1024, 4
# macOS's shape for an icon: the plate's edge and its corners.
EDGE, CORNER = 100, 185
PIXEL, ACROSS = 13, 48  # a pixel of the globe, and how many there are across

land = Image.open(CRATES / "ui/assets/land.pbm").convert("1").convert("L")


def is_land(latitude, longitude):
    """The four nearest points of the map blended, so the coasts are smooth."""
    u = (longitude + 180) / 360 * land.width - 0.5
    v = (90 - latitude) / 180 * land.height - 0.5
    x, y = int(u // 1), int(v // 1)

    def at(x, y):
        return land.getpixel((x % land.width, min(max(y, 0), land.height - 1))) == 0

    top = at(x, y) + (at(x + 1, y) - at(x, y)) * (u - x)
    bottom = at(x, y + 1) + (at(x + 1, y + 1) - at(x, y + 1)) * (u - x)
    return top + (bottom - top) * (v - y) >= 0.5


def colour(column, row):
    radius = ACROSS / 2
    from_station = hypot(column - radius, row - radius)
    if from_station <= 3:
        return STATION if from_station <= 2 else PLATE
    x, y = (column + 0.5) / radius - 1, 1 - (row + 0.5) / radius
    out = hypot(x, y)
    if out > 1 - 1 / radius:
        return RIM if out <= 1 else None
    z, tilt = sqrt(1 - out * out), radians(FACING[0])
    latitude = asin(y * cos(tilt) + z * sin(tilt))
    longitude = FACING[1] + degrees(atan2(x, z * cos(tilt) - y * sin(tilt)))
    # How high the sun is there: 1 overhead, 0 at sunset.
    from_sun, sun = radians(longitude - SUN[1]), radians(SUN[0])
    height = sin(latitude) * sin(sun) + cos(latitude) * cos(sun) * cos(from_sun)
    here = LAND if is_land(degrees(latitude), longitude) else SEA
    if height > ((DITHER[row % 4][column % 4] + 0.5) / 16 - 0.5) * 0.15:
        return here
    return tuple(int(dark + (lit - dark) * NIGHT) for dark, lit in zip(PLATE, here))


def draw():
    plate = Image.new("RGBA", (SIZE * SMOOTH, SIZE * SMOOTH))
    edges = (EDGE * SMOOTH, EDGE * SMOOTH, (SIZE - EDGE) * SMOOTH, (SIZE - EDGE) * SMOOTH)
    ImageDraw.Draw(plate).rounded_rectangle(edges, CORNER * SMOOTH, fill=PLATE)
    icon = plate.resize((SIZE, SIZE), Image.Resampling.LANCZOS)
    start = (SIZE - ACROSS * PIXEL) // 2
    for row in range(ACROSS):
        for column in range(ACROSS):
            if here := colour(column, row):
                x, y = start + column * PIXEL, start + row * PIXEL
                icon.paste(here, (x, y, x + PIXEL, y + PIXEL))
    return icon


if __name__ == "__main__":
    icon = draw()
    icon.save(CRATES / "desktop/assets/icon.png", optimize=True)
    icon = icon.crop((EDGE, EDGE, SIZE - EDGE, SIZE - EDGE))
    icon.save(CRATES / "desktop/assets/icon.ico", sizes=[(side, side) for side in (16, 24, 32, 48, 64, 128, 256)])
    square = Image.new("RGB", icon.size, PLATE)
    square.paste(icon, mask=icon)
    square.resize((180, 180), Image.Resampling.LANCZOS).save(CRATES.parent / "web/apple-touch-icon.png", optimize=True)
