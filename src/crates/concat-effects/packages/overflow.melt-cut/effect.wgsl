// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Meltdown. Drawn for OverFlow.

struct Params { width: f32, rough: f32, stretch: f32, shine: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// Smooth noise over a plane, 0..1.
fn cloud(p: vec2<f32>, seed: f32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash(i, seed);
    let b = hash(i + vec2<f32>(1.0, 0.0), seed);
    let c = hash(i + vec2<f32>(0.0, 1.0), seed);
    let d = hash(i + vec2<f32>(1.0, 1.0), seed);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let x = uv.x / unit.x;
    let n = mix(42.0, 7.0, pct(params.width));
    let uneven = (cloud(vec2<f32>(x * n, 1.0), 2.0) * 0.65 + cloud(vec2<f32>(x * n * 0.31, 2.0), 3.0) * 0.5) * pct(params.rough);
    let t = max(p * (1.0 + 1.1 * pct(params.rough)) - (1.15 * pct(params.rough) - uneven) * 0.95, 0.0);
    let down = t * t * 1.25 + max(p - 0.8, 0.0) * 6.0 * p;
    let d = uv.y - down;
    // What has run hangs on above, pulled out long.
    let pull = 1.0 + 1.6 * pct(params.stretch) * min(down * 2.0, 1.0);
    let at = vec2<f32>(uv.x, clamp(d / pull, 0.0, 1.0));
    let old = from_at(at);
    let e = 1.5 / frame.size.y;
    let on = smoothstep(-e, e, d);
    let wet = pct(params.shine) * min(down * 8.0, 1.0);
    let rim = smoothstep(0.03, 0.0, d) * on;
    let shade = 1.0 - 0.45 * wet * smoothstep(-0.07, 0.0, d);
    return mix(vec4<f32>(to_at(uv).rgb * shade, to_at(uv).a), vec4<f32>(old.rgb * (1.0 + 0.5 * wet * rim) + vec3<f32>(0.25) * wet * rim * smoothstep(0.35, 0.65, cloud(vec2<f32>(x * n * 2.0, 5.0), 6.0)), old.a), on);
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
