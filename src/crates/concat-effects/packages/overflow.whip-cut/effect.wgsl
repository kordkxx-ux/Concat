// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Mirror Whip. Drawn for OverFlow.

struct Params { way: f32, far: f32, blur: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn thrown(p: f32) -> f32 {
    // Gathers speed up to the cut, and brakes hard after it.
    if (p < 0.5) {
        let x = p * 2.0;
        return x * x * x;
    }
    let y = 1.0 - (p - 0.5) * 2.0;
    return -y * y * y;
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p <= 0.0) {
        return from_at(uv);
    }
    if (p >= 1.0) {
        return to_at(uv);
    }
    let way = i32(params.way + 0.5);
    let axis = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), way < 2) * select(1.0, -1.0, way == 1 || way == 3);
    let far = params.far / 100.0;
    let side = p < 0.5;
    var sum = vec4<f32>(0.0);
    // Each point its own start along the smear, so no comb shows in it.
    let own = hash(floor(uv * frame.size), 5.0);
    // Without blur every tap is the same one.
    let taps = select(20, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        var t = p + ((f32(k) + own) / 20.0 - 0.5) * 0.16 * pct(params.blur);
        t = select(clamp(t, 0.5, 1.0), clamp(t, 0.0, 0.4999), side);
        let at = fold(uv + axis * thrown(t) * far);
        if (side) {
            sum += from_at(at);
        } else {
            sum += to_at(at);
        }
    }
    return sum / f32(taps);
}
