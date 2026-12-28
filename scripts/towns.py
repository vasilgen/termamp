#!/usr/bin/env python3
"""Makes crates/app/assets/towns.json: the towns of the stations a new user is offered
(first-stations.txt), so the app needn't ask OpenStreetMap for them. Run it after changing
those stations. It asks only for places that aren't in the file yet, one a second, as
OpenStreetMap wants: about two minutes for all of them.

Then read the new names, and put the odd ones right in the file, where they stay: the city
for its district, and null (the app shows the region or the country) where the coordinates
are only the middle of a country.

    scripts/towns.py

The names: © OpenStreetMap contributors (ODbL), through Nominatim.
"""
import json
import math
import time
import urllib.parse
import urllib.request
from pathlib import Path

CRATES = Path(__file__).parent.parent / "crates"
TOWNS = CRATES / "app/assets/towns.json"
STATIONS = "https://de1.api.radio-browser.info/json/stations/byuuid"
REVERSE = "https://nominatim.openstreetmap.org/reverse"


def ask(url, data=None):
    request = urllib.request.Request(url, data, {"User-Agent": "first-stations-towns/1.0"})
    with urllib.request.urlopen(request, timeout=30) as reply:
        return json.load(reply)


def hundredths(degrees):
    """As `town_key` in places.rs rounds them: a half goes away from zero."""
    return int(math.copysign(math.floor(abs(degrees * 100) + 0.5), degrees))


def town(latitude, longitude):
    """The same question as town.rs asks, and the same answer taken from the reply."""
    place = {"lat": f"{latitude:.4f}", "lon": f"{longitude:.4f}"}
    how = {"format": "jsonv2", "zoom": 10, "layer": "address", "accept-language": "en"}
    address = ask(f"{REVERSE}?{urllib.parse.urlencode(place | how)}").get("address", {})
    names = (address.get(kind, "").strip() for kind in ("city", "town", "village", "municipality", "hamlet"))
    return next(filter(None, names), None)


lines = (CRATES / "core/assets/first-stations.txt").read_text(encoding="utf-8").splitlines()
ids = {line.split(" | ")[1] for line in lines if line and not line.startswith("#")}
stations = ask(STATIONS, urllib.parse.urlencode({"uuids": ",".join(sorted(ids))}).encode())
places = {}
for station in stations:
    at = station["geo_lat"], station["geo_long"]
    if None not in at and at != (0, 0):
        places.setdefault(",".join(str(hundredths(degrees)) for degrees in at), at)
print(f"{len(ids)} stations, {len(stations)} in the directory, {len(places)} places")

known = json.loads(TOWNS.read_text(encoding="utf-8")) if TOWNS.exists() else {}
towns = {key: name for key, name in known.items() if key in places}
try:
    for key, at in sorted(places.items()):
        if key not in towns:
            towns[key] = town(*at)
            print(f"{key} {towns[key]}", flush=True)
            time.sleep(1.1)
finally:  # what it found is kept, whatever happens
    TOWNS.parent.mkdir(exist_ok=True)
    TOWNS.write_text(json.dumps(towns, indent=2, ensure_ascii=False, sort_keys=True) + "\n", encoding="utf-8")
