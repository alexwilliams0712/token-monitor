"""Render the usage circle: a ring that fills clockwise from 12 o'clock."""

from __future__ import annotations

import io

from PIL import Image, ImageDraw

SCALE = 4  # Supersample, then downscale for antialiased edges.


def level(percent: float | None, config: dict) -> str:
    if percent is None or percent < config["warn_percent"]:
        return "normal"
    if percent < config["critical_percent"]:
        return "warn"
    return "critical"


def render(
    percent: float | None, colour: str, size: int = 44, dim: bool = False
) -> bytes:
    """PNG bytes of a `size`-pixel square icon."""
    big = size * SCALE
    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    draw = ImageDraw.Draw(image)
    ring = max(SCALE, big // 11)
    gap = ring
    pad = big // 10
    outer = (pad, pad, big - pad - 1, big - pad - 1)
    alpha = 110 if dim else 255
    rgba = (*_rgb(colour), alpha)
    draw.ellipse(outer, outline=rgba, width=ring)
    if percent:
        inset = pad + ring + gap
        inner = (inset, inset, big - inset - 1, big - inset - 1)
        fraction = min(max(percent, 0.0), 100.0) / 100
        match fraction >= 1:
            case True:
                draw.ellipse(inner, fill=rgba)
            case False:
                # PIL angles run clockwise from 3 o'clock.
                draw.pieslice(inner, -90, -90 + 360 * fraction, fill=rgba)
    out = io.BytesIO()
    image.resize((size, size), Image.LANCZOS).save(out, "PNG")
    return out.getvalue()


def _rgb(colour: str) -> tuple[int, int, int]:
    value = colour.lstrip("#")
    return tuple(int(value[i : i + 2], 16) for i in (0, 2, 4))
