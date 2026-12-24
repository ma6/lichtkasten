#!/usr/bin/env python3
"""Writes src-tauri/resources/places.bin, the place names Lichtkasten shows
for photos with GPS data (#85), from GeoNames (https://www.geonames.org,
CC BY 4.0): every place with at least 1,000 inhabitants (cities1000), its
region (admin1) and country, with German and English names. A section of
a city (PPLX, such as Warnemünde in Rostock) keeps the city it belongs to,
so it shows as "Warnemünde, Rostock" and is found by either name; a section
whose city is not found is left out.

Called by scripts/make-places.sh with the folder of the downloaded files.

Format (little endian), read by src-tauri/src/places.rs:
  b"LKPL", u32 version (2), u32 strings, u32 regions, u32 places
  strings:  u32 end offset each, then the UTF-8 bytes
  regions:  u32 English name, u32 German name (string indices)
  places:   i32 lat, i32 lon (1e-5 degrees), u32 English name,
            u32 German name, u32 region (0xFFFFFFFF: none), 2 bytes country,
            u32 city a section belongs to (place index; 0xFFFFFFFF: none)
"""
import math
import struct
import sys
import zipfile
from pathlib import Path

NONE = 0xFFFFFFFF
# The city of a section is at most this far away.
SECTION_KM = 25.0


def km(a: tuple[float, float], b: tuple[float, float]) -> float:
    p1, p2 = math.radians(a[0]), math.radians(b[0])
    dl = math.radians(b[1] - a[1])
    h = math.sin((p2 - p1) / 2) ** 2 + math.cos(p1) * math.cos(p2) * math.sin(dl / 2) ** 2
    return 6371.0 * 2 * math.asin(min(1.0, math.sqrt(h)))


def parents(places: list) -> dict[int, int]:
    """Section id -> id of its city: a place (not a section) in the same
    country and region, within SECTION_KM, with more inhabitants; the one
    sharing the most administrative codes, then the biggest."""
    towns: dict[str, list] = {}
    for p in places:
        if not p[6]:
            towns.setdefault(p[5], []).append(p)
    found = {}
    for p in places:
        if not p[6]:
            continue
        best = None
        for t in towns.get(p[5], []):
            if t[7] <= p[7] or km((p[2], p[3]), (t[2], t[3])) > SECTION_KM:
                continue
            shared = 0
            for a, b in zip(p[8], t[8]):
                if not a or a != b:
                    break
                shared += 1
            rank = (shared, t[7])
            if best is None or rank > best[0]:
                best = (rank, t[0])
        if best:
            found[p[0]] = best[1]
    return found


def main(src: Path, out: Path) -> None:
    # (id, name, lat, lon, country, admin1 key, section, population, (admin2, admin3, admin4))
    places = []
    with zipfile.ZipFile(src / "cities1000.zip") as z, z.open("cities1000.txt") as f:
        for line in f:
            c = line.decode("utf-8").rstrip("\n").split("\t")
            # Abandoned and historical places are left out.
            if c[6] != "P" or c[7] in ("PPLH", "PPLQ", "PPLW", "PPLCH"):
                continue
            places.append(
                (int(c[0]), c[1], float(c[4]), float(c[5]), c[8], f"{c[8]}.{c[10]}", c[7] == "PPLX", int(c[14] or 0), (c[11], c[12], c[13]))
            )
    city_of = parents(places)
    places = [p for p in places if not p[6] or p[0] in city_of]

    regions = {}  # key -> (geonameid, name)
    for line in (src / "admin1CodesASCII.txt").read_text(encoding="utf-8").splitlines():
        c = line.split("\t")
        if len(c) >= 4:
            regions[c[0]] = (int(c[3]), c[1])

    wanted = {p[0] for p in places} | {r[0] for r in regions.values()}
    # Best name per id and language: preferred first, never colloquial or historic.
    names: dict[tuple[int, str], tuple[int, str]] = {}
    with zipfile.ZipFile(src / "alternateNamesV2.zip") as z, z.open("alternateNamesV2.txt") as f:
        for line in f:
            c = line.decode("utf-8").rstrip("\n").split("\t")
            if len(c) < 8 or c[2] not in ("de", "en"):
                continue
            gid = int(c[1])
            if gid not in wanted or c[6] == "1" or c[7] == "1":
                continue
            rank = 0 if c[4] == "1" else (2 if c[5] == "1" else 1)
            key = (gid, c[2])
            if key not in names or rank < names[key][0]:
                names[key] = (rank, c[3])

    strings: list[str] = []
    index: dict[str, int] = {}

    def s(text: str) -> int:
        if text not in index:
            index[text] = len(strings)
            strings.append(text)
        return index[text]

    def both(gid: int, fallback: str) -> tuple[int, int]:
        en = names.get((gid, "en"), (0, fallback))[1]
        de = names.get((gid, "de"), (0, en))[1]
        return s(en), s(de)

    region_rows = []
    region_of = {}
    for key, (gid, name) in sorted(regions.items()):
        region_of[key] = len(region_rows)
        region_rows.append(both(gid, name))

    rows = []
    for gid, name, lat, lon, country, admin, *_ in places:
        en, de = both(gid, name)
        cc = (country.upper() + "  ")[:2].encode("ascii")
        rows.append((round(lat * 1e5), round(lon * 1e5), en, de, region_of.get(admin, NONE), cc, gid))
    rows.sort(key=lambda r: (r[0] // 100000, r[1] // 100000))
    row_of = {r[6]: i for i, r in enumerate(rows)}

    data = bytearray(b"LKPL")
    data += struct.pack("<IIII", 2, len(strings), len(region_rows), len(rows))
    blob = bytearray()
    for text in strings:
        blob += text.encode("utf-8")
        data += struct.pack("<I", len(blob))
    data += blob
    for en, de in region_rows:
        data += struct.pack("<II", en, de)
    for lat, lon, en, de, region, cc, gid in rows:
        city = row_of[city_of[gid]] if gid in city_of else NONE
        data += struct.pack("<iiIII", lat, lon, en, de, region) + cc + struct.pack("<I", city)
    out.write_bytes(data)
    print(f"{len(rows)} Orte ({len(city_of)} Stadtteile), {len(region_rows)} Regionen, {len(data) / 1e6:.1f} MB → {out}")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
