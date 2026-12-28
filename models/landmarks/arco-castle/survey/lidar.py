"""Read the Province of Trento's half-metre tiles and locate cells in geographic degrees."""

import math
from pathlib import Path

import numpy as np


def tile(folder, kind, e, n):
    """The tile named by its south-west corner, with row 0 at the south."""
    suffix = {"dtm": "DTM", "dsm_first": "DSMFirst"}[kind]
    path = Path(folder) / kind / f"5h{e // 100:04d}{n // 100:05d}_{suffix}.asc"
    with path.open() as f:
        head = {k.lower(): float(v) for k, v in (next(f).split() for _ in range(6))}
        a = np.loadtxt(f, dtype=np.float32)
    # The Province gives the centre, not the corner, of the south-west cell.
    want = {"ncols": 1000, "nrows": 1000, "xllcenter": e + .25, "yllcenter": n + .25, "cellsize": .5}
    wrong = [k for k, v in want.items() if not abs(head.get(k, math.nan) - v) <= 1e-6]
    if wrong or a.shape != (1000, 1000):
        raise SystemExit(f"{path} is not the tile its name says: {wrong or a.shape}")
    a[a == head.get("nodata_value", -9999.0)] = np.nan
    return a[::-1]


def latlon_of_utm32(e, n):
    """Inverse Transverse Mercator series for EPSG:25832 (ETRS89, GRS 80, UTM 32N)."""
    # GRS 80 semimajor axis and inverse flattening; UTM scale, false east and zone 32 meridian.
    a, f = 6378137.0, 1 / 298.257222101
    k0, e0, lon0 = .9996, 500000, math.radians(9)
    e2 = f * (2 - f)
    ep2 = e2 / (1 - e2)
    mu = n / (k0 * a * (1 - e2 / 4 - 3 * e2**2 / 64 - 5 * e2**3 / 256))
    e1 = (1 - math.sqrt(1 - e2)) / (1 + math.sqrt(1 - e2))
    phi = (mu + (3 * e1 / 2 - 27 * e1**3 / 32) * math.sin(2 * mu)
           + (21 * e1**2 / 16 - 55 * e1**4 / 32) * math.sin(4 * mu)
           + (151 * e1**3 / 96) * math.sin(6 * mu) + (1097 * e1**4 / 512) * math.sin(8 * mu))
    s, c, t = math.sin(phi), math.cos(phi), math.tan(phi)
    C, T = ep2 * c**2, t**2
    w = 1 - e2 * s**2
    prime, meridian = a / math.sqrt(w), a * (1 - e2) / w**1.5
    d = (e - e0) / (prime * k0)
    lat = phi - prime * t / meridian * (d**2 / 2 - (5 + 3 * T + 10 * C - 4 * C * C - 9 * ep2) * d**4 / 24
                                       + (61 + 90 * T + 298 * C + 45 * T * T - 252 * ep2 - 3 * C * C) * d**6 / 720)
    lon = lon0 + (d - (1 + 2 * T + C) * d**3 / 6
                  + (5 - 2 * C + 28 * T - 3 * C * C + 8 * ep2 + 24 * T * T) * d**5 / 120) / c
    return math.degrees(lat), math.degrees(lon)
