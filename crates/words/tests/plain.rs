//! tests/test_plain.py
use dive_types::{Element, Hands, Value, View, json};
use dive_words::plain;

/// Whether apps run and are installed there.
struct Desk(bool);
impl Hands for Desk {
    fn find_app(&self, name: &str, _: bool) -> Option<String> {
        ["spotify", "notepad", "calculator"].contains(&name).then(|| name.to_string())
    }
    fn windows(&self) -> Vec<(isize, String)> {
        vec![(1, "Inbox - Mozilla Firefox".into()), (2, "Spotify Free".into()), (3, "Reports - File Explorer".into())]
    }
    fn apps_there(&self) -> (Vec<String>, Vec<String>) {
        let s = |all: &[&str]| if self.0 { all.iter().map(|a| a.to_string()).collect() } else { vec![] };
        (s(&["ego lite", "discord", "finder"]), s(&["ego lite", "discord", "finder", "spotify", "notes", "settings"]))
    }
    fn main_browser(&self) -> Option<String> { self.0.then(|| "ego lite".into()) }
    fn window_before(&self) -> Option<String> { self.0.then(|| "Inbox - Mozilla Firefox".into()) }
    fn begin(&self) {}
    fn check(&self) -> dive_types::Result { Ok(()) }
    fn stop(&self) {}
    fn stopped(&self) -> bool { false }
    fn hold_until(&self, _: f64) {}
    fn held_until(&self) -> f64 { 0.0 }
    fn pause(&self, _: f64) -> dive_types::Result { Ok(()) }
    fn keys(&self, _: &str) -> dive_types::Result { Ok(()) }
    fn press(&self, _: &str, _: u32, _: u32) -> dive_types::Result { Ok(()) }
    fn type_text(&self, _: &str) -> dive_types::Result { Ok(()) }
    fn click(&self, _: f64, _: f64, _: &str, _: u32, _: Option<&str>) -> dive_types::Result { Ok(()) }
    fn glide(&self, _: f64, _: f64) -> dive_types::Result { Ok(()) }
    fn drag(&self, _: &[(f64, f64)], _: &str, _: Option<&str>) -> dive_types::Result { Ok(()) }
    fn scroll(&self, _: f64, _: f64, _: i32) -> dive_types::Result { Ok(()) }
    fn near(&self, _: &str) -> Vec<String> { vec![] }
    fn open_app(&self, _: &str) -> dive_types::Result<bool> { Ok(false) }
    fn open_url(&self, _: &str) -> dive_types::Result { Ok(()) }
    fn show_file(&self, _: &str) -> dive_types::Result { Ok(()) }
    fn find_window(&self, _: &str) -> Option<(isize, String)> { None }
    fn focus(&self, _: isize) -> dive_types::Result { Ok(()) }
    fn to_screen(&self, _: isize, _: dive_types::Area) -> dive_types::Result { Ok(()) }
    fn raw_key(&self, _: &str, _: bool) {}
    fn raw_click(&self, _: i32, _: i32) {}
    fn raw_move(&self, _: i32, _: i32) {}
    fn cursor(&self) -> (i32, i32) { (0, 0) }
}

fn run(text: &str) -> Option<Vec<Value>> { with(text, false) }
fn with(text: &str, apps: bool) -> Option<Vec<Value>> {
    let elements = [("edit", "Name", "value=''"), ("edit", "Home city", ""), ("checkbox", "Newsletter", "off"), ("button", "Save", ""), ("edit", "Note", ""), ("edit", "Note", "")];
    let view = View { elements: elements.iter().map(|(r, n, s)| Element::new(r, n, (0, 0, 9, 9), s)).collect(), ..View::default() };
    plain::steps(text, &Desk(apps), Some(&view))
}

#[test]
fn numbers() {
    for (said, want) in [("thirty seven times forty three point four", "37 times 43.4"), ("play twenty forty eight", "play 2048"), ("two hundred fifty six", "256"), ("one thousand two hundred and thirty four", "1234"), ("nineteen eighty four", "1984"),
        ("twenty oh five", "2005"), ("seven point five", "7.5"), ("one of the files", "one of the files"), ("two or three", "two or three"), ("nine one one", "nine one one"), ("three four", "three four"),
        ("mobile oh seven seven double oh, nine hundred six one five, they're in Faversham", "mobile 07700900615, they're in Faversham"), ("PO J U eight double oh one", "PO J U 8001"), ("call five five five one two one two", "call 5551212"),
        ("the PIN is triple nine four", "the PIN is 9994"), ("oh one more thing", "oh one more thing"), ("double oh seven", "007"), ("oh two hundred of them", "oh 200 of them")] {
        assert_eq!(plain::digits(said), want);
    }
    for (said, want) in [("a taxi, twenty three forty, that's travel", "23.40"), ("twenty oh five for lunch", "20.05"), ("ten ninety nine", "10.99"), ("sell when they go over one fifty", ""), ("two hundred fifty six", ""), ("twenty people", ""), ("thirty seven times forty three point four", ""), ("three four", "")] {
        assert_eq!(plain::prices(said).into_iter().map(|p| p.1).collect::<Vec<_>>().join(" "), want, "{said}");
    }
}

#[test]
fn all_of_it_or_nothing() {
    assert_eq!(run("open calculator and calculate thirty seven times forty three point four"), Some(vec![json!({"a": "open", "app": "calculator"}), json!({"a": "type", "text": "37*43.4\n"})]));
    assert_eq!(run("open notepad and then open spotify").unwrap().iter().map(|a| a["a"].as_str().unwrap().to_string()).collect::<Vec<_>>(), ["open", "open"]);
    assert_eq!(run("open a notepad"), Some(vec![json!({"a": "open", "app": "notepad"})]));
    assert_eq!(run("open a new tab"), None);
    assert_eq!(run("what's twelve times twelve"), Some(vec![json!({"a": "say", "text": "12 × 12 = 144"})]));
    assert_eq!(run("search google for red pandas"), Some(vec![json!({"a": "url", "u": "https://www.google.com/search?q=red+pandas"})]));
    assert_eq!(run("look up red pandas on Wikipedia").unwrap()[0]["u"], "https://en.wikipedia.org/w/index.php?search=red+pandas");
    assert_eq!(run("go to wikipedia please"), Some(vec![json!({"a": "url", "u": "https://en.wikipedia.org"})]));
    assert_eq!(run("go to spotify free"), Some(vec![json!({"a": "focus", "title": "Spotify Free"})]));
    assert_eq!(run("put Anna Smith in the name field"), Some(vec![json!({"a": "type", "id": 0, "text": "Anna Smith", "clear": true})]));
    assert_eq!(run("turn on the newsletter"), Some(vec![json!({"a": "click", "id": 2})]));
}

#[test]
fn what_comes_after_a_request_may_call_it_off() {
    for (said, first) in [("open Discord later, not now", "open Discord"), ("Open Discord later.", "Open Discord"), ("open Discord, but not now", "open Discord"), ("switch to Finder some other time", "switch to Finder")] { assert_eq!(plain::put_off(said).as_deref(), Some(first), "{said}") }
    for said in ["open Discord", "open Discord later today at five", "open the later one", "later", "remind me later about the milk"] { assert_eq!(plain::put_off(said), None, "{said}") }
    for said in ["Not now.", "later", "Later, not now", "but not yet", "no, not right now", "maybe later"] { assert!(plain::not_now(said), "{said}") }
    for said in ["now", "not now but at five", "later today write to Sam", "not that one", ""] { assert!(!plain::not_now(said), "{said}") }
    for said in ["Don't.", "no", "no, please don't", "wait, no"] { assert!(plain::only_no(said), "{said}") }
    for said in ["don't close it", "no, open Spotify", "nothing", "note", ""] { assert!(!plain::only_no(said), "{said}") }
    for said in ["is what I told him yesterday", "was all he said", "is not what I meant"] { assert!(plain::no_order(said), "{said}") }
    for said in ["is what I wrote there?", "is the music on", "is it raining", "what is that", "and is what I need there"] { assert!(!plain::no_order(said), "{said}") }
}

#[test]
fn a_doubt_goes_to_the_model() {
    for t in ["open it", "open the other one", "open notepad and write a list", "search google for that", "google the same thing again", "turn off the newsletter", "put this in the name field", "put milk in the note", "open the budget", "open notepad if it is not open",
        "open the calculator yeah no I'm on my computer", "go to the settings page", "what's this times four", "open spotify and play the focus mix", "put Oslo in the home city and Bergen in the name", "divide five by zero", "what's five over zero"] {
        assert_eq!(run(t), None, "{t}");
    }
}

#[test]
fn an_app_comes_to_the_front_however_they_say_it() {
    for (said, app) in [("open ego browser", "ego lite"), ("Alright, can you tab into ego browser?", "ego lite"), ("tab to ego browser", "ego lite"), ("switch over to discord please", "discord"), ("go back to my browser", "ego lite"),
        ("open up the browser", "ego lite"), ("take me to Discord", "discord"), ("jump to disk cord", "discord"), ("open disk cord", ""), ("switch to disk cord", "discord"), ("hop into discord", "discord"), ("pull up spotify", "spotify"), ("okay so open the notes app", "notes"),
        ("go to the settings page", ""), ("go to note", ""), ("open the budget", ""), ("open it", ""), ("open the door", ""), ("switch to that one", ""), ("go to save", "")] {
        let got = with(said, true).and_then(|a| match &a[..] { [one] if one["a"] == "open" => one["app"].as_str().map(String::from), _ => None }).unwrap_or_default();
        assert_eq!(got, app, "{said}");
    }
    for said in ["switch back", "alt tab", "go back to the last app", "switch to the previous window"] {
        assert_eq!(with(said, true), Some(vec![json!({"a": "focus", "title": "Inbox - Mozilla Firefox"})]), "{said}");
    }
    assert_eq!(with("open ego browser", false), None);
    assert_eq!(plain::bare("Alright, can you open a new tab please?"), "open a new tab");
}

#[test]
fn the_weather_needs_no_model() {
    let w = |t: &str| plain::weather(t).map(|a| (a["place"].as_str().unwrap().to_string(), a["when"].as_str().unwrap().to_string()));
    for (said, place, when) in [
        ("What's the weather?", "", ""), ("what's the weather like", "", ""), ("how's the weather today", "", "today"), ("What's the weather in Porto this week?", "Porto", "week"), ("what is the weather going to be like tomorrow", "", "tomorrow"),
        ("what's the weather like in New York tomorrow", "New York", "tomorrow"), ("what will the weather be like tomorrow in Porto", "Porto", "tomorrow"), ("weather in São Paulo", "São Paulo", ""), ("show me the forecast for Friday", "", "friday"),
        ("tomorrow's weather", "", "tomorrow"), ("can you tell me the weather forecast for Oslo please", "Oslo", ""), ("what's the weather like outside right now", "", ""), ("weather for the weekend", "", "weekend"), ("what's the weather here", "", ""),
    ] {
        assert_eq!(w(said), Some((place.into(), when.into())), "{said}");
    }
    // a yes, advice, a comparison, or words that are about something else
    for said in ["will it rain tomorrow", "do I need a coat", "is the weather better in Rome or in Nice", "what's the weather like where Anna lives", "what's the weather in that city", "write what's the weather like to Tom", "weather app", "how's the weather and what's on my calendar", "whether he comes", "what was the weather in 1987", "the weather in Paris was lovely", "the weather in Rome ruined our trip", "weather in Oslo is what we talked about"] {
        assert_eq!(w(said), None, "{said}");
    }
}
