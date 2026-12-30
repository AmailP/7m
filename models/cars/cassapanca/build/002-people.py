# La Cassapanca: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/cassapanca/cassapanca.blend --python models/cars/cassapanca/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, found with models/check-seating.py. The dials' ends are the drawn dials' own figures.
# The lever's leans are estimates; first, third and fifth stand ahead, second and fourth back (the pattern: assumed).
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
for n in ("seat_driver", "seat_passenger"):
    if n in bpy.data.objects: bpy.data.objects.remove(bpy.data.objects[n])
place_driver(seat=(.37, .12, .655), feet=((.45, -.70, .33), (.29, -.70, .33)), outfit="suit", lean=6, hands=0)
say_dial("needle_speed", 200); say_dial("needle_revs", 7000)
say_gate([-8, 6, 8, -6, -8, -6, 8, 0, -8, 0, 8, 6])
say_unshadowed("cabin")
apart("mirror_l", "none", (.790, -.490, 1.035)); apart("mirror_r", "none", (-.790, -.490, 1.035))      # they give way: no part of the outline
say_lamps("halogen-1985")
say_springs_hidden("wheel_fl", "wheel_fr")      # struts, inside the wings
_root()["m7_chassis_origin"] = [0.0, 0.0, 0.0]
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
write(sys.argv[sys.argv.index("--") + 1:])
