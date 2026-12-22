// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Impact Frame. Drawn for OverFlow.

struct Params { amount: f32, length: f32, contrast: f32, lines: f32, look: f32, hue: f32, tint: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let at = floor(frame.clip_time * 30.0 + 0.01);
    if (at >= params.length) {
        return c;
    }
    let y = luma(c.rgb);
    let k = mix(2.0, 26.0, pct(params.contrast));
    var v = clamp((y - 0.42) * k + 0.5, 0.0, 1.0);
    let d = (uv - vec2<f32>(0.5)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let ray = hash(vec2<f32>(floor((atan2(d.y, d.x) / 6.2831853 + 0.5) * 140.0), at), 1.0);
    let on = step(0.72, ray) * smoothstep(0.25, 0.5, length(d) + ray * 0.1) * pct(params.lines);
    v = mix(v, 1.0, on);
    let odd = at + params.look - 2.0 * floor((at + params.look) * 0.5);
    v = mix(1.0 - v, v, odd);
    let ink = mix(vec3<f32>(1.0), hue(params.hue / 360.0), pct(params.tint));
    return vec4<f32>(mix(c.rgb, v * ink, pct(params.amount)), c.a);
}
