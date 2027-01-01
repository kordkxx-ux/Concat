// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Petals. Drawn for OverFlow.

struct Params { amount: f32, kind: f32, count: f32, size: f32, speed: f32, wind: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let q = vec2<f32>((uv.x - 0.5) * frame.size.x / frame.size.y, uv.y);
    let t = frame.time + 20.0;
    let kind = i32(params.kind + 0.5);
    var rgb = c.rgb;
    for (var k = 0; k < 8; k++) {
        let f = f32(k);
        let near = f / 7.0;
        let n = mix(11.0, 3.2, near);
        let down = t * mix(0.05, 0.9, pct(params.speed)) * mix(0.5, 1.2, near);
        var p = q - vec2<f32>(params.wind * 0.012 * down, down);
        p.x += sin(p.y * 5.0 + f * 2.3) * 0.05;
        let g = p * n + vec2<f32>(f * 19.3, f * 7.7);
        let b = floor(g);
        let on = step(hash(b, f + 1.0), mix(0.04, 0.7, pct(params.count)));
        let at = vec2<f32>(0.35) + 0.3 * vec2<f32>(hash(b, f + 11.0), hash(b, f + 21.0));
        let spin = hash(b, f + 31.0) * 6.28 + t * (1.0 + 2.0 * hash(b, f + 41.0));
        let r = mix(0.1, 0.33, pct(params.size)) * (0.7 + 0.3 * hash(b, f + 51.0));
        var d = turned(g - b - at, spin) / r;
        // It turns over as it falls, so it is seen now flat, now edge on.
        let flip = cos(t * (2.0 + 3.0 * hash(b, f + 61.0)) + hash(b, f + 71.0) * 6.28);
        d.y = d.y / max(abs(flip), 0.18);
        let own = hash(b, f + 81.0);
        var shape = length(d * vec2<f32>(1.0, 1.55)) - 1.0 + 0.35 * max(1.0 - abs(d.y) * 7.0, 0.0) * smoothstep(0.5, 1.0, d.x);
        var ink = mix(vec3<f32>(1.0, 0.66, 0.76), vec3<f32>(1.0, 0.88, 0.92), own + 0.3 * d.x);
        if (kind == 1) {
            shape = abs(d.y) * 1.9 - (1.0 - d.x * d.x) * (0.85 + 0.15 * sin(d.x * 16.0));
            ink = mix(vec3<f32>(0.85, 0.25, 0.08), vec3<f32>(1.0, 0.72, 0.15), own) * (1.0 - 0.3 * smoothstep(0.1, 0.0, abs(d.y)));
        } else if (kind == 2) {
            shape = max(abs(d.x) - 0.75, abs(d.y) * 1.6 - 0.75);
            ink = 0.1 + hue(floor(own * 6.0) / 6.0) * 0.95;
        } else if (kind == 3) {
            shape = max(abs(d.x) - 0.7, abs(d.y) * 1.4 - 0.7);
            ink = vec3<f32>(1.0, 0.78, 0.3) * (0.55 + 0.9 * pow(abs(flip), 6.0));
        }
        let soft = mix(0.06, 0.3, near * near) + n / r * 1.5 / frame.size.y;
        let m = smoothstep(soft, -soft, shape) * on * pct(params.amount);
        rgb = mix(rgb, ink * (0.72 + 0.28 * abs(flip)), m);
    }
    return vec4<f32>(rgb, c.a);
}
