// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Shatter. Drawn for OverFlow.

struct Params { amount: f32, shards: f32, length: f32, way: f32, spin: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// A point folded back into the picture, as a mirror at each edge would.
fn fold(uv: vec2<f32>) -> vec2<f32> {
    let m = abs(uv - 2.0 * floor(uv * 0.5 + vec2<f32>(0.5)));
    return clamp(m, vec2<f32>(0.0), vec2<f32>(1.0));
}

// The picture out of focus, for what stands behind a card.
fn behind(uv: vec2<f32>, dark: f32) -> vec3<f32> {
    var s = vec3<f32>(0.0);
    let ratio = frame.size.y / frame.size.x;
    let spin = hash(floor(uv * frame.size), 1.0) * 6.2831853;
    for (var k = 0; k < 14; k++) {
        let t = f32(k) * 2.39996323 + spin;
        let r = sqrt((f32(k) + 0.5) / 14.0) * 0.09;
        s += sample(fold((uv - vec2<f32>(0.5)) * 0.8 + vec2<f32>(0.5) + vec2<f32>(cos(t) * ratio, sin(t)) * r)).rgb;
    }
    return s / 14.0 * (1.0 - dark);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let ratio = frame.size.x / frame.size.y;
    let n = mix(4.0, 16.0, pct(params.shards));
    var x = clamp(max(frame.clip_time, 0.0) * 30.0 / max(params.length, 1.0), 0.0, 1.0);
    x = select(1.0 - pow(1.0 - x, 2.0), x * x, params.way > 0.5);
    let gone = select(1.0 - x, x, params.way > 0.5) * pct(params.amount);
    if (gone < 0.002) {
        return sample(uv);
    }
    let p = uv * vec2<f32>(ratio, 1.0) * n;
    var o = vec4<f32>(behind(uv, 0.75) * (1.0 - gone * 0.4), 1.0);
    var top = -1.0;
    let b = floor(p);
    // Shards are the cells nearest to scattered points, each moved whole.
    for (var j = -2; j <= 2; j++) {
        for (var i = -2; i <= 2; i++) {
            let cell = b + vec2<f32>(f32(i), f32(j));
            let r = vec2<f32>(hash(cell, 1.0), hash(cell, 2.0));
            let mid = cell + r;
            let out = (mid / n - vec2<f32>(ratio, 1.0) * 0.5);
            let move_by = (out * 1.5 + (vec2<f32>(hash(cell, 3.0), hash(cell, 4.0)) - vec2<f32>(0.5)) * 0.7) * gone * n;
            let w = (hash(cell, 5.0) - 0.5) * 5.0 * gone * pct(params.spin);
            let d = p - mid - move_by;
            let s = 1.0 + (hash(cell, 7.0) - 0.4) * gone * 0.9;
            let q = vec2<f32>(cos(w) * d.x + sin(w) * d.y, cos(w) * d.y - sin(w) * d.x) / max(s, 0.2) + mid;
            // Is this place, moved home, inside this very shard?
            var mine = true;
            let own = distance(q, mid);
            let h = floor(q);
            for (var v = -1; v <= 1; v++) {
                for (var u = -1; u <= 1; u++) {
                    let c2 = h + vec2<f32>(f32(u), f32(v));
                    let m2 = c2 + vec2<f32>(hash(c2, 1.0), hash(c2, 2.0));
                    if (distance(q, m2) < own - 0.0005) {
                        mine = false;
                    }
                }
            }
            let at = q / n / vec2<f32>(ratio, 1.0);
            if (mine && s > top && at.x >= 0.0 && at.y >= 0.0 && at.x <= 1.0 && at.y <= 1.0) {
                top = s;
                o = vec4<f32>(sample(at).rgb * (1.0 + (hash(cell, 8.0) - 0.4) * gone * 0.7), 1.0);
            }
        }
    }
    return o;
}
