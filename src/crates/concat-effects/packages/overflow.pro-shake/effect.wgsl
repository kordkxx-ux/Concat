// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Pro Shake. Drawn for OverFlow.

struct Params { amount: f32, speed: f32, across: f32, down: f32, push: f32, tilt: f32, wave: f32, wild: f32, phase: f32, settle: f32, seed: f32, blur: f32, split: f32, aim: f32, angle: f32, crossing: f32, smoothness: f32, attack: f32, hold: f32, curve: f32, length: f32, bpm: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// Where the picture under `uv` comes from when it has moved by `offset`
// (in frame heights), turned by `angle` and grown by `zoom`.
fn through(uv: vec2<f32>, offset: vec2<f32>, angle: f32, zoom: f32) -> vec2<f32> {
    let d = (uv - vec2<f32>(0.5)) * frame.size - offset * frame.size.y;
    let t = vec2<f32>(cos(angle), sin(angle));
    let back = vec2<f32>(t.x * d.x + t.y * d.y, t.x * d.y - t.y * d.x) / max(zoom, 0.01);
    return fold(back / frame.size + vec2<f32>(0.5));
}

// Noise in -1..1. Smooth all the way, or - as `smoothness` falls - a jump
// to each new place and a wait there.
fn wobble(t: f32, seed: f32) -> f32 {
    let i = floor(t);
    let f = clamp((t - i) / max(pct(params.smoothness), 0.02), 0.0, 1.0);
    let a = hash(vec2<f32>(i, seed), 5.0) * 2.0 - 1.0;
    let b = hash(vec2<f32>(i + 1.0, seed), 5.0) * 2.0 - 1.0;
    return mix(a, b, f * f * (3.0 - 2.0 * f));
}

// How many hits have begun by `t`, and when the last of them did: one at
// the start of the clip, or one on every beat of a tempo.
fn hit(t: f32) -> vec2<f32> {
    if (params.bpm < 1.0) {
        return vec2<f32>(0.0);
    }
    let beat = 60.0 / params.bpm;
    let n = floor(max(t, 0.0) / beat + 0.0001);
    return vec2<f32>(n, n * beat);
}

// The strength of a hit `t` seconds old: it builds over the attack, stays
// for the hold, and dies away over the settle by its curve. No settle and
// it never dies; a duration ends it all the same.
fn envelope(t: f32) -> f32 {
    let f = max(t, 0.0) * 30.0;
    if (params.length > 0.5 && f >= params.length) {
        return 0.0;
    }
    if (f < params.attack) {
        let x = (f + 1.0) / (params.attack + 1.0);
        return x * x * (3.0 - 2.0 * x);
    }
    if (params.settle < 0.5) {
        return 1.0;
    }
    let x = clamp(1.0 - max(f - params.attack - params.hold, 0.0) / params.settle, 0.0, 1.0);
    return pow(x, exp2(clamp(params.curve, 0.0, 100.0) / 50.0));
}

fn part(q: f32, s: f32) -> f32 {
    return pct(params.wave) * sin(6.2831853 * q * 0.5 + radians(params.phase) + s * 1.7) + pct(params.wild) * wobble(q, s + params.seed * 13.0) * 1.7;
}

fn pose(t: f32) -> vec4<f32> {
    let now = hit(frame.clip_time);
    let a = pct(params.amount) * envelope(frame.clip_time - now.y);
    // Each hit is thrown its own way.
    let s = now.x * 7.0;
    let q = (t - now.y) * params.speed;
    var shift = vec2<f32>(part(q, 1.0 + s), part(q * 1.03 + 31.0, 2.0 + s));
    // Along one line, there and back; crossing over, every swing takes the
    // line's mirror image, which draws an X.
    let swing = floor(q * 0.5) + now.x;
    let over = select(0.0, 1.0, swing - 2.0 * floor(swing * 0.5) > 0.5) * pct(params.crossing);
    let way = radians(mix(params.angle, 180.0 - params.angle, over));
    let along = pct(params.wave) * sin(3.1415927 * q + radians(params.phase)) + pct(params.wild) * wobble(q, 5.0 + s + params.seed * 13.0) * 1.7;
    shift = mix(shift, vec2<f32>(cos(way), sin(way)) * along, pct(params.aim));
    return vec4<f32>(shift.x * 0.12 * pct(params.across) * a, shift.y * 0.12 * pct(params.down) * a, part(q * 0.93 + 67.0, 3.0 + s) * 0.2 * pct(params.tilt) * a, 1.0 + (0.1 + 0.22 * part(q * 0.97 + 11.0, 4.0 + s)) * pct(params.push) * a);
}
const TAPS: i32 = 9;

fn seen(uv: vec2<f32>, t: f32) -> vec2<f32> {
    let p = pose(t);
    return through(uv, p.xy, p.z, max(p.w, 0.2));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let open = pct(params.blur) / 24.0;
    let lag = pct(params.split) * 0.025;
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(TAPS, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let t = frame.clip_time + (f32(k) / f32(TAPS - 1) - 0.5) * open;
        let g = sample(seen(uv, t));
        if (lag > 0.0005) {
            sum += vec4<f32>(sample(seen(uv, t - lag)).r, g.g, sample(seen(uv, t + lag)).b, g.a);
        } else {
            sum += g;
        }
    }
    return sum / f32(taps);
}
