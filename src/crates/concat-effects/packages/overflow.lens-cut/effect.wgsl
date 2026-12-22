// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Lens. Drawn for OverFlow.

struct Params { rim: f32, bulge: f32, across: f32, down: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p <= 0.0) {
        return from_at(uv);
    }
    if (p >= 1.0) {
        return to_at(uv);
    }
    let ratio = frame.size.x / frame.size.y;
    let middle = vec2<f32>(params.across, params.down) / 100.0;
    let d = (uv - middle) * vec2<f32>(ratio, 1.0);
    // Opens fast, hangs, then goes.
    let first = 1.0 - pow(1.0 - clamp(p / 0.55, 0.0, 1.0), 3.0);
    let last = pow(clamp((p - 0.62) / 0.38, 0.0, 1.0), 2.4);
    let r = 0.36 * min(ratio, 1.0) * 1.25 * first + 1.9 * max(ratio, 1.0) * last;
    let at = length(d);
    let inside = clamp(at / max(r, 1e-4), 0.0, 1.0);
    let bend = 1.0 - 0.35 * pct(params.bulge) * (1.0 - last) * (1.0 - inside * inside);
    let fresh = to_at(middle + (uv - middle) * bend);
    let old = from_at((uv - vec2<f32>(0.5)) / (1.0 + 0.12 * p) + vec2<f32>(0.5));
    let on = 1.0 - smoothstep(r - 0.004, r + 0.004, at);
    let c = mix(old, fresh, on);
    let wide = 0.05 * (0.4 + first);
    let rim = pct(params.rim) * (1.0 - smoothstep(0.0, wide, abs(at - r))) * (1.0 - last);
    return vec4<f32>(c.rgb * (1.0 - rim), c.a);
}
