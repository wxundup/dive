"""Writes crates/reflex/src/caption.bin: the letters under the pictures of a film strip, as Pillow draws them (Aileron, public domain).
For 0 to 9 and the point 8 columns each, then 80 columns for " s before the end", all 9 rows high, one byte for how dark each pixel is."""
import os
import numpy as np
from PIL import Image, ImageDraw

def dark(text):
    im = Image.new("RGB", (160, 22), "white")
    ImageDraw.Draw(im).text((4, 4), text, fill="black")
    return 255 - np.asarray(im)[5:14, 4:, 0]

signs = {c: dark(c)[:, :8] for c in "0123456789."}
tail = dark(" s before the end")[:, :80]
for i in range(0, 1300):  # they really are put together like this
    text, x, sheet = f"{i / 10:.1f}", 0, np.zeros((9, 156), np.uint8)
    for c in text:
        sheet[:, x:x + 8] = np.maximum(sheet[:, x:x + 8], signs[c])
        x += 2 if c == "." else 6
    sheet[:, x:x + 80] = np.maximum(sheet[:, x:x + 80], tail)
    assert (sheet == dark(text + " s before the end")).all(), text
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "crates", "reflex", "src", "caption.bin"), "wb") as f:
    f.write(b"".join(signs[c].tobytes() for c in "0123456789.") + tail.tobytes())
