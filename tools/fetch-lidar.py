#!/usr/bin/env python3
"""Fetch lidar tiles (DTM 2x2 m, DSM First 2x2 m) from the Ministry of the Environment's
"Download Banca Dati PST" service, the way its own web application does, and politely.

    tools/fetch-lidar.py OUT_DIR TILE [TILE ...]          (TILE: C38041400_0202 or C38041400)
    tools/fetch-lidar.py OUT_DIR --missing [SCENE]        (the tiles tools/data-manifest.txt
                                                          lists that are not on disk)

Then install and check them with
    tools/fetch-data.sh --lidar-archive OUT_DIR SCENE

How the service works (read from its map application's download cart, 2026-12):
  1. the tile grid is a public feature layer: tile code ("tavola"), "fid", "regione",
     "contratto" per tile;
  2. a POST to the downloads API with the product, the layer and up to 20 tiles opens a
     download session ("idSessione"); the files are packed on the server;
  3. the session's status is polled until it reads "ready", with one zip URL per part;
     the URLs name an internal host and are fetched through the public API path instead;
  4. the session is acknowledged when the files are in.

Politeness (the service is a public one, not a mirror): one request at a time, 1.5 s
between requests, status polled every 15 s, sessions of at most 13 tiles, a plain
User-Agent naming no one, files already in OUT_DIR never fetched again, and the run stops
at the first refusal or error instead of retrying in a loop. Ask the owner before fetching
tiles a scene does not list.

Licence: CC BY 4.0; credit "Ministero dell'Ambiente e della Sicurezza Energetica -
Geoportale Nazionale, Piano Straordinario di Telerilevamento (lidar)".
Standard library only.
"""
import json
import os
import re
import sys
import time
import urllib.parse
import urllib.request

UA = "7m scene data fetch (python urllib)"
GRID = "https://gis.platform.sim.mase.gov.it/portalgis/rest/services/Hosted/Grigliato_lidar/FeatureServer/1/query"
API = "https://sim.mase.gov.it/core/api/esri/api/v1/downloads"
FILES = "https://sim.mase.gov.it/core/api/esri"
LAYERS = {"DTM": "dtm_2x2", "DSMFirst": "dsm_first_2x2"}
PAUSE = 1.5
POLL = 15
BATCH = 13


def call(url, data=None, method=None, headers=None):
    time.sleep(PAUSE)
    h = {"User-Agent": UA}
    h.update(headers or {})
    req = urllib.request.Request(url, data=data, method=method, headers=h)
    with urllib.request.urlopen(req, timeout=300) as r:
        return r.read()


def grid_rows(codes):
    where = "tavola in (%s)" % ",".join("'%s'" % c for c in codes)
    q = urllib.parse.urlencode({"where": where, "outFields": "fid,tavola,regione,contratto", "returnGeometry": "false", "f": "json"})
    rows = [f["attributes"] for f in json.loads(call(GRID + "?" + q))["features"]]
    found = {r["tavola"] for r in rows}
    missing = [c for c in codes if c not in found]
    if missing:
        sys.exit("fetch-lidar: not in the service's grid: " + " ".join(missing))
    return rows


def fetch_batch(layer, codes, out, tag):
    rows = grid_rows(codes)
    body = {
        "canale": "PST2",
        "prodotto": "LIDAR_2014",
        "layer": layer,
        "tileList": [{"fid": str(r["fid"]), "tavola": r["tavola"], "regione": r["regione"], "contratto": r["contratto"]} for r in rows],
        "metadataList": [],
    }
    r = json.loads(call(API, json.dumps(body).encode(), "POST", {"Content-Type": "application/json"}))
    sid = r["idSessione"]
    print("%s: session %s for %d tiles (%s)" % (layer, sid, len(rows), r.get("reason", "")), flush=True)
    for _ in range(80):
        time.sleep(POLL)
        st = json.loads(call(API + "/" + sid))
        if st.get("status") == "ready" and len(st.get("urls", [])) >= st.get("expected", 1):
            break
    else:
        sys.exit("fetch-lidar: session %s not ready after 20 minutes; try again later" % sid)
    for n, u in enumerate(st["urls"]):
        dest = os.path.join(out, "%s_%s_%d.zip" % (layer, tag, n))
        if os.path.exists(dest):
            continue
        data = call(FILES + urllib.parse.urlparse(u).path)
        with open(dest + ".part", "wb") as f:
            f.write(data)
        os.replace(dest + ".part", dest)
        print("  %s (%d bytes)" % (dest, len(data)), flush=True)
    call(API + "/" + sid + "/ack", b"", "POST")


def missing_from_manifest(scene):
    root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    want = {k: set() for k in LAYERS}
    with open(os.path.join(root, "tools", "data-manifest.txt")) as f:
        for line in f:
            if line.startswith("#") or not line.strip():
                continue
            path, _, _, scenes, need, src = line.split("\t")[:6]
            if not src.startswith("manual:") or (scene and scene not in scenes.split(",")) or os.path.exists(os.path.join(root, path)):
                continue
            m = re.search(r"_(C\d+_\d{4})_(DTM|DSMFirst)\.tiff$", path)
            if m:
                want[m.group(2)].add(m.group(1))
    return {k: sorted(v) for k, v in want.items()}


def main(argv):
    if len(argv) < 2 or argv[0] in ("-h", "--help"):
        print(__doc__)
        return 0 if argv and argv[0] in ("-h", "--help") else 2
    out = argv[0]
    os.makedirs(out, exist_ok=True)
    if argv[1] == "--missing":
        want = missing_from_manifest(argv[2] if len(argv) > 2 else "")
    else:
        codes = sorted({c if "_" in c else c + "_0202" for c in argv[1:]})
        want = {k: codes for k in LAYERS}
    if not any(want.values()):
        print("fetch-lidar: nothing to fetch")
        return 0
    for product, codes in want.items():
        for i in range(0, len(codes), BATCH):
            fetch_batch(LAYERS[product], codes[i : i + BATCH], out, "%s-%03d" % (product, i))
    print("done: now run tools/fetch-data.sh --lidar-archive %s SCENE" % out)
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
