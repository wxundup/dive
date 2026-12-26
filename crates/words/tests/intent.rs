//! tests/test_intent.py
use dive_words::intent::{self, FIX, State, decide, instructs, interrupts, silence_needed, step_end, unfinished};

fn check(cases: &[(&str, &str)], state: State) {
    for (text, want) in cases {
        assert_eq!(decide(text, state).0, *want, "{text:?} {state:?}");
    }
}
fn all<'a>(texts: &[&'a str], want: &'a str) -> Vec<(&'a str, &'a str)> {
    texts.iter().map(|t| (*t, want)).collect()
}

#[test]
fn the_name_is_needed_when_idle() {
    for (text, kind, rest) in [("Hey Dive, open Notepad.", "command", "open Notepad"), ("Dive, scroll down", "command", "scroll down"), ("Hey Dave, open Notepad", "command", "open Notepad"), ("Sorry about that. Hey Dive, next tab", "command", "next tab"),
        ("Hey Dive, right.", "wake", ""),
        ("Hey Dive, okay so", "wake", ""),
        ("Hey Dive, right click on it", "command", "right click on it"),
    ] {
        assert_eq!(decide(text, State::default()), (kind, rest.to_string()), "{text:?}");
    }
    check(&[("Hey Dive.", "wake"), ("Open Notepad", "ignore"), ("I was talking to Dave about the drive yesterday", "ignore"), ("Dave open the door", "ignore"), ("We should dive into it", "ignore"), ("", "ignore")], State::default());
}

#[test]
fn a_running_task_can_be_corrected_without_the_name() {
    check(&[("No, use the other browser", "command"), ("Actually, make it Lisbon", "command"), ("And then save it", "command"), ("I meant the second one", "command"), ("Stop", "stop"), ("Never mind.", "stop"), ("Stop, wait", "stop"), ("Stop the timer app", "command"), ("the weather in Paris was lovely", "ignore")], State { running: true, ..State::default() });
    assert_eq!(decide("No, use the other browser", State { running: true, ..State::default() }).1, "No, use the other browser");
}

#[test]
fn the_window_after_a_task() {
    let window = State { window: true, ..State::default() };
    check(&[("No, the other one", "command"), ("Close it", "command"), ("blue looks nice", "command"), ("blue", "ignore"), ("P-O-K-E-8002.", "command"), ("19.95", "command"), ("haha okay nice", "ignore")], window); // a remark of several words may be for Dive: the judge finds out
    check(&[("The blue one", "command")], State { question: true, ..window });
}

#[test]
fn talk_after_a_task_is_not_a_command() {
    let window = State { window: true, ..State::default() };
    check(&all(&["And", "Oh, nice", "oh my god", "hmm", "that's great, thanks"], "ignore"), window);
    check(&all(&["It just did that", "Okay, it's a shame", "he is really doing it"], "command"), window); // only a candidate
    check(&all(&["now do that on the other site", "again", "a bit lower", "same for the next one", "and then save it", "do it once more"], "command"), window);
}

#[test]
fn a_loose_end_is_not_a_command_yet() {
    for t in ["two signs for the twentieth, P O J", "Two signs for the 20th. P O Juniper H", "the code is A F", "put it down as K E B"] { assert!(unfinished(t), "{t}") }
    for t in ["Hey Dive, heads up", "head up", "hey dive, quick question", "one more thing", "guess what", "just one last thing"] { assert!(unfinished(t), "{t}") }
    for t in ["the last one", "other one", "look it up", "that thing there", "clear column C", "go with plan B", "the PO is JU-8001", "order number 4471", "open the PO", "the postcode is AF3 9QT", "put it on the TV"] { assert!(!unfinished(t), "{t}") }
    for t in ["split up the pair in box one, they're not getting on", "leave the gate, she's not coming in", "take out the ones we're not working on", "in box one but not getting on"] { assert!(!unfinished(t), "{t}") }
    for t in ["And", "And then", "I have", "Open the", "go to", "So I", "okay", "type in", "Hey Dive, put", "can you open a new thread and see", "open the chat and click on", "can you tell Paula", "say in the group chat", "tell my sister that", "ask him", "we were looking at", "put the notes I wrote in"] {
        assert!(unfinished(t), "{t}");
    }
    for t in ["turn it on", "zoom in", "scroll down", "undo", "open Notepad", "turn that on", "the blue one", "close it", "tell me more", "tell Ana I am late", "say that in the chat", "tell him hello", "ping Omar", "let me see", "reopen that document we were brainstorming in", "go back to the game I was working on", "open the file I told you about"] {
        assert!(!unfinished(t), "{t}");
    }
}

#[test]
fn what_to_write_often_comes_after_a_breath() {
    for t in ["Hey Dive, send one mail to Lena, Marco and Dana, our clients.", "send Priya a message", "write a note", "email Sam.", "could you text my brother", "drop a quick message to the design team"] { assert!(silence_needed(t, Some(0.98)) > 1.2 && !unfinished(t), "{t}") }
    for t in ["send a mail to Lena saying we are late.", "text Mira I'm running late.", "email Sam about the invoice.", "send the message.", "send it.", "reply to Lena and say yes.", "message Priya that I'm late.", "ping Omar.", "send me a note."] { assert!(silence_needed(t, Some(0.98)) < 1.0, "{t}") }
}

#[test]
fn a_new_thing_without_a_word_about_it_goes_on() {
    // what is to be done with it is still to come
    for t in ["and the other one.", "and the blue one", "oh, and for the last two", "and then my other one,"] { assert_eq!(silence_needed(t, Some(0.98)), 1.2, "{t}") }
    for t in ["delete the other one.", "and open the other one.", "the other one.", "and that's the one."] { assert!(silence_needed(t, Some(0.98)) < 1.0, "{t}") }
    for t in ["hey dive, add someone", "set a timer", "book a meeting", "can you create a new event"] { assert_eq!(silence_needed(t, Some(0.95)), 1.2, "{t}") }
    for t in ["add someone to the CRM", "set a timer for ten minutes", "open a new tab", "draw a circle", "make it a bit bigger", "add a row at the top"] { assert!(silence_needed(t, Some(0.95)) < 1.0, "{t}") }
}
#[test]
fn a_long_number_comes_in_groups() {
    for t in ["Hey Dive, Rafael's office number changed. It's one six.", "It's 01632", "it's 01632 960", "oh seven seven double oh", "her number is 77009 0061", "the code is four one"] { assert!(silence_needed(t, Some(0.98)) > 1.2, "{t}") }
    for t in ["It's 01632 960441.", "oh one six three two nine six oh four four one.", "set it to 25.", "order number 4471.", "make it one fifty.", "the second one.", "open chapter two.", "a budget of 24000."] { assert!(silence_needed(t, Some(0.98)) < 1.0, "{t}") }
}

#[test]
fn allowing_and_refusing_in_their_own_words() {
    let asking = State { asking: true, running: true, ..State::default() };
    check(&all(&["Allow it", "Yes, go ahead", "Yeah, go for it.", "Yep, that's fine, send it", "sure, why not", "approve", "I accept", "okay do it", "looks good to me", "you can delete them", "Run the script.", "that works", "please do", "hey Dive, go ahead"], "yes"), asking);
    check(&all(&["No", "Nah.", "Nah, don't send that", "Cancel", "deny it", "reject that", "Don't you dare", "absolutely not", "not now", "no, no, no", "please don't", "never mind", "leave it", "stop"], "no"), asking);
    check(&[("Yes", "weak"), ("yeah", "weak"), ("mhm", "weak"), ("Hold on, let me read it", "later")], asking);
}

#[test]
fn anything_with_more_in_it_is_no_plain_answer() {
    check(&all(&["No, make it Saturday", "yes but change the title first", "No, send it to Maya instead", "yeah no", "no go ahead", "who is that for", "don't send it to Mira, send it to Dana", "yeah I told him yesterday", "I said yes to her last week", "okay so what's for dinner"], "reply"),
        State { asking: true, running: true, ..State::default() });
}

#[test]
fn no_to_a_closing_question() {
    check(&[("No", "no"), ("nah", "no"), ("no thanks", "no"), ("no, the other one", "command")], State { window: true, question: true, ..State::default() });
}

#[test]
fn someone_else_by_name() {
    check(&[("Hey Josh, open your Discord real quick", "ignore"), ("yo Dana send me that file", "ignore")], State { window: true, ..State::default() });
}

#[test]
fn modes() {
    check(&[("Open Notepad", "command"), ("Play some jazz", "command"), ("I love this song", "ignore")], State { mode: "open", ..State::default() });
    check(&[("Open Notepad", "ignore")], State { mode: "key", ..State::default() });
    check(&[("Open Notepad", "command"), ("what time is it", "command")], State { mode: "key", forced: true, ..State::default() });
}

#[test]
fn unfinished_sentences_get_longer() {
    assert!(silence_needed("Open Notepad and", None) > silence_needed("Open Notepad", None));
    for t in ["Hey Dive", "No", "Hey Dive, actually", "I mean"] {
        assert!(silence_needed(t, None) > 1.0, "{t}");
    }
    assert!(silence_needed("No, the other one", None) < 1.0);
}

fn end(text: &str, pause: usize) -> String {
    let w: Vec<&str> = text.split_whitespace().collect();
    w[..step_end(&w, 0, pause)].join(" ")
}

#[test]
fn a_step_is_finished_when_the_next_one_begins() {
    assert_eq!(end("put Anna Smith in the name field, then turn on", 0), "put Anna Smith in the name field,");
    assert_eq!(end("open notepad and then write a list", 0), "open notepad");
    assert_eq!(end("set the size to large put Lisbon in", 5), "set the size to large");
}

#[test]
fn what_is_not_ready_waits() {
    for t in ["put Anna Smith in the name field", "open notepad and", "open notepad and then write", "if it is raining, open the weather", "don't save it, open notepad now", "I have three things for you, open notepad", "write Lisbon in the city field, no wait, make it Oslo"] {
        assert_eq!(end(t, 0), "", "{t}");
    }
}

#[test]
fn a_ban_interrupts_only_if_it_touches_the_task() {
    assert!(!interrupts("but don't save it", "put Anna in the name field"));
    assert!(interrupts("but don't save it", "write a list and save it"));
    assert!(interrupts("no, the other one", "open the file"));
    assert!(instructs("and then turn on the lights"));
    assert!(!instructs("I'm filling in this form"));
}

#[test]
fn only_corrections_interrupt() {
    for t in ["no, the other one", "but don't save it", "actually make it blue", "wait"] {
        assert!(FIX.is_match(t), "{t}");
    }
    for t in ["and then save it", "open notepad", "turn it off"] {
        assert!(!FIX.is_match(t), "{t}");
    }
}

#[test]
fn also_called_skydive() {
    assert_eq!(decide("Skydive Open File Explorer", State::default()), ("command", "Open File Explorer".to_string()));
    assert_eq!(decide("Hey sky dive, open Notepad", State::default()), ("command", "open Notepad".to_string()));
    check(&[("Hey Skydive, what's on my screen", "command"), ("Skydive is really good at that", "ignore"), ("we should go and skydive this summer", "ignore"), ("skydiving looks fun", "ignore")], State::default());
    assert!(!intent::fits("skydiving looks fun"));
}

/// While a conversation is open, the reason often comes before the instruction, and a correction begins with a sigh. Who it is for is decided after this.
#[test]
fn goes_on_after_a_task() {
    let open = |t: &str| decide(t, State { mode: "wake", window: true, ..State::default() }).0;
    for t in ["Ah no wait, I'm at mum's Sunday. Tell Samira Saturday instead", "Hmm, no, make it C. change what you wrote", "Oh and give the launch date one a thumbs up", "And put down that I had a call with them about it today", "also the second one please"] {
        assert_eq!(open(t), "command", "{t}");
    }
    for t in ["haha yeah", "hmm", "okay cool", "wow"] {
        assert_eq!(open(t), "ignore", "{t}");
    }
}

#[test]
fn what_is_only_loading_is_no_long_work() {
    use dive_words::intent::{comes_up, waits_for, works_on};
    for t in ["the editor has finished loading and its start screen is showing", "Cut Studio has finished loading the importers", "the loading placeholders are gone", "the window is open"] { assert!(comes_up(t) && !works_on(t), "{t}") }
    for t in ["the export has finished", "the download is done", "Mira replies", "the build finished and its window opens"] { assert!(!comes_up(t) && works_on(t), "{t}") }
    for t in ["close it when the export is done", "tell me once it is up", "keep an eye on the price", "wait until it has loaded"] { assert!(waits_for(t), "{t}") }
    for t in ["very nice, create a new project", "send the queued message now", "open the file"] { assert!(!waits_for(t), "{t}") }
}
