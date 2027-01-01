// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Focus In. Drawn for OverFlow.

struct Params { amount: f32, over: f32, size: f32, discs: f32, split: f32, again: f32, petals: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let at = max(frame.clip_time, 0.0) * 30.0;
    let since = select(at, at - floor(at / max(params.again, 1.0)) * max(params.again, 1.0), params.again >= 1.0);
    let x = clamp(1.0 - since / max(params.over, 1.0), 0.0, 1.0);
    // Past sharp a hair and back, as a hand on the ring does.
    let soft = abs(x * x - 0.12 * sin(x * 6.2831853) * x) * pct(params.amount);
    let r = 0.075 * pct(params.size) * soft;
    let s = 0.18 * pct(params.split);
    var sum = vec3<f32>(0.0);
    var alpha = 0.0;
    var weight = vec3<f32>(0.0);
    let turn = hash(floor(uv * frame.size), 3.0) * 0.9;
    // Sharp, every tap is the same one.
    let taps = select(1, 26, r > 0.0004);
    for (var k = 0; k < taps; k++) {
        let w = f32(k) * 2.39996 + turn;
        let n = max(params.petals, 1.0);
        let wedge = 3.14159265 / n;
        let a = w - floor(w / (2.0 * wedge)) * 2.0 * wedge - wedge;
        let blade = select(1.0, cos(wedge) / cos(a), params.petals >= 3.0);
        let d = vec2<f32>(cos(w), sin(w)) * sqrt((f32(k) + 0.5) / 26.0) * blade * r * unit;
        let g = sample(fold(uv + d));
        let taken = vec3<f32>(sample(fold(uv + d * (1.0 + s))).r, g.g, sample(fold(uv + d * (1.0 - s))).b);
        let heavy = vec3<f32>(1.0) + pow(max(taken, vec3<f32>(0.0)), vec3<f32>(5.0)) * 14.0 * pct(params.discs);
        sum += taken * heavy;
        weight += heavy;
        alpha += g.a / f32(taps);
    }
    return vec4<f32>(mix(c.rgb, sum / weight, smoothstep(0.0, 0.0015, r)), alpha);
}
