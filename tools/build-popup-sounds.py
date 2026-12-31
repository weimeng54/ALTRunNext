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
    tap = resonator(t, duration, [(1040, .64, .016), (1800, .22, .009), (2920, .10, .005)])
    return tap + body(t, duration, 365, .17)


def ping(t, duration, noise):
    phase = 920 * t + 165 * .014 * (1 - exp(-t / .014))
    fundamental = .72 * sin(2 * pi * phase) * contour(t, .010, .021, duration)
    shimmer = resonator(t, duration, [(2050, .14, .009), (3000, .07, .005)])
    return fundamental + shimmer + body(t, duration, 415, .14)


def snap(t, duration, noise):
    click = .24 * noise * contour(t, .007, .006, duration)
    parts = [(850, .57, .014), (1490, .17, .009), (2350, .08, .006)]
    return click + resonator(t, duration, parts, attack=.008) + body(t, duration, 310, .23)


def glass(t, duration, noise):
    # Inharmonic overtones decay independently to give the note a glassy edge.
    modes = [(990, .58, .022), (1630, .24, .013), (2450, .14, .008), (3410, .07, .005)]
    return resonator(t, duration, modes, attack=.012) + body(t, duration, 435, .12)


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
