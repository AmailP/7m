# Il Camoscio's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/camoscio/camoscio.blend --python models/cars/camoscio/build/003-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor (models/check-seating.py). Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
# The hands hold 22 degrees up the rim, so that both dials read clear from the seat. At the full 35 degrees the hands go with the
# wheel the upper arm is 0.7 cm inside the figure's jacket and a forearm grazes the thigh (0.1 cm): accepted.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "game.py")).read())
place_driver(seat=(.330, .287, .622), feet=((.395, -.410, .351), (.265, -.410, .351)), outfit="suit", lean=3, hands=22)
# What the car says to the game (models/shared/game.py). The speedometer's 160 km/h is the drawn dial's own figure. The leaf
# springs in two halves each, from the eye and the shackle to the seat on the axle, and the shaft from the gearbox to the
# differential's nose: places and thicknesses by eye, from the drawn axle and floor.
say_dial("needle_speed", 160)
for side, x in (("l", .50), ("r", -.50)):
    say_rod("leaf_front_" + side, body=(x, .575, .31), end=(x, 0, .045), radius=.018)
    say_rod("leaf_rear_" + side, body=(x, 1.595, .33), end=(x, 0, .045), radius=.018)
say_rod("shaft", body=(.06, -.80, .30), end=(.09, -.10, 0), radius=.022)
# What gives way, or only lies on the body, is a node of its own and does not count where the car touches things.
apart("mirror_l", "none", (.723, -.580, .995)); apart("mirror_r", "none", (-.723, -.580, .995))
apart("plate_front", "none", (0, -1.637, .400)); apart("plate_rear", "none", (0, 1.717, .617))
apart("mudflap_fl", "none", (.540, -.702, .215)); apart("mudflap_fr", "none", (-.540, -.702, .215))
apart("mudflap_rl", "none", (.610, 1.468, .320)); apart("mudflap_rr", "none", (-.610, 1.468, .320))
# A tungsten bulb of two filaments, 45/40 W, as an owners' forum's list of bulbs for such cars says (weak): the
# 1980s' derived beam.
say_lamps("tungsten-1985")
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "frame.py")).read())
# (3.39 m long, 0.585 m of it ahead of the front axle: the middle is 3.5 cm further back than the starting file's.)
move_frame(.035)
write(sys.argv[sys.argv.index("--") + 1:])
