// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// White Hit. Drawn for OverFlow.

struct Params { strength: f32, fade: f32, zoom: f32, colour: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// The cut is at the very start: this is the light that comes with it.
const LAND: f32 = 0.06;

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p < LAND) {
        return from_at(uv);
    }
    let x = (p - LAND) / (1.0 - LAND);
    let left = pow(1.0 - x, 2.0);
    let zoom = 1.0 + 0.18 * pct(params.zoom) * left * left;
    let c = to_at((uv - vec2<f32>(0.5)) / zoom + vec2<f32>(0.5));
    let half_life = 0.12 + 0.5 * pct(params.fade);
    let e = pct(params.strength) * exp2(-x / half_life) * smoothstep(1.0, 0.75, x);
    let pick = i32(params.colour + 0.5);
    let ink = select(select(vec3<f32>(1.0), vec3<f32>(0.75, 0.02, 0.02), pick == 1), vec3<f32>(0.0), pick == 2);
    return vec4<f32>(mix(c.rgb, ink, min(e * 1.15, 1.0)), c.a);
}
