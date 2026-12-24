//! What Dive reads out of a command and out of a reply before a model is asked again: who is meant, whether it is an instruction, and whether a reply gives up too early.
use dive_agent::patterns::*;
use dive_agent::pure::{made_up, misread, place, several, told, unread, who};
use dive_models::nemotron::{long, points_back};
use dive_types::{Element, View, json};

fn screen(names: &[&str]) -> View {
    let elements = names.iter().enumerate().map(|(i, n)| Element { role: "item".into(), name: (*n).into(), l: 0, t: i as i32 * 20, r: 100, b: i as i32 * 20 + 18, state: String::new() }).collect();
    View { size: (800, 600), hwnd: 1, elements, ..View::default() }
}

#[test]
fn a_name_that_fits_several() {
    let v = screen(&["Samira Haddad", "Sam Okafor", "Sam Ortiz, 2 unread", "Priya Nair"]);
    let said = who("ask Sam if he is still on for five", &v);
    assert!(said.contains("1 'Sam Okafor', 2 'Sam Ortiz, 2 unread'") && said.contains("Somebody else: 'Samira Haddad'"), "{said}");
    // one person, a day, a word at the start and somebody who is not here need no hint
    for quiet in ["write to Priya that it is fine", "tell them Sunday works", "Sam said it is fine", "ask Rosa about it"] {
        assert_eq!(who(quiet, &v), "", "{quiet}");
    }
    let bills = screen(&["Nimbus Cloud, 4 Feb", "Nimbus Cloud, 16 Feb", "Category for Nimbus Cloud"]);
    assert_eq!(who("fix all of the Nimbus charges", &bills), "");
}

#[test]
fn what_the_smallest_model_leaves_to_claude() {
    for yes in ["on the budget tab, work out what's left on every line, budget minus what we've spent", "reply to Mira and say we can make it, then archive it", "sort the list by date and hide everything older than May so that only the new ones are left"] { assert!(long(yes), "{yes}") }
    for no in ["press help and then the size one", "accept the Tidewater invite", "open my mail and search for invoices", "set the volume to 40"] { assert!(!long(no), "{no}") }
    assert!(points_back("now send her mail on to Sam") && !points_back("open the calculator"));
    let mut v = screen(&["Accept", "Decline", "Accept", "Close"]);
    for e in &mut v.elements { e.role = "button".into() }
    assert!(several(&json!({"a": "click", "id": 0}), &v) && !several(&json!({"a": "click", "id": 1}), &v) && !several(&json!({"a": "click", "x": 3, "y": 4}), &v));
}

#[test]
fn a_long_number_is_read_right() {
    let v = screen(&["Lena Vogt", "Mobile 07700 900200", "Order 4471", "Account 20-45-77 1234567"]);
    assert_eq!(misread("what's Lena's mobile", "Lena's mobile is 07700 900100.", &v).as_deref(), Some("07700 900100"));
    for (command, right) in [("what's Lena's mobile", "It is 07700 900200."), ("what's Lena's mobile", "It is 07700900200."), ("which order", "Order 4471, for £1,250,000."), ("call 07700 900482", "Calling 07700 900482"), ("how many people live there", "About 8 900 000 000 people")] {
        assert_eq!(misread(command, right, &v), None, "{right}");
    }
    let other = screen(&["Lena Vogt", "Harbour Books"]);
    assert!(made_up("what's Lena's mobile", "It is 07987 654321.", &other) && !made_up("what's Lena's mobile", "It is 07700 900200.", &v) && !made_up("call 07700 900482", "Calling 07700 900482", &other));
}

#[test]
fn the_line_under_the_headline() {
    let mut v = screen(&["Logo", "Subheading", "Headline"]);
    for e in &mut v.elements { e.role = "listitem".into() }
    for yes in ["the little line under the headline should drift up", "make the text below the title bigger"] { assert!(place(yes, &v).contains("1 'Subheading'"), "{yes}") }
    for no in ["draw a line under the headline", "make the headline bigger"] { assert_eq!(place(no, &v), "", "{no}") }
}

#[test]
fn an_instruction_in_any_part() {
    for yes in [
        "February won't match the bank. work out why and sort it, the bank statement is right", "the little line under the headline should drift up into place as it fades in, make that happen, gently",
        "aim the seed catalogue campaign at thirty to sixty five year olds", "everyone at our food businesses should be on the newsletter, sign them up", "I want the headline to slide in from the left", "vote for the blue one", "Tidewater rang, cancel the order of theirs",
    ] {
        assert!(told(yes), "{yes}");
    }
    for no in ["what's Lena's mobile again?", "how much is the lamp going for", "who sent the last one", "nice, that was quick"] {
        assert!(!told(no), "{no}");
    }
}

#[test]
fn replies_that_hand_it_back() {
    for s in ["Fern & Flour appears twice. Open the bank statement so I can check.", "I'd open Pipeline first.", "I need to scroll to find it", "Removed duplicate $46.80 Fern & Flour Cafe, 3 Feb. Check bank total.", "Please pick Ease out on the Y keyframe.", "I'm not sure; my last click landed on empty canvas, so nothing changed.", "The drag had no effect.", "The row keeps toggling off after my click, so I'm stopping here."] {
        assert!(DEFERS.is_match(s), "{s}");
    }
    for s in ["Which Sam do you mean?", "Order is ready; confirm and I'll place it.", "Tell me which one"] {
        assert!(ASKS_BACK.is_match(s), "{s}");
    }
    for s in ["This CRM has no notes field.", "There's no option to split it", "It doesn't show the times"] {
        assert!(LACKS.is_match(s), "{s}");
    }
    for s in ["The statement isn't open.", "I can't find the bank statement"] {
        assert!(NOT_THERE.is_match(s), "{s}");
    }
    for s in ["Sent it to Sam Ortiz.", "February matches now: one fee was missing.", "It is 42 dollars.", "The rent check is in the tray.", "It was already on, so nothing changed.", "The plane landed on time.", "The music is stopping now.", "Three clicks, and the ad is live."] {
        assert!(!DEFERS.is_match(s) && !ASKS_BACK.is_match(s) && !LACKS.is_match(s) && !NOT_THERE.is_match(s), "{s}");
    }
}

#[test]
fn somebody_wrote_that() {
    for s in ["someone over there's giving away tomato plants I think. say I'll have two", "somebody was looking for the drill, tell them it's in the blue cabinet", "the person who asked about parking, tell them yes"] {
        assert!(SOMEBODY.is_match(s), "{s}");
    }
    assert!(!SOMEBODY.is_match("tell Priya it is in the blue cabinet") && !SOMEBODY.is_match("add someone to the CRM for me, they want the newsletter"));
}

#[test]
fn the_page_an_app_has_for_it() {
    let mut v = screen(&["Transactions", "Reconcile", "Invoices", "New transaction"]);
    for e in &mut v.elements { e.role = "button".into() }
    v.title = "Ledger | Transactions".into();
    for say in ["I need to bill Tidewater two thousand four hundred for the maps", "chase everyone who's late paying", "Copperleaf paid invoice 1041 today"] {
        assert!(place(say, &v).contains("2 'Invoices'"), "{say}");
    }
    assert_eq!(place("add a coffee for four fifty", &v), "");
    v.title = "Ledger | Invoices".into(); // there already
    assert_eq!(place("bill Tidewater", &v), "");
}

#[test]
fn numbers_that_were_only_guessed() {
    let mut v = screen(&["Logo", "Badge", "Headline", "Duration"]);
    for e in &mut v.elements { e.role = "text".into() }
    v.elements[3].state = "5".into();
    let asked = "what's the badge doing when it comes in?";
    assert_eq!(unread(asked, "It scales up from 0 to 1.2 seconds", &v), Some((1, "Badge".into())));
    assert_eq!(unread("how long is the badge", "The duration is 5 seconds", &v), None);
    assert_eq!(unread("how long is it", "About 1.2 seconds", &v), None); // names nothing that could be opened
    v.elements[1].state = "selected".into();
    assert_eq!(unread(asked, "It scales up from 0 to 1.2 seconds", &v), None);
}
