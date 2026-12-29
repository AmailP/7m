# La Peperina's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/peperina/peperina.blend --python models/cars/peperina/build/002-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor. Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "game.py")).read())
place_driver(seat=(.360, .330, .540), feet=((.440, -.440, .303), (.280, -.440, .303)), outfit="racer", lean=5)
# What the car says to the game (models/shared/game.py). The rev counter's 8000 is the limiter plus 400 rpm, rounded up to a
# thousand; the speedometer's 240 km/h is the drawn dial's own figure. The gate is an H of five with reverse back on the
# right, its angles by eye.
say_dial("needle_revs", 8000); say_dial("needle_speed", 240)
say_gate([-8, 6, 8, -6, -8, -6, 8, 0, -8, 0, 8, 6])
say_unshadowed("cabin", "cabin_trim")
# The shift lamps light one after another, first to last, over the last 1000 rpm before the shift point, each this far below the
# engine's limiter [rpm]. The last comes on 400 rpm below it, where the self-test's driver changes up (6800 of the cup engine's
# 7200). The 1000 rpm they are spread over is an assumption.
for k, below in enumerate((1400, 1150, 900, 650, 400), 1):
    bpy.data.objects["shift_lamp_%d" % k]["m7_lit_below_limiter"] = float(below)
# What gives way, or only lies on the body, is a node of its own and does not count where the car touches things.
# (She has no number plates; the white panels on her doors are part of the sides.)
apart("mirror_l", "none", (.800, -.660, .930)); apart("mirror_r", "none", (-.800, -.660, .930))
# Her lamps are of about 2000, as the measured beam's are.
say_lamps("halogen-2000")
write(sys.argv[sys.argv.index("--") + 1:])
