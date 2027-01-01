// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Camcorder. Drawn for OverFlow.

struct Params { amount: f32, mode: f32, size: f32, inset: f32, tape: f32, cross: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn glyph(which: i32, at: vec2<f32>) -> f32 {
    var face = array<u32, 18>(31599u, 29850u, 29671u, 31143u, 18925u, 31183u, 31695u, 9511u, 31727u, 31215u, 1040u, 23275u, 29391u, 29263u, 5103u, 29257u, 23530u, 9389u);
    let x = floor(at.x * 3.0);
    let y = floor(at.y * 5.0);
    let in_it = step(0.0, x) * step(x, 2.5) * step(0.0, y) * step(y, 4.5);
    let bit = u32(clamp(y, 0.0, 4.0)) * 3u + u32(clamp(x, 0.0, 2.0));
    return f32((face[which] >> bit) & 1u) * in_it;
}

// The clock, eight letters from `p` on: minutes, seconds and frames.
fn clock(p: vec2<f32>) -> f32 {
    let t = max(frame.clip_time, 0.0);
    let n = i32(floor(p.x));
    let f = i32(floor(fract(t) * 30.0));
    let s = i32(floor(t)) % 60;
    let m = i32(floor(t / 60.0)) % 60;
    var digits = array<i32, 8>(m / 10, m % 10, 10, s / 10, s % 10, 10, f / 10, f % 10);
    let on = step(0.0, p.x) * step(p.x, 7.999);
    return glyph(digits[clamp(n, 0, 7)], vec2<f32>(fract(p.x) * 1.35, p.y)) * on;
}

fn word(p: vec2<f32>, play: bool) -> f32 {
    var rec = array<i32, 4>(11, 12, 13, 10);
    var run = array<i32, 4>(14, 15, 16, 17);
    let n = clamp(i32(floor(p.x)), 0, 3);
    let on = step(0.0, p.x) * step(p.x, select(2.999, 3.999, play));
    return glyph(select(rec[n], run[n], play), vec2<f32>(fract(p.x) * 1.35, p.y)) * on;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let wide = frame.size.x / frame.size.y;
    let least = min(wide, 1.0);
    let q = vec2<f32>(uv.x * wide, uv.y);
    let edge = mix(0.02, 0.12, pct(params.inset)) * least;
    let tall = mix(0.022, 0.07, pct(params.size)) * least;
    let step_x = tall * 0.82;
    let play = params.mode > 0.5;
    // The tape: softer colour, a breath of lines and noise.
    let tape = pct(params.tape);
    let side = vec2<f32>(0.0022 * tape / wide, 0.0);
    var rgb = vec3<f32>(sample(uv + side * 1.5).r, c.g, sample(uv - side * 1.5).b);
    rgb = mix(rgb, rgb * 0.9 + vec3<f32>(0.045, 0.04, 0.055), tape);
    rgb = rgb * (1.0 - 0.09 * tape * (0.5 + 0.5 * sin(uv.y * 480.0 * 3.14159)));
    rgb += vec3<f32>((hash(floor(uv * frame.size / max(frame.size.y / 540.0, 1.0)), floor(frame.time * 24.0)) - 0.5) * 0.09 * tape);
    // The corners.
    let line = 0.0035 * least;
    let a = min(q, vec2<f32>(wide, 1.0) - q) - vec2<f32>(edge);
    let arm = 0.1 * least;
    var ink = step(-line, min(a.x, a.y)) * step(min(a.x, a.y), line) * step(max(a.x, a.y), arm);
    let mid = abs(q - vec2<f32>(wide, 1.0) * 0.5);
    ink = max(ink, step(0.5, params.cross) * step(min(mid.x, mid.y), line * 0.6) * step(max(mid.x, mid.y), 0.035 * least));
    // The words, the clock and the battery.
    let pad = edge + tall * 0.9;
    let w = (q - vec2<f32>(pad + tall * 1.25, pad)) / vec2<f32>(step_x, tall);
    ink = max(ink, word(w, play));
    let t = (q - vec2<f32>(wide - pad - step_x * 7.75, 1.0 - pad - tall)) / vec2<f32>(step_x, tall);
    ink = max(ink, clock(t));
    let b = (q - vec2<f32>(wide - pad - tall * 1.9, pad)) / tall;
    let shell = step(0.0, min(b.x, b.y)) * step(b.x, 1.75) * step(b.y, 0.95);
    let hollow = step(0.1, min(b.x, b.y)) * step(b.x, 1.65) * step(b.y, 0.85);
    let bars = step(0.2, min(b.x, b.y)) * step(b.x, 1.15) * step(b.y, 0.75) * step(0.14, fract(b.x / 0.475 - 0.42));
    let knob = step(1.75, b.x) * step(b.x, 1.9) * step(0.3, b.y) * step(b.y, 0.65);
    ink = max(ink, max(shell - hollow, max(bars, knob)));
    rgb = mix(rgb, vec3<f32>(0.97), ink * 0.94);
    let d = (q - vec2<f32>(pad + tall * 0.5, pad + tall * 0.5)) / tall;
    if (play) {
        rgb = mix(rgb, vec3<f32>(0.97), step(-0.4, d.x) * step(abs(d.y) * 1.5, 0.4 - d.x * 0.9) * 0.94);
    } else {
        rgb = mix(rgb, vec3<f32>(0.95, 0.08, 0.08), smoothstep(0.47, 0.4, length(d)) * step(fract(frame.clip_time), 0.55));
    }
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
