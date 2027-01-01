// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Eye Blink. Drawn for OverFlow.

struct Params { blinks: f32, blur: f32, soft: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    // One blink holds the cut; those after it are quicker and half shut.
    let n = params.blinks;
    let g = p * (n + 1.0) * 0.5;
    let first = g < 1.0 || n < 1.5;
    let x = select(fract(g * 2.0 - 2.0), min(g, 1.0), first);
    let half_shut = select(0.72, 1.0, first);
    let shut = pow(sin(clamp(select(x, p, n < 1.5), 0.0, 1.0) * 3.14159265), 0.8) * half_shut;
    let next = select(g >= 0.5, p >= 0.5, n < 1.5);
    let q = (uv - vec2<f32>(0.5)) / unit;
    let soft = mix(0.004, 0.16, pct(params.soft));
    let wide = 0.5 / unit.x;
    let lid = (0.62 + soft) * (1.0 - shut) * (1.25 - 0.55 * (q.x * q.x) / (wide * wide)) - soft * 0.9 * smoothstep(0.6, 1.0, shut);
    let open = smoothstep(-soft, soft, lid - abs(q.y));
    let r = 0.05 * pct(params.blur) * smoothstep(0.05, 0.9, shut);
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < 20; k++) {
        let w = f32(k) * 2.39996 + hash(floor(uv * frame.size), 3.0);
        let at = fold(uv + vec2<f32>(cos(w), sin(w)) * sqrt((f32(k) + 0.5) / 20.0) * r * unit);
        sum += select(from_at(at), to_at(at), next) / 20.0;
    }
    return vec4<f32>(sum.rgb * open * open, mix(1.0, sum.a, open));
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
