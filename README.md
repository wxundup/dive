<img src="docs/media/banner.webp" width="100%" alt="The word Dive in large letters. Pip, an orange rabbit, sits on the i as its dot, raises its ears, looks around and smiles.">

Say "Hey Dive" and what you want done. Dive clicks, types, drags and draws on your Windows PC while you talk. It hears you with speech models that run on your own machine, and the model you choose decides what to do.

## Install it with one line

Open PowerShell and paste:

```powershell
irm https://raw.githubusercontent.com/wxundup/dive/main/install.ps1 | iex
```

You need 64-bit Windows 10 or 11 and 5 GB of free space. The installer brings its own Python, needs no administrator, and downloads 1.4 GB of speech models once. When it is done, Pip appears at the top of your screen.

Then click Pip, open Settings and connect one of these:

| | What you need | What it costs |
| --- | --- | --- |
| **Claude** | [Claude Code](https://code.claude.com/docs/en/setup), signed in | Counts against your Claude plan |
| **ChatGPT** | Your ChatGPT account | Counts against your ChatGPT plan |
| **OpenRouter** | An [API key](https://openrouter.ai/settings/keys) | $0.08 to $0.31 for 1,000 replies, or free with Nemotron |

To update, run the same line again. Your settings stay.

<details>
<summary>Other ways to install, and how to remove it</summary>

- **From a download:** choose **Code**, **Download ZIP**, unpack it, and double-click `Install.cmd`. Windows may warn about a file from the internet: choose **More info**, **Run anyway**.
- **From a clone:** `git clone https://github.com/wxundup/dive`, then `Install.cmd` in that folder.
- **To another place:** `& ([scriptblock]::Create((irm https://raw.githubusercontent.com/wxundup/dive/main/install.ps1))) -Folder D:\Dive`
- **Remove it:** double-click `Uninstall.cmd` in `%LOCALAPPDATA%\Programs\Dive`. It shows what goes and asks first.

Read [install.ps1](install.ps1) before you run it, as with any script from the internet. Everything it installs is in that one folder, plus a Start menu entry.

</details>

## It starts before you finish the sentence

> "Hey Dive, put Anna Smith in the name field, then set the size to large, pick up on Saturday, and turn on gift wrap."

<img src="docs/media/order.webp" width="100%" alt="An order form for a cake. While the words appear under Pip, the name is typed, Large is chosen, then gift wrap and Saturday are clicked.">

## It asks before anything that counts, and you can answer out loud

> "Place the order." "Yes, but make it a lemon cake." "Yes, go ahead."

<img src="docs/media/yes.webp" width="100%" alt="Dive asks whether to place the order for a carrot cake. After the spoken change it picks lemon, asks again, and places the order after a yes.">

Dive asks before it sends, deletes, buys or runs a script. It recognizes these steps by rules and by the model's own warning, and can miss one, so keep an eye on it.

## It draws on your screen

> "Circle the month with the most refunds in red." "Also point an arrow at the export button that says click here."

<img src="docs/media/marks.webp" width="100%" alt="A sales table. A red circle labeled Most refunds is drawn around 31, then an arrow labeled Click here points at the Export button.">

Drawings lie over any window, follow it while it scrolls, and show in recordings and screen shares.

## It answers with pictures

> "Show me a chart of the loaves sold each month."

<img src="docs/media/chart.webp" width="100%" alt="A bar chart of loaves sold from January to June grows out of Pip's bar, with June the best month at 2,130.">

These clips are real runs, unedited in speed. A Windows voice speaks, and Dive hears it, decides with Claude Haiku and acts. The bakery is made up. [How they are filmed](docs/development.md#film-the-clips).

## Pip's ears tell you what it heard

<img src="docs/media/moods.webp" width="100%" alt="Six Pips. Both ears up: that's for me. One ear up, eyes away: that's for someone else. Then thinking, asking for a yes, done, and asleep.">

Talk to someone else in the middle of a task and Dive leaves it alone. Pip comes in seven colors with four kinds of ears, and Dive answers to any name you teach it.

## All of it fits in one small bar

<img src="docs/media/panels.webp" width="100%" alt="Four views of Dive's bar: past commands, a flow chart as an answer, the list of models, and the choice of colors, ears and hats for Pip.">

## More things to say

| Say | What happens |
| --- | --- |
| "In the background, compare the three offers in Downloads" | A second Claude does the work without your mouse, keyboard or focus |
| "When the export is done, close the window" | Dive watches that window and acts when it happens |
| "Research how lyrics affect students, with a diagram" | It reads the web and makes a report with its sources |
| "Rename every photo in this folder to lowercase" | It writes a script, shows it to you and runs it after your yes |
| "Make a command called focus time that mutes the sound" | "Focus time" works from then on, without a model |
| "Play this snake game and get to five" | It writes a small reflex that reacts up to 120 times a second |
| "Actually, never mind" | It drops what you just asked for |

The [guide](docs/guide.md) has the rest.

## What leaves your PC

- **Your voice does not.** Speech becomes text on your machine, and talk that is not for Dive is dropped there.
- **A command does.** Your words, the names of the controls in the active window, open window titles and, when needed, a screenshot go to the model you chose. With an OpenRouter key, a small decision model also gets the sentence and window titles, unless you switch it off.
- **Keys stay with Windows.** The OpenRouter key is in Credential Manager. The ChatGPT sign-in is encrypted for your user.

[Models, prices and what each one receives](docs/models.md).

## Know before you start

- Dive controls your PC as you. Scripts run with your rights, not in a sandbox. Read a script before you allow it.
- The Claude part runs your own Claude Code. Anthropic has [rules](https://code.claude.com/docs/en/legal-and-compliance) about using Claude plans through other software, so read them before you build on it.
- The ChatGPT sign-in has been tested against a stand-in for OpenAI, not yet widely with real accounts. If it fails, please [open an issue](https://github.com/wxundup/dive/issues).
- Dive understands English. Windows blocks it from controlling apps that run as administrator.

## Work on it

[How Dive works](docs/how-it-works.md) explains the design, and [Working on Dive](docs/development.md) covers building and testing.

The code is under the [MIT license](LICENSE). Parts from others keep their own: see [ui/LICENSES.txt](ui/LICENSES.txt). Dive is an independent project and is not affiliated with OpenAI, Anthropic, NVIDIA or OpenRouter.
