"""Renders the Slate launch splash preview to MP4.

Timeline (seconds):
  0.00 - 0.90  wordmark "Slate" fades up
  0.90 - 1.10  wordmark leaves
  1.10 - 1.70  S mark arrives, hairline sweeps under it
  1.70 - 2.30  caption + progress hairline
  2.30 - 3.00  hold, slow zoom
  3.00 - 3.20  fade out
"""
import math
import os
import subprocess

import imageio_ffmpeg
import numpy as np
from PIL import Image, ImageDraw, ImageFont

W, H = 1920, 1080
FPS = 60
DUR = 3.2
FRAMES = int(FPS * DUR)

BG = (10, 11, 13)
INK = (236, 237, 239)
MUTED = (154, 160, 166)

FONT_DIR = r"C:\Windows\Fonts"


def font(name, size):
    return ImageFont.truetype(os.path.join(FONT_DIR, name), size)


f_word = font("segoeui.ttf", 142)
f_cap = font("segoeui.ttf", 30)


def ease_out(p):
    return 1 - (1 - p) ** 3


def ease_in_out(p):
    return 3 * p * p - 2 * p * p * p


def clamp01(x):
    return max(0.0, min(1.0, x))


def seg(t, a, b):
    return clamp01((t - a) / (b - a))


def base_canvas():
    yy, xx = np.mgrid[0:H, 0:W].astype(np.float32)
    cx, cy = W / 2, H / 2
    r = np.sqrt(((xx - cx) / (W * 0.75)) ** 2 + ((yy - cy) / (H * 0.75)) ** 2)
    v = np.clip(1.0 - r * 0.9, 0.0, 1.0) ** 2
    bg = np.zeros((H, W, 3), np.float32)
    for i, c in enumerate(BG):
        bg[..., i] = c
    lift = v[..., None] * 12.0
    return np.clip(bg + lift, 0, 255)


BASE = base_canvas()


def paste_rgba(canvas, img, center, alpha, scale=1.0):
    if alpha <= 0:
        return
    if scale != 1.0:
        nw, nh = max(1, int(img.width * scale)), max(1, int(img.height * scale))
        img = img.resize((nw, nh), Image.LANCZOS)
    if alpha < 1.0:
        a = img.split()[-1].point(lambda p: int(p * alpha))
        img = img.copy()
        img.putalpha(a)
    x = int(center[0] - img.width / 2)
    y = int(center[1] - img.height / 2)
    layer = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    layer.paste(img, (x, y), img)
    arr = np.asarray(layer, np.float32)
    out = canvas * (1 - arr[..., 3:4] / 255.0) + arr[..., :3] * (arr[..., 3:4] / 255.0)
    canvas[:] = out


def draw_text(canvas, text, fnt, center, alpha, tracking=0, color=INK):
    if alpha <= 0:
        return
    tmp = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(tmp)
    widths = [d.textlength(ch, font=fnt) for ch in text]
    total = sum(widths) + tracking * (len(text) - 1)
    x = center[0] - total / 2
    bbox = fnt.getbbox("Ag")
    h = bbox[3] - bbox[1]
    y = center[1] - h / 2 - bbox[1]
    for ch, w in zip(text, widths):
        d.text((x, y), ch, font=fnt, fill=color + (255,))
        x += w + tracking
    a = tmp.split()[-1].point(lambda p: int(p * alpha))
    tmp.putalpha(a)
    arr = np.asarray(tmp, np.float32)
    canvas[:] = canvas * (1 - arr[..., 3:4] / 255.0) + arr[..., :3] * (arr[..., 3:4] / 255.0)


def draw_line(canvas, x0, y, length, alpha, color=INK, thickness=2):
    if alpha <= 0 or length <= 0:
        return
    tmp = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(tmp)
    d.rectangle([x0, y, x0 + length, y + thickness - 1], fill=color + (int(255 * alpha),))
    arr = np.asarray(tmp, np.float32)
    canvas[:] = canvas * (1 - arr[..., 3:4] / 255.0) + arr[..., :3] * (arr[..., 3:4] / 255.0)


icon_path = os.path.join(os.path.dirname(__file__), "..", "assets", "icon256.png")
icon = Image.open(icon_path).convert("RGBA")

out_dir = os.path.join(os.path.dirname(__file__), "preview")
os.makedirs(out_dir, exist_ok=True)
mp4 = os.path.join(out_dir, "slate_launch.mp4")

cmd = [
    imageio_ffmpeg.get_ffmpeg_exe(),
    "-y",
    "-f", "rawvideo",
    "-pix_fmt", "rgb24",
    "-s", f"{W}x{H}",
    "-r", str(FPS),
    "-i", "-",
    "-an",
    "-c:v", "libx264",
    "-preset", "slow",
    "-crf", "16",
    "-pix_fmt", "yuv420p",
    "-movflags", "+faststart",
    mp4,
]
proc = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

for i in range(FRAMES):
    t = i / FPS
    c = BASE.copy()

    # wordmark
    p_in = ease_out(seg(t, 0.0, 0.55))
    p_out = ease_in_out(seg(t, 0.90, 1.10))
    word_alpha = p_in * (1 - p_out)
    drift = (1 - p_in) * 14.0
    draw_text(
        c,
        "Slate",
        f_word,
        (W / 2, H / 2 - 6 + drift - p_out * 10),
        word_alpha,
        tracking=10,
    )

    # icon arrival
    p_icon = ease_out(seg(t, 1.05, 1.65))
    icon_alpha = p_icon
    icon_scale = 0.92 + 0.08 * p_icon
    paste_rgba(c, icon, (W / 2, H / 2 - 34), icon_alpha, icon_scale)

    # expanding thin ring behind icon
    ring_p = seg(t, 1.05, 1.95)
    if 0 < ring_p < 1:
        tmp = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        d = ImageDraw.Draw(tmp)
        rad = 92 + 170 * ease_out(ring_p)
        alpha = int(40 * (1 - ring_p))
        d.ellipse(
            [W / 2 - rad, H / 2 - 34 - rad, W / 2 + rad, H / 2 - 34 + rad],
            outline=(236, 237, 239, alpha),
            width=2,
        )
        arr = np.asarray(tmp, np.float32)
        c[:] = c * (1 - arr[..., 3:4] / 255.0) + arr[..., :3] * (arr[..., 3:4] / 255.0)

    # hairline under icon
    line_p = ease_out(seg(t, 1.35, 1.95))
    draw_line(c, W / 2 - 90 * line_p, H / 2 + 92, 180 * line_p, 0.28 * (1 - seg(t, 2.9, 3.15)))

    # caption
    cap_p = ease_out(seg(t, 1.75, 2.25))
    draw_text(
        c,
        "Запуск Counter-Strike 2",
        f_cap,
        (W / 2, H / 2 + 148 + (1 - cap_p) * 8),
        0.75 * cap_p * (1 - seg(t, 2.95, 3.15)),
        tracking=2,
        color=MUTED,
    )

    # progress hairline
    prog = ease_in_out(seg(t, 1.9, 2.95))
    if prog > 0:
        px0 = W / 2 - 110
        draw_line(c, px0, H / 2 + 200, 220, 0.10, color=MUTED, thickness=1)
        draw_line(c, px0, H / 2 + 200, 220 * prog, 0.55, color=INK, thickness=2)

    # global fade in/out
    fade = 1.0
    if t < 0.12:
        fade = t / 0.12
    if t > 3.02:
        fade = max(0.0, 1 - (t - 3.02) / 0.18)
    if fade < 1.0:
        c *= fade

    # slow zoom for the hold
    zoom = 1.0 + 0.012 * ease_in_out(seg(t, 2.0, 3.2))
    if zoom != 1.0:
        img = Image.fromarray(np.clip(c, 0, 255).astype(np.uint8))
        nw, nh = int(W * zoom), int(H * zoom)
        img = img.resize((nw, nh), Image.BILINEAR)
        c = np.asarray(img.crop(((nw - W) // 2, (nh - H) // 2, (nw - W) // 2 + W, (nh - H) // 2 + H)), np.float32)

    proc.stdin.write(np.clip(c, 0, 255).astype(np.uint8).tobytes())

proc.stdin.close()
proc.wait()
print("wrote", mp4, os.path.getsize(mp4))


