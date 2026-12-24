// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Rise from Black. Drawn for OverFlow.

struct Params { size: f32, soft: f32, blur: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// The way in: quick, and soft at the end.
fn out(x: f32) -> f32 {
    let y = 1.0 - clamp(x, 0.0, 1.0);
    return 1.0 - y * y * y;
}

const LAND: f32 = 0.86;

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p <= 0.0) {
        return from_at(uv);
    }
    if (p >= LAND) {
        return to_at(uv);
    }
    let old = from_at(uv);
    let ground = vec4<f32>(old.rgb * (1.0 - smoothstep(0.0, 0.3, p)), old.a);
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(10, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let t = p + (f32(k) / 9.0 - 0.5) * 0.08 * pct(params.blur);
        let low = (1.0 - out((t - 0.1) / (LAND - 0.1))) * 0.8;
        let at = uv - vec2<f32>(0.0, low);
        let d = (at - vec2<f32>(0.5, 0.52)) / vec2<f32>(0.5, 0.62) / max(pct(params.size), 0.05) * 0.9;
        let seen = (1.0 - smoothstep(1.0 - pct(params.soft) * 0.8, 1.0, length(d))) * step(0.0, at.y);
        let c = to_at(clamp(at, vec2<f32>(0.0), vec2<f32>(1.0)));
        sum += mix(ground, c, seen * smoothstep(0.08, 0.2, p));
    }
    return sum / f32(taps);
}
