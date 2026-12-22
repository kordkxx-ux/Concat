// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Shatter Cut. Drawn for OverFlow.

struct Params { shards: f32, spin: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let g = clamp(progress, 0.0, 1.0);
    if (g <= 0.001) {
        return from_at(uv);
    }
    let gone = g * g;
    let ratio = frame.size.x / frame.size.y;
    let n = mix(4.0, 13.0, pct(params.shards));
    let p = uv * vec2<f32>(ratio, 1.0) * n;
    var o = to_at(uv);
    var top = -1.0;
    let b = floor(p);
    for (var j = -3; j <= 3; j++) {
        for (var i = -3; i <= 3; i++) {
            let cell = b + vec2<f32>(f32(i), f32(j));
            let mid = cell + vec2<f32>(hash(cell, 1.0), hash(cell, 2.0));
            let out = mid / n - vec2<f32>(ratio, 1.0) * 0.5;
            let by = (out * 1.6 + vec2<f32>(hash(cell, 3.0) - 0.5, hash(cell, 4.0) * 0.8)) * gone * 2.6;
            let w = (hash(cell, 5.0) - 0.5) * 7.0 * gone * pct(params.spin);
            let s = max(1.0 - gone * (0.6 + 0.6 * hash(cell, 7.0)), 0.0);
            if (s < 0.03) {
                continue;
            }
            let d = p - mid - by;
            let q = vec2<f32>(cos(w) * d.x + sin(w) * d.y, cos(w) * d.y - sin(w) * d.x) / s + mid;
            var mine = true;
            let own = distance(q, mid);
            let h = floor(q);
            for (var v = -1; v <= 1; v++) {
                for (var u = -1; u <= 1; u++) {
                    let c2 = h + vec2<f32>(f32(u), f32(v));
                    if (distance(q, c2 + vec2<f32>(hash(c2, 1.0), hash(c2, 2.0))) < own - 0.0005) {
                        mine = false;
                    }
                }
            }
            let at = q / n / vec2<f32>(ratio, 1.0);
            if (mine && s > top && at.x >= 0.0 && at.y >= 0.0 && at.x <= 1.0 && at.y <= 1.0) {
                top = s;
                o = from_at(at) * vec4<f32>(vec3<f32>(1.0 + (hash(cell, 8.0) - 0.4) * gone * 1.2), 1.0);
            }
        }
    }
    return o;
}
