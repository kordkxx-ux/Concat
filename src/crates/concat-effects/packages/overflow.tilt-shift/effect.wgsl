// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Focus Blur. Drawn for OverFlow.

struct Params { amount: f32, size: f32, across: f32, down: f32, shape: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let d = (uv - vec2<f32>(params.across, params.down) / 100.0) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let far = select(length(d), abs(d.y), params.shape > 0.5);
    let inner = mix(0.03, 0.6, pct(params.size));
    let r = smoothstep(inner, inner + 0.35, far) * pct(params.amount) * 60.0 * frame.size.y / 1080.0;
    let spin = hash(floor(uv * frame.size), 1.0) * 6.2831853;
    var sum = sample(uv);
    for (var k = 0; k < 28; k++) {
        let f = sqrt((f32(k) + 0.5) / 28.0);
        let w = f32(k) * 2.39996323 + spin;
        sum += sample(fold(uv + vec2<f32>(cos(w), sin(w)) * f * r / frame.size));
    }
    return sum / 29.0;
}
