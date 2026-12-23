"""Sentences spoken by a voice of Windows, as sound files."""
import os, subprocess
HERE = os.path.dirname(os.path.abspath(__file__))


def say_files(lines, folder, voice="Zira"):
    with open(os.path.join(folder, "list.txt"), "w", encoding="utf-8") as f:
        f.write("\n".join(lines))
    subprocess.run(["powershell", "-NoProfile", "-ExecutionPolicy", "Bypass", "-File", os.path.join(HERE, "..", "..", "tests", "say.ps1"), os.path.join(folder, "list.txt"), folder], check=True, creationflags=0x08000000)
    return [os.path.join(folder, f"{i}-{voice}.wav") for i in range(len(lines))]
