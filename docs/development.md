# Working on Dive

How to build it, run it from a copy, test it and release it.

## Build and run it

You need [Rust](https://rustup.rs) 1.98 or newer with the MSVC build tools, on 64-bit Windows.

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

## Test it

```powershell
cargo run -p dive -- --get-models --only-font
cargo test --workspace
```

These tests need no model, microphone or account, and run on GitHub for every change. They use windows of their own, far off the screen, and pretend servers on this PC. With the speech models in place, the tests of `ears` also hear recordings. Without the font, the tests of `ui` that measure text pass without looking.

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
| `everyday haiku [times]` | 24 everyday requests on made-up apps that take as long to open as real ones |
| `talking haiku [times]` | Whether Dive talks like a colleague, checked by code and by a second model |
| `writing haiku [times]` | Nine conversations about what stands on the screen: what it writes and when, how that is changed, and lists that are ticked |
| `listening endings`, `listening talk` | Recorded voices with pauses, and talk in which something is taken back |
| `sim` | Recorded speech through the speech models, with a simulated window |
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

GitHub then builds `dive.zip`, installs it on a clean Windows with the real speech models, updates it, removes it, and publishes the release only if all of that worked. The repository is private, so customers cannot download from it: give them `dive.zip`, or put it with `dive.zip.sha256` on your own server for `install.ps1 -From`.

`package.ps1` builds the same `dive.zip` on your PC.
