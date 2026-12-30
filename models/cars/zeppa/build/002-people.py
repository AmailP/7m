# La Zeppa: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/zeppa/zeppa.blend --python models/cars/zeppa/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, found with models/check-seating.py: every check passes. The dials' ends (240 km/h, 8000 rpm) are the drawn dials' own
# figures, assumed. The lever's leans are estimates; first, third and fifth stand ahead, second and fourth back, reverse to the
# far right and back (the pattern: assumed).
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
for n in ("seat_driver", "seat_passenger"):
    if n in bpy.data.objects: bpy.data.objects.remove(bpy.data.objects[n])
place_driver(seat=(.36, .13, .575), feet=((.44, -.67, .334), (.28, -.67, .334)), outfit="suit", lean=3, hands=0)
say_dial("needle_speed", 240); say_dial("needle_revs", 8000)
say_gate([-8, 6, 8, -6, -8, -6, 8, 0, -8, 0, 8, 6])
say_unshadowed("cabin")
apart("mirror_l", "none", (.805, -.585, .985)); apart("mirror_r", "none", (-.805, -.585, .985))      # they give way: no part of the outline
say_lamps("halogen-1985")
say_springs_hidden("wheel_fl", "wheel_fr")      # torsion bars, lengthways under the floor (car.ron): no coil to show
_root()["m7_chassis_origin"] = [0.0, .0195, 0.0]      # the physics' wheel centres at rest against the model's
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
write(sys.argv[sys.argv.index("--") + 1:])
