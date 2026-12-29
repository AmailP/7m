"""La Piera: the GLB the game reads, from the one model. Changes no file but OUT.

    blender -b --python-exit-code 1 target/models/piera/roof.blend --python models/cars/piera/build/005-game-export.py -- OUT.glb [part ...]

The game does not know the variant parts (`m7_variant`). This leaves the car one of them:

  body         body + the named ones of nose_bar, nose_guard, slot_band, roof_steel, roof_rack (without names: nose_bar and
               slot_band, the red car as it was)
  cabin        cabin + roof_open_lining, the lining with the opening in it, so the cloth shows from the seat; under a steel
               roof roof_headlining, the whole one

and leaves out the others and `roof_folded`, the folds of the poster. The parts of the cloth roof (step 007) go as they are.
"""
import sys
import bpy

args = sys.argv[sys.argv.index("--") + 1 :]
out, wear = args[0], set(args[1:] or ["nose_bar", "slot_band"])
obj = bpy.data.objects
for col in bpy.data.collections:
    col.hide_viewport = False
for o in obj:
    o.hide_viewport = False
    o.hide_set(False)


def join(target, parts):
    bpy.ops.object.select_all(action="DESELECT")
    for p in parts:
        p.select_set(True)
    target.select_set(True)
    bpy.context.view_layer.objects.active = target
    bpy.ops.object.join()


lining, other = ("roof_headlining", "roof_open_lining") if "roof_steel" in wear else ("roof_open_lining", "roof_headlining")
for name in {"nose_bar", "nose_guard", "slot_band", "roof_steel", "roof_rack", "roof_folded", other} - wear:
    bpy.data.objects.remove(obj[name])
join(obj["body"], [obj[n] for n in sorted(wear)])
join(obj["cabin"], [obj[lining]])
for o in obj:
    if "m7_variant" in o:
        del o["m7_variant"]
# (Whole shape keys: the game reads no sparse ones.)
bpy.ops.export_scene.gltf(filepath=out, export_format="GLB", export_cameras=True, export_extras=True, export_morph=True,
                          export_morph_normal=True, export_try_sparse_sk=False)
