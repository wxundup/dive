//! Tables: what people say to work the PC, what it means, and what must not be taken for it.
use dive_words::access::*;

const LEFT: Way = (-1, 0);
const RIGHT: Way = (1, 0);
const UP: Way = (0, -1);
const DOWN: Way = (0, 1);

fn plain() -> Around {
    Around::default()
}
fn numbers(n: u32) -> Around {
    Around { numbers: n, ..plain() }
}
fn grid() -> Around {
    Around { grid: true, ..plain() }
}
fn typed(t: &str) -> Around {
    Around { typed: t.into(), dictating: true, ..plain() }
}
fn check(a: &Around, table: Vec<(&str, Do)>) {
    let mut bad = vec![];
    for (said, want) in table {
        for said in said.split(" / ") {
            let got = understand(said, a);
            if got.acts != [want.clone()] {
                bad.push(format!("{said:?}: {:?}, not {want:?}", got.acts));
            }
        }
    }
    assert!(bad.is_empty(), "{}\n{} wrong", bad.join("\n"), bad.len());
}
fn click(at: At) -> Do {
    Do::Click { at, button: "left", times: 1, with: None }
}
fn button(at: At, button: &'static str, times: u32) -> Do {
    Do::Click { at, button, times, with: None }
}
fn n(n: u32) -> At {
    At::Number(n)
}
fn named(s: &str) -> At {
    At::Named(s.into())
}
fn press(k: &str) -> Do {
    Do::Press(k.into(), 1)
}
fn edit(e: Edit) -> Do {
    Do::Edit(e)
}

#[test]
fn modes() {
    check(&plain(), vec![
        ("Hands free on. / hands-free on / turn on hands free / turn hands-free mode on / start hands free mode / handsfree mode on", Do::HandsFree(true)),
        ("Hands free off / turn off hands-free mode / stop hands free", Do::HandsFree(false)),
        ("Go to sleep. / stop listening / please go to sleep now / turn off the microphone", Do::Sleep),
        ("What can I say? / show commands / show me the commands / help", Do::Help),
        ("Open your settings / show me your menu / open Dive's settings / bring up your history", Do::Menu(true)),
        ("Close your settings. / hide your menu / close your window", Do::Menu(false)),
        ("start dictation / take dictation / Dictation. / begin dictation / dictation mode", Do::Dictate(true)),
        ("stop dictation / end dictation / stop dictating / dictation off", Do::Dictate(false)),
    ]);
    let asleep = Around { asleep: true, ..plain() };
    check(&asleep, vec![("Wake up. / wake up please / start listening", Do::Wake)]);
    for s in ["click", "scroll down", "twelve", "stop", "go to sleep", "wake up the kids"] {
        assert_eq!(understand(s, &asleep).acts, [], "{s}");
    }
}
#[test]
fn numbers_on_show() {
    check(&plain(), vec![
        ("Show numbers / show the numbers / numbers / show me the numbers / number everything / So numbers / show numb hers / shown numbers", Do::Numbers(Where::Window)),
        ("show numbers on the taskbar / number the taskbar / Show the numbers on the task bar.", Do::Numbers(Where::Taskbar)),
        ("show numbers on screen two / show numbers on screen 2", Do::Numbers(Where::Screen(2))),
        ("hide numbers / Hide the numbers. / high numbers / remove the numbers", Do::Hide),
    ]);
    check(&numbers(130), vec![
        ("12 / twelve. / number 12 / Twelve please / choose twelve / one two", Do::Pick(12)),
        ("ate", Do::Pick(8)), ("for / Four. / fore", Do::Pick(4)), ("to / Two. / too", Do::Pick(2)), ("won", Do::Pick(1)), ("tree", Do::Pick(3)), ("thirty two / 32. / 30 2 / thirty to", Do::Pick(32)), ("one hundred and five / 105 / a hundred five / one oh five", Do::Pick(105)),
        ("click 12 / Click twelve. / click on 12 / click number twelve / quick 12 / clique 12 / tap 12 / push 12 / lick twelve", click(n(12))), ("click for / click four / Click fore.", click(n(4))), ("click tree", click(n(3))),
        ("double click 12 / Double-click twelve / doubleclick 12", button(n(12), "left", 2)), ("right click 4 / Right click for / right-click four / write click four", button(n(4), "right", 1)), ("Triple click to / triple click two", button(n(2), "left", 3)), ("middle click three", button(n(3), "middle", 1)),
        ("control click 7", Do::Click { at: n(7), button: "left", times: 1, with: Some("ctrl") }), ("click 5 twice", button(n(5), "left", 2)),
        ("hover 12 / hover over twelve / move the mouse to 12 / put the pointer on twelve", Do::Hover(n(12))),
        ("drag 3 to 9 / Drag three to nine. / drag from three to nine / drag 3 onto 9 / drag 3 2 9 / drag three two nine / drag 3 too 9 / drag tree to nine / track 3 to 9", Do::Drag { from: n(3), to: n(9) }), ("drag thirty to four / drag 30 to 4 / Drag 32 4", Do::Drag { from: n(30), to: n(4) }), ("drag 2 to 22 / drag two to twenty two / drag to to twenty two", Do::Drag { from: n(2), to: n(22) }),
        ("drag it to 9 / drag to 9", Do::Drag { from: At::Here, to: n(9) }), ("open 12", Do::Open(12)), ("more numbers / next numbers", Do::More), ("hide / hide them / numbers off / cancel", Do::Hide), ("set 4 to 50 percent / set 4 to fifty", Do::Set(n(4), 50)), ("hold 12 / grab 12", Do::Hold("left", n(12))), ("mark 12", Do::Mark(n(12))),
        ("scroll down in twelve / scroll down inside 12 / scroll 12 down", Do::Scroll { way: DOWN, by: By::Step, at: n(12) }), ("keep scrolling down in 12", Do::Scrolling { way: DOWN, at: n(12) }),
    ]);
    // no larger number than there is
    assert_eq!(understand("57", &numbers(20)).acts, [Do::Pick(57)], "it is told that this is not there");
    assert_eq!(understand("one two", &numbers(9)).acts, []);
}
#[test]
fn names() {
    let a = Around { windows: vec!["ana address book".into(), "calculator".into(), "untitled notepad".into()], ..plain() };
    check(&a, vec![
        ("click save / press on save / click on the save button", click(named("save"))), ("Click Save.", click(named("Save"))), ("click Address Book", click(named("Address Book"))), ("double click the build log", button(named("build log"), "left", 2)), ("right click address book", button(named("address book"), "right", 1)),
        ("click save and close", click(named("save and close"))), ("switch to address book / go to address book / switch to the address book window", Do::Switch("address book".into())),
        ("drag report to archive", Do::Drag { from: named("report"), to: named("archive") }), ("hover over settings", Do::Hover(named("settings"))), ("minimise the calculator", Do::Window(Frame::Minimise, Some("calculator".into()))),
    ]);
    assert_eq!(understand("switch to a dress book", &a).acts, [Do::Switch("a dress book".into())]);
    assert_eq!(understand("switch to the bakery", &a).acts, [], "nothing of that name is open");
    // a name that only looks like one of ours is looked for on the screen first
    let there = Around { names: vec!["tree".into(), "save".into()], ..numbers(20) };
    check(&there, vec![("click tree", click(named("tree")))]);
    assert_eq!(understand("quick question", &plain()).acts, [], "nothing is called question");
}
#[test]
fn the_grid() {
    check(&plain(), vec![("show grid / Show the grid. / mouse grid / show great / show me the grid", Do::Grid(None)), ("grid on screen two / Show grid on screen too. / show the grid on screen 2 / grid on monitor two", Do::Grid(Some(2))), ("grid on the other screen", Do::Grid(Some(0))), ("hide grid / Hide the grid / high grid", Do::Hide), ("mark here", Do::Mark(At::Here)), ("drag here / drop it here", Do::DragHere)]);
    check(&grid(), vec![("5 / five / Five.", Do::Pick(5)), ("for", Do::Pick(4)), ("back / go back / undo that", Do::Back), ("click", click(At::Here)), ("double click", button(At::Here, "left", 2)), ("right click", button(At::Here, "right", 1)), ("mark / Mark. / mark it / marc", Do::Mark(At::Here)), ("drag here / drag", Do::DragHere)]);
    assert_eq!(understand("5 3 7", &grid()).acts, [Do::Pick(5), Do::Pick(3), Do::Pick(7)]);
    assert_eq!(understand("five three", &grid()).acts, [Do::Pick(5), Do::Pick(3)]);
    assert_eq!(understand("53", &grid()).acts, [Do::Pick(5), Do::Pick(3)]);
}
#[test]
fn the_mouse() {
    check(&plain(), vec![
        ("click / Click. / click here / left click", click(At::Here)), ("double click", button(At::Here, "left", 2)), ("right click / Right-click.", button(At::Here, "right", 1)), ("middle click", button(At::Here, "middle", 1)), ("triple click", button(At::Here, "left", 3)), ("click twice", button(At::Here, "left", 2)),
        ("move the mouse left / Move mouse left. / move the pointer to the left / mouse left / nudge the mouse left / move the mice left", Do::Move(LEFT, By::Step)), ("move the mouse up a bit / move the mouse up a little / move the mouse a bit up", Do::Move(UP, By::Bit)), ("move the mouse right a lot / move the cursor far to the right", Do::Move(RIGHT, By::Lot)),
        ("move the mouse down fifty pixels / Move the mouse down 50 pixels. / move the mouse down by 50 / move the mouse 50 pixels down", Do::Move(DOWN, By::Exactly(50))), ("move the mouse up left / move the mouse up and to the left", Do::Move((-1, -1), By::Step)),
        ("start moving right / keep moving right / start moving the mouse to the right / move the mouse right until I say stop", Do::Moving(RIGHT)),
        ("hold the mouse / hold down the mouse button / click and hold", Do::Hold("left", At::Here)), ("let go / let go of the mouse / release the mouse / release", Do::LetGo(At::Here)), ("move the mouse to the middle of the screen", Do::Hover(At::Spot(50, 50))), ("move the mouse to the top left corner", Do::Hover(At::Spot(2, 2))),
    ]);
    let going = Around { going: true, moved: true, ..plain() };
    check(&going, vec![("stop / Stop. / stop moving / stop it / stop there / okay stop / top / Stopped. / whoa / enough / stop stop", Do::Stop), ("faster / Fester. / go faster / speed up / a bit faster", Do::Faster), ("slower / slow down", Do::Slower), ("left / to the left / go left", Do::Moving(LEFT)), ("up", Do::Moving(UP))]);
    check(&Around { moved: true, ..plain() }, vec![("a bit more / a little more", Do::Further(By::Bit)), ("more / further", Do::Further(By::Step)), ("keep going / carry on", Do::KeepGoing), ("left a bit", Do::Move(LEFT, By::Bit))]);
    check(&Around { held: true, ..plain() }, vec![("stop", Do::Stop), ("drop it / drop", Do::LetGo(At::Here)), ("let go", Do::LetGo(At::Here))]);
    assert_eq!(understand("stop", &plain()).acts, [], "Dive's own stop");
}
#[test]
fn scrolling() {
    let s = |way, by| Do::Scroll { way, by, at: At::Here };
    check(&plain(), vec![
        ("scroll down / Scroll down. / scroll dawn / school down / scroll downwards / stroll down / please scroll down", s(DOWN, By::Step)), ("scroll up a bit / scroll up a little / scroll a bit up", s(UP, By::Bit)), ("scroll down a lot", s(DOWN, By::Lot)), ("scroll right", s(RIGHT, By::Step)), ("scroll left a little / Scroll to the left a little.", s(LEFT, By::Bit)), ("scroll down 5 times", s(DOWN, By::Exactly(15))), ("scroll down five / scroll down 5 lines", s(DOWN, By::Exactly(5))),
        ("keep scrolling down / start scrolling down / scroll down slowly / scroll down until I say stop / auto scroll", Do::Scrolling { way: DOWN, at: At::Here }), ("start scrolling up", Do::Scrolling { way: UP, at: At::Here }),
        ("scroll to the top / go to the top of the page / scroll all the way up / scroll back to the top", Do::ScrollTo(UP, At::Here)), ("scroll to the bottom / scroll to the very bottom", Do::ScrollTo(DOWN, At::Here)), ("page down / next page", press("pagedown")), ("page up three times / scroll up three pages", Do::Press("pageup".into(), 3)), ("stop scrolling", Do::Stop),
    ]);
}
#[test]
fn keys() {
    check(&plain(), vec![
        ("press enter / Press Enter. / hit enter / press the enter key / press return / press center / enter", press("enter")), ("press control shift t / Press Ctrl Shift T. / press ctrl+shift+t / press control and shift and t / press control shift tea", press("ctrl+shift+t")), ("press control c / Press Ctrl C / control c / press control see / press control and c", press("ctrl+c")),
        ("press down three times / press the down arrow three times / press down 3 times / press down three / press arrow down three times", Do::Press("down".into(), 3)), ("press tab twice", Do::Press("tab".into(), 2)), ("press backspace five times", Do::Press("backspace".into(), 5)),
        ("hold shift / hold down shift / hold the shift key / press and hold shift / hold shift down", Do::HoldKeys("shift".into())), ("release shift / let go of shift / let go of the shift key", Do::LetGoKeys("shift".into())), ("hold control and shift", Do::HoldKeys("ctrl+shift".into())),
        ("press function five / Press function 5. / press f five / press F5", press("f5")), ("press f eleven / Press F11", press("f11")), ("press alt f four / Press Alt F4.", press("alt+f4")), ("press windows r / Press Windows R", press("win+r")), ("press the letter b / press b / press bee / press b as in bravo / press bravo", press("b")), ("press page down / press pagedown", press("pagedown")),
        ("press comma", press(",")), ("press escape / escape / press esc", press("esc")), ("press windows / press the windows key", press("win")), ("press space / press the space bar / press spacebar", press("space")), ("press question mark", press("?")), ("press control plus", press("ctrl+plus")), ("press underscore", press("_")), ("press caps lock", press("capslock")), ("press print screen", press("printscreen")),
        ("press five / press 5 / press the number five", press("5")), ("alt tab / press alt tab", press("alt+tab")), ("press control page down", press("ctrl+pagedown")), ("press shift f10", press("shift+f10")), ("press control alt delete", press("ctrl+alt+delete")), ("press home", press("home")), ("press the menu key / press context menu", press("menu")),
    ]);
}
#[test]
fn windows_and_the_rest() {
    check(&plain(), vec![
        ("next window / switch windows / other window", Do::NextWindow(true)), ("previous window / switch back to the last window", Do::NextWindow(false)), ("minimise / Minimize. / minimize the window / mini mice / minimise this window", Do::Window(Frame::Minimise, None)), ("maximise / Maximize the window", Do::Window(Frame::Maximise, None)), ("restore the window / restore", Do::Window(Frame::Restore, None)), ("close the window / Close window. / close this window", Do::Window(Frame::Close, None)),
        ("snap left / Snap the window to the left. / move the window to the left / nap left / snap to the left half", Do::Snap(LEFT)), ("snap top right / snap to the top right corner", Do::Snap((1, -1))), ("show the desktop / show desktop / minimize everything", press("win+d")), ("task view / show all windows / show open windows", press("win+tab")), ("open the start menu", press("win")), ("show the keyboard", press("ctrl+win+o")),
        ("volume up / louder / turn it up / turn the volume up", Do::Press("volumeup".into(), 5)), ("volume down a bit", Do::Press("volumedown".into(), 2)), ("mute / unmute", press("mute")), ("set the volume to 30 / volume 30 percent / set volume to thirty", Do::Volume(30)), ("play / pause / pause the music / Pause the music.", press("playpause")), ("next track / next song / skip this song", press("nexttrack")), ("previous song", press("prevtrack")),
        ("again / Again. / do that again / do it again / repeat that / once more", Do::Again(1)), ("do that three times / do that 3 times / repeat that three times / three more times", Do::Again(3)), ("undo / undo that / Undo it.", Do::Undo(1)), ("undo that three times", Do::Undo(3)), ("redo", press("ctrl+y")),
        ("new tab / open a new tab", press("ctrl+t")), ("close the tab / close this tab", press("ctrl+w")), ("next tab", press("ctrl+tab")), ("copy / copy that / Copy that.", press("ctrl+c")), ("paste / paste it / Paste.", press("ctrl+v")), ("save / save it / save the file", press("ctrl+s")), ("go back / back", press("alt+left")), ("refresh / reload the page", press("f5")), ("zoom in", press("ctrl+plus")),
        ("type hello there", Do::Type("hello there".into())), ("spell it alpha bravo charlie / spell a b c / spell it: A, B, C.", Do::Spell("abc".into())), ("spell that", Do::SpellThat), ("start spelling / spelling mode", Do::Spelling(true)),
    ]);
    let r = understand("click 12 and then press enter", &numbers(20));
    assert_eq!(r.acts, [click(n(12)), press("enter")]);
    assert_eq!(understand("scroll down and click", &plain()).acts, [Do::Scroll { way: DOWN, by: By::Step, at: At::Here }, click(At::Here)]);
}
#[test]
fn editing() {
    let a = typed("I went to the garden with my cat. It was raining in Paris.");
    let w = |s: &str| Part::Words(s.into());
    check(&a, vec![
        ("scratch that / Scratch that. / delete that / strike that", edit(Edit::Scratch(Part::That))), ("delete the last three words / delete last 3 words", edit(Edit::Scratch(Part::Last(3, Unit::Word)))), ("delete the last word", edit(Edit::Scratch(Part::Last(1, Unit::Word)))), ("delete that sentence / delete the sentence / delete this sentence", edit(Edit::Scratch(Part::This(Unit::Sentence)))), ("delete everything", edit(Edit::Scratch(Part::This(Unit::All)))),
        ("select that", edit(Edit::Select(Part::That))), ("select the last two words", edit(Edit::Select(Part::Last(2, Unit::Word)))), ("select garden / select the word garden", edit(Edit::Select(w("garden")))), ("select garden to raining", edit(Edit::Select(Part::Between("garden".into(), "raining".into())))), ("select all / select everything", edit(Edit::Select(Part::This(Unit::All)))),
        ("replace cat with dog / Replace cat with dog.", edit(Edit::Replace("cat".into(), "dog".into()))), ("change cat to big dog", edit(Edit::Replace("cat".into(), "big dog".into()))), ("correct garden", edit(Edit::Correct(w("garden")))), ("correct that", edit(Edit::Correct(Part::That))), ("capitalise garden / Capitalize garden", edit(Edit::Case(Case::Capital, w("garden")))),
        ("all caps", edit(Edit::Caps(true))), ("all caps off", edit(Edit::Caps(false))), ("all caps garden / uppercase garden", edit(Edit::Case(Case::Upper, w("garden")))), ("lowercase that", edit(Edit::Case(Case::Lower, Part::That))), ("bold that", edit(Edit::Mark("ctrl+b", Part::That))), ("underline garden", edit(Edit::Mark("ctrl+u", w("garden")))),
        ("go to the end / go to the end of the text", edit(Edit::End(Unit::All))), ("go to the start of the line / go to the beginning of the line", edit(Edit::Start(Unit::Line))), ("go before garden / Go before the word garden. / insert before garden", edit(Edit::Before("garden".into()))), ("insert after garden / go after the word garden", edit(Edit::After("garden".into()))),
        ("go left three words / move back 3 words", edit(Edit::Step(-3, Unit::Word))), ("no space", edit(Edit::NoSpace)), ("undo that", Do::Undo(1)), ("stop dictation / Stop dictation.", Do::Dictate(false)), ("press enter", press("enter")), ("spell that", Do::SpellThat), ("copy that", press("ctrl+c")),
    ]);
    // these are to be written, because nothing of the kind stands there, or because they are sentences
    for s in ["Select the best one", "Delete the old files from the server", "Replace the battery with a new one", "Correct answers get a point", "enter", "back", "save", "click", "Help me with this", "go home", "play", "Change your mind", "hands free", "type hello", "Next page", "stop", "fix the car", "insert coin", "Go to the shop", "again"] {
        assert_eq!(understand(s, &a).acts, [], "{s}");
    }
}
#[test]
fn going_on_after_a_pause() {
    assert!(understand("scroll", &plain()).begun() && understand("keep scrolling", &plain()).begun(), "which way?");
    assert_eq!(understand("keep scrolling", &Around { moved: true, ..plain() }).acts, [Do::KeepGoing]);
    let a = Around { typed: "The cat sat in the garden.".into(), dictating: true, ..numbers(120) };
    for (half, rest) in [("Delete the last", "three words"), ("select the next", "few words"), ("Replace cat.", "with dog"), ("insert after", "the word cat"), ("select", "the last two words")] {
        assert!(understand(half, &a).begun(), "{half}");
        assert_eq!(understand(&format!("{} {rest}", half.trim_end_matches('.')), &a).acts.len(), 1, "{half} {rest}");
    }
    let a = Around { names: vec!["address book".into()], ..numbers(120) };
    let click = |at: At, button: &'static str, times: u32| Do::Click { at, button, times, with: None };
    for (before, said, left) in [
        ("Press down.", "Three times.", vec![Do::Press("down".into(), 2)]), ("Double click.", "seven", vec![click(n(7), "left", 2)]), ("Right click.", "Number four.", vec![click(n(4), "right", 1)]), ("Click.", "Address book", vec![click(At::Named("Address book".into()), "left", 1)]),
        ("Move the mouse down.", "50 pixels.", vec![Do::Move(DOWN, By::Exactly(50))]), ("Move the mouse, left.", "A bit.", vec![Do::Move(LEFT, By::Bit)]), ("Show grid.", "On screen two.", vec![Do::Grid(Some(2))]), ("Scroll down.", "And twelve.", vec![Do::Scroll { way: DOWN, by: By::Step, at: n(12) }]),
    ] {
        let first = understand(before, &a);
        assert!(first.more && first.acts.len() == 1, "{before}: {first:?}");
        assert_eq!(completed(before, &first.acts, said, &a).map(|c| c.1), Some(left), "{before} {said}");
    }
    for (before, said) in [("Scroll down.", "What a day."), ("Press enter.", "I told her so."), ("Click.", "Thank you."), ("Show numbers.", "Okay.")] {
        assert_eq!(completed(before, &understand(before, &a).acts, said, &a), None, "{before} {said}");
    }
    let q = |s: &str, a: &Around| quiet(&understand(s, a), a).unwrap();
    assert!(q("click", &a) > 1.2 && q("click", &plain()) > 0.9 && q("click", &grid()) < 0.35 && q("click", &Around { pointing: true, ..plain() }) < 0.5);
}
#[test]
fn beginnings_that_only_sound_right() {
    for (s, meant) in [("Fold.", "hold"), ("Track three", "drag three"), ("Go do.", "go to"), ("Shrag.", "drag")] {
        assert_eq!(begins(s, &numbers(20)).as_deref(), Some(meant));
    }
    for s in ["Yeah.", "No.", "Right.", "What?", "Quick question", "Too late", "Thank you.", "Lunch.", "What a lovely day it is", ""] {
        assert_eq!(begins(s, &numbers(20)), None, "{s}");
    }
    assert_eq!(understand("Fold shift", &plain()).acts, [Do::HoldKeys("shift".into())]);
    assert_eq!(understand("Hold shipped.", &plain()).acts, [Do::HoldKeys("shift".into())]);
    assert_eq!(understand("press control ship t", &plain()).acts, understand("press control shift t", &plain()).acts);
    assert_eq!(understand("go do sleep", &plain()).acts, [Do::Sleep]);
    assert_eq!(understand("Shrag three to nine", &numbers(20)).acts, [Do::Drag { from: n(3), to: n(9) }]);
    assert_eq!(understand("Delete the list three words", &typed("The cat sat in the garden.")).acts, [edit(Edit::Scratch(Part::Last(3, Unit::Word)))]);
}
#[test]
fn said_in_other_ways() {
    let t = typed("The cat sat in the garden.");
    assert_eq!(understand("make garden all caps", &t).acts, [edit(Edit::Case(Case::Upper, Part::Words("garden".into())))]);
    assert_eq!(understand("make Garden lower case", &t).acts, [edit(Edit::Case(Case::Lower, Part::Words("Garden".into())))]);
    assert_eq!(understand("make garden bold", &t).acts, [edit(Edit::Mark("ctrl+b", Part::Words("garden".into())))]);
    assert_eq!(understand("It enter.", &plain()).acts, [Do::Press("enter".into(), 1)]);
    for s in ["It is late.", "It hurts.", "It works again", "It snows"] {
        assert!(understand(s, &plain()).acts.is_empty(), "{s}");
    }
    assert_eq!(understand("scroll down three times", &plain()).acts, [Do::Scroll { way: (0, 1), by: By::Exactly(9), at: At::Here }]);
}
#[test]
fn as_the_models_write_it() {
    let a = Around { names: vec!["to".into(), "address book".into(), "trash".into(), "tree".into()], ..numbers(20) };
    let named = |s: &str| At::Named(s.into());
    let click = |at: At| Do::Click { at, button: "left", times: 1, with: None };
    assert_eq!(understand("Click to", &a).acts, [click(At::Number(2))], "though there is a field called To");
    assert_eq!(understand("click tree", &a).acts, [click(named("tree"))]);
    assert_eq!(understand("Drag a dress book to trash.", &a).acts, [Do::Drag { from: named("a dress book"), to: named("trash") }]);
    assert_eq!(understand("Click a dress", &a).acts, []);
    assert_eq!(understand("Cold shift.", &a).acts, [Do::HoldKeys("shift".into())]);
    assert_eq!(understand("select all", &a).acts, [press("ctrl+a")]);
}
#[test]
fn what_goes_on() {
    let a = numbers(40);
    for (said, over) in [("12", true), ("twelve", true), ("click 12", true), ("two", true), ("four", false), ("4", false), ("20", false), ("twenty one", true), ("click 20", false), ("40", true), ("seven", false), ("scroll down", false), ("drag 3", false), ("one", true), ("31", true), ("hide", true)] {
        assert_eq!(quiet(&understand(said, &a), &a) == Some(0.0), over, "{said}");
        assert!(!at_once(said, &a), "{said}: a sentence may begin like this");
    }
    let over = |s: &str, a: &Around| quiet(&understand(s, a), a) == Some(0.0);
    assert!(!over("one", &numbers(120)), "one hundred may follow");
    assert!(over("4", &grid()) && over("5 3", &grid()));
    assert_eq!(understand("fifty", &a).acts, [Do::Pick(50)], "it is told that there is none");
    let going = Around { going: true, ..plain() };
    assert!(at_once("stop", &going) && at_once("Stop.", &going));
    for begun in ["drag 3", "drag 3 to", "Drag three", "press", "press control", "move the mouse", "show", "double", "scroll down in", "hover", "right"] {
        let r = understand(begun, &a);
        assert!(r.begun() || quiet(&r, &a).is_some_and(|q| q > 1.0), "{begun}: {r:?}");
        assert!(quiet(&r, &a).unwrap() > 1.0, "{begun}");
    }
    assert_eq!(quiet(&understand("12", &a), &a), Some(0.0));
    assert_eq!(quiet(&understand("scroll down", &a), &a), Some(0.3));
    assert_eq!(quiet(&understand("what a lovely day it is", &a), &a), None);
}

/// Things people say near an open microphone. None of them works the PC, whatever is on show.
const ORDINARY: &str = include_str!("ordinary.txt");
#[test]
fn ordinary_sentences() {
    let all: Vec<&str> = ORDINARY.lines().filter(|l| !l.is_empty()).collect();
    assert!(all.len() >= 150, "{}", all.len());
    let around = [plain(), numbers(60), numbers(160), grid(), Around { going: true, moved: true, ..plain() }, Around { held: true, ..plain() }, Around { asleep: true, ..plain() }, Around { dictating: true, ..plain() }, Around { windows: vec!["ana address book".into(), "calculator".into()], names: vec!["save".into(), "send".into(), "back".into()], ..numbers(20) }, typed("I went to the garden with my cat. It was raining in Paris.")];
    let mut bad = vec![];
    for s in &all {
        for a in &around {
            let got = understand(s, a).acts;
            if !got.is_empty() {
                bad.push(format!("{s:?}: {got:?} with {} {} {} {}", a.numbers, a.grid, a.going, a.dictating));
            }
        }
    }
    bad.dedup();
    assert!(bad.is_empty(), "{}\n{} wrong", bad.join("\n"), bad.len());
}
#[test]
#[ignore = "measures"]
fn speed() {
    let a = Around { typed: "I went to the garden with my cat. It was raining in Paris. ".repeat(20), names: (0..160).map(|i| format!("button {i}")).collect(), ..numbers(160) };
    let began = std::time::Instant::now();
    understand("warm up", &a);
    println!("the first time {:?}", began.elapsed());
    let mut most = std::time::Duration::ZERO;
    for s in ORDINARY.lines().chain(["click 12", "drag 3 to 9", "scroll dawn", "show numb hers"]) {
        let t = std::time::Instant::now();
        understand(s, &a);
        most = most.max(t.elapsed());
    }
    println!("the slowest {most:?}");
}
