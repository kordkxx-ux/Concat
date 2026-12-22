// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Frame Repeat. Drawn for OverFlow.

struct Params { frames: f32, times: f32, length: f32, kick: f32, flash: f32, split: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let f = floor(max(frame.clip_time, 0.0) * 30.0 + 0.001);
    if (params.times < 1.5 || (params.length > 0.5 && f >= params.length)) {
        return sample(uv);
    }
    let piece = max(floor(params.frames + 0.5), 1.0);
    let times = floor(params.times + 0.5);
    let shown = floor(f / piece);
    // Which showing of its piece this is, from none to one.
    let turn = (shown - times * floor(shown / times)) / max(times - 1.0, 1.0);
    let at = vec2<f32>(0.5) + (uv - vec2<f32>(0.5)) / (1.0 + 0.45 * pct(params.kick) * turn);
    let lag = (at - vec2<f32>(0.5)) * 0.06 * pct(params.split) * turn;
    var c = sample(at);
    if (params.split > 0.5) {
        c = vec4<f32>(sample(fold(at + lag)).r, c.g, sample(fold(at - lag)).b, c.a);
    }
    let lit = pct(params.flash) * (1.0 - turn) * step(f - floor(f / piece / times) * piece * times, 1.5);
    return vec4<f32>(mix(c.rgb, max(c.rgb, vec3<f32>(1.0)) * c.a, lit), c.a);
}
