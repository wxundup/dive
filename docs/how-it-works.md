# How Dive works

Why listening costs nothing, what makes it quick, and which file does what.

## Why constant listening costs no tokens

A voice detector and three NVIDIA speech models run on this PC. Nemotron shows the words while you speak. At each pause, Parakeet TDT 0.6B v3 and v2 both hear the sentence again, with the names on your screen as hints. Version 3 counts, unless it dropped part of the sentence. The model also gets the other version, so it can tell which one makes sense. It skips talk that is not for Dive. `intent.py` decides locally whether a sentence was meant for Dive.
A small model on this PC (smart-turn v3) hears from the voice whether you have finished, so Dive does not wait for a fixed silence, and it notices when another voice goes on after yours.
Everything else is dropped. A model is only called for a real command, and for the short questions above.

## What makes it quick

"Haiku" below stands for whichever model you chose.

- At the first short pause (0.16 s) the recognizer is pushed for its last word and Haiku starts on the command. Its actions wait until the sentence is certainly over. If you go on talking, that reply is dropped and a new one starts, at most 4 per sentence. `Agent.guess` in `agent.py`.
- When the window describes its own controls, Haiku gets that list without a screenshot. It asks for the picture when it needs one.
- "Click Save draft", "next tab", "open Notepad", "go to Wikipedia", "what is 37 times 43.4 in the calculator" and "put Anna in the name field" run without Haiku. `plain.py` only acts when it understands every part of the sentence. Otherwise Haiku gets it.
- It reads only the controls you can see and use, which takes about a third of the time.
- Waits end as soon as the screen has changed and gone still.
- If another window comes to the front before the first action, Dive looks again instead of acting there.
- `bench/speed.py look|ears|model` times each stage.

## Files

- `app.py`: the shape's window and the tray. `cues.py`: the marks on the screen. `ui/`: what it loads. `ui-src/`: its source; `npm install` once, then `npm run build` there writes `ui/app.js`.
- `core.py`: connects listening, tasks and the interface.
- `ears.py`: microphone and speech recognition. `intent.py` and `judge.py`: was that for Dive, and was it a yes?
- `plain.py`: requests that need no model.
- `agent.py`: Haiku and the actions. `screen.py`: what Haiku sees. `hands.py`: mouse, keyboard, apps.
- `config.json`: settings. `data/history.json`: your command history.
- `claude.py`: the sizes of Claude. `decide.py`: the decision model. `quiet.py`, `background.py`, `quiet_tools.py`: background work and conditions. `persona.py`, `memory.py`: how it talks and what it keeps. `turn.py`, `repair.py`: when you are done, and what you took back.
- `reflex.py`: reflexes. `ui-src/pip-draw.js`, `pip.jsx`: the character.
- `commands.py`: saved commands and scripts. `signin.py`: ChatGPT sign-in. `chatgpt.py`, `cloud.py`, `nemotron.py`: the other models. `keystore.py`: the OpenRouter key.
