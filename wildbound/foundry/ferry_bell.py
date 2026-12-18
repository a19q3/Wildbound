"""Original double stroke for the brass ferry rail. Rebuild with Python and FFmpeg."""
from array import array
from math import exp, sin, tau
from pathlib import Path
import subprocess
import sys

RATE = 48000
# Hum, prime, minor third, fifth and two split upper partials.
MODES = [(219, .37, .35), (440, .75, .43), (441.6, .39, .41),
         (530, .31, .27), (659, .37, .27), (895, .29, .18),
         (1207, .22, .11), (1580, .19, .10), (2312, .28, .036)]


def strike(t):
    if t < 0:
        return 0.
    return (1-exp(-t/.0012))*sum(
        gain*exp(-t/decay)*sin(tau*hz*t) for hz, gain, decay in MODES)


def render():
    data = array('f')
    for i in range(RATE*3):
        t = i/RATE
        signal = strike(t-.24) + .81*strike(t-1.24)
        data.append(signal*min(1., (3.-t)/.24))
    scale = .69/max(map(abs, data))
    data = array('f', (s*scale for s in data))
    if sys.byteorder != 'little':
        data.byteswap()
    return data.tobytes()


if __name__ == "__main__":
    path = Path(__file__).resolve().parents[2]/"assets/voxygen/audio/sfx/ambient/ferry_bell.ogg"
    subprocess.run(["ffmpeg", "-v", "error", "-y", "-f", "f32le", "-ar", str(RATE),
                    "-ac", "1", "-i", "-", "-c:a", "libvorbis", "-q:a", "4",
                    "-fflags", "+bitexact", "-flags:a", "+bitexact", str(path)],
                   check=True, input=render())
