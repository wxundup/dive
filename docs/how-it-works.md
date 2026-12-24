# How Dive works

Why listening costs nothing, what makes it quick, what it takes, and which part does what.

## Why constant listening costs no tokens

A voice detector and three NVIDIA speech models run on this PC. Nemotron shows the words while you speak. At each pause, Parakeet TDT 0.6B v3 and v2 both hear the sentence again, with the names on your screen as hints. Version 3 counts, unless it dropped part of the sentence. The model also gets the other version, so it can tell which one makes sense. It skips talk that is not for Dive. The crate `words` decides locally whether a sentence was meant for Dive.
A small model on this PC (smart-turn v3) hears from the voice whether you have finished, so Dive does not wait for a fixed silence, and it notices when another voice goes on after yours.
Everything else is dropped. A model is only called for a real command, and for the short questions above.

## What makes it quick

"Haiku" below stands for whichever model you chose.

- At the first short pause (0.16 s) the recognizer is pushed for its last word and Haiku starts on the command. Its actions wait until the sentence is certainly over. If you go on talking, that reply is dropped and a new one starts, at most 4 per sentence.
- When the window describes its own controls, Haiku gets that list without a screenshot. It asks for the picture when it needs one.
- "Click Save draft", "next tab", "open Notepad", "go to Wikipedia", "what is 37 times 43.4 in the calculator" and "put Anna in the name field" run without Haiku. `plain.rs` acts only when it understands every part of the sentence. Otherwise Haiku gets it.
- It reads only the controls you can see and use, which takes about a third of the time.
- Waits end as soon as the screen has changed and gone still.
- If another window comes to the front before the first action, Dive looks again instead of acting there.

## How it works out of your sight

A background task is a Claude Code process of its own. Dive gives it tools and decides about each step before it happens.

- **The desktop.** Windows can keep several desktops and show one of them. Dive creates another one for each task and starts programs there. Mouse and keyboard reach those programs as messages to their windows, so your pointer never moves. Programs that read the mouse directly, such as Blender, notice nothing of it.
- **The browser.** All tasks share one Chromium that has no window. Dive talks to it through a pipe that no other program can open, and every task has its own tabs and its own clipboard. The model gets a page as a list of its texts, fields and buttons, and a picture where the list is not enough. One call can hold many steps, such as filling in a whole form, so a small model needs fewer turns.
- **The files.** The crate `office` reads Excel, Word, PowerPoint and PDF files and writes Excel and Word files. When it changes a spreadsheet, it edits the file itself instead of writing a new one. It moves the formulas and calculates them again.
- **The rules.** Every step goes through `gate.rs`. The rules there compare the step with the words of the task: "tell Sam I am in" allows Send in that conversation and nothing else. PowerShell is read by a parser and runs without a question only when every part of the script is known to be harmless. What needs your yes is put aside until the rest is done.
- **The checks.** Dive tells the model what it would otherwise overlook: a field that did not take the text, or words covered by a shape on a page the model has made. For that, Dive measures the page.

## What it takes

Both versions ran on the same PC (Ryzen 7 9800X3D, Windows 11) with the same recordings and made-up windows. The numbers of the Python version are its better runs.

| | Python | Rust |
| --- | --- | --- |
| Read a window with 800 controls, web | 201 ms | 33 ms |
| Read a window with 800 controls, Qt | 408 ms | 261 ms |
| List the installed apps | 570 ms | 129 ms |
| Check a PowerShell script of a background job | 666 ms | 8 ms |
| From your words to the message with a screenshot for the model | 20 to 27 ms | 12 to 14 ms |
| From a spoken yes to the next step | 4.1 ms | 0.07 ms |
| Looks per second of the snake reflex | 720 | 7,762 |
| A core while Dive shows its work | 58.5 % | 20 % |

Text recognition, clicks and the answers of the models take as long as before, because Windows and the models do that work.

Three things pay for most of this. Listening, the interface and the actions are threads of one program that hand each other data instead of sending it between processes. The interface is drawn with Direct2D instead of in a web page. The speech models are kept in a form that Windows can map into memory. Those prepared copies take 3.6 GB more on the disk. With less than 6 GB free, Dive leaves them out and loads the models as they were downloaded, which is slower.

### While you do not use it

Measured with the bar hidden and a recording of a quiet room.

| | At work | 45 seconds after the last use |
| --- | --- | --- |
| Dive itself, share of one core | 11 to 24 % | about 1 % |
| Memory of Dive itself | 415 MB | 232 MB |
| Memory of a waiting Claude Haiku | 45 MB | 11 to 20 MB |

Then Windows gives the processor and the memory to every other program first. The first word for Dive lifts that. When people talk near the microphone, the speech model has to listen for the name, which takes about three quarters of one core while they talk. Push to talk avoids that: the microphone stays closed.

To repeat the measurement of the whole program, run `cargo run --release -p dive --example cost`.

## Parts

Each part is a crate in [`crates`](../crates).

- `app`: `dive.exe`. It starts the others and connects them.
- `core`: connects listening, tasks and the interface. It decides what a sentence belongs to, asks before risky steps, and runs conditions and background work.
- `ears`: microphone, speech recognition, and hearing when you are done. It also downloads the models.
- `words`: was that for Dive, was it a yes, what did you take back, and which requests need no model. How Dive talks is here too.
- `agent`: turns a command into actions with the model you chose.
- `models`: Claude, ChatGPT, OpenRouter, Nemotron and the decision model, the ChatGPT sign-in, and the key in Windows Credential Manager.
- `desk`: what Dive sees and does on Windows, also on hidden desktops and in its own browser: controls, screenshots, text recognition, mouse, keyboard, whiteboards, saved commands and scripts.
- `ui`: the bar, Pip and Settings. `glass`: marks and drawings on the screen.
- `reflex`: runs the small functions that react to moving games. They are written in a part of Python, which models write well, and `reflex` interprets it with no access to anything else.
- `background`: jobs in the background, their tools, and the rules about what they may do.
- `office`: reads Excel, Word, PowerPoint and PDF files, and makes and changes Excel and Word files.
- `memory`: what Dive keeps about you, and research reports.
- `types`: what all of them share. `live`: tests with a real model.

`config.json` holds your settings and `data/history.json` your commands. Both lie next to `dive.exe`.
