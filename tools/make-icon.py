#!/usr/bin/env python3
"""Generate the JangmunZip app icon (.ico) from the seal logo.

Design: red (#b3382c) rounded square with a white "장" glyph,
matching the in-app SealLogo component. Renders PNG frames at
16/24/32/48/64/128/256 px and packs them into a single .ico
(PNG-compressed entries, supported since Windows Vista).

Usage: python3 tools/make-icon.py [output.ico]
Default output: crates/jangmunzip-app/assets/jangmunzip.ico
Requires: Pillow, a CJK bold font (Noto Serif/Sans CJK).
"""
import io
import struct
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFont

SIZES = [16, 24, 32, 48, 64, 128, 256]
SEAL_RED = (0xB3, 0x38, 0x2C, 255)
FONT_CANDIDATES = [
    "/usr/share/fonts/opentype/noto/NotoSerifCJK-Bold.ttc",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc",
    "C:/Windows/Fonts/malgunbd.ttf",
    "C:/Windows/Fonts/malgun.ttf",
]


def find_font() -> str:
    for cand in FONT_CANDIDATES:
        if Path(cand).exists():
            return cand
    raise SystemExit("no CJK bold font found; install fonts-noto-cjk")


def render(size: int, font_path: str) -> Image.Image:
    # Supersample small sizes for smoother edges.
    scale = 4 if size <= 64 else 1
    s = size * scale
    img = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    radius = int(s * 0.23)
    draw.rounded_rectangle([0, 0, s - 1, s - 1], radius=radius, fill=SEAL_RED)
    font = ImageFont.truetype(font_path, int(s * 0.62))
    draw.text(
        (s / 2, s / 2),
        "장",
        font=font,
        fill=(255, 255, 255, 255),
        anchor="mm",
    )
    if scale != 1:
        img = img.resize((size, size), Image.LANCZOS)
    return img


def pack_ico(images: list[Image.Image]) -> bytes:
    pngs = []
    for img in images:
        buf = io.BytesIO()
        img.save(buf, format="PNG", optimize=True)
        pngs.append(buf.getvalue())
    header = struct.pack("<HHH", 0, 1, len(images))
    offset = len(header) + 16 * len(images)
    entries = b""
    for img, png in zip(images, pngs):
        w = img.width if img.width < 256 else 0
        h = img.height if img.height < 256 else 0
        entries += struct.pack(
            "<BBBBHHII", w, h, 0, 0, 1, 32, len(png), offset
        )
        offset += len(png)
    return header + entries + b"".join(pngs)


def main() -> None:
    default = (
        Path(__file__).resolve().parent.parent
        / "crates/jangmunzip-app/assets/jangmunzip.ico"
    )
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else default
    out.parent.mkdir(parents=True, exist_ok=True)
    font_path = find_font()
    images = [render(size, font_path) for size in SIZES]
    data = pack_ico(images)
    out.write_bytes(data)
    print(f"{out}: {len(data)} bytes, sizes={SIZES}, font={font_path}")


if __name__ == "__main__":
    main()
