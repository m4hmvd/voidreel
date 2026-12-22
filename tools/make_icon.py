"""Build voidreel's icon and logo images from the logo source.

The source (assets/logo-source.webp) is the logo as sent: a light gray mark on transparency, about
800 px. Its edges are redrawn at 4096 px (upscale, blur, re-threshold), so every size downsamples from a smooth master: the .ico gets 16 to 256 px frames,
small ones with a larger mark and a touch of sharpening so they stay readable.

usage: python -P tools/make_icon.py            (run from the project folder; needs Pillow)
"""
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "assets"
MASTER = 4096

# A point inside the play triangle, in source pixels (assets/logo-source.webp, 1536x1024).
TRIANGLE_SEED = (780, 517)

WHITE = (255, 255, 255)
INK = (0xE4, 0xE4, 0xE4)  # the logo's own gray
AMBER = (0xFF, 0xB5, 0x47)
PLATE_TOP = (0x1C, 0x1C, 0x21)
PLATE_BOTTOM = (0x07, 0x07, 0x09)


def smooth(mask: Image.Image, size: int, blur: float) -> Image.Image:
    """`mask` scaled to `size` with its edges redrawn: blurred, then thresholded on a narrow ramp."""
    big = mask.resize((size, size), Image.BICUBIC).filter(ImageFilter.GaussianBlur(blur))
    return big.point(lambda v: max(0, min(255, (v - 128) * 6 + 128)))


def shapes():
    """Your logo split into its blades and its play triangle, each redrawn at MASTER px."""
    src = Image.open(ASSETS / "logo-source.webp").convert("RGBA")
    alpha = src.getchannel("A")
    solid = alpha.point(lambda a: 255 if a > 128 else 0)
    x0, y0, x1, y1 = solid.getbbox()
    side = max(x1 - x0, y1 - y0)
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    half = side / 2 * 1.02
    box = tuple(round(v) for v in (cx - half, cy - half, cx + half, cy + half))
    # The triangle is the island in the middle: flood it from a point inside.
    marked = solid.copy()
    ImageDraw.Draw(marked)
    ImageDraw.floodfill(marked, TRIANGLE_SEED, 128)
    tri = marked.point(lambda v: 255 if v == 128 else 0).filter(ImageFilter.MaxFilter(3))
    tri = ImageChops.multiply(tri, alpha)
    blades = ImageChops.subtract(alpha, tri)
    scale = MASTER / (box[2] - box[0])
    return (
        smooth(blades.crop(box), MASTER, blur=scale * 0.9),
        smooth(tri.crop(box), MASTER, blur=scale * 0.9),
    )


def without_holes(blades):
    """The blades with the film strip's sprocket holes filled, for sizes too small to show them."""
    small = blades.resize((1024, 1024), Image.LANCZOS).point(lambda v: 255 if v > 127 else 0)
    outside = small.point(lambda v: 0 if v else 255)
    ImageDraw.floodfill(outside, (0, 0), 128)
    holes = outside.point(lambda v: 255 if v == 255 else 0).filter(ImageFilter.MaxFilter(5))
    return ImageChops.lighter(blades, smooth(holes, MASTER, blur=MASTER * 0.002))


def mark(blades, tri, size, blade_color, tri_color, sharpen=False):
    """The mark at `size` px: blades in one color, the triangle in another (or the blades' own)."""
    out = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    for mask, color in ((blades, blade_color), (tri, tri_color or blade_color)):
        a = mask.resize((size, size), Image.LANCZOS)
        if sharpen:
            a = a.filter(ImageFilter.UnsharpMask(radius=0.6, percent=60, threshold=0))
        layer = Image.new("RGBA", (size, size), color + (0,))
        layer.putalpha(a)
        out = Image.alpha_composite(out, layer)
    return out


def plate(size):
    """The rounded tile: a soft top-to-bottom gradient, a fine top highlight and a hairline rim."""
    s = size * 4
    grad = Image.new("RGBA", (1, s))
    for y in range(s):
        t = y / (s - 1)
        grad.putpixel((0, y), tuple(round(a + (b - a) * t) for a, b in zip(PLATE_TOP, PLATE_BOTTOM)) + (255,))
    grad = grad.resize((s, s))
    radius = round(s * 0.225)
    shape = Image.new("L", (s, s), 0)
    ImageDraw.Draw(shape).rounded_rectangle((0, 0, s - 1, s - 1), radius, fill=255)
    tile = Image.new("RGBA", (s, s), (0, 0, 0, 0))
    tile.paste(grad, (0, 0), shape)
    if size >= 32:
        # Hairline rim, brighter along the top edge where the light falls.
        rim = Image.new("L", (s, s), 0)
        w = max(2, s // 256)
        ImageDraw.Draw(rim).rounded_rectangle((0, 0, s - 1, s - 1), radius, outline=255, width=w)
        light = Image.new("L", (1, s))
        for y in range(s):
            light.putpixel((0, y), round(46 * max(0.0, 1 - y / (s * 0.5)) + 14))
        rim = ImageChops.multiply(rim, light.resize((s, s)))
        tile = Image.alpha_composite(tile, Image.merge("RGBA", (*[Image.new("L", (s, s), 255)] * 3, rim)))
    return tile.resize((size, size), Image.LANCZOS)


def icon(blades, tri, size, plain=None):
    tile = plate(size)
    if size <= 24 and plain is not None:
        blades = plain
    fraction = 0.84 if size <= 24 else 0.80 if size <= 48 else 0.72
    inner = round(size * fraction)
    m = mark(blades, tri, inner, INK, None, sharpen=size <= 48)
    off = (size - inner) // 2
    tile.alpha_composite(m, (off, off))
    return tile


def main():
    blades, tri = shapes()
    mark(blades, tri, 512, WHITE, None).save(ASSETS / "logo.png", optimize=True)
    mark(blades, tri, 512, WHITE, AMBER).save(ASSETS / "logo-active.png", optimize=True)
    mark(blades, tri, 96, WHITE, None, sharpen=True).save(ASSETS / "logo-mark.png", optimize=True)
    icon(blades, tri, 1024).save(ASSETS / "icon-1024.png", optimize=True)
    sizes = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
    plain = without_holes(blades)
    frames = [icon(blades, tri, s, plain) for s in sizes]
    frames[-1].save(ASSETS / "voidreel.ico", sizes=[(s, s) for s in sizes], append_images=frames[:-1])
    # A contact sheet of the small sizes, enlarged without smoothing, to check them by eye.
    sheet = Image.new("RGBA", (sum(s for s in sizes[:7]) * 4 + 8 * 7, 48 * 4 + 16), (40, 40, 44, 255))
    x = 8
    for f in frames[:7]:
        big = f.resize((f.width * 4, f.height * 4), Image.NEAREST)
        sheet.alpha_composite(big, (x, 8))
        x += big.width + 8
    sheet.save(ROOT / "target" / "icon-sizes.png")
    print("wrote", [p.name for p in sorted(ASSETS.glob("*.png"))], "and voidreel.ico", sizes)


if __name__ == "__main__":
    main()
