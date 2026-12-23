"""Photographs the character for the tray before it has been drawn for the first time: ui/pip.png and ui/pip-asleep.png."""
import os, subprocess, sys
HERE = os.path.dirname(os.path.abspath(__file__)); SRC = os.path.join(HERE, "..", "ui-src")
for mood, name in (("hear", "pip"), ("sleep", "pip-asleep")):
    open(os.path.join(SRC, "icon.gen.jsx"), "w").write(f"import {{ paint }} from './pip.jsx'; paint(document.querySelector('canvas'), 256, {{}}, '{mood}', true);")
    subprocess.run(["npx", "esbuild", "icon.gen.jsx", "--bundle", "--jsx=automatic", "--outfile=icon.gen.out.js", "--log-level=error"], cwd=SRC, shell=True, check=True)
    open(os.path.join(SRC, "icon.gen.html"), "w").write('<body style="margin:0;background:transparent"><canvas></canvas><script src=icon.gen.out.js></script>')
    subprocess.run([sys.executable, os.path.join(HERE, "photo.py"), os.path.join(SRC, "icon.gen.html"), os.path.join(HERE, "..", "ui", name + ".png"), "256", "256", "900", "clear"], check=True)
for f in ("icon.gen.jsx", "icon.gen.out.js", "icon.gen.html"): os.remove(os.path.join(SRC, f))
