"""Finds words on the screen by sight, with the text recognition built into Windows. It runs on this PC in about 50 ms, in any app, also in pictures and videos."""
import re
from concurrent.futures import ThreadPoolExecutor

_pool, _engine = ThreadPoolExecutor(1, "sight"), None  # Windows wants it off the interface's thread


def _read(img):
    global _engine
    from winrt.windows.globalization import Language
    from winrt.windows.graphics.imaging import BitmapPixelFormat, SoftwareBitmap
    from winrt.windows.media.ocr import OcrEngine
    from winrt.windows.storage.streams import DataWriter
    if _engine is None:
        _engine = OcrEngine.try_create_from_user_profile_languages() or OcrEngine.try_create_from_language(Language("en-US"))
        if _engine is None:
            raise RuntimeError("Windows has no text recognition installed. Add a language with text recognition in Windows Settings")
    w = DataWriter()
    w.write_bytes(img.convert("RGBA").tobytes("raw", "BGRA"))
    bitmap = SoftwareBitmap.create_copy_from_buffer(w.detach_buffer(), BitmapPixelFormat.BGRA8, img.width, img.height)
    return [[(x.text, (r := x.bounding_rect).x, r.y, r.x + r.width, r.y + r.height) for x in line.words] for line in _engine.recognize_async(bitmap).get().lines]


def read(img):
    """The lines of text in a picture: lists of (word, left, top, right, bottom)."""
    return _pool.submit(_read, img).result(timeout=6)


def _spell(text):
    """The same for look-alikes the recognition mixes up."""
    return re.sub(r"[^\w]", "", text.lower()).translate(str.maketrans("0l1|", "oiii"))


def find(lines, words):
    """Every place of those words as (left, top, right, bottom). At the start of a word if it is anywhere there, so "gold" is not "marigold"."""
    want = [_spell(w) for w in words.split() if _spell(w)]
    if not want:
        return []
    at_start, inside = [], []
    for line in lines:
        seen = [_spell(w[0]) for w in line]
        joined = [i > 0 and line[i][1] - line[i - 1][3] < .2 * (line[i][4] - line[i][2]) and line[i - 1][0][-1:].isalnum() for i in range(len(line))]  # one word read as two
        for i in range(len(line) - len(want) + 1):
            part, box = seen[i:i + len(want)], line[i:i + len(want)]
            if len(want) == 1:
                raw = re.sub(r"\W+$", "", line[i][0])
                k = part[0].find(want[0])
                if k < 0:
                    continue
                n, (_, l, t, r, b) = max(len(raw), len(part[0]), 1), line[i]
                wide = (r - l) / max(len(line[i][0]), 1)
                skip = len(line[i][0]) - len(re.sub(r"^\W+", "", line[i][0]))
                spot = (l + wide * (k + skip), t, min(r, l + wide * (k + skip + len(want[0]))), b)
                new = k == 0 and not joined[i] or re.search(r"[^\w]" + re.escape(words.strip().lower()), line[i][0].lower())
                (at_start if new else inside).append(spot)
            elif part[:-1] == want[:-1] and part[-1].startswith(want[-1]):
                at_start.append((box[0][1], min(b[2] for b in box), box[-1][3], max(b[4] for b in box)))
    return at_start or inside
