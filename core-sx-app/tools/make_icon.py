#!/usr/bin/env python3
"""Builds tools/app-icon.png from the original logo: macOS-style rounded square (continuous corners),
light from the upper left, glossy top highlight, rim light and a lit, slightly shaded logo. Needs Pillow + numpy."""
import sys, numpy as np
from PIL import Image, ImageFilter, ImageDraw

SRC = sys.argv[1] if len(sys.argv) > 1 else "tools/logo-source.png"
OUT = sys.argv[2] if len(sys.argv) > 2 else "tools/app-icon.png"
SS = 2                      # supersampling
CANVAS = 1024 * SS
ART = 824 * SS              # macOS icon grid: artwork 824 px inside a 1024 px canvas
ox = oy = (CANVAS - ART) // 2

def squircle(size, n=5.0):
    y, x = np.mgrid[0:size, 0:size].astype(np.float32)
    u, v = (x + .5) / size * 2 - 1, (y + .5) / size * 2 - 1
    d = np.abs(u) ** n + np.abs(v) ** n
    edge = np.clip((1 - d) * size / 2.2 / n * 1.0, 0, 1)       # ~1 px anti-aliased edge
    return edge

mask = squircle(ART)                                              # 0..1
logo = Image.open(SRC).convert("L").resize((ART, ART), Image.LANCZOS)
lum = np.asarray(logo, dtype=np.float32) / 255.0                   # logo coverage (white shape on black)
yy, xx = np.mgrid[0:ART, 0:ART].astype(np.float32); nx, ny = xx / ART, yy / ART

# 1) base: near-black with a soft light pool from the upper left
base = np.full((ART, ART, 3), 10.0, np.float32)
pool = np.clip(1 - np.hypot(nx - 0.28, ny - 0.18) / 0.95, 0, 1) ** 1.6
base += pool[..., None] * np.array([46, 50, 58], np.float32)
base += ((1 - ny) * 8)[..., None]                                  # slightly lighter top

# 2) logo: shaded like brushed metal (bright top, softer bottom) + glow and a soft drop shadow
glow = np.asarray(Image.fromarray((lum * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(26 * SS)), np.float32) / 255.0
shadow = np.asarray(Image.fromarray((lum * 255).astype(np.uint8)).filter(ImageFilter.GaussianBlur(14 * SS)).transform((ART, ART), Image.AFFINE, (1, 0, 0, 0, 1, -22 * SS)), np.float32) / 255.0
base = base * (1 - shadow[..., None] * 0.75)                       # shadow under the logo
base += glow[..., None] * 22                                       # faint glow around it
shade = 255 - 52 * np.clip((ny - 0.30) / 0.45, 0, 1) - 14 * nx     # top 255 → lower right ~190
spec = np.clip(1 - np.hypot(nx - 0.36, ny - 0.38) / 0.30, 0, 1) ** 2 * 18
logo_rgb = np.clip(shade + spec, 0, 255)[..., None] * np.array([1.0, 1.0, 1.02], np.float32)
img = base * (1 - lum[..., None]) + logo_rgb * lum[..., None]

# 3) glossy sheen across the upper part (clipped to an ellipse so it fades like glass)
sheen_shape = np.clip(1 - (((nx - 0.5) / 0.62) ** 2 + ((ny - 0.0) / 0.50) ** 2), 0, 1)
sheen = sheen_shape ** 0.8 * np.clip(1 - ny / 0.55, 0, 1)
img = img + (255 - img) * (sheen * 0.20)[..., None]

# 4) rim light: bright upper-left edge, dark lower-right edge, drawn just inside the shape
inner = squircle(ART - 2 * 7 * SS)                                    # shape shrunk by the rim width
inner = np.pad(inner, 7 * SS)
rim = np.clip(mask - inner, 0, 1)
light_dir = np.clip(1 - (nx * 0.55 + ny * 0.85), 0, 1)               # 1 at top-left → 0 at bottom-right
img = img + (255 - img) * (rim * light_dir ** 1.3 * 0.55)[..., None]
img = img * (1 - (rim * (1 - light_dir) ** 1.6 * 0.45)[..., None])

# 5) compose on the 1024 canvas with a soft drop shadow
art = Image.fromarray(np.clip(img, 0, 255).astype(np.uint8), "RGB").convert("RGBA")
art.putalpha(Image.fromarray((mask * 255).astype(np.uint8)))
canvas = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0))
sh = Image.new("L", (CANVAS, CANVAS), 0); sh.paste(Image.fromarray((mask * 255).astype(np.uint8)), (ox, oy + 10 * SS))
sh = sh.filter(ImageFilter.GaussianBlur(14 * SS)).point(lambda p: int(p * 0.5))
shadow_layer = Image.new("RGBA", (CANVAS, CANVAS), (0, 0, 0, 0)); shadow_layer.putalpha(sh)
canvas = Image.alpha_composite(canvas, shadow_layer)
canvas.alpha_composite(art, (ox, oy))
canvas.resize((1024, 1024), Image.LANCZOS).save(OUT)
print("wrote", OUT)
