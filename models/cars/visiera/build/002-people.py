# La Visiera: the driver's place, what the car says to the game, and the file.
# Run:  blender -b --python-exit-code 1 target/models/visiera/visiera.blend --python models/cars/visiera/build/002-people.py -- OUT.glb OUT.blend
# The seat, feet and hands are estimates, found with models/check-seating.py. The dials' ends (250 km/h, 9000 rpm) are the drawn
# dials' own, seen on photographs. The lever's leans are estimates; first to the left and back, second and fourth ahead, third and
# fifth back, reverse to the left and ahead (the pattern: assumed).
import bpy, sys, os
for f in ("people.py", "game.py"):
    exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", f)).read())
place_driver(seat=(.34, .14, .330), feet=((.40, -.66, .255), (.24, -.66, .255)), outfit="racer", lean=27, hands=0)
say_dial("needle_speed", 250); say_dial("needle_revs", 9000)
say_gate([8, -7, -8, -7, 8, 0, -8, 0, 8, 7, -8, 7])
say_unshadowed("cabin")
apart("mirror_l", "none", (.735, -.324, .882), (.702, -.327, .796)); apart("mirror_r", "none", (-.735, -.324, .882), (-.702, -.327, .796))      # they give way: no part of the outline
apart("tailpipe", "none", (0, 1.560, .268), (.300, 1.650, .262), (-.300, 1.650, .262))      # hangs under the tail, inside its outline
say_lamps("halogen-1985")
# Her headlamps lie under lids that stay shut here. The beam leaves from the top edge of the clear front lamps, as near as a lamp's
# glass lets it be to where the raised headlamps would stand.
bpy.data.objects["light_head"].location.z = .420
say_springs_hidden("wheel_fl", "wheel_fr", "wheel_rl", "wheel_rr")      # behind the wheels, under the covers: no coil shows
_root()["m7_chassis_origin"] = [0.0, 0.0, 0.0]        # the design note's frame: the physics' origin on the ground, mid-wheelbase
# (One roughness for all the materials of a wheel: they are one node.)
for m in {sl.material for o in bpy.data.objects if o.name.startswith("wheel_") for sl in o.material_slots}:
    m.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = .5
write(sys.argv[sys.argv.index("--") + 1:])
