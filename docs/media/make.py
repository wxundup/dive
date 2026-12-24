"""Makes the clips of the README and the icon of dive.exe. Needs Pillow, and ffmpeg for the clips.

cargo run --release -p dive --example film -- <folder>/<name>.mp4 <name>    for each name in CLIPS
python docs/media/make.py <folder>
python docs/media/make.py icon
"""
import subprocess
import sys
from pathlib import Path
from PIL import Image, ImageDraw

ORANGE = (255, 84, 38)
MEDIA = Path(__file__).parent


def icon():
    """The dot, as in the tray."""
    pictures = []
    for n in (256, 128, 64, 48, 40, 32, 24, 20, 16):
        large = Image.new("RGBA", (n * 8, n * 8), ORANGE + (0,))
        r, c = 0.31 * n * 8, n * 4
        ImageDraw.Draw(large).ellipse((c - r, c - r, c + r, c + r), fill=ORANGE + (255,))
        pictures.append(large.resize((n, n), Image.LANCZOS))
    first, *rest = pictures
    first.save(MEDIA.parents[1] / "crates/app/dive.ico", sizes=[p.size for p in pictures], append_images=rest)


if __name__ == "__main__":
    if sys.argv[1] == "icon":
        icon()
