//! Tables: what is said while dictating, and what has to stand there then.
use dive_words::access::{Case, Part, Unit};
use dive_words::dictate::*;

/// Types one sentence after the other, as the core does. "|" is a pause.
fn typed(said: &[&str]) -> String {
    let (mut text, mut b) = (String::new(), Before::default());
    for s in said {
        let (mut words, mut pauses) = (vec![], vec![]);
        for w in s.split_whitespace() {
            if w == "|" { pauses.push(words.len()) } else { words.push(w) }
        }
        b.text = text.clone();
        let t = write(&words.join(" "), &pauses, &b);
        let keep = text.chars().count() - t.back;
        text = text.chars().take(keep).collect::<String>() + &t.text;
        (b.guessed, b.signs) = (t.guessed, t.signs);
    }
    text
}
fn check(table: &[(&[&str], &str)]) {
    let bad: Vec<String> = table.iter().filter_map(|(said, want)| {
        let got = typed(said);
        (got != *want).then(|| format!("{said:?}\n   {got:?}\n   {want:?}"))
    }).collect();
    assert!(bad.is_empty(), "{}\n{} wrong", bad.join("\n"), bad.len());
}

#[test]
fn signs_that_are_said() {
    check(&[
        (&["Hello comma how are you question mark"], "Hello, how are you?"),
        (&["Hello, comma, how are you? Question mark."], "Hello, how are you?"),
        (&["Hello. Comma. How are you?"], "Hello, how are you?"),
        (&["I am here period"], "I am here."), (&["I am here. Period."], "I am here."), (&["I am here full stop"], "I am here."), (&["I am here. Full stop. You are not. Full stop."], "I am here. You are not."),
        (&["We went home period then we slept period"], "We went home. Then we slept."),
        (&["That is great exclamation mark"], "That is great!"), (&["That is great! Exclamation point."], "That is great!"),
        (&["You need three things colon milk comma eggs and bread period"], "You need three things: milk, eggs and bread."),
        (&["It was late semicolon we went home"], "It was late; we went home"),
        (&["Dear Anna comma new line thank you for the letter period"], "Dear Anna,\nThank you for the letter."),
        (&["Dear Anna, new line. Thank you for the letter."], "Dear Anna,\nThank you for the letter."),
        (&["The first part. New paragraph. The second part."], "The first part.\n\nThe second part."),
        (&["Shopping colon bullet point milk bullet point eggs"], "Shopping:\n\u{2022} Milk\n\u{2022} Eggs"),
        (&["She said comma open quote come in close quote and smiled period"], "She said, \"come in\" and smiled."),
        (&["He said quote I am not going unquote"], "He said \"I am not going\""),
        (&["The plan open parenthesis version two close parenthesis is ready"], "The plan (version two) is ready"),
        (&["a well hyphen known singer"], "A well-known singer"), (&["Tea and slash or coffee"], "Tea and/or coffee"), (&["Wait dot dot dot what question mark"], "Wait... what?"),
        (&["Smith ampersand sons"], "Smith & sons"), (&["He was tired | dash | very tired"], "He was tired - very tired"), (&["we love hashtag sunset"], "We love #sunset"), (&["it is 20 degree sign outside"], "It is 20\u{b0} outside"),
        (&["new line"], "\n"), (&["Hello", "Comma.", "how are you"], "Hello, how are you"), (&["Hello.", "Question mark."], "Hello?"), (&["All done.", "Period."], "All done."),
    ]);
}
#[test]
fn names_of_signs_that_are_words() {
    let same = |all: &[&str]| {
        let bad: Vec<String> = all.iter().map(|s| (s, typed(&[s]))).filter(|(s, got)| *s != got).map(|(s, got)| format!("{s:?}: {got:?}")).collect();
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    };
    same(&[
        "I like that period of history.", "It was a long period of rain.", "The trial period ends on Monday.", "During that period we had no money.", "That was a difficult period.", "The Victorian period was cruel.", "She missed her period.", "He plays in the third period.", "We went over the same period twice.", "Each period lasts an hour.", "The time period is fixed.",
        "This is a period drama.", "There is a grace period.", "For a brief period it was quiet.", "The notice period is four weeks.", "He has colon cancer.", "The colon is part of the body.", "Put a comma after the name.", "You forgot the comma.", "The Oxford comma matters to some.", "That is a comma splice.", "Add a question mark at the end.", "There is a big question mark over the plan.",
        "It needs an exclamation mark.", "Add a dash of salt.", "He made a dash for the door.", "They dash to the shop.", "We slash prices every June.", "The slash in the seat is deep.", "I need a quote for the roof.", "This quote from the book is lovely.", "Can you quote me on that?", "Start a new line of products.", "The new line is out.", "Begin a new paragraph after that.",
        "The first bullet point is wrong.", "Every bullet point needs work.", "The hashtag was silly.", "There is an asterisk next to it.", "We came to a full stop at the lights.", "The car came to a full stop.", "Use a hyphen here.", "An apostrophe is missing.", "The ampersand looks nice.", "Stay on the dot.", "What is the point of it?", "He literally ran home.", "It took a long period.", "The semicolon is dying out.",
    ]);
    check(&[(&["literally comma"], "Comma"), (&["I wrote literally comma there"], "I wrote comma there"), (&["the word period"], "Period"), (&["You misspelled the word comma."], "You misspelled the word comma."), (&["literally new line"], "New line")]);
}
#[test]
fn numbers_times_and_money() {
    check(&[
        (&["I have two cats and twenty five fish."], "I have two cats and 25 fish."), (&["There were one hundred and twelve people."], "There were 112 people."), (&["It costs twenty five dollars."], "It costs $25."), (&["It costs five dollars and fifty cents."], "It costs $5.50."), (&["That is 3 dollars and 99 cents."], "That is $3.99."),
        (&["We need 2 million dollars."], "We need $2 million."), (&["It is ten euros."], "It is \u{20ac}10."), (&["Sales grew by five percent."], "Sales grew by 5%."), (&["Sales grew by 12.5 per cent."], "Sales grew by 12.5%."), (&["The meeting is at three thirty p m."], "The meeting is at 3:30 pm."), (&["The meeting is at three thirty tomorrow."], "The meeting is at 3:30 tomorrow."),
        (&["Come at nine a m."], "Come at 9 am."), (&["Come at nine o'clock."], "Come at 9 o'clock."), (&["We meet on March third."], "We meet on March 3rd."), (&["She was born on december twenty fourth nineteen ninety nine."], "She was born on December 24, 1999."), (&["It is due on the third of May."], "It is due on the 3rd of May."), (&["You may first want to sit."], "You may first want to sit."),
        (&["In twenty twenty six we moved."], "In 2026 we moved."), (&["This is my twenty first birthday."], "This is my 21st birthday."), (&["Pi is three point one four."], "Pi is 3.14."), (&["Call five five five one two three four."], "Call 5551234."), (&["He has fifty thousand books."], "He has 50,000 books."), (&["The first one is the second best."], "The first one is the second best."),
        (&["It weighs five pounds."], "It weighs five pounds."), (&["One of them left."], "One of them left."),
    ]);
}
#[test]
fn addresses() {
    check(&[
        (&["Write to anna dot smith at example dot com."], "Write to anna.smith@example.com."), (&["Write to john underscore b at mail dot example dot co dot uk today."], "Write to john_b@mail.example.co.uk today."), (&["Write to anna at example.com."], "Write to anna@example.com."), (&["Go to www dot example dot com slash contact."], "Go to www.example.com/contact."),
        (&["Go to example dot org."], "Go to example.org."), (&["It is on https colon slash slash example dot com."], "It is on https://example.com."), (&["We met at the shop."], "We met at the shop."), (&["Look at the dot on the wall."], "Look at the dot on the wall."),
    ]);
}
#[test]
fn spaces_and_capitals() {
    check(&[
        (&["I went to the shop.", "It was closed."], "I went to the shop. It was closed."),
        // a pause in the middle of a sentence is no full stop
        (&["I went to the shop.", "And bought some milk."], "I went to the shop and bought some milk."), (&["I went to the shop.", "But it was closed."], "I went to the shop, but it was closed."), (&["I went to the.", "Shop on the corner."], "I went to the shop on the corner."), (&["We talked about.", "London."], "We talked about London."),
        (&["Dear Tom,", "Thank you for the book."], "Dear Tom, thank you for the book."), (&["I saw Tom,", "Anna and Kim."], "I saw Tom, Anna and Kim."), (&["Dear Tom comma", "I am fine period", "thank you"], "Dear Tom, I am fine. Thank you"),
        // who says the signs does not get others on top
        (&["Hello comma I am Tom.", "I live in Oslo.", "Period."], "Hello, I am Tom I live in Oslo."),
        (&["open quote", "Come in", "close quote"], "\"Come in\""), (&["one", "new paragraph", "two"], "One\n\nTwo"),
    ]);
    let b = Before { text: "It is ".into(), ..Default::default() };
    assert_eq!(write("Raining again.", &[], &b).text, "raining again.");
    assert_eq!(write("Hello there.", &[], &Before { caps: true, ..Default::default() }).text, "HELLO THERE.");
    assert_eq!(write("Ball.", &[], &Before { text: "foot".into(), glued: true, ..Default::default() }).text, "Ball.");
}
#[test]
fn as_the_voices_were_heard() {
    check(&[
        (&["Dear anacoma new paragraph thank you for the photos full stop."], "Dear Ana,\n\nThank you for the photos."), (&["hello there comma how are you question mark"], "Hello there, how are you?"), (&["He was in a coma for a week."], "He was in a coma for a week."), (&["She has glaucoma."], "She has glaucoma."),
        (&["Is this seat taken question mark no comma please sit down full stop."], "Is this seat taken? No, please sit down."), (&["No comma thank you period"], "No, thank you."), (&["There is no comma in it."], "There is no comma in it."),
        (&["Please call me tomorrow.", "before you leave the house."], "Please call me tomorrow before you leave the house."), (&["Please call me tomorrow.", "Before you leave the house."], "Please call me tomorrow before you leave the house."),
        (&["The train was late.", "If it rains, we stay at home."], "The train was late. If it rains, we stay at home."), (&["We stay at home.", "If it rains."], "We stay at home if it rains."),
        (&["The meeting is on the 3 March at 10 o'clock."], "The meeting is on the 3rd of March at 10 o'clock."),
        (&["Bullet point apples new line bullet point pears."], "\u{2022} Apples\n\u{2022} Pears"),
    ]);
}
#[test]
fn sounds_are_not_typed() {
    for (said, only) in [("Mm-hmm.", true), ("Uh.", true), ("Um, uh.", true), ("Hmm.", true), ("Uh-huh", true), ("Um, hello.", false), ("Ah, yes.", false), ("", false), (".", false)] {
        assert_eq!(sounds(said), only, "{said}");
    }
}
#[test]
fn spelling() {
    for (said, want) in [
        ("A B C", "abc"), ("alpha bravo charlie", "abc"), ("Alpha, Bravo, Charlie.", "abc"), ("bee see dee", "bcd"), ("be are you", "bru"), ("capital a double t e", "Atte"), ("Capital A double T E", "Atte"), ("capital oscar sierra lima oscar", "Oslo"), ("b as in bravo", "b"), ("Be as in Bravo.", "b"), ("B is in Bravo.", "b"), ("m for mike", "m"),
        ("anna", "?"), ("a n n a dot b at example", "?"), ("a dot b at c", "a.b@c"), ("j underscore k hyphen l", "j_k-l"), ("a space b", "a b"), ("a 1 2 b", "a12b"), ("a twelve b", "a12b"), ("double u", "w"), ("double you x", "wx"), ("T-O-M", "tom"), ("TOM", "tom"), ("x-ray yankee zulu", "xyz"), ("triple a", "aaa"), ("why zed", "yz"),
    ] {
        assert_eq!(letters(said).as_deref().unwrap_or("?"), want, "{said}");
    }
    assert_eq!(letters("double t dot com").as_deref(), Some("tt.com"));
    assert_eq!(letters("j o e at gmail dot com").as_deref(), Some("joe@gmail.com"));
}
#[test]
fn finding_and_changing() {
    let t = "I went to the garden. My cat was there, in the garden, asleep. It rained.";
    let part = |p| range(t, t.len(), (63, 73), &p).map_or("", |(a, b)| &t[a..b]);
    assert_eq!(find(t, "garden"), Some((47, 53)), "the last one");
    assert_eq!(find(t, "The Garden"), Some((43, 53)));
    assert_eq!(find(t, "gardin").map(|r| &t[r.0..r.1]), Some("garden"), "it sounds the same");
    assert_eq!(find(t, "house"), None);
    assert_eq!(find("I have 12 eggs", "twelve eggs").map(|r| r.0), Some(7));
    assert_eq!(part(Part::That), "It rained.");
    assert_eq!(part(Part::Last(2, Unit::Word)), "It rained.");
    assert_eq!(part(Part::Last(1, Unit::Word)), "rained.");
    assert_eq!(part(Part::Last(1, Unit::Sentence)), "It rained.");
    assert_eq!(part(Part::This(Unit::Sentence)), "It rained.");
    assert_eq!(part(Part::Last(2, Unit::Sentence)), "My cat was there, in the garden, asleep. It rained.");
    assert_eq!(part(Part::Between("cat".into(), "asleep".into())), "cat was there, in the garden, asleep");
    assert_eq!(range(t, 30, (0, 0), &Part::This(Unit::Sentence)).map(|(a, b)| &t[a..b]), Some("My cat was there, in the garden, asleep. "));
    assert_eq!(range("one\ntwo\nthree", 5, (0, 0), &Part::This(Unit::Line)).map(|(a, b)| &"one\ntwo\nthree"[a..b]), Some("two\n"));
    assert_eq!((edge(t, 30, Unit::Sentence, false), edge(t, 30, Unit::Sentence, true)), (22, 62));
    assert_eq!((edge(t, 30, Unit::All, false), edge(t, 30, Unit::All, true)), (0, t.len()));
    assert_eq!(widen("a big cat", (2, 5)), (1, 5));
    assert_eq!(cased("the lord of the rings", Case::Capital), "The Lord of the Rings");
    assert!(alternatives("weather", "").contains(&"whether".to_string()));
    assert_eq!(alternatives("Smith", "I met Smyth there")[0], "Smyth");
    assert_eq!(alternatives("weather", "I know weather it rains")[0], "whether", "the other hearing has the same word");
    assert!(alternatives("their", "").starts_with(&["there".into(), "they're".into()]));
}

#[test]
fn dictated_words_lose_what_only_speaking_brings() {
    for (said, text) in [
        ("it uh I'm I'm trying the thing", "I'm trying the thing"),
        ("that the gate is open", "The gate is open"),
        ("yes um I'll be there at the the door", "Yes I'll be there at the door"),
        ("it uh the gate the gate is open", "The gate is open"),
        ("that was fun", "That was fun"),
        ("no no it's fine", "No no it's fine"),
        ("I think it, uh, works", "I think it works"),
        ("Drums at six", "Drums at six"),
    ] {
        assert_eq!(dive_words::dictate::fluent(said), text, "{said}");
    }
}
