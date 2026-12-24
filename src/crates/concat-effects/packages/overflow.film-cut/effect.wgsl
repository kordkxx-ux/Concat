// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Film Roll. Drawn for OverFlow.

struct Params { frames: f32, blur: f32, gap: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn reel(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let x = clamp(p, 0.0, 1.0);
    let e = 1.0 - pow(1.0 - x, 3.0);
    let g = 0.12 * pct(params.gap);
    let y = uv.y * 1.0 + e * params.frames * (1.0 + g);
    let i = floor(y / (1.0 + g));
    let f = y - i * (1.0 + g);
    if (f > 1.0) {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let q = vec2<f32>(uv.x, f);
    if (i >= params.frames) {
        return to_at(q);
    }
    if (i < 1.0) {
        return from_at(q);
    }
    let odd = i - 2.0 * floor(i * 0.5);
    return select(from_at(q), to_at(q), odd > 0.5);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    var sum = vec4<f32>(0.0);
    let on = step(0.001, progress) * step(progress, 0.999);
    // Without blur every tap is the same one.
    let taps = select(12, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        sum += reel(uv, progress + (f32(k) / 11.0 - 0.5) * 0.09 * pct(params.blur) * on);
    }
    return sum / f32(taps);
}
