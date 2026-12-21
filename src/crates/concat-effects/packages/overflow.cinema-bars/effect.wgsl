// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Black Bars. Drawn for OverFlow.

struct Params { size: f32, slide: f32, slant: f32, side: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    var x = 1.0;
    if (params.slide > 0.5) {
        x = clamp(frame.clip_time * 30.0 / params.slide, 0.0, 1.0);
        x = 1.0 - pow(1.0 - x, 3.0);
    }
    let d = (uv - vec2<f32>(0.5)) * frame.size;
    let t = radians(params.slant);
    let turned = vec2<f32>(d.x * cos(t) + d.y * sin(t), d.y * cos(t) - d.x * sin(t));
    let sideways = params.side > 0.5;
    let half_size = select(frame.size.y, frame.size.x, sideways) * 0.5;
    let at = abs(select(turned.y, turned.x, sideways));
    let open = half_size * (1.0 - pct(params.size) * x);
    let bar = smoothstep(open - 0.75, open + 0.75, at) * step(0.001, pct(params.size) * x);
    return vec4<f32>(c.rgb * (1.0 - bar), max(c.a, bar));
}
