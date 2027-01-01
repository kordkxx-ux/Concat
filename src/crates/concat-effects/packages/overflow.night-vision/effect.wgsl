// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Night Vision. Drawn for OverFlow.

struct Params { amount: f32, gain: f32, noise: f32, scope: f32, glow: f32, tone: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let wide = frame.size.x / frame.size.y;
    let unit = vec2<f32>(1.0 / wide, 1.0);
    let q = (uv - vec2<f32>(0.5)) / unit;
    var halo = 0.0;
    for (var k = 0; k < 16; k++) {
        let w = f32(k) * 2.39996;
        halo += max(luma(sample(uv + vec2<f32>(cos(w), sin(w)) * sqrt((f32(k) + 0.5) / 16.0) * 0.035 * unit).rgb) - 0.55, 0.0) / 16.0;
    }
    let l = max(luma(c.rgb), 0.0);
    let gain = mix(0.8, 2.2, pct(params.gain));
    var v = 1.0 - exp(-l * gain * 1.2) + halo * 2.0 * pct(params.glow);
    let beat = floor(frame.time * 24.0);
    let px = floor(uv * frame.size / max(frame.size.y / 540.0, 1.0));
    v += (hash(px, beat) - 0.5) * 0.45 * pct(params.noise);
    v = v * (0.94 + 0.06 * sin(uv.y * 540.0 * 3.14159)) * (0.97 + 0.03 * hash(vec2<f32>(beat, 1.0), 2.0));
    let scope = i32(params.scope + 0.5);
    if (scope == 1 || scope == 3) {
        v = v * smoothstep(0.5, 0.44, length(q));
    } else if (scope == 2) {
        let off = min(wide * 0.2, 0.34);
        v = v * max(smoothstep(0.46, 0.41, length(q - vec2<f32>(off, 0.0))), smoothstep(0.46, 0.41, length(q + vec2<f32>(off, 0.0))));
    } else {
        v = v * (1.0 - 0.6 * smoothstep(0.35, 0.95, length(q)));
    }
    if (scope == 3) {
        let a = abs(q);
        let hair = step(min(a.x, a.y), 0.0012) * step(0.03, max(a.x, a.y)) * step(max(a.x, a.y), 0.44);
        let post = step(min(a.x, a.y), 0.005) * step(0.24, max(a.x, a.y)) * step(max(a.x, a.y), 0.44);
        v = v * (1.0 - max(hair, post));
    }
    let tone = i32(params.tone + 0.5);
    var ink = vec3<f32>(0.3, 1.0, 0.38);
    if (tone == 1) {
        ink = vec3<f32>(0.9, 0.97, 1.0);
    } else if (tone == 2) {
        ink = vec3<f32>(1.0, 0.7, 0.25);
    }
    v = max(v, 0.0);
    let rgb = ink * v + vec3<f32>(0.5) * smoothstep(0.85, 1.4, v);
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
