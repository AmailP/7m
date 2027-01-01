# La Grintosa: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/grintosa/grintosa.blend --python models/cars/grintosa/build/002-people.py -- target/models/grintosa/game.glb target/models/grintosa/people.blend
# The seat, feet and hands are estimates, held to models/check-seating.py. The speedometer's end (240 km/h) is seen on
# photographs; the gate's pattern (first, third and fifth ahead, second, fourth and reverse back, reverse to the far right) is the homologation form's;
# the rev counter's end (7000 rpm) is the rule's for her limiter (models/README.md); the lever's leans are estimates. The lamps' beam: assumed,
# the halogen lamps of the car's years.
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
place_driver(seat=(.32, .130, .520), feet=((.40, -.65, .314), (.24, -.65, .314)), outfit="suit", lean=4, hands=0)
say_dial("needle_speed", 240); say_dial("needle_revs", 7000)
say_gate([-8, 6, 8, -6, -8, -6, 8, 0, -8, 0, 8, 6])
say_unshadowed("cabin")
apart("mirror_l", "none", (.851, -.615, .915)); apart("mirror_r", "none", (-.851, -.615, .915))      # they give way: no part of the outline
say_lamps("halogen-1985")
_root()["m7_chassis_origin"] = [0.0, 0.0, 0.0]      # the wheels are written where the physics has them at rest
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
write(sys.argv[sys.argv.index("--") + 1:])
