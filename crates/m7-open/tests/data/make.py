#!/usr/bin/env python3
"""One made-up hill as small GeoTIFFs of every kind the CC Baker reads (the tests of `src/heights.rs` read them).

Written with GDAL's Python bindings (3.13 with PROJ), so that another program than the reader's says
how a file is laid out and where a place lies on a map. `python3 make.py`, in this folder.
"""
import numpy as np
from osgeo import gdal, osr

gdal.UseExceptions()
LAT, LON = 46.0, 11.5
EAST, NORTH = 77500.0, 111150.0  # metres to a degree there, rounded: they only shape the hill
NODATA = -9999


def hill(lat, lon):
    e, n = (lon - LON) * EAST, (lat - LAT) * NORTH
    return 300 + np.exp(-(e * e + n * n) / 3200) + 0.004 * e


def system(epsg):
    s = osr.SpatialReference()
    s.ImportFromEPSG(epsg) if isinstance(epsg, int) else s.ImportFromProj4(epsg)
    s.SetAxisMappingStrategy(osr.OAMS_TRADITIONAL_GIS_ORDER)
    return s


def write(name, epsg=25832, kind=gdal.GDT_Float32, size=(64, 60), pixel=(1.0, 1.0), turn=0.0, options=(), scale=None,
          offset=0.0, unit=None, metres=1.0, point=False, bands=1, band=1, hole=NODATA, tag=True, says=True):
    s = system(epsg)
    to = osr.CoordinateTransformation(system(4326), s)
    back = osr.CoordinateTransformation(s, system(4326))
    x, y, _ = to.TransformPoint(LON, LAT)
    (w, h), (px, py) = size, pixel
    c, d = np.cos(turn), np.sin(turn)
    g = [0, px * c, py * d, 0, px * d, -py * c]
    g[0], g[3] = x - g[1] * w / 2 - g[2] * h / 2, y - g[4] * w / 2 - g[5] * h / 2
    col, row = np.meshgrid(np.arange(w) + 0.5, np.arange(h) + 0.5)
    pts = np.column_stack([(g[0] + g[1] * col + g[2] * row).ravel(), (g[3] + g[4] * col + g[5] * row).ravel()])
    ll = np.array(back.TransformPoints(pts))
    v = hill(ll[:, 1], ll[:, 0]).reshape(h, w) / metres
    whole = kind not in (gdal.GDT_Float32, gdal.GDT_Float64)
    if scale:
        v = (v - offset) / scale
    if whole:
        v = np.round(v)
    if hole is not None:
        v[:4, :5] = hole
    f = gdal.GetDriverByName("GTiff").Create(name + ".tif", w, h, bands, kind, list(options))
    f.SetGeoTransform(g)
    if says:
        f.SetProjection(s.ExportToWkt())
    if point:
        f.SetMetadataItem("AREA_OR_POINT", "Point")
    for n in range(1, bands + 1):
        b = f.GetRasterBand(n)
        b.WriteArray(v if n == band else np.full_like(v, 7))
        if tag and hole is not None:
            b.SetNoDataValue(hole)
        if scale:
            b.SetScale(scale)
            b.SetOffset(offset)
        if unit:
            b.SetUnitType(unit)


F64, I16, U16, I32, U32 = gdal.GDT_Float64, gdal.GDT_Int16, gdal.GDT_UInt16, gdal.GDT_Int32, gdal.GDT_UInt32
TILES = ["TILED=YES", "BLOCKXSIZE=32", "BLOCKYSIZE=16"]
# How the numbers are stored: all of one grid.
write("plain")
write("f64-deflate-p3-tiles", kind=F64, options=["COMPRESS=DEFLATE", "PREDICTOR=3", *TILES])
write("f32-lzw-p2", options=["COMPRESS=LZW", "PREDICTOR=2", "BLOCKYSIZE=7"])
write("f32-packbits", options=["COMPRESS=PACKBITS", "BLOCKYSIZE=7"])
write("f32-zstd-p3-tiles", options=["COMPRESS=ZSTD", "PREDICTOR=3", *TILES])
write("f32-zstd-p3-big-end", options=["COMPRESS=ZSTD", "PREDICTOR=3", "ENDIANNESS=BIG", "BLOCKYSIZE=7"])
write("i16-zstd-p2", kind=I16, scale=0.01, offset=300.0, options=["COMPRESS=ZSTD", "PREDICTOR=2"])
write("i16-zstd-p2-big-end", kind=I16, scale=0.01, offset=300.0, options=["COMPRESS=ZSTD", "PREDICTOR=2", "ENDIANNESS=BIG", *TILES])
write("u16-lzw-tiles", kind=U16, scale=0.01, hole=65535, options=["COMPRESS=LZW", *TILES])
write("i32-deflate-p2-bigtiff", kind=I32, scale=0.01, hole=-999900, options=["COMPRESS=DEFLATE", "PREDICTOR=2", "BIGTIFF=YES", "BLOCKYSIZE=7"])
write("u32-big-end-bigtiff", kind=U32, scale=0.001, hole=0, options=["ENDIANNESS=BIG", "BIGTIFF=YES"])
write("bands-together", bands=3, band=2, options=["COMPRESS=ZSTD", "PREDICTOR=3", "INTERLEAVE=PIXEL", "PHOTOMETRIC=MINISBLACK", *TILES])
write("bands-apart", bands=3, band=2, options=["COMPRESS=DEFLATE", "INTERLEAVE=BAND", "PHOTOMETRIC=MINISBLACK", "BLOCKYSIZE=7"])
# How they are placed.
write("middles", point=True)
write("turned", turn=0.35, point=True)
write("equal-area", epsg=3035)
write("conformal", epsg=3034)
write("mercator-far-off", epsg=2180)
write("degrees-wgs84", epsg=4326, size=(84, 54), pixel=(1e-5, 1e-5))
write("degrees-etrs89", epsg=4258, size=(84, 54), pixel=(1e-5, 1e-5), point=True)
write("half-metres-f64", kind=F64, size=(130, 120), pixel=(0.5, 0.5), options=["COMPRESS=ZSTD", "PREDICTOR=3"])
# What they are.
write("feet", unit="ft", metres=0.3048)
# What a file can leave out, or have wrong.
write("no-system", says=False)
write("no-nodata", tag=False)
write("old-datum", epsg=3003)
write("ellipsoid", epsg=4979, size=(84, 54), pixel=(1e-5, 1e-5))
write("own-map", epsg="+proj=tmerc +lat_0=0 +lon_0=11 +k=0.9995 +x_0=300000 +y_0=0 +datum=WGS84 +units=m +no_defs")
write("wide", size=(16, 15), pixel=(4.0, 4.0))
# A photo: three colours of 8 bits.
f = gdal.GetDriverByName("GTiff").Create("photo.tif", 20, 10, 3, gdal.GDT_Byte, ["COMPRESS=LZW", "PHOTOMETRIC=RGB", "PREDICTOR=2"])
f.SetGeoTransform([600000, 1, 0, 5000000, 0, -1])
f.SetProjection(system(25832).ExportToWkt())
for n in range(3):
    f.GetRasterBand(n + 1).WriteArray((np.arange(200).reshape(10, 20) + 50 * n) % 256)
