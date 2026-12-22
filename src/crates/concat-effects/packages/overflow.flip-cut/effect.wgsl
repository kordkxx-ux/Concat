// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Card Flip. Drawn for OverFlow.

struct Params { size: f32, border: f32, way: f32, tilt: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// The picture out of focus, for what stands behind a card.
fn behind(uv: vec2<f32>, dark: f32) -> vec3<f32> {
    var s = vec3<f32>(0.0);
    let ratio = frame.size.y / frame.size.x;
    let spin = hash(floor(uv * frame.size), 1.0) * 6.2831853;
    for (var k = 0; k < 14; k++) {
        let t = f32(k) * 2.39996323 + spin;
        let r = sqrt((f32(k) + 0.5) / 14.0) * 0.09;
        s += sample(fold((uv - vec2<f32>(0.5)) * 0.8 + vec2<f32>(0.5) + vec2<f32>(cos(t) * ratio, sin(t)) * r)).rgb;
    }
    return s / 14.0 * (1.0 - dark);
}

// Where a ray through `p` (frame heights from the middle) meets a card
// turned by `turn` (about x, y and z) and stood `away`: the place on the
// card, heights from its middle, and how far along the ray it is.
fn rotate(v: vec3<f32>, turn: vec3<f32>) -> vec3<f32> {
    var r = v;
    let x = vec2<f32>(cos(turn.x), sin(turn.x));
    r = vec3<f32>(r.x, x.x * r.y - x.y * r.z, x.y * r.y + x.x * r.z);
    let y = vec2<f32>(cos(turn.y), sin(turn.y));
    r = vec3<f32>(y.x * r.x + y.y * r.z, r.y, -y.y * r.x + y.x * r.z);
    let z = vec2<f32>(cos(turn.z), sin(turn.z));
    return vec3<f32>(z.x * r.x - z.y * r.y, z.y * r.x + z.x * r.y, r.z);
}

const EYE: f32 = 1.7;

// x and y on the card, z along the ray; z below nought for a miss.
fn meet(p: vec2<f32>, turn: vec3<f32>, middle: vec3<f32>) -> vec3<f32> {
    let ax = rotate(vec3<f32>(1.0, 0.0, 0.0), turn);
    let ay = rotate(vec3<f32>(0.0, 1.0, 0.0), turn);
    let n = cross(ax, ay);
    let ray = vec3<f32>(p, EYE);
    let origin = middle + vec3<f32>(0.0, 0.0, EYE);
    let down = dot(ray, n);
    if (abs(down) < 1e-4) {
        return vec3<f32>(0.0, 0.0, -1.0);
    }
    let t = dot(origin, n) / down;
    let at = ray * t - origin;
    return vec3<f32>(dot(at, ax), dot(at, ay), t);
}

fn bell(p: f32) -> f32 {
    return sin(3.14159265 * clamp(p, 0.0, 1.0));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p <= 0.001) {
        return from_at(uv);
    }
    if (p >= 0.999) {
        return to_at(uv);
    }
    let ratio = frame.size.x / frame.size.y;
    let q = (uv - vec2<f32>(0.5)) * vec2<f32>(ratio, 1.0);
    let e = p * p * p * (p * (p * 6.0 - 15.0) + 10.0);
    let first = e < 0.5;
    let half_turn = 3.14159265 * e;
    let spin = select(half_turn - 3.14159265, half_turn, first);
    let lean = pct(params.tilt) * 0.55 * bell(p);
    let over = select(vec3<f32>(lean * 0.4, spin, lean * 0.3), vec3<f32>(spin, lean * 0.6, lean * 0.35), params.way < 0.5);
    let near = pow(bell(p), 0.6);
    let at = meet(q, over, vec3<f32>(0.0, 0.0, 0.0));
    let size = mix(1.0, params.size / 100.0, near);
    let half_size = vec2<f32>(ratio, 1.0) * 0.5 * size;
    let edge = (0.003 + 0.022 * pct(params.border)) * near;
    let out = max(abs(at.x) - half_size.x, abs(at.y) - half_size.y);
    let soft = 1.5 / frame.size.y;
    let on = (1.0 - smoothstep(edge - soft, edge + soft, out)) * step(0.0, at.z);
    let ink = 1.0 - smoothstep(-soft, soft, out);
    let face_uv = clamp(at.xy / (half_size * 2.0) + vec2<f32>(0.5), vec2<f32>(0.001), vec2<f32>(0.999));
    let face = select(to_at(face_uv).rgb, from_at(face_uv).rgb, first);
    // Behind it the old shot gives way to the new, both out of focus.
    var back = vec3<f32>(0.0);
    let grain = hash(floor(uv * frame.size), 1.0) * 6.2831853;
    for (var k = 0; k < 12; k++) {
        let t = f32(k) * 2.39996323 + grain;
        let r = sqrt((f32(k) + 0.5) / 12.0) * 0.09 * near;
        let b = fold(uv + vec2<f32>(cos(t) / ratio, sin(t)) * r);
        back += mix(from_at(b).rgb, to_at(b).rgb, e);
    }
    back = back / 12.0 * (1.0 - 0.55 * near);
    return vec4<f32>(mix(back, mix(vec3<f32>(1.0), face, ink), on), 1.0);
}
