// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Band Cut. Drawn for OverFlow.

struct Params { size: f32, blur: f32, way: f32, part: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// The way in: quick, and soft at the end.
fn out(x: f32) -> f32 {
    let y = 1.0 - clamp(x, 0.0, 1.0);
    return 1.0 - y * y * y;
}

const LAND: f32 = 0.8;

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p <= 0.0) {
        return from_at(uv);
    }
    if (p >= 1.0) {
        return to_at(uv);
    }
    let upright = params.way > 0.5;
    let q = select(uv, uv.yx, upright);
    let open = clamp((p - LAND + 0.14) / 0.14, 0.0, 1.0);
    let half_band = mix(pct(params.size) * out(p / 0.3), 1.02, open * open) * 0.5;
    let from_middle = q.y - 0.5;
    var sum = vec4<f32>(0.0);
    let gone = half_band * pct(params.part);
    // Without blur every tap is the same one.
    let taps = select(8, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let s = (f32(k) / 7.0 - 0.5) * 0.12 * pct(params.blur) * (1.0 - out(p / 0.3) + open * (1.0 - open) * 3.0);
        var at = q;
        if (abs(from_middle) < half_band) {
            at.x = q.x + s;
            at.y = (q.y - 0.5) / (1.0 + 0.08 * (1.0 - p)) + 0.5;
            sum += to_at(clamp(select(at, at.yx, upright), vec2<f32>(0.0), vec2<f32>(1.0)));
        } else {
            at.y = q.y - sign(from_middle) * gone + s;
            sum += from_at(clamp(select(at, at.yx, upright), vec2<f32>(0.0), vec2<f32>(1.0)));
        }
    }
    return sum / f32(taps);
}
