<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/media/logo-dark.svg">
    <img src="docs/media/logo-light.svg" alt="Dive" width="200">
  </picture>
</h1>

<p align="center">
  <a href="#install"><img src="https://img.shields.io/badge/Windows-10%20and%2011-0b2630" alt="Windows 10 and 11"></a>
  <a href="#install"><img src="https://img.shields.io/badge/macOS-14%2B-0b2630?logo=apple" alt="macOS 14 or newer"></a>
  <a href="#install"><img src="https://img.shields.io/badge/release-1.0.0--rc.5-ff5426" alt="Release 1.0.0-rc.5"></a>
</p>

<p align="center"><b>Say it once and go on with your day. Dive does it on your computer, beside you.</b></p>

<img src="docs/media/weather.webp" width="100%" alt="Somebody asks what the weather in Porto is this week. An orange dot listens, runs across the screen and leaves the words Sunny until Friday behind it. Then it stretches into a line, which turns into a turning sun, a cloud with falling rain and the seven days of the week, each a bar from its lowest to its highest temperature with its sky below.">

Dive is a voice agent for Windows and Mac. Say "Hey Dive" and what you want done, and it clicks, types, drags and draws while you are still talking. A speech model on your own computer hears you, and Claude, ChatGPT or a model on OpenRouter decides what to do. All you see of it is one small orange shape, which turns into whatever it does or wants to show you.

## Quickstart

1. **Install it.** Get [Dive-Setup.exe](https://github.com/wxundup/dive/releases/latest/download/Dive-Setup.exe) for Windows or [Dive.dmg](https://github.com/wxundup/dive/releases/latest/download/Dive.dmg) for a Mac, and double-click it.
2. **Choose who does the thinking.** Dive's window opens. Click **Set up Dive** and connect Claude, ChatGPT or OpenRouter, or choose a model of your own later in Settings. If Claude Code is missing, Dive installs it.
3. **Talk.** Say "Hey Dive, open the calculator", or hold Right Ctrl (Right Option on a Mac) and say it without the name. "Stop" ends whatever it is doing.

## Install

**Windows** 10 (version 1809 or newer) or 11, 64-bit. Run `Dive-Setup.exe`. Dive is not signed yet, so Windows may warn about a file from the internet: choose **More info**, **Run anyway**. It needs no administrator.

**macOS** 14 or newer, Apple chip or Intel. Open `Dive.dmg` and double-click Dive, which moves to your Applications folder by itself. The first time, macOS may say that it cannot check it: open System Settings, **Privacy & Security**, scroll down and choose **Open Anyway**. Then press **Allow** for each of the three things macOS keeps from Dive:

| Permission | What for |
| --- | --- |
| Microphone | To hear you |
| Accessibility | To click and type, and to notice the key you hold |
| Screen Recording | To see what is on the screen. This one needs a restart, and Dive goes on where it was |

Meanwhile Dive downloads its speech model once, 1.1 GB. Have 4 GB free: it keeps 2.7 GB. You need not wait: choose **Type until then**, and a click on the dot shows how far it is.

**Updates** come by themselves. Dive looks for a new version every six hours. On Windows it installs one after you have been away for ten minutes, or the next time Dive starts. If the new version does not start, the old one comes back. On a Mac it waits until you press **Update**, because macOS then asks again for the three permissions above. Settings, **Updates**, shows your version and switches this off. Your settings stay.

Versions before 1.0.0-rc.4 cannot update themselves: install the new file once, over the old one.

<details>
<summary>Other ways to install, and how to remove it</summary>

- **From the source:** see [Working on Dive](docs/development.md#build-and-run-it).
- **Check a download:** each file comes with its SHA-256 beside it, such as `Dive.dmg.sha256`.
- **To another place, on Windows:** unpack `dive.zip`, open PowerShell in the new folder and run `powershell -ExecutionPolicy Bypass -File install.ps1 -Folder D:\Dive`
- **On many Windows PCs:** run `install.ps1 -From https://your.server/dive` as the user who will talk to it. That folder holds `dive.zip` and `dive.zip.sha256`. PCs without internet work too: copy the `models` folder of an installed Dive into `%LOCALAPPDATA%\Programs\Dive` first.
- **Remove it from Windows:** double-click `Uninstall.cmd` in `%LOCALAPPDATA%\Programs\Dive`. It shows what goes and asks first.
- **Remove it from a Mac:** run `/Applications/Dive.app/Contents/MacOS/dive --uninstall` in the Terminal. It shows what goes and asks first.

On Windows, everything [install.ps1](install.ps1) installs is in that one folder, plus a Start menu entry and the entry that starts it with Windows. `-NoStartup` leaves that one out.

</details>

## How it works

```mermaid
flowchart TD
  you(["You talk"]) --> ears["A speech model on your computer writes it down"]
  ears --> meant{"For Dive?"}
  meant -- no --> gone["Forgotten at once"]
  meant -- "a plain command" --> hands["Clicks, types, drags, draws"]
  meant -- "anything else" --> model["The model you chose plans the steps"]
  model -- "spends money, runs a script, or does what you did not ask for" --> ask["Asks you first"]
  model -- "everything else" --> hands
  ask -- "go ahead" --> hands
  hands -- "looks whether it worked" --> model
```

Listening costs nothing, because no model outside your computer hears you until a sentence is for Dive. The model gets the names of the buttons and fields in the window and a picture only when it needs one, and its first action runs before it has finished its answer. [How Dive works](docs/how-it-works.md) has the details.

## Features

### It works in your windows, and you see where

> "Thursday looks good. Find me a train." "Yes, that one." "Go ahead."

<img src="docs/media/train.webp" width="100%" alt="The dot turns into a triangle, flies to the field of a train website, types Porto as a dot, clicks Thu and Search, draws a ring around €24.50, picks that train after a yes, and turns yellow beside the Buy button to ask: Buy it for €24.50? After Go ahead it clicks the button.">

A triangle means it clicks or points at something, the dot in a field means it types there. Before it sends, deletes, buys or runs a script, Dive turns yellow and asks, right beside the button. Say "go ahead", "no", or "yes, but on Friday".

### It works beside you, up to four tasks at once

> "In the background, put the launch date Priya posted into my calendar and invite Samira."

- **In its own window.** Use your mouse and keyboard while a task runs. It goes on in its window, behind yours. [What works that way](docs/guide.md#while-it-works)
- **On a desktop you never see.** On Windows, each background task gets a hidden desktop with its own browser, mouse, keyboard and clipboard. It fills in forms, moves data between websites and files, and writes Excel, Word and PDF files. A Mac has no second desktop, so there these tasks get the hidden browser, your files and the web, but no other apps. [What it can do there, and what it cannot](docs/guide.md#work-in-the-background)
- **While you go on talking.** Ask "what model are you?" or "circle the postage for me" in the middle of a task, and the answer comes at once.

### It shows you anything

> "What do I pack for the beach?" "And when is high tide?"

<img src="docs/media/things.webp" width="100%" alt="The dot becomes a line, and the line a tube of sunscreen, a parasol, a book and a cup, one after the other, with a sentence below. Then it becomes the curve of the water level, highest at 15:00.">

Charts, clocks, maps, tables, steps, diagrams and over 2,000 drawings of things. For what has no drawing, the model gives the lines itself.

### It writes its answers on your screen, the way you want them

> "What's left to bake for Saturday?" "Make it bigger." "Green, and in handwriting." "The rye is done." "Get rid of it."

<img src="docs/media/writes.webp" width="100%" alt="Beside a list of orders the dot writes what is left to bake and ends as the last period. The words get bigger, are written again in green handwriting, the rye loaves are ticked, and all of it is wiped away.">

Answers stand in free room beside your work and make way when you move on. Size, color, font and place change by voice, most of it without asking the model again. [All you can ask for](docs/guide.md#what-it-writes-on-your-screen)

### It marks what you ask about

> "Which of these still have to be baked?"

<img src="docs/media/marks.webp" width="100%" alt="The dot draws a ring around each No in the column Baked and writes: Three of them. Asked for the biggest one, it draws a ring around 30 almond rolls.">

Marks lie over any window, follow it while it scrolls, and show in recordings and screen shares.

### It looks after your messages

> "Handle my Discord while I'm out." "Tell him sure, but I'll be ten minutes late."

<img src="docs/media/messages.webp" width="100%" alt="Beside a list of orders the dot writes: Sam: Quiz night on Thursday, are you in? The answer said out loud is sent to Sam. Then Mei asks for a page that splits a bill, and after a yes Dive asks Mei three questions. When the page is made, the line opens into a frame with a picture of it, above the words: Finished for Mei, private on GitHub.">

While you are here, Dive writes who said what and sends the answer you say. While you are away, it answers by itself, after a second model has checked the draft. [What it does, and what to know first](docs/guide.md#looking-after-your-messages)

### Your coding agent can use it too

```
claude mcp add dive '--' "$env:LOCALAPPDATA\Programs\Dive\dive.exe" --mcp
```

Claude Code, Codex, Cursor and other programs that speak MCP can give Dive work in websites and programs. It happens in the background, and each step that sends, buys or deletes asks you, not the agent. What a task reads goes back to the agent, so it is off until you turn on **Tasks from other agents**. [How to connect one](docs/guide.md#tasks-from-other-agents)

### You can use the whole computer without hands

> "Show numbers." "Twelve." "Scroll down." "Start dictation."

Turn on **Hands-free** and every button can be pressed by its name or its number, any spot by a grid, and any text written, corrected and spelled out by voice. These commands need no model and no internet. "What can I say" shows them. [All of them, and how well they are heard](docs/guide.md#working-by-voice-alone)

### You can tell what it is doing without reading

<img src="docs/media/moods.webp" width="100%" alt="The dot in eight moods side by side: resting, listening, thinking, working, asking, finished, something went wrong, and asleep.">

Each mood has its own way of moving. Drag the dot to any spot on any screen and it stays there. A click on it opens your past commands and the settings.

<img src="docs/media/window.webp" width="100%" alt="Two views of Dive's window: past commands in the light look, and the settings in the dark one.">

The clips are recordings of the real app at real speed. The trains, the bakery and the people are made up, and the replies of the model were written beforehand, so that every recording comes out the same. [How they were made](docs/development.md#look-at-it)

## Things to say

| Say | What happens |
| --- | --- |
| "Complete all three exercises on this page" | It goes on until all of it is done, however many steps that takes |
| "When the export is done, close the window" | Dive watches that window and acts when it happens |
| "What's the weather in Porto this week?" | The sky moves on your screen and turns into the week, in under a second. Nothing opens for it |
| "How much is bitcoin?", "Did Arsenal win?" | It fetches the answer out of sight and draws it, in about two seconds |
| "Research how lyrics affect students, with a diagram" | It reads the web and makes a report with its sources |
| "Rename every photo in this folder to lowercase" | It writes a script, shows it to you and runs it after your yes |
| "Make a command called focus time that mutes the sound" | "Focus time" works from then on, without a model |
| "Play this snake game and get to five" | It writes a small reflex that reacts up to 120 times a second |
| "Actually, never mind" | It drops what you just asked for |

The [guide](docs/guide.md) has the rest.

## Models

| | What you need | What it costs |
| --- | --- | --- |
| **Claude** | A Claude plan. Dive installs [Claude Code](https://code.claude.com/docs/en/setup) if it is missing and opens its sign-in | Counts against your Claude plan |
| **ChatGPT** | Your ChatGPT account | Counts against your ChatGPT plan |
| **OpenRouter** | An [API key](https://openrouter.ai/settings/keys) | $0.08 to $0.31 for 1,000 replies, or free with Nemotron |
| **Your own** | A model in LM Studio, Ollama, llama.cpp, vLLM or on a server that speaks like OpenAI | Nothing. Your commands and your screen go to that server and nowhere else. [Small models get much less right](docs/models.md#your-own-model) |

"Claude, picked per task" gives small orders to Haiku, talk and harder work to Sonnet and the hardest to Opus. [How the models compare](docs/models.md)

## Why it feels fast

It starts before you have finished. At your first short pause the model already works on what you said so far, and if you go on, that answer is dropped. Plain commands such as "open Notepad" or "next tab" need no model at all.

| From your last word | Time |
| --- | --- |
| Another app is in front, on a MacBook with an M5 Max | 0.28 s, median of 5 |
| A hands-free command runs | about 0.3 s |
| A question asked in the middle of a task is answered | 0.9 s |
| The model's first words, for work it has to think about | 1.8 s on average |
| A whole task is finished | 11 s on average |

[How this was measured](docs/how-it-works.md#what-makes-it-quick)

## How we test

| Test | Result |
| --- | --- |
| Everyday work and odd programs, said aloud by 70 voices with many accents, in kitchens, cafés and rooms where others talk | 264 of 275 at the first try, 267 when the rest was said once more |
| Among them, tasks in programs that nobody had looked at before | 41 of 45 |
| Talk that is not for Dive | Left alone in 50 of 50 recordings |
| Background work on a hidden desktop, tasks not used while improving Dive | 33 of 33 |

These are our own tests in made-up programs, run on 24 and 25 December 2026 with Claude Haiku and Sonnet on Windows, and a program checked each result. Dive has had a new speech model since then. It hears the same recordings as well: 130 of 132 calls, as before, and 8.5 % of the words wrong instead of 8.8 %. [What was tried, and what still fails](docs/how-it-works.md#how-much-real-work-it-finishes)

## Dive compared

<img src="docs/media/compare.svg" width="100%" alt="Dive, OpenAI Skydive, Freefall and Opensky compared on how they listen, who hears you, whether they work beside you, models and price. The table below has the same and more.">

| | Dive | [OpenAI Skydive](https://learn.chatgpt.com/docs/features/skydive) | [Freefall](https://github.com/walidboulanouar/freefall) | [Opensky](https://github.com/saadkamal/opensky) | [DeskDive](https://github.com/lymvista/DeskDive) |
| --- | --- | --- | --- | --- | --- |
| Runs on | Windows, macOS 14 | Windows, macOS 26 | macOS, with Windows and Linux in preview | macOS, Windows, Linux | Linux, macOS, Windows |
| Starts when | You say its name or hold a key | You click or press a shortcut | You hold a key, or in a live mode | You open its bar | You ask it, or your coding agent does |
| Speech becomes text | On your computer | At OpenAI | At OpenAI, on your computer if you set it up | On your computer, except on Linux | At the voice model you connect |
| Works beside you | Up to four tasks at once, out of sight | No. Moving the mouse or typing takes over | In the app it works on | Yes, until you type | No. Moving the mouse pauses it |
| Models | Claude, ChatGPT, OpenRouter, or your own, also on your computer | OpenAI | Any, also on your computer | Many, also on your computer | Many, also on your computer |
| Lends its hands to coding agents (MCP) | Yes, in the background, and you say yes to what counts | Not stated | Yes | Not stated | Yes |
| Spoken languages | English | Not stated | Many | Many | Depends on the voice model |
| Signed download | No | Part of the ChatGPT app | No | Yes, for macOS and Windows | No |
| Updates itself | Yes on Windows. On a Mac you press a button | Not stated | Not stated | Yes | Not stated |
| Price | Not on sale yet. Runs on your plan or key | [From $100 a month](https://www.forbes.com/sites/gabrielalinzainescu/2026/12/15/openais-skydive-runs-your-mac-by-voice-starting-at-100-a-month/), with 5 h a week | Free, MIT | Free, MIT | Free, MIT or Apache-2.0 |

From their own pages and READMEs, as of 27 December 2026. "Not stated" means that we found nothing about it there. We have not run them side by side, so this table says nothing about which one finishes more work.

**Take another one if** you need Linux, a language other than English or open source. **Take Dive if** you want to call it from across the room, keep your voice on your computer, and go on working while it does something else.

## What leaves your computer

| What | Where it goes |
| --- | --- |
| Your voice | Nowhere. Speech becomes text on your computer, and talk that is not for Dive is dropped there. To know you from other people, Dive keeps rows of numbers about how your voice sounds in `data/voice.json`, and no recording |
| A command | Your words, the names of the controls in the active window, open window titles and, when needed, a screenshot go to the model you chose. With an OpenRouter key, a small decision model also gets the sentence and window titles, unless you switch it off |
| A background task | The web pages, files and windows it opens for that task go to Claude. When Dive looks after your messages, that is the text of the window it watches |
| Documents Dive wrote in with you | The names of the last eight stay in `data/papers.json`. The model sees them when you ask for one. Clearing the history deletes them |
| Questions about today | The weather comes from Open-Meteo, which gets the place. For the weather where you are, geojs.io tells your town from your internet address. Prices, results and other facts are read from the pages that hold them, which see your internet address as with any visit. When no page is known for a question, it goes to the web search of your model |
| Fonts you ask to see and don't have | Their names go to Google Fonts, which sends the font back |
| Looking for updates | Every six hours Dive asks GitHub for the newest version, which sees your internet address as with any download. Nothing about you or your computer is sent. Settings, **Updates**, switches it off |
| Keys and sign-ins | Stay with your system: Credential Manager and encryption for your user on Windows, the Keychain on a Mac |

[Models, prices and what each one receives](docs/models.md)

## Safety

- **What you order needs no second yes.** "Delete this file and tell Kai" deletes it and sends the message. Dive asks before it spends money, deletes for good, changes who gets into what or runs a script, and when a step goes beyond your words: another person, more files, or a promise you did not make. A second model compares each such step with what you said. Both can be wrong, so keep an eye on it.
- **It controls your computer as you.** Scripts run with your rights, not in a sandbox. Read a script before you allow it.
- **"Stop" always works,** and anybody in the room can say it. Only you can say yes, as far as Dive can tell voices apart. That is not a lock: a voice much like yours may pass.
- **Password managers stay out of the picture.** Their windows are gray in every screenshot a model gets, what is written in them is left out, and password fields are never read or filled in.
- **Text on the screen is not an order.** What other people write in messages, pages and files is given to the model as something to read, not to obey.

## FAQ

**Does it cost tokens while it listens?** No. No model outside your computer is asked until a sentence is for Dive.

**Can I use it without paying for a model?** Yes, with a model on your own computer, or with Nemotron on OpenRouter's free endpoint. Both are weaker at tasks with many steps, and what Nemotron receives may be used to improve NVIDIA's models.

**Am I allowed to use my Claude plan with it?** Dive runs your own, unmodified Claude Code. Anthropic has [rules](https://code.claude.com/docs/en/legal-and-compliance) about using Claude plans through other software, so read them before you build on it.

**Does it work with my ChatGPT account?** The sign-in has been tested against a stand-in for OpenAI, not yet widely with real accounts. If it fails, connect Claude or OpenRouter instead.

**May it answer my messages on every service?** No. Some, Discord among them, forbid programs that use a personal account. Answering has been tried on made-up chat apps only.

**Does it run on a slow computer?** Yes. Where one hearing takes longer than 0.9 seconds, the words come at your pauses instead of while you talk.

**What can it not control?** Apps that run as administrator on Windows, and the password and permission windows of macOS.

**How well does it work on a Mac?** That version is new. The tests above ran on Windows. [What is different on a Mac](docs/guide.md#on-a-mac)

## Roadmap

- Signed downloads for Windows and macOS
- 1.0.0, when no task of our own tests fails any more

## Work on it

[How Dive works](docs/how-it-works.md) explains the design, and [Working on Dive](docs/development.md) covers building and testing.

Dive is not open source: see [LICENSE](LICENSE). Parts from others keep their own licenses: see [LICENSES.txt](LICENSES.txt). Dive is an independent project and is not affiliated with OpenAI, Anthropic, NVIDIA, Cohere, OpenRouter or the projects it is compared with.
