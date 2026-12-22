// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Pixel Sort. Drawn for OverFlow.

struct Params { amount: f32, threshold: f32, reach: f32, angle: f32, shimmer: f32, settle: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// One at the start of the clip, gone after `frames` thirtieths of a
// second; held at one the whole way when there are none.
fn settle(t: f32, frames: f32) -> f32 {
    if (frames < 0.5) {
        return 1.0;
    }
    let x = clamp(1.0 - max(t, 0.0) * 30.0 / frames, 0.0, 1.0);
    return x * x;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = pct(params.amount) * settle(frame.clip_time, params.settle);
    let w = radians(params.angle);
    let way = vec2<f32>(cos(w) * frame.size.y / frame.size.x, sin(w));
    let side = vec2<f32>(-sin(w) * frame.size.y / frame.size.x, cos(w));
    let lane = floor(dot(uv * frame.size, vec2<f32>(-sin(w), cos(w))) / max(frame.size.y / 540.0, 1.0));
    let q = floor(frame.clip_time * 12.0) * step(0.01, params.shimmer);
    let reach = (0.12 + 0.88 * hash(vec2<f32>(lane, q), 3.0)) * pct(params.reach) * 0.55 * a;
    let limit = mix(0.15, 0.95, pct(params.threshold));
    var best = c;
    var most = luma(c.rgb);
    for (var k = 1; k <= 28; k++) {
        let f = f32(k) / 28.0;
        let s = sample(fold(uv - way * reach * f + side * 0.0));
        let y = luma(s.rgb);
        // A run ends where the picture falls under the threshold.
        if (y < limit * 0.6 && f > 0.25) {
            break;
        }
        let worth = y * (1.0 - 0.55 * f);
        if (y > limit && worth > most) {
            most = worth;
            best = s;
        }
    }
    return vec4<f32>(mix(c.rgb, best.rgb, min(a * 1.4, 1.0)), c.a);
}
