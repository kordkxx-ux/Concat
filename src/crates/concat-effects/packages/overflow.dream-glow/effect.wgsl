// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Dream Glow. Drawn for OverFlow.

struct Params { amount: f32, radius: f32, light: f32, dark: f32, colour: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = pct(params.amount);
    let reach = mix(6.0, 46.0, pct(params.radius)) * frame.size.y / 1080.0 / frame.size;
    var soft = vec3<f32>(0.0);
    var all = 0.0;
    let spin = hash(floor(uv * frame.size), 3.0) * 6.2831853;
    for (var k = 0; k < 26; k++) {
        let f = (f32(k) + 0.5) / 26.0;
        let t = f32(k) * 2.39996323 + spin;
        let w = 1.0 - 0.75 * f;
        soft += sample(uv + vec2<f32>(cos(t), sin(t)) * sqrt(f) * reach).rgb * w;
        all += w;
    }
    soft = clamp(soft / all, vec3<f32>(0.0), vec3<f32>(1.0));
    let base = clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let lit = soft * soft * (0.5 + 0.8 * pct(params.light)) * (1.0 - 0.6 * smoothstep(0.35, 0.95, luma(soft)));
    var o = vec3<f32>(1.0) - (vec3<f32>(1.0) - mix(base, soft, 0.25)) * (vec3<f32>(1.0) - clamp(lit, vec3<f32>(0.0), vec3<f32>(1.0)));
    let y = luma(o);
    o = o * mix(1.0, smoothstep(0.0, 0.42, y), 0.85 * pct(params.dark));
    let g = luma(o);
    o = vec3<f32>(g) + (o - vec3<f32>(g)) * (0.8 + 0.7 * pct(params.colour));
    return vec4<f32>(mix(c.rgb, max(o, vec3<f32>(0.0)), a), c.a);
}
