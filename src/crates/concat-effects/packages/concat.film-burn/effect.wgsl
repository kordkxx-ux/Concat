struct Params { heat: f32, fire: f32 }

// Light added to `rgb` in the display encoding, up to white and no
// further: a flash burns a picture white, and a highlight already brighter
// than that is left as bright as it was.
fn burn_to_white(rgb: vec3<f32>, flash: vec3<f32>) -> vec3<f32> {
    let lit = to_display(rgb);
    return from_display(min(lit + flash, max(lit, vec3<f32>(1.0))));
}

// Smooth noise in 0..1 on a grid of whole numbers.
fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash(i, 9.0);
    let b = hash(i + vec2<f32>(1.0, 0.0), 9.0);
    let c = hash(i + vec2<f32>(0.0, 1.0), 9.0);
    let d = hash(i + vec2<f32>(1.0, 1.0), 9.0);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// A warm flash triangular in time, peaking at the middle of the cut: the
// pictures dissolve in light, and the flash is laid on in the display
// encoding it was drawn in, burning to white.
fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let base = mix(from_at(uv), to_at(uv), progress);
    let burn = smoothstep(0.0, 0.5, progress) * (1.0 - smoothstep(0.5, 1.0, progress)) * 4.0;
    let even = vec3<f32>(1.0, 0.85, 0.6) * burn * (params.heat * 0.01);
    // The fire rolls through in red, orange and white, and the picture is
    // still seen between its tongues.
    let q = uv * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let roll = noise(q * 1.6 + vec2<f32>(progress * 4.0, -progress * 2.0)) * 0.6 + noise(q * 3.7 - vec2<f32>(progress * 6.0, progress * 3.0)) * 0.4;
    let hot = burn * (params.heat * 0.01) * smoothstep(0.25, 0.75, roll);
    let rolling = vec3<f32>(hot * 1.1, hot * hot * 0.34, hot * hot * hot * 0.06);
    let warm = mix(even, rolling, clamp(params.fire, 0.0, 100.0) * 0.01);
    return vec4<f32>(burn_to_white(base.rgb, warm), base.a);
}
