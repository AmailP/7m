
// How strong a headlamp's beam is towards `d`, as a share of its strongest, for a lamp that
// points along `f`. The beam is a table by angle (`assets/beams/`): `lamps.rs` writes the tables
// after this, BEAM_PLACES (where each begins, its columns and its rows) and BEAM_FIGURES (its
// angles across, its angles up, then its rows: the logarithm of the share).
fn beam_share(beam: i32, f: vec3<f32>, d: vec3<f32>) -> f32 {
    let right = normalize(cross(f, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(right, f);
    let p = vec3<f32>(dot(d, right), dot(d, up), dot(d, f));
    if p.z <= 0.0 { return 0.0; }
    let place = BEAM_PLACES[beam];
    let x = beam_step(place.x, place.y, degrees(atan2(p.x, p.z)));
    let y = beam_step(place.x + place.y, place.z, degrees(atan2(p.y, length(p.xz))));
    let row = place.x + place.y + place.z + i32(y.x) * place.y + i32(x.x);
    let below = mix(BEAM_FIGURES[row], BEAM_FIGURES[row + 1], x.y);
    let above = mix(BEAM_FIGURES[row + place.y], BEAM_FIGURES[row + place.y + 1], x.y);
    let off_axis = degrees(acos(clamp(p.z, -1.0, 1.0)));
    return exp(mix(below, above, y.y)) * (1.0 - smoothstep(40.0, 50.0, off_axis));
}

// Between which two of the `count` angles from `first` on an angle lies: the lower one's number,
// and how far it is on the way to the next. Beyond the ends: at the end.
fn beam_step(first: i32, count: i32, angle: f32) -> vec2<f32> {
    var low = 0;
    var high = count - 1;
    while high - low > 1 {
        let middle = (low + high) / 2;
        if BEAM_FIGURES[first + middle] <= angle { low = middle; } else { high = middle; }
    }
    let a = BEAM_FIGURES[first + low];
    let b = BEAM_FIGURES[first + low + 1];
    return vec2<f32>(f32(low), clamp((angle - a) / (b - a), 0.0, 1.0));
}
