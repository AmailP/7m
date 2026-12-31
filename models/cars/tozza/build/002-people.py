# La Tozza: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/tozza/tozza.blend --python models/cars/tozza/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, found with models/check-seating.py. The dials' ends (240 km/h, 7000 rpm) are the drawn dials' own
# figures: the rev counter's read off a cabin photograph, the speedometer's assumed. The lever's leans are estimates;
# its pattern is the homologation form's: reverse far left and back, first and third ahead, second and fourth back, fifth far right ahead.
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
place_driver(seat=(.30, .15, .430), feet=((.37, -.672, .284), (.23, -.672, .284)), outfit="racer", lean=5, hands=-18)
say_dial("needle_speed", 240); say_dial("needle_revs", 7000)
say_gate([-8, -12, 8, -4, -8, -4, 8, 4, -8, 4, 8, 12])
say_unshadowed("cabin")
# her front springs are torsion bars, out of sight; the physics stands them in as coils. Behind, it stands the coil and the damper on the lower
# joint, higher than they are (car.ron): drawn there, they stand in the side windows
say_springs_hidden("wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr")
apart("mirror_l", "none", (.734, -.390, .905)); apart("mirror_r", "none", (-.734, -.390, .905))      # they give way: no part of the outline
say_lamps("halogen-1985")
_root()["m7_chassis_origin"] = [0.0, 0.0, 0.0]
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
write(sys.argv[sys.argv.index("--") + 1:])
