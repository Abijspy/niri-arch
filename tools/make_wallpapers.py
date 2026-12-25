#!/usr/bin/env python3
"""Draw one layered-ridge wallpaper per palette. Needs: cairocffi numpy pillow.

Usage: make_wallpapers.py [WIDTH HEIGHT]    (default 2560 1440)
"""
import math, sys
from pathlib import Path
import cairocffi as cairo
import numpy as np
from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
W, H = (int(sys.argv[1]), int(sys.argv[2])) if len(sys.argv) > 2 else (2560, 1440)


def palette(path):
    out = {}
    for line in path.read_text().splitlines():
        key, _, value = line.partition("=")
        if value.startswith("#"):
            out[key] = tuple(int(value[i:i + 2], 16) / 255 for i in (1, 3, 5))
    return out


def mix(a, b, t):
    return tuple(x + (y - x) * t for x, y in zip(a, b))


def ridge(rng, base, amp, rough):
    x = np.linspace(0, 1, 400)
    y = np.zeros_like(x)
    for octave in range(6):
        f = rough * 2 ** octave
        y += np.sin(2 * math.pi * (f * x + rng.random())) * amp / 1.9 ** octave
    return x * W, base * H - y * H


def draw(p, seed):
    rng = np.random.default_rng(seed)
    s = cairo.ImageSurface(cairo.FORMAT_RGB24, W, H)
    c = cairo.Context(s)
    dark, warm = p["mantle"], p["accent"]
    sky = cairo.LinearGradient(0, 0, 0, H * .8)
    for t, col in ((0, dark), (.45, mix(dark, p["blue"], .28)), (.75, mix(dark, warm, .55)), (1, mix(p["accent2"], p["orange"], .45))):
        sky.add_color_stop_rgb(t, *col)
    c.set_source(sky); c.paint()
    for _ in range(170):
        x, y, r = rng.random() * W, rng.random() ** 1.6 * H * .45, .5 + rng.random() * 1.3
        c.set_source_rgba(*p["text"], .15 + rng.random() * .5)
        c.arc(x, y, r * W / 2560, 0, 7); c.fill()
    mx, my, r = W * .69, H * .36, H * .085
    glow = cairo.RadialGradient(mx, my, r * .9, mx, my, r * 6)
    glow.add_color_stop_rgba(0, *p["text"], .30); glow.add_color_stop_rgba(.35, *p["accent2"], .12); glow.add_color_stop_rgba(1, *p["accent2"], 0)
    c.set_source(glow); c.paint()
    c.set_source_rgb(*mix(p["text"], p["yellow"], .25)); c.arc(mx, my, r, 0, 7); c.fill()
    n = 6
    for i in range(n):
        t = i / (n - 1)
        xs, ys = ridge(rng, .57 + .085 * i, .060 - .005 * i, .8 + .35 * i)
        far = mix(mix(p["accent2"], p["orange"], .3), p["blue"], .45)
        top = mix(far, dark, .28 + .70 * t ** .7)
        g = cairo.LinearGradient(0, float(ys.min()), 0, float(ys.min()) + H * .30)
        g.add_color_stop_rgb(0, *top); g.add_color_stop_rgb(1, *mix(top, warm if i < 4 else dark, .22))
        c.move_to(0, H)
        for x, y in zip(xs, ys):
            c.line_to(float(x), float(y))
        c.line_to(W, H); c.close_path(); c.set_source(g); c.fill()
    a = np.frombuffer(s.get_data(), np.uint8).reshape(H, W, 4)[:, :, 2::-1]
    noise = rng.integers(-2, 3, (H, W, 1), np.int16)  # hides gradient banding
    return Image.fromarray(np.clip(a.astype(np.int16) + noise, 0, 255).astype(np.uint8))


for i, conf in enumerate(sorted((ROOT / "config/niri-arch/palettes").glob("*.conf"))):
    draw(palette(conf), 11 + i).save(ROOT / f"wallpapers/{conf.stem}.jpg", quality=90)
    print(conf.stem)
