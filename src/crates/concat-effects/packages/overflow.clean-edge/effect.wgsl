// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Clean Edge. Drawn for OverFlow.

struct Params { trim: f32, crisp: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = frame.size.y / 1080.0 / frame.size;
    let reach = pct(params.trim) * 20.0;
    // As much there as the barest place within reach of it.
    var least = c.a;
    for (var ring = 1; ring <= 2; ring++) {
        for (var k = 0; k < 12; k++) {
            let w = (f32(k) + 0.5 * f32(ring)) * 0.5235988;
            let at = uv + vec2<f32>(cos(w), sin(w)) * unit * reach * f32(ring) * 0.5;
            // The frame's own edge is not an edge of what is cut out.
            let inside = clamp(at, vec2<f32>(0.0), vec2<f32>(1.0));
            least = min(least, sample(inside).a);
        }
    }
    let half_ = mix(0.5, 0.12, pct(params.crisp));
    let a = smoothstep(0.5 - half_, 0.5 + half_, least);
    return vec4<f32>(c.rgb, min(a, c.a));
}
