#!/usr/bin/env python3
"""Prépare les captures Flathub : 1000x680, coins arrondis et ombre portée."""
import argparse
import sys
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter

CANVAS = (1000, 680)
PADDING_X = 20
RADIUS = 14
SHADOW_BLUR = 9
SHADOW_OFFSET_Y = 4
SHADOW_ALPHA = 150


def prepare(source: Path, dest: Path) -> None:
    with Image.open(source) as img:
        img = img.convert("RGB")
        width = CANVAS[0] - 2 * PADDING_X
        height = round(img.height * width / img.width)
        max_height = CANVAS[1] - 2 * PADDING_X
        if height > max_height:
            height = max_height
            width = round(img.width * height / img.height)
        resample = getattr(Image, "Resampling", Image).LANCZOS
        image = img.resize((width, height), resample)

    canvas = Image.new("RGBA", CANVAS, (0, 0, 0, 0))
    x = (CANVAS[0] - width) // 2
    y = (CANVAS[1] - height) // 2
    mask = Image.new("L", (width, height), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        (0, 0, width - 1, height - 1), radius=RADIUS, fill=255
    )
    shadow_mask = Image.new("L", CANVAS, 0)
    shadow_mask.paste(mask, (x, y + SHADOW_OFFSET_Y))
    shadow_alpha = shadow_mask.filter(ImageFilter.GaussianBlur(SHADOW_BLUR)).point(
        lambda value: value * SHADOW_ALPHA // 255
    )
    shadow = Image.new("RGBA", CANVAS, (0, 0, 0, 0))
    shadow.putalpha(shadow_alpha)
    canvas = Image.alpha_composite(canvas, shadow)

    layer = Image.new("RGBA", (width, height), (0, 0, 0, 0))
    layer.paste(image, (0, 0))
    layer.putalpha(mask)
    canvas.alpha_composite(layer, (x, y))

    dest.parent.mkdir(parents=True, exist_ok=True)
    canvas.save(dest, format="PNG", optimize=True)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source_dir", type=Path)
    parser.add_argument("output_dir", type=Path)
    parser.add_argument("screens", nargs="+")
    args = parser.parse_args()
    for screen in args.screens:
        source = args.source_dir / f"{screen}.png"
        if not source.is_file():
            print(f"Capture brute introuvable : {source}", file=sys.stderr)
            return 2
        prepare(source, args.output_dir / f"{screen}.png")
    return 0


if __name__ == "__main__":
    sys.exit(main())
