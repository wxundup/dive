#!/bin/sh
# Builds Dive.app for Macs with Apple chips and with Intel, and packs dist/Dive.dmg with its checksum, the files of a release.
#
# SIGN_AS="Developer ID Application: ..." signs it with that certificate, and NOTARY=name has Apple check it, with a login that was saved by
# `xcrun notarytool store-credentials name`. Every Mac opens it then. Without them it belongs to nobody: a Mac asks before the first start, and forgets
# with each new version what Dive was allowed.
# KINDS=aarch64-apple-darwin builds for one kind of Mac only.
set -eu
cd "$(dirname "$0")"
export MACOSX_DEPLOYMENT_TARGET=14.0
KINDS="${KINDS:-aarch64-apple-darwin x86_64-apple-darwin}"
target="${CARGO_TARGET_DIR:-target}"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)

built=""
for kind in $KINDS; do
  rustup target add "$kind" >/dev/null 2>&1 || true
  cargo build --release --locked -p dive --target "$kind"
  built="$built $target/$kind/release/dive"
done

rm -rf dist/mac dist/Dive.dmg dist/Dive.dmg.sha256
app="dist/mac/Dive.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# shellcheck disable=SC2086
lipo -create $built -output "$app/Contents/MacOS/dive"
strip -x "$app/Contents/MacOS/dive"
sed "s/VERSION/$version/" crates/app/mac/Info.plist > "$app/Contents/Info.plist"
cp crates/app/mac/dive.icns LICENSE "$app/Contents/Resources/"

# What is inside Dive keeps its licenses: our own notes first, then the texts that come with each crate
KINDS="$KINDS" python3 - "$app/Contents/Resources/LICENSES.txt" <<'P'
import json, os, re, subprocess, sys
from pathlib import Path
run = lambda *a: subprocess.run(["cargo", *a, "--locked"], check=True, capture_output=True, text=True).stdout
used = set()
for kind in os.environ["KINDS"].split():
    used |= {" ".join(l.split()[:2]) for l in run("tree", "-p", "dive", "-e", "normal", "--target", kind, "--prefix", "none", "--format", "{p}").splitlines() if l.strip()}
texts = {}
for p in sorted(json.loads(run("metadata", "--format-version", "1"))["packages"], key=lambda p: p["name"]):
    if not p["source"] or f"{p['name']} v{p['version']}" not in used:
        continue
    found = sorted(f for f in Path(p["manifest_path"]).parent.iterdir() if f.is_file() and re.match(r"(?i)licen[sc]e|copying|notice|unlicense", f.name))
    text = "\n\n".join(f.read_text(errors="replace").strip() for f in found) or f"License: {p['license']}. {p['repository']}"
    texts.setdefault(text, []).append(f"{p['name']} {p['version']}")
rest = "".join(f"\n== {', '.join(names)}\n{text}\n" for text, names in texts.items())
Path(sys.argv[1]).write_text(Path("LICENSES.txt").read_text().replace("dive.exe", "Dive").rstrip() + "\n" + rest)
P

if [ -n "${SIGN_AS:-}" ]; then
  codesign --force --options runtime --timestamp --entitlements crates/app/mac/dive.entitlements --sign "$SIGN_AS" "$app"
else
  codesign --force --sign - "$app"
fi
codesign --verify --deep --strict "$app"
if [ -n "${NOTARY:-}" ]; then
  ditto -c -k --keepParent "$app" dist/mac/Dive.zip
  xcrun notarytool submit dist/mac/Dive.zip --keychain-profile "$NOTARY" --wait
  xcrun stapler staple "$app"
  rm dist/mac/Dive.zip
fi

ln -s /Applications dist/mac/Applications
# macOS sometimes still looks through the new files, and then says that it is busy
tries=1
until hdiutil create -ov -volname Dive -srcfolder dist/mac -format UDZO dist/Dive.dmg; do
  [ "$tries" -lt 5 ] || exit 1
  sleep $((tries * 3))
  tries=$((tries + 1))
done
if [ -n "${SIGN_AS:-}" ]; then codesign --timestamp --sign "$SIGN_AS" dist/Dive.dmg; fi
if [ -n "${NOTARY:-}" ]; then
  xcrun notarytool submit dist/Dive.dmg --keychain-profile "$NOTARY" --wait
  xcrun stapler staple dist/Dive.dmg
fi
(cd dist && shasum -a 256 Dive.dmg > Dive.dmg.sha256)
lipo -archs "$app/Contents/MacOS/dive"
du -h dist/Dive.dmg
