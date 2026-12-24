<img src="docs/media/banner.webp" width="100%" alt="The word Dive in large letters. Pip, an orange rabbit, sits on the i as its dot, waves, watches a butterfly land on his nose, hops and washes his face.">

Say "Hey Dive" and what you want done. Dive clicks, types, drags and draws on your Windows PC while you talk. It hears you with speech models that run on your own machine, and the model you choose decides what to do.

## Install it with one line

Open PowerShell and paste:

```powershell
irm https://raw.githubusercontent.com/wxundup/dive/main/install.ps1 | iex
```

You need 64-bit Windows 10 or 11 and 8 GB of free space, of which Dive keeps 5.3 GB. The installer needs no administrator. It downloads Dive (18 MB) and, once, 1.4 GB of speech models. When it is done, Pip appears at the top of your screen.

Then click Pip, open Settings and connect one of these:

| | What you need | What it costs |
| --- | --- | --- |
| **Claude** | [Claude Code](https://code.claude.com/docs/en/setup), signed in | Counts against your Claude plan |
| **ChatGPT** | Your ChatGPT account | Counts against your ChatGPT plan |
| **OpenRouter** | An [API key](https://openrouter.ai/settings/keys) | $0.08 to $0.31 for 1,000 replies, or free with Nemotron |

To update, run the same line again. Your settings stay.

<details>
<summary>Other ways to install, and how to remove it</summary>

- **From a download:** get `dive.zip` from the [newest release](https://github.com/wxundup/dive/releases/latest), unpack it, and double-click `Install.cmd`. Windows may warn about a file from the internet: choose **More info**, **Run anyway**.
- **From the source:** see [Working on Dive](docs/development.md#build-and-run-it).
- **To another place:** `& ([scriptblock]::Create((irm https://raw.githubusercontent.com/wxundup/dive/main/install.ps1))) -Folder D:\Dive`
- **Remove it:** double-click `Uninstall.cmd` in `%LOCALAPPDATA%\Programs\Dive`. It shows what goes and asks first.

Read [install.ps1](install.ps1) before you run it, as with any script from the internet. Everything it installs is in that one folder, plus a Start menu entry.

</details>

## It starts before you finish the sentence

> "Hey Dive, put Anna Smith in the name field, then set the size to large, pick up on Saturday, and turn on gift wrap."

<img src="docs/media/order.webp" width="100%" alt="An order form for a cake. While the words appear under Pip, the name is typed, Large is chosen, then gift wrap and Saturday are clicked.">

## It writes its answers on your screen, the way you want them

> "What's left to bake for Saturday?" "Make it bigger." "Green, and in handwriting." "The rye is done." "Get rid of it."

<img src="docs/media/writes.webp" width="100%" alt="A list of orders. Dive types what is left to bake beside it, letter by letter, makes the words bigger, types them again in green handwriting, ticks the rye loaves, and wipes the list away.">

Answers are typed into free room beside your work and make way when you move on. Size, color, font and place change by voice, most of it without asking the model again. [All you can ask for](docs/guide.md#what-it-writes-on-your-screen)

## It asks before anything that counts, and you can answer out loud

> "Place the order." "Yes, but make it a lemon cake." "Yes, go ahead."

<img src="docs/media/yes.webp" width="100%" alt="Dive asks whether to place the order for a carrot cake. After the spoken change it picks lemon, asks again, and places the order after a yes.">

Dive asks before it sends, deletes, buys or runs a script. The buttons that belong to your task, such as Submit in "finish this exercise", need no second yes. It recognizes these steps by rules and by the model's own warning, and can miss one, so keep an eye on it.

## You can go on talking, and working

> "Fix the Nimbus charges, they're software." "What model are you?" "Circle the postage for me."

Ask something else while a task runs and the answer comes at once, with the task still going below it. Take the mouse or switch to another window and Dive lets go of it: the task goes on in its own window, behind yours. [What works that way](docs/guide.md#while-it-works)

## It works on a desktop you never see

> "In the background, put the launch date Priya posted into my calendar and invite Samira."

Each task gets a hidden Windows desktop with its own browser, mouse and keyboard, and up to four run side by side. Your mouse, your windows and your clipboard stay yours meanwhile. It fills in forms, moves data between websites and files, writes Excel, Word and PDF files, changes the ones you name, and draws on Excalidraw and tldraw. Sign in once in Dive's own browser to the sites it should use. When a task is done, Pip tells you, but never over a game or a film. [What it can do there, and what it cannot](docs/guide.md#work-in-the-background).

## You can use the whole PC without hands

> "Show numbers." "Twelve." "Scroll down." "Start dictation."

Turn on **Hands-free** and every button can be pressed by its name or its number, any spot by a grid, and any text written, corrected and spelled out by voice. These commands run on your PC, without a model or the internet, and start about 0.3 s after you stop talking. "What can I say" shows them. [All of them, and how well they are heard](docs/guide.md#working-by-voice-alone).

## It draws on your screen

> "Circle the month with the most refunds in red." "Also point an arrow at the export button that says click here."

<img src="docs/media/marks.webp" width="100%" alt="A sales table. A red circle labeled Most refunds is drawn around 31, then an arrow labeled Click here points at the Export button.">

Drawings lie over any window, follow it while it scrolls, and show in recordings and screen shares.

## It answers with pictures

> "Show me a chart of the loaves sold each month."

<img src="docs/media/chart.webp" width="100%" alt="A bar chart of loaves sold from January to June grows out of Pip's bar, with June the best month at 2,130.">

The clips of the order form, the question, the circles and the chart are real runs, unedited in speed. A Windows voice speaks, and Dive hears it, decides with Claude Haiku and acts. The bakery is made up. They were filmed with the Python version of Dive, which is slower and shows Pip as he looked then. [How they were filmed](https://github.com/wxundup/dive/tree/python/docs/film).

## Put Pip where you want him

<img src="docs/media/carry.webp" width="100%" alt="The mouse picks Pip up by the tuft of hair and he dangles behind it. At the right edge his bar opens to the left, and in the lower left corner a card opens to the right and upward.">

Drag him to any spot on any screen and he stays there, also after a restart. His bar opens to the side where there is room, the way a right-click menu does. When you do not need him he hops into a hole and pulls it shut.

Left alone he washes his face, nibbles a carrot, watches a butterfly, reads or stretches. There are 37 of these small scenes, and which one comes depends on what Dive is doing.

## Pip's ears tell you what it heard

<img src="docs/media/moods.webp" width="100%" alt="Six Pips. Both ears up: that's for me. One ear up, eyes away: that's for someone else. Then thinking, asking for a yes, done, and asleep.">

Talk to someone else in the middle of a task and Dive leaves it alone. Pip comes in seven colors with four kinds of ears, and Dive answers to any name you teach it.

## All of it fits in one small bar

<img src="docs/media/panels.webp" width="100%" alt="Four views of Dive's bar: past commands, a flow chart as an answer, the list of models, and the choice of colors, ears and hats for Pip.">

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

## One small program

Dive was first written in Python and is now Rust throughout: one `dive.exe` of 48 MB. This is what the whole program takes on a Ryzen 7 9800X3D, with the same recording played into both versions:

| | Python | Rust |
| --- | --- | --- |
| The bar appears after | 1.5 to 3.0 s | 0.2 to 0.35 s |
| It listens after | 7.5 to 8.3 s | 2.0 s |
| Memory | 2,625 MB in 3 processes | 395 MB in 1 |
| Processor while it is quiet | 6 % of one core | 1.6 % |
| Processor while somebody talks without a break | 246 % of one core | 90 % |

The 395 MB are Dive's own. Windows also keeps up to 2 GB of the speech model files in memory and gives that room to other programs when they need it. The model you chose takes as long to answer as before. [What was measured](docs/how-it-works.md#what-it-takes).

## What leaves your PC

- **Your voice does not.** Speech becomes text on your machine, and talk that is not for Dive is dropped there.
- **A command does.** Your words, the names of the controls in the active window, open window titles and, when needed, a screenshot go to the model you chose. With an OpenRouter key, a small decision model also gets the sentence and window titles, unless you switch it off.
- **A background task sends what it reads to Claude:** the web pages, files and windows it opens for that task.
- **Keys stay with Windows.** The OpenRouter key is in Credential Manager. The ChatGPT sign-in is encrypted for your user.

[Models, prices and what each one receives](docs/models.md).

## Know before you start

- Dive controls your PC as you. Scripts run with your rights, not in a sandbox. Read a script before you allow it.
- The Claude part runs your own Claude Code. Anthropic has [rules](https://code.claude.com/docs/en/legal-and-compliance) about using Claude plans through other software, so read them before you build on it.
- The ChatGPT sign-in has been tested against a stand-in for OpenAI, not yet widely with real accounts. If it fails, please [open an issue](https://github.com/wxundup/dive/issues).
- Dive understands English. Windows blocks it from controlling apps that run as administrator.

## Work on it

[How Dive works](docs/how-it-works.md) explains the design, and [Working on Dive](docs/development.md) covers building and testing.

The code is under the [MIT license](LICENSE). Parts from others keep their own: see [LICENSES.txt](LICENSES.txt). Dive is an independent project and is not affiliated with OpenAI, Anthropic, NVIDIA or OpenRouter.
