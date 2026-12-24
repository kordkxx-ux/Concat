#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
# SPDX-FileCopyrightText: 2026 Zakk Media
"""Fits the drum finder's two lines and writes them where it reads them.

    cd src && python3 scripts/hits.py [--check] [FOLDER]

Drum samples come from npm (recorded kits and the TR-707, 808 and 909) into
FOLDER, a scratch one when left out. They are laid at known times in six
patterns, under nothing, basses, chords and a made-up voice, and pushed into
a limiter as a master is. The finder says what it hears at every place
something may have been hit (`examples/hits_told.rs`), a logistic line is
fitted to that, and a second one to how like the surest hits each is; see
crates/concat-footage/src/hits.rs. Nothing of the samples is kept in the
repository, only the lines: crates/concat-footage/src/hits/lines.rs.

It prints how the lines do on kits they were not fitted on. --check only
says how the lines that are there do, and writes nothing. Needs ffmpeg,
numpy and scipy.
"""

import json
import os
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import numpy as np
from scipy.optimize import minimize
from scipy.signal import butter, sawtooth, sosfilt

RATE = 44100
SRC = Path(__file__).resolve().parent.parent
LINES = SRC / "crates/concat-footage/src/hits/lines.rs"
SHAPE = 24
# A hit counts as found within this many seconds of where it was laid.
NEAR = 0.04

PACKAGES = {
    "own": "@bundling-server-example/drum-samples/-/drum-samples-0.1.3.tgz",
    "kit": "@fluid-music/kit/-/kit-4.0.3.tgz",
    "707": "@fluid-music/tr-707/-/tr-707-0.0.3.tgz",
    "808": "@fluid-music/tr-808/-/tr-808-0.0.2.tgz",
    "909": "@fluid-music/tr-909/-/tr-909-0.0.4.tgz",
}

# Kick, snare, hat, open hat; and the fold, so that no kit is judged by a
# line that was fitted on its samples.
KITS = {
    "recorded": (0, "own/Kick-01 own/Kick-02 own/Kick-03", "own/Snr-01 own/Snr-02 own/Snr-03", "own/ClHat-01 own/ClHat-02", "own/OpHat-01"),
    "mixed": (0, "kit/kick-electronic-000 909/BT0A0D7", "own/Flam-01 own/Snr-02", "own/ClHat-03", "707/HhO"),
    "808": (1, "808/BD0000 808/BD1010 808/BD2525 808/BD5050 808/BD7575", "808/SD0000 808/SD1010 808/SD2525 808/SD5050 808/SD7575", "808/CH", "808/OH00 808/OH10"),
    "808-clap": (1, "808/BD0000 808/BD1010 808/BD2525 808/BD5050 808/BD7575", "808/CP", "808/CH", "808/OH00 808/OH10"),
    "707": (2, "707/BassDrum1 707/BassDrum2", "707/Snare1 707/Snare2", "707/HhC", "707/HhO"),
    "707-clap": (2, "707/BassDrum1 707/BassDrum2", "707/HandClap", "707/HhC", "707/HhO"),
    "909": (3, "909/BT0A0D0 909/BT3AAD0 909/BT7AADA", "909/ST0T0S7 909/ST7T7SA 909/ST3T3S7", "909/HHCD4", "909/HHOD6"),
    "909-clap": (3, "909/BT0A0D0 909/BT3AAD0 909/BT7AADA", "909/HANDCLP1 909/HANDCLP2", "909/HHCD4", "909/HHOD6"),
    "studio": (4, "kit/kick-acoustic-000 kit/kick-acoustic-001 kit/kick-acoustic-002 kit/kick-acoustic-003", "kit/snare-000 kit/snare-001", "kit/tambourine-000 kit/tambourine-002", "own/OpHat-02"),
}

# Sixteenths of a bar: kick, snare, hat, open hat; and the tempo.
PATTERNS = [
    (126, "x...x...x...x...", "....x.......x...", "x.x.x.x.x.x.x.x.", "..x...x...x...x."),
    (92, "x.....x.x.......", "....x.......x..x", "x.x.x.x.x.x.x.x.", "................"),
    (142, "x.....x...x.....", "........x.......", "xxxxxxxxxxxxxxxx", "......x........."),
    (174, "x.........x.....", "....x.......x...", "x.x.x.x.x.x.x.x.", "................"),
    (118, "x.......x.x.....", "....x.......x...", "x...x...x...x...", "..............x."),
    (98, "x...x...x...x...", "...x..x....x..x.", "x.x.x.x.x.x.x.x.", "................"),
]
UNDER = ["", "bass", "pluck pad", "long pad", "pad voice", "bass voice", "long voice pad"]


def samples(folder):
    """Every sample by its name in KITS, evened out in loudness."""
    found = {}
    for name, package in PACKAGES.items():
        into = folder / "samples" / name
        if not into.is_dir():
            print(f"fetching {package}", file=sys.stderr)
            with tempfile.TemporaryDirectory() as part:
                file = Path(part) / "package.tgz"
                urllib.request.urlretrieve(f"https://registry.npmjs.org/{package}", file)
                into.mkdir(parents=True)
                with tarfile.open(file) as archive:
                    archive.extractall(into, filter="data")
        for path in into.rglob("*"):
            if path.suffix.lower() == ".wav":
                found[f"{name}/{path.stem.removeprefix('CYCdh_K1close_')}"] = path

    def load(name):
        raw = subprocess.run(
            ["ffmpeg", "-v", "error", "-i", found[name], "-ac", "1", "-ar", str(RATE), "-f", "f32le", "-"],
            capture_output=True, check=True,
        ).stdout
        sound = np.frombuffer(raw, "<f4").astype(float)
        begun = np.argmax(np.abs(sound) > 0.05 * np.abs(sound).max())
        sound = sound[max(0, begun - 20):][: int(RATE * 1.2)]
        return sound / np.sqrt((sound[: int(0.08 * RATE)] ** 2).mean()) * 0.1

    return {
        kit: [[load(name) for name in names.split()] for names in rows]
        for kit, (_, *rows) in KITS.items()
    }


def backing(under, step, seconds, dice):
    """What plays with the drums."""
    count = int(RATE * seconds)
    root = 55 * 2 ** (dice.integers(-3, 5) / 12)

    def note(into, pitch, begin, end, saw, loud, fall, attack=0.006):
        first, last = int(begin * RATE), min(count, int(end * RATE))
        if last > first:
            at = np.arange(last - first) / RATE
            wave = sawtooth(2 * np.pi * pitch * at) if saw else np.sin(2 * np.pi * pitch * at)
            shape = np.minimum(1, at / attack) * np.minimum(1, (at[-1] - at) / 0.01)
            into[first:last] += wave * shape * np.exp(-at * fall) * loud

    def dull(sound, over):
        return sosfilt(butter(4, over, "low", fs=RATE, output="sos"), sound)

    out = np.zeros(count)
    steps = int(seconds / step)
    if "bass" in under or "pluck" in under:
        line = np.zeros(count)
        for at in range(steps):
            if dice.random() < 0.45:
                pitch = root * 2 ** (dice.choice([0, 3, 5, 7]) / 12)
                note(line, pitch, at * step + 0.05, (at + dice.integers(1, 4)) * step + 0.05, "pluck" in under, 0.07, 3)
        out += dull(line, 500)
    if "long" in under:
        for at in range(0, steps, 16):
            note(out, root * 2 ** (dice.choice([0, 3, 5]) / 12), at * step + 0.05, (at + 16) * step + 0.05, False, 0.12, 0.3)
    if "pad" in under:
        chords = np.zeros(count)
        for at in range(0, steps, 8):
            for tone in (0, 3, 7, 10):
                pitch = root * 4 * 2 ** ((tone + [0, 5, -2, 3][at // 8 % 4]) / 12)
                note(chords, pitch, at * step + 0.05, (at + 8) * step + 0.05, True, 0.04, 0.5)
        out += dull(chords, 3500)
    if "voice" in under:
        # Hummed notes with hisses between them.
        at = 0.3
        while at < seconds - 1:
            long = dice.uniform(0.12, 0.4)
            note(out, dice.uniform(110, 300), at, at + long, True, 0.08, 1, 0.03)
            at += long
            if dice.random() < 0.5:
                many = int(dice.uniform(0.05, 0.13) * RATE)
                hiss = sosfilt(butter(4, 3500, "high", fs=RATE, output="sos"), dice.normal(0, 1, many))
                first = int(at * RATE)
                out[first:first + many] += hiss * np.hanning(many) * dice.uniform(0.03, 0.09)
                at += many / RATE
            at += dice.uniform(0, 0.3)
    return out


def song(folder, name, kit, pattern, under, seed, seconds=20.0):
    """Writes one song; where its kicks and snares are."""
    dice = np.random.default_rng(seed)
    tempo, *rows = PATTERNS[pattern]
    step = 60 / tempo / 4
    drums = [1, 0.7, 1.3][seed % 3]
    out = np.zeros(int(RATE * (seconds + 3)))
    laid = [[], []]
    for row, (steps, loud) in enumerate(zip(rows, (1.0, 0.9, 0.35, 0.35))):
        for at in range(int((seconds - 0.5) / step)):
            # A bar with no kick, where a bass is on its own.
            if steps[at % 16] != "x" or (row == 0 and 128 <= at < 144):
                continue
            time = at * step + 0.05 + dice.normal(0, 0.003)
            sample = kit[row][dice.integers(len(kit[row]))]
            first = int(time * RATE)
            out[first:first + len(sample)] += sample * loud * dice.uniform(0.6, 1) * drums
            if row < 2:
                laid[row].append(time)
    out = out[: int(RATE * seconds)] + backing(under, step, seconds, dice)
    out = np.tanh(out / np.abs(out).max() * 2.2) * 0.9
    file = folder / f"{name}.wav"
    subprocess.run(
        ["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE), "-ac", "1", "-i", "-", file],
        input=out.astype("<f4").tobytes(), check=True,
    )
    return str(file), laid


def fit(told, right, hold):
    """A logistic line, held towards nothing."""
    middle, spread = told.mean(0), told.std(0) + 1e-9
    even = np.c_[(told - middle) / spread, np.ones(len(told))]

    def loss(line):
        sure = even @ line
        wrong = 1 / (1 + np.exp(-sure)) - right
        held = np.r_[line[:-1], 0]
        return (np.logaddexp(0, sure) - right * sure).sum() + hold * held @ held, even.T @ wrong + 2 * hold * held

    line = minimize(loss, np.zeros(even.shape[1]), jac=True, method="L-BFGS-B").x
    weights = line[:-1] / spread
    return weights, line[-1] - middle @ weights


def alike(told, line):
    """hits.rs's `alike`."""
    sure = told @ line[0] + line[1]
    top = np.argsort(-sure, kind="stable")[: max(4, len(sure) * 6 // 100)]
    shape = told[:, :SHAPE]
    pattern = np.sort(shape[top], 0)[int((len(top) - 1) * 0.5 + 0.5)]
    like = shape @ pattern / max(np.linalg.norm(pattern), 1e-9)
    return np.c_[sure, sure - sure[top].mean(), like, like * like]


def picked(times, sure):
    """The hits among the candidates; of two within 60 ms, the surer."""
    out = []
    for time, here in zip(times, sure):
        if here > 0:
            if out and time <= out[-1][0] + 0.0601:
                out[-1] = max(out[-1], (time, here), key=lambda hit: hit[1])
            else:
                out.append((time, here))
    return [time for time, _ in out]


def right(times, laid):
    out = np.zeros(len(times))
    for time in laid:
        nearest = np.argmin(np.abs(times - time))
        out[nearest] = abs(times[nearest] - time) < NEAR
    return out


def lines(songs, drum):
    """Both lines, fitted to some songs."""
    answers = np.concatenate([right(one["times"], one["laid"][drum]) for one in songs])
    first = fit(np.vstack([one["told"] for one in songs]), answers, 1.6)
    again = fit(np.vstack([alike(one["told"], first) for one in songs]), answers, 1.6)
    # A hit missed is seen sooner than one too many.
    return first, (again[0], again[1] + 0.2)


def score(songs, drum, heard):
    """How the hits `heard` gives match those laid, by kit and in all."""
    tally, off = {}, []
    for one in songs:
        left = sorted(heard(one))
        found = 0
        for time in one["laid"][drum]:
            near = min(left, key=lambda at: abs(at - time), default=None)
            if near is not None and abs(near - time) <= NEAR:
                left.remove(near)
                found += 1
                off.append(near - time)
        row = np.array([found, len(one["laid"][drum]), found + len(left)])
        for name in ("all", one["kit"]):
            tally[name] = tally.get(name, 0) + row
    for name, (found, laid, said) in tally.items():
        print(f"  {name:9} found {found / max(laid, 1):.2f} of them, {found / max(said, 1):.2f} of those said are right")
    print(f"  off by {1000 * np.mean(off):+.1f} ms, give or take {1000 * np.std(off):.1f}")


def written(numbers, indent):
    rows = []
    for start in range(0, len(numbers), 8):
        rows.append(" " * indent + " ".join(f"{value:.4f}," for value in numbers[start:start + 8]))
    return "\n".join(rows)


def write(fitted):
    out = [
        "// SPDX-License-Identifier: AGPL-3.0-or-later",
        "// SPDX-FileCopyrightText: 2026 Zakk Media",
        "",
        "//! The lines a kick and a snare are told by. Written by",
        "//! `src/scripts/hits.py`: run it again rather than changing them here.",
        "",
        "use super::Line;",
    ]
    for name, what, (first, again) in zip(("KICK", "SNARE"), ("a kick", "a snare or a clap"), fitted):
        out += [
            "",
            f"/// How like {what} a candidate is.",
            f"pub(super) const {name}: Line = Line {{",
            "    weights: [",
            written(first[0], 8),
            "    ],",
            f"    bias: {first[1]:.4f},",
            f"    again: [{', '.join(f'{value:.4f}' for value in again[0])}],",
            f"    again_bias: {again[1]:.4f},",
            "};",
        ]
    LINES.write_text("\n".join(out) + "\n")
    subprocess.run(["rustfmt", "--edition", "2024", LINES], check=True)


def main():
    given = [one for one in sys.argv[1:] if one != "--check"]
    folder = Path(given[0]) if given else Path(tempfile.mkdtemp(prefix="hits-"))
    songs_in = folder / "songs"
    songs_in.mkdir(parents=True, exist_ok=True)
    kits = samples(folder)
    asked = []
    for turn in range(3):
        for index, kit in enumerate(KITS):
            for pattern in range(len(PATTERNS)):
                seed = turn * 1000 + index * len(PATTERNS) + pattern
                asked.append((f"{kit}-{pattern}-{turn}", kit, pattern, UNDER[(seed + turn) % len(UNDER)], seed))
    cores = os.cpu_count() or 1
    with ThreadPoolExecutor(cores) as pool:
        made = list(pool.map(lambda a: song(songs_in, a[0], kits[a[1]], a[2], a[3], a[4]), asked))
    tool = ["cargo", "run", "--release", "-q", "-p", "concat-footage", "--example", "hits_told", "--"]
    if "HITS_TOLD" in os.environ:
        tool = [os.environ["HITS_TOLD"]]
    files = [file for file, _ in made]
    with ThreadPoolExecutor(cores) as pool:
        said = pool.map(
            lambda part: subprocess.run(tool + part, cwd=SRC, capture_output=True, check=True, text=True).stdout,
            [files[start::cores] for start in range(cores)],
        )
        heard = {one["file"]: one for one in (json.loads(line) for text in said for line in text.splitlines())}
    songs = []
    for (_, kit, *_), (file, laid) in zip(asked, made):
        told = heard[file]["told"]
        songs.append({
            "kit": kit, "fold": KITS[kit][0], "laid": laid, "heard": (heard[file]["kicks"], heard[file]["snares"]),
            "times": np.array([time for time, _ in told]), "told": np.array([row for _, row in told]),
        })

    fitted = []
    for drum, name in enumerate(("kicks", "snares")):
        if "--check" in sys.argv:
            print(f"{name}, as the finder has them:")
            score(songs, drum, lambda one: one["heard"][drum])
            continue
        apart = {
            fold: lines([one for one in songs if one["fold"] != fold], drum)
            for fold in {one["fold"] for one in songs}
        }

        def hear(one):
            first, again = apart[one["fold"]]
            return picked(one["times"], alike(one["told"], first) @ again[0] + again[1])

        print(f"{name}, each kit by lines fitted on the others:")
        score(songs, drum, hear)
        fitted.append(lines(songs, drum))
    if fitted:
        write(fitted)
        print(f"wrote {LINES}")


if __name__ == "__main__":
    main()
