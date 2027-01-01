#!/usr/bin/env python3
"""Draws the pictures of the README and the installer: a dusk sky in a coarse
ordered dither. Needs numpy, Pillow and rsvg-convert.

    tools/art/art.py                 everything in docs/art
    tools/art/art.py setup FILE.bmp  the side of the Windows installer
    tools/art/art.py window SHOT OUT.webp WIDTH
    tools/art/art.py day OUT.webp SHOT SHOT SHOT SHOT
                                     the sky at four hours, from screenshots of a
                                     start page of 1400x860 at scale 2 without clock
"""
import io
import pathlib
import subprocess
import sys

import numpy as np
from PIL import Image, ImageDraw

ROOT = pathlib.Path(__file__).resolve().parents[2]
OUT = ROOT / "docs/art"

# From the night to the sun, around the colors of the logo.
DUSK = ["#0f0b1e", "#171027", "#25133f", "#3f1a5f", "#6a2178", "#a32785", "#e62f8c", "#ff5c5c", "#ff7a3d", "#ffa64d", "#ffd25e"]
SUN = ["#ff7a3d", "#ff9a47", "#ffba54", "#ffd25e", "#ffe6a3"]
SEA_SUN = ["#ff2e93", "#ff4779", "#ff5c5c", "#ff7a5a"]


def bayer(order=3):
    m = np.zeros((1, 1))
    for _ in range(order):
        m = np.block([[4 * m, 4 * m + 2], [4 * m + 3, 4 * m + 1]])
    return (m + 0.5) / m.size


def paint(value, palette):
    """`value` from 0 to 1 becomes two neighboring colors in a pattern."""
    height, width = value.shape
    colors = np.array([[int(c[i : i + 2], 16) for i in (1, 3, 5)] for c in palette], dtype=np.uint8)
    threshold = np.tile(bayer(), (height // 8 + 1, width // 8 + 1))[:height, :width]
    at = np.clip(value, 0, 1) * (len(palette) - 1)
    step = np.floor(at).astype(int)
    step = np.clip(step + (at - step > threshold), 0, len(palette) - 1)
    return colors[step]


def ridge(x, rough, seed):
    """Heights from 0 to 1 along a line, from several sizes of noise."""
    total = np.zeros_like(x)
    for i in range(5):
        points = np.random.default_rng(seed + i).random(80)
        total += np.interp(x * rough * 2**i, np.arange(80), points) * 0.5**i
    return total / 1.94


def land(picture, line, x, y):
    """The island of the start page, on both sides of the sun, and its double."""
    height, width = x.shape
    u = x / width
    # From, highest point, to, height, how rough, shade.
    for start, peak, end, tall, rough, shade in [
        (-0.16, 0.06, 0.37, 0.145, 7, 0.30),
        (-0.12, 0.17, 0.33, 0.085, 11, 0.16),
        (0.66, 0.90, 1.16, 0.125, 8, 0.30),
        (0.72, 1.02, 1.12, 0.080, 12, 0.16),
    ]:
        rise = np.clip((u - start) / (peak - start), 0, 1)
        fall = np.clip((end - u) / (end - peak), 0, 1)
        slope = np.minimum(rise, fall)
        slope = slope * slope * (3 - 2 * slope)
        top = slope * (0.35 + 0.95 * ridge(u + 0.3, rough, int(rough))) * tall * height
        # Haze lies at the foot of it.
        haze = np.clip(1 - (line - y) / (tall * height), 0, 1) ** 2
        above = (y < line) & (line - y < top)
        picture[above] = paint(shade * (0.55 + 0.75 * haze), DUSK)[above]
        below = (y >= line) & (y - line < top * 0.5) & (np.floor(y - line) % 4 != 3)
        picture[below] = paint(np.full_like(x, shade * 0.62), DUSK)[below]


def dusk(width, height, sun=None, horizon=0.62, radius=None, seed=7, island=False):
    """The sky, the sun of the logo on the horizon, and the water under it."""
    y, x = np.mgrid[0:height, 0:width].astype(float)
    line = round(height * horizon)
    cx = width / 2 if sun is None else sun * width
    r = radius or height * 0.27
    lean = r * 0.3

    up = np.clip(y / line, 0, 1)
    glow = np.exp(-np.hypot((x - cx) / (r * 3.4), (y - line) / (r * 1.7)) ** 2)
    sky = 0.05 + 0.5 * up**2.1 + 0.42 * glow
    # Long thin clouds, brighter near the sun.
    for cy, length, lift in [(0.5, 5.0, 0.05), (0.66, 3.6, 0.07), (0.8, 2.6, 0.07)]:
        drift = np.sin(x / (width * 0.045) + cy * 21) + 0.6 * np.sin(x / (width * 0.021) + cy * 50)
        band = np.exp(-(((y - cy * line) / (height * 0.014 * (2 + drift))) ** 2))
        sky -= lift * band * np.exp(-(((x - cx) / (r * length)) ** 2))

    down = np.clip((y - line) / (height - line), 0, 1)
    ripple = np.sin(y * 1.9 + 3 * np.sin(x / 23)) * (0.3 + down)
    path = np.exp(-(((x - cx) / (r * (0.95 + 1.5 * down) + 9 * ripple)) ** 2))
    water = 0.40 * (1 - down) ** 1.7 + 0.03 + 0.42 * path * (1 - down) ** 0.9 + 0.035 * ripple * (1 - down)
    picture = paint(np.where(y < line, sky, water), DUSK)

    if island:
        land(picture, line, x, y)

    rng = np.random.default_rng(seed)
    for _ in range(width * height // 900):
        sx, sy = rng.integers(0, width), int(rng.random() ** 1.6 * line * 0.72)
        if sy < height and sky[sy, sx] < 0.24:
            picture[sy, sx] = rng.choice([[110, 88, 160], [201, 182, 255], [255, 244, 224]])

    gap = max(1, round(r * 0.07))
    top = (np.hypot(x - cx + lean, y - line + gap) < r) & (y < line - gap)
    picture[top] = paint(np.clip((line - y) / r * 0.9 + (cx - x) / r * 0.25, 0, 1), SUN)[top]
    bottom = (np.hypot(x - cx - lean, y - line - gap) < r) & (y >= line + gap)
    # The water breaks the lower half into bands that get thinner.
    depth = (y - line) / r
    broken = (depth > 0.42) & (np.floor(y - line) % 7 < np.floor(depth * 4.4))
    picture[bottom & ~broken] = paint(np.clip(1 - depth, 0, 1), SEA_SUN)[bottom & ~broken]
    return Image.fromarray(picture)


def enlarge(picture, by):
    return picture.resize((picture.width * by, picture.height * by), Image.NEAREST)


def svg(path, width):
    png = subprocess.run(["rsvg-convert", "-w", str(width), path], check=True, capture_output=True).stdout
    return Image.open(io.BytesIO(png)).convert("RGBA")


def rounded(picture, radius):
    mask = Image.new("L", (picture.width * 4, picture.height * 4), 0)
    box = (0, 0, mask.width - 1, mask.height - 1)
    ImageDraw.Draw(mask).rounded_rectangle(box, radius * 4, fill=255)
    picture = picture.convert("RGBA")
    picture.putalpha(mask.resize(picture.size, Image.LANCZOS))
    return picture


def small(picture):
    """Few colors are the whole idea, so the file can have few too."""
    return picture.quantize(128, method=Image.Quantize.FASTOCTREE, dither=Image.Dither.NONE)


def banner():
    picture = enlarge(dusk(640, 250, horizon=0.47, radius=62, island=True), 3).convert("RGBA")
    name = svg(ROOT / "solene-logos/wordmark/solene-wordmark-cream.svg", 460)
    picture.alpha_composite(name, ((picture.width - name.width) // 2, 582))
    small(rounded(picture, 36)).save(OUT / "banner.png", optimize=True)


def strip():
    """A line between sections: night, sun in the middle, night."""
    width, height = 640, 8
    x = np.tile(np.linspace(-1, 1, width), (height, 1))
    picture = enlarge(Image.fromarray(paint(np.exp(-((x / 0.42) ** 2)) * 0.97, DUSK)), 3)
    small(rounded(picture, 12)).save(OUT / "strip.png", optimize=True)


def window(shot, out, width):
    """A screenshot with the round corners that the desktop gives it."""
    shot = Image.open(shot).convert("RGBA")
    shot = shot.resize((width, round(width * shot.height / shot.width)), Image.LANCZOS)
    shot = rounded(shot, round(width / 100))
    # A hairline, so that a white window has an edge on a white page.
    line = Image.new("RGBA", shot.size)
    box = (0, 0, shot.width - 1, shot.height - 1)
    ImageDraw.Draw(line).rounded_rectangle(box, round(width / 100), outline=(128, 128, 128, 110), width=max(1, width // 900))
    shot.alpha_composite(line)
    shot.save(out, quality=90, method=6)


def day(out, shots):
    """Two by two, from below the search field down."""
    wide, tall, gap = 990, 374, 20
    sheet = Image.new("RGBA", (2 * wide + gap, 2 * tall + gap))
    for i, shot in enumerate(shots):
        part = Image.open(shot).convert("RGB").crop((404, 800, 2784, 1699)).resize((wide, tall), Image.LANCZOS)
        sheet.paste(rounded(part, 20), (i % 2 * (wide + gap), i // 2 * (tall + gap)))
    sheet.save(out, quality=90, method=6)


if __name__ == "__main__":
    OUT.mkdir(parents=True, exist_ok=True)
    if sys.argv[1:2] == ["setup"]:
        enlarge(dusk(82, 157, horizon=0.7, radius=24), 2).save(sys.argv[2])
    elif sys.argv[1:2] == ["window"]:
        window(sys.argv[2], sys.argv[3], int(sys.argv[4]))
    elif sys.argv[1:2] == ["day"]:
        day(sys.argv[2], sys.argv[3:7])
    else:
        banner()
        strip()
