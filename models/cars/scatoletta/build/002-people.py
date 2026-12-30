# La Scatoletta: the driver's place, the dead axle and its leaves, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/scatoletta/scatoletta.blend --python models/cars/scatoletta/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, found with models/check-seating.py. The speedometer's 160 km/h is the drawn dial's own figure,
# assumed. The gate is the homologation form's pattern (first and third ahead, second and fourth back, reverse to the far right
# and back); the leans are estimates. The leaves stand 0.46 m from the middle (the form's photograph, within 0.03); their eyes'
# heights and all thicknesses are by eye.
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
for n in ("seat_driver", "seat_passenger"):
    if n in bpy.data.objects: bpy.data.objects.remove(bpy.data.objects[n])
place_driver(seat=(.33, .293, .592), feet=((.393, -.397, .347), (.267, -.397, .347)), outfit="suit", lean=0, hands=31)
say_dial("needle_speed", 160)
say_gate([-10, 12, 10, -6, -10, -6, 10, 6, -10, 6])
say_unshadowed("cabin")
say_lamps("tungsten-1985")
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
# (The starting file's glass is opaque: clear glass, as la Lepre's.)
b = bpy.data.materials["glass"].node_tree.nodes["Principled BSDF"]
b.inputs["Base Color"].default_value = (.21404, .36725, .34239, 1); b.inputs["Alpha"].default_value = .2604
bpy.data.materials["glass"].surface_render_method = "BLENDED"
# the door mirrors, which give way: no part of what she touches things with
for side, x in (("l", .700), ("r", -.700)): apart("mirror_" + side, "none", (x, -.54, 0.989))
# the dead axle, a plain tube between the wheels, and its leaves as rods
bpy.ops.mesh.primitive_cylinder_add(vertices=8, radius=.03, depth=1.10, rotation=(0, 1.5707963, 0))
o = bpy.context.object; bpy.ops.object.transform_apply(rotation=True); o.name = o.data.name = "axle_rear"
o.data.materials.append(bpy.data.materials["dark"]); o.parent = _root(); o.location = (0, 1.0851, .2769)      # midway between the rear wheels
for side, x in (("l", .46), ("r", -.46)):
    say_rod("leaf_front_" + side, body=(x, .58, .31), end=(x, 0, .045), radius=.018)
    say_rod("leaf_rear_" + side, body=(x, 1.56, .33), end=(x, 0, .045), radius=.018)
write(sys.argv[sys.argv.index("--") + 1:])
