// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Mixtape Shake. Drawn for OverFlow.

struct Params { amount: f32, across: f32, down: f32, speed: f32, length: f32, curve: f32, snap: f32, lens: f32, out: f32, blur: f32, drift: f32, bpm: f32, seed: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// A wide lens held close: the middle small, the edges drawn out.
fn wide(uv: vec2<f32>, much: f32, middle: vec2<f32>) -> vec2<f32> {
    let ratio = vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let d = (uv - middle) * ratio;
    let r2 = dot(d, d);
    return middle + d / ratio * (1.0 + much * (0.42 - 0.55 * r2));
}

// Seconds since the hit, and which hit it is.
fn hit(t: f32) -> vec2<f32> {
    if (params.bpm < 1.0) {
        return vec2<f32>(t, 0.0);
    }
    let gap = 60.0 / params.bpm;
    let n = floor(t / gap + 1e-4);
    return vec2<f32>(t - n * gap, n);
}

// Where one step stands: from corner to corner, round the way it began,
// none of them quite where the last was.
fn stand(k: f32, own: f32) -> vec2<f32> {
    let from_ = floor(hash(vec2<f32>(own + params.seed, 1.0), 3.0) * 4.0);
    let round_ = select(-1.0, 1.0, hash(vec2<f32>(own + params.seed, 2.0), 5.0) > 0.5);
    let off = hash(vec2<f32>(k + 1.0, own + params.seed), 11.0) - 0.5;
    let far = 0.72 + 0.28 * hash(vec2<f32>(k + 1.0, own + params.seed), 7.0);
    let way = 0.7853982 + 1.5707963 * (from_ + round_ * k) + off * 0.9;
    return vec2<f32>(cos(way), sin(way)) * 1.3 * far;
}

fn shift(now: vec2<f32>) -> vec2<f32> {
    let long = params.length / 1000.0;
    let x = now.x / long;
    if (x >= 1.0 || now.x < 0.0) {
        return vec2<f32>(0.0);
    }
    // The steps come slower as it dies.
    let q = params.speed * now.x * (1.0 - 0.38 * x);
    let k = floor(q);
    let f = q - k;
    let quick = mix(1.0, 0.18, pct(params.snap));
    let at = mix(stand(k, now.y * 17.0), stand(k + 1.0, now.y * 17.0), smoothstep(1.0 - quick, 1.0, f));
    let left = mix(1.0, pow(1.0 - x, 1.6), pct(params.curve)) * smoothstep(1.0, 0.86, x);
    return at * left * vec2<f32>(0.062 * pct(params.across), 0.072 * pct(params.down)) * params.amount / 100.0;
}

fn seen(uv: vec2<f32>, t: f32) -> vec2<f32> {
    let now = hit(t);
    let in_ = pow(clamp(1.0 - now.x / 0.17, 0.0, 1.0), 3.0) * step(0.0, now.x);
    let lens = pct(params.lens) * in_ + pct(params.out);
    let push = 1.0 + 0.06 * pct(params.drift) * (1.0 - exp(-max(now.x, 0.0) * 1.6));
    let p = (wide(uv, lens * 1.5, vec2<f32>(0.5)) - vec2<f32>(0.5)) / push + vec2<f32>(0.5);
    return fold(p - shift(now));
}

const TAPS: i32 = 7;

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let now = hit(frame.clip_time);
    // Standing still, there is nothing to smear.
    if (now.x > params.length / 1000.0 + 0.03 && params.out < 0.5) {
        return sample(seen(uv, frame.clip_time));
    }
    let open = pct(params.blur) / 30.0;
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(TAPS, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        sum += sample(seen(uv, max(frame.clip_time + (f32(k) / f32(TAPS - 1) - 0.5) * open, 0.0)));
    }
    return sum / f32(taps);
}
