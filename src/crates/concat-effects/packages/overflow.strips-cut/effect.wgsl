// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Strips. Drawn for OverFlow.

struct Params { slide: f32, shade: f32, blur: f32, way: f32, place: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn bell(p: f32) -> f32 {
    return sin(3.14159265 * clamp(p, 0.0, 1.0));
}

fn stretch(uv: vec2<f32>) -> vec2<f32> {
    let h = 1.5 / frame.size;
    return clamp(uv, h, vec2<f32>(1.0) - h);
}

fn turned(uv: vec2<f32>) -> vec2<f32> {
    return select(uv, uv.yx, params.way > 0.5);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    if (p <= 0.0) {
        return from_at(uv);
    }
    if (p >= 1.0) {
        return to_at(uv);
    }
    let e = 1.0 - pow(1.0 - p, 3.2);
    let q = turned(uv);
    let line = params.place / 100.0;
    let top = line * e;
    let low = 1.0 - (1.0 - line) * e;
    let left = (1.0 - e) * pct(params.slide);
    var sum = vec4<f32>(0.0);
    // Without blur every tap is the same one.
    let taps = select(8, 1, params.blur <= 0.0);
    for (var k = 0; k < taps; k++) {
        let s = (f32(k) / 7.0 - 0.5) * 0.35 * left * pct(params.blur);
        if (q.y < top) {
            sum += to_at(stretch(turned(vec2<f32>(q.x - left * 0.9 + s, q.y + (line - top) * 0.6))));
        } else if (q.y > low) {
            sum += to_at(stretch(turned(vec2<f32>(q.x + left * 0.9 + s, q.y - (low - line) * 0.6))));
        } else {
            sum += from_at(stretch(turned(vec2<f32>(q.x + left * 0.25 + s * 0.4, q.y))));
        }
    }
    let c = sum / f32(taps);
    let near = min(abs(q.y - top), abs(q.y - low));
    let dark = pct(params.shade) * (1.0 - smoothstep(0.0, 0.03, near)) * smoothstep(0.0, 0.1, p) * (1.0 - smoothstep(0.86, 1.0, p));
    return vec4<f32>(c.rgb * (1.0 - dark), c.a);
}
