"""La Piera, the city car: the model's own GLB beside the .blend, every part and mark in it. Changes no file but OUT. Runs the check all cars share first.

    blender -b --python-exit-code 1 target/models/piera/piera.blend --python models/cars/piera/build/004-export.py -- target/models/piera/piera.glb
"""
import sys
import bpy

for col in bpy.data.collections:
    col.hide_viewport = False
for o in bpy.data.objects:
    o.hide_viewport = False
    o.hide_set(False)
import os
KNOWN = [        # the cloth roof's folds, open since before the trim: (node, colour, middle in mm)
    ('roof_fabric', 'c_232325', -340, 346, 1287),
    ('roof_fabric', 'c_232325', -340, 374, 1297),
    ('roof_fabric', 'c_232325', -339, 365, 1277),
    ('roof_fabric', 'c_232325', -270, 346, 1303),
    ('roof_fabric', 'c_232325', -270, 374, 1294),
    ('roof_fabric', 'c_232325', -269, 355, 1284),
    ('roof_fabric', 'c_232325', 269, 365, 1284),
    ('roof_fabric', 'c_232325', 270, 346, 1294),
    ('roof_fabric', 'c_232325', 270, 374, 1303),
    ('roof_fabric', 'c_232325', 339, 355, 1277),
    ('roof_fabric', 'c_232325', 340, 346, 1297),
    ('roof_fabric', 'c_232325', 340, 374, 1287),
]
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "shared", "check.py")).read())
check_car(KNOWN)        # stops before anything is written when the car has a gap
bpy.ops.export_scene.gltf(filepath=sys.argv[-1], export_format="GLB", export_cameras=True, export_extras=True)
