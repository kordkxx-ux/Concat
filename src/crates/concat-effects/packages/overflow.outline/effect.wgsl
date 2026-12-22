// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Outline. Drawn for OverFlow.

struct Params { amount: f32, width: f32, glow: f32, hue: f32, tint: f32, rainbow: f32, gap: f32, flicker: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = frame.size.y / 1080.0 / frame.size;
    let wide = mix(2.0, 26.0, pct(params.width));
    let gap = pct(params.gap) * 18.0;
    let reach = gap + wide + 60.0 * pct(params.glow);
    var line = 0.0;
    var halo = 0.0;
    for (var ring = 1; ring <= 5; ring++) {
        for (var k = 0; k < 16; k++) {
            let w = (f32(k) + 0.5 * f32(ring)) * 0.39269908;
            let d = vec2<f32>(cos(w), sin(w));
            let near = sample(uv + d * unit * (gap + wide * f32(ring) / 5.0)).a;
            line = max(line, near);
            let far = sample(uv + d * unit * reach * f32(ring) / 5.0).a;
            halo += far * (1.0 - f32(ring) / 6.0);
        }
    }
    halo = clamp(halo / 26.0, 0.0, 1.0);
    if (gap > 0.5) {
        var inner = 0.0;
        for (var k = 0; k < 16; k++) {
            let w = f32(k) * 0.39269908;
            inner = max(inner, sample(uv + vec2<f32>(cos(w), sin(w)) * unit * gap).a);
        }
        line *= 1.0 - inner;
    }
    let turn = params.hue / 360.0 + pct(params.rainbow) * (uv.y * 0.9 + uv.x * 0.6 + frame.clip_time * 0.6);
    let ink = mix(vec3<f32>(1.0), hue(turn), max(pct(params.tint), pct(params.rainbow)));
    let live = 1.0 - pct(params.flicker) * step(0.5, hash(vec2<f32>(floor(frame.clip_time * 15.0), 1.0), 1.0));
    let a = pct(params.amount) * live;
    let drawn = clamp(smoothstep(0.35, 0.65, line) + halo * pct(params.glow) * 1.5, 0.0, 1.0) * a;
    let over = c.a + drawn * (1.0 - c.a);
    let rgb = (c.rgb * c.a + ink * drawn * (1.0 - c.a)) / max(over, 0.0001);
    return vec4<f32>(rgb, over);
}
