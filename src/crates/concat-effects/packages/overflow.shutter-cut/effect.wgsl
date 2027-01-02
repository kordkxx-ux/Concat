// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Camera Shutter. Drawn for OverFlow.

struct Params { blades: f32, turn: f32, flash: f32, metal: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let q = (uv - vec2<f32>(0.5)) / unit;
    let x = 1.0 - abs(p - 0.5) * 2.0;
    let far = length(vec2<f32>(0.5) / unit) * 1.12;
    let shut = smoothstep(0.0, 0.86, x);
    let r = far * (1.0 - shut);
    let spin = (p - 0.5) * 2.4 * pct(params.turn);
    let wedge = 6.2831853 / params.blades;
    // How far past each blade's edge: the nearest edge is the hole's.
    var least = 1000.0;
    var which = 0.0;
    for (var k = 0; k < 10; k++) {
        if (f32(k) >= params.blades) {
            break;
        }
        let w = f32(k) * wedge + spin;
        let d = r - dot(q, vec2<f32>(cos(w), sin(w)));
        which = select(which, f32(k), d < least);
        least = min(least, d);
    }
    let soft = 1.5 / frame.size.y;
    let open = smoothstep(-soft, soft, least);
    let w = which * wedge + spin;
    let along = dot(q, vec2<f32>(-sin(w), cos(w)));
    let steel = vec3<f32>(0.012, 0.013, 0.016) * (1.0 + 2.5 * hash(vec2<f32>(which, 1.0), 2.0)) + vec3<f32>(0.1, 0.11, 0.13) * pct(params.metal) * (exp(least * 26.0) * 0.8 + 0.25 * smoothstep(-0.5, 0.5, along));
    let c = select(from_at(uv), to_at(uv), p >= 0.5);
    let flash = pct(params.flash) * smoothstep(0.5, 0.56, p) * exp(-max(p - 0.54, 0.0) * 14.0);
    let rgb = mix(steel, c.rgb * (1.0 + flash * 3.0) + vec3<f32>(flash * 0.7), open);
    return vec4<f32>(rgb, mix(1.0, c.a, open));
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
