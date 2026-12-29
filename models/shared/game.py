# What a finished car says to the game beside its shapes: custom properties of its nodes and of its glass, and the places
# its rods are tied to (models/README.md, "What a car says to the game"). Read by a car's script (exec) with the car's
# .blend open, before the file is written; `apart` gives a piece of the body a node of its own. The game refuses a needle without its scale and a lever without its gate.
# Axes as the cars': nose to -Y, Z up, metres, +X the car's left. The names are those of crates/m7-app/src/model_extras.rs.
import bpy
from math import pi
from mathutils import Vector as V, Matrix

def say_dial(needle, top, bottom=0, sweep=(-135, 135)):
    """The scale the needle turns on: from `bottom` to `top` (km/h or rpm), and the angles it has there, in degrees
    clockwise from straight up as the driver sees it."""
    o = bpy.data.objects[needle]
    o["m7_dial_values"] = [float(bottom), float(top)]
    o["m7_dial_deg"] = [float(a) for a in sweep]

def say_gate(degrees):
    """The lever's lean towards the nose and to the car's right in each place, in degrees: reverse, then each gear."""
    bpy.data.objects["gear_lever"]["m7_gate_deg"] = [float(a) for a in degrees]

def say_transfer_gate(degrees):
    """The 4x4 lever's lean towards the nose and to the car's right in each place, in degrees: two-wheel drive, four-wheel
    drive, and its low range if there is one."""
    bpy.data.objects["transfer_lever"]["m7_gate_deg"] = [float(a) for a in degrees]

def say_unshadowed(*cabins):
    """These cabin nodes, and all that moves or sits in the cabin, are lit as if the roof cast no shadow into it."""
    for name in cabins: bpy.data.objects[name]["m7_unshadowed"] = True

def say_see_through(opacity):
    """The glass' opacity where the body is drawn see-through, if it is not the game's share of the glass' own."""
    for m in bpy.data.materials:
        if m.name == "glass": m["m7_see_through"] = float(opacity)

def _root():
    return next(o for o in bpy.data.objects if o.parent is None and o.type == "EMPTY")

# --- The lamps: a place without faces at each kind's glass, on the car's left (the game sets the right one opposite), which points
# where the lamp points: along its own -Y, as the car does. Its custom properties are its light (crates/m7-app/src/lamp_file.rs);
# what is left out is the game's (assets/lamps.json, "car").
def _glass(material, ahead):
    """The middle of the body's largest piece in `material` on the car's left, at the nose or at the tail: its outermost face."""
    best = None
    for o in bpy.data.objects:
        if o.type != "MESH" or o.name != "body": continue
        slots = {i for i, m in enumerate(o.data.materials) if m and m.name.split(".")[0] == material}
        key = [tuple(round(c, 5) for c in o.matrix_world @ v.co) for v in o.data.vertices]
        up = {}
        def top(a):
            while up.setdefault(a, a) != a: a = up[a]
            return a
        faces = [[key[v] for v in f.vertices] for f in o.data.polygons if f.material_index in slots]
        for f in faces:
            for v in f[1:]: up[top(v)] = top(f[0])
        pieces = {}
        for f in faces: pieces.setdefault(top(f[0]), []).extend(f)
        for p in pieces.values():
            lo, hi = [min(v[i] for v in p) for i in range(3)], [max(v[i] for v in p) for i in range(3)]
            mid = [(a + b) / 2 for a, b in zip(lo, hi)]
            if mid[0] <= 0 or (mid[1] < 0) != ahead: continue
            size = (hi[0] - lo[0]) * (hi[2] - lo[2])
            if best is None or size > best[0]: best = (size, V((mid[0], lo[1] if ahead else hi[1], mid[2])))
    if best is None and material == "amber" and not ahead:
        print("no glass in `amber` at the tail: the red lamps are the turn signals too"); return _glass("red", ahead)
    if best is None: raise SystemExit("no glass in `%s` at the %s, on the left" % (material, "nose" if ahead else "tail"))
    return best[1]

def say_light(name, material, ahead, **light):
    """A lamp's place at its glass, pointing ahead or back, and what it says: low, high, tail, stop, turn, flash."""
    root = _root(); e = bpy.data.objects.get(name)
    if e is None: e = bpy.data.objects.new(name, None); root.users_collection[0].objects.link(e)
    e.empty_display_size = .06; e.parent = root; bpy.context.view_layer.update()
    e.matrix_world = Matrix.Translation(_glass(material, ahead)) @ Matrix.Rotation(0 if ahead else pi, 4, "Z")
    for k, v in light.items(): e["m7_" + k] = v

def say_lamps(beam=None, strength=1.0, tail=4.0, stop=60.0, front=175.0, rear=50.0, per_minute=90.0):
    """All of a car's lamps. `beam`: the headlamps' beam, a file of assets/beams/, and how many times stronger than it they are;
    without it, the game's. The others [cd], a lamp: UN Regulations 7 (of 1967: tail lamps 2 to 12, stop lamps 40 to 100; here
    inside them: estimate) and 6 (turn signals 175 to 700 at the front, 50 to 200 at the back; here the least). The flashes: the middle
    of the rules' 60 to 120 a minute (estimate)."""
    head = dict(beam=beam, strength=float(strength)) if beam else None
    say_light("light_head", "lamp", True, **(dict(low=head, high=head) if head else {}))
    say_light("light_rear", "red", False, tail=dict(cd=tail), stop=dict(cd=stop))
    say_light("light_turn_front", "amber", True, turn=dict(cd=front), flash=dict(per_minute=per_minute))
    say_light("light_turn_rear", "amber", False, turn=dict(cd=rear))

def say_supply(**figures):
    """What feeds the car's lamps, so that they follow the engine and beat with it; a car that does not say it has lamps that are
    always the same. All of: starts, reaches: the generator, giving nothing, makes this voltage [V] at this speed of the engine [rpm];
    dies: the engine's speed under which its field dies [rpm]; inner, field: the generator's own resistance [ohm] and how long its field takes
    to follow [s]; amps, volts: the most it gives and what its regulator holds; load: what the lamps take at 12.8 V [A]; rest,
    ohms: the battery at rest [V] and its resistance; sag, lift: how far its voltage goes down as it gives and up as it is charged,
    beyond the resistance [V]; shared: the wires and contacts the lamps share with the ignition coil [ohm]; wire: what is lost in
    those of the lamps alone [V]; coil, henry, dwell: the ignition coil's resistance and inductance, and the share of the time
    between two firings in which the points are closed; uneven: how much one firing's work differs from the next, as a share of it
    (one standard deviation); kelvin: the filaments' temperature at 12.8 V. And crank, a dict, without which the engine turns
    evenly within a turn: swept, squeeze: what one cylinder sweeps [l] and its compression ratio; stroke, rod [m]; piston: what
    goes up and down in one cylinder [kg]; belt: what the engine turns by its belt, as felt at the crank [kg m2]; look, which may be
    left out: how many times the calculated size of each firing's beat the lamps show, the ignition coil's part of it too, 1 to 20 (1: as
    calculated; more is set by eye)."""
    say = lambda v: {k: say(x) for k, x in v.items()} if isinstance(v, dict) else float(v)
    bpy.data.objects["light_head"]["m7_supply"] = say(figures)

def say_springs_hidden(*wheels):
    """The wheels whose springs the car does not show: the game draws no rod for them."""
    _root()["m7_springs_hidden"] = " ".join(wheels)

def say_links(**looks):
    """How the links of the suspension look where they are not all alike: groups by any name, each `look(...)`. The game
    draws a link that no group has as every other car's."""
    _root()["m7_links"] = looks

def look(radius, colour, roughness, metallic=0, links=None, between=None):
    """One group's look: `links` by their places among the physics', or `between` two wheels by name, a tube from the one's
    middle to the other's. Radius in metres, colour in sRGB."""
    d = {"radius": float(radius), "colour": [float(c) for c in colour], "roughness": float(roughness), "metallic": float(metallic)}
    if links: d["links"] = [int(k) for k in links]
    if between: d["between"] = between
    return d

def say_opens(seconds, opening, sky):
    """How a roof opens, on `roof_fabric` (crates/m7-app/src/opening_roof.rs): the seconds from closed to right back, the four
    corners round the opening the sky is seen through (the car's axes, metres), and how much a full sky brightens the cabin."""
    bpy.data.objects["roof_fabric"]["m7_opens"] = {
        "seconds": float(seconds), "sky": float(sky),
        "opening": [float(c) for x, y, z in opening for c in (x, z, -y)]}  # in the file's axes: X left, Y up, Z to the nose

def say_shown(when, *nodes, unshadowed=False):
    """When these parts of a roof that opens are there: "always", "closed", "open" (as soon as it is not closed) or "moving".
    The file is written with the roof closed: what is not there then is marked hidden, for whoever else reads it."""
    for name in nodes:
        o = bpy.data.objects[name]; o["m7_shown"] = when
        if when in ("open", "moving"): o["m7_hidden"] = True
        if unshadowed: o["m7_unshadowed"] = True

def say_rod(name, body, end, radius, to="axle_rear"):
    """A round rod from `body`, a place on the car, to `end`, a place in the frame of the node `to`, which moves."""
    root = _root(); e = bpy.data.objects.get("rod_" + name)
    if e is None: e = bpy.data.objects.new("rod_" + name, None); root.users_collection[0].objects.link(e)
    e.empty_display_size = .06; e.parent = root; bpy.context.view_layer.update()
    e.matrix_world = Matrix.Translation(V(body))
    x, y, z = end
    e["m7_tied_to"] = to
    e["m7_tied_at"] = [float(x), float(z), float(-y)]  # in the file's axes: X left, Y up, Z to the nose
    e["m7_radius"] = float(radius)

def say_contact(mark, *nodes):
    """What these nodes are to the outline the car touches things with (docs/developing.md, "The contact outline"): "body",
    "corner" (a wing beside a wheel) or "none" (what gives way). A node says nothing where its name does: `body` counts, the
    others do not."""
    for name in nodes: bpy.data.objects[name]["m7_contact"] = mark

def apart(name, mark, *places):
    """Loose pieces of `body` as a node of their own, `name`, marked `mark` for the contact outline. A piece is told by the
    middle of the box round it, in the car's axes, within 5 mm (an assumption: smaller than any two pieces' distance): a
    piece that has moved further stops the build, and its place is written anew here. The same faces, corners and normals,
    in the body's frame."""
    import bmesh
    b = bpy.data.objects["body"]; me = b.data; bpy.context.view_layer.update()
    if name in bpy.data.objects: raise SystemExit("apart: there is a node %s already" % name)
    if len(me.loops) == 0: raise SystemExit("apart: the body has no faces")
    # pieces: faces joined by their corners' places
    at = [tuple(round(c, 5) for c in v.co) for v in me.vertices]; up = {p: p for p in at}
    def first(p):
        while up[p] != p: up[p] = up[up[p]]; p = up[p]
        return p
    for q in me.polygons:
        for i in q.vertices[1:]: up[first(at[i])] = first(at[q.vertices[0]])
    pieces = {}
    for q in me.polygons: pieces.setdefault(first(at[q.vertices[0]]), []).append(q)
    middle = {}
    for k, faces in pieces.items():
        w = [b.matrix_world @ me.vertices[i].co for q in faces for i in q.vertices]
        middle[k] = V([(min(p[i] for p in w) + max(p[i] for p in w)) / 2 for i in range(3)])
    taken = set()
    for p in places:
        near = [k for k, m in middle.items() if max(abs(c) for c in m - V(p)) < .005]
        if len(near) != 1: raise SystemExit("apart: %d pieces of the body at %s for %s" % (len(near), tuple(p), name))
        taken |= {q.index for q in pieces[near[0]]}
    normals = {side: [me.corner_normals[l].vector.copy() for q in me.polygons if (q.index in taken) == side for l in q.loop_indices] for side in (True, False)}
    o = b.copy(); o.data = me.copy(); o.name = o.data.name = name
    for k in list(o.keys()): del o[k]
    b.users_collection[0].objects.link(o)
    for x, side in ((o, True), (b, False)):
        bm = bmesh.new(); bm.from_mesh(x.data); bm.faces.index_update()
        bmesh.ops.delete(bm, geom=[f for f in bm.faces if (f.index in taken) != side], context="FACES")
        bm.to_mesh(x.data); bm.free(); x.data.update()
        # (Whole pieces go, so no corner loses a neighbour that its normal is kept relative to.)
        turned = max((n - c.vector).length for n, c in zip(normals[side], x.data.corner_normals, strict=True))
        if turned > 1e-4: raise SystemExit("apart: %s: a normal has turned by %.5f" % (x.name, turned))
    o["m7_contact"] = mark
    print("OUT apart %-12s %3d faces, %d stay in the body" % (name, len(o.data.polygons), len(b.data.polygons)))
