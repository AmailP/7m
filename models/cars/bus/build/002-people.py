# Il Bus's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/bus/bus.blend --python models/cars/bus/build/002-people.py -- OUT.glb OUT.blend   (OUT.blend is for looking: models/build.sh --open)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor (models/check-seating.py). Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
# The hands hold the flat wheel 38 degrees below the rim's middle. Near 35 degrees of wheel the upper arm is up to 1 cm in the
# figure's jacket: accepted. Both feet are right of the column: the cabin's front wheel housing is a plain box 6.5 cm from the
# column's line. With the housing narrowed or chamfered the left foot goes left of the column.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "game.py")).read())
place_driver(seat=(.400, -.998, .945), feet=((.282, -1.630, .663), (.165, -1.791, .665)), outfit="suit", lean=3, hands=-38)
# What the car says to the game (models/shared/game.py). The speedometer's 120 km/h is the drawn dial's own figure; the gate
# is an H of four with reverse back on the far left, its angles by eye.
say_dial("needle_speed", 120)
say_gate([-7, -10.8, 7, -4.5, -7, -4.5, 7, 4.5, -7, 4.5])
say_unshadowed("cabin", "cabin_trim")
# What gives way, or only lies on the body, is a node of its own and does not count where the car touches things.
# (Each mirror is its head and its arm.)
apart("mirror_l", "none", (.990, -1.612, 1.430), (.911, -1.563, 1.343)); apart("mirror_r", "none", (-.990, -1.612, 1.430), (-.911, -1.563, 1.343))
apart("plate_front", "none", (0, -2.130, .400)); apart("plate_rear", "none", (0, 2.018, .700))
# The headlamps are the 1960s', with a tungsten bulb (assumed): a derived beam, as its file says.
say_lamps("tungsten-1960")
write(sys.argv[sys.argv.index("--") + 1:])
