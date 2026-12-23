"""Listens all the time, on this PC. Audio is never stored and never sent anywhere.

A tiny voice detector watches the microphone. Speech recognition only runs while someone is talking.
Three NVIDIA models share the work. Nemotron streams the words while they are spoken. At every pause, two versions of Parakeet, which make about
half as many mistakes, hear the whole sentence again. They slip up in different places, so together they do better than either: see settle().
They are given the names on the screen as hints.

Three things tell when a sentence is over: the voice itself (turn.py), the words so far (intent.silence_needed), and how loud their own words
were. A video, a game or somebody across the room is quieter than that, so it neither keeps the sentence open nor gets into it.
"""
import collections, os, re, threading, time, traceback
from concurrent.futures import ThreadPoolExecutor

import numpy as np
import sherpa_onnx
import sounddevice as sd

from intent import OVER, silence_needed
from turn import MODEL as TURN, Turn

MODEL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "models", "nemotron-speech-streaming-en-0.6b", "")
VAD = os.path.join(os.path.dirname(os.path.abspath(__file__)), "models", "silero_vad.onnx")
CAREFUL = [os.path.join(os.path.dirname(os.path.abspath(__file__)), "models", f"parakeet-tdt-0.6b-{v}", "") for v in ("v3", "v2")]
HINT = 2.5  # how strongly names on the screen are preferred over words that sound like them
MAX_HINTS = 150
SEGMENT = 8  # seconds; at a pause after this much, the words so far are settled, so a long sentence does not get slower
RATE, BLOCK = 16000, 512  # 32 ms
VAD_HANGOVER = 0.1  # quiet the detector itself waits for
PAUSE = 0.16  # quiet after which the words so far are read out, before it is certain that the sentence is over
FLUSH = np.zeros(int(RATE * 0.7), np.float32)  # pushes the last word out of the streaming model
LONGEST = 30  # seconds of one sentence, whatever else is heard
STEP = BLOCK / RATE
AGAIN = 0.32  # quiet after which a voice that did not sound finished is judged once more: with more silence behind it, that is easier to tell
SURE = 0.85  # how finished a voice has to sound to need no second look
# Somebody else goes on: for that many blocks the voice was that many decibels quieter than the words before. People do get this quiet inside a
# sentence, so it only counts when they sounded finished before it, and everything is put back when they get louder again. Set with 26 real voices.
QUIETER = ((16, 14), (25, 10), (38, 8), (62, 4))
LOUDER = 8  # decibels: a voice this much louder than the talk before it is a new one, near the microphone
SILENT = 28  # decibels below their words: not a voice, whatever the detector says
HOLDS = 1.8  # seconds a quieter voice may still be theirs, when they did not sound finished
NO_WORDS = 1.4  # seconds in which a voice brings no new word: music, a crowd, a hum


def loudness(block):
    return 20 * float(np.log10(np.sqrt((block ** 2).mean()) + 1e-6))


def level(loud):
    """How loud somebody speaks: the louder fifth begins here. Blocks without a voice are nan and do not count."""
    loud = np.asarray(loud, float)
    loud = loud[~np.isnan(loud)]
    return float(np.percentile(loud, 80)) if len(loud) else -120.0


def voiced(loud):
    return int(np.count_nonzero(~np.isnan(np.asarray(loud, float))))


def settle(first, second):
    """(the words to use, the other hearing). Version 3 mishears less, but sometimes leaves out the end of a sentence. Version 2 has it then."""
    return (second, first) if len(first.split()) < 0.85 * len(second.split()) else (first, second)


def spell(names, known=frozenset()):
    """Names as the model takes them: separated by slashes, letters only, at most four words each. Everyday words need no hint."""
    out = {}
    for name in names:
        words = re.sub(r"[^A-Za-z0-9' ]+", " ", name).split()
        if words and len(words) <= 4 and 4 <= len(" ".join(words)) <= 32 and not any(any(c.isdigit() for c in w) for w in words) and not all(w.lower() in known for w in words):
            out.setdefault(" ".join(words).lower(), " ".join(words))
    return "/".join(list(out.values())[:MAX_HINTS])


class Ears:
    """on_partial(text, forced), on_heard(text, forced), on_level(0..1), on_mic(problem or None).

    on_pause(text, forced) gets the full words at the first short pause, and may return how much quiet ends this sentence."""

    def __init__(self, mic=None, on_partial=lambda *a: None, on_heard=lambda *a: None, on_level=lambda *a: None, on_mic=lambda *a: None, on_pause=lambda *a: None):
        for path in (MODEL + "encoder.int8.onnx", *(c + "encoder.int8.onnx" for c in CAREFUL), VAD, TURN):
            if not os.path.exists(path):
                raise RuntimeError("The speech models are missing. Run get_models.py, then start Dive again")
        self.rec = sherpa_onnx.OnlineRecognizer.from_transducer(
            tokens=MODEL + "tokens.txt", encoder=MODEL + "encoder.int8.onnx",
            decoder=MODEL + "decoder.int8.onnx", joiner=MODEL + "joiner.int8.onnx", num_threads=4)
        cores = os.cpu_count() or 4
        self.careful = [self._careful(c, max(2, min(6, cores // 4))) for c in CAREFUL]
        self.both = ThreadPoolExecutor(len(CAREFUL) + 1)
        self.turn = Turn()
        self.known = {p[1:].lower() for p in self._pieces(CAREFUL[1]) if p.startswith("▁")}  # words common enough to be a single piece
        self.hints = lambda: []  # names worth listening for, asked at each pause
        self.on_early = lambda text, forced: None  # the streamed words at a pause, a moment before the careful ones
        self.worth = lambda text, forced: True  # whether these words may be for Dive; other people's talk is not heard twice
        cfg = sherpa_onnx.VadModelConfig()
        cfg.silero_vad.model = VAD
        cfg.silero_vad.threshold = 0.5
        cfg.silero_vad.min_silence_duration = VAD_HANGOVER
        cfg.silero_vad.min_speech_duration = 0.1
        cfg.silero_vad.max_speech_duration = LONGEST + 5
        cfg.sample_rate = RATE
        self.vad = sherpa_onnx.VoiceActivityDetector(cfg, buffer_size_in_seconds=60)
        self.on_partial, self.on_heard, self.on_level, self.on_mic = on_partial, on_heard, on_level, on_mic
        self.on_pause = on_pause
        self.mic, self.open, self.held = mic, False, False
        self._audio = collections.deque(maxlen=400)
        self._wake = threading.Event()
        self._last_audio, self._stream, self._using = 0.0, None, None
        s = self.rec.create_stream()
        self._feed(s, np.zeros(RATE, np.float32))  # warm up
        self._hear_again(np.zeros(RATE, np.float32))
        self._reset()
        threading.Thread(target=self._loop, daemon=True).start()

    @staticmethod
    def _pieces(folder):
        """The word pieces a model knows, in the form hints are spelled with."""
        with open(folder + "tokens.txt", encoding="utf-8") as f:
            return [line.rsplit(" ", 1)[0] for line in f if line.strip()]

    def _careful(self, folder, threads):
        with open(folder + "bpe.vocab", "w", encoding="utf-8", newline="\n") as f:
            f.writelines(f"{p}\t-1.0\n" for p in self._pieces(folder))
        return sherpa_onnx.OfflineRecognizer.from_transducer(
            tokens=folder + "tokens.txt", encoder=folder + "encoder.int8.onnx", decoder=folder + "decoder.int8.onnx",
            joiner=folder + "joiner.int8.onnx", num_threads=threads, model_type="nemo_transducer",
            decoding_method="modified_beam_search", modeling_unit="bpe", bpe_vocab=folder + "bpe.vocab", hotwords_score=HINT)

    # --- control ----------------------------------------------------------
    def listen(self, on):
        """Keep the microphone open, or close it so Windows shows it is not in use."""
        self.open = on
        self._wake.set()

    def hold(self, down):
        """The talk key. While held, everything counts as one sentence for Dive."""
        self.held = down
        self._wake.set()

    # --- microphone -------------------------------------------------------
    def _callback(self, data, frames, when, status):
        self._audio.append(data[:, 0].copy())
        self._last_audio = time.time()
        self._wake.set()

    def _want_mic(self):
        want = self.open or self.held or self._forced
        stale = self._stream and time.time() - self._last_audio > 2.5
        if self._stream and (not want or stale or self._using != self.mic):
            stream, self._stream = self._stream, None
            try:
                stream.abort()
                stream.close()
            except Exception:
                pass
            self.on_level(0.0)
        if want and not self._stream and time.time() > self._retry_at:
            try:
                self._audio.clear()
                self._stream = sd.InputStream(samplerate=RATE, channels=1, dtype="float32", device=self.mic, blocksize=BLOCK,
                                              latency="low", callback=self._callback)
                self._stream.start()
                self._using, self._last_audio = self.mic, time.time()
                self.on_mic(None)
            except Exception as e:
                self._stream, self._retry_at = None, time.time() + 3
                self.on_mic(str(e))

    _retry_at = 0.0

    # --- recognition ------------------------------------------------------
    def _reset(self, keep=()):
        self._utt, self._text, self._forced, self._quiet, self._long = None, "", False, 0.0, 0.0
        self._flushed, self._wait, self._looked = False, None, False
        self._raw, self._better, self._settled, self._since = "", "", "", []  # streamed words, careful words, settled ones, audio after those
        self._known = 0  # how many streamed words the careful ones replace
        keep = list(keep)
        self._ring = collections.deque(keep, maxlen=max(16, len(keep)))  # (audio, loudness) of about half a second, so the first word is never cut off
        self._tail = collections.deque(maxlen=SEGMENT * RATE // BLOCK)  # the last 8 seconds of this sentence, for Turn
        self._loud, self._after = [], []  # how loud each block of it was, nan without a voice. What came after their last word, as in _ring
        self._paused = 0, 0  # streamed words and blocks at the last pause
        self._other, self._fell, self._still = 0.0, None, 0  # how much quieter the other voice is; (where it got quieter, how finished they sounded before); blocks without a new word

    def _feed(self, stream, audio):
        stream.accept_waveform(RATE, audio)
        while self.rec.is_ready(stream):
            self.rec.decode_stream(stream)
        return self.rec.get_result(stream).strip()

    def _hear_again(self, audio):
        """(words, other hearing)"""
        names = spell(self.hints(), self.known)

        def hear(model):
            s = model.create_stream(hotwords=names)
            s.accept_waveform(RATE, audio)
            model.decode_stream(s)
            return s.result.text.strip()

        return settle(*self.both.map(hear, self.careful))

    def _words(self):
        """The careful words, followed by whatever was streamed since."""
        more = self._raw.split()[self._known:]
        return " ".join([self._better.rstrip(".") if more else self._better, *more]).strip()

    expecting = False  # a one-word answer may come, such as "yes". The streaming model misses some of those, so silence from it does not count
    other = ""  # how the last words sounded the second time, for the model to compare. Where the two differ, one of them may make more sense

    _ended = 0.0  # when the last sentence was over
    _again = False  # whether the last words were heard a second time
    done = 0.0  # how finished the voice sounded at the last pause, 0 to 1

    def _improve(self):
        """At a pause: hear it again, better."""
        self.other, self._again = "", False
        words, loud = self._paused
        self._paused = len(self._raw.split()), len(self._loud)
        missed = self._paused[0] == words and 4 <= voiced(self._loud[loud:]) <= 30 and (self._raw or time.time() - self._ended < 2.5)  # one word after a pause, such as "Dive". The streaming model often has nothing for those
        if self._since and (missed or (self._raw or self.expecting) and self.worth(self._words(), self._forced)):
            self._raw and self.on_early(self._words(), self._forced)
            better, other = self._hear_again(np.concatenate(self._since))
            if better:  # an empty answer means it only heard noise; the streamed words stay
                self.other = f"{self._settled} {other or self._raw}".strip()
                self._better, self._known, self._again = f"{self._settled} {better}".strip(), len(self._raw.split()), True
                if sum(map(len, self._since)) > SEGMENT * RATE:
                    self._settled, self._since = self._better.rstrip("."), []
        return self._words()

    def _finish(self):
        text, forced = self._text, self._forced
        if not self._flushed:
            self._raw = self._feed(self._utt, FLUSH)
            text = self._improve()
        first = next((i for i, (_, l) in enumerate(self._after) if not np.isnan(l)), len(self._after))
        self._reset(self._after[max(0, min(first, len(self._after) - 4) - 12):] if self._flushed else ())  # the next sentence may already have begun
        if text:
            self._ended = time.time()
        self.on_heard(text, forced)

    def _needed(self):
        """Seconds of quiet, or of somebody else, that end this sentence."""
        if self._wait is not None:
            return self._wait
        needed = silence_needed(self._text, self.done)
        # quieter, though the careful models heard no end either: that is how people sound in the middle of a sentence
        return max(needed, HOLDS if self.done < .95 else 1.2) if self._other and not OVER.search(self._text) else needed

    # --- whose voice is that? ----------------------------------------------
    def _sounded(self, ago):
        """How finished they sounded that many blocks ago."""
        return self.turn.finished(np.concatenate([*list(self._tail)[:len(self._tail) - ago], np.zeros(RATE // 5, np.float32)]))

    def _somebody_else(self):
        """How many of the last blocks came after their own words, while another voice goes on. 0 when it is still them."""
        n = len(self._loud)
        for blocks, less in QUIETER:
            now, before = self._loud[-blocks:], self._loud[:-blocks][-160:]
            if voiced(before) < 12 or voiced(now) < blocks / 2 or level(before) - level(now) < less:
                continue
            own = level(before)
            at = max((i for i in range(max(0, n - 2 * blocks), n - blocks * 3 // 4) if self._loud[i] >= own - 6), default=n - blocks) + 4  # and a soft last sound
            if not self._fell or abs(self._fell[0] - at) > 12:
                self._fell = at, self._sounded(n - at)
            if self._fell[1] < .5 and (n - self._fell[0]) * STEP < HOLDS:
                return 0
            self._other, self.done = own - level(now), self._fell[1]
            return n - self._fell[0]
        self._fell = None
        if self._still * STEP >= NO_WORDS and self._raw:
            self._stuck = self._stuck or self._sounded(self._still) + .001
            if self._still * STEP >= (3 if silence_needed(self._words()) > 1 else NO_WORDS if self._stuck >= .5 else 2.2):
                self._other, self.done = 99, 1.0
                return self._still
        else:
            self._stuck = 0.0
        return 0

    _stuck = 0.0

    def _back(self):
        """A voice after a pause. True: theirs. False: somebody else's. None: too early to tell."""
        if voiced(self._loud) < 12:
            return True
        now = [l for _, l in self._after[-8:]]
        less, enough = level(self._loud[-160:]) - level(now), self._other / 2 if self._other else 5 if self.done >= SURE else 10
        if less < (enough if voiced(now) >= 6 else 0 if self._other else 3):
            return True
        return None if voiced([l for _, l in self._after[-16:]]) < 12 else False  # words often begin softly

    def _one_word(self):
        """A single word after a pause has just ended, too short for _back() to tell whose it was: "open Notepad ... Dive"."""
        if len(self._after) < 2 or np.isnan(self._after[-2][1]):
            return False
        word = [l for _, l in self._after[-16:]]
        return voiced(word) >= 4 and level(self._loud[-160:]) - level(word) < (10 if self.done >= SURE else 16)  # "um" is soft

    def _new_voice(self):
        """Somebody near the microphone begins to talk over a video or people further away. What came before was not for Dive, so it is left out."""
        now, before = self._loud[-12:], self._loud[:-12][-160:]
        if voiced(before) < 32 or voiced(now) < 9 or level(now) - level(before) < LOUDER:
            return False
        if self._raw and self.worth(self._words(), False):  # may be them all along: every word stays, only the measure is new
            self._loud = [np.nan] * (len(self._loud) - 12) + now
            return False
        recent = list(zip(self._tail, self._loud[-len(self._tail):]))
        near = [l > level(before) + LOUDER / 2 for _, l in recent]
        first = len(near) - 12
        while first > 0 and sum(near[max(0, first - 12):first]) >= 3:  # back to their first word
            first -= 1
        first = next(i for i in range(first, len(near)) if near[i])
        self._reset([(np.zeros(BLOCK, np.float32), np.nan)] * 3 + recent[max(0, first - 3):])
        return True

    def process(self, chunk):
        """One 32 ms block. Separate from the microphone so recordings can be tested."""
        self.on_level(float(min(1, np.sqrt((chunk ** 2).mean()) * 9)))
        self.vad.accept_waveform(chunk)
        voice = self.vad.is_speech_detected()
        while not self.vad.empty():
            self.vad.pop()
        heard, loud = voice, loudness(chunk) if voice else np.nan
        if voice and voiced(self._loud) >= 6 and loud < level(self._loud[-160:]) - SILENT:
            loud, voice = np.nan, self._forced  # the detector lags a little behind the end of a word
        blocks = [(chunk, loud)]
        if self.held and not self._forced:
            self._forced = True
            if self._utt is None:
                self._utt = self.rec.create_stream()
                self._ring.clear()
        if self._utt is None:
            self._ring.append(blocks[0])
            if not voice:
                return
            self._utt, blocks = self.rec.create_stream(), list(self._ring)
            self._ring.clear()
        self._long += STEP
        talking, short, new = voice, False, None
        if self._flushed:
            self._after += blocks
            talking = voice and (self._forced or self._back())
            short = not voice and not self._other and self._one_word()
            if talking or short:  # they went on: put back the start of the word, or all of it when it was them all along
                first = next((i for i, (_, l) in enumerate(self._after) if not np.isnan(l)), 0)
                blocks = self._after if self._other else self._after[max(0, first - 12):]
                new = blocks if not self._other or self._again else blocks[-1:]  # the streaming model had those already
                self._flushed, self._wait, self._looked, self._after = False, None, False, []
                self._other, self._fell, self._still = 0.0, None, 0
        self._quiet = 0.0 if talking else VAD_HANGOVER + STEP if short else max(self._quiet, 0 if heard else VAD_HANGOVER) + STEP
        ended, new = False, new or blocks
        if not self._flushed:
            self._loud += [l for _, l in blocks]
            self._tail.extend(b for b, _ in blocks)
            if not self._forced and self._new_voice():
                self._utt, blocks = self.rec.create_stream(), list(self._ring)
                self._ring.clear()
                new = blocks
                self._loud += [l for _, l in blocks]
                self._tail.extend(b for b, _ in blocks)
            self._since += [b for b, _ in blocks]
            audio = np.concatenate([b for b, _ in new])
            ago = self._somebody_else() if voice and not self._forced else 0
            paused = ago > 0 or not voice and self._quiet >= PAUSE
            before = len(self._raw.split())
            self._raw = self._feed(self._utt, np.concatenate([audio, FLUSH]) if paused else audio)
            if paused and not self._raw:  # a single short word such as "no" needs a longer push
                self._raw = self._feed(self._utt, FLUSH)
            self._still = self._still + 1 if voice and len(self._raw.split()) == before else 0
            if ago:  # the end of the sentence was a moment ago. What came since is kept apart, in case it was them after all
                ended = self._other == 99
                self._after = list(zip(list(self._tail)[-ago:], self._loud[-ago:]))
                self._since, self._loud, self._quiet = self._since[:-ago], self._loud[:-ago], ago * STEP
                for _ in range(min(ago, len(self._tail))):
                    self._tail.pop()
            judged = self.both.submit(self._sounded, 0) if paused and not ago and not self._forced and (self._raw or self.expecting) else None
            text = self._improve() if paused else self._words()
            if judged:
                self.done = judged.result()
            if text != self._text:
                self._text = text
                self.on_partial(text, self._forced)
            if paused:
                self._flushed = True
                self._wait = self.on_pause(text, self._forced) if text else None
        elif self._wait is None and not voice and not self._other and not self._looked and self._quiet >= AGAIN and self.done < SURE and not self._forced:
            self._looked, self.done = True, self.turn.finished(np.concatenate([*self._tail, *(b for b, _ in self._after)]))
        if self._forced:
            if not self.held:
                self._finish()
        elif ended or talking is not None and self._quiet >= self._needed() or self._long > LONGEST:
            self._finish()

    def _loop(self):
        while True:
            self._wake.wait(0.25)
            self._wake.clear()
            self._want_mic()
            while self._audio:
                try:
                    self.process(self._audio.popleft())
                except Exception:  # one bad sentence must never make Dive deaf
                    traceback.print_exc()
                    self._reset()
            if self._forced and not self.held and not self._stream and self._utt:
                self._finish()
