// SPDX-License-Identifier: AGPL-3.0-or-later
// SPDX-FileCopyrightText: 2026 Zakk Media

//! A number that follows a sound: hits, or a band's loudness, turned into
//! the keys that play it. The keys are plain ones, so what they do is the
//! same in the preview and the export and each can be moved by hand.

/// How long before a hit the number sets off at the latest, so that the
/// frame the hit is heard on already shows it.
const LEAD: f64 = 0.02;
/// How a number falls after a hit: fast, then slower and slower, but not so
/// fast that a frame a little after the hit has missed it.
const FALL: [f64; 4] = [0.25, 0.46, 0.45, 0.94];
const LINE: [f64; 4] = [0.0, 0.0, 1.0, 1.0];
/// Times a second a band's loudness is followed.
const STEPS: f64 = 100.0;
/// How long before the start a band is followed from, so that the number
/// starts where the sound had brought it.
const BEFORE: f64 = 2.0;
/// How far off the followed loudness its keys may be.
const CLOSE: f64 = 0.02;
/// Keys one number is given at most: past that they are laid less closely.
const MOST: usize = 2000;

/// How a number follows a sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    /// Hits and loudness under this do nothing, 0 to 1.
    pub threshold: f64,
    /// Seconds from rest to the full.
    pub attack: f64,
    /// Seconds from the full back to rest.
    pub release: f64,
}

/// A key: how far from rest to the full the number is at a moment, and how
/// it comes there from the key before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// Seconds from the clip's start.
    pub at: f64,
    /// 0 at rest, 1 at the full.
    pub level: f64,
    /// The control points of the curve from the key before.
    pub ease: [f64; 4],
}

/// The keys that jump on every hit, each as far as it is hard, and fall
/// back after it. `hits` are in order, in seconds from the start of a clip
/// `long` seconds long; those before it that still ring are heard too.
pub fn on_hits(hits: &[(f64, f64)], long: f64, shape: &Shape) -> Vec<Point> {
    let attack = shape.attack.max(0.0);
    let release = shape.release.max(LEAD);
    let mut points: Vec<Point> = Vec::new();
    for (time, force) in hits {
        let force = force.clamp(0.0, 1.0);
        if force <= 0.0 || force < shape.threshold || *time > long + LEAD {
            continue;
        }
        let from = time - LEAD;
        let level = level_at(&points, from);
        // Under one that still rings louder, or is on its way there, it is
        // not seen.
        let rising = points
            .len()
            .checked_sub(2)
            .map(|index| points[index])
            .filter(|top| top.at > from);
        if force <= rising.map_or(level, |top| top.level) {
            continue;
        }
        cut(&mut points, from, level);
        let top = from + (attack * (force - level)).max(LEAD);
        points.push(Point {
            at: top,
            level: force,
            ease: LINE,
        });
        points.push(Point {
            at: top + release,
            level: 0.0,
            ease: FALL,
        });
    }
    within(points, long)
}

/// The keys that follow a loudness of 0 to 1, given by seconds from the
/// start of a clip `long` seconds long. What is over the threshold is spread
/// over the whole way.
pub fn on_level(loud: impl Fn(f64) -> f64, long: f64, shape: &Shape) -> Vec<Point> {
    let step = 1.0 / STEPS;
    let room = (1.0 - shape.threshold).max(1e-6);
    let mut now = 0.0_f64;
    let first = -(BEFORE * STEPS) as i64;
    let last = (long * STEPS).ceil() as i64;
    let mut track: Vec<(f64, f64)> = Vec::new();
    for index in first..=last {
        let at = (index as f64 * step).min(long);
        let wanted = ((loud(at) - shape.threshold) / room).clamp(0.0, 1.0);
        now = if wanted > now {
            wanted.min(now + step / shape.attack.max(step))
        } else {
            wanted.max(now - step / shape.release.max(step))
        };
        if index >= 0 {
            track.push((at, now));
        }
    }
    if track.iter().all(|(_, level)| *level < CLOSE) {
        return Vec::new();
    }
    let mut close = CLOSE;
    let mut kept = thinned(&track, close);
    while kept.len() > MOST {
        close *= 1.5;
        kept = thinned(&track, close);
    }
    kept.into_iter()
        .map(|(at, level)| Point {
            at,
            level,
            ease: LINE,
        })
        .collect()
}

/// The level some keys give at a moment; rest before the first and after
/// the last.
fn level_at(points: &[Point], at: f64) -> f64 {
    let next = points.partition_point(|point| point.at < at);
    if let Some(on) = points.get(next).filter(|on| on.at == at) {
        return on.level;
    }
    let (Some(b), Some(a)) = (points.get(next), next.checked_sub(1).map(|i| &points[i])) else {
        return 0.0;
    };
    let share = (at - a.at) / (b.at - a.at).max(1e-9);
    a.level + (b.level - a.level) * split(b.ease, share).1
}

/// Ends the keys at `at`, where they give `level`: the curve that runs over
/// it keeps its shape up to there.
fn cut(points: &mut Vec<Point>, at: f64, level: f64) {
    let keep = points.partition_point(|point| point.at < at);
    let ease = match (keep.checked_sub(1).map(|i| points[i]), points.get(keep)) {
        (Some(a), Some(b)) => split(b.ease, (at - a.at) / (b.at - a.at).max(1e-9)).0,
        _ => LINE,
    };
    points.truncate(keep);
    points.push(Point { at, level, ease });
}

/// The keys from 0 to `long`, with one at the start and, where a curve runs
/// over it, one at the end. None when nothing happens there.
fn within(mut points: Vec<Point>, long: f64) -> Vec<Point> {
    if points.last().is_some_and(|last| last.at > long) {
        let level = level_at(&points, long);
        cut(&mut points, long, level);
    }
    let level = level_at(&points, 0.0);
    let first = points.partition_point(|point| point.at <= 0.0);
    // What is left of the curve the clip starts in.
    if let (Some(a), Some(b)) = (
        first.checked_sub(1).map(|i| points[i]),
        points.get_mut(first),
    ) {
        b.ease = rest_of(b.ease, -a.at / (b.at - a.at).max(1e-9));
    }
    points.drain(..first);
    if points.is_empty() || (level <= 0.0 && points.iter().all(|point| point.level <= 0.0)) {
        return Vec::new();
    }
    points.insert(
        0,
        Point {
            at: 0.0,
            level,
            ease: LINE,
        },
    );
    points
}

/// The curve's first part, up to `share` of its time, as a curve of its
/// own; and how far along the whole is there.
fn split(ease: [f64; 4], share: f64) -> ([f64; 4], f64) {
    let share = share.clamp(0.0, 1.0);
    let [x1, y1, x2, y2] = ease;
    let of = |p1: f64, p2: f64, t: f64| {
        let u = 1.0 - t;
        3.0 * u * u * t * p1 + 3.0 * u * t * t * p2 + t * t * t
    };
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..40 {
        let middle = (low + high) / 2.0;
        if of(x1, x2, middle) < share {
            low = middle;
        } else {
            high = middle;
        }
    }
    let t = (low + high) / 2.0;
    let (x, y) = (of(x1, x2, t), of(y1, y2, t));
    if x < 1e-6 || y < 1e-6 {
        return (LINE, y);
    }
    // De Casteljau's first half, stretched back to the unit square.
    let first = |p1: f64, whole: f64| (t * p1 / whole).clamp(0.0, 1.0);
    let second = |p1: f64, p2: f64, whole: f64| {
        ((2.0 * (1.0 - t) * t * p1 + t * t * p2) / whole).clamp(0.0, 1.0)
    };
    (
        [
            first(x1, x),
            first(y1, y),
            second(x1, x2, x),
            second(y1, y2, y),
        ],
        y,
    )
}

/// The curve from `share` of its time on, as a curve of its own: its first
/// part backwards.
fn rest_of(ease: [f64; 4], share: f64) -> [f64; 4] {
    let turned = |[x1, y1, x2, y2]: [f64; 4]| [1.0 - x2, 1.0 - y2, 1.0 - x1, 1.0 - y1];
    turned(split(turned(ease), 1.0 - share).0)
}

/// The fewest of the points that a line through them stays `close` to the
/// rest with (Ramer, Douglas and Peucker's).
fn thinned(track: &[(f64, f64)], close: f64) -> Vec<(f64, f64)> {
    if track.len() < 3 {
        return track.to_vec();
    }
    let mut keep = vec![false; track.len()];
    keep[0] = true;
    keep[track.len() - 1] = true;
    let mut left = vec![(0, track.len() - 1)];
    while let Some((from, to)) = left.pop() {
        let (a, b) = (track[from], track[to]);
        let pace = (b.1 - a.1) / (b.0 - a.0).max(1e-9);
        let worst = (from + 1..to)
            .map(|index| {
                let (at, level) = track[index];
                (index, (level - a.1 - pace * (at - a.0)).abs())
            })
            .max_by(|one, two| one.1.total_cmp(&two.1));
        if let Some((index, off)) = worst
            && off > close
        {
            keep[index] = true;
            left.push((from, index));
            left.push((index, to));
        }
    }
    track
        .iter()
        .zip(keep)
        .filter(|(_, keep)| *keep)
        .map(|(point, _)| *point)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPE: Shape = Shape {
        threshold: 0.2,
        attack: 0.0,
        release: 0.4,
    };

    fn in_order(points: &[Point], long: f64) {
        assert!(
            points.windows(2).all(|two| two[0].at < two[1].at),
            "{points:?}"
        );
        assert!(points[0].at == 0.0 && points[points.len() - 1].at <= long);
        for point in points {
            assert!((0.0..=1.0).contains(&point.level));
            assert!(
                point.ease.iter().all(|n| (0.0..=1.0).contains(n)),
                "{point:?}"
            );
        }
    }

    #[test]
    fn each_hit_is_at_its_full_as_it_is_heard_and_is_over_after_the_release() {
        let points = on_hits(&[(1.0, 1.0), (2.0, 0.1), (3.0, 0.5)], 4.0, &SHAPE);
        in_order(&points, 4.0);
        let at = |t: f64| level_at(&points, t);
        assert_eq!(at(0.9), 0.0);
        assert!((at(1.0) - 1.0).abs() < 1e-9 && (at(3.0) - 0.5).abs() < 1e-9);
        assert!(at(1.2) > 0.05 && at(1.2) < 0.4, "falls fast at first");
        assert!(at(1.41) < 1e-9);
        assert_eq!(at(2.0), 0.0, "under the threshold");
    }

    #[test]
    fn an_attack_puts_the_full_later() {
        let slow = Shape {
            attack: 0.2,
            ..SHAPE
        };
        let points = on_hits(&[(1.0, 1.0)], 4.0, &slow);
        let top = points.iter().find(|point| point.level == 1.0).unwrap();
        assert!((top.at - 1.18).abs() < 1e-9);
    }

    #[test]
    fn a_hit_in_the_ring_of_another_goes_on_from_there() {
        let alone = on_hits(&[(1.0, 1.0)], 4.0, &SHAPE);
        let points = on_hits(&[(1.0, 1.0), (1.1, 0.05), (1.2, 0.8)], 4.0, &SHAPE);
        in_order(&points, 4.0);
        for step in 0..=18 {
            let at = 1.0 + f64::from(step) * 0.01;
            let (a, b) = (level_at(&alone, at), level_at(&points, at));
            assert!(
                (a - b).abs() < 1e-6,
                "the same up to the next: {at} {a} {b}"
            );
        }
        assert!((level_at(&points, 1.2) - 0.8).abs() < 1e-9);
        // One that is quieter than what still rings is not seen.
        assert_eq!(on_hits(&[(1.0, 1.0), (1.03, 0.3)], 4.0, &SHAPE), alone);
    }

    #[test]
    fn a_clip_that_starts_or_ends_in_a_ring_shows_its_part() {
        let whole = on_hits(&[(1.0, 1.0), (2.0, 1.0)], 4.0, &SHAPE);
        let part = on_hits(&[(-0.1, 1.0), (0.9, 1.0)], 1.0, &SHAPE);
        in_order(&part, 1.0);
        for step in 0..=100 {
            let at = f64::from(step) * 0.01;
            let (a, b) = (level_at(&whole, at + 1.1), level_at(&part, at));
            assert!((a - b).abs() < 1e-6, "{at}: {a} {b}");
        }
        assert!(on_hits(&[(-3.0, 1.0), (9.0, 1.0)], 1.0, &SHAPE).is_empty());
    }

    #[test]
    fn a_loudness_is_followed_closely_with_few_keys() {
        let loud = |at: f64| 0.5 + 0.5 * (at * 2.0).sin();
        let follow = Shape {
            threshold: 0.0,
            attack: 0.02,
            release: 0.02,
        };
        let points = on_level(loud, 10.0, &follow);
        in_order(&points, 10.0);
        assert!(points.len() < 80, "{} keys", points.len());
        for step in 0..1000 {
            let at = f64::from(step) * 0.01;
            assert!((level_at(&points, at) - loud(at)).abs() < 0.05, "{at}");
        }
        let gated = on_level(
            loud,
            10.0,
            &Shape {
                threshold: 0.5,
                ..follow
            },
        );
        assert_eq!(level_at(&gated, 2.4), 0.0, "under the threshold is rest");
        assert!(
            level_at(&gated, 0.785) > 0.95,
            "and the full is still the full"
        );
        assert!(on_level(|_| 0.0, 10.0, &follow).is_empty());
    }

    #[test]
    fn a_loudness_rises_and_falls_no_faster_than_asked() {
        let step = |at: f64| if (1.0..2.0).contains(&at) { 1.0 } else { 0.0 };
        let points = on_level(
            step,
            4.0,
            &Shape {
                threshold: 0.0,
                attack: 0.5,
                release: 1.0,
            },
        );
        assert!((level_at(&points, 1.25) - 0.5).abs() < 0.05);
        assert!((level_at(&points, 2.5) - 0.5).abs() < 0.05);
    }

    #[test]
    fn a_long_restless_sound_does_not_make_keys_without_end() {
        let restless = |at: f64| (at * 40.0).sin().abs();
        let quick = Shape {
            threshold: 0.0,
            attack: 0.0,
            release: 0.0,
        };
        assert!(on_level(restless, 600.0, &quick).len() <= MOST);
    }
}
