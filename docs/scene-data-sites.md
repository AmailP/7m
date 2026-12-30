# Fetching scene data, politely

The real-road scenes are baked from data on public services run by ministries, regions
and volunteers. They are not mirrors: one request at a time, pauses between requests,
nothing fetched twice. Read `docs/real-roads.md` ("Getting the scene data") first; this
page adds how each site works and what to watch for.

## Before anything

- **Ask the owner** before fetching data a scene does not already list in
  `tools/data-manifest.txt`, and before using a source whose licence they have not cleared.
- `data/` stays out of git; nothing in it is deleted or overwritten. Downloads go to a new
  folder (`/root/<name>-dl` or the scratchpad) and are installed and checked by
  `tools/fetch-data.sh`.
- Treat downloaded files as untrusted: their own folder, scripts elsewhere, Python with `-I`.
- The network allowlist of the session must have the host; if the proxy refuses it, ask the
  owner to allow it (the environment's settings) rather than looking for another route.

## Politeness rules (every site)

- A plain User-Agent naming the tool, never a person or an e-mail address
  (`fetch-data.sh (curl)`, `7m scene data fetch (python urllib)`).
- One request at a time; 1.5-2 s between requests; poll a job's status every 15 s, not faster.
- Never re-fetch a file that is on disk and verified; resume, do not restart.
- On a refusal, a 429/503, a captcha, a changed page or terms: stop, do not retry in a loop,
  and tell the owner.
- Fetch only the tiles the scene needs (its window plus a margin), not whole regions.

## Where the bakers read them

The bakers of format v12 read files in the form `packaging/inputs/open.txt` and `osm.txt` list, not
as the sites give them: heights as GeoTIFFs, unchanged but for the rounding to whole centimetres of some, each line's last column saying what
was done to the file. A new source is described in `packaging/inputs/open-sources.ron`: its licence, credit
and folders, and what its files leave out, most often the unit of the heights and what they are measured from.
Take both from the publisher's own page.

`scripts/fetch-sources.sh FOLDER [AREA]` downloads those files, the ones on the two lists and no others,
from the project's own store into `FOLDER/osm` and `FOLDER/open`, and checks each one's size and SHA-256.

## The sites

### Lidar: Ministry of the Environment, "Download Banca Dati PST"

DTM 2x2 m and DSM First 2x2 m, Sicily, flown 2008-2014. CC BY 4.0; credit
"Ministero dell'Ambiente e della Sicurezza Energetica - Geoportale Nazionale, Piano
Straordinario di Telerilevamento (lidar)". Hosts: `sim.mase.gov.it`,
`gis.platform.sim.mase.gov.it` (and `gn.mase.gov.it` for the documentation).

`tools/fetch-lidar.py` does what the web application's download cart does:

1. tile attributes from the public grid layer
   `https://gis.platform.sim.mase.gov.it/portalgis/rest/services/Hosted/Grigliato_lidar/FeatureServer/1/query`
   (`where=tavola in ('C38041400_0202', ...)`, fields `fid,tavola,regione,contratto`);
2. `POST https://sim.mase.gov.it/core/api/esri/api/v1/downloads` with
   `{"canale":"PST2","prodotto":"LIDAR_2014","layer":"dtm_2x2" | "dsm_first_2x2","tileList":[...],"metadataList":[]}`
   opens a session (`idSessione`); the app allows 20 tiles, the script asks for 13;
3. `GET .../downloads/{id}` until `status` is `ready` (minutes); its URLs name an internal
   host: fetch each as `https://sim.mase.gov.it/core/api/esri/api/v1/downloads/{id}/file/{n}`;
4. `POST .../downloads/{id}/ack` when the files are in.

```bash
tools/fetch-lidar.py /root/lidar-dl --missing tusa-cefalu
```

```bash
tools/fetch-data.sh --lidar-archive /root/lidar-dl tusa-cefalu
```

Tile codes: `C` + latitude and longitude of the tile's corner in hundredths of a degree
(`C3804` 38.04 N, `1400` 14.00 E), `_0202` the 2 m product; tiles are 0.02 degrees square.

### Houses: Sicilian regional technical map (CTR 1:10,000, 2012-2013)

The Regione Siciliana's *Carta Tecnica Regionale*, buildings, one archive of shapefiles (164 MB, ETRS89 / UTM 33N), CC BY 4.0,
credit "Regione Siciliana - SITR". The areas are the layer `CTR_B_Edificato_1_A`, their codes the field `CODICE`: B001 a house, B006 a hut.
The archive and the
outlines stay out of git; the outlines are one of the bakers' files (`packaging/inputs/open.txt`).

The box's west side is where the scene's streets thin out to single roads (measured: of the houses west of it one stands
within 25 m of a street, nine within 50 m); further west whole settlements would stand in open fields. Its south side lies on
the hill of Tusa's made ground, some 300 m south of the village's start; that ground goes 4.9 km further south, without outlines. The file for the coast's bakes:

```bash
python3 -I tools/house-outlines.py CTR_ATA_2012_2013_B_Edificato.zip CTR_B_Edificato_1_A CODICE "B001 B006" 33 410500,4204000,440000,4215500 OUT.txt
```

### Orthophotos: Sicilian regional map service (AGEA 2019, 20 cm)

Host `map.sitr.regione.sicilia.it`, ArcGIS ImageServer
`ortofoto/ortofoto_2019_20cm_sicilia`, `exportImage` per 400 x 200 m tile (EPSG:25833, 1000
x 500 px JPEG). **No stated licence**: a measuring reference only, never committed, packaged
or redistributed. No baker reads them. Fetch with
`tools/fetch-data.sh --with-ortho SCENE` (it pauses 2 s between files). A new area: add its
tiles to `data/<scene>/window.json` (`ortho.tiles`), `ortho.json` and the manifest
(`need=ortho`, the exportImage URL, licence `none-stated ...`). The service renders each tile
again on every request, so the bytes may differ from the manifest: the script keeps them
with a warning.

### Elevation outside the lidar: Copernicus GLO-30

AWS open data bucket `copernicus-dem-30m` (`*.amazonaws.com`), CC BY 4.0-like Copernicus
licence; listed in the manifest, fetched by `tools/fetch-data.sh`.

### OpenStreetMap

`data/<scene>/osm.json`, `osm_extra.json` are in git (ODbL). To refresh them use the Overpass
API with the scene's bbox, one query, and keep the extract's date in the commit message; ask
the owner first (a refresh changes every bake).

### The published scene pack

The pack of scene bricks is an asset of a GitHub release, listed in `packaging/bricks.txt`;
`scripts/fetch-bricks.sh` downloads it. A new release needs the owner's word.

## Sources looked at, not used (licence)

- Cadastral map (Agenzia delle Entrate WMS): licence to confirm with the owner and the
  host to allow; footprints would beat the lidar block pass in old towns.
- Soil data for the off-road physics: SoilGrids 2.0 and ESA WorldCover (CC BY 4.0) usable;
  ESDAC / LUCAS (no redistribution), Carta della Natura (restricted), the Sicilian soil map
  (licence unknown) not.
