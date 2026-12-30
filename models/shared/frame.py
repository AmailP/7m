# The frame of a car's file: the ground under the middle of the vehicle, bumper to bumper, where the game stands it when it is
# parked. A car whose length has changed since its starting file has it moved here, last of all, with everything in it; the car
# stands on its physics as before (m7_chassis_origin goes along). Read by a car's script (exec) after game.py.
# Axes as the cars': nose to -Y.
import bpy
from mathutils import Matrix

# A mesh drawn in the car's own axes moves by its points, so a child of such a mesh would stay behind: no car has one.
def move_frame(back):
    """The frame `back` metres towards the tail: the car lies that much further ahead in it."""
    root = next(o for o in bpy.data.objects if o.parent is None and o.type == "EMPTY"); moved = set()
    for o in root.children:
        if o.type == "MESH" and o.location.length < 1e-6:          # drawn in the car's own axes: its points move, it stays
            if o.data.name not in moved: o.data.transform(Matrix.Translation((0, -back, 0))); moved.add(o.data.name)
        else: o.location.y -= back
    x, y, z = root["m7_chassis_origin"]; root["m7_chassis_origin"] = [x, y, z + back]        # in the file's axes: Z to the nose
    bpy.context.view_layer.update()
