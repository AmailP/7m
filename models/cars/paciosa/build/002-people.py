# La Paciosa's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/paciosa/paciosa.blend --python models/cars/paciosa/build/002-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor (models/check-seating.py). Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
# The hip point is 3.4 cm over the cushion's drawn top, so that the hat clears the roof lining by 0.3 cm.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "game.py")).read())
place_driver(seat=(.370, .058, .559), feet=((.460, -.766, .334), (.300, -.766, .334)), outfit="suit", lean=3)
# What the car says to the game (models/shared/game.py). The rev counter's 7000 is the limiter plus 400 rpm, rounded up to a
# thousand; the speedometer's 200 km/h is the drawn dial's own figure. The gate is an H of four with reverse back on the far
# right, its angles by eye. The shaft is the rear half, from the centre bearing to the pinion's nose. The front springs are
# in the struts, inside the wings: not drawn.
say_dial("needle_speed", 200); say_dial("needle_revs", 7000)
say_gate([-9, 14.4, 9, -6, -9, -6, 9, 6, -9, 6])
say_unshadowed("cabin", "cabin_trim")
say_rod("shaft", body=(0, .355, .27), end=(0, -.22, 0), radius=.028)
say_springs_hidden("wheel_fl", "wheel_fr")
# What gives way, or only lies on the body, is a node of its own and does not count where the car touches things.
# (The mirror is its head and its stalk.)
apart("mirror_l", "none", (.905, -.667, .909), (.830, -.665, .873))
apart("plate_front", "none", (0, -2.097, .420)); apart("plate_rear", "none", (0, 2.142, .700))
# Halogen headlamps, assumed for the dearest engine of the range (both kinds of lamp are sold for such saloons):
# the 1980s' measured beam, of lamps some years younger than hers.
say_lamps("halogen-1985")
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "frame.py")).read())
# (4.34 m long, 0.77 m of it ahead of the front axle: the middle is 2.45 cm further back than the starting file's.)
move_frame(.0245)
write(sys.argv[sys.argv.index("--") + 1:])
