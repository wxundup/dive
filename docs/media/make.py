"""Puts the pictures of the README together, those whose frames are in the folder. Needs Pillow.

cargo run -p dive-ui --example readme -- <folder>
cargo run -p dive --example writes -- <folder>
python docs/media/make.py <folder>
"""
import sys
from pathlib import Path
from PIL import Image

GREEN = (0x2C, 0x6E, 0x49)
frames, media = Path(sys.argv[1]), Path(__file__).parent


def film(name, pictures, quality=78, **more):
    first, *rest = pictures
    first.save(media / name, save_all=True, append_images=rest, duration=40, loop=0, quality=quality, method=4, **more)


def banner():
    """Pip sits on the i as its dot."""
    word = Image.open(media / "word.webp").convert("RGB")
    for f in sorted(frames.glob("banner-*.png")):
        pip = Image.open(f)
        pip = pip.resize((pip.width // 2, pip.height // 2), Image.LANCZOS)
        out = word.copy()
        out.paste(pip, (620 - pip.width // 2, 308 + 10 - pip.height), pip)
        yield out


def carry():
    for f in sorted(frames.glob("carry-*.png")):
        yield Image.open(f).convert("RGB").resize((1200, 637), Image.LANCZOS)


def writes():
    for f in sorted(frames.glob("writes-*.png")):
        yield Image.open(f).convert("RGB")


def still(name, size, pictures):
    out = Image.new("RGB", size, GREEN)
    for f in pictures:
        p = Image.open(f).convert("RGBA").resize(size, Image.LANCZOS)
        out.paste(p, (0, 0), p)
    out.save(media / name, quality=92, method=6)


def icon():
    """The icon of dive.exe."""
    sizes = [256, 128, 64, 48, 32, 24, 16]
    first, *rest = [Image.open(frames / f"icon-{n}.png") for n in sizes]
    first.save(media.parents[1] / "crates/app/pip.ico", sizes=[(n, n) for n in sizes], append_images=rest)


if any(frames.glob("banner-*.png")):
    icon()
    film("banner.webp", banner())
    film("carry.webp", carry())
    still("moods.webp", (1440, 326), [frames / "moods.png"])
    still("panels.webp", (1440, 1090), sorted(frames.glob("panels-*.png")))
if any(frames.glob("writes-*.png")):
    film("writes.webp", writes(), quality=86, minimize_size=True)
