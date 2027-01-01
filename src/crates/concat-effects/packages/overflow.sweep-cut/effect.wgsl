// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Lens Sweep. Drawn for OverFlow.

struct Params { way: f32, bright: f32, long: f32, hue: f32, tint: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

fn hue(h: f32) -> vec3<f32> {
    return clamp(abs(fract(vec3<f32>(h) + vec3<f32>(1.0, 2.0 / 3.0, 1.0 / 3.0)) * 6.0 - vec3<f32>(3.0)) - vec3<f32>(1.0), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn crossing(uv: vec2<f32>, p: f32) -> vec4<f32> {
    let unit = vec2<f32>(frame.size.y / frame.size.x, 1.0);
    let way = i32(params.way + 0.5);
    let axis = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), way < 2) * select(1.0, -1.0, way == 0 || way == 2);

    let q = (uv - vec2<f32>(0.5)) / unit;
    let far = 0.5 * (abs(axis.x) / unit.x + abs(axis.y)) + 0.35;
    let ease = p * p * (3.0 - 2.0 * p);
    let source = axis * mix(-far, far, ease) + vec2<f32>(axis.y, -axis.x) * 0.06;
    let d = q - source;
    let run = dot(d, axis);
    let side = abs(dot(d, vec2<f32>(-axis.y, axis.x)));
    let tone = mix(vec3<f32>(1.0), hue(params.hue / 360.0) + vec3<f32>(0.12), pct(params.tint));
    let a = pct(params.bright) * smoothstep(0.0, 0.12, p) * smoothstep(1.0, 0.88, p);
    let r = length(d);
    // A wall of light stands across the way it goes, and streaks along it.
    let wall = exp(-run * run * 38.0) * 1.1 + exp(-abs(run) * 5.0) * 0.3;
    let streak = exp(-side * 150.0) * exp(-abs(run) * mix(7.0, 0.9, pct(params.long))) * 1.6 + exp(-side * 22.0) * exp(-abs(run) * 3.0) * 0.4;
    let core = 0.008 / (r * r + 0.004);
    var ghosts = vec3<f32>(0.0);
    for (var k = 1; k < 5; k++) {
        let at = length(q + source * (f32(k) * 0.42 - 0.5)) / (0.05 + 0.035 * f32(k));
        ghosts += hue(params.hue / 360.0 + f32(k) * 0.16) * smoothstep(1.0, 0.85, at) * (0.35 + 0.65 * at * at) * 0.12;
    }
    let light = (tone * (wall + streak) + vec3<f32>(1.0) * core + ghosts) * a;
    let c = mix(to_at(uv), from_at(uv), smoothstep(-0.05, 0.05, run));
    return vec4<f32>(c.rgb * (1.0 + 0.4 * wall * a) + light, c.a);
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
