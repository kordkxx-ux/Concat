// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

// Live Motion Blur. Drawn for OverFlow.
//
// `past` is this layer a frame ago, small and grey. The passes after it look
// for where each part of it went, coarse first and then finer, and `effect`
// smears the picture along that. A move is a share of the picture's width
// and height, held as 0.5 + 2 x move so that it also fits eight bits.

struct Params { amount: f32, longest: f32, sure: f32, least: f32 }

fn pct(v: f32) -> f32 {
    return clamp(v, 0.0, 100.0) / 100.0;
}

// Brightness as the eye has it, four by four pixels at once.
fn grey(uv: vec2<f32>) -> f32 {
    let px = 1.0 / frame.size;
    var sum = 0.0;
    for (var k = 0; k < 4; k++) {
        let c = sample(uv + (vec2<f32>(f32(k % 2), f32(k / 2)) - vec2<f32>(0.5)) * 2.0 * px);
        sum += sqrt(clamp(luma(c.rgb) * c.a, 0.0, 1.0));
    }
    return sum / 4.0;
}

fn past(uv: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(grey(uv), 0.0, 0.0, 1.0);
}

// Now, and a frame ago, side by side.
fn fine(uv: vec2<f32>) -> vec4<f32> {
    return vec4<f32>(grey(uv), past_at(uv).r, 0.0, 1.0);
}

fn mid(uv: vec2<f32>) -> vec4<f32> {
    let px = fine_texel();
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        sum += fine_at(uv + (vec2<f32>(f32(k % 2), f32(k / 2)) - vec2<f32>(0.5)) * 2.0 * px);
    }
    return sum / 4.0;
}

fn coarse(uv: vec2<f32>) -> vec4<f32> {
    let px = mid_texel();
    var sum = vec4<f32>(0.0);
    for (var k = 0; k < 4; k++) {
        sum += mid_at(uv + (vec2<f32>(f32(k % 2), f32(k / 2)) - vec2<f32>(0.5)) * px);
    }
    return sum / 4.0;
}

fn moved(m: vec2<f32>, miss: f32) -> vec4<f32> {
    return vec4<f32>(m * 2.0 + vec2<f32>(0.5), clamp(miss * 4.0, 0.0, 1.0), 1.0);
}

fn told(c: vec4<f32>) -> vec2<f32> {
    return (c.xy - vec2<f32>(0.5)) * 0.5;
}

// The whole picture's search: every move of up to seven of the smallest
// pixels, the nearest to standing still winning where nothing tells them
// apart.
fn far_move(uv: vec2<f32>) -> vec4<f32> {
    if (frame.gap <= 0.0) {
        return moved(vec2<f32>(0.0), 0.0);
    }
    let px = coarse_texel();
    var best = 1e9;
    var m = vec2<f32>(0.0);
    var miss = 0.0;
    var here: array<f32, 25>;
    for (var k = 0; k < 25; k++) {
        here[k] = coarse_at(uv + vec2<f32>(f32(k % 5 - 2), f32(k / 5 - 2)) * px).r;
    }
    for (var j = -7; j <= 7; j++) {
        for (var i = -7; i <= 7; i++) {
            let step_ = vec2<f32>(f32(i), f32(j));
            var sum = 0.0;
            for (var k = 0; k < 25; k++) {
                sum += abs(here[k] - coarse_at(uv + (vec2<f32>(f32(k % 5 - 2), f32(k / 5 - 2)) - step_) * px).g);
            }
            let cost = sum / 25.0 + length(step_) * 0.0016;
            if (cost < best) {
                best = cost;
                m = step_ * px;
                miss = sum / 25.0;
            }
        }
    }
    return moved(m, miss);
}

fn fine_miss(uv: vec2<f32>, m: vec2<f32>) -> f32 {
    let px = fine_texel() * 1.5;
    var sum = 0.0;
    for (var k = 0; k < 9; k++) {
        let o = vec2<f32>(f32(k % 3 - 1), f32(k / 3 - 1)) * px;
        sum += abs(fine_at(uv + o).r - fine_at(uv + o - m).g);
    }
    return sum / 9.0;
}

fn mid_miss(uv: vec2<f32>, m: vec2<f32>) -> f32 {
    let px = mid_texel();
    var sum = 0.0;
    for (var k = 0; k < 9; k++) {
        let o = vec2<f32>(f32(k % 3 - 1), f32(k / 3 - 1)) * px;
        sum += abs(mid_at(uv + o).r - mid_at(uv + o - m).g);
    }
    return sum / 9.0;
}

// Where the picture as a whole went at a point: the shift, turn and zoom
// most of the moves found agree on. A shake moves everything by it, and
// flat colour, which tells nothing by itself, goes with the rest.
fn whole(uv: vec2<f32>) -> vec2<f32> {
    let px = coarse_texel();
    var spot: array<vec2<f32>, 64>;
    var went: array<vec2<f32>, 64>;
    var worth: array<f32, 64>;
    for (var k = 0; k < 64; k++) {
        let at = (vec2<f32>(f32(k % 8), f32(k / 8)) + vec2<f32>(0.5)) / 8.0;
        let c = far_move_at(at);
        let here = coarse_at(at).r;
        let vary = abs(coarse_at(at + vec2<f32>(px.x, 0.0)).r - here) + abs(coarse_at(at - vec2<f32>(px.x, 0.0)).r - here)
            + abs(coarse_at(at + vec2<f32>(0.0, px.y)).r - here) + abs(coarse_at(at - vec2<f32>(0.0, px.y)).r - here);
        spot[k] = at - vec2<f32>(0.5);
        went[k] = told(c);
        worth[k] = vary / (0.02 + c.z);
    }
    var across = vec3<f32>(0.0);
    var down = vec3<f32>(0.0);
    for (var turn = 0; turn < 5; turn++) {
        var one = 1e-5;
        var x = 0.0;
        var y = 0.0;
        var xx = 0.0;
        var xy = 0.0;
        var yy = 0.0;
        var a = vec3<f32>(0.0);
        var b = vec3<f32>(0.0);
        for (var k = 0; k < 64; k++) {
            let q = vec3<f32>(1.0, spot[k]);
            let off = length(went[k] - vec2<f32>(dot(across, q), dot(down, q))) / 0.02;
            var w = worth[k];
            if (turn > 0) {
                w = w / (1.0 + off * off);
            }
            one += w;
            x += w * q.y;
            y += w * q.z;
            xx += w * q.y * q.y;
            xy += w * q.y * q.z;
            yy += w * q.z * q.z;
            a += w * went[k].x * q;
            b += w * went[k].y * q;
        }
        // Few places to go by make a shift, not a turn.
        xx += one * 0.004;
        yy += one * 0.004;
        let r0 = vec3<f32>(xx * yy - xy * xy, xy * y - x * yy, x * xy - xx * y);
        let r1 = vec3<f32>(r0.y, one * yy - y * y, x * y - one * xy);
        let r2 = vec3<f32>(r0.z, r1.z, one * xx - x * x);
        let det = one * r0.x + x * r0.y + y * r0.z;
        if (abs(det) < 1e-12) {
            break;
        }
        across = vec3<f32>(dot(r0, a), dot(r1, a), dot(r2, a)) / det;
        down = vec3<f32>(dot(r0, b), dot(r1, b), dot(r2, b)) / det;
    }
    let q = vec3<f32>(1.0, uv - vec2<f32>(0.5));
    return clamp(vec2<f32>(dot(across, q), dot(down, q)), vec2<f32>(-0.24), vec2<f32>(0.24));
}

fn mid_move(uv: vec2<f32>) -> vec4<f32> {
    if (frame.gap <= 0.0) {
        return moved(vec2<f32>(0.0), 0.0);
    }
    let wide = far_move_texel();
    // The whole picture's way, and what tells itself apart from it: the
    // five around it, and standing still.
    var m = whole(uv);
    var best = mid_miss(uv, m);
    let px = mid_texel() * 0.5;
    let start = m;
    for (var k = 0; k < 9; k++) {
        let c = start + vec2<f32>(f32(k % 3 - 1), f32(k / 3 - 1)) * px;
        let miss = mid_miss(uv, c) + 0.0008;
        if (miss < best) {
            best = miss;
            m = c;
        }
    }
    for (var k = -1; k < 5; k++) {
        var c = vec2<f32>(0.0);
        if (k >= 0) {
            let o = vec2<f32>(f32((k + 1) % 2) * f32(k - 2) * 0.5, f32(k % 2) * f32(k - 2));
            c = told(far_move_at(uv + o * wide));
        }
        let miss = mid_miss(uv, c) * 1.35 + 0.008;
        if (miss < best) {
            best = miss;
            m = c;
        }
    }
    let first = m;
    for (var k = 0; k < 25; k++) {
        let c = first + vec2<f32>(f32(k % 5 - 2), f32(k / 5 - 2)) * px;
        let miss = mid_miss(uv, c) + 0.0004 + length(c - first) * 0.04;
        if (miss < best) {
            best = miss;
            m = c;
        }
    }
    return moved(m, best);
}

fn near_move(uv: vec2<f32>) -> vec4<f32> {
    if (frame.gap <= 0.0) {
        return moved(vec2<f32>(0.0), 0.0);
    }
    let wide = mid_move_texel();
    var m = whole(uv);
    var best = fine_miss(uv, m);
    for (var k = -1; k < 5; k++) {
        var c = vec2<f32>(0.0);
        if (k >= 0) {
            let o = vec2<f32>(f32((k + 1) % 2) * f32(k - 2) * 0.5, f32(k % 2) * f32(k - 2));
            c = told(mid_move_at(uv + o * wide));
        }
        let miss = fine_miss(uv, c) * 1.25 + 0.006;
        if (miss < best) {
            best = miss;
            m = c;
        }
    }
    let first = m;
    let px = fine_texel();
    for (var k = 0; k < 9; k++) {
        let c = first + vec2<f32>(f32(k % 3 - 1), f32(k / 3 - 1)) * px;
        let miss = fine_miss(uv, c) + 0.0004 + length(c - first) * 0.04;
        if (miss < best) {
            best = miss;
            m = c;
        }
    }
    return moved(m, best);
}

// How much of the picture the moves leave unexplained, as a share of how
// much it varies, and how little the moves agree with those beside them:
// both little where things moved, much where it is another picture
// altogether.
fn strange() -> f32 {
    let px = fine_texel();
    var miss = 0.0;
    var vary = 0.0;
    var apart = 0.0;
    var went = 0.0;
    for (var k = 0; k < 144; k++) {
        let at = (vec2<f32>(f32(k % 12), f32(k / 12)) + vec2<f32>(0.5)) / 12.0;
        miss += near_move_at(at).z / 4.0;
        let m = told(near_move_at(at));
        apart += length(m - told(near_move_at(at + vec2<f32>(0.04, 0.03))));
        went += length(m);
        let c = fine_at(at).r;
        vary += abs(c - fine_at(at + vec2<f32>(3.0, 0.0) * px).r) + abs(c - fine_at(at + vec2<f32>(0.0, 3.0) * px).r);
    }
    return miss / (vary * 0.5 + 0.72) * (0.8 + 0.5 * apart / (went + 0.6));
}

// The furthest anything went near here: a smear reaches over what stands
// still beside it. And how far it is to be believed.
fn most(uv: vec2<f32>) -> vec4<f32> {
    let px = near_move_texel() * 4.0;
    var out = vec4<f32>(0.5, 0.5, 0.0, 1.0);
    var far = -1.0;
    var miss = 0.0;
    for (var k = 0; k < 25; k++) {
        let c = near_move_at(uv + vec2<f32>(f32(k % 5 - 2), f32(k / 5 - 2)) * px * 0.5);
        let m = told(c) * frame.size;
        miss += c.z;
        if (dot(m, m) > far) {
            far = dot(m, m);
            out = c;
        }
    }
    // Where the last frame is nowhere to be found - a cut, a flash - there
    // was no move to follow.
    let lost = mix(0.14, 0.48, pct(params.sure));
    let cut = mix(0.72, 1.2, pct(params.sure));
    let sure = (1.0 - smoothstep(lost * 0.6, lost, miss / 25.0)) * (1.0 - smoothstep(cut - 0.13, cut + 0.13, strange()));
    return vec4<f32>(out.xy, sure, 1.0);
}

// How far a move is smeared: what the shutter was open for of it.
fn smear(m: vec2<f32>) -> vec2<f32> {
    let open = params.amount / 100.0 / 30.0 / max(frame.gap, 1.0 / 240.0);
    let way = m * open;
    let long = length(way * frame.size) / frame.size.y;
    let top = pct(params.longest);
    // Nothing that is only noise.
    let least = 0.0012 + 0.006 * pct(params.least);
    let keep = smoothstep(least * 0.5, least * 1.5, length(m * frame.size) / frame.size.y);
    return way * keep * min(1.0, top / max(long, 1e-6));
}

const TAPS: i32 = 17;

fn effect(uv: vec2<f32>) -> vec4<f32> {
    // One way out: returning early from here, ahead of the loop, took the
    // device down on Windows' software renderer.
    var out = sample(uv);
    if (frame.gap > 0.0 && params.amount > 0.0) {
        let grain = hash(floor(uv * frame.size), 1.0) - 0.5;
        let near = most_at(uv + (vec2<f32>(hash(floor(uv * frame.size), 2.0), hash(floor(uv * frame.size), 3.0)) - vec2<f32>(0.5)) * most_texel() * 0.6);
        let trust = near.z;
        let way = smear(told(near)) * trust;
        let long = length(way * frame.size);
        if (long >= 0.75) {
            let own = length(smear(told(near_move_at(uv))) * frame.size) * trust;
            var sum = vec4<f32>(out.rgb * out.a, out.a) * 0.6;
            var weight = 0.6;
            for (var k = 0; k < TAPS; k++) {
                let t = (f32(k) + 0.5 + grain) / f32(TAPS) - 0.5;
                let at = uv + way * t;
                if (at.x < 0.0 || at.y < 0.0 || at.x > 1.0 || at.y > 1.0) {
                    continue;
                }
                let gone = abs(t) * long;
                // It is seen through here if it passed here, or if this point
                // itself went that far.
                let theirs = length(smear(told(near_move_at(at))) * frame.size) * trust;
                let w = max(1.0 - smoothstep(theirs * 0.45, theirs * 0.6 + 1.0, gone), 1.0 - smoothstep(own * 0.45, own * 0.6 + 1.0, gone));
                let c = sample(at);
                sum += vec4<f32>(c.rgb * c.a, c.a) * w;
                weight += w;
            }
            let mean = sum / weight;
            out = vec4<f32>(mean.rgb / max(mean.a, 1e-5), mean.a);
        }
    }
    return out;
}
