"""Builds the Slate intro videos that replace CS2's intro.webm / intro720p.webm.

Outputs:
  assets/intro.webm       VP9 1920x1080 60 fps 3.0 s + silent Opus (matches intro.webm slot)
  assets/intro720p.webm   VP8 1280x720  60 fps 3.0 s (matches intro720p.webm slot)
  tools/preview/slate_intro_3s.mp4   preview for the operator
"""
import os
import subprocess

import imageio_ffmpeg
import numpy as np
from PIL import Image, ImageDraw, ImageFont

W, H = 1920, 1080
W2, H2 = 1280, 720
FPS = 60
DUR = 3.0
FRAMES = int(FPS * DUR)

INK = np.array([236, 237, 239], np.float32)
MUTED = np.array([150, 156, 162], np.float32)

f_word = ImageFont.truetype(r"C:\Windows\Fonts\segoeui.ttf", 142)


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
base = (
    np.array([13, 14, 17], np.float32)[None, None, :] * (1 - ny[..., None])
    + np.array([6, 7, 9], np.float32)[None, None, :] * ny[..., None]
)
d = np.sqrt(((xx - W * 0.5) / (W * 0.62)) ** 2 + ((yy - H * 0.42) / (H * 0.62)) ** 2)
base += (np.clip(1.0 - d, 0, 1) ** 2.2)[..., None] * 9.0
vx = (xx - W / 2) / (W / 2)
vy = (yy - H / 2) / (H / 2)
base *= np.clip(1.0 - 0.42 * (vx ** 2 + vy ** 2), 0.55, 1.0)[..., None]
base += np.random.default_rng(7).normal(0.0, 0.6, (H, W, 1)).astype(np.float32)
BASE = np.clip(base, 0, 255)

SHEEN_KEYS = 13
sheens = []
for k in range(SHEEN_KEYS):
    t = DUR * k / (SHEEN_KEYS - 1)
    p = 0.5 - 0.5 * np.cos((t / DUR) * 2 * np.pi)
    cxs = W * (0.22 + 0.56 * p)
    cys = H * (0.30 + 0.28 * p)
    sheens.append((np.exp(-(((xx - cxs) ** 2 + (yy - cys) ** 2) / (W * W * 0.55))) * 7.0)[..., None].astype(np.float32))


def sheen_at(t):
    f = (t / DUR) * (SHEEN_KEYS - 1)
    i = min(int(f), SHEEN_KEYS - 2)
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


def blit_tile_at(c, tile, dy, alpha):
    if alpha <= 0:
        return
    a = tile[..., 3:4] / 255.0 * alpha
    h, w = tile.shape[:2]
    if dy == 0:
        c[:] = c * (1 - a) + tile[..., :3] * a
        return
    y0, y1 = 0, h
    if dy > 0:
        y0, y1 = dy, h
        src0, src1 = 0, h - dy
    else:
        src0, src1 = -dy, h
        y0, y1 = 0, h + dy
    c[y0:y1] = c[y0:y1] * (1 - a[src0:src1]) + tile[src0:src1, :, :3] * a[src0:src1]


icon = Image.open(os.path.join(os.path.dirname(__file__), "..", "assets", "icon256.png")).convert("RGBA")
ICON_Y = H / 2 - 34
ICON_Y2 = H2 / 2 - 23


def rect(c, x, y, w, h, alpha, color):
    if alpha <= 0 or w <= 0:
        return
    x0, y0 = max(0, int(x)), max(0, int(y))
    x1 = min(c.shape[1], int(x + w))
    y1 = min(c.shape[0], int(y + h))
    if x1 <= x0 or y1 <= y0:
        return
    c[y0:y1, x0:x1] = c[y0:y1, x0:x1] * (1 - alpha) + color * alpha


root = os.path.join(os.path.dirname(__file__), "..")
out_1080 = os.path.join(root, "assets", "intro.webm")
out_720 = os.path.join(root, "assets", "intro720p.webm")
os.makedirs(os.path.join(root, "tools", "preview"), exist_ok=True)
preview = os.path.join(root, "tools", "preview", "slate_intro_3s.mp4")

ff = imageio_ffmpeg.get_ffmpeg_exe()

p1080 = subprocess.Popen(
    [
        ff, "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
        "-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo",
        "-t", str(DUR), "-c:v", "libvpx-vp9", "-cpu-used", "2", "-crf", "26", "-b:v", "0",
        "-row-mt", "1", "-pix_fmt", "yuv420p", "-c:a", "libopus", "-b:a", "48k", "-shortest",
        out_1080,
    ],
    stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
)
p720 = subprocess.Popen(
    [
        ff, "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W2}x{H2}", "-r", str(FPS), "-i", "-",
        "-c:v", "libvpx", "-cpu-used", "2", "-crf", "12", "-b:v", "6M", "-pix_fmt", "yuv420p",
        out_720,
    ],
    stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
)
pm4 = subprocess.Popen(
    [
        ff, "-y", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
        "-an", "-c:v", "libx264", "-preset", "slow", "-crf", "16", "-pix_fmt", "yuv420p",
        "-movflags", "+faststart", preview,
    ],
    stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
)

for i in range(FRAMES):
    t = i / FPS
    c = BASE + sheen_at(t)

    p_in = ease_out(seg(t, 0.0, 0.55))
    p_out = ease_in_out(seg(t, 0.90, 1.10))
    blit_tile_at(c, WORD, int(round((1 - p_in) * 14 - p_out * 10)), p_in * (1 - p_out))

    p_icon = ease_out(seg(t, 1.05, 1.70))
    scale = (0.92 + 0.08 * p_icon) * (1.0 + 0.006 * np.sin(max(0.0, t - 1.7) * 0.9))
    if p_icon > 0:
        img = icon
        if abs(scale - 1.0) > 1e-4:
            img = icon.resize((max(1, int(icon.width * scale)), max(1, int(icon.height * scale))), Image.LANCZOS)
        tile = np.asarray(img, np.float32).copy()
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
        size = rad * 2 + 4
        lay = Image.new("RGBA", (size, size), (0, 0, 0, 0))
        ImageDraw.Draw(lay).ellipse([2, 2, size - 3, size - 3], outline=(236, 237, 239, 255), width=2)
        tile = np.asarray(lay, np.float32)
        a = tile[..., 3:4] / 255.0 * alpha
        x0 = int(W / 2 - size / 2)
        y0 = int(ICON_Y - size / 2)
        sub = c[y0:y0 + size, x0:x0 + size]
        c[y0:y0 + size, x0:x0 + size] = sub * (1 - a) + tile[..., :3] * a

    fade_ui = 1 - seg(t, DUR - 0.7, DUR - 0.05)
    line_p = ease_out(seg(t, 1.40, 2.00))
    rect(c, W / 2 - 100 * line_p, ICON_Y + 128, 200 * line_p, 1, 0.16 * fade_ui, MUTED)
    if t > 2.0:
        prog = 0.55 * ease_in_out(seg(t, 2.05, 2.95))
        rect(c, W / 2 - 100, ICON_Y + 127, max(1.0, 200 * prog), 3, 0.62 * fade_ui, INK)

    fade = 1.0
    if t < 0.12:
        fade = t / 0.12
    if fade < 1.0:
        c *= fade

    buf = np.clip(c, 0, 255).astype(np.uint8)
    p1080.stdin.write(buf.tobytes())
    pm4.stdin.write(buf.tobytes())

    small = np.asarray(Image.fromarray(buf).resize((W2, H2), Image.LANCZOS), np.uint8)
    p720.stdin.write(small.tobytes())

for p in (p1080, p720, pm4):
    p.stdin.close()
    p.wait()

print("intro.webm", os.path.getsize(out_1080))
print("intro720p.webm", os.path.getsize(out_720))
print("preview", os.path.getsize(preview))
