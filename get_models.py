"""Downloads the speech models into models/, about 1.4 GB, the one that hears when a sentence is over, and the font. Skips what is already there. Every file is checked before it is used."""
import argparse, hashlib, os, shutil, sys, tarfile, tempfile, time, urllib.error, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
FROM = "https://github.com/k2-fsa/sherpa-onnx/releases/download/asr-models/"
TURN = "https://huggingface.co/pipecat-ai/smart-turn-v3/resolve/f766f81d3cfdf7737ac64aad813d91bbfd56bf93/"  # Smart Turn by Daily, BSD-2-Clause
NEEDED = ("encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt")
MODELS = {  # folder or file in models/: (download, SHA-256)
    "silero_vad.onnx": ("silero_vad.onnx", "9e2449e1087496d8d4caba907f23e0bd3f78d91fa552479bb9c23ac09cbb1fd6"),
    "smart-turn-v3.2-cpu.onnx": (TURN + "smart-turn-v3.2-cpu.onnx", "2bb026316b14a660486a75b1733cd3fbab8c2fd0314dc9af7be49f8cca967e4f"),
    "nemotron-speech-streaming-en-0.6b": ("sherpa-onnx-nemotron-speech-streaming-en-0.6b-int8-2026-01-14.tar.bz2", "e4d001a058a6f736fa4f59accfd61bd03465fd2f8b4a8864079b2c3f86c74ac8"),
    "parakeet-tdt-0.6b-v3": ("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8.tar.bz2", "a2bc508667e1016024d4a335627c1f3d866a0b9e70a2279fed299b18e756e3d1"),
    "parakeet-tdt-0.6b-v2": ("sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8.tar.bz2", "6fc4426b54aa549a0019b8a75b8dea59164e71790a37ac56a045ad57f915f714"),
}
# General Sans. Its license lets everyone use it but nobody pass it on, so each copy of Dive gets it from its maker
FONT = "https://cdn.fontshare.com/wf/"
FONTS = {
    "general-sans-500.woff2": (FONT + "3RZHWSNONLLWJK3RLPEKUZOMM56GO4LJ/BPDRY7AHVI3MCDXXVXTQQ76H3UXA63S3/SB2OEB6IKZPRR6JT4GFJ2TFT6HBB6AZN.woff2", "c30377df1de8444d07161725c751f458beec07c28034df2fd275d1aa587a239f"),
    "general-sans-600.woff2": (FONT + "K46YRH762FH3QJ25IQM3VAXAKCHEXXW4/ISLWQPUZHZF33LRIOTBMFOJL57GBGQ4B/3ZLMEXZEQPLTEPMHTQDAUXP5ZZXCZAEN.woff2", "94a2a0e1ef59728eb65498ed7fe26e5af7e2858a3a4a278a89ac1f83a0544945"),
}


def fetch(name, address, digest, path):
    """Tries three times, because one of these files is 480 MB and a connection can drop."""
    for left in (2, 1, 0):
        try:
            return once(name, address, digest, path)
        except (OSError, EOFError) as e:  # URLError is an OSError
            if not left:
                raise SystemExit(f"Could not download {name}: {e}. Check the connection and try again")
            print(f"\nThe connection dropped ({e}). Trying again")
            time.sleep(3)


def once(name, address, digest, path):
    seen, done = hashlib.sha256(), 0
    with urllib.request.urlopen(address if "://" in address else FROM + address, timeout=60) as r, open(path, "wb") as f:
        size = int(r.headers.get("Content-Length") or 0)
        while block := r.read(1 << 20):
            f.write(block)
            seen.update(block)
            done += len(block)
            if sys.stdout.isatty():
                print(f"\r{name}  {done >> 20} of {size >> 20} MB", end="", flush=True)
    if size and done < size:
        raise EOFError("the file ended early")
    print(f"\r{name}  {max(done >> 20, 1)} MB        ")
    if seen.hexdigest() != digest:
        raise SystemExit(f"{name} is damaged or was changed. Nothing was installed from it. Try again")


def main(folder):
    os.makedirs(folder, exist_ok=True)
    for name, (download, digest) in MODELS.items():
        to = os.path.join(folder, name)
        if os.path.isfile(to) or all(os.path.isfile(os.path.join(to, n)) for n in NEEDED):
            print(f"{name}  already there")
            continue
        with tempfile.TemporaryDirectory(dir=folder) as tmp:
            got = os.path.join(tmp, "download")
            fetch(name, download, digest, got)
            if not download.endswith(".tar.bz2"):
                os.replace(got, to)
                continue
            out = os.path.join(tmp, "out")
            os.mkdir(out)
            with tarfile.open(got) as t:
                for m in t:
                    if m.isfile() and os.path.basename(m.name) in NEEDED:
                        with t.extractfile(m) as src, open(os.path.join(out, os.path.basename(m.name)), "wb") as f:
                            shutil.copyfileobj(src, f)
            if set(os.listdir(out)) != set(NEEDED):
                raise SystemExit(f"{download} does not hold the expected files")
            shutil.rmtree(to, ignore_errors=True)
            os.replace(out, to)
    print("The speech models are ready")


def fonts(folder):
    """Without them Dive shows its text in the font of Windows, so a failure here stops nothing."""
    os.makedirs(folder, exist_ok=True)
    for name, (address, digest) in FONTS.items():
        to = os.path.join(folder, name)
        if not os.path.isfile(to):
            try:
                fetch(name, address, digest, to + ".part")
                os.replace(to + ".part", to)
            except (OSError, SystemExit) as e:
                print(f"{e}. Dive uses the font of Windows instead")


if __name__ == "__main__":
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("folder", nargs="?", default=os.path.join(HERE, "models"), help="where the models go")
    ap.add_argument("--only-font", action="store_true", help="leaves out the speech models")
    args = ap.parse_args()
    fonts(os.path.join(HERE, "ui", "fonts"))
    args.only_font or main(args.folder)
