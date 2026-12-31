# Copyright (c) 2026 GPT-6.1 Sol
# Licensed under the MIT License. See LICENSE file in the project root for full license information.

"""Synthesize four distinct, short launcher cues from oscillators and shaped noise."""

from array import array
from math import exp, pi, sin, sqrt
from pathlib import Path
from random import Random
import wave

RATE = 44_100
OUT = Path(__file__).resolve().parent.parent / "assets" / "popup-sounds"
LEVEL_WINDOW = round(.120 * RATE)
TARGET_RMS = .053
PEAK_LIMIT = .38
# Give Windows audio processing time to drain the transient before the stream closes.
SILENT_TAIL_FRAMES = round(.100 * RATE)


def contour(t, attack, decay, duration):
    opening = sin(pi / 2 * min(1, t / attack)) ** 2
    closing = sin(pi / 2 * min(1, (duration - t) / .008)) ** 2
    return opening * exp(-t / decay) * closing


def tone(t, frequency):
    return sin(2 * pi * frequency * t)


def resonator(t, duration, modes, attack=.010):
    return sum(
        weight * tone(t, frequency) * contour(t, attack, decay, duration)
        for frequency, weight, decay in modes
    )


def body(t, duration, frequency, strength):
    return strength * tone(t, frequency) * contour(t, .019, .033, duration)


def ceramic(t, duration, noise):
    modes = [(745, .72, .024), (1385, .18, .014), (2140, .08, .008)]
    return resonator(t, duration, modes) + body(t, duration, 360, .18)


def ping(t, duration, noise):
    # Slide downward through the body of the cue, as a droplet loses pitch.
    phase = 790 * t + 900 * .026 * (1 - exp(-t / .026))
    fundamental = .78 * sin(2 * pi * phase) * contour(t, .012, .032, duration)
    shimmer = .14 * sin(4 * pi * phase) * contour(t, .007, .012, duration)
    return fundamental + shimmer


def snap(t, duration, noise):
    click = .52 * noise * contour(t, .003, .006, duration)
    modes = [(465, .68, .021), (810, .26, .009), (1270, .09, .005)]
    return click + resonator(t, duration, modes, attack=.007) + body(t, duration, 265, .18)


def glass(t, duration, noise):
    modes = [(1560, .63, .017), (2370, .26, .013), (3430, .14, .009)]
    strike = resonator(t, duration, modes, attack=.008)
    echo_delay = .029
    if t >= echo_delay:
        strike += .54 * resonator(t - echo_delay, duration - echo_delay, modes, attack=.005)
    return strike


def synthesize(generator, milliseconds):
    duration = milliseconds / 1000
    rng = Random(815)
    band_state = previous_noise = 0.
    signal = []
    for i in range(round(duration * RATE)):
        sample = rng.uniform(-1, 1)
        band_state += .27 * (sample - band_state)
        high_band = band_state - previous_noise
        previous_noise += .08 * (band_state - previous_noise)
        signal.append(generator(i / RATE, duration, high_band))
    loudness = sqrt(sum(v * v for v in signal) / LEVEL_WINDOW)
    gain = min(TARGET_RMS / loudness, PEAK_LIMIT / max(abs(v) for v in signal))
    return array("h", (round(32767 * gain * v) for v in signal))


def save(name, frames):
    with wave.open(str(OUT / name), "wb") as output:
        output.setparams((1, 2, RATE, 0, "NONE", "not compressed"))
        output.writeframes(frames.tobytes() + bytes(2 * SILENT_TAIL_FRAMES))


def main():
    samples = [
        ("ceramic", 82, ceramic),
        ("clear-ping", 88, ping),
        ("snap", 76, snap),
        ("glass", 94, glass),
    ]
    OUT.mkdir(parents=True, exist_ok=True)
    for name, duration, generator in samples:
        save(name + ".wav", synthesize(generator, duration))


if __name__ == "__main__":
    main()
