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
TARGET_RMS = .09
PEAK_LIMIT = .64
DECAY_SCALE = 1.6
# Give Windows audio processing time to drain the transient before the stream closes.
SILENT_TAIL_FRAMES = round(.100 * RATE)


def contour(t, attack, decay, duration):
    opening = sin(pi / 2 * min(1, t / attack)) ** 2
    closing = sin(pi / 2 * min(1, (duration - t) / .008)) ** 2
    return opening * exp(-t / (DECAY_SCALE * decay)) * closing


def tone(t, frequency):
    return sin(2 * pi * frequency * t)


def resonator(t, duration, modes, attack=.0014):
    return sum(
        weight * tone(t, frequency) * contour(t, attack, decay, duration)
        for frequency, weight, decay in modes
    )


def ceramic(t, duration, noise):
    return resonator(t, duration, [(1480, .57, .013), (2440, .31, .007), (3850, .12, .0035)])


def ping(t, duration, noise):
    phase = 1180 * t + 120 * .009 * (1 - exp(-t / .009))
    fundamental = .75 * sin(2 * pi * phase) * contour(t, .0023, .017, duration)
    shimmer = resonator(t, duration, [(2360, .19, .006), (3360, .07, .003)], attack=.0016)
    return fundamental + shimmer


def snap(t, duration, noise):
    click = .36 * noise * contour(t, .0008, .0028, duration)
    parts = [(1040, .52, .011), (1930, .24, .0055), (2850, .12, .0036)]
    return click + resonator(t, duration, parts, attack=.0010)


def glass(t, duration, noise):
    # Inharmonic overtones decay independently to give the note a glassy edge.
    modes = [(920, .53, .021), (1780, .31, .012), (2670, .22, .008), (3820, .085, .004)]
    return resonator(t, duration, modes, attack=.002)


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
        ("ceramic", 98, ceramic),
        ("clear-ping", 110, ping),
        ("snap", 88, snap),
        ("glass", 128, glass),
    ]
    OUT.mkdir(parents=True, exist_ok=True)
    for name, duration, generator in samples:
        save(name + ".wav", synthesize(generator, duration))


if __name__ == "__main__":
    main()
