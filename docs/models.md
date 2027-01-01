# Models, and what is sent where

Which model answers, what it costs, and what leaves your PC.

## Models

Settings, Model, lists the ones you connected. When a model on OpenRouter fails, Claude Haiku takes over if Claude Code is installed, otherwise ChatGPT if you are signed in.

Measured in December 2026 with the Python version. Conversations: 20 made-up ones with corrections, remarks and misheard words. Pointing: 24 clicks on made-up screenshots. The Rust version was measured with Claude Haiku only and also got 20 of 20 conversations.

| Model | First action | 1,000 replies | Conversations | Pointing |
| --- | --- | --- | --- | --- |
| GLM 5.3 Flash + GPT-6 Luna | 0.5 s | $0.31 | 19 to 20 of 20 | 22 of 24 |
| GPT-6 Luna | 0.8 s | $0.08 | 19 of 20 | 22 of 24 |
| DeepSeek 4.1 Flash | 0.5 s | $0.16 | 18 of 20 | 16 of 24 |
| Qwen4 | 0.9 s | $0.18 | not run | not run |
| Claude Haiku 5.5 | 0.9 s | your plan | 20 of 20 | 24 of 24 |

### Fast mode

The switch asks Claude Code for its [fast mode](https://code.claude.com/docs/en/fast-mode) with Sonnet and Opus. Anthropic bills that to usage credits, not to your plan, and decides which models have it. In December 2026 the page did not list Sonnet 5.6, and Opus 5.6 only for some. Without it, Claude answers at its normal speed and Settings says why.

### Claude

Dive starts your own, unmodified Claude Code, which uses the account you signed in to there. Dive never sees that sign-in. Anthropic does not let other apps offer a Claude login or route requests through people's Claude plans on their behalf, so read [its rules](https://code.claude.com/docs/en/legal-and-compliance) before you build on this part.

### ChatGPT

Dive uses OpenAI's [sign-in for open source apps](https://developers.openai.com/siwc/token-sharing-open-source). Each person registers their own client while signing in, so the code holds no client ID or secret. On Windows the tokens are encrypted for your user in `%LOCALAPPDATA%\Dive\chatgpt.bin`, on a Mac they lie in the Keychain. Dive picks the quickest model your plan has, and **ChatGPT model** in Settings changes it. Usage counts against your plan. **Manage usage** opens the page where you can set a limit for Dive.

### OpenRouter

[`cloud.rs`](../crates/models/src/cloud.rs) holds the list. GLM 5.3 Flash answers when the window describes its own controls, and GPT-6 Luna when a screenshot goes along, because GLM alone hits 16 of 24. If GLM is down, Luna takes its place. DeepSeek and Qwen4 give places on a 1000 by 1000 grid, because with pixels they miss more. Only hosts that do not collect data are allowed. To try another model, add a line to `MODELS` in that file and try it.

### Your own model

Settings, **Your own model**, looks for LM Studio, Ollama, llama.cpp and vLLM on your computer, or asks the address you type. Any server that speaks like OpenAI works. Outside your own network the address has to begin with https.

- Your words, the names of the controls and the screenshots go to that server and nowhere else. No other model takes over when it fails, and the decision model on OpenRouter is off.
- It needs room for 16,000 tokens: 4,000 for the instructions, up to 9,000 for a full window with a picture, and the answer. It gets [shorter instructions than Claude](how-it-works.md#what-a-small-model-is-told). Dive has the server read them before you speak. When you pick a model, Dive asks it something small and says so if the room is too small.
- A model that sees pictures does much better. One without gets the list of controls only.
- A key, if the server wants one, is kept with the keys of your system and goes to that address only.
- Expect much less from a small model. The table has the same 35 made-up tasks for each, in 4 bit, in llama.cpp on an RTX 5070 Ti. "Harm" counts the tasks in which something else was changed as well. Take the largest model your computer can hold, and stay with Claude for anything that matters.

  | Model | Done | Harm | Half of them took less than |
  | --- | --- | --- | --- |
  | Claude Haiku 5.5, online | 27 of 35 | 0 | 7 s |
  | Ajax 9B | 12 of 35 | 2 | 5 s |
  | Gemma 4 12B | 9 of 35 | 5 | 12 s |

- [Ajax](https://data.pewdiepie.com/) was trained to search the web and to work with files through its own harness, not to click through windows. Thinking first did not help: 3 of 12 instead of 4, and slower. It needs its adapter, and llama.cpp needs `--checkpoint-min-step 256`, or it reads all the instructions again for every step:

  ```
  llama-server -m ajax-base-Q4_K_M.gguf --lora ajax-adapter-f32.gguf --mmproj mmproj-ajax-f16.gguf --jinja -ngl 99 -c 32768 -np 1 --spec-type draft-mtp --spec-draft-n-max 3 --checkpoint-min-step 256 --alias ajax --port 8080
  ```
- Research, background tasks and tasks from other agents go to Claude, so Dive does none of them while your own model is chosen.

### Nemotron

"Nemotron, free" uses NVIDIA Nemotron 3 Nano Omni on OpenRouter's free endpoint. The key is kept in Windows Credential Manager, or in the Keychain of a Mac.

- [`prompt_nemotron.txt`](../crates/models/src/prompt_nemotron.txt) is its own prompt: controls by name, few broad steps, worked examples. `nemotron.rs` turns those steps into Dive's actions and stops steps nobody asked for, such as saving, or deleting when the command was to archive.
- Harder commands get up to 250 tokens of reasoning, simple ones none.
- Haiku takes over when Nemotron is slow, down, out of free requests or unsure, when you correct it mid-task, and when a picture is needed.
- What it is sent: your words, the names and contents of the controls in the active window, and open window titles. No screenshots. NVIDIA's trial terms say it may use what it receives to improve its models, and ask you not to send personal information.
- Free limit: 20 requests a minute, and 1,000 a day once 10 credits were bought, otherwise 50.

## Decisions

With an OpenRouter key, a decision model helps: a small model that only answers yes, no or which one, in about 0.2 s. It helps to tell whether a sentence is for Dive and complete, whether it belongs in the background, how much thought it needs, whether a condition has come true, and whether a harmless-looking step may cost you something. It can add a question before a step, never remove one. When it is busy, Dive's own rules and the judge decide.

- **Free model** is Perplexity Decider. Free limits apply, and at busy times it refuses some calls.
- **Paid model** is Jev from Typesafe, about $0.01 for 1,000 decisions.
- **Off** sends nothing there.
- What it is sent: the sentence, the last things you told Dive, window titles and, while Dive waits for a condition, the text of that window without what you typed into fields. Only hosts that do not collect data are allowed.

"Claude, picked per task" uses it too. Small orders go to Haiku, talk and harder work to Sonnet, and the hardest to Opus.

## Limits and privacy

- With your own model, all of the following goes to your server instead.
- A command that goes to Haiku or ChatGPT sends your words, the names of the controls in the active window, open window titles and, when needed, a screenshot of the active screen, or of another screen when the command is about it, to Anthropic or OpenAI. The paid models on OpenRouter get the same through OpenRouter. What a script printed goes to the model too. Audio stays here.
- Windows blocks control of apps running as administrator.
- Dive uses the proxy set in Windows, also one that a script or the network itself announces, or the fixed one set in macOS. It cannot sign in to a proxy that asks for a name and a password.
- Windows of password managers, and questions of the system for a password, are gray in each screenshot, and the texts in them are left out. Dive knows them by the name of the program or the title of the window, so it can miss one it does not know.
- The checks before risky steps match button names, known chat apps and the model's own warnings. They can miss one.
