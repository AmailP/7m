# La Gipippa: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/gipippa/gipippa.blend --python models/cars/gipippa/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, checked with models/check-seating.py: every
# check passes but one, an upper arm 0.1 cm inside the figure's jacket with the wheel at 35 degrees. The speedometer's 160 km/h is the drawn dial's own
# figure, assumed. The levers' leans are estimates; the gate's order is the gearbox's: first, third and fifth ahead, second, fourth
# and reverse back. The leaves: the fixed eyes 1246 mm apart along the car and 0.26 m up (frame chart; how high the frame stands
# is an estimate), the rails' width from the same chart, the shackles' ends and all thicknesses by eye.
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
place_driver(seat=(.370, .470, .835), feet=((.450, -.235, .612), (.290, -.235, .612)), outfit="suit", lean=10, hands=0)
say_dial("needle_speed", 160)
say_gate([-10, 10, 10, -6, -10, -6, 10, 0, -10, 0, 10, 10])
# (The manual's row, a straight line: four-wheel low, neutral, two-wheel high, four-wheel high; low to the nose is assumed, 7 degrees a step too.)
say_transfer_gate([-3.5, 0, -10.5, 0, 10.5, 0])
for side, s in (("l", 1), ("r", -1)):
    say_rod("leaf_front_" + side, body=(s * .353, -.623, .285), end=(s * .353, 0, -.055), radius=.022, to="axle_front")
    say_rod("leaf_front_ahead_" + side, body=(s * .353, -1.690, .360), end=(s * .353, 0, -.055), radius=.022, to="axle_front")
    say_rod("leaf_rear_" + side, body=(s * .457, .623, .285), end=(s * .457, 0, -.055), radius=.022)
    say_rod("leaf_rear_behind_" + side, body=(s * .457, 1.690, .330), end=(s * .457, 0, -.055), radius=.022)
say_rod("shaft_front", body=(-.085, -.300, .400), end=(-.085, .200, .010), radius=.028, to="axle_front")
say_rod("shaft_rear", body=(0, .380, .400), end=(-.085, -.200, .010), radius=.028)
# What gives way, or only lies on the body, is a node of its own and does not count where the car touches things.
# (Each mirror is its head, its glass and its arm.)
for side, s in (("l", 1), ("r", -1)):
    apart("mirror_" + side, "none", (s * .890, -.200, 1.330), (s * .890, -.182, 1.330), (s * .795, -.193, 1.205))
apart("plate_front", "none", (0, -1.768, .535)); apart("plate_rear", "none", (.600, 1.825, .635))
# One round sealed unit a side with a low and a high element (service manual); the tungsten beam of the time is a European
# one (assumed: no beam of such a unit in assets/beams). At the tail she has red glass alone, which signals too.
say_lamps("tungsten-1985")
write(sys.argv[sys.argv.index("--") + 1:])
