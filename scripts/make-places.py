#!/usr/bin/env python3
"""Writes src-tauri/resources/places.bin, the place names Lichtkasten shows
for photos with GPS data (#85), from GeoNames (https://www.geonames.org,
CC BY 4.0): every place with at least 1,000 inhabitants (cities1000), its
region (admin1) and country (city sections such as
"Intendente" in Lisbon are left out), with German and English names.

Called by scripts/make-places.sh with the folder of the downloaded files.

Format (little endian), read by src-tauri/src/places.rs:
  b"LKPL", u32 version (1), u32 strings, u32 regions, u32 places
  strings:  u32 end offset each, then the UTF-8 bytes
  regions:  u32 English name, u32 German name (string indices)
  places:   i32 lat, i32 lon (1e-5 degrees), u32 English name,
            u32 German name, u32 region (0xFFFFFFFF: none), 2 bytes country
"""
import struct
import sys
import zipfile
from pathlib import Path

NONE = 0xFFFFFFFF


def main(src: Path, out: Path) -> None:
    places = []  # (id, name, lat, lon, country, admin1 key)
    with zipfile.ZipFile(src / "cities1000.zip") as z, z.open("cities1000.txt") as f:
        for line in f:
            c = line.decode("utf-8").rstrip("\n").split("\t")
            # Sections of a city (PPLX), abandoned and historical places are left out.
            if c[6] != "P" or c[7] in ("PPLX", "PPLH", "PPLQ", "PPLW", "PPLCH"):
                continue
            places.append((int(c[0]), c[1], float(c[4]), float(c[5]), c[8], f"{c[8]}.{c[10]}"))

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
    for gid, name, lat, lon, country, admin in places:
        en, de = both(gid, name)
        cc = (country.upper() + "  ")[:2].encode("ascii")
        rows.append((round(lat * 1e5), round(lon * 1e5), en, de, region_of.get(admin, NONE), cc))
    rows.sort(key=lambda r: (r[0] // 100000, r[1] // 100000))

    data = bytearray(b"LKPL")
    data += struct.pack("<IIII", 1, len(strings), len(region_rows), len(rows))
    blob = bytearray()
    for text in strings:
        blob += text.encode("utf-8")
        data += struct.pack("<I", len(blob))
    data += blob
    for en, de in region_rows:
        data += struct.pack("<II", en, de)
    for lat, lon, en, de, region, cc in rows:
        data += struct.pack("<iiIII", lat, lon, en, de, region) + cc
    out.write_bytes(data)
    print(f"{len(rows)} Orte, {len(region_rows)} Regionen, {len(data) / 1e6:.1f} MB → {out}")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
