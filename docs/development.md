# Working on Dive

How to build it, run it from a copy, test it and release it.

## Build and run it

You need [Rust](https://rustup.rs) 1.98 or newer, with the MSVC build tools on 64-bit Windows, or with the command line tools of Xcode (`xcode-select --install`) on a Mac with macOS 14 or newer.

```powershell
gh repo clone wxundup/dive
cd dive
cargo run --release -p dive
```

The first start downloads the speech models into `models` of this folder. Your settings go to `config.json` and `data` there, so an installed Dive keeps its own. Only one Dive runs at a time: quit the installed one first.

To run one typed command without the interface:

```powershell
cargo run --release -p dive -- --do "open Notepad"
```

`DIVE_HOME` names another folder for the models, the settings and the data.

On a Mac, what you start in a terminal uses the permissions of the terminal: allow that one the microphone, Accessibility and Screen Recording. `./package.sh` makes the real `Dive.app` in `dist`, which gets its own.

### One program for two systems

What only one system can do lies in twin files with the same functions, and the crate picks one:

```rust
#[cfg_attr(windows, path = "win.rs")]
#[cfg_attr(target_os = "macos", path = "mac.rs")]
mod sys;
```

Everything else is the same code. `crates/mac` holds what several crates need from a Mac. Texts are written once, for Windows, and `dive_types::here` puts the names and keys of a Mac into them. It is for Dive's own words only, never for what somebody said or wrote.

After a change on Windows you can check the Mac half without a Mac:

```powershell
rustup target add aarch64-apple-darwin
cargo check --workspace --exclude dive-live --target aarch64-apple-darwin
```

## Test it

```powershell
cargo run -p dive -- --get-models --only-font
cargo test --workspace
```

These tests need no model, microphone or account. On GitHub they run on Windows for every change, and on a Mac when you start the workflow **Check** by hand, because it takes long. A release is built, installed, tried and removed on both. They use windows of their own, far off the screen, and pretend servers on this PC. With the speech models in place, the tests of `ears` also hear recordings. Without the font, the tests of `ui` that measure text pass without looking.

`cargo test` leaves out the tests marked `ignored`. They measure speed or need a quiet PC. To run those of one crate: `cargo test --release -p dive-core -- --ignored --nocapture`. One of them, `loan`, sends a key that no program knows to the PC in front, to see that a key pressed during a step of Dive waits and arrives once.

### Compare with the Python version

The files in `crates/*/tests/golden` hold what the Python version answered to thousands of inputs, and the Rust version has to answer the same. The scripts that wrote them are in `tests/golden` at the tag `python-and-rust`, where both versions lie side by side. Comments that name a `.py` file mean that tag. The times of day in these files are those of New York, so in another time zone the `golden` tests of `core` and `memory` fail. GitHub sets that zone before it runs them.

If you change what Dive answers on purpose, change the golden file with it.

### Test with a real model

`dive-live` plays whole conversations to a real Claude Haiku on pretend desktops. It uses your Claude plan and never touches your screen, mouse or microphone.

```powershell
cargo run --release -p dive-live -- coherence haiku
```

| Suite | What it tries |
| --- | --- |
| `coherence haiku [times] [fresh\|talk\|talk2]` | Conversations with corrections, remarks and misheard words, also with other people in between |
| `everyday haiku\|auto [times]` | 24 everyday requests on made-up apps that take as long to open as real ones |
| `talking haiku [times]` | Whether Dive talks like a colleague, checked by code and by a second model |
| `writing haiku [times]` | Nine conversations about what stands on the screen: what it writes and when, how that is changed, and lists that are ticked |
| `listening endings`, `listening talk` | Recorded voices with pauses, and talk in which something is taken back |
| `sim` | Recorded speech through the speech models, with a simulated window |
| `facts [auto] [only=words] [out=cards.json]` | 22 questions about today, with the real web: how long each takes, that nothing opened, and which picture answered. `cargo run -p dive-glass --example shape -- <folder> cards:<file>` draws them |
| `remembering` | Ten days of an invented person |
| `waiting`, `background_real` | A condition and background jobs, on made-up files and windows |
| `work front [ids] [model=haiku]` | 135 practice tasks in `bench/work` with mail, sheets, accounts, drawing, video, design and games, done in a window as if on your screen. `model=` also takes `sonnet`, `opus` and `nemotron`; `part=1/3` does every third task |
| `work back [ids] [jobs=4]` | The same tasks as background jobs, several at once. It also watches your desktop and counts windows, consoles and mouse moves that are not yours |
| `work chats [nib\|den\|relay]` | Somebody writes in a made-up chat app: they are here and say what to answer, they are away, or a friend wants a page made. T3 Code and GitHub are stand-ins, and nothing goes out |
| `work aside [ids] [jobs=4]` | The same tasks while somebody else uses the PC: after the first step they go to a window of their own, write a letter in it, and ask Dive for something else and which model it is. The letter must hold exactly what was typed, and nothing may come in front of it |
| `answers [times]` | What the model makes of 44 replies to "may I do this?", of 40 things said while a message waits for an answer, and of 20 windows in which something they wait for has happened or not. Fails at a single yes that was none, and at a single message that should not have gone out |
| `work own "a task"` | One task of your own as a background job, on real websites and files |
| `quiz haiku` | A background job of about 45 steps in a window on a desktop of its own |
| `reflexes own`, `reflexes haiku`, `reflexes agent haiku snake` | Practice games that move on while Dive looks at them |

A model does not answer the same way twice, so run a suite more than once before you believe a small difference.

### Look at it

The shape has one model to follow: [docs/look](look), a film of 46 seconds and the page that draws it. Its sizes, times and colors are the ones in `crates/glass/src/one.rs`.

| Command | What it makes |
| --- | --- |
| `cargo run --release -p dive --example film -- film.mp4` | All of Dive doing what the film in `docs/look` shows, on a hidden desktop: the real program on a real page in a real browser. Only the model's replies are written beforehand, and the words come as text instead of sound. `writes`, `marks` and `things` after the file name are other scenes, and a number after that is how many pictures a second. Needs ffmpeg |
| `cargo run -p dive-glass --example shape -- bench/shape moods 10` | Single pictures of the shape alone, without a window. The scenes are `film`, `moods`, `things`, `asks` and `states` |
| `cargo run -p dive-ui --example shots -- bench/shots` | Dive's window: the past, the settings, a question, an error, light and dark |
| `cargo run -p dive --example talk -- bench/talk "what is the capital of Peru?" "make it red"` | All of Dive on a hidden desktop in front of a made-up page, with these sentences typed to it. It asks a real Claude Haiku |
| `cargo run --release -p dive --example cost` | Start-up time, processor and memory over a minute |
| `FILM=bench/shape cargo test -p dive-glass --test shape` | Pictures from the tests of the shape |

The head of [`docs/media/make.py`](media/make.py) says how the clips of the README and the icon are made.

## Release it

1. Set `version` in `Cargo.toml`, run `cargo check` so that `Cargo.lock` follows, and commit both.
2. Tag that commit and push the tag:

	```powershell
	git tag v1.0.0
	git push origin v1.0.0
	```

GitHub then builds `Dive-Setup.exe`, `dive.zip` and `Dive.dmg`, installs each on a clean machine with the real speech models, removes it again, and publishes a pre-release only if all of that worked. The tag is the version with a `v` before it. Versions look like `1.0.0` or `1.0.0-rc.4`, and nothing else counts as one.

3. Try it. No installed Dive takes it yet. When it is good, sign it and make it the newest release:

	```powershell
	gh release download v1.0.0 -D dist\signed -p Dive-Setup.exe -p Dive.dmg
	cargo run --release -p dive --example sign -- $HOME\.dive-signing\update.key dist\signed
	gh release upload v1.0.0 dist\signed\update.json
	gh release edit v1.0.0 --prerelease=false --latest
	```

From then on every installed Dive finds it within six hours. To take a release back, make the one before the newest again: `gh release edit v0.9.9 --latest`. A Dive that already has the newer one keeps it, because it never goes back to an older version.

### How it updates itself

`update.json` says which version is the newest, with the size and SHA-256 of both files. Its first line is a signature of the rest (Ed25519). Dive holds only the public half of the key, `KEY` in [`update.rs`](../crates/app/src/update.rs), and installs nothing that the other half did not sign. That half lies in `.dive-signing\update.key` in the user folder of the maker's PC and nowhere else. **Keep a copy of it in a safe place.** Without it no installed Dive can ever be updated again, and whoever has it can put a program on every computer that runs Dive.

Before anything changes, the new version has to start once and say its number. The old one then stays beside it and watches: if the new one ends before it is up, does not come up within 30 seconds, or hangs for five minutes, the old one takes its place again and does not try that version a second time.

A Dive that was built from the source or runs from an unpacked zip does not look for updates. `DIVE_UPDATES` names another address in place of `https://github.com/wxundup/dive/releases`, for tries with a server of your own. The signature is checked there as well.

`Dive-Setup.exe` is `dive.exe` under another name: started as that, it unpacks `install.ps1` from inside itself, runs it and starts the installed Dive. With `DIVE_INSTALL_TO` naming a folder it installs there and starts nothing.

`package.ps1` builds the same files on your PC, and `package.sh` the same `Dive.dmg` on a Mac.

### Sign it for the Mac

Without a signature from Apple, a Mac asks before Dive's first start and forgets with every new version what Dive was allowed. To avoid both you need a paid Apple developer account:

1. Make a **Developer ID Application** certificate in Xcode, Settings, Accounts, Manage Certificates.
2. Save a login for Apple's check once: `xcrun notarytool store-credentials dive`
3. Build with both: `SIGN_AS="Developer ID Application: Name (TEAM)" NOTARY=dive ./package.sh`
