"""Keeps the OpenRouter key in Windows Credential Manager, never in Dive's files. Settings stores one, or: python keystore.py < file"""
import sys, urllib.error, urllib.request

import pywintypes, win32cred

NAME = "Dive OpenRouter"


def load():
    try:
        return win32cred.CredRead(NAME, win32cred.CRED_TYPE_GENERIC)["CredentialBlob"].decode("utf-16-le")
    except pywintypes.error:
        return ""


def remove():
    try:
        win32cred.CredDelete(NAME, win32cred.CRED_TYPE_GENERIC, 0)
    except pywintypes.error:  # there was none
        pass


def check(key):
    """Asks OpenRouter whether it knows this key. Returns what is wrong, or None."""
    if not key or not key.isascii() or not key.isprintable() or " " in key:
        return "That is not an OpenRouter key"
    try:
        urllib.request.urlopen(urllib.request.Request("https://openrouter.ai/api/v1/key", headers={"Authorization": "Bearer " + key}), timeout=10).close()
    except urllib.error.HTTPError as e:
        return "OpenRouter does not know this key" if e.code in (401, 403) else f"OpenRouter could not check the key ({e.code}). Try again"
    except OSError:
        return "OpenRouter could not be reached. Try again"


def save(key):
    win32cred.CredWrite({"Type": win32cred.CRED_TYPE_GENERIC, "TargetName": NAME, "UserName": "openrouter", "CredentialBlob": key,
                         "Persist": win32cred.CRED_PERSIST_LOCAL_MACHINE}, 0)


if __name__ == "__main__":
    key = sys.stdin.read().strip()
    if not key:
        sys.exit("No key given")
    save(key)
    print("Saved" if load() == key else "Not saved")
