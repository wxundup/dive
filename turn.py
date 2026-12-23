"""Has somebody finished what they were saying? The words alone do not tell: "open the file" and "open the file ..." look the same. The voice does.

Smart Turn v3.2 by Daily (pipecat-ai/smart-turn-v3, BSD-2-Clause) listens to the melody of the last seconds. It runs on this PC, in a few hundredths of a second.
"""
import os

import numpy as np

MODEL = os.path.join(os.path.dirname(os.path.abspath(__file__)), "models", "smart-turn-v3.2-cpu.onnx")
RATE, SECONDS = 16000, 8
_FFT, _HOP, _BINS = 400, 160, 80


def _mel():
    """The 80 bands Whisper hears in: even steps up to 1000 Hz, growing ones above, each band with the same area (Slaney's scale)."""
    mels = np.linspace(0, 15 + np.log(8) / (np.log(6.4) / 27), _BINS + 2)
    edges = np.where(mels < 15, mels * 200 / 3, 1000 * np.exp(np.log(6.4) / 27 * (mels - 15)))
    at = np.linspace(0, RATE / 2, _FFT // 2 + 1)[:, None]
    up, down = (at - edges[:-2]) / (edges[1:-1] - edges[:-2]), (edges[2:] - at) / (edges[2:] - edges[1:-1])
    return (np.maximum(0, np.minimum(up, down)) * 2 / (edges[2:] - edges[:-2])).astype(np.float32)


_BANDS, _WINDOW = _mel(), np.hanning(_FFT + 1)[:-1].astype(np.float32)


def features(audio):
    """Whisper's picture of the last 8 seconds, 80 bands by 800 steps. Shorter audio gets its silence in front, as in the training."""
    audio = np.asarray(audio, np.float32)[-SECONDS * RATE:]
    audio = np.pad(audio, (SECONDS * RATE - len(audio), 0))
    audio = (audio - audio.mean()) / np.sqrt(audio.var() + 1e-7)
    frames = np.lib.stride_tricks.sliding_window_view(np.pad(audio, _FFT // 2, mode="reflect"), _FFT)[::_HOP][:-1]
    power = np.abs(np.fft.rfft(frames * _WINDOW)) ** 2
    log = np.log10(np.maximum(power @ _BANDS, 1e-10))
    return ((np.maximum(log, log.max() - 8) + 4) / 4).T.astype(np.float32)


class Turn:
    def __init__(self, path=MODEL):
        import onnxruntime as ort
        o = ort.SessionOptions()
        o.intra_op_num_threads, o.inter_op_num_threads, o.log_severity_level = 2, 1, 3
        self.run = ort.InferenceSession(path, o, providers=["CPUExecutionProvider"]).run
        self.finished(np.zeros(RATE, np.float32))  # warm up

    def finished(self, audio):
        """0 to 1: how sure it is that they are done. audio: 16 kHz, mono, up to the pause."""
        return float(self.run(None, {"input_features": features(audio)[None]})[0].reshape(-1)[0])
