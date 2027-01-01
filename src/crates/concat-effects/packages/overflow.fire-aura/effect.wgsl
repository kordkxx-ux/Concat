// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Fire Aura. Drawn for OverFlow.

struct Params { amount: f32, height: f32, hue: f32, speed: f32, rough: f32, glow: f32, tint: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Smooth noise over a plane, 0..1.
fn cloud(p: vec2<f32>, seed: f32) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (vec2<f32>(3.0) - 2.0 * f);
    let a = hash(i, seed);
    let b = hash(i + vec2<f32>(1.0, 0.0), seed);
    let c = hash(i + vec2<f32>(0.0, 1.0), seed);
    let d = hash(i + vec2<f32>(1.0, 1.0), seed);
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

// Four sizes of it laid over one another.
fn billow(p: vec2<f32>, seed: f32) -> f32 {
    return cloud(p, seed) * 0.5 + cloud(p * 2.03 + vec2<f32>(7.1, 3.7), seed) * 0.27 + cloud(p * 4.1 + vec2<f32>(1.9, 8.3), seed) * 0.15 + cloud(p * 8.3, seed) * 0.08;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let q = uv / unit;
    let t = frame.time * mix(0.5, 4.0, pct(params.speed));
    let tall = mix(0.04, 0.34, pct(params.height));
    let n = billow(vec2<f32>(q.x * 9.0, q.y * 4.5 + t * 1.6), 2.0);
    let lean = (cloud(vec2<f32>(q.x * 4.0, q.y * 3.0 + t), 6.0) - 0.5) * tall * 1.1;
    var heat = 0.0;
    var halo = 0.0;
    for (var k = 0; k < 20; k++) {
        let f = (f32(k) + 0.5) / 20.0;
        // Three rays down and out: a flame is above what burns.
        let side = f32(k % 3 - 1) * 0.5;
        let at = sample(uv + vec2<f32>((side * tall * 0.55 + lean) * f, f * tall) * unit);
        let inside = at.a * step(0.0, 1.0 - uv.y - f * tall);
        heat = max(heat, inside * (1.0 - f));
        let w = f32(k) * 2.39996;
        halo += sample(uv + vec2<f32>(cos(w), sin(w)) * sqrt(f) * 0.13 * unit).a / 20.0;
    }
    let tongue = clamp((heat - n * mix(0.25, 0.95, pct(params.rough))) * 2.6, 0.0, 1.0);
    let base = hue(params.hue / 360.0);
    let fire = mix(base * 0.75, mix(hue(params.hue / 360.0 + 0.09), vec3<f32>(1.0), 0.45) * 1.25, tongue * tongue);
    let a = pct(params.amount);
    let m = clamp(tongue * 1.6, 0.0, 1.0) * a;
    let h = halo * 0.9 * pct(params.glow) * a;
    let over = (m + h * (1.0 - m)) * (1.0 - c.a);
    // The rim of the figure takes the light of it.
    let rim = (1.0 - smoothstep(0.35, 0.95, halo)) * pct(params.tint) * a;
    let lit = c.rgb + base * (rim * 1.3 + 0.12 * pct(params.tint) * a * n);
    let ink = (fire * m + base * h * (1.0 - m)) / max(m + h * (1.0 - m), 0.0001);
    let o = c.a + over;
    return vec4<f32>((lit * c.a + ink * over) / max(o, 0.0001), o);
}
