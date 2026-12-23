# Using Dive

Everything you can say and set. To install it, see the [README](../README.md).

## Use

- Start it from the Start menu. Dive is Pip, a small character that comes to the top of the screen when you call it and leaves when it is done. Say "Hey Dive", hold Right Ctrl while you talk, or click its tray icon to type a command, see past ones or change settings. Click elsewhere or press Esc to close it. Quit from the tray icon.
- Pip stays in its place and a dark bar grows out from under it with what it hears and does. Its ears tell you who it thinks you are talking to: both up means it is listening to you, one up with the eyes turned away means it takes your words for talk with someone else, folded means asleep. Steps already done stay as small icons, key presses show as keycaps.
- Settings, Character changes Pip's color, ears and what it wears. The color is also used for the marks on the screen and the tray icon.
- While you do not need it, nothing of Dive is on the screen. To keep Pip there, turn on Settings, Character, **Stay on screen when idle**. It still leaves while a game or film fills the screen.
- Pip moves to the screen you are working on, and shows in recordings and screen shares.
- On the screen itself, Dive outlines each control it uses, and marks clicks, drags and scrolling where they happen.
- "Hey Dive, open Notepad" works hands-free. You can also hold Right Ctrl while you talk.
- Call it what you like. Settings, **Wake phrase** takes up to five: "Hey Jarvis", "Computer", "Assistant" or a word you made up. Or say "from now on I call you Jarvis". The microphone beside a phrase learns how you say it: say it three times and Dive keeps how it was heard. With an everyday word such as "computer", a sentence that only begins with that word is checked before Dive acts on it.
- While it works, just talk to correct it: "No, the other one", "and then save it". It pauses while you speak and carries on from there.
- "Stop", Esc or a click of your own stops it. Moving the mouse only pauses it: it goes on once the mouse is still, and stops if you keep moving for more than 1.5 seconds. Afterwards, say what to do instead, or "continue".
- "This" and "that" work. Dive knows which text you selected and which control the mouse is on. Both go to the model with your command.
- You can turn to someone else at any moment, also in the middle of a sentence. Dive leaves that alone and comes back when you do. See [Who was that for?](#who-was-that-for)
- It remembers the last few commands of a conversation: "make it blue", "now do that on the second one", "do that again".
- For 15 seconds after a task, follow-ups do not need the name. After a question from Dive it is 25 seconds.
- Tired of the name? Settings, **Listen**, "To any command" does without it. Dive then decides for each sentence whether it was meant for it.
- Changed your mind? "Actually never mind", "scratch that", "you know what, don't", "just kidding" or "forget the second one" take back all or part of what you said. The same words inside a message you dictate stay in it.
- Before it sends, deletes, buys or runs something in a terminal, it asks, and you can answer out loud. See [Saying yes or no](#saying-yes-or-no).
- A long task has no limit on steps or time: "complete all three exercises", "go through every page". Dive goes on until all of it is done. It stops when it gets nowhere: ten looks or failed tries in a row, or the same steps again and again on a screen that does not change. A model that says nothing for 25 seconds is given up too, 60 when it writes code. Esc or "stop" ends it at any time.
- What you asked for needs no second yes. "Finish this exercise" covers its Submit and Next buttons, unless you said something like "but don't submit it".
- Say a whole list in one go: "Hey Dive, put Anna in the name field, then set the size to large, and ...". Each step runs once you start on the next, while you keep talking.
- Background ("this is for my sister"), conditions and things you take back ("actually no, don't") are not acted on. Anything risky waits until you have stopped talking.

## Saying yes or no

Every question can be answered by voice, in your own words and without the name.

| You say | Dive does |
|---|---|
| "Yes", "sure, go for it", "looks good, send it" | goes ahead |
| "No", "don't send that", "leave it" | does not do it, and the model is told what you refused |
| "Yes, but make it Friday", "change the name to Anna" | makes the change, then asks again |
| "What does it say?", "who is it going to?" | answers, and keeps waiting |
| "Hold on" | keeps waiting |

- Tapping the talk key is a yes and Esc is a no. Holding the talk key lets you talk. You can also type the answer.
- With push to talk, the microphone opens while a question is on the screen and closes after it. If you switched listening off, it stays closed: hold the talk key to answer.
- Words you began before the question appeared never count as a yes. During a call a bare "yes" is not enough: say "allow it".
- Clear answers are recognized on this PC. Unclear ones go to the model as one short question with your words and what Dive asked.
- A "yes" from a video or another person in the room can be taken for yours. Dive does not know voices apart.

## What it can do

- Click, type, scroll, press and hold keys, open apps and pages, and move windows between screens.
- Drag and drop, draw a stroke, set a slider to a value, and pick several things with Ctrl or Shift.
- Draw on the screen over any window, answer with charts and diagrams, and draw on Excalidraw and tldraw. See [Drawing](#drawing).
- Play and react in real time: "play this snake game and get to five", "click it the moment it turns green". See [Reflexes](#reflexes).
- Work through a list: "move all the cards to Done", "press Tab ten times".
- Run a PowerShell script for what a mouse cannot do: "rename every photo in this folder to lowercase", "what are my five biggest downloads?"
- Save its own commands. "Make a command called focus time that opens Notepad and mutes the sound." Say "focus time" later and it runs without a model. Settings lists them.

**Scripts run as you, not in a sandbox.** Dive shows the whole script and waits for your yes before it first runs, and asks again when the text changes. It asks every time for scripts that delete, stop programs, change the registry or use the internet. It refuses some outright, such as scripts that hide what they do or ask for administrator rights. That list catches mistakes, not a determined attacker, so read a script before you allow it.

## Drawing

**Over any window.** "Circle everywhere it says gold", "underline Friday in blue", "point an arrow at the export button", "draw this policy as a flow chart on the screen". The drawing lies on a sheet of glass in front of the window: the mouse goes through it, nothing on the page changes, and it shows in recordings and screen shares.

- Words are found by the text recognition built into Windows, on this PC, in about 0.1 s and without a model. It works in any app, also on pictures and videos. New matches get their circle as they scroll in, and ones that are gone lose it.
- Drawings follow while you scroll or move the window, and hide while something else is in front.
- The next drawing replaces the last one unless you say "also". Clear them with "clear the drawings", or point at Pip and click **Clear drawing**.

**Answers with a picture.** "Show me a chart of these numbers", "compare the two plans", "explain how this works". Bars, a line, a table, steps or a diagram appear in Pip's bar and stay until you are done with them. The model reads the numbers off your screen, so check them when it matters.

**How long they stay.** Drawings, diagrams and answers have no time limit. They go when you say "move it away", "clear that" or "I'm done with that", when you go on to another task, or when you click beside them. Turning up the music, scrolling or asking about them leaves them where they are. A click on another screen does too.

**Research.** "Research how lyrics affect students and compile it with a diagram." Dive searches from several sides, reads the pages itself in the background, and makes one report: the answer, a diagram, a chart when a source has the numbers, findings with their sources beside them, and what is still open. It takes about 40 to 70 seconds and you can use Dive meanwhile. The report opens in your browser if you have not gone on to something else. It also stays behind **Open the report** in Pip's bar and in the list of tasks, and is a file of its own in `data/research`. Say "stop the research" to end it. Links the search never found are taken out, but a model wrote the text, so check a source before you rely on a number.

Research uses Claude's web search when Claude Code is installed, and else the one of your ChatGPT plan. With only an OpenRouter key it uses OpenRouter's search, which costs up to $0.007 per search on top of the model. The question leaves your PC. Nothing from your screen does.

**On a whiteboard.** With [Excalidraw](https://excalidraw.com) or [tldraw](https://www.tldraw.com) in front, drawings arrive as real shapes that you can edit. Dive places them through the clipboard, puts back what was on it, and keeps its own content out of the clipboard history.

- In Excalidraw it can also change what is there: "center it and put it slightly above", "make the Done box red", "remove the arrow". It reads the board, removes it and pastes the changed one, so undo takes two or three steps.
- tldraw does not hand its shapes over in a form Dive reads. It can add drawings there, and changes others with clicks and drags. The first time, the browser asks whether tldraw may read the clipboard: click Allow.
- In other drawing programs Dive draws strokes with the mouse.
- The free Nemotron model cannot draw; the backup model does that.

## Reflexes

A model needs about a second for each answer, which is too slow for a moving game. So the model writes one small function, and Dive runs it here for every new picture of the window, up to 120 times a second, without asking the model again. When it ends, the model sees how it went, and can improve it up to three times.

- A reflex can look at colors in the window it was written for, press arrows, letters, digits, space and shift, and click inside that window. It has no access to files, the network or other programs, cannot press Enter, and does not click controls named send, buy, delete and the like. It does not run in terminals and chat apps.
- Say "stop", press Esc, click, or move the mouse a good distance to end it. It also ends when another window comes to the front, and after 5 minutes at most.
- The snake helper has played the real Google Snake: six games out of six reached 10, in 15 to 24 seconds. A goal of 20 is not certain.
- It sees colors and places, not meaning. Snake, runners, falling things, reaction tests and similar games work. Do not expect it to play 3D games.
- The free Nemotron model cannot write them; the backup model does that.

## Background mode

"In the background, compare the three offers in Downloads and write a recommendation." Dive starts a separate Claude, Opus 5.6 unless you change **Background model**, and is free again at once. That one thinks longer. It reads files and web pages, runs checked PowerShell and works in windows through their controls. It never uses your mouse, keyboard or focus. Up to three jobs run at the same time and the rest wait.

- "Switch to background mode" sends every task there until you say "normal mode".
- "How is the background job going?", "tell the background job to skip March", "stop the background job". Point at Pip, or open the panel, to see each step.
- Results go to a folder of their own in Documents, or where you said. A new document, table or picture where you asked for it needs no yes. Changing a file, buying, installing, and any script Dive cannot prove harmless do.
- What the task itself asks for needs no yes either: "complete the quiz" covers its answers and Submit, and "delete the old attempts" covers the button Delete old attempts, but not Delete course.
- What is left to ask waits until all the rest is done, and then comes one question after another. Neither a question nor a result appears while a game, film or presentation fills your screen.
- A job may run for hours as long as it does something. If it only thinks for three minutes, or shows no sign of life for four, Dive ends it and says so.
- It needs Claude Code and uses your plan.

## When something has happened

"When the export is done, close the window." "Tell me when Mira answers." "In ten minutes, open my mail." Dive watches that one window every few seconds, or the clock, and then does it. What was there before you asked does not count as an answer. "Stop waiting" or "don't close it any more" calls it off. At most five at a time, for up to three hours, and only while Dive runs.

## A colleague, not a remote control

Plain orders are done without a word. When you talk something over, Dive says what it would do next and why, or asks for the one fact that is missing. Go somewhere else and it follows. What you turned down does not come back.

## Memory

Dive keeps a page about you: who you are, how you like things done, and what you worked on lately. At most 900 characters of it go along when a conversation starts, so "carry on with what we did yesterday" works. "Remember that I like short mails", "forget about the Harbor project", "forget everything you know about me", "what do you know about me?" Settings, **Memory**, shows each line, forgets it, or switches memory off. Passwords, codes, addresses, health and money are left out by rules that can miss one. It lies in `data/memory.json` on this PC. A small model of the provider you chose writes it.

## Who was that for?

While a task runs and for a few seconds after one, you do not have to say the name. If words without the name could be for Dive but are not clearly so, Dive asks a model one question: Dive or someone else? That takes 0.3 to 0.6 s, runs beside the normal work, and nothing happens on the screen until the answer is yes. The question holds the words, the last things you told Dive, the title of the window in front, names of controls and whether a call is on.

On 128 made-up remarks it was right on 127 with GPT-6 Luna, 126 with Claude Haiku and 125 with GLM. When it gets one wrong, say the name.
