//! Held out: what mend() and takes_back() make of sentences the builder has not seen. Every one is invented. As tests/test_repair.py:
//! fails when more than a tenth is wrong, or any dictated text lost a word.
use dive_words::repair;

const OFF: &[&str] = &[
    "Open the calculator, actually never mind.",
    "open the calculator actually never mind",
    "Send Mira a message saying I'm running late. Scratch that.",
    "um open notepad and uh no forget it",
    "Delete the old budget file... wait, no, don't do that.",
    "Can you turn the volume up? Never mind.",
    "search for train times to Bergen oh forget it never mind",
    "Put Oslo in the home city. Actually, don't bother.",
    "start a new page and write a shopping list hmm no scratch that whole thing",
    "Scroll down to the bottom, no wait, leave it.",
    "Open the chat with Dana and, you know what, forget I said anything.",
    "close all the tabs. No. Don't. Forget I asked.",
    "can you email the report to Sam um actually no don't",
    "Play the focus mix. Actually, cancel that.",
    "rename the team picture to beach day nah never mind that",
    "Make a new folder called Taxes, on second thought, don't.",
    "go to wikipedia and look up glaciers you know what never mind all of that",
    "Set a timer for ten minutes. I changed my mind, don't.",
];
const BARE: &[&str] = &[
    "Actually, never mind.",
    "actually never mind",
    "Scratch that.",
    "scratch that",
    "Forget what I said.",
    "Wait, no, don't do that.",
    "wait no dont do that",
    "um never mind",
    "No, forget it.",
    "Oh, never mind that.",
    "Forget that last thing.",
    "Disregard that.",
    "Ignore what I just said.",
    "Hmm, on second thought, don't.",
    "No no no, scratch that.",
    "I take that back.",
    "Never mind, never mind.",
];
const LAST: &[(&str, &[&str], &[&str])] = &[
    ("Open notepad and write the list, then close the browser. Actually, don't close the browser.", &["open notepad", "write the list"], &["close the browser"]),
    ("open discord and start a voice call no scratch the call part", &["open discord"], &["voice call"]),
    ("Fill in Sam as the name, Oslo as the city, and tick the newsletter. Wait, not the newsletter.", &["sam", "oslo"], &["tick the newsletter"]),
    ("put milk on the list and eggs um and bread actually forget the bread", &["milk", "eggs"], &["bread"]),
    ("Open the budget. Then delete the draft report. Scratch that last bit.", &["open the budget"], &["delete"]),
    ("go to wikipedia and then and then search for otters uh never mind the searching", &["go to wikipedia"], &["otters"]),
    ("Turn the volume down and pause the music. Oh, never mind the music.", &["turn the volume down"], &["pause"]),
    ("Set the home city to Porto and the work city to Braga, actually leave the work city alone.", &["porto"], &["braga"]),
    ("open a new tab and close the old one, no, keep the old one", &["open a new tab"], &["close the old one"]),
    ("Write see you tomorrow in the chat and send it. Actually, don't send it.", &["see you tomorrow"], &["and send it"]),
    ("Open the calculator, work out nine times seven, and copy it into notepad. Forget the notepad part.", &["calculator", "nine times seven"], &["copy it"]),
    ("search for red pandas and open the first one hmm scratch the second half", &["red pandas"], &["first one"]),
];
const NEW: &[(&str, &[&str], &[&str])] = &[
    ("Open the calculator, no, actually open notepad instead.", &["open notepad"], &["calculator"]),
    ("open the calculator no wait open spotify", &["open spotify"], &["calculator"]),
    ("Search for red pandas. Scratch that, search for snow leopards.", &["search for snow leopards"], &["red pandas"]),
    ("go to wikipedia um actually never mind just open the files", &["open the files"], &["wikipedia"]),
    ("Delete the draft report. Wait, no. Rename it to old draft.", &["rename", "old draft"], &["delete"]),
    ("Play some jazz, I mean, pause everything.", &["pause everything"], &["jazz"]),
    ("Call Mira. Never mind, text Mira that I'll be late.", &["text mira"], &["call mira"]),
    ("scroll up sorry scroll down", &["scroll down"], &["scroll up"]),
    ("Start a new page and write a poem... on second thought, just open the recipes file.", &["open the recipes file"], &["poem"]),
    ("turn the brightness up or rather turn the night light on", &["night light on"], &["brightness"]),
    ("Zoom in. No, no, I meant zoom out.", &["zoom out"], &["zoom in"]),
    ("Close this window, you know what, forget that, minimise it.", &["minimise it"], &["close this window"]),
];
const FIX: &[(&str, &[&str], &[&str], &[&str])] = &[
    ("Set the meeting for Monday, no, Tuesday.", &["tuesday"], &["monday"], &["meeting"]),
    ("set an alarm for seven thirty sorry eight thirty", &["eight thirty"], &["seven thirty"], &["alarm"]),
    ("Put Lisbon in the home city, I mean Porto.", &["porto"], &["lisbon"], &["home city"]),
    ("open the report draft no the final one", &["final"], &["draft"], &["open"]),
    ("Send it to Dana, wait, to Mira.", &["mira"], &["dana"], &["send"]),
    ("Make the font size twelve. Actually, make that fourteen.", &["fourteen"], &["twelve"], &["font"]),
    ("search for hotels in um in Bergen no Trondheim", &["trondheim"], &["bergen"], &["hotels"]),
    ("Rename the folder to Invoices, or rather Receipts.", &["receipts"], &["invoices"], &["folder"]),
    ("type the total is forty sorry fifty dollars on a new page", &["fifty"], &["forty"], &["the total is", "new page"]),
    ("Add three copies to the basket. No, make it five.", &["five"], &["three"], &["basket"]),
    ("Turn it up by ten, I meant twenty.", &["twenty"], &["ten"], &["turn it up"]),
    ("message kingfisher that dinner is at six scratch that at seven", &["seven"], &["six"], &["kingfisher", "dinner"]),
];
const DICTATED: &[&str] = &[
    "Write never mind the gap on a new page.",
    "type actually never mind I'll do it myself and send it to Dana",
    "Send Mira a message saying scratch that, we're meeting at the library.",
    "Write an email that says please forget what I said yesterday.",
    "type wait no don't do that in the chat",
    "In the notes, write: cancel the order if it is late.",
    "Reply to Sam with no, wait for me at the door.",
    "start a new page and write I changed my mind about the blue paint",
    "Write down the sentence open the window, actually never mind.",
    "text Dana saying stop, I mean it, the cake is mine",
    "Add a sticky note that reads scratch that itch.",
    "type the words forget it forget it forget it",
    "Write a caption that says no, actually, we did not plan this.",
    "dictate this: we could go Friday, or rather, we could stay home",
    "Put don't bother knocking in the status message.",
    "Tell the group chat never mind, I found my keys.",
];
const ORDINARY: &[&str] = &[
    "Play the song Never Mind the Weather.",
    "search for the film Forget What I Said",
    "Look up the lyrics to Scratch That Summer.",
    "open the folder called scratch",
    "Cancel my order.",
    "cancel the three o'clock meeting in my calendar",
    "Search for wait times at the airport.",
    "Is there a way to say no politely? Look it up.",
    "open the No Entry sign picture",
    "Stop the music at ten o'clock.",
    "What does actually mean in French?",
    "Delete the file named actually final.",
    "No rush, but open my mail when you can.",
    "Show me how to undo a commit.",
    "Scroll until you see the words never mind.",
    "set a reminder to wait for the plumber",
    "Which one is it, the draft or the final, I can't remember.",
    "um open open the the calculator please",
    "Mute the call, I'll be back in a second.",
    "Forget this device in the Bluetooth settings.",
    "find a recipe with no eggs and no butter",
    "Find flights to Oslo, not Bergen.",
    "I actually need the budget sheet.",
];

fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let text = text.to_lowercase().replace('’', "'");
    for w in text.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '\'')) {
        let w = w.replace('\'', "");
        if !w.is_empty() && !["um", "uh", "er", "erm", "hmm"].contains(&w.as_str()) && out.last() != Some(&w) {
            out.push(w);
        }
    }
    out
}

fn has(text: &str, part: &str) -> bool {
    let (a, b) = (words(text), words(part));
    a.windows(b.len()).any(|w| w == b)
}

#[test]
fn held_out() {
    let (mut wrong, mut total, mut lost) = (vec![], 0, 0);
    let mut check = |kind: &str, text: &str, more: &[&[&str]]| {
        total += 1;
        let (m, back) = (repair::mend(text), repair::takes_back(text));
        let ok = back == (kind == "bare")
            && match kind {
                "off" | "bare" => m.how == "all" && m.text.trim().is_empty(),
                "dictated" | "ordinary" => m.how == "none" && words(&m.text) == words(text),
                "last" | "new" => m.how == "last" && more[0].iter().all(|p| has(&m.text, p)) && !more[1].iter().any(|p| has(&m.text, p)),
                _ => {
                    ["fix", "last"].contains(&m.how) && more[0].iter().chain(more[2]).all(|p| has(&m.text, p))
                        && if m.how == "fix" { !repair::note(&m).is_empty() } else { !more[1].iter().any(|p| has(&m.text, p)) }
                }
            };
        if !ok {
            lost += usize::from(kind == "dictated" && words(&m.text) != words(text));
            wrong.push(format!("{kind} {text:?}: how={} text={:?} takes_back={back}", m.how, m.text));
        }
    };
    OFF.iter().for_each(|t| check("off", t, &[]));
    BARE.iter().for_each(|t| check("bare", t, &[]));
    LAST.iter().for_each(|r| check("last", r.0, &[r.1, r.2]));
    NEW.iter().for_each(|r| check("new", r.0, &[r.1, r.2]));
    FIX.iter().for_each(|r| check("fix", r.0, &[r.1, r.2, r.3]));
    DICTATED.iter().for_each(|t| check("dictated", t, &[]));
    ORDINARY.iter().for_each(|t| check("ordinary", t, &[]));
    println!("{}/{total} right, dictated sentences that lost words: {lost}\n{}", total - wrong.len(), wrong.join("\n"));
    assert!(wrong.len() * 10 <= total && lost == 0);
}
