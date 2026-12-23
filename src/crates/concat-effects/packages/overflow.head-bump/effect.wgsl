// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Head Bump. Drawn for OverFlow.

struct Params { amount: f32, style: f32, tilt: f32, down: f32, sway: f32, grow: f32, head_x: f32, head_y: f32, size: f32, neck_x: f32, neck_y: f32, soft: f32, every: f32, bpm: f32, beat: f32, offset: f32, force: f32, vary: f32, ease: f32, blur: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// How many beats have gone by. A ride on `beat` says so exactly, a key on
// each beat of the song; without one it is counted from the tempo.
fn beats(back: f32) -> f32 {
    let late = params.offset / 1000.0 + back;
    if (params.beat < -0.5) {
        return (frame.clip_time - late) * params.bpm / 60.0;
    }
    return params.beat - late * params.bpm / 60.0;
}

// Up fast, down slowly, over one beat: `rise` and `fall` in shares of it.
fn hit(f: f32, rise: f32, fall: f32) -> f32 {
    let up = smoothstep(0.0, rise, f);
    let gone = clamp((f - rise) / fall, 0.0, 1.0);
    let k = 1.0 - gone;
    return up * k * k * (3.0 - 2.0 * k);
}

// A swing that lingers at its ends as `ease` falls.
fn swing(x: f32) -> f32 {
    let s = cos(3.14159265 * x);
    return sign(s) * pow(abs(s), mix(0.45, 1.25, pct(params.ease)));
}

// The head's turn (radians, clockwise), its move in head heights, and how
// much it grows, `b` beats in.
fn pose(b: f32) -> vec4<f32> {
    let every = select(params.every, 0.5, params.every < 0.5);
    let x = b / every;
    let n = floor(x);
    let f = x - n;
    // Each beat a little more or less than the last, with no step between.
    let part_of = mix(hash(vec2<f32>(n, 3.0), 7.0), hash(vec2<f32>(n + 1.0, 3.0), 7.0), smoothstep(0.0, 1.0, f));
    let own = 1.0 + (part_of - 0.5) * 1.2 * pct(params.vary);
    let a = params.amount / 100.0 * pct(params.force) * own;
    let tilt = radians(params.tilt) * a;
    let down = pct(params.down) * a;
    let sway = pct(params.sway) * a;
    let grow = pct(params.grow) * a;
    let which = i32(params.style + 0.5);
    if (which == 1) {
        let s = cos(6.2831853 * x);
        return vec4<f32>(tilt * 0.6 * s, sway * 0.5 * s, down * 0.5 * (0.5 + 0.5 * s), grow * (0.5 + 0.5 * s));
    }
    if (which == 2) {
        let h = hit(f, 0.14, mix(0.22, 0.6, pct(params.ease)));
        return vec4<f32>(tilt * h, sway * h, down * 0.8 * h, grow * h);
    }
    if (which == 3) {
        let h = hit(fract(x + 0.12), 0.18, mix(0.6, 0.82, pct(params.ease)));
        return vec4<f32>(-tilt * 0.55 * h, sway * 0.3 * h, down * 1.3 * h, grow * h);
    }
    let s = swing(x);
    let dip = pow(cos(3.14159265 * x) * cos(3.14159265 * x), 2.2);
    return vec4<f32>(tilt * s, sway * s, down * dip, grow * dip);
}

// Everything in frame heights from here on.
fn wide() -> vec2<f32> {
    return vec2<f32>(frame.size.x / frame.size.y, 1.0);
}

// How much of the head's move a point makes: all of it on the head, none
// on the body, and between them the neck bends.
fn part(q: vec2<f32>, head: vec2<f32>, neck: vec2<f32>, tall: f32) -> f32 {
    let axis = head - neck;
    let up = axis / max(length(axis), 1e-4);
    let side = vec2<f32>(-up.y, up.x);
    let d = q - head;
    let ring = length(vec2<f32>(dot(d, side) / (tall * 0.46), dot(d, up) / (tall * 0.56)));
    let near = 1.0 - smoothstep(1.0, 1.75, ring);
    let along = dot(q - neck, up) / tall;
    let bend = mix(0.12, 0.62, pct(params.soft));
    return near * smoothstep(-0.12, bend, along);
}

fn bent(p: vec2<f32>, pose_now: vec4<f32>, head: vec2<f32>, neck: vec2<f32>, tall: f32) -> vec2<f32> {
    let t = vec2<f32>(cos(pose_now.x), sin(pose_now.x)) * (1.0 + pose_now.w);
    let shift = pose_now.yz * tall;
    // Where a point came from: the bend run forwards is q + part(q) * (its
    // move), and this walks back to the q that lands here.
    var q = p;
    for (var k = 0; k < 6; k++) {
        let d = q - neck;
        let there = neck + vec2<f32>(t.x * d.x - t.y * d.y, t.y * d.x + t.x * d.y) + shift;
        q = p - part(q, head, neck, tall) * (there - q);
    }
    return q;
}

const TAPS: i32 = 5;

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let head = vec2<f32>(params.head_x, params.head_y) / 100.0 * wide();
    let neck = vec2<f32>(params.neck_x, params.neck_y) / 100.0 * wide();
    let tall = max(params.size, 4.0) / 100.0;
    let p = uv * wide();
    // Far from the head nothing can move.
    if (length(p - head) > tall * 1.6) {
        return sample(uv);
    }
    let open = pct(params.blur) / 40.0;
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(TAPS, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let q = bent(p, pose(beats((f32(k) / f32(TAPS - 1) - 0.5) * open)), head, neck, tall);
        sum += sample(clamp(q / wide(), vec2<f32>(0.0), vec2<f32>(1.0)));
    }
    return sum / f32(taps);
}
