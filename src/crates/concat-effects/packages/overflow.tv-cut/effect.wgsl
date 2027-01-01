// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// TV Off. Drawn for OverFlow.

struct Params { glow: f32, lines: f32, dot: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let off = p < 0.5;
    let t = select(1.0 - (p - 0.5) * 2.0, p * 2.0, off);
    // First its height goes, then its width.
    let tall = mix(1.0, 0.004, smoothstep(0.0, 0.62, t) * (2.0 - smoothstep(0.0, 0.62, t)));
    let wide = mix(1.0, select(0.35, 0.004, params.dot > 0.5), pow(smoothstep(0.5, 1.0, t), 1.5));
    let d = (uv - vec2<f32>(0.5)) / vec2<f32>(wide, tall);
    let soft = vec2<f32>(2.0) / (frame.size * vec2<f32>(wide, tall));
    let m = smoothstep(vec2<f32>(0.5) + soft, vec2<f32>(0.5), abs(d));
    let inside = m.x * m.y;
    let at = clamp(d + vec2<f32>(0.5), vec2<f32>(0.0), vec2<f32>(1.0));
    let c = select(to_at(at), from_at(at), off);
    let hot = smoothstep(0.15, 0.75, t);
    let lines = 1.0 - 0.4 * pct(params.lines) * smoothstep(0.0, 0.15, t) * (0.5 + 0.5 * sin(uv.y * 360.0 * 3.14159265));
    var rgb = mix(c.rgb * (1.0 + hot * 1.5) * lines, vec3<f32>(1.1, 1.25, 1.35), hot * 0.85) * inside;
    // The glow about what is left of it.
    let e = max(abs(uv - vec2<f32>(0.5)) - vec2<f32>(wide, tall) * 0.5, vec2<f32>(0.0)) / unit;
    rgb += vec3<f32>(0.35, 0.6, 0.9) * exp(-length(e) * 22.0) * hot * pct(params.glow) * (1.0 - smoothstep(0.93, 1.0, t) * 0.8) * (1.0 - inside);
    return vec4<f32>(rgb, mix(1.0, c.a, (1.0 - hot) * inside));
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    var drawn = from_at(uv);
    if (progress >= 1.0) {
        drawn = to_at(uv);
    } else if (progress > 0.0) {
        drawn = crossing(uv, progress);
    }
    return drawn;
}
