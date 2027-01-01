// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Dot Print. Drawn for OverFlow.

struct Params { angle: f32, size: f32, soft: f32, ring: f32, hue: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn turned(p: vec2<f32>, w: f32) -> vec2<f32> {
    return vec2<f32>(p.x * cos(w) + p.y * sin(w), p.y * cos(w) - p.x * sin(w));
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let q = (uv - vec2<f32>(0.5)) / unit;
    let w = radians(params.angle);
    let dir = vec2<f32>(cos(w), sin(w));
    let far = 0.5 * (abs(dir.x) / unit.x + abs(dir.y));
    let size = mix(0.02, 0.14, pct(params.size));
    let g = turned(q, 0.7853982) / size;
    let b = floor(g) + vec2<f32>(0.5);
    let centre = turned(b * size, -0.7853982);
    let spread = mix(0.15, 1.6, pct(params.soft));
    let lag = (dot(centre, dir) + far) / (2.0 * far);
    let grow = clamp(p * (1.0 + spread) - lag * spread, 0.0, 1.0);
    // Dots this wide meet and close the last of the gap between them.
    let r = grow * 0.74;
    let d = length(g - b);
    let soft = 1.4 / (size * frame.size.y);
    let rim = 0.16 * pct(params.ring) * sin(min(grow, 1.0) * 3.14159265);
    let inside = smoothstep(r + soft, r - soft, d) * step(0.001, grow);
    let ring = smoothstep(r + rim + soft, r + rim - soft, d) * step(0.001, grow) * step(0.5, params.ring);
    let old = from_at(uv);
    let tone = hue(params.hue / 360.0);
    let base = mix(old, vec4<f32>(tone * tone * 0.95 + vec3<f32>(0.02), 1.0), ring);
    return mix(base, to_at(uv), inside);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    var drawn = from_at(uv);
    if (progress >= 1.0) {
        drawn = to_at(uv);
    } else if (progress > 0.0) {
        drawn = crossing(uv, progress);
    }
    return drawn;
}
