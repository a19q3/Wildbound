"""The Uncounted Shore. Rebuild the two stereo cues with NumPy and FFmpeg."""
from pathlib import Path
import subprocess

import numpy as np

RATE = 48000
ROOT = Path(__file__).resolve().parents[2] / "assets/voxygen/audio/soundtrack/orun"
TAU = 2 * np.pi


def render(title):
    duration = 10 if title else 24
    dry = np.zeros((duration * RATE, 2))
    rng = np.random.default_rng(461)

    def voice(kind, key, when, length, power, pan):
        start = round(when * RATE)
        t = np.arange(min(round(length * RATE), len(dry) - start)) / RATE
        hz = 440 * 2 ** ((key - 69) / 12)
        phase = TAU * hz * t
        if kind == "clay":
            # The foot and rim ring at slightly different rates.
            tone = sum(a * np.sin(phase * n) * np.exp(-t / decay)
                       for n, a, decay in [(1, .88, .84), (1.003, .28, .47),
                                           (2.71, .21, .19), (4.23, .10, .07)])
            tone *= 1 - np.exp(-t / .003)
        elif kind == "string":
            # Damped attacks with a small amount of stretch on the high partials.
            tone = sum(np.sin(phase * n * (1 + .00015 * n*n)) *
                       np.exp(-t * (.58 + n * .52)) / n
                       for n in range(1, 8))
            tone *= 1 - np.exp(-t / .008)
        else:
            reed = kind == "reed"
            attack = .13 if reed else .52
            tone = np.zeros(len(t))
            for detune in ([0] if reed else [-.0024, .0003, .0021]):
                phi = rng.uniform(0, TAU)
                vibrato = np.sin(t * TAU * rng.uniform(4.5, 5.1) + phi)
                v = phase * (1 + detune) + phi + hz * .00051 * vibrato
                spectrum = [1, .19, .25, .05] if reed else [.72, .49, .31, .14, .09, .05]
                tone += sum(a * np.sin(v * n) for n, a in enumerate(spectrum, 1))
            if reed:
                breath = np.convolve(rng.normal(size=len(t)), np.hanning(14) / 60, "same")
                tone += breath * (.5 + 1.7 * np.exp(-t / .12))
            else:
                tone *= .38
            env = np.minimum(1, np.minimum(t / attack, (length - t) / (.32 if reed else .85)))
            tone *= np.sin(np.pi * env * .5)**2 * (.94 + .06 * np.sin(3.7 * t))
        tone *= np.minimum(1, (length - t) / .1)
        dry[start:start + len(t)] += (power * tone[:, None] *
                                      np.sqrt([.5 - pan / 2, .5 + pan / 2]))

    # A three-beat call. The title finally supplies the missing downbeat.
    if not title:
        chords = [(38, 45, 52, 57), (35, 42, 50, 57), (31, 38, 47, 54),
                  (40, 47, 55, 62), (33, 45, 50, 59), (33, 40, 52, 57)]
        melody = [(4.22, 69, 1.64), (5.75, 71, .82), (6.48, 76, 1.92),
                  (8.37, 74, 2.38), (10.58, 69, 1.1), (12.1, 67, 1.83),
                  (13.84, 66, .76), (14.51, 62, 1.8), (16.24, 64, 2.94)]
        for bar, keys in enumerate([(74, 81, 76), (71, 78, 73), (67, 74, 71),
                                    (76, 71, 67), (69, 76, 71)]):
            for i, key in enumerate(keys):
                voice("clay", key, .21 + 4 * bar + i, 3, [.29, .16, .21][i], -.48 + .42*i)
    else:
        chords = [(31, 38, 47, 54), (38, 45, 54, 59)]
        melody = [(.13, 74, 1.81), (1.8, 81, 1.09), (2.77, 76, 1.43), (4.06, 74, 3.83)]
        for t, note in [(0, 62), (.11, 69), (.25, 78), (3.96, 74), (4.09, 81), (4.33, 88)]:
            voice("clay", note, t, 3, .18, .42 if note > 74 else -.42)

    for bar, chord in enumerate(chords):
        for i, key in enumerate(chord):
            when = 4 * bar + .043 * i
            voice("bow", key, when, 4.95, [.34, .24, .21, .18][i], [0, .54, -.69, .32][i])
            if bar < 5:
                voice("string", key + 12, when + [0, .48, 1.5, 2.25][i],
                      2.6, .22 - i * .025, .46 - .23*i)
    for when, key, length in melody:
        voice("reed", key, when, length, .29, -.16)

    # Short bank reflections followed by a diffuse, darker stone arcade.
    size = 1 << (len(dry) + 3*RATE).bit_length()
    mono = np.fft.rfft(dry.mean(axis=1), size)
    for ch in range(2):
        t = np.arange(3 * RATE) / RATE
        ir = rng.normal(size=len(t)) * np.exp(-t * 3.1)
        ir[:2100] = 0
        ir = np.convolve(ir, np.hanning(24), "same")
        ir *= .15 / np.linalg.norm(ir)
        for ms, gain in [(43, .19), (89, -.1), (154, .08)]:
            ir[(ms + 12 * ch) * RATE // 1000] += gain
        dry[:, ch] += np.fft.irfft(mono * np.fft.rfft(ir, size), size)[:len(dry)]
    dry[-2*RATE:] *= np.linspace(1., 0., 2*RATE)[:, None]**2
    dry *= min(.68 / np.max(np.abs(dry)), .079 / np.sqrt(np.mean(dry**2)))
    return dry.astype("<f4").tobytes()


if __name__ == "__main__":
    ROOT.mkdir(exist_ok=True)
    for name in ["three_marks", "the_fourth"]:
        subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE),
                        "-ac", "2", "-i", "-", "-c:a", "libvorbis", "-q:a", "5",
                        "-fflags", "+bitexact", "-flags:a", "+bitexact", str(ROOT / f"{name}.ogg")],
                       check=True, input=render(name == "the_fourth"))
