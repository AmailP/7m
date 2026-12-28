# La Piera's driver: where the figure sits, as markers in the car's file (models/shared/people.py).
# Run:  blender -b --python-exit-code 1 target/models/piera/piera.blend --python models/cars/piera/build/006-people.py -- OUT.glb OUT.blend   (the game's export reads OUT.blend)
# Seat, feet and hands found on 25 December 2026 by seating the figure's own shape in the built car by the game's rule: legs clear
# of the steering wheel and the body, arms reaching over the 35 degrees the hands go with the wheel, soles 4 to 5 mm over the
# floor. Estimate, flagged: nothing but that geometry sets where along the floor the feet stand.
import bpy, sys, os
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "people.py")).read())
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "game.py")).read())
place_driver(seat=(.290, .154, .526), feet=((.314, -.625, .274), (.209, -.625, .273)), outfit="suit", lean=3)
# What the car says to the game (models/shared/game.py). The speedometer's 120 km/h is the drawn dial's own figure; the gate
# is an H of four with reverse back on the far left, its angles by eye. The glass is a quarter opaque, and 0.12 where the
# body is seen through, by eye.
say_dial("needle_speed", 120)
say_gate([-9, -14, 9, -7, -9, -7, 9, 7, -9, 7])
say_unshadowed("cabin", "cabin_trim")
say_see_through(.12)
# The headlamps are the 1960s', with a tungsten bulb (assumed): a derived beam, as its file says.
say_lamps("tungsten-1960")
write(sys.argv[sys.argv.index("--") + 1:])
