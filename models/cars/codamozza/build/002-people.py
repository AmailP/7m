# La Codamozza: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/codamozza/codamozza.blend --python models/cars/codamozza/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, found with models/check-seating.py. The dials' ends (180 km/h, 7000 rpm) are the drawn dials' own
# figures, assumed. The lever's leans are estimates; first, third and fifth stand ahead, second and fourth back, reverse to the
# far right and back (the pattern: assumed).
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
for n in ("seat_driver", "seat_passenger"):
    if n in bpy.data.objects: bpy.data.objects.remove(bpy.data.objects[n])
place_driver(seat=(.33, .275, .575), feet=((.385, -.419, .317), (.275, -.419, .317)), outfit="suit", lean=1, hands=11)
say_dial("needle_speed", 180); say_dial("needle_revs", 7000)
say_gate([-10, 7, 10, -7, -10, -7, 10, 0, -10, 0, 10, 7])
say_unshadowed("cabin")
say_lamps("tungsten-1985")
# (The starting file's glass is opaque: clear glass, as la Lepre's.)
b = bpy.data.materials["glass"].node_tree.nodes["Principled BSDF"]
b.inputs["Base Color"].default_value = (.21404, .36725, .34239, 1); b.inputs["Alpha"].default_value = .2604
bpy.data.materials["glass"].surface_render_method = "BLENDED"
write(sys.argv[sys.argv.index("--") + 1:])
