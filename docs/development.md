# Working on Dive

How to run it from a copy, build the interface, test it and film the clips of the README.

## Run it from a copy

```powershell
git clone https://github.com/wxundup/dive
cd dive
.\Install.cmd
```

`Install.cmd` sets up that folder: its own Python in `.venv`, and the speech models. Start Dive with `Dive.cmd`. To type one command without the interface, run `.venv\Scripts\python app.py --do "open Notepad"`.

## Build the interface

Dive loads `ui/app.js`, which is built from `ui-src`. You need Node only when you change it.

```powershell
cd ui-src
npm install
npm run build
```

## Film the clips

`docs/film/film.py order` speaks a sentence with a voice of Windows and films what Dive does with it on a made-up page in a hidden window. The other clips are `yes`, `marks` and `chart`. `docs/film/art.py banner`, `moods` and `panels` draw the pictures. Both write to `bench/film` and need [FFmpeg](https://ffmpeg.org). The clips use Claude Haiku.

## Tests

The files named `tests/test_*.py` need no model, microphone or account, and run on GitHub for every change. `test_background.py` also needs pip: `.tools\uv.exe pip install --python .venv\Scripts\python.exe pip`. The rest use real models or your screen, as described.

- `tests/test_agent.py`, `test_intent.py`, `test_nemotron.py`, `test_commands.py`, `test_reflex.py`: logic, no model.
- `tests/test_drawing.py`: layout, checks and the lent clipboard, on a clipboard of its own. `tests/marks.py`: circles on a made-up inbox that scrolls and changes. `tests/glass_real.py`: six seconds of the real overlay on a small test window.
- `tests/live_canvas.py excalidraw|tldraw [zoom steps]`: the real sites in a hidden window. `tests/drawing.py sales|inbox|board haiku|glm`: spoken-style drawing commands with a real model on hidden pages.
- `tests/live_snake.py 10`: the real Google Snake in a hidden window. `tests/web.py` is that window.
- `tests/reflexes.py own|haiku|luna`: ten practice games that move on while Dive looks at them. `reflexes.py agent haiku|glm snake` runs the whole agent on one.
- `tests/judging.py haiku|luna|glm`: 128 remarks, for Dive or for someone else. `tests/coherence.py haiku talk` and `talk2`: whole conversations with other people in between.
- `tests/test_wake.py`, `tests/wake_real.py learn`: wake phrases as text, and spoken by computer voices through the real speech models. `tests/lasting.py`: how long things stay, research from start to report, and that no click reaches the wrong window; no model. `tests/judgement.py`: whether Haiku sees that you moved on. `tests/research_real.py ["sentence"]`: research on the real web. `tests/report.py`: the report on wide and narrow pages, dark and light.
- `tests/test_signin.py`: ChatGPT sign-in and replies against a pretend OpenAI on this PC.
- `tests/abilities.py haiku|chatgpt|glm`: whether a model uses dragging, lists, scripts and saved commands. `tests/hands_real.py 10`: the real mouse on a practice window, once the PC has been idle for 30 seconds.
- `tests/sim.py`: recorded speech and real Haiku in a simulated window. Never touches the desktop.
- `tests/brains.py haiku|nemotron dev|new|last`: scores a model on 24 commands per set. `tests/sim.py nemotron a b g` runs the spoken scenarios with Nemotron.
- `tests/eyes.py haiku model/id+k`: clicking and reading on made-up screens; costs money for paid models. `tests/two_screens.py haiku|glm`: a stream on one screen, a board on the other.
- `tests/coherence.py haiku|glm|... [times] [fresh]`: whole conversations in a simulated desktop. `tests/spent.py`: what your OpenRouter key has used.
- `tests/everyday.py [times] [-v]`: 24 everyday requests on made-up apps that take as long to load as real ones. `tests/compare.py folder [parts] [times]`: the same against an older copy, at the same time.
- `tests/allow_real.py`: 25 spoken answers to a question, in two Windows voices, through the real speech models. `tests/test_takeover.py`: what a bump of the mouse and the talk key do.
- `tests/test_quiet.py`, `test_background.py`, `test_memory.py`, `test_decide.py`, `test_repair.py`, `test_models.py`: background work, conditions, memory, decisions, taking back and models, without a model.
- `tests/waiting.py`, `tests/background_real.py`: real background jobs and a real condition on made-up files and windows. `tests/listening.py`: made-up voices with pauses, corrections and others talking. `tests/talking.py haiku|sonnet|auto`: whole talks, checked by code and by a judge. `tests/remembering.py`: ten days of an invented person. `tests/deciding.py`: the decision model on sentences it has not seen.
- `tests/hover.py`, `tests/shake.py`: where the mouse opens Dive, and whether it flickers. `hover.py` takes five minutes. `tests/settings_view.py [heights] [normal|empty|worst]`: whether anything in Settings is cut off or scrolls.
- `tests/smooth.py`: frames per second and processor use of every state.
- `tests/plan_live.py`: real Haiku plans against a drawn window.
- `tests/e2e.py`: real mouse and keyboard in a practice window. Waits until the PC is idle.
- `tests/screens.py`: moving windows between screens, and Haiku's use of the second one.
- `bench/hints.py`: whether on-screen names pull ordinary speech off course.
- `tests/controls.py`: clicks every control in the real app; commands are caught.
- `tests/shots.py states|cards|accounts|cues|morph|react|cost`: photographs, response times and processor use. `tests/overlay_real.py`: focus and mouse on the real window. `cost` needs `psutil`.
