// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Elastic Push. Drawn for OverFlow.

struct Params { way: f32, spring: f32, stretch: f32, blur: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// How far the push has come at `p`: past one, and back to it.
fn pushed(p: f32) -> f32 {
    let t = clamp(p, 0.0, 1.0);
    let s = pct(params.spring);
    let swing = exp(-7.0 * t) * cos(t * mix(3.0, 17.0, s));
    // What is left of the swing at the end is taken off all along.
    let end = exp(-7.0) * cos(mix(3.0, 17.0, s));
    return 1.0 - swing + end * t;
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let way = i32(params.way + 0.5);
    let axis = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), way < 2) * select(1.0, -1.0, way == 0 || way == 2);

    var sum = vec4<f32>(0.0);
    let own = hash(floor(uv * frame.size), 5.0);
    let taps = select(16, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let t = p + ((f32(k) + own) / 16.0 - 0.5) * 0.06 * pct(params.blur) * step(0.5, params.blur) * (1.0 - p) * min(p * 12.0, 1.0);
        let far = pushed(t);
        let fast = clamp((pushed(t + 0.01) - pushed(t - 0.01)) * 12.0, -1.0, 1.0);
        let d = (uv - vec2<f32>(0.5)) * (vec2<f32>(1.0) - abs(axis) * 0.35 * abs(fast) * pct(params.stretch) * (1.0 - p)) + vec2<f32>(0.5) - axis * far;
        // The shot it is in by where it falls: the last, or the one behind it.
        let run = dot(d - vec2<f32>(0.5), axis) + 0.5;
        sum += select(from_at(fold(d)), to_at(fold(d + axis)), run < 0.0);
    }
    return sum / f32(taps);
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
