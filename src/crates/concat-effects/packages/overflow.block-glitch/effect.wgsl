// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Block Glitch. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, size: f32, shift: f32, streak: f32, split: f32, burn: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// One at the start of the clip, gone after `frames` thirtieths of a
// second; held at one the whole way when there are none.
fn settle(t: f32, frames: f32) -> f32 {
    if (frames < 0.5) {
        return 1.0;
    }
    let x = clamp(1.0 - max(t, 0.0) * 30.0 / frames, 0.0, 1.0);
    return x * x;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let n = floor(frame.clip_time * clamp(params.speed, 1.0, 30.0)) + 1.0;
    let ratio = frame.size.x / frame.size.y;
    var at = uv;
    var damage = 0.0;
    var pick = 0.0;
    for (var k = 0; k < 3; k++) {
        let layer = f32(k);
        let rows = mix(34.0, 5.0, pct(params.size)) * exp2(layer) * (0.7 + 0.6 * hash(vec2<f32>(n, layer), 2.0));
        let wide = 1.0 + 5.0 * hash(vec2<f32>(n, layer), 3.0);
        let cell = floor(uv * vec2<f32>(max(rows * ratio / wide, 1.0), rows));
        let id = cell + vec2<f32>(layer * 71.0, n * 13.0);
        let hit = step(1.0 - 0.34 * a, hash(id, 5.0));
        let throwing = vec2<f32>(hash(id, 7.0) - 0.5, (hash(id, 8.0) - 0.5) * 0.35) * 0.6 * a * pct(params.shift);
        at += throwing * hit;
        let held = hit * step(1.0 - pct(params.streak), hash(id, 9.0));
        let edge = (cell.x + 0.5) / max(rows * ratio / wide, 1.0);
        at.x = mix(at.x, edge + throwing.x, held);
        if (hit > 0.5) {
            damage = 1.0;
            pick = hash(id, 11.0);
        }
    }
    let line = floor(uv.y * frame.size.y / 3.0);
    let tear = step(1.0 - 0.05 * a, hash(vec2<f32>(line, n), 23.0));
    at.x += (hash(vec2<f32>(line, n), 29.0) - 0.5) * 0.16 * a * tear;
    let split = vec2<f32>(0.022 * a * pct(params.split) * (0.35 + damage), 0.0);
    let g = sample(fold(at));
    var c = vec3<f32>(sample(fold(at + split)).r, g.g, sample(fold(at - split)).b);
    let burnt = damage * step(1.0 - pct(params.burn), hash(vec2<f32>(pick, n), 31.0));
    let y = luma(c);
    let one = select(select(vec3<f32>(y * 0.15, y, y * 1.1), vec3<f32>(y * 1.25, y * 0.1, y), pick > 0.33), vec3<f32>(1.0) - c, pick > 0.66);
    c = mix(c, one, burnt);
    return vec4<f32>(c, g.a);
}
