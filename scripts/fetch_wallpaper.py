#!/usr/bin/env python3
"""Downloads a real nature/aurora wallpaper (with procedural fallback) and converts
it to 1280x800 32-bit BGRA/XRGB (`0xFFRRGGBB` LE) raw pixels for Limine module loading."""

import math
import os
import struct
import urllib.request
from PIL import Image, ImageFilter

OUT_DIR = "build/assets"
OUT_RAW = os.path.join(OUT_DIR, "wallpaper.raw")
OUT_JPG = os.path.join(OUT_DIR, "nature_src.jpg")
W, H = 1280, 800

URLS = [
    "https://upload.wikimedia.org/wikipedia/commons/thumb/a/aa/Polarlicht_2.jpg/1280px-Polarlicht_2.jpg",
    "https://images.unsplash.com/photo-1531366936337-7c912a4589a7?w=1280&q=85",
]


def generate_fallback_nature() -> Image.Image:
    img = Image.new("RGB", (W, H))
    px = img.load()
    for y in range(H):
        t = y / H
        for x in range(W):
            nx = x / W
            # Night sky to emerald aurora gradient
            r = int(4 + 10 * (1 - t))
            g = int(16 + 48 * math.sin(t * 2.2))
            b = int(26 + 38 * (1 - t))
            # Aurora curtain
            wave = 0.45 + 0.08 * math.sin(nx * 7.0) + 0.04 * math.cos(nx * 15.0)
            glow = math.exp(-abs(t - wave) * 9.0)
            r = min(255, int(r + 22 * glow))
            g = min(255, int(g + 210 * glow))
            b = min(255, int(b + 115 * glow))
            # Mountain + pine silhouette
            mtn = 0.76 - 0.08 * abs(math.sin(nx * 4.5)) - 0.02 * math.sin(nx * 29.0)
            if t > mtn:
                r, g, b = (6, 12, 14) if t < 0.88 else (14, 24, 30)
            px[x, y] = (r, g, b)
    return img.filter(ImageFilter.GaussianBlur(radius=0.8))


def main() -> None:
    os.makedirs(OUT_DIR, exist_ok=True)
    img = None
    for url in URLS:
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "XenithraOS-Builder/1.0"})
            with urllib.request.urlopen(req, timeout=10) as resp:
                data = resp.read()
            with open(OUT_JPG, "wb") as f:
                f.write(data)
            img = Image.open(OUT_JPG).convert("RGB").resize((W, H), Image.Resampling.LANCZOS)
            print(f"Downloaded nature wallpaper from {url}")
            break
        except Exception as e:
            print(f"Wallpaper download failed ({url}): {e}")

    if img is None:
        print("Using procedural nature aurora fallback.")
        img = generate_fallback_nature()

    # Pack as 0xFFRRGGBB little-endian (B, G, R, 0xFF) matching 32-bit GOP/VMSVGA XRGB
    raw = bytearray(W * H * 4)
    rgb_bytes = img.tobytes()
    for i in range(W * H):
        r = rgb_bytes[i * 3]
        g = rgb_bytes[i * 3 + 1]
        b = rgb_bytes[i * 3 + 2]
        off = i * 4
        raw[off] = b
        raw[off + 1] = g
        raw[off + 2] = r
        raw[off + 3] = 0xFF

    with open(OUT_RAW, "wb") as f:
        f.write(raw)
    print(f"Wrote {OUT_RAW} ({len(raw)} bytes)")


if __name__ == "__main__":
    main()
