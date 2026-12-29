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
# What gives way, or only lies on the body, is a node of its own and does not count where the car touches things.
# (The mirror is its head and its stalk. The bright blade under the nose is the front bumper: it stays in the body.)
apart("mirror_l", "none", (.655, -.500, .925), (.615, -.500, .887))
apart("plate_rear", "none", (0, 1.403, .519))
# The headlamps are the 1960s', with a tungsten bulb (assumed): a derived beam, as its file says.
# Her glass is 0.59 of la Berta's by area, measured in the two models, and a smaller mirror gathers less of the same bulb's light;
# that the light goes with the area is assumed.
say_lamps("tungsten-1960", strength=.59)
# Her dynamo and a tired battery (our choice). From a workshop manual of such cars: the charge lamp goes out at 1100 rpm of
# the engine, at 12.6 V; the regulators hold 14.2 V and 16 A. From a wiring diagram of them: one coil fires both cylinders, and the lamps share
# its way from the battery to the ignition switch. Her cut-out relay is left out (our choice): the dynamo is joined to the
# battery at every speed, and takes current from it where it makes less than the battery holds.
# From the parts catalogue: bore 67.4 mm, stroke 70 mm, compression 7.1 (swept, stroke, squeeze). ESTIMATES, all the others: dies (400
# to 700 rpm), inner, field (.05 to .15 s), load (two 40 W bulbs 6.7 A, small lamps 2.5), the battery (half charged, old; ohms
# .04, a good one .015), rod, piston (.25 to .45 kg), belt (dynamo and fan, .010 to .016), and for the beat:
#   shared .20 ohm, very worn contacts: our choice for an old car (sound wires .03 to .055 by their length and likely
#     section; worn contacts from .10)
#   coil 3.2 ohm (2.6 to 4), 7 mH (hardly matters), points closed .43 of the time (.40 to .50)
#   uneven .15 (.10 for a smooth engine, .30 for one that stumbles)
#   look 10, SET BY EYE, derived from nothing (our choice, of two tried side by side on 28 December 2026). The calculated
#     size is 1: at 900 rpm out of gear, low beam, night, it moves the lit road by 1.0 of the screen's 255 steps, a lit wall by 1.5
#     and the tail lamps' glass by 4.6; ten times as much by 7.7, 12 and 43.
# A good battery would be rest=12.6, ohms=.015, sag=.25, lift=1.6.
say_supply(starts=1100, reaches=12.6, dies=550, inner=.20, field=.07, amps=16, volts=14.2, load=9.3,
           rest=12.3, ohms=.04, sag=.5, lift=1.2, shared=.20, wire=.4, coil=3.2, henry=.007, dwell=.43, uneven=.15, kelvin=2856,
           crank=dict(swept=.24975, squeeze=7.1, stroke=.070, rod=.12, piston=.35, belt=.013, look=10))
write(sys.argv[sys.argv.index("--") + 1:])
