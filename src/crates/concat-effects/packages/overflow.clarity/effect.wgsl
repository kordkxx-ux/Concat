// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Clarity. Drawn for OverFlow.

struct Params { clarity: f32, dehaze: f32, vibrance: f32, grain: f32 }

/// How wide the picture is spread, as a share of its height.
const SIGMA: f32 = 0.022;
/// Taps either side, out to three sigmas.
const TAPS: i32 = 14;

fn spot(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    return vec4<f32>(clamp(c.rgb, vec3<f32>(0.0), vec3<f32>(1.0)) * c.a, c.a);
}

fn across(uv: vec2<f32>) -> vec4<f32> {
    let reach = SIGMA * frame.size.y / frame.size.x * 3.0;
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = -TAPS; i <= TAPS; i++) {
        let f = f32(i) / f32(TAPS);
        let w = exp(-f * f * 4.5);
        sum += spot(vec2<f32>(clamp(uv.x + f * reach, 0.0, 1.0), uv.y)) * w;
        total += w;
    }
    return sum / total;
}

fn down(uv: vec2<f32>) -> vec4<f32> {
    var sum = vec4<f32>(0.0);
    var total = 0.0;
    for (var i = -TAPS; i <= TAPS; i++) {
        let f = f32(i) / f32(TAPS);
        let w = exp(-f * f * 4.5);
        sum += across_at(vec2<f32>(uv.x, clamp(uv.y + f * SIGMA * 3.0, 0.0, 1.0))) * w;
        total += w;
    }
    return sum / total;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let wide = down_at(uv);
    let about = wide.rgb / max(wide.a, 1e-4);
    var d = c.rgb;

    // Haze is a veil of even light: what the darkest channel about a pixel
    // never falls under. Taken off, and the rest spread back over the range.
    let haze = params.dehaze / 100.0;
    let veil = min(min(about.r, about.g), about.b);
    let off = max(haze, 0.0) * veil * 0.75;
    let on = max(-haze, 0.0) * 0.35;
    d = (d - vec3<f32>(off)) / (1.0 - off);
    d = mix(d, vec3<f32>(0.82), on);

    // What stands out from about it made to stand out more, the most in the
    // middle of the range, so that black and white stay where they are.
    let level = luma(d);
    let middle = clamp(1.0 - abs(2.0 * level - 1.0), 0.0, 1.0);
    let stands = clamp(luma(c.rgb) - luma(about), -0.35, 0.35);
    let push = stands * params.clarity / 100.0 * sqrt(middle);
    d = select(d + vec3<f32>(push), d * (max(level + push, 0.0) / max(level, 1e-3)), level > 0.02);

    // The duller a colour the more it is given, and skin the least.
    let y = luma(d);
    let dull = 1.0 - clamp(chroma_of(d) * 1.4, 0.0, 1.0);
    let more = params.vibrance / 100.0 * mix(1.0, 0.45, skin_mask(d));
    d = vec3<f32>(y) + (d - vec3<f32>(y)) * (1.0 + more * select(0.9 * (1.0 - 0.5 * dull), 1.4 * dull, more > 0.0));

    d += grain_at(uv, params.grain / 100.0 * 0.22) * (0.35 + 0.65 * middle);
    let o = max(d, vec3<f32>(0.0));
    let still = params.clarity == 0.0 && params.dehaze == 0.0 && params.vibrance == 0.0 && params.grain == 0.0;
    return vec4<f32>(select(o, c.rgb, still), c.a);
}
