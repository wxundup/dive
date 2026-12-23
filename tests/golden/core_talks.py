"""The talks core.py plays, see there. A text is said out loud, |1.2 in it is a silence, a number is a wait in seconds, and a tuple is something else that happens.
Everything here is invented."""

WRITTEN = []


def T(name, *steps, **what):
    WRITTEN.append({"name": name, "steps": list(steps), **what})


def do(*steps, end="Done", each=.413):
    """What the agent does with a command: its steps, each some seconds after the one before, and what it says at the end."""
    return [["do", each, s, "click"] for s in steps] + [["end", end]]


DIVE, OTHER = "dive", "other"
FORM = ["Address book", [["edit", "Name", ""], ["edit", "Home city", ""], ["edit", "Work city", ""], ["button", "Save", ""], ["button", "Delete entry", ""], ["button", "Close", ""]]]
CHAT = ["Mira - Discord", [["item", "Mira", ""], ["item", "Dana", ""], ["item", "build-log", ""], ["edit", "Message Mira", ""], ["button", "Start voice call", ""]]]
FILES = ["Reports - File Explorer", [["item", "report-draft.docx", ""], ["item", "report-final.docx", ""], ["item", "budget.xlsx", ""], ["button", "New folder", ""], ["button", "Delete", ""]]]
LONG = [["do", .8, "Click Name", "click"], ["do", .9, "Type Sam Okoro", "type"], ["do", 1.1, "Click Home city", "click"], ["do", .9, "Type Oslo", "type"], ["end", "Done"]]
THREE = "hey dive put Sam Okoro in the name and Oslo in the home city and Bergen in the work city"
RISKY = [["do", .4, "Click Message Mira", "click"], ["ask", "send “I am late” to Mira", ""], ["do", .3, "Press enter", "key"], ["end", "Done"]]
SCRIPT = [["ask", "run a script that empties the folder", "Remove-Item C:\\old\\*"], ["do", .5, "Run it", "run"], ["end", "All gone."]]

# --- one command -------------------------------------------------------------------
T("one command", "hey dive open the calculator")
T("one command that needs a model", "hey dive find the cheapest train to the coast on saturday")
T("the name alone, then the command", "hey dive", 1.5, "open the build log")
T("the name alone and nothing after it", "hey dive", 11)
T("the name after the request", "open the second report please", 1.1, "dive")
T("the name too long after the request", "open the second report please", 3.5, "dive")
T("said without the name", "open the calculator", rest=6)
T("talk about nothing", "yeah I think we are leaving at six", 2, "no because the train is always late", rest=5)
T("a remark is ignored by the agent", "hey dive well that was quick", plans=[["quick", [["do", .4, "Look", "look"], ["ignored"]]]])
T("a command with a short pause in it", "hey dive open notepad |0.5 and write hello there")
T("a command with a long pause in it", "hey dive open notepad and write |1.0 hello there")
T("a very long pause after a loose end", "hey dive open the |2.0 calculator")
T("a loose end alone", "hey dive open the", 6)
T("a loose end long enough to do", "hey dive close the window and", 6)
T("a loose end then more", "hey dive write hello there on a new page", 2.2, "and then", 1.2, "write goodbye below it", judge=[["write goodbye", DIVE], ["and then", DIVE]])
T("three steps in one breath", "hey dive open notepad and write good morning and then open the calculator and press seven", plan=LONG)
T("many steps while the first ones run", THREE, plan=LONG, front=FORM)
T("steps with the agent looking only at the end", THREE, plan=do("Click Name", "Type it"), front=FORM, deaf=True)
T("a question", "hey dive what day is it today", plans=[["what day", do("Look", end="It is Wednesday.")]])
T("a long answer", "hey dive tell me about the report", plans=[["about the report", do("Read it", end="The report says that orders went up in spring, that the courier was late twice, and that nobody has counted the boxes in the cellar yet. It ends with a plan for the summer that still needs numbers from the shop.")]])
T("an error", "hey dive open the thing", plans=[["the thing", [["do", .3, "Look", "look"], ["fail", "there is no window like that"]]]])
T("an error without words", "hey dive open the thing", plans=[["the thing", [["fail", ""]]]])
T("quick words that need no model", "hey dive scroll down", 1, "hey dive louder", 1, "hey dive new tab")
T("a tab about something", "hey dive close the tab |0.4 about cats")
T("said by a voice that is not done", "hey dive scroll down", done=.2)
T("heard twice, the second differs", "hey dive open the chat with king fissure", other={"hey dive open the chat with king fissure": "Hey Dive, open the chat with king fisher"}, front=CHAT)
T("dictated words stay", "hey dive write oh wow never mind the gap is a good title", front=["Untitled - Notepad", [["edit", "Text editor", "focused"]]])
T("a very long sentence", "hey dive write the meeting is on thursday at nine in the small room next to the stairs and everybody should bring the numbers from last month and a pen because the projector is broken and we have to draw it all by hand on the wall")

# --- taking it back ----------------------------------------------------------------
T("never mind in the same breath", "hey dive open the calculator never mind")
T("never mind after a pause", "hey dive open the calculator |0.6 actually never mind")
T("dropped, then something else without the name", "hey dive open the calculator no wait never mind", 1.5, "open notepad", judge=[["open notepad", DIVE]])
T("one step taken back", "hey dive open notepad and write hello no wait write goodbye")
T("another day", "hey dive write the meeting is on monday sorry I mean tuesday")
T("never mind while the first steps run", THREE + " actually forget all of it never mind", plan=LONG, front=FORM)
T("taken back once it is done", "hey dive open the calculator", 2, "never mind", judge=[["never mind", DIVE]])
T("taken back before it was judged", "hey dive open the calculator", 2, "open notepad |1.0 never mind", judge=[["open notepad", DIVE], ["never mind", DIVE]], judge_takes=1.3)
T("a false start", "hey dive go to our uh wait open a new tab and search for snakes")
T("half a sentence taken back", "hey dive set the home city to Rome and the work city to |0.7 no wait to Milan", front=FORM)

# --- while something runs --------------------------------------------------------------
T("a correction while it runs", THREE, .5, "no make the work city Rome", plan=LONG, front=FORM, judge=[["rome", DIVE]])
T("a correction with a pause", THREE, .5, "wait |0.5 the name should be Sam Okonkwo", plan=LONG, front=FORM, judge=[["okonkwo", DIVE]])
T("an addition while it runs", THREE, .5, "and turn on the newsletter", plan=LONG, front=FORM, judge=[["newsletter", DIVE]])
T("an addition for a model that thinks", "hey dive open my notes", .3, "and then rewrite them as a report", plan=LONG, judge=[["rewrite", DIVE]])
T("someone else speaks while it runs", THREE, .5, "hang on mom I'll be down in five minutes", plan=LONG, front=FORM, judge=[["mom", OTHER]])
T("no answer from the judge while it runs", THREE, .5, "wait what did he actually say that to her", plan=LONG, front=FORM)
T("stop while it runs", THREE, .3, "stop", plan=LONG, front=FORM)
T("stop with the name while it runs", THREE, .3, "hey dive stop", plan=LONG, front=FORM)
T("stop, then what instead", THREE, .3, "stop", 1.2, "just put Oslo in the home city", plan=LONG, front=FORM, judge=[["just put", DIVE]])
T("escape while it runs", THREE, .4, ("tap", "escape", .06), plan=LONG, front=FORM)
T("escape while nothing runs", "hey dive open the calculator", 3, ("tap", "escape", .06))
T("escape in the middle of a sentence", "hey dive open notepad and write hello and then |0.2 open the calculator", ("tap", "escape", .06), 1, "and press seven", plan=LONG)
T("typed while it runs", THREE, .5, ("run", "and save it"), plan=LONG, front=FORM)
T("typed correction while it runs", THREE, .5, ("run", "no, make it Rome"), plan=LONG, front=FORM)
T("said at the very end", "hey dive open the calculator", "press seven", deaf=True, plan=do("Open it", each=1.31), judge=[["press seven", DIVE]])
T("the button for stop", "hey dive find a train", 1, ("stop",), plan=LONG)
T("stop when nothing runs", ("stop",), 1)
T("two commands one after the other", "hey dive open the calculator", 2.4, "press seven", 2.4, "press nine", judge=[["press", DIVE]])
T("straight on, without a pause to speak of", "hey dive open notepad", .2, "then write hello", plan=do("Open notepad", each=.3))
T("then, after it is done", "hey dive open notepad", .9, "then open the calculator", plan=do("Open it", each=.1))

# --- for Dive or for somebody else ---------------------------------------------------------
T("a friend after a command", "hey dive open the calculator", 2, "dude check this out it opened it by itself", judge=[["dude", OTHER]])
T("make sure, to a friend", "hey dive set the home city to Porto", 2, "make sure you bring your charger tomorrow", front=FORM, judge=[["charger", OTHER]])
T("open the door", "hey dive open the calculator", 2, "open the door it's my sister", judge=[["door", OTHER]])
T("a whole chat, then Dive again", "hey dive set the home city to Porto", 2, "yeah I think we're leaving at six", 1, "no because the train is always late", 1.3, "put your shoes by the door please", 1, "and set the work city to Braga", front=FORM,
  judge=[["leaving", OTHER], ["train", OTHER], ["shoes", OTHER], ["braga", DIVE]])
T("no answer from the judge after a task", "hey dive open the calculator", 2, "open the second one", 3, "maybe around seven")
T("a judge that is too slow", "hey dive open the calculator", 2, "open the second one", judge=[["second", OTHER]], judge_takes=2.3)
T("a thing on the screen by its name", "hey dive open the chat with mira", 2, "open the build log", front=CHAT)
T("a thing that is not on the screen", "hey dive open the chat with mira", 2, "open the garage", front=CHAT, judge=[["garage", OTHER]])
T("words shown once it is clear", "hey dive open the calculator", 2, "open the second report |0.5 and then the third one", judge=[["second report", DIVE]])
T("the decision model says no first", "hey dive open the calculator", 2, "open the window it is so hot in here", reads=[["hot in here", {"dive": .04, "level": ["quick", .9]}]], judge=[["hot", DIVE]], judge_takes=.9)
T("the decision model says yes and nobody else", "hey dive open the calculator", 2, "show me the second one", reads=[["second one", {"dive": .97, "level": ["quick", .9]}]], judge_takes=.4)
T("the decision model is unsure", "hey dive open the calculator", 2, "show me the second one", reads=[["second one", {"dive": .5}]], judge=[["second", DIVE]])
T("two sentences waiting for the judge", "hey dive open the calculator", 2, "open the second one", .1, "open the third one", judge=[["one", DIVE]], judge_takes=1.45)
T("on a call", "hey dive open the calculator", 2, "can you open the second one", call=True, judge=[["second", OTHER]])
T("after a long time", "hey dive open the calculator", 40, "open the second one", judge=[["second", DIVE]])
T("the name as an ordinary word", "computer science is hard", 2, "computer open the calculator", cfg={"wake": [{"say": "Computer", "heard": []}]}, judge=[["science", OTHER], ["calculator", DIVE]])
T("the ordinary word alone", "computer", 2, "open notepad", cfg={"wake": [{"say": "Computer", "heard": []}]}, judge=[["open notepad", DIVE]])
T("another name", "hey pip open the calculator", 2, "hey dive open notepad", cfg={"wake": [{"say": "Hey Pip", "heard": ["hey pep"]}]})
T("everything counts", "open the calculator", 2, "what a day", 2, "write hello", cfg={"mode": "open"}, judge=[["what a day", OTHER], ["write hello", DIVE], ["calculator", DIVE]])
T("the same breath, a phone call", "hey dive open the calculator yeah no I'm on my computer can you hear me now")
T("a comment that is an answer", "hey dive how many reports are there", 2.5, "the first one", plans=[["how many", do("Look", end="Two. Which one do you want?")]], judge=[["first one", DIVE]])

# --- questions, and yes or no ------------------------------------------------------------
ASKS = [["save", do("Click Save")], ["name", do("Click Name", "Type it", end="It is in. Want me to save it?")]]
T("yes to an offer", "hey dive put Dana in the name", 2, "yes please", plans=ASKS, front=FORM)
T("no to an offer", "hey dive put Dana in the name", 2, "no", plans=ASKS, front=FORM)
T("no thanks and more", "hey dive put Dana in the name", 2, "nah leave it like that", 3, "hey dive", plans=ASKS, front=FORM, judge=[["leave it", DIVE]])
T("yes too late", "hey dive put Dana in the name", 32, "yes please", plans=ASKS, front=FORM, judge=[["yes", OTHER]])
T("yes with more", "hey dive put Dana in the name", 2, "yes and open the calculator", plans=ASKS, front=FORM, judge=[["yes", DIVE]])
WROTE = [["do", .4, "Click Message Mira", "click", {"a": "click", "id": 3}], ["do", .5, "Type I am late", "type", {"a": "type", "text": "I am late"}], ["end", "Done"]]
FILLED = [["do", .4, "Type Dana", "type", {"a": "type", "text": "Dana"}], ["do", .5, "Type Turin", "type", {"a": "set", "id": 1, "v": "Turin"}], ["end", "Done"]]
T("a message is left to send", "hey dive write I am late to mira", 2, "yes", plans=[["write", WROTE]], front=CHAT, chat=True)
T("a message they want to send themselves", "hey dive write I am late to mira but do not send it", 2, "no", 1, "hey dive write I am late to mira", plans=[["write", WROTE]], front=CHAT, chat=True)
T("a message without an offer", "hey dive write I am late to mira", 2, "no", 1.5, "hey dive write I am very late to mira", plans=[["write", WROTE]], front=CHAT, chat=True)
T("a form is left to save", "hey dive put Dana in the name and Turin in the home city", 2, "yes do that", plan=FILLED, front=FORM, judge=[["do that", DIVE]])
T("a form they save themselves", "hey dive fill in Dana and Turin but don't save it", plan=FILLED, front=FORM)
T("an answer with a picture stays", "hey dive draw how rain forms", 20, ("dismiss",), 1, plans=[["rain", [["do", .6, "Draw it", "look"], ["card", "Water goes up and comes down.", {"title": "Rain", "text": "Up and down.", "view": {"kind": "flow"}}]]]])
T("a picture, then something else", "hey dive draw how rain forms", 3, "hey dive open the calculator", plans=[["rain", [["card", "Water goes up and comes down.", {"title": "", "text": "Up and down.", "view": None}]]]])
T("a click beside a picture", "hey dive draw how rain forms", 2, ("click", 40, 60), 1, ("click", 40, 60, 300, 90), 1, plans=[["rain", [["card", "Up and down.", {"title": "Rain", "text": "", "view": None}]]]])
T("marks on the screen", "hey dive show me where to click", 2, ("ink", False), 1, ("wipe",), plans=[["where to click", [["do", .4, "Look", "look"], ["mark"], ["end", "Here."]]]])

# --- asking before a risky step --------------------------------------------------------
T("allowed out loud", "hey dive tell mira I am late", 1.2, "yes", plan=RISKY, front=CHAT)
T("allowed in more words", "hey dive tell mira I am late", 1.2, "yeah go for it", plan=RISKY, front=CHAT)
T("refused", "hey dive tell mira I am late", 1.2, "no", plan=RISKY, front=CHAT)
T("refused in more words", "hey dive tell mira I am late", 1.2, "nah don't send that", plan=RISKY, front=CHAT)
T("allowed with the button", "hey dive tell mira I am late", 1.2, ("answer", True), plan=RISKY, front=CHAT)
T("refused with the button", "hey dive tell mira I am late", 1.2, ("answer", False), plan=RISKY, front=CHAT)
T("no answer", "hey dive tell mira I am late", 34, plan=RISKY, front=CHAT)
T("no answer to a script", "hey dive clean up the old folder", 125, plan=SCRIPT)
T("later", "hey dive tell mira I am late", 20, "hang on a second", 20, "okay yes send it", plan=RISKY, front=CHAT)
T("something else instead", "hey dive tell mira I am late", 1.2, "say ten minutes instead", plan=RISKY, front=CHAT, replies=[["ten minutes", "change"]])
T("yes but", "hey dive tell mira I am late", 1.2, "yes |0.5 but say ten minutes", plan=RISKY, front=CHAT, replies=[["ten minutes", "change"]])
T("a question back", "hey dive tell mira I am late", 1.2, "who gets that message", 2, "okay do it", plan=RISKY, front=CHAT, replies=[["who gets", "answer: Mira, in the chat that is open."], ["do it", "yes"]])
T("talk with somebody else", "hey dive tell mira I am late", 1.2, "I will be right there honey", 2, "yes", plan=RISKY, front=CHAT, replies=[["honey", "other"]])
T("an unusual yes", "hey dive tell mira I am late", 1.2, "that looks perfect to me", plan=RISKY, front=CHAT, replies=[["perfect", "yes: they like it"]])
T("an unusual no", "hey dive tell mira I am late", 1.2, "I would rather call her", plan=RISKY, front=CHAT, replies=[["rather call", "no"]])
T("nobody understands the answer", "hey dive tell mira I am late", 1.2, "the blue one is nicer", 5, "yes", plan=RISKY, front=CHAT)
T("nobody answers and it is an order", "hey dive tell mira I am late", 1.2, "write that I am early", plan=RISKY, front=CHAT, reply_takes=5)
T("a weak yes on a call", "hey dive tell mira I am late", 1.2, "yeah", 2, "allow it", plan=RISKY, front=CHAT, call=True)
T("typed yes", "hey dive tell mira I am late", 1.2, ("run", "yes go ahead"), plan=RISKY, front=CHAT)
T("typed change", "hey dive tell mira I am late", 1.2, ("run", "make it ten minutes"), plan=RISKY, front=CHAT)
T("a tap on the talk key allows", "hey dive tell mira I am late", 1.2, ("tap", "right ctrl", .12), plan=RISKY, front=CHAT)
T("holding the talk key is for talking", "hey dive tell mira I am late", 1.2, ("key", "right ctrl", True), .3, "no", ("key", "right ctrl", False), plan=RISKY, front=CHAT)
T("stop at a question", "hey dive tell mira I am late", 1.2, "stop", plan=RISKY, front=CHAT)
T("escape at a question", "hey dive tell mira I am late", 1.2, ("tap", "escape", .05), plan=RISKY, front=CHAT)
T("still talking when it asks", "hey dive tell mira I am late and then open the calculator and press seven and tell me what it says", 1, "yes", plan=RISKY, front=CHAT)
T("a question without ears", ("run", "tell mira I am late"), 1.2, ("answer", True), plan=RISKY, front=CHAT, ears=False)
T("a question with a muted microphone", ("listen", False), ("run", "tell mira I am late"), 1.5, ("answer", True), plan=RISKY, front=CHAT)

# --- the talk key ------------------------------------------------------------------------
KEY = {"cfg": {"mode": "key"}}
T("the talk key", ("key", "right ctrl", True), .2, "open the calculator", ("key", "right ctrl", False), **KEY)
T("the talk key and nothing said", ("key", "right ctrl", True), 1.7, ("heard", ""), ("key", "right ctrl", False), 3, **KEY)
T("the talk key by accident", ("key", "right ctrl", True), .3, ("heard", ""), ("key", "right ctrl", False), 3, **KEY)
T("the talk key while it runs", ("run", "find a train"), .8, ("key", "right ctrl", True), .2, "no make it a bus", ("key", "right ctrl", False), plan=LONG, **KEY)
T("the talk key and nothing said while it runs", ("run", "find a train"), .8, ("key", "right ctrl", True), .6, ("heard", ""), ("key", "right ctrl", False), plan=LONG, **KEY)
T("another talk key", ("key", "f8", True), .2, "open the calculator", ("key", "f8", False), cfg={"talk_key": "f8"})
T("a loose end with the talk key", ("key", "right ctrl", True), .2, "open the", ("key", "right ctrl", False), **KEY)
T("asked with the talk key mode", ("key", "right ctrl", True), .2, "tell mira I am late", ("key", "right ctrl", False), 1.2, "yes", plan=RISKY, front=CHAT, **KEY)

# --- how hard it is ------------------------------------------------------------------------
T("a hard one with the decision model", "hey dive compare these two offers and tell me which is better", reads=[["compare", {"dive": .99, "level": ["deep", .9]}]])
T("a hard one, not sure how hard", "hey dive compare these two offers and tell me which is better", reads=[["compare", {"dive": .99, "level": ["deep", .4]}]])
T("a hard one without it", "hey dive compare these two offers and tell me which is better")
T("a slow decision model", "hey dive compare these two offers and tell me which is better", reads=[["compare", {"dive": .99, "level": ["deep", .9]}]], reads_take=1.1)
T("talk, not an order", "hey dive I have to plan the team lunch and my head is empty", 2, "friday I guess", judge=[["friday", DIVE]], plans=[["lunch", do(end="Which day?")]])
T("one model for all", "hey dive compare these two offers and tell me which is better", cfg={"model": "sonnet"})
T("small steps, then hard ones", "hey dive open my notes and then compare them with the ones from last week and write a summary", plan=LONG, reads=[["compare", {"dive": .9, "level": ["careful", .9]}]])

# --- memory --------------------------------------------------------------------------------
T("remember that", "hey dive remember that I like short emails", 2, "hey dive what do you know about me", 2, "hey dive forget everything you know about me", 2, "hey dive what do you know about me")
T("remember nothing private", "hey dive remember that my pin is 4411")
T("forget one name", ("run", "remember that Ysolde is my editor"), 1, ("run", "forget about Ysolde"), 1, ("run", "forget about Marten"), 1)
T("forget about my something", ("run", "remember that my editor is Ysolde"), 1, ("run", "forget my editor"), 1, ("run", "forget the last one"), 1)
T("don't remember that", "hey dive write a page about whales", 2, "hey dive don't remember that")
T("memory is off", "hey dive remember that I like short emails", cfg={"memory": False})
T("memory from the interface", ("run", "remember that I like short emails"), 1, ("forget_fact", "Likes short emails"), 1, ("run", "remember that I write in Scrivener"), 1, ("forget_all",), 1)
OPEN = {"about": [], "habits": [], "maybe": [], "recent": [{"text": "Editing the spring newsletter", "at": 1797930000, "open": True}], "forgotten": [], "pending": [], "until": 1797940000, "seeded": True}
T("brings up what is open", "hey dive", 3, "yes", memory=OPEN)
T("brings up what is open, and they say no", "hey dive", 3, "no", 2, "hey dive", memory=OPEN)
T("it sums up when nothing goes on", "hey dive write a page about whales", 150)

# --- research -------------------------------------------------------------------------------
READS = [["look into", [["research", "heat pumps", "", False], ["end", "On it."]]], ["again", [["research", "solar panels", "", True], ["end", "On it."]]], ["and send", [["research", "heat pumps", "write it down", False], ["end", "On it."]]], ["nowhere", [["research", "nowhere", "", False], ["end", "On it."]]]]
T("research", "hey dive look into heat pumps", 8, plans=READS)
T("research with something after it", "hey dive read about heat pumps and send me a note", 9, plans=READS)
T("research while they do something else", "hey dive look into heat pumps", .5, "hey dive open the calculator", 6, plans=READS)
T("research stopped", "hey dive look into heat pumps", .6, "hey dive stop the research", 3, plans=READS)
T("research stopped with the button", "hey dive look into heat pumps", 1.6, ("stop_research",), 3, plans=READS)
T("research that finds nothing", "hey dive look nowhere", 8, plans=READS)
T("other research instead", "hey dive look into heat pumps", 1, "hey dive again but about solar panels", 8, plans=READS)
T("research with another window in front", "hey dive look into heat pumps", 1, ("now", "hwnd", 9), 8, plans=READS)

# --- in the background -----------------------------------------------------------------------
JOB = [["do", .7, "Read notes.txt", "read"], ["do", 1.2, "Write topics.md", "write"], ["end", .9, "done", "Sorted into four topics.", ["C:/made/topics.md"]]]
SLOW = [["do", .7, "Read notes.txt", "read"], ["do", 30, "Write topics.md", "write"]]
ASKING = [["do", .7, "Read notes.txt", "read"], ["ask", 1.1, "Delete two files", ""], ["end", .8, "done", "Cleaned up. Want me to go on with the photos?", []]]
T("a job", "hey dive sort my notes by topic in the background", 8, jobs=[JOB])
T("a job said in parts", "hey dive in the background find three printers |0.5 and compare what they cost", 5, jobs=[SLOW])
T("a job, and how it goes", "hey dive sort my notes by topic in the background", 2, "hey dive how is the background job going", 2, "hey dive tell the background task to skip the old ones", 2, "hey dive stop the background job", jobs=[SLOW])
T("a job that fails", "hey dive sort my notes by topic in the background", 5, jobs=[[["end", 1.3, "error", "Claude is not signed in", []]]])
T("a job without Claude", "hey dive sort my notes by topic in the background", claude=False)
T("background mode", "hey dive switch to background mode", 2, "hey dive sort my notes by topic", 2, "hey dive no only the ones from this year", 2, "hey dive louder", 1, "hey dive back to normal mode", 2, "hey dive sort my notes by topic", jobs=[SLOW])
T("the music in the background", "hey dive play some jazz in the background", 1, "hey dive make the background blue")
T("maybe for the background", "hey dive sort my notes while I make tea", 2, reads=[["while i make tea", {"dive": .99, "quiet": .9, "level": ["careful", .8]}]], jobs=[SLOW])
T("maybe not for the background", "hey dive open the calculator while I make tea", 2, reads=[["while i make tea", {"dive": .99, "quiet": .1, "level": ["quick", .8]}]])
T("a job asks, yes", "hey dive clean up my notes in the background", 3, "yes", 5, jobs=[ASKING])
T("a job asks, no", "hey dive clean up my notes in the background", 3, "no", 5, jobs=[ASKING])
T("a job asks, not like that", "hey dive clean up my notes in the background", 3, "put them in the archive instead", 5, jobs=[ASKING], replies=[["archive", "change"]])
T("a job asks, and they want something else first", "hey dive clean up my notes in the background", 3, "open the calculator", 5, "yes", 5, jobs=[ASKING], replies=[["calculator", "change"]])
T("a job asks while something runs", "hey dive clean up my notes in the background", .3, "hey dive find a train", 5, ("answer", True), 4, jobs=[ASKING], plan=LONG)
T("a job asks twice and then waits", "hey dive clean up my notes in the background", 70, ("open_job", "job1"), 1, ("answer", True), 4, jobs=[ASKING])
T("a job stopped while it asks", "hey dive clean up my notes in the background", 3, ("stop_job", "job1"), 3, jobs=[ASKING])
T("jobs, one after the other", ("background", "sort my notes by topic"), .4, ("background", "find three printers"), 9, jobs=[JOB, ASKING], cfg={"background_model": "auto"}, reads=[["sort my notes", {"level": ["deep", .9]}], ["printers", {"level": ["careful", .9]}]])
T("a job ends while they talk", "hey dive sort my notes by topic in the background", "hey dive open the calculator and then press seven and after that press nine", 5, jobs=[JOB])

# --- when this has happened -------------------------------------------------------------------
WHEN = [["close it", [["when", "the export is finished", "close the window", ], ["end", "I will."]]], ["let me know", [["when", "the export is finished", "tell me"], ["end", "I will."]]], ["answers", [["when", "Sam answers", "open the chat with Sam"], ["end", "I will."]]], ["ten seconds", [["when", "in ten seconds", "open the calculator"], ["end", "I will."]]],
        ["is closed", [["when", "the game is closed", "open the calculator"], ["end", "I will."]]]]
T("when the export is done", "hey dive when the export is done close it", 7, ("now", "screen", "Export finished"), 30, plans=WHEN, true="finished", screen="Exporting 40%")
T("when it is done, only tell", "hey dive let me know when the export is done", 7, ("now", "screen", "Export finished"), 30, plans=WHEN, true="finished", screen="Exporting 40%")
T("a condition with the decision model", "hey dive when the export is done close it", 7, ("now", "screen", "Export complete"), 15, plans=WHEN, screen="Exporting 40%", reads=[["export complete", {"true": .92}], ["exporting", {"true": .02}]])
T("a condition nobody can judge", "hey dive when the export is done close it", 50, plans=WHEN, true=None, screen="Export finished")
T("a condition called off", "hey dive when the export is done close it", 3, "hey dive stop waiting for that", 25, plans=WHEN, true="finished", screen="Export finished")
T("a condition called off with never mind", "hey dive when the export is done close it", 3, "hey dive never mind", 25, plans=WHEN, true="finished", screen="Exporting")
T("a condition called off with the button", "hey dive when the export is done close it", 3, ("stop_watch", 0), 25, plans=WHEN, true="finished", screen="Exporting")
T("somebody answers", "hey dive when Sam answers open his chat", 6, ("now", "screen", "Sam: hello, 3 days ago\nSam: on my way"), 30, plans=WHEN, true="on my way", screen="Sam: hello, 3 days ago")
T("the window is closed", "hey dive when the game is closed open the calculator", 6, ("now", "gone", True), 25, plans=WHEN, true="nothing", screen="Level 3")
T("the window of the export is closed", "hey dive when the export is done close it", 6, ("now", "gone", True), 25, plans=WHEN, true="nothing", screen="Exporting")
T("it comes true while they talk", "hey dive let me know when the export is done", 17, ("now", "screen", "Export finished"), 2.8, "hey dive write a long line about nothing at all for me", 9, plans=WHEN, true="finished", screen="Exporting 40%")

# --- the interface ------------------------------------------------------------------------------
T("settings", ("set", {"model": "opus", "fast": True, "background_model": "sonnet", "decider": "jev", "memory": False}), ("set", {"model": "gpt-2"}), ("set", {"fast": "yes"}), ("set", {"memory": 1}), ("set", {"mode": "key"}), ("set", {"mode": "never"}), ("set", {"talk_key": "f9", "microphone": "Desk mic"}), ("set", {"look": {"coat": "snow"}}),
  ("set", {"look": {"coat": "a colour with far too long a name"}}), ("set", {"nonsense": 1}), ("set", {"idle_mark": False}), ("listen", False), ("listen", True), ("set", {"model": "nemotron", "chatgpt_model": "gpt-9"}), ("set", {"wake": []}))
T("names", ("new_wake", "Hey Biscuit"), 1, "hey biscuit open the calculator", 2, ("new_wake", "hi"), ("new_wake", "Hey Biscuit"), ("drop_wake", "Hey Dive"), ("drop_wake", "Hey Biscuit"), 1)
T("teaching a name", ("new_wake", "Okay Zorblax"), 1, ("heard", "Okay sore blacks."), 1, ("heard", " "), 1, ("heard", "okay zor blax"), 1, ("heard", "Okay sore blacks"), 2, "okay sore blacks open notepad", other={"okay sore blacks open notepad": "Okay Zorblax, open notepad"})
T("teaching a name takes too long", ("new_wake", "Okay Zorblax"), 30)
T("teaching ended", ("new_wake", "Okay Zorblax"), 2, ("teach", "Nobody"), ("end_teaching",), ("end_teaching",), 1)
T("called something else by voice", "hey dive from now on your name is Moss", 3, "moss open the calculator", plans=[["your name", [["wake", "Moss", False], ["end", "Moss it is."]]]])
T("the microphone is gone", ("mic", "Error 5"), 2, ("mic", "Error 5"), ("mic", None), 9)
T("history", "hey dive open the calculator", 2, ("clear_history",), ("open_report", "x.html"), ("open_report", "../../config.json"), 1)
T("limits", "hey dive open the calculator", 2, "hey dive open notepad", plan=[["limits", [{"name": "5 hours", "used": .4}]], ["do", .2, "Open it", "open"], ["end", "Done"]])
T("worth hearing twice", ("worth", "open the calculator"), 1, ("heard", "open the calculator"), 1, ("worth", "hey drive open it"), 1, ("heard", "hey drive open it"), 1, ("worth", "what a lovely day"), ("names",))
T("history from last time", 1, "hey dive open the calculator", history=[{"at": -90000 - i, "command": f"open page {i}", "steps": [], "result": "Done", "status": "done", "secs": 1.2} for i in range(205)])
T("typed", ("run", "open the calculator"), 2, ("run", "Dive"), ("run", ""), ("run", "hey dive open notepad"), 2, ("run", "dive bars near me"), 2, ears=False)
SAID_FIRST = ["louder", "no, only the first page", "not that one", "actually make it blue", "open the calculator", "what time is it"]
KEEPS = ["remember that I like short emails", "remember this: my editor is Ysolde", "please remember to always save as pdf", "remember to never use emojis", "remember to buy milk", "remember when we did the budget", "remember me", "remember what I said about it", "and remember I work at a small bakery on weekdays", "Remember, I write in Scrivener",
         "what do you know about me", "okay so what do you remember about me?", "who am i", "what's in your memory", "what have you remembered", "what do you know about cats", "forget about Ysolde", "please forget Scrivener", "forget my editor", "forget it", "forget that", "forget the last one", "forget the Ysolde thing", "stop remembering my editor",
         "don't remember that", "do not write that down", "dont keep this one", "okay, don't note any of that", "don't remember my editor", "delete your memory", "remember that I like tea with milk", "forget everything", "forget everything about me", "remember that I like tea with milk", "clear everything you know about me", "erase your whole memory",
         "wipe all of it you remember", "forget what you learned about me", "forget all that you know", "remember that my password is heron", "remember that I take pills for my heart", "hey now remember that we meet on fridays at nine", "forget what you know about fridays", "forget everything you remember about my work", "don't forget the milk", "remember that\nI like\nlines"]
T("everything about memory", *[x for t in KEEPS for x in (("run", t), 1.31)], plan=[["do", .2, "Look", "look"], ["end", "Done"]])
BEHIND = ["in the background sort my notes", "sort my notes in the background", "as a background job, sort my notes", "in the background", "in background sort my notes please", "and then in the background find printers and compare them", "use background mode to sort my notes", "with background mode for the photos", "put this in the background while I read", "sort them in the background so I can go on",
          "play music in the background", "remove the background", "change the background to blue", "what is running in the background", "close the background apps", "the background is too bright", "background colour red", "how is the background of this picture", "quietly sort my notes by topic", "sort my notes without me", "do it while I eat lunch today", "by yourself",
          "how's the job going", "how is it going", "is the background job done yet", "what is the agent up to", "where are the jobs", "has the worker finished", "tell the job to hurry", "tell the background agent that I want tables", "add to the job: also the photos", "only the new ones for the background job", "make it shorter for the job", "ask the worker to stop at ten",
          "stop working on the background task", "please cancel all the background jobs", "stop the job", "forget the background thing", "background mode", "go into silent mode now", "please switch to quiet mode for now", "exit background mode", "turn off background mode", "quiet mode off", "back to normal mode", "go live mode please", "normal mode", "a quiet mode for reading", "silently", "work in background mode for the photos"]
T("everything about the background", *[x for t in BEHIND for x in (("run", t), 1.31)], plan=[["do", .2, "Look", "look"], ["end", "Done"]], jobs=[[["do", .5, "Read notes.txt", "read"]]])
T("the same in background mode", ("run", "background mode"), *[x for t in BEHIND[:34] + SAID_FIRST for x in (("run", t), 1.31)], plan=[["do", .2, "Look", "look"], ["end", "Done"]], jobs=[[["do", .5, "Read notes.txt", "read"]]])
SIZES = ["make me a budget for next month", "refactor this function and add tests", "open my notes and rewrite them", "write a reply to Mira", "why is this red", "open my email", "open the code editor", "scroll down a bit", "type hello there", "can you pause the music", "please now go to the next one", "show me how it works", "show the desktop", "I think this is fine", "what is this", "sort these files by year",
         "draft an email to the team about friday", "open every file in here", "search for the best headphones", "find the best headphones", "clean up my desktop", "if it rains, open the weather", "every monday", "summarise the report", "summarize it", "organize the photos", "help me with this form", "translate this page", "do that", "do it again", "send it to all of the people on this list and tell them that the plan has changed",
         "stop reading", "stop the research", "never mind the report", "cancel", "stop", "yes", "no", "it", "louder please", "then the next one", "bigger"]
T("everything about sizes", *[x for t in SIZES for x in (("run", t), 1.31)], plan=[["do", .2, "Look", "look"], ["end", "Done"]])
T("the same while something is read", *[x for t in SIZES[-14:] for x in (("run", "look into heat pumps"), 1.2, ("run", t), 1.31)], plans=[["look into", [["research", "heat pumps", "", False], ["end", "On it."]]]], plan=[["do", .2, "Look", "look"], ["end", "Done"]])
T("odd letters", ("run", "write “naïve café” – 5 € 😀 日本"), 2)


# --- talks by chance ---------------------------------------------------------------------------
SAID = {
    DIVE: ["open the calculator", "open notepad", "press seven", "write hello there", "and then write goodbye below it", "make it a bit bigger", "scroll down", "go back", "set the home city to Lisbon", "no the other one", "actually make it Lisbon", "and the work city to Braga", "search for red pandas", "open the build log",
           "close the window", "then open the first result", "do that again", "now the second one", "find the cheapest train to the coast", "compare these two and tell me which is better", "louder", "copy that", "what does the display say", "send it", "also save it", "undo that", "call it summer plans",
           "wait not that one", "I meant the second report", "move it to the left", "switch to spotify and play the focus mix", "delete the last line", "put Dana in the name and Turin in the home city", "take a screenshot and paste it into the chat with mira"],
    OTHER: ["yeah I think so", "open the door it's my sister", "what time are you coming over", "oh my god that is so funny", "no I didn't touch your charger", "can you pass me the salt", "wait what did she say", "thanks honey", "I'm just testing something", "hold on mom", "turn your music down please", "maybe around seven",
            "stop it that tickles", "close the fridge", "go on then", "look at this", "tell him I said hi", "and it was raining", "so anyway"],
}
BITS = ["never mind", "stop", "yes", "no", "yes please", "no thanks", "hey dive", "wait", "cancel that", "okay", "forget it", "that's it", "dive", "hang on", "do it", "and", "open the", "not now", "go ahead"]
ENDS = ["Done", "Done", "Done", "It is ten past four.", "Both are in. Want me to save it?", "I found three. Which one do you mean?"]


def by_chance(r):
    n = 0
    while True:
        n += 1
        plan = lambda: [["do", round(r.uniform(.15, 1.3), 3), r.choice(["Click Save", "Open it", "Type it", "Scroll", "Look"]), r.choice(["click", "open", "type", "look", "say", "wait"])] for _ in range(r.randint(1, 5))]
        risky = lambda: plan() + [["ask", r.choice(["send “hello” to Mira", "delete the file", "press Buy now"]), r.choice(["", "", "del x"])]] + plan()[:2]
        plans = [[word, (risky() if r.random() < .3 else plan()) + [["end", r.choice(ENDS)] if r.random() < .9 else r.choice([["ignored"], ["fail", "it did not open"]])]] for word in ("open", "write", "set", "press", "search", "the", "it")]
        r.shuffle(plans)
        steps, judges = [], []
        for _ in range(r.randint(2, 6)):
            x = r.random()
            if x < .62:
                who = DIVE if r.random() < .72 else OTHER
                say = r.choice(SAID[who])
                if r.random() < .35:
                    say += r.choice([" ", " |0.4 ", " |0.7 ", " |1.1 "]) + r.choice([r.choice(SAID[who]), "and " + r.choice(SAID[DIVE]), r.choice(BITS), "no wait " + r.choice(SAID[DIVE])])
                if r.random() < (.5 if steps else .85):
                    say = "hey dive " + say
                elif r.random() < .85:
                    judges.append([say.split(" |")[0], who])
                steps.append(say)
            elif x < .84:
                steps.append(r.choice(BITS))
            elif x < .88:
                steps.append(["answer", r.random() < .6])
            elif x < .91:
                steps.append(["tap", r.choice(["escape", "right ctrl"]), .117])
            elif x < .94:
                steps += [["key", "right ctrl", True], .231, r.choice(SAID[DIVE] + BITS), ["key", "right ctrl", False]]
            elif x < .97:
                steps.append(["run", r.choice(SAID[DIVE] + BITS)])
            else:
                steps.append([r.choice(["stop", "dismiss", "wipe"])])
            steps.append(round(r.choice([r.uniform(.1, 1), r.uniform(.5, 3), r.uniform(2, 6), r.uniform(8, 28)]), 3))
        talk = {"name": f"by chance {n}", "steps": steps, "plans": plans, "judge": judges, "front": r.choice([FORM, CHAT, FILES]), "deaf": r.random() < .25, "judge_takes": round(r.choice([.31, .35, .62, 1.27, 1.9]) + r.uniform(0, .05), 3)}
        if r.random() < .15:
            talk["judge_else"] = r.choice([DIVE, OTHER])
        if r.random() < .3:
            talk["reads"] = [[s, {"dive": .95 if who == DIVE else .05, "level": [r.choice(["quick", "careful", "deep"]), r.choice([.4, .9])], "quiet": .1}] for who in SAID for s in SAID[who] if r.random() < .7]
        if r.random() < .5:
            talk["replies"] = [[s, r.choice(["change", "yes", "no", "other", "answer: It is for Mira."])] for s in SAID[DIVE] + SAID[OTHER]]
        if r.random() < .15:
            talk["cfg"] = {"mode": r.choice(["open", "key"])}
        if r.random() < .1:
            talk["call"] = True
        yield talk
