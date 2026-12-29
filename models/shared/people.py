# Where the driver sits: markers without a mesh in a finished car, read by the game, which seats the figure of
# assets/models/people/ at them. Read by a car's people script (exec) with the car's .blend open.
#   seat_driver   the hip point, 3 to 12 cm above the cushion's drawn top, turned as the trunk leans;
#                 `m7_outfit` names the figure's outfit
#   foot_l, foot_r  on the floor ahead of the seat
#   hand_l, hand_r  children of the steering wheel, on its rim, so they turn with it: both `hands` degrees up the
#                 rim from its middle (0 for most; below it where negative)
# Axes as the cars': nose to -Y, Z up, metres, +X the car's left.
import bpy, math
from mathutils import Vector as V, Matrix

def place_driver(seat, feet, outfit, lean=5, hands=0):
    """Put the driver's markers into the open car: `seat` the hip point, `feet` the left and the right one,
    `lean` the trunk's lean back in degrees.
    `hands`: how many degrees up the rim from its middle both hands hold (below it when negative)."""
    ob = bpy.data.objects
    root = next(o for o in ob if o.parent is None and o.type == "EMPTY")
    def mark(name, at, parent=None, turn=0, **props):
        e = ob.get(name)
        if e is None: e = ob.new(name, None); root.users_collection[0].objects.link(e)
        e.empty_display_size = .06; e.parent = parent or root; bpy.context.view_layer.update()
        e.matrix_world = Matrix.Translation(V(at)) @ Matrix.Rotation(-math.radians(turn), 4, "X")
        for k, v in props.items(): e[k] = v
    mark("seat_driver", seat, turn=lean, m7_outfit=outfit)
    mark("foot_l", feet[0]); mark("foot_r", feet[1])
    sw = ob["steering_wheel"]; bpy.context.view_layer.update()
    r = .93 * max(abs(v.co.x) for v in sw.data.vertices)                 # the middle of the rim's thickness
    a = math.radians(hands)
    rim = sorted((sw.matrix_world @ V((s * r * math.cos(a), 0, r * math.sin(a))) for s in (1, -1)), key=lambda p: -p.x)      # the car's left first
    mark("hand_l", rim[0], sw); mark("hand_r", rim[1], sw)
    for n in ("seat_driver", "foot_l", "foot_r", "hand_l", "hand_r"):
        print("OUT %-12s %s" % (n, " ".join("%.3f" % c for c in ob[n].matrix_world.translation)))

def write(argv):
    """`OUT.glb`, and `OUT.blend` with the markers in it: to look at, and for a later step that reads it."""
    if len(argv) > 1: bpy.ops.wm.save_as_mainfile(filepath=argv[1], copy=True)
    bpy.ops.export_scene.gltf(filepath=argv[0], export_format="GLB", export_cameras=True, export_extras=True)
