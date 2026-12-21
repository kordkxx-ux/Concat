// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Twitch. Drawn for OverFlow.

struct Params { amount: f32, rate: f32, hold: f32, jump: f32, zoom: f32, light: f32, split: f32, seed: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// Where the picture under `uv` comes from when it has moved by `offset`
// (in frame heights), turned by `angle` and grown by `zoom`.
fn through(uv: vec2<f32>, offset: vec2<f32>, angle: f32, zoom: f32) -> vec2<f32> {
    let d = (uv - vec2<f32>(0.5)) * frame.size - offset * frame.size.y;
    let t = vec2<f32>(cos(angle), sin(angle));
    let back = vec2<f32>(t.x * d.x + t.y * d.y, t.x * d.y - t.y * d.x) / max(zoom, 0.01);
    return fold(back / frame.size + vec2<f32>(0.5));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let beat = frame.clip_time * clamp(params.rate, 1.0, 20.0);
    let n = floor(beat);
    let f = beat - n;
    let s = params.seed * 31.0;
    let on = step(0.28, hash(vec2<f32>(n, s), 1.0)) * step(f, pct(params.hold));
    let a = pct(params.amount) * on;
    let r = vec4<f32>(hash(vec2<f32>(n, s), 2.0), hash(vec2<f32>(n, s), 3.0), hash(vec2<f32>(n, s), 4.0), hash(vec2<f32>(n, s), 6.0));
    let jitter = (hash(vec2<f32>(floor(frame.clip_time * 30.0), s), 9.0) - 0.5) * 0.5;
    let off = (r.xy - vec2<f32>(0.5) + vec2<f32>(jitter, -jitter)) * 0.3 * a * pct(params.jump);
    let turn = (r.z - 0.5) * 0.3 * a * pct(params.jump);
    let zoom = 1.0 + a * pct(params.zoom) * (0.08 + 0.75 * r.w * r.w);
    let split = 0.045 * a * pct(params.split) * step(0.4, r.y);
    let g = sample(through(uv, off, turn, zoom));
    let c = vec3<f32>(sample(through(uv, off + vec2<f32>(split, 0.0), turn, zoom)).r, g.g, sample(through(uv, off - vec2<f32>(split, 0.0), turn, zoom)).b);
    let light = a * pct(params.light) * step(0.55, r.x);
    return vec4<f32>(c * (1.0 + 1.5 * light) + vec3<f32>(0.2 * light) * g.a, g.a);
}
