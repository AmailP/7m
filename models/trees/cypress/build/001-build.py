# The slender cypress, built by models/build.sh cypress. Arguments after --: - OUT -.
# Writes OUT/cypress.glb. Axes: +X east, +Y north, +Z up. Metres, foot at the origin.
#
# The 1 m tip is a model convention: the whole shape can be scaled to any tree height.
# Widths follow the estimates recorded in pull request #172: seven cypresses on Arco's
# castle rock, judged by eye from our photograph (24 December 2026, about 850 m away).
# The estimates were 16–19 m tall and 0.12–0.21 of the height across, about 0.15 in the
# middle. As a cross-check, in the Province of Trento's LiDAR (0.5 m, CC BY 4.0), 52
# likely tops had a median crown radius of 0.076 of their height, measured at 0.6 of it.
# The foot, shoulder and height of the widest ring are estimates by eye; the lighter
# cone uses the same widest radius. The photo is not part of the repository.
# Six sides near and five on the lighter crown spend 30 and 5 triangles respectively.
from pathlib import Path

exec((Path(__file__).resolve().parents[3] / "shared/helpers.py").read_text())

PROFILE_NEAR = ((.03, .045), (.30, .075), (.70, .050))
SIDES_NEAR = 6
PROFILE_LIGHTER = ((.08, .075),)
SIDES_LIGHTER = 5
TIP = 1.0

FOLIAGE = "foliage_cypress"


def linear(c):
    return c / 12.92 if c <= .04045 else ((c + .055) / 1.055) ** 2.4


# The kind-2 palette in road_view::tree is sRGB: shade multiplies in that space and
# MeshBuilder converts it to linear for the mesh. The GLB material takes linear RGB.
# Non-metallic, fully rough foliage is a choice for the plain surface.
NEW_MATS[FOLIAGE] = (tuple(map(linear, (.15, .29, .15))), 0.0, 1.0)


def crown(profile, sides) -> Part:
    angles = [2 * math.pi * i / sides for i in range(sides)]
    verts = [(r * math.cos(a), r * math.sin(a), z) for z, r in profile for a in angles]
    tip = len(verts)
    verts.append((0, 0, TIP))
    faces = []
    for i in range(sides):
        j = (i + 1) % sides
        for k in range(len(profile) - 1):
            lo, hi = k * sides, (k + 1) * sides
            faces.append([lo + i, lo + j, hi + j, hi + i])
        top = tip - sides
        faces.append([top + i, top + j, tip])
    return Part().add(verts, faces, FOLIAGE)


def main():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    root = bpy.data.objects.new("cypress", None)
    bpy.context.scene.collection.objects.link(root)
    near = to_obj("near", crown(PROFILE_NEAR, SIDES_NEAR), tri=True)
    lighter = to_obj("lighter", crown(PROFILE_LIGHTER, SIDES_LIGHTER), tri=True)
    near["m7_lighter"] = "lighter"
    for node, want in ((near, 30), (lighter, 5)):
        node.parent = root
        got = tris_of(node)
        if got != want:
            raise RuntimeError(f"{node.name}: {got} triangles, expected {want}")
    bpy.ops.export_scene.gltf(
        filepath=str(Path(OUT) / "cypress.glb"), export_format="GLB", export_extras=True
    )


if __name__ == "__main__":
    main()
