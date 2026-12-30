# La Briciola: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/briciola/briciola.blend --python models/cars/briciola/build/002-people.py -- OUT.glb OUT.blend
# ESTIMATES: the seat, feet and hands (found with models/check-seating.py), the dial's end (200 km/h, the drawn dial's own), the lever's
# leans and its pattern (first and third ahead, second and fourth back, reverse to the far right and back), the beam (the nearest there is).
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
place_driver(seat=(.290, .174, .494), feet=((.300, -.665, .309), (.200, -.665, .309)), outfit="suit", lean=3, hands=0)
say_dial("needle_speed", 200)
say_gate([-9, 12, 9, -6, -9, -6, 9, 5, -9, 5])
say_unshadowed("cabin")
say_springs_hidden("wheel_fl", "wheel_fr")      # rubber cones inside the body (car.ron); drawn as rods they stand out of the wings
apart("plate_front", "none", (0, -1.450, 0.238)); bpy.data.objects["mirror_l"]["m7_contact"] = "none"      # they give way: no part of the outline
say_lamps("tungsten-1960")
# The model stands on its wheels under the body's middle, 0.016 m behind the middle of the wheelbase.
_root()["m7_chassis_origin"] = [0.0, 0.0, .016]
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
write(sys.argv[sys.argv.index("--") + 1:])
