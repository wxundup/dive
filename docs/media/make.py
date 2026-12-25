"""Makes the clips of the README and the icons of the program. Needs Pillow, and ffmpeg for the clips.

For the clips, film the real app and the moods into one folder, then cut them:

    foreach ($s in "film", "writes", "marks", "things", "messages") { cargo run --release -p dive --example film -- bench/readme/$s.mp4 $s }
    cargo run -p dive-glass --example shape -- bench/readme/states states 20
    cargo run -p dive-ui --example shots -- bench/readme/window
    python docs/media/make.py bench/readme

python docs/media/make.py icon makes only the icons.
"""
import subprocess
import sys
from pathlib import Path
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ORANGE, INK = (255, 84, 38), (11, 38, 48)
MEDIA = Path(__file__).parent
WIDE, FPS = 960, 20
# name of the clip: film, and from when to when in seconds. A second part follows where the picture is the same, so the wait between them is not seen
CLIPS = {"weather": ("film", 0.4, 13.0), "train": ("film", 13.0, 33.6), "writes": ("writes", 0.4, 19.0), "marks": ("marks", 0.4, 14.0), "things": ("things", 0.4, 23.0), "messages": ("messages", 2.0, 21.0, 34.0, 45.0)}
# mood in the scene "states" of 6 seconds each: what it is called, and from when on
MOODS = [("Waiting", 0.0), ("Listening", 0.0), ("Thinking", 0.0), ("Working", 0.0), ("Asking", 1.4), ("Finished", 0.0), ("Something went wrong", 0.0), ("Asleep", 0.0)]


def save(pictures, name, fps=FPS):
    """The same picture twice in a row is kept once, for longer."""
    kept, long = [], []
    for p in pictures:
        if kept and p.tobytes() == kept[-1].tobytes():
            long[-1] += 1
        else:
            kept.append(p)
            long.append(1)
    kept[0].save(MEDIA / f"{name}.webp", save_all=True, append_images=kept[1:], duration=[round(n * 1000 / fps) for n in long], loop=0, quality=82, method=4, minimize_size=False)
    print(name, len(kept), "pictures", (MEDIA / f"{name}.webp").stat().st_size // 1024, "kB")


def cut(film, start, end):
    high = WIDE * 9 // 16
    raw = subprocess.run(["ffmpeg", "-loglevel", "error", "-threads", "2", "-ss", str(start), "-to", str(end), "-i", str(film), "-vf", f"fps={FPS},scale={WIDE}:{high}:flags=lanczos", "-f", "rawvideo", "-pix_fmt", "rgb24", "-"], capture_output=True, check=True).stdout
    size = WIDE * high * 3
    return [Image.frombytes("RGB", (WIDE, high), raw[i:i + size]) for i in range(0, len(raw) - size + 1, size)]


def moods(folder):
    font = ImageFont.truetype("segoeui.ttf", 19)
    out = []
    for n in range(int(4.2 * FPS)):
        sheet = Image.new("RGB", (WIDE, 400), "white")
        draw = ImageDraw.Draw(sheet)
        for i, (name, start) in enumerate(MOODS):
            at = round((i * 6 + start + n / FPS) * FPS)
            left, top = i % 4 * 240, i // 4 * 200
            sheet.paste(Image.open(folder / f"{at:04}.png").convert("RGB").crop((60, 75, 300, 225)), (left, top))
            draw.text((left + 120, top + 158), name, fill=INK, font=font, anchor="mm")
        out.append(sheet)
    save(out, "moods")


def window(folder):
    """The past in the light look beside the settings in the dark one."""
    two = [Image.open(folder / f"{n}.png").convert("RGB") for n in ("light-history", "dark-settings")]
    high = max(p.height for p in two)
    gap = two[0].width // 20
    out = Image.new("RGB", (sum(p.width for p in two) + gap, high), "white")
    x = 0
    for p in two:
        out.paste(p, (x, 0))
        x += p.width + gap
    out.thumbnail((1400, 1400), Image.LANCZOS)
    out.save(MEDIA / "window.webp", quality=90)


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
    plate().save(MEDIA.parents[1] / "crates/app/mac/dive.icns")


def plate():
    """The dot on the plate that every icon of a Mac has: 824 of 1024 points, with the corners and the shadow of Apple's template."""
    n, k = 1024, 4
    form = Image.new("L", (n * k, n * k), 0)
    ImageDraw.Draw(form).rounded_rectangle((100 * k, 100 * k, 924 * k, 924 * k), 185 * k, fill=255)
    form = form.resize((n, n), Image.LANCZOS)
    out = Image.new("RGBA", (n, n), (0, 0, 0, 0))
    shadow = Image.new("L", (n, n), 0)
    shadow.paste(form, (0, 12))
    out.putalpha(shadow.filter(ImageFilter.GaussianBlur(14)).point(lambda v: v * 0.3))
    out.paste(Image.new("RGBA", (n, n), INK + (255,)), (0, 0), form)
    dot = Image.new("L", (n * k, n * k), 0)
    r, c = 206 * k, n * k / 2
    ImageDraw.Draw(dot).ellipse((c - r, c - r, c + r, c + r), fill=255)
    out.paste(Image.new("RGBA", (n, n), ORANGE + (255,)), (0, 0), dot.resize((n, n), Image.LANCZOS))
    return out


if __name__ == "__main__":
    if sys.argv[1] == "icon":
        icon()
    else:
        folder, only = Path(sys.argv[1]), sys.argv[2:]
        for name, (film, *times) in CLIPS.items():
            if not only or name in only:
                save([p for start, end in zip(times[::2], times[1::2]) for p in cut(folder / f"{film}.mp4", start, end)], name)
        if not only or "moods" in only:
            moods(folder / "states")
        if not only or "window" in only:
            window(folder / "window")
