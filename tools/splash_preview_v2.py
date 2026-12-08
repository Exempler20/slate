"""Slate splash preview v2 - fast render.

No caption. Wordmark, S mark, loader hairline, drifting background.
1600x900 @ 30 fps, 12 s.
"""
import os
import subprocess

import imageio_ffmpeg
import numpy as np
from PIL import Image, ImageDraw, ImageFont

W, H = 1600, 900
FPS = 30
DUR = 12.0
FRAMES = int(FPS * DUR)

INK = np.array([236, 237, 239], np.float32)
MUTED = np.array([150, 156, 162], np.float32)

f_word = ImageFont.truetype(r"C:\Windows\Fonts\segoeui.ttf", 118)


def ease_out(p):
    return 1 - (1 - p) ** 3


def ease_in_out(p):
    return 3 * p * p - 2 * p * p * p


def clamp01(x):
    return max(0.0, min(1.0, x))


def seg(t, a, b):
    return clamp01((t - a) / (b - a))


yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
ny = yy / H

top = np.array([13, 14, 17], np.float32)
bot = np.array([6, 7, 9], np.float32)
base = top[None, None, :] * (1 - ny[..., None]) + bot[None, None, :] * ny[..., None]

cx, cy = W * 0.5, H * 0.42
d = np.sqrt(((xx - cx) / (W * 0.62)) ** 2 + ((yy - cy) / (H * 0.62)) ** 2)
base += (np.clip(1.0 - d, 0, 1) ** 2.2)[..., None] * 9.0

vx = (xx - W / 2) / (W / 2)
vy = (yy - H / 2) / (H / 2)
base *= np.clip(1.0 - 0.42 * (vx ** 2 + vy ** 2), 0.55, 1.0)[..., None]

rng = np.random.default_rng(7)
base += rng.normal(0.0, 0.6, (H, W, 1)).astype(np.float32)
BASE = np.clip(base, 0, 255)

# sheen: precompute 25 keyframes, lerp between
SHEEN_KEYS = 25
sheens = []
for k in range(SHEEN_KEYS):
    t = DUR * k / (SHEEN_KEYS - 1)
    cxs = W * (0.22 + 0.56 * (0.5 - 0.5 * np.cos((t / DUR) * 2 * np.pi)))
    cys = H * (0.30 + 0.28 * (0.5 - 0.5 * np.cos((t / DUR) * 2 * np.pi)))
    sheens.append((np.exp(-(((xx - cxs) ** 2 + (yy - cys) ** 2) / (W * W * 0.55))) * 7.0)[..., None].astype(np.float32))


def sheen_at(t):
    f = (t / DUR) * (SHEEN_KEYS - 1)
    i = int(f)
    i = min(i, SHEEN_KEYS - 2)
    fr = f - i
    return sheens[i] * (1 - fr) + sheens[i + 1] * fr


def text_tile(text, fnt, tracking=0):
    tmp = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(tmp)
    widths = [d.textlength(ch, font=fnt) for ch in text]
    total = sum(widths) + tracking * (len(text) - 1)
    x = W / 2 - total / 2
    bbox = fnt.getbbox("Ag")
    y = H / 2 - (bbox[3] - bbox[1]) / 2 - bbox[1]
    for ch, w in zip(text, widths):
        d.text((x, y), ch, font=fnt, fill=(236, 237, 239, 255))
        x += w + tracking
    return np.asarray(tmp, np.float32)


WORD = text_tile("Slate", f_word, 9)
WORD_A = WORD[..., 3:4] / 255.0
WORD_RGB = WORD[..., :3]


def blit_rgba(canvas, tile, alpha):
    if alpha <= 0:
        return
    a = tile[..., 3:4] / 255.0 * alpha
    canvas[:] = canvas * (1 - a) + tile[..., :3] * a


def blit_tile_at(canvas, tile, dx, dy, alpha):
    if alpha <= 0:
        return
    a = tile[..., 3:4] / 255.0 * alpha
    if dx == 0 and dy == 0:
        canvas[:] = canvas * (1 - a) + tile[..., :3] * a
        return
    h, w = tile.shape[:2]
    sx0 = max(0, -dx)
    sy0 = max(0, -dy)
    sx1 = min(w, w - dx)
    sy1 = min(h, h - dy)
    canvas[sy0 + dy:sy1 + dy, sx0 + dx:sx1 + dx] = (
        canvas[sy0 + dy:sy1 + dy, sx0 + dx:sx1 + dx] * (1 - a[sy0:sy1, sx0:sx1])
        + tile[sy0:sy1, sx0:sx1, :3] * a[sy0:sy1, sx0:sx1]
    )


icon = Image.open(os.path.join(os.path.dirname(__file__), "..", "assets", "icon256.png")).convert("RGBA")
ICON_Y = H / 2 - 34

out_dir = os.path.join(os.path.dirname(__file__), "preview")
os.makedirs(out_dir, exist_ok=True)
mp4 = os.path.join(out_dir, "slate_launch_v2.mp4")

proc = subprocess.Popen(
    [
        imageio_ffmpeg.get_ffmpeg_exe(),
        "-y", "-f", "rawvideo", "-pix_fmt", "rgb24",
        "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
        "-an", "-c:v", "libx264", "-preset", "medium", "-crf", "16",
        "-pix_fmt", "yuv420p", "-movflags", "+faststart", mp4,
    ],
    stdin=subprocess.PIPE,
    stdout=subprocess.DEVNULL,
    stderr=subprocess.DEVNULL,
)


def rect(c, x, y, w, h, alpha, color):
    if alpha <= 0 or w <= 0:
        return
    x0, y0 = max(0, int(x)), max(0, int(y))
    x1 = min(W, int(x + w))
    y1 = min(H, int(y + h))
    if x1 <= x0 or y1 <= y0:
        return
    c[y0:y1, x0:x1] = c[y0:y1, x0:x1] * (1 - alpha) + color * alpha


for i in range(FRAMES):
    t = i / FPS
    c = BASE + sheen_at(t)

    p_in = ease_out(seg(t, 0.0, 0.55))
    p_out = ease_in_out(seg(t, 0.90, 1.10))
    word_alpha = p_in * (1 - p_out)
    dy = int(round((1 - p_in) * 14 - p_out * 10))
    blit_tile_at(c, WORD, 0, dy, word_alpha)

    p_icon = ease_out(seg(t, 1.05, 1.70))
    breathe = 1.0 + 0.006 * np.sin(max(0.0, t - 1.7) * 0.9)
    scale = (0.92 + 0.08 * p_icon) * breathe
    if p_icon > 0:
        img = icon
        if abs(scale - 1.0) > 1e-4:
            img = icon.resize((max(1, int(icon.width * scale)), max(1, int(icon.height * scale))), Image.LANCZOS)
        tile = np.asarray(img, np.float32)
        if p_icon < 1.0:
            tile = tile.copy()
            tile[..., 3] *= p_icon
        a = tile[..., 3:4] / 255.0
        x0 = int(W / 2 - tile.shape[1] / 2)
        y0 = int(ICON_Y - tile.shape[0] / 2)
        sub = c[y0:y0 + tile.shape[0], x0:x0 + tile.shape[1]]
        c[y0:y0 + tile.shape[0], x0:x0 + tile.shape[1]] = sub * (1 - a) + tile[..., :3] * a

    ring_p = seg(t, 1.05, 2.0)
    if 0 < ring_p < 1:
        rad = int(66 + 84 * ease_out(ring_p))
        alpha = 0.07 * (1 - ring_p)
        # draw thin circle into a tiny layer, then composite once
        size = rad * 2 + 4
        lay = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        ImageDraw.Draw(lay).ellipse([2, 2, size - 3, size - 3], outline=(236, 237, 239, 255), width=1)
        tile = np.asarray(lay, np.float32)
        a = tile[..., 3:4] / 255.0 * alpha
        x0 = int(W / 2 - size / 2)
        y0 = int(ICON_Y - size / 2)
        sub = c[y0:y0 + size, x0:x0 + size]
        c[y0:y0 + size, x0:x0 + size] = sub * (1 - a) + tile[..., :3] * a

    fade_ui = 1 - seg(t, DUR - 0.9, DUR - 0.1)
    line_p = ease_out(seg(t, 1.40, 2.00))
    rect(c, W / 2 - 100 * line_p, ICON_Y + 128, 200 * line_p, 1, 0.16 * fade_ui, MUTED)
    if t > 2.0:
        rect(c, W / 2 - 100, ICON_Y + 128, 200, 1, 0.10 * fade_ui, MUTED)
        prog = 0.90 * ease_in_out(seg(t, 2.05, 9.6))
        rect(c, W / 2 - 100, ICON_Y + 127, max(1.0, 200 * prog), 3, 0.62 * fade_ui, INK)

    fade = 1.0
    if t < 0.12:
        fade = t / 0.12
    if fade < 1.0:
        c *= fade

    proc.stdin.write(np.clip(c, 0, 255).astype(np.uint8).tobytes())

proc.stdin.close()
proc.wait()
print("wrote", mp4, os.path.getsize(mp4))

