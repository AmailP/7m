"""Survey checks without the Province's raw tiles. Run with python3 -IB and NumPy."""

import io
import json
import math
from pathlib import Path
import re
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
CASTLE = Path(__file__).resolve().parents[1]


class SurveyTests(unittest.TestCase):
    def test_inverse_at_the_keep(self):
        from lidar import latlon_of_utm32

        lat, lon = latlon_of_utm32(646394.1, 5087086.1)
        self.assertEqual((round(lat, 6), round(lon, 6)), (45.921747, 10.887958))

    def test_tree_row_has_latitude_longitude_height_kind(self):
        from trees import write_trees

        out = io.StringIO()
        write_trees(out, [(646394.1, 5087086.1, 231.3, 12.34, 0.8, "cypress")])
        rows = [line for line in out.getvalue().splitlines() if not line.startswith("#")]
        self.assertEqual(rows, ["lat\tlon\theight\tkind", "45.921747\t10.887958\t12.3\tcypress"])

    def test_cliff_bridges_a_short_step_and_keeps_real_endpoints(self):
        from cliff import steep_band

        self.assertEqual(steep_band([90, 90, 92, 95, 95.1, 95.2, 95.3, 95.4, 99, 102, 102]), (1, 9))

    def test_cliff_does_not_bridge_two_faces_across_a_wide_flat(self):
        from cliff import steep_band

        self.assertEqual(steep_band([100, 103, 106, 109, 112] + [112] * 8 + [115, 118, 121, 127]), (12, 16))

    def test_cliff_rejects_small_steps_gentle_slopes_and_nodata(self):
        from cliff import steep_band

        for profile in ([100, 100, 120, 120, 120], [100, 101, 102, 103, 104, 105],
                        [100, float("nan"), 106, 109, 112]):
            with self.subTest(profile=profile):
                self.assertIsNone(steep_band(profile))

    def test_cliff_station_has_its_crest_and_its_toe_in_their_own_places(self):
        import numpy as np
        from cliff import faces

        # Low ground in the south; from the cell at N 50.25 to the one at N 52.25 it climbs 20 m.
        ground = np.full((1000, 1000), 120.0)
        ground[:101] = 100.0
        ground[101:104] = [[105.0], [110.0], [115.0]]
        traces = list(faces(ground))
        self.assertEqual([len(t) for t in traces], [25])
        self.assertEqual(traces[0][0], ((646404.25, 5087052.25, 120.0), (646404.25, 5087050.25, 100.0)))

    def test_cliff_line_breaks_where_a_profile_has_no_face(self):
        import numpy as np
        from cliff import faces

        ground = np.full((1000, 1000), 120.0)
        ground[:101] = 100.0
        ground[101:104] = [[105.0], [110.0], [115.0]]
        ground[:, 840] = 120.0  # the ninth profile, E 646420.25
        self.assertEqual([len(t) for t in faces(ground)], [8, 16])

    def test_cliff_toe_is_followed_down_past_where_a_crest_may_be(self):
        import numpy as np
        from cliff import faces

        # 40 m of climb at 2 in 1, from the cell at N 30.25 to the one at N 50.25.
        ground = np.full((1000, 1000), 140.0)
        ground[:61] = 100.0
        ground[61:101] = np.arange(101.0, 141.0)[:, None]
        crest, toe = next(iter(faces(ground)))[0]
        self.assertEqual((crest[1], toe[1], toe[2]), (5087050.25, 5087030.25, 100.0))

    def test_cliff_keeps_to_the_upper_tier_over_a_ledge(self):
        import numpy as np
        from cliff import faces

        # A lower tier of 40 m that ends at N 38.25, a ledge of 6 m, an upper one of 20 m.
        ground = np.full((1000, 1000), 160.0)
        ground[:67] = 100.0
        ground[67:77] = np.arange(104.0, 144.0, 4.0)[:, None]
        ground[77:89] = 140.0
        ground[89:93] = [[145.0], [150.0], [155.0], [160.0]]
        crest, toe = next(iter(faces(ground)))[0]
        self.assertEqual((crest[1:], toe[1:]), ((5087046.25, 160.0), (5087044.25, 140.0)))

    def test_cliff_rows_say_their_trace_and_both_places(self):
        from cliff import write_faces

        keep, palace = (646394.1, 5087086.1), (646435.2, 5087079.3)
        out = io.StringIO()
        write_faces(out, [[((*keep, 231.32), (*palace, 100.04))], [((*palace, 242.48), (*keep, 90.0))]])
        rows = [line for line in out.getvalue().splitlines() if not line.startswith("#")]
        self.assertEqual(rows, [
            "trace\tcrest_lat\tcrest_lon\ttop\ttoe_lat\ttoe_lon\tfoot",
            "1\t45.921747\t10.887958\t231.3\t45.921677\t10.888486\t100.0",
            "2\t45.921677\t10.888486\t242.5\t45.921747\t10.887958\t90.0",
        ])

    def test_far_sheet_is_the_rocks_and_its_nodes_are_found_between_its_corners(self):
        from far import place, sheet
        from lidar import latlon_of_utm32

        rock = json.loads((CASTLE / "rock.json").read_text())
        far = sheet(rock)
        self.assertEqual((far["columns"], far["rows"]), (32, 58))
        self.assertEqual(far["rows_from_the_south"], rock["rows_from_the_south"])
        for i, j in ((0, 0), (31, 0), (31, 57), (0, 57), (13, 41)):
            with self.subTest(node=(i, j)):
                got, want = place(far, i, j), latlon_of_utm32(646330 + 5 * i, 5087035 + 5 * j)
                off = math.hypot((got[0] - want[0]) * 111_200, (got[1] - want[1]) * 77_400)  # metres a degree here
                self.assertLessEqual(off, 0.02)

    def test_the_drafts_places_are_the_parts_feet(self):
        from lidar import latlon_of_utm32

        text = (CASTLE / "place" / "arco-castle.ron").read_text()
        number = r"(-?[0-9.]+)"
        found = re.findall(rf'node: "(\w+)", at: \({number}, {number}\)', text)
        feet = {"keep": (646394.1, 5087086.1), "summit_tower": (646451.0, 5087186.2), "ring_wall": (646447.5, 5087189.0),
                "long_wall": (646393.9, 5087126.25), "palace": (646435.2, 5087079.3)}
        want = [(part, *(f"{v:.6f}" for v in latlon_of_utm32(*foot))) for part, foot in feet.items()]
        self.assertEqual(found, want)

    def test_the_drafts_ground_is_the_far_sheets_box(self):
        from far import CORNERS

        far = json.loads((CASTLE / "place" / "arco-castle.far.json").read_text())
        ground = (CASTLE / "place" / "arco-castle.ron").read_text().split("ground: [")[1].split("faces: [")[0]
        outline = [(float(a), float(b)) for a, b in re.findall(r"\(([0-9.]+), ([0-9.]+)\)", ground)]
        self.assertEqual(len(outline), len(CORNERS))
        for got, name in zip(outline, CORNERS):
            for a, b in zip(got, far["corners"][name]):
                self.assertAlmostEqual(a, b, delta=1e-6, msg=name)  # (its last digit)


if __name__ == "__main__":
    unittest.main()
