// A driven car's tyre as the physics bends it (`tyre_bend.rs`), in the wheel's own frame: the axle along Z. Drawn and
// casting its shadow by the same function, so that the two agree.

struct TyreBend {
    // The unit vector square down on the road, and how far along it from the wheel's centre the road's plane lies [m].
    down: vec4<f32>,
    // Where the tread at the road stands against the rim [m], across the wheel; w: how far it is turned round the rim [rad].
    shift: vec4<f32>,
    // The radii of the bead and the tread; the length round the tread over which shift and turn fade; the wall's bulge unloaded [m].
    tyre: vec4<f32>,
}
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> bend: TyreBend;

// Where the point `p` goes. What lies on or inside the bead's ring, the rim, stays.
fn bent(p: vec3<f32>) -> vec3<f32> {
    let bead = bend.tyre.x;
    let tread = bend.tyre.y;
    let r = length(p.xy);
    if r <= bead + 1e-4 {
        return p;
    }
    // 0 at the bead, 1 at the tread.
    let h = min((r - bead) / (tread - bead), 1.0);
    let out = p.xy / r;
    // Round the tread from where it is nearest the road: fading as a taut string does (an assumption: a real carcass
    // has a belt as well, which carries the push further round). A wheel that lies flat has no such place: any does.
    let slope = length(bend.down.xy);
    let flat = select(vec2(0.0, -1.0), bend.down.xy / slope, slope > 1e-4);
    let round = tread * acos(clamp(dot(out, flat), -1.0, 1.0));
    let deep = bend.down.w / max(slope, 1e-4);
    let half_patch = sqrt(max(tread * tread - deep * deep, 0.0));
    let near = h * exp(-max(round - half_patch, 0.0) / bend.tyre.z);
    let turn = bend.shift.w * near;
    let s = sin(turn);
    let c = cos(turn);
    var q = vec3(p.x * c - p.y * s, p.x * s + p.y * c, p.z);
    // The tread is held on the road's plane, and the wall under it gives way by its share. No further than nine tenths
    // of the wall that is drawn: pressed in deeper, where the physics has the rim bear, the tyre goes into the road with
    // its rim and not through it.
    let chord = tread - bead;
    let on_tread = vec3(normalize(q.xy) * tread, p.z);
    let pressed = clamp(dot(on_tread, bend.down.xyz) - bend.down.w, 0.0, 0.9 * chord);
    q -= bend.down.xyz * pressed * h;
    // A wall keeps its length: pressed shorter it stands out further (taken as a flat arc, 8/3 of its height squared over
    // its chord longer than that). Good to half its length, where it stands out most; it is held there from then on.
    let b = bend.tyre.w;
    let wall = chord + 8.0 / 3.0 * b * b / chord;
    let left = max(chord - pressed, 0.5 * wall);
    let bulge = max(sqrt(0.375 * (wall - left) * left) - b, 0.0);
    q.z += sign(p.z) * bulge * 4.0 * h * (1.0 - h);
    return q + bend.shift.xyz * near;
}

// The normal `n` at `p` after it: of the two lines across it, bent.
fn bent_normal(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    if length(p.xy) <= bend.tyre.x + 1e-4 {
        return n;
    }
    let any = select(vec3(1.0, 0.0, 0.0), vec3(0.0, 0.0, 1.0), abs(n.z) < 0.7);
    let u = normalize(cross(any, n)) * 0.002;
    let v = cross(n, u);
    let m = cross(bent(p + u) - bent(p - u), bent(p + v) - bent(p - v));
    if dot(m, m) < 1e-16 {
        return n;
    }
    return normalize(m);
}
