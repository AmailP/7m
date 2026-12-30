# Il Soffione: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/soffione/soffione.blend --python models/cars/soffione/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, found with models/check-seating.py. The speedometer's end is the parts catalogue's (300 km/h),
# the rev counter's comes from the engine's limiter (6500 rpm and 400 more, rounded up to a thousand). The lever's leans are estimates; first, third and fifth stand ahead, second and fourth
# back, reverse to the left and ahead (the pattern: assumed).
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
place_driver(seat=(.36, .27, .425), feet=((.44, -.57, .289), (.28, -.57, .289)), outfit="suit", lean=11, hands=0)
say_dial("needle_speed", 300); say_dial("needle_revs", 7000)
say_gate([8, -12, 8, -5, -8, -5, 8, 0, -8, 0, 8, 6])
say_unshadowed("cabin")
apart("mirror_l", "none", (.840, -.1075, .8937)); apart("mirror_r", "none", (-.840, -.1075, .8937))      # they give way: no part of the outline
say_lamps("halogen-1985")
say_springs_hidden("wheel_rl", "wheel_rr")      # torsion bars across the car: no coil to show
_root()["m7_chassis_origin"] = [0.0, .016, 0.0]      # the physics' wheel centres at rest against the model's
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
write(sys.argv[sys.argv.index("--") + 1:])
