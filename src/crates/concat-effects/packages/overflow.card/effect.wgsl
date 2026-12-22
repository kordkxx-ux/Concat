// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// 3D Card. Drawn for OverFlow.

struct Params { amount: f32, tip: f32, turn: f32, roll: f32, size: f32, border: f32, float: f32, land: f32, dark: f32 }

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
    let drift = vec3<f32>(sin(frame.clip_time * 1.9), cos(frame.clip_time * 1.5), sin(frame.clip_time * 1.1)) * 0.16 * pct(params.float);
    let turn = vec3<f32>(radians(params.tip), radians(params.turn), radians(params.roll)) + drift + vec3<f32>(1.9, -0.7, 0.3) * left;
    let at = meet(p, turn, vec3<f32>(0.0, 0.0, 0.0));
    let half_size = vec2<f32>(ratio, 1.0) * 0.5 * params.size / 100.0;
    let edge = 0.003 + 0.022 * pct(params.border);
    let over = max(abs(at.x) - half_size.x, abs(at.y) - half_size.y);
    let soft = 1.5 / frame.size.y;
    let card_on = (1.0 - smoothstep(edge - soft, edge + soft, over)) * step(0.0, at.z);
    let ink = 1.0 - smoothstep(-soft, soft, over);
    let q = at.xy / (half_size * 2.0) + vec2<f32>(0.5);
    let face = mix(vec3<f32>(1.0), sample(clamp(q, vec2<f32>(0.001), vec2<f32>(0.999))).rgb, ink);
    let shade = 1.0 - smoothstep(0.0, 0.13, max(over, 0.0));
    var c = behind(uv, pct(params.dark)) * (1.0 - 0.55 * shade * step(0.0, at.z));
    c = mix(c, face, card_on);
    return vec4<f32>(mix(whole.rgb, c, pct(params.amount)), whole.a);
}
