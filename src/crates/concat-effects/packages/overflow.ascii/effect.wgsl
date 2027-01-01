// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// ASCII. Drawn for OverFlow.

struct Params { amount: f32, size: f32, ink: f32, ground: f32, contrast: f32, live: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn glyph(level: f32, at: vec2<f32>) -> f32 {
    var ramp = array<u32, 12>(0u, 4194304u, 4194432u, 14336u, 145536u, 459200u, 18157905u, 15255086u, 18415153u, 11512810u, 32429998u, 33423231u);
    let which = ramp[u32(clamp(level, 0.0, 0.999) * 12.0)];
    let x = u32(clamp(at.x * 6.0, 0.0, 5.0));
    let y = u32(clamp(at.y * 7.0, 0.0, 6.0));
    let on = f32((which >> (min(y, 5u) * 5u + min(x, 4u))) & 1u);
    return on * step(f32(x), 4.5) * step(f32(y), 5.5);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let tall = mix(10.0, 54.0, pct(params.size)) * frame.size.y / 1080.0;
    let cell = vec2<f32>(tall * 0.66, tall);
    let b = floor(uv * frame.size / cell);
    var mean = vec4<f32>(0.0);
    for (var k = 0; k < 9; k++) {
        let at = (vec2<f32>(f32(k % 3), f32(k / 3)) + vec2<f32>(0.5)) / 3.0;
        mean += sample((b + at) * cell / frame.size) / 9.0;
    }
    let roll = hash(b, floor(frame.clip_time * 12.0)) - 0.5;
    let l = clamp((luma(mean.rgb) - 0.5) * mix(0.7, 2.0, pct(params.contrast)) + 0.5 + roll * 0.5 * pct(params.live), 0.0, 1.0);
    let on = glyph(l, fract(uv * frame.size / cell));
    let pick = i32(params.ink + 0.5);
    var ink = mean.rgb * 1.25 + vec3<f32>(0.06);
    if (pick == 1) {
        ink = vec3<f32>(0.25, 1.0, 0.4) * (0.35 + 0.75 * l);
    } else if (pick == 2) {
        ink = vec3<f32>(0.4 + 0.6 * l);
    } else if (pick == 3) {
        ink = vec3<f32>(1.0, 0.68, 0.18) * (0.35 + 0.75 * l);
    } else if (pick == 4) {
        ink = vec3<f32>(0.55, 0.85, 1.0) * (0.35 + 0.75 * l);
    }
    let rgb = mix(mean.rgb * (1.0 - pct(params.ground)), ink, on);
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
