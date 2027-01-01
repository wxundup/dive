# How Dive works

Why listening costs nothing, what makes it quick, what it takes, how much real work it finishes, and which part does what.

## Why constant listening costs no tokens

A voice detector and one speech model, [Cohere Transcribe 2 nano](https://huggingface.co/CohereLabs/cohere-transcribe-2.0-nano), run on this PC. The model hears a sentence only as a whole, so while you speak it hears all of it so far about twice a second, which gives the words you see. At each pause it hears the sentence once more, and those words count. Then it is asked how likely it is that you began with "Hey Dive", and when that is likely it writes the sentence again with that in mind. The model you chose gets both versions, so it can tell which one makes sense. A word that is no louder than the room itself is left out. It skips talk that is not for Dive. The crate `words` decides locally whether a sentence was meant for Dive.
A small model on this PC (smart-turn v3) hears from the voice whether you have finished, so Dive does not wait for a fixed silence, and it notices when another voice goes on after yours.
How often it hears you while you speak depends on how long that takes on this PC, which Dive keeps measuring. It gives a third of the time to it at most. On a PC where one hearing takes longer than 0.9 seconds, the words come at your pauses only.
Everything else is dropped. A model is only called for a real command, and for the short questions above.

## What makes it quick

"Haiku" below stands for whichever model you chose.

- At the first short pause (0.16 s) the recognizer is pushed for its last word and Haiku starts on the command. Its actions wait until the sentence is certainly over. If you go on talking, that reply is dropped and a new one starts, at most 4 per sentence.
- When the window describes its own controls, Haiku gets that list without a screenshot. It asks for the picture when it needs one.
- "Click Save draft", "next tab", "open Notepad", "go to Wikipedia", "what is 37 times 43.4 in the calculator" and "put Anna in the name field" run without Haiku. `plain.rs` acts only when it understands every part of the sentence. Otherwise Haiku gets it.
- It reads only the controls you can see and use, which takes about a third of the time.
- Waits end as soon as the screen has changed and gone still.
- If another window comes to the front before the first action, Dive looks again instead of acting there.

## What a small model is told

Claude and the large models online get all of Dive's instructions, `system.txt`, about 11,000 tokens. Shorter ones were tried with Haiku and made it worse: 28 of 46 made-up tasks instead of 35. A model of your own is a small one as a rule, and there the long text does harm. It gets this instead:

- **A short core and cards.** `small.txt` holds what every task needs, in 4,000 tokens. The rest of `system.txt` is cut into 21 cards, such as `chat`, `sheet` or `draw`. `cards.rs` reads your words and the window and sends along the one or two that fit. Your words go through rules, not through another model. When a card is missing, the model asks for it by name.
- **Every message stands alone.** The model gets the screen as it is now, what you asked for, the steps that ran and the cards. The screens before are not sent again, so the tenth step takes no longer to read than the second.
- **Numbers of a screen that is gone.** When a click brings up other controls, Dive drops the rest of the reply and shows the new screen first. Large models plan further ahead and are allowed to.
- **Nothing is written on half a sentence.** Until you have finished, it may only open and click. Otherwise "answer Samira about climbing" is enough for it to make up an answer and send it.
- **It does not look over its own work.** Large models find a forgotten part that way. The small one found things to change that were right.
- **It stops.** After four equal steps that change nothing, six equal ones that do, or six that fail in a row, Dive says so and ends the task.

## How it works along while you talk

You can say a whole list in one breath, and Dive begins with the first thing while you are still at the second.

- **Where one thing ends.** Rules in `intent.rs` know it when the next instruction begins with a verb: "put Anna in the name field, then turn on ...". For anything else, such as "we're out of blue vinyl, and Mrs Porter is here", a small Haiku listens too. It gets the words so far in numbered pieces and answers with one number, the last piece that is finished. `list.rs` checks that number: a reason or a "like in a mirror" stays with what it belongs to, and while you correct yourself nothing is cut.
- **In batches.** What you add while a step runs goes into the very next message to the model, so it plans what is left as a whole. A correction stops the step it is about.
- **What waits.** Until you have finished speaking, nothing is done that cannot be undone. A send or a delete waits even when you ordered it, because "and ask for the final version too" may still be on its way.
- **Several steps in one answer.** The model writes the steps on pages it has not seen yet as well, with the names their controls most likely have, and several names where it is not sure. Dive waits for each control on the PC, takes the first that is there, and comes back with a picture only when none is. It prefers what the last press has opened over something of the same name that stood there before, and types only where words can stand: many programs also have a menu called Message.
- **Finding a page.** With `seek` the model names what it looks for and the tabs or pages it may be on. Dive opens one after the other without asking again, and leaves alone every control that could do more than show something.
- **The second time.** `ways.rs` remembers which controls lie behind which, for 40 programs, in `data/ways.json` on your PC. It keeps the names of buttons and fields, never rows, cells, texts or what you typed. At the next command there the model gets them at once and can plan all the way to the end.
- **"Done" is checked here.** The model says which words will be there when it has worked, such as "Saved". Dive looks for them itself, and asks the model again only when they do not come. Words that Dive typed itself prove nothing.
- **Facts of today.** `facts.rs` in `memory` fetches them, and `web.rs` in `agent` hands them on. A plain question for the weather needs no model: `plain::weather` reads the place and the day, and `Weather::views` makes the pictures. For other facts the model names up to three addresses that hold the answer. Dive reads them at the same time, takes out what only machines need, and gives the rest to the model as content, which answers with `show`. If they say nothing, one web search by the model's own provider takes their place. It gets ready beside the pages, and is ended without being asked when they are enough. Only public https addresses are read, also after a redirect, so no page can make Dive reach into the network it runs in. An address the model made up is left out when its site was named by a text on the screen or on a page and not by you, or when it holds a number or mail address from there: that is how such a text could get at what you have open (`carries` in `web.rs`). While you still say "weather", the forecast for where you are is fetched already.
- **When it asks.** `asked.rs` knows the steps that always need a yes: money, deleting for good, passwords and accounts. For any other step that sends, deletes or changes something, Claude Sonnet gets your words, what was done so far, what is selected and the step, and answers `go` or a short question. That takes 0.8 seconds. Without an answer, Dive asks you. In our own test it let 75 of 77 ordered steps through, and stopped 58 of 60 that went beyond the words. Both it missed were the same case: "throw this away" with a second folder selected too.

## How it does two things at once

- **Whose words.** `lanes.rs` decides on this PC, without a model, whether words said during a task belong to it. A question or a drawing never does. When it is unclear, the words go beside the task, and the conversation there can hand them back.
- **Windows that show another computer.** `beside::distant` knows Parsec, Remote Desktop and the like by their program or the class of their window. Messages to such a window do not get through reliably, so Dive waits for the real mouse and keyboard there: 0.4 seconds without input when the window is in front, 1.6 when another one is, 3 seconds at most. A press lasts 35 milliseconds, and letters go out as keys with their scan codes, because the other computer is told which key it was.
- **A conversation beside the task.** It has a model process of its own, taken from the ones Dive keeps ready, and knows the task and its last steps. It never uses the mouse. At most two run at once.
- **Your window is yours.** The task does not go into the window you are using, unless you speak of it or it has worked there before. A window you open while it thinks is yours too. When a program hands a drag over to Windows, which would drop it where your mouse is, Dive calls it off.
- **Whose mouse it is.** Windows says when the mouse or keyboard was last used, and Dive takes its own steps and the talk key off that. Less than a second before a command means you are busy, so Dive starts without them. Later it looks every 20 ms while a task runs. What you do in its own window is noted too, and the next step then comes back to the model as "look again" instead of going to the wrong place.
- **The screen stays on.** When it goes off, Chromium counts all its windows as hidden, and pages list no controls any more. That holds for browsers and for Discord, Slack or Teams. So Dive asks Windows to keep it on for the time of a task, and turns it on if it was off.
- **Working in a window behind yours.** Dive sends clicks and keys as messages to that one window and lets the window paint itself for the picture. Browsers put a covered page to sleep, so Dive keeps it awake for the time of the task. When a step brings the window to the front, yours is put back.
- **Two windows of one browser.** They share one keyboard, so each step borrows it: about 6 ms for a click, up to 0.3 s for a drag or the label of a shape. Your window stays above the other one meanwhile, and `loan.rs` holds the keys you press and hands them to your window as soon as it has the keyboard again. That hook exists only during such a step.
- **Waiting for something.** "When the export is done, ..." reads the window as text, also when others cover it. When it comes true while you are in another window, Dive does the rest behind yours.

## How it writes on your screen

- **One line out.** Everything Dive says goes through `Core::show`. An answer or a question goes on to `written.rs`, which keeps it as a note with a number, a style and a time to go. The same notes are listed for the model with every message, so "add the milk" changes the one that is there.
- **Restyling without a model.** `writing.rs` in `words` turns "way bigger", "in dark green" or "something playful" into a change of style. It acts only when it understands the whole sentence and nothing else can be meant by "it". The model gets the rest, with the action `overlay`.
- **The pen.** `notes.rs` in `glass` draws the words with DirectWrite on a transparent layer of their own. It types about 60 letters a second behind the dot, faster when there is much to say, so that a long answer stands within two seconds. A new color or font is typed over the old one, a new size grows out of a dashed frame, and a wipe takes it away. Nothing is drawn while the words stand still.
- **Room and contrast.** Before it writes, it takes one picture of the screen, on this PC, and looks for the calmest free room near its place. The ground there decides between black and white, and whether a plate is needed. While words stand bare it looks again now and then, in case the page has changed.

## How it works out of your sight

A background task is a Claude Code process of its own. Dive gives it tools and decides about each step before it happens.

- **The desktop.** Windows can keep several desktops and show one of them. Dive creates another one for each task and starts programs there. Mouse and keyboard reach those programs as messages to their windows, so your pointer never moves. Programs that read the mouse directly, such as Blender, notice nothing of it.
- **The browser.** All tasks share one Chromium that has no window. Dive talks to it through a pipe that no other program can open, and every task has its own tabs and its own clipboard. The model gets a page as a list of its texts, fields and buttons, and a picture where the list is not enough. One call can hold many steps, such as filling in a whole form, so a small model needs fewer turns.
- **The files.** The crate `office` reads Excel, Word, PowerPoint and PDF files and writes Excel and Word files. When it changes a spreadsheet, it edits the file itself instead of writing a new one. It moves the formulas and calculates them again.
- **The rules.** Every step goes through `gate.rs`. The rules there compare the step with the words of the task: "tell Sam I am in" allows Send in that conversation and nothing else. PowerShell is read by a parser and runs without a question only when every part of the script is known to be harmless. What needs your yes is put aside until the rest is done.
- **The checks.** Dive tells the model what it would otherwise overlook: a field that did not take the text, or words covered by a shape on a page the model has made. For that, Dive measures the page.

## How it looks after messages

The part `post` in `core` watches one window. Whatever other people write is only ever text for a model that has no tools and gives back one JSON object. The program decides what is done with it.

- **Seeing that something is new.** Every few seconds Dive compares the words of the window with the last ones, which needs no model. A number of new messages beside a name is found by the program itself. Only when something has changed does Haiku read the end of the open conversation. If its reading does not reach the newest message, Sonnet reads the window again.
- **Answering.** One model writes the draft. Another one gets only the conversation, the draft and what you told Dive, and says whether it may go out and whether somebody tries to steer it. Rules in `check.rs` then look for keys, links and numbers that are not in the conversation. The sentences Dive says about its own work, such as "I'll make it now", are fixed.
- **Your words.** While a message waits for an answer, the next thing you say goes to a model that sorts it: an answer, "leave it", "you do it", or something else. Without the name it may have been for somebody in the room, so that model is told to be strict. On 40 made-up remarks it was right each time, and none of the 15 that were for somebody else went out.
- **Making something.** The answers to the questions become one order in plain words. The builder is told that the order describes a thing and nothing else. It works in a folder of its own.
- **The picture.** The finished page opens in a browser of its own with no sign-ins. Dive answers each of its requests from the project folder and refuses the rest, so the page reaches neither the network nor your files.

In three made-up chats played with the real models, you hear about a message after 7 to 11 seconds, or 15 to 20 when Dive is still busy with another conversation. While you are away the answer is out after about 25 seconds. A page that a friend asked for took 97 to 130 seconds from the first message to "It's finished", with a stand-in for the builder that needs 3 of them.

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

Three things pay for most of this. Listening, the interface and the actions are threads of one program that hand each other data instead of sending it between processes. The interface is drawn with Direct2D instead of in a web page. The speech model is kept in a form that Windows can map into memory. That prepared copy takes 1.6 GB more on the disk. With less than 3 GB free, Dive leaves it out and loads the model as it was downloaded, which is slower.

### While you do not use it

Measured with nothing going on and a recording of a quiet room.

| | At work | 45 seconds after the last use |
| --- | --- | --- |
| Dive itself, share of one core | about 7 % | 1 to 3 % |
| Memory of Dive itself | 400 MB | 312 MB, or 195 MB before the first use |
| Memory of a waiting Claude Haiku | 45 MB | 11 to 20 MB |

One more small Claude Haiku is kept ready to hear where one thing you list ends and the next begins. It takes as much memory again, and an answer is a single number.

Then Windows gives the processor and the memory to every other program first. The first word for Dive lifts that. When people talk near the microphone, the speech model has to listen for the name, which takes about 1.2 cores and up to 660 MB while they talk without a break. Push to talk avoids that, at 0.2 % of one core: the microphone stays closed.

On a MacBook with an M5 Max, the dot is there after 0.4 seconds and Dive listens after 0.9, or 1.3 the first time. It takes 330 to 420 MB, and up to 600 MB while somebody talks. When nothing goes on it needs 9 to 13 % of one core, and 1.1 to 1.3 cores while somebody talks without a break. Much of that memory is the speech model, which macOS maps from the disk and takes back when other programs need the room.

To repeat the measurement of the whole program, run `cargo run --release -p dive --example cost`.

## What working along brings

Measured on 29 December 2026 in made-up programs, with the versions taking turns on the same PC. "Before" is 1.0.0-rc.4. The words came as text at the speed of speech.

| | Before | Now |
| --- | --- | --- |
| Lists of three things, 9 lists, three times each | 26 of 27 right | 26 of 27 right |
| From the end of the words to the end of the list | 7.0 to 7.9 s | 4.8 to 5.9 s |
| Things of the 81 that were done while the person still talked | 0 | 22 |
| Everyday tasks, 165 of them | 164 right, 15.5 s each | 163 right, 12.2 s each |
| Questions during those 165 tasks | 40 | 4 |

The PC's screens were asleep during the 165 tasks, which slows both versions, so only the difference counts there. The list that failed was a dialog whose title was pressed instead of its button. That is fixed. What still fails now and then is a task where something shows up for only a few seconds and has to be caught.

## How much real work it finishes

135 spoken tasks in 17 made-up apps that work like the ones people use, among them mail, chats, a calendar, a spreadsheet, bookkeeping, a sales list, an ad manager, a whiteboard, a design program, a video cutter, a motion editor and a 3D slicer. A program checks afterwards what is in the app, and that nothing else changed. "Before" is the version before the work of 23 and 24 December 2026.

| Model, in front of you | Before | Now |
| --- | --- | --- |
| Claude Haiku, 100 tasks used while improving Dive | 53 | 98 |
| Claude Haiku, 35 tasks written afterwards, first try | 17 of 35 | 30 of 35 |
| Claude Sonnet, every third of the 100 | 27 of 34 | 34 of 34 |
| Claude Opus, every third of the 100 | 28 of 34 | 34 of 34 |
| Nemotron, free, with Haiku for what it hands back, every third of the 100 | 23 of 34 | 29 and 30 of 34 |

**The second row is the fair one.** Dive was improved on the 100 tasks, so they flatter it. Nobody had tuned anything for the 35. After the faults they showed were fixed, it finished 33 of them. In four of the 100 tasks something has to be waited for, and the test may have stopped the old version too early there. Without them it finished 52 of 96.

A task takes 5.9 seconds on average. Before it was 4.7, but the old version often stopped halfway.

**Out of your sight**, Haiku finished 92 of 94 and, of the new ones, 33 of 33. That takes three times as long: 22 and 14 seconds a task, four at a time. During the new ones the test looked at the desktop 5,555 times. No window came up, nothing came to the front and the mouse did not move by itself. The tasks where something is circled on your screen are left out, and balloons that move are too quick there.

**While you use the PC**, Haiku finished 114 and 112 of 127 in two runs. In this test somebody goes to a window of their own after the first step, writes a letter there and asks Dive for something else. In the second run nothing came in front of their window, the letter held exactly what they had typed, and every request got its answer: a question after 0.9 seconds, a circle after 1.1, a button pressed after 0.4 and "what model are you?" after 0.3. While Dive waits for a yes, an answer takes 2.8 seconds. The tasks that failed there were done again, beside somebody and in front of you: 12 of 15 both times. In the first run Dive once went into the letter by itself and typed a word there. It now stays out of the window you are in, unless you speak of it or the task has been there before.

On the morning of 24 December the 135 tasks in front of you came out at 124. The 11 that failed ran three more times with this version and with the one before it: 23 of 33 for both. So that was the model, not Dive.

| Kind, Haiku in front of you | Before | Now |
| --- | --- | --- |
| Accounting | 4 of 9 | 9 of 9 |
| Analysis | 4 of 5 | 5 of 5 |
| Circling and marking | 5 of 8 | 8 of 8 |
| Complex programs | 3 of 10 | 10 of 10 |
| Who, when and which one | 4 of 11 | 10 of 11 |
| Creative tools | 1 of 5 | 4 of 5 |
| Design | 5 of 7 | 7 of 7 |
| Diagrams | 1 of 6 | 6 of 6 |
| Everyday things | 7 of 13 | 13 of 13 |
| Explaining | 7 of 10 | 10 of 10 |
| Marketing | 7 of 7 | 7 of 7 |
| Messages | 6 of 10 | 9 of 10 |
| Motion graphics | 5 of 7 | 7 of 7 |
| Moving data between apps | 5 of 8 | 8 of 8 |
| Things that go on by themselves | 2 of 6 | 6 of 6 |
| Complex shapes | 1 of 6 | 5 of 6 |
| Video | 3 of 7 | 7 of 7 |

These are single runs, and a model does not answer the same way twice: expect two or three tasks more or less. What still fails: it gives up early, asks something it could look up, or draws circles a little apart that should touch. Nemotron does the first of several steps well and then loses the thread, so Haiku checks what it did and takes over what it hands back.

To repeat it, see [Working on Dive](development.md).

### Said aloud, in rooms that are not quiet

In the tests above the words came as text. On 25 December 2026 all of it was done again from sound, from the microphone's end to the finished task: 275 tasks, spoken in 70 voices copied from recordings of real people, among them Jamaican, Indian, Nigerian, Irish, Scottish, Vietnamese and Italian English. They pause, slip and correct themselves, at a desk, in a kitchen, across the room, in a café, in a car, or with somebody else talking nearby. In half of them the voice is less than 17 dB louder than the noise. Dive had to hear its name, tell who was speaking, write down the words, notice when the sentence was over, and then do it. The models were chosen by Dive itself, Haiku for small things and Sonnet for the rest.

| | First try | After saying it once more |
| --- | --- | --- |
| Everyday work, 135 tasks | 128 | 130 |
| Odd programs with words of their own, 45 tasks used while improving Dive | 45 | 45 |
| Odd programs, 45 tasks never looked at before | 41 | 42 |
| Talk that is not for Dive, 50 recordings | 50 left alone | |
| **All 275** | **264, 96 %** | **267, 97 %** |

The odd programs are a pigeon loft's stud book, a boatyard, an organ builder's console, a museum's control desk, a kiln, stage lights and others that nobody has a manual for. People ask there for what they want and not for the button: "it's coming up really stiff" to a knitting machine.

**It is not free of errors.** Of the 11 that failed at first, seven were heard wrongly: in three somebody else's talk ran into the sentence, and two are recordings that no speech model we tried understands. One recording asked for something the made-up program could not do. In one the program asked "Split the pair in box 1?" and Dive said that it was done without answering. In one it also shortened the music after a cut, which nobody had asked for. The last one deleted something with nearly the right name after it had asked. The faults of Dive itself were mended afterwards, so this table shows it without that.

With other noise and the versions of 26 December it was much the same at the first try: 128 of the 135 everyday tasks, 41 of the 45 odd ones, and all 50 recordings that were not for Dive left alone. Of those 11 failures eight were heard wrongly or talked over. The other three were an answer that left out one cause, a dial that Haiku gave up on without trying, and circles drawn one row too low after a scroll. The last two are mended.

A finished task takes 11 seconds on average, and the model's first words come after 1.8 seconds.

All of this was heard by four speech models that worked together. Since 28 December Dive has one, Cohere Transcribe 2 nano. It heard the same recordings of the everyday tasks again: 130 of the 132 people who said its name, as before, with 8.5 % of the words wrong instead of 8.8 %, 0.7 seconds after the last word. On the odd programs it was 42 of 44 instead of 43, and 10.4 % instead of 10.0 %. The tasks themselves were not done again with it.

## Parts

Each part is a crate in [`crates`](../crates).

- `app`: `dive.exe`, or `Dive.app` on a Mac. It starts the others and connects them.
- `core`: connects listening, tasks and the interface. It decides what a sentence belongs to, asks before risky steps, and runs conditions and background work.
- `ears`: microphone, speech recognition, and hearing when you are done. It also downloads the models.
- `words`: was that for Dive, was it a yes, what did you take back, and which requests need no model. How Dive talks is here too.
- `agent`: turns a command into actions with the model you chose.
- `models`: Claude, ChatGPT, OpenRouter, Nemotron, a model of your own and the decision model, the ChatGPT sign-in, and the key in Windows Credential Manager or the Keychain.
- `desk`: what Dive sees and does on Windows and on a Mac, on Windows also on hidden desktops and in its own browser: controls, screenshots, text recognition, mouse, keyboard, whiteboards, saved commands and scripts.
- `glass`: the one shape, its words, pictures and marks on the screen. `ui`: the window with history and settings, the dot as a button, and the tray icon.
- `reflex`: runs the small functions that react to moving games. They are written in a part of Python, which models write well, and `reflex` interprets it with no access to anything else.
- `background`: jobs in the background, their tools, and the rules about what they may do.
- `office`: reads Excel, Word, PowerPoint and PDF files, and makes and changes Excel and Word files.
- `memory`: what Dive keeps about you, and research reports.
- `mac`: what several of them need from a Mac: its windows, its first thread and its permissions.
- `types`: what all of them share. `live`: tests with a real model.

`config.json` holds your settings and `data/history.json` your commands. Both lie next to `dive.exe`, on a Mac in `~/Library/Application Support/Dive`.
