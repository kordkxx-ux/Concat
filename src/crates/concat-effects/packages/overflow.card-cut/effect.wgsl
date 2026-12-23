// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Card Cut. Drawn for OverFlow.

struct Params { size: f32, dim: f32, blur: f32, way: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// The way in: quick, and soft at the end.
fn out(x: f32) -> f32 {
    let y = 1.0 - clamp(x, 0.0, 1.0);
    return 1.0 - y * y * y;
}

// The beat falls here: put this much of the transition before the cut.
const LAND: f32 = 0.8;

// The card's middle, away from the frame's, and its size.
fn card(p: f32) -> vec3<f32> {
    let way = i32(params.way + 0.5);
    let axis = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), way > 1) * select(1.0, -1.0, way == 1 || way == 2);
    let small = pct(params.size);
    let come = out(p / 0.42);
    let open = clamp((p - LAND + 0.12) / 0.12, 0.0, 1.0);
    let wait = small * (1.0 + 0.06 * p);
    let grown = mix(wait, 1.0, open * open * (3.0 - 2.0 * open));
    let settle = 1.0 + 0.07 * (1.0 - out((p - LAND) / (1.0 - LAND))) * step(LAND, p);
    return vec3<f32>(axis * (1.0 - come) * (0.5 + small * 0.6), grown * settle);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p <= 0.0) {
        return from_at(uv);
    }
    if (p >= 1.0) {
        return to_at(uv);
    }
    var sum = vec4<f32>(0.0);
    let shade = 1.0 - pct(params.dim) * smoothstep(0.0, 0.5, p);
    // Without blur every tap is the same one.
    let taps = select(10, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let c = card(p + (f32(k) / 9.0 - 0.5) * 0.09 * pct(params.blur));
        let at = (uv - vec2<f32>(0.5) - c.xy) / c.z + vec2<f32>(0.5);
        let inside = all(at >= vec2<f32>(0.0)) && all(at <= vec2<f32>(1.0));
        if (inside) {
            sum += to_at(at);
        } else {
            let old = from_at(uv);
            sum += vec4<f32>(old.rgb * shade, old.a);
        }
    }
    return sum / f32(taps);
}
