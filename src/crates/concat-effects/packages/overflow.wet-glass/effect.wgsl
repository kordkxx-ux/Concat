// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Rain on Glass. Drawn for OverFlow.

struct Params { amount: f32, count: f32, size: f32, run: f32, mist: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let q = uv / unit;
    let t = frame.time + 20.0;
    var bend = vec2<f32>(0.0);
    var wet = 0.0;
    var clear = 0.0;
    // Drops that stand: three sizes, each fading away and coming back.
    for (var k = 0; k < 3; k++) {
        let f = f32(k);
        let n = mix(20.0, 6.0, pct(params.size)) * (1.0 + f * 0.9);
        let g = q * n + vec2<f32>(f * 11.3, f * 5.1);
        let b = floor(g);
        let life = fract(hash(b, f + 1.0) * 7.0 + t * 0.07);
        let on = step(hash(b, f + 11.0), mix(0.1, 0.85, pct(params.count))) * smoothstep(0.0, 0.1, life) * smoothstep(1.0, 0.7, life);
        let at = vec2<f32>(0.35) + 0.3 * vec2<f32>(hash(b, f + 21.0), hash(b, f + 31.0));
        let r = (0.14 + 0.2 * hash(b, f + 41.0)) * (0.5 + 0.5 * on);
        let d = (g - b - at) / r;
        let m = smoothstep(1.0, 0.8, length(d)) * step(0.05, on);
        bend = mix(bend, d * dot(d, d) * 0.5 + d * 0.5, m);
        wet = max(wet, m);
    }
    // Drops that run, each down a lane of its own, in fits and starts.
    let lanes = mix(13.0, 5.0, pct(params.size));
    let lane = floor(q.x * lanes);
    let own = hash(vec2<f32>(lane, 1.0), 51.0);
    let y = q.y * 1.6 - t * (0.16 + 0.25 * own) - 0.13 * sin(t * (1.0 + own) + own * 20.0) + own * 9.0;
    let cell = floor(y);
    let on = step(hash(vec2<f32>(lane, cell), 52.0), pct(params.run) * 0.85);
    let wander = 0.5 + 0.22 * sin(q.y * 9.0 + own * 30.0) * (0.4 + own);
    let d = vec2<f32>((fract(q.x * lanes) - wander) / lanes, (y - cell - 0.8) / 1.6) / (0.17 / lanes);
    let head = smoothstep(1.0, 0.75, length(d * vec2<f32>(1.0, select(1.0, 0.7, d.y < 0.0)))) * on;
    bend = mix(bend, d * 0.9, head);
    wet = max(wet, head);
    clear = smoothstep(1.0, 0.5, abs(d.x)) * step(d.y, 0.0) * smoothstep(0.0, 0.35, y - cell) * on;
    // Mist: the picture soft and pale but where a drop has run.
    let r = 0.016 * pct(params.mist) * (1.0 - clear);
    var soft = vec3<f32>(0.0);
    for (var k = 0; k < 16; k++) {
        let w = f32(k) * 2.39996;
        soft += sample(fold(uv + vec2<f32>(cos(w), sin(w)) * sqrt((f32(k) + 0.5) / 16.0) * r * unit)).rgb / 16.0;
    }
    soft = mix(soft, soft * 0.88 + vec3<f32>(0.085, 0.09, 0.1), pct(params.mist) * (1.0 - clear));
    // A drop is a lens: it shows the view the other way up.
    let seen = sample(fold(uv - bend * 0.11 * unit)).rgb;
    let drop = seen * (1.12 - 0.5 * smoothstep(0.55, 1.0, length(bend))) + vec3<f32>(0.55) * smoothstep(0.34, 0.1, length(bend - vec2<f32>(-0.32, -0.38)));
    let rgb = mix(soft, drop, wet);
    return vec4<f32>(mix(c.rgb, rgb, pct(params.amount)), c.a);
}
