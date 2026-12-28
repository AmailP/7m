"""Survey checks without the Province's raw tiles. Run with python3 -IB and NumPy."""

import io
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))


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


if __name__ == "__main__":
    unittest.main()
