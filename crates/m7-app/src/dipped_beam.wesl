
// A dipped headlamp for traffic on the right: how strong it is towards `d` [0..1], for a
// lamp whose axis `f` lies on the cut-off. Dark above the cut-off, which is level to the
// left and rises to the right (the kerb, as European lamps do); brightest just under
// it, a little to the right; a wide weak spread for the verges and the road just ahead.
// Its figures are the constants `BEAM_*`, from the file (`lamp_file.rs`, `shape`).
fn dipped_beam(f: vec3<f32>, d: vec3<f32>) -> f32 {
    let right = normalize(cross(f, vec3<f32>(0.0, 1.0, 0.0)));
    let up = cross(right, f);
    let p = vec3<f32>(dot(d, right), dot(d, up), dot(d, f));
    if p.z <= 0.0 { return 0.0; }
    let h = degrees(atan2(p.x, p.z));
    let v = degrees(atan2(p.y, length(p.xz)));
    let edge = clamp(h * BEAM_RISE, 0.0, BEAM_RISE_TO);
    let cut = 1.0 - smoothstep(BEAM_EDGE_0, BEAM_EDGE_1, v - edge);
    let a = (h - BEAM_BRIGHT_H) / BEAM_BRIGHT_WH;
    let b = (v - BEAM_BRIGHT_V) / BEAM_BRIGHT_WV;
    let hot = exp(-0.5 * (a * a + b * b));
    let w = h / BEAM_SPREAD_W;
    let spread = BEAM_SPREAD * exp(-0.5 * w * w + min(v, 0.0) / BEAM_SPREAD_FALL);
    let sides = 1.0 - smoothstep(BEAM_SIDE_0, BEAM_SIDE_1, abs(h));
    return cut * sides * (hot + spread);
}
