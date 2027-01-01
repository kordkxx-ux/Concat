// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Infinite Zoom. Drawn for OverFlow.

struct Params { amount: f32, inner: f32, speed: f32, frame_line: f32, blur: f32, tilt: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// The picture `turns` levels deep at `d`, which runs -1..1 over the frame.
fn deep(d: vec2<f32>, turns: f32, inner: f32) -> vec4<f32> {
    let z = d * pow(inner, turns);
    let m = max(max(abs(z.x), abs(z.y)), 0.00001);
    let level = floor(log(m) / log(inner));
    let p = z / pow(inner, level);
    let edge = max(abs(p.x), abs(p.y));
    let s = sample(p * 0.5 + vec2<f32>(0.5));
    let line = smoothstep(1.0 - 0.12 * pct(params.frame_line) - 0.004, 1.0 - 0.12 * pct(params.frame_line), edge) * step(0.5, params.frame_line);
    return vec4<f32>(mix(s.rgb, vec3<f32>(0.97), line), mix(s.a, 1.0, line));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let wide = vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let inner = clamp(params.inner, 15.0, 85.0) / 100.0;
    let speed = params.speed / 100.0;
    let w = radians(params.tilt * 0.45) * sin(frame.clip_time * 0.9);
    let q = (uv - vec2<f32>(0.5)) * wide;
    let d = vec2<f32>(q.x * cos(w) - q.y * sin(w), q.x * sin(w) + q.y * cos(w)) / wide * 2.0;
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < 8; k++) {
        let t = fract(frame.clip_time * speed + 16.0) + (f32(k) / 8.0 - 0.5) * 0.05 * speed * pct(params.blur);
        sum += deep(d, t, inner) / 8.0;
    }
    return mix(c, sum, pct(params.amount));
}
