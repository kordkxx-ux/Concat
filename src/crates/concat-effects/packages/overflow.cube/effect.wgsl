// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// 3D Cube. Drawn for OverFlow.

struct Params { amount: f32, size: f32, spin: f32, tip: f32, start: f32, border: f32, land: f32, dark: f32 }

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

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let whole = sample(uv);
    let ratio = frame.size.x / frame.size.y;
    let p = (uv - vec2<f32>(0.5)) * vec2<f32>(ratio, 1.0);
    var x = 1.0;
    if (params.land > 0.5) {
        x = clamp(frame.clip_time * 30.0 / params.land, 0.0, 1.0);
    }
    let left = pow(1.0 - x, 3.0);
    let side = min(ratio, 1.0) * params.size / 100.0;
    let half_side = side * 0.5;
    let base = vec3<f32>(radians(params.tip) + 0.9 * left, radians(params.start + params.spin * frame.clip_time) - 3.4 * left, 0.0);
    var c = behind(uv, pct(params.dark));
    var nearest = 1e9;
    let soft = 1.5 / frame.size.y;
    let edge = side * 0.004 + side * 0.03 * pct(params.border);
    for (var k = 0; k < 6; k++) {
        // Each side is the first, turned a quarter about the cube's own
        // upright, or tipped to its top and bottom.
        var ax = vec3<f32>(1.0, 0.0, 0.0);
        var ay = vec3<f32>(0.0, 1.0, 0.0);
        if (k < 4) {
            let q = f32(k) * 1.57079633;
            ax = vec3<f32>(cos(q), 0.0, sin(q));
        } else {
            ay = vec3<f32>(0.0, 0.0, select(-1.0, 1.0, k == 5));
        }
        ax = tip_turn(ax, base);
        ay = tip_turn(ay, base);
        let n = cross(ax, ay);
        // The side facing the eye has its normal towards it.
        let middle = -n * half_side + vec3<f32>(0.0, 0.0, EYE + 0.35);
        let ray = vec3<f32>(p, EYE);
        let down = dot(ray, n);
        if (down <= 1e-4) {
            continue;
        }
        let t = dot(middle, n) / down;
        if (t <= 0.0 || t >= nearest) {
            continue;
        }
        let at = ray * t - middle;
        let on = vec2<f32>(dot(at, ax), dot(at, ay));
        let over = max(abs(on.x), abs(on.y)) - half_side;
        if (over > 0.0) {
            continue;
        }
        nearest = t;
        // The middle square of the picture.
        let q = on / side * vec2<f32>(min(1.0, 1.0 / ratio), min(1.0, ratio)) + vec2<f32>(0.5);
        let line = smoothstep(-edge - soft, -edge + soft, over);
        let light = 0.55 + 0.45 * clamp(n.z, 0.0, 1.0);
        c = mix(sample(q).rgb * light, vec3<f32>(1.0), line);
    }
    return vec4<f32>(mix(whole.rgb, c, pct(params.amount)), whole.a);
}

// About the cube's upright first, then tipped to the eye.
fn tip_turn(v: vec3<f32>, turn: vec3<f32>) -> vec3<f32> {
    return rotate(rotate(v, vec3<f32>(0.0, turn.y, 0.0)), vec3<f32>(turn.x, 0.0, 0.0));
}
