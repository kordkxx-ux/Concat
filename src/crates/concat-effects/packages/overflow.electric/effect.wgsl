// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Electric Outline. Drawn for OverFlow.

struct Params { amount: f32, hue: f32, jag: f32, width: f32, glow: f32, speed: f32, arcs: f32 }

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

// One on the line where the cutout ends, falling off `r` to either side.
fn border(uv: vec2<f32>, r: vec2<f32>) -> f32 {
    var sum = 0.0;
    for (var k = 0; k < 8; k++) {
        let w = f32(k) * 0.78539816;
        sum += sample(uv + vec2<f32>(cos(w), sin(w)) * r).a;
    }
    let m = sum / 8.0;
    return 4.0 * m * (1.0 - m);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let q = uv / unit;
    let beat = floor(frame.time * params.speed);
    let r = mix(0.0025, 0.011, pct(params.width)) * unit;
    let jag = 0.07 * pct(params.jag);
    var line = 0.0;
    var halo = 0.0;
    for (var k = 0; k < 4; k++) {
        if (f32(k) >= params.arcs) {
            break;
        }
        let s = f32(k) * 7.0 + beat * 0.618;
        let big = vec2<f32>(cloud(q * 9.0 + vec2<f32>(s, 0.0), 1.0), cloud(q * 9.0 + vec2<f32>(0.0, s), 2.0)) - vec2<f32>(0.5);
        let fine = vec2<f32>(cloud(q * 34.0 + vec2<f32>(s, 3.0), 3.0), cloud(q * 34.0 + vec2<f32>(5.0, s), 4.0)) - vec2<f32>(0.5);
        let p = uv + (big + fine * 0.5) * jag * (0.4 + 0.35 * f32(k)) * unit;
        // Broken here and there, and elsewhere the next moment.
        let live = smoothstep(0.3, 0.55, cloud(q * 3.5 + vec2<f32>(s * 1.7, s), 5.0));
        let e = border(p, r);
        line = max(line, smoothstep(0.35, 0.9, e) * live);
        halo = max(halo, border(p, r * 5.0) * (0.3 + 0.7 * live));
    }
    let tone = hue(params.hue / 360.0);
    let a = pct(params.amount) * (0.8 + 0.2 * hash(vec2<f32>(beat, 1.0), 3.0));
    let light = (tone * halo * 0.7 * pct(params.glow) + mix(tone, vec3<f32>(1.0), 0.75) * line * 1.3) * a;
    let m = clamp(line + halo * 0.7 * pct(params.glow), 0.0, 1.0) * a;
    let o = c.a + m * (1.0 - c.a);
    return vec4<f32>((c.rgb * c.a + light) / max(o, 0.0001), o);
}
