# Dive

<img src="docs/media/weather.webp" width="100%" alt="Somebody asks what the weather in Porto is this week. An orange dot listens, runs across the screen and leaves the words Sunny until Friday behind it. Then it stretches into a line, which turns into a sun, a rain cloud and a bar chart of the week with Thursday marked.">

Say "Hey Dive" and what you want done. Dive clicks, types, drags and draws on your Windows PC or your Mac while you talk. It hears you with speech models that run on your own machine, and the model you choose decides what to do.

All you see of it is one small orange shape. It rests as a dot in a corner, and turns into whatever it does or wants to show you.

## Install it

**On Windows**, 10 (version 1809 or newer) or 11, 64-bit:

1. Double-click `Dive-Setup.exe`. Windows may warn about a file from the internet: choose **More info**, **Run anyway**. It needs no administrator.
2. Dive's window opens. Click **Set up Dive** and choose who does the thinking.

**On a Mac** with macOS 14 or newer:

1. Open `Dive.dmg` and double-click Dive. It moves to your Applications folder by itself. The first time, macOS may say that it cannot check it: open System Settings, **Privacy & Security**, scroll down and choose **Open Anyway**.
2. Dive's window opens. Click **Set up Dive** and choose who does the thinking.
3. Press **Allow** for each of the three things macOS keeps from Dive: the microphone, Accessibility (so that it can click and type) and Screen Recording (so that it can see). That last one needs a restart, and Dive goes on where it was.

Meanwhile Dive downloads its speech models once: 2.6 GB, 1.2 GB on a slower machine, or 280 MB on a very slow one. Have 9 GB free. It keeps 6.5 GB of them, or 3 GB or half a GB with fewer models. When it is ready, an orange dot sits in the lower right corner of your screen.

You need not wait for that. Choose **Type until then**, and a click on the dot shows how far it is. These can do the thinking:

| | What you need | What it costs |
| --- | --- | --- |
| **Claude** | A Claude plan. Dive installs [Claude Code](https://code.claude.com/docs/en/setup) if it is missing and opens its sign-in | Counts against your Claude plan |
| **ChatGPT** | Your ChatGPT account | Counts against your ChatGPT plan |
| **OpenRouter** | An [API key](https://openrouter.ai/settings/keys) | $0.08 to $0.31 for 1,000 replies, or free with Nemotron |

To update, do the same with a newer `Dive-Setup.exe` or `Dive.dmg`. Your settings stay.

<details>
<summary>Other ways to install, and how to remove it</summary>

- **From the source:** see [Working on Dive](docs/development.md#build-and-run-it).
- **To another place, on Windows:** unpack `dive.zip`, open PowerShell in the new folder and run `powershell -ExecutionPolicy Bypass -File install.ps1 -Folder D:\Dive`
- **On many Windows PCs:** run `install.ps1 -From https://your.server/dive` as the user who will talk to it. That folder holds `dive.zip` and `dive.zip.sha256`. PCs without internet work too: copy the `models` folder of an installed Dive into `%LOCALAPPDATA%\Programs\Dive` first.
- **Remove it from Windows:** double-click `Uninstall.cmd` in `%LOCALAPPDATA%\Programs\Dive`. It shows what goes and asks first.
- **Remove it from a Mac:** run `/Applications/Dive.app/Contents/MacOS/dive --uninstall` in the Terminal. It shows what goes and asks first.

On Windows, everything [install.ps1](install.ps1) installs is in that one folder, plus a Start menu entry and the entry that starts it with Windows. `-NoStartup` leaves that one out.

</details>

## It works in your windows, and you see where

> "Thursday looks good. Find me a train." "Yes, that one." "Go ahead."

<img src="docs/media/train.webp" width="100%" alt="The dot turns into a triangle, flies to the field of a train website, types Porto as a dot, clicks Thu and Search, draws a ring around €24.50, picks that train after a yes, and turns yellow beside the Buy button to ask: Buy it for €24.50? After Go ahead it clicks the button.">

A triangle means it clicks or points at something, the dot in a field means it types there. Dive begins while you are still talking, and its clicks never wait for the shape: it flies along behind them.

## It asks before anything that counts, right beside the button

Dive turns yellow and asks before it sends, deletes, buys or runs a script. Say "go ahead", "no", or "yes, but on Friday". The buttons that belong to your task, such as Submit in "finish this exercise", need no second yes. It recognizes these steps by rules and by the model's own warning, and can miss one, so keep an eye on it.

## It shows you anything

> "What do I pack for the beach?" "And when is high tide?"

<img src="docs/media/things.webp" width="100%" alt="The dot becomes a line, and the line a tube of sunscreen, a parasol, a book and a cup, one after the other, with a sentence below. Then it becomes the curve of the water level, highest at 15:00.">

Charts, clocks, maps, tables, steps, diagrams and over 2,000 drawings of things. For what has no drawing, the model gives the lines itself.

## It writes its answers on your screen, the way you want them

> "What's left to bake for Saturday?" "Make it bigger." "Green, and in handwriting." "The rye is done." "Get rid of it."

<img src="docs/media/writes.webp" width="100%" alt="Beside a list of orders the dot writes what is left to bake and ends as the last period. The words get bigger, are written again in green handwriting, the rye loaves are ticked, and all of it is wiped away.">

Answers stand in free room beside your work, in letters that can be read on light and on dark windows, and make way when you move on. Size, color, font and place change by voice, most of it without asking the model again. [All you can ask for](docs/guide.md#what-it-writes-on-your-screen)

## You can go on talking, and working

> "Fix the Nimbus charges, they're software." "What model are you?" "Circle the postage for me."

Ask something else while a task runs and the answer comes at once, with the task still going below it. Use your mouse and keyboard meanwhile: the task goes on in its own window, behind yours, and nothing you do stops it. [What works that way](docs/guide.md#while-it-works)

## It works on a desktop you never see

> "In the background, put the launch date Priya posted into my calendar and invite Samira."

On Windows, each task gets a hidden desktop with its own browser, mouse and keyboard, and up to four run side by side. Your mouse, your windows and your clipboard stay yours meanwhile. It fills in forms, moves data between websites and files, writes Excel, Word and PDF files, changes the ones you name, and draws on Excalidraw and tldraw. Sign in once in Dive's own browser to the sites it should use. When a task is done, Dive tells you, but never over a game or a film. A Mac has no second desktop, so there these tasks get the hidden browser, your files and the web, but no other apps, and the browser has to be Chrome, Edge, Brave or a relative of theirs. [What it can do there, and what it cannot](docs/guide.md#work-in-the-background).

## It looks after your messages

> "Handle my Discord while I'm out." "Tell him sure, but I'll be ten minutes late."

While you are here, Dive writes who said what and sends the answer you say. While you are away, it answers by itself, after a second model has checked the draft. When a friend wants something small made, it asks its questions, has it built in T3 Code, puts it into a private repository and shows you a picture of it when you are back. [What it does, and what to know first](docs/guide.md#looking-after-your-messages)

<img src="docs/media/messages.webp" width="100%" alt="Beside a list of orders the dot writes: Sam: Quiz night on Thursday, are you in? The answer said out loud is sent to Sam. Then Mei asks for a page that splits a bill, and after a yes Dive asks Mei three questions. When the page is made, the line opens into a frame with a picture of it, above the words: Finished for Mei, private on GitHub.">

Sam, Mei and the page are made up for this clip.

## You can use the whole PC without hands

> "Show numbers." "Twelve." "Scroll down." "Start dictation."

Turn on **Hands-free** and every button can be pressed by its name or its number, any spot by a grid, and any text written, corrected and spelled out by voice. These commands run on your PC, without a model or the internet, and start about 0.3 s after you stop talking. "What can I say" shows them. [All of them, and how well they are heard](docs/guide.md#working-by-voice-alone).

## It marks what you ask about

> "Which of these still have to be baked?"

<img src="docs/media/marks.webp" width="100%" alt="The dot draws a ring around each No in the column Baked and writes: Three of them. Asked for the biggest one, it draws a ring around 30 almond rolls.">

Marks lie over any window, follow it while it scrolls, and show in recordings and screen shares.

## You can tell what it is doing without reading

<img src="docs/media/moods.webp" width="100%" alt="The dot in eight moods side by side: resting, listening, thinking, working, asking, finished, something went wrong, and asleep.">

Each mood has its own way of moving. Drag the dot to any spot on any screen and it stays there, also after a restart. If your Windows shows no animations, Dive shows none either.

## Click it for the past and the settings

<img src="docs/media/window.webp" width="100%" alt="Two views of Dive's window: past commands in the light look, and the settings in the dark one.">

Talk to someone else in the middle of a task and Dive leaves it alone. It answers to any name you teach it.

The clips are recordings of the real app at real speed. The trains and the bakery are made up, and the replies of the model were written beforehand, so that every recording comes out the same. [How they were made](docs/development.md#look-at-it).

## More things to say

| Say | What happens |
| --- | --- |
| "Complete all three exercises on this page" | It goes on until all of it is done, however many steps that takes |
| "When the export is done, close the window" | Dive watches that window and acts when it happens |
| "Research how lyrics affect students, with a diagram" | It reads the web and makes a report with its sources |
| "Rename every photo in this folder to lowercase" | It writes a script, shows it to you and runs it after your yes |
| "Make a command called focus time that mutes the sound" | "Focus time" works from then on, without a model |
| "Play this snake game and get to five" | It writes a small reflex that reacts up to 120 times a second |
| "Actually, never mind" | It drops what you just asked for |

The [guide](docs/guide.md) has the rest.

## How often it gets the job done

We wrote 35 spoken tasks after the work on Dive was finished, in made-up apps for mail, bookkeeping, spreadsheets, calendars, design, video, motion graphics and whiteboards. With Claude Haiku, Dive finished 30 of them on the first try. The version before finished 17. As background work, it finished all 33 that can be done there. [What was tried, and what still fails](docs/how-it-works.md#how-much-real-work-it-finishes).

Then the same kind of work was said aloud, by 70 voices with many accents, in kitchens, cafés and rooms where other people talk. Dive finished 264 of 275 on the first try, or 96 %, and 267 when the rest was said once more. Of 45 tasks that nobody had looked at before, it finished 41. [How that was done](docs/how-it-works.md#said-aloud-in-rooms-that-are-not-quiet).

## One small program

Dive was first written in Python and is now Rust throughout: one `dive.exe` of 55 MB. This is what the whole program takes on Windows with a Ryzen 7 9800X3D, with the same recording played into both versions:

| | Python | Rust |
| --- | --- | --- |
| The dot appears after | 1.5 to 3.0 s | 0.35 s |
| It listens after | 7.5 to 8.3 s | 2.7 s |
| Memory | 2,625 MB in 3 processes | 650 MB in 1 |
| Processor while it is quiet | 6 % of one core | about 1 % |
| Processor while somebody talks without a break | 246 % of one core | 129 % |

The 650 MB are Dive's own while it is in use. Before the first use it is 335 MB, and 45 seconds after the last one about 480 MB. Two of the speech models came after the Python version: they hear names and accents better, and cost part of this. Windows also keeps up to 2 GB of the speech model files in memory and gives that room to other programs when they need it. The model you chose takes as long to answer as before. [What was measured](docs/how-it-works.md#what-it-takes).

## What leaves your PC

- **Your voice does not.** Speech becomes text on your machine, and talk that is not for Dive is dropped there. To know you from other people, Dive keeps rows of numbers about how your voice sounds in `data/voice.json`, and no recording.
- **The names of documents Dive wrote in with you** stay in `data/papers.json`, the last eight, so that "reopen that document" works. The model you chose sees them when you ask for one. Clearing the history deletes them.
- **A command does.** Your words, the names of the controls in the active window, open window titles and, when needed, a screenshot go to the model you chose. With an OpenRouter key, a small decision model also gets the sentence and window titles, unless you switch it off.
- **A background task sends what it reads to Claude:** the web pages, files and windows it opens for that task. When Dive looks after your messages, that is the text of the window it watches.
- **The names of fonts** you ask to see and don't have go to Google Fonts, which sends the font back.
- **Keys stay with your system.** On Windows, the OpenRouter key is in Credential Manager and the ChatGPT sign-in is encrypted for your user. On a Mac both are in the Keychain.

[Models, prices and what each one receives](docs/models.md).

## Know before you start

- Dive controls your PC as you. Scripts run with your rights, not in a sandbox. Read a script before you allow it.
- The Claude part runs your own Claude Code. Anthropic has [rules](https://code.claude.com/docs/en/legal-and-compliance) about using Claude plans through other software, so read them before you build on it.
- The ChatGPT sign-in has been tested against a stand-in for OpenAI, not yet widely with real accounts. If it fails, connect Claude or OpenRouter instead.
- Answering messages has been tried on made-up chat apps only. Some services, Discord among them, forbid programs that use a personal account.
- On a slow PC, such as a laptop with two cores and 4 GB, Dive notices that and hears with two of its four speech models, or with the smallest one alone. It then begins at your first pause instead of while you talk. With the smallest one alone it also mishears more in a noisy room.
- Dive understands English. Windows blocks it from controlling apps that run as administrator, and macOS from its own password and permission windows.
- The Mac version is new. The numbers on this page were measured on Windows. [What is different on a Mac](docs/guide.md#on-a-mac)

## Work on it

[How Dive works](docs/how-it-works.md) explains the design, and [Working on Dive](docs/development.md) covers building and testing.

Dive is not open source: see [LICENSE](LICENSE). Parts from others keep their own licenses: see [LICENSES.txt](LICENSES.txt). Dive is an independent project and is not affiliated with OpenAI, Anthropic, NVIDIA or OpenRouter.
