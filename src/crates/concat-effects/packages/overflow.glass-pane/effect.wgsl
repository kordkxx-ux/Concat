// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Liquid Glass. Drawn for OverFlow.

struct Params { amount: f32, x: f32, y: f32, size: f32, ratio: f32, round: f32, bend: f32, frost: f32, split: f32, sway: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// How far `p` is from a box of `reach` with corners rounded by `r`.
fn box_at(p: vec2<f32>, reach: vec2<f32>, r: f32) -> f32 {
    let d = abs(p) - reach + vec2<f32>(r);
    return length(max(d, vec2<f32>(0.0))) + min(max(d.x, d.y), 0.0) - r;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let t = frame.clip_time;
    let sway = vec2<f32>(sin(t * 1.3), cos(t * 1.7)) * 0.05 * pct(params.sway);
    let p = (uv - vec2<f32>(params.x, params.y) / 100.0) / unit - sway;
    // Of the shorter side, so it stays in an upright frame too.
    let tall = 0.5 * max(pct(params.size), 0.01) * min(frame.size.x / frame.size.y, 1.0);
    let reach = vec2<f32>(tall * params.ratio / 100.0, tall);
    let r = min(reach.x, reach.y) * pct(params.round);
    let d = box_at(p, reach, r);
    let e = vec2<f32>(0.002, 0.0);
    let slope = vec2<f32>(box_at(p + e.xy, reach, r) - box_at(p - e.xy, reach, r), box_at(p + e.yx, reach, r) - box_at(p - e.yx, reach, r));
    let way = slope / max(length(slope), 0.0001);
    let rim = clamp(1.0 + d / (min(reach.x, reach.y) * 0.55), 0.0, 1.0);
    let bend = way * rim * rim * rim * tall * 0.9 * pct(params.bend);
    let split = 0.3 * pct(params.split);
    let fog = 0.02 * pct(params.frost);
    var sum = vec3<f32>(0.0);
    for (var k = 0; k < 12; k++) {
        let w = f32(k) * 2.39996;
        let at = vec2<f32>(cos(w), sin(w)) * sqrt((f32(k) + 0.5) / 12.0) * fog;
        sum += vec3<f32>(
            sample(fold(uv + (at - bend * (1.0 + split)) * unit)).r,
            sample(fold(uv + (at - bend) * unit)).g,
            sample(fold(uv + (at - bend * (1.0 - split)) * unit)).b,
        );
    }
    let light = max(dot(way, normalize(vec2<f32>(-0.6, -0.8))), 0.0) + 0.55 * max(dot(way, normalize(vec2<f32>(0.6, 0.8))), 0.0);
    let line = smoothstep(0.011, 0.003, abs(d + 0.006));
    let glass = sum / 12.0 * 1.04 + vec3<f32>(0.03) + vec3<f32>(0.85) * light * line + vec3<f32>(0.16) * light * pow(rim, 4.0);
    let inside = smoothstep(0.0015, -0.0015, d);
    let shade = 0.4 * exp(-max(box_at(p - vec2<f32>(0.0, 0.015), reach, r), 0.0) * 22.0);
    let rgb = mix(c.rgb * (1.0 - shade), glass, inside);
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
