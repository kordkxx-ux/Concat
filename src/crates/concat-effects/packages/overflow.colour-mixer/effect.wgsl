// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Colour Mixer. Drawn for OverFlow.
//
// The wheel of hues is cut into eight, and every hue is shared between the
// two it lies between, so the shares of any hue add up to one and no seam
// shows where one colour ends. A grey has no hue: the less colour there is,
// the less is done to it.

struct Params {
    red_h: f32, red_s: f32, red_l: f32,
    orange_h: f32, orange_s: f32, orange_l: f32,
    yellow_h: f32, yellow_s: f32, yellow_l: f32,
    green_h: f32, green_s: f32, green_l: f32,
    aqua_h: f32, aqua_s: f32, aqua_l: f32,
    blue_h: f32, blue_s: f32, blue_l: f32,
    purple_h: f32, purple_s: f32, purple_l: f32,
    magenta_h: f32, magenta_s: f32, magenta_l: f32,
}

/// How much of `hue` belongs to the colour at `centre`, whose neighbours are
/// `before` degrees back and `after` degrees on.
fn share(hue: f32, centre: f32, before: f32, after: f32) -> f32 {
    let away = fract((hue - centre) / 360.0 + 0.5) * 360.0 - 180.0;
    return 1.0 - smoothstep(0.0, 1.0, select(-away / before, away / after, away > 0.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let hue = hue_of(c.rgb);
    var moved = vec3<f32>(0.0);
    moved += share(hue, 0.0, 45.0, 30.0) * vec3<f32>(params.red_h, params.red_s, params.red_l);
    moved += share(hue, 30.0, 30.0, 30.0) * vec3<f32>(params.orange_h, params.orange_s, params.orange_l);
    moved += share(hue, 60.0, 30.0, 60.0) * vec3<f32>(params.yellow_h, params.yellow_s, params.yellow_l);
    moved += share(hue, 120.0, 60.0, 60.0) * vec3<f32>(params.green_h, params.green_s, params.green_l);
    moved += share(hue, 180.0, 60.0, 45.0) * vec3<f32>(params.aqua_h, params.aqua_s, params.aqua_l);
    moved += share(hue, 225.0, 45.0, 45.0) * vec3<f32>(params.blue_h, params.blue_s, params.blue_l);
    moved += share(hue, 270.0, 45.0, 45.0) * vec3<f32>(params.purple_h, params.purple_s, params.purple_l);
    moved += share(hue, 315.0, 45.0, 45.0) * vec3<f32>(params.magenta_h, params.magenta_s, params.magenta_l);

    let top = max(max(c.r, c.g), c.b);
    let held = smoothstep(0.03, 0.25, chroma_of(c.rgb) / max(top, 0.05));
    moved = clamp(moved, vec3<f32>(-100.0), vec3<f32>(100.0)) / 100.0 * held;

    // The hue turned round the wheel with its brightness kept, up to 45
    // degrees: as far as the next colour.
    let level = luma(c.rgb);
    let low = min(min(c.r, c.g), c.b);
    let turned = fract((hue + moved.x * 45.0) / 360.0);
    let pure = clamp(abs(fract(vec3<f32>(turned) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
    var o = vec3<f32>(low) + pure * (top - low);
    o = select(c.rgb, o + vec3<f32>(level - luma(o)), moved.x != 0.0);

    // Saturation from none to twice and a half, brightness a stop and a half
    // of the display's each way.
    let y = luma(o);
    let rich = select(1.0 + moved.y, 1.0 + 1.5 * moved.y, moved.y > 0.0);
    o = vec3<f32>(y) + (o - vec3<f32>(y)) * rich;
    o = o * exp2(moved.z * 0.75);
    return vec4<f32>(select(c.rgb, max(o, vec3<f32>(0.0)), any(moved != vec3<f32>(0.0))), c.a);
}
