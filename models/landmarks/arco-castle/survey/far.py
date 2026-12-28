"""The rock's sheet (rock.json, by rock.py) as the ground kept from far, placed in latitude and longitude.

Run: python3 -IB far.py ROCK.json OUT.json
A draft: the game does not read it yet (`m7_scene::placed::Far` can). The sheet is a grid on UTM 32N, so on the map it is turned
by 1.36 degrees. Its corners are given, and a node's place is read between them: `place` below is how a reader finds one.
"""

import json
from pathlib import Path
import sys

# Also find the survey's own helper when Python is run in isolated mode (-I).
sys.path.insert(0, str(Path(__file__).resolve().parent))
from lidar import latlon_of_utm32

CORNERS = ("south_west", "south_east", "north_east", "north_west")  # in the order of an outline


def sheet(rock):
    """The far sheet's record from the rock's."""
    rows = rock["rows_from_the_south"]
    columns, count, cell = len(rows[0]), len(rows), rock["cell"]
    e = (rock["e0"], rock["e0"] + (columns - 1) * cell)
    n = (rock["n0"], rock["n0"] + (count - 1) * cell)
    at = [latlon_of_utm32(*p) for p in ((e[0], n[0]), (e[1], n[0]), (e[1], n[1]), (e[0], n[1]))]
    return {
        "about": "DRAFT, the game does not read it yet: ground kept from far, one grid of heights in metres above sea level",
        "drawn_from": "Provincia Autonoma di Trento, LiDAR PAT 2014 / 2018, CC BY 4.0: a sheet held under its terrain model",
        "cell_m": cell,
        "columns": columns,
        "rows": count,
        "corners": {name: [round(v, 7) for v in p] for name, p in zip(CORNERS, at)},
        "cut": "each cell from its south-west to its north-east corner",
        "rows_from_the_south": rows,
    }


def place(far, column, row):
    """Latitude and longitude of a node: between the corners, by its share of the way east and north."""
    u, v = column / (far["columns"] - 1), row / (far["rows"] - 1)
    shares = ((1 - u) * (1 - v), u * (1 - v), u * v, (1 - u) * v)
    return tuple(sum(s * far["corners"][c][k] for s, c in zip(shares, CORNERS)) for k in (0, 1))


def main():
    record = sheet(json.loads(Path(sys.argv[1]).read_text(encoding="utf-8")))
    rows = record.pop("rows_from_the_south")
    lines = [f' "{k}": {json.dumps(v)},' for k, v in record.items()]
    lines += [' "rows_from_the_south": [', ",\n".join("  " + json.dumps(r) for r in rows), " ]"]
    Path(sys.argv[2]).write_text("{\n" + "\n".join(lines) + "\n}\n", encoding="utf-8", newline="\n")
    print(f"{record['columns']} x {record['rows']} nodes, {record['cell_m']} m apart")


if __name__ == "__main__":
    main()
