# La Lepre: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/lepre/lepre.blend --python models/cars/lepre/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, found with models/check-seating.py: every check passes. The dials' ends (180 km/h, 8000 rpm) are the drawn dials' own
# figures, assumed. The lever's leans are estimates; first and third stand ahead, second and fourth back,
# reverse to the far right and back (the pattern: assumed).
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
for n in ("seat_driver", "seat_passenger"):
    if n in bpy.data.objects: bpy.data.objects.remove(bpy.data.objects[n])
place_driver(seat=(.33, .02, .540), feet=((.41, -.79, .314), (.25, -.79, .314)), outfit="suit", lean=3, hands=-10)
say_dial("needle_speed", 180); say_dial("needle_revs", 8000)
say_gate([-10, 12, 10, -6, -10, -6, 10, 6, -10, 6])
say_unshadowed("cabin")
say_lamps("tungsten-1985")          # the round lamps' beam: assumed, the one tungsten beam there is
# The model stands on its wheels under the body's middle, 0.094 m behind the middle of the wheelbase; 0.018 m up: the physics' wheel
# centres at rest against the model's.
_root()["m7_chassis_origin"] = [0.0, .018, .094]
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
write(sys.argv[sys.argv.index("--") + 1:])
