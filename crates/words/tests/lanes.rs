//! Said while a task runs: whose is it?
use dive_words::lanes::{asks_model, belongs, follows, wants_mouse};

const TASK: &str = "fill in the order form with the addresses from my contacts list";

#[test]
fn questions_drawings_and_other_things_go_beside_the_task() {
    let mut wrong = vec![];
    for text in [
        "what model are you", "what AI model are you using?", "which model is this", "are you claude or chatgpt", "hey what's the capital of Peru", "wait, what does that button do", "how do I freeze a row in Excel", "who wrote this article",
        "what are you doing right now", "are you still doing it", "how far are you", "how's it going", "so how long will that take", "did that work", "can you see my screen", "do you know what time it is",
        "circle the save button", "draw an arrow to the total", "can you highlight the date on the screen", "draw on my screen how photosynthesis works", "show me where the settings are", "underline the second paragraph", "please mark the cheapest one", "could you point at the menu",
        "put a circle around the price", "clear the drawings", "take that circle away", "erase it",
        "open Spotify", "pause the music", "turn the volume down", "also open the calculator", "and pause the music", "search for flights to Rome", "remind me at five to call Ann", "set a timer for ten minutes", "tell me a joke", "explain what a mutex is", "and what's fifteen percent of eighty",
        "okay so meanwhile look up the weather in Oslo", "by the way what's my next meeting", "also, tell me what this error means", "can you open the downloads folder", "i want you to open notepad", "translate this page into German", "actually what does VAT mean", "real quick, how many cups are in a liter",
    ] {
        if belongs(text, TASK, true, false) { wrong.push(text) }
    }
    assert!(wrong.is_empty(), "put into the task: {wrong:#?}");
}
#[test]
fn what_is_about_the_task_goes_to_the_task() {
    let mut wrong = vec![];
    for text in [
        "stop", "no the other one", "wait not that one", "actually use the work address", "sorry I meant the blue one", "instead put Ann there", "don't fill in the phone number",
        "and then send it", "then close the window", "after that tell me the total", "when you're done save it as a PDF", "and then tell me how many there were", "once it's done open the folder", "at the end check the spelling",
        "make it blue", "use the second address", "the third one", "call it Report", "in the notes field write urgent", "and the phone number as well", "with the country in capital letters", "also add my own address", "can you also add Ann", "a bit bigger", "do it again", "the same for the others",
        "keep going", "go on", "yes", "leave the last one out", "skip the empty ones", "put it in the second column", "change the city to Rome", "only the ones from Berlin",
        "click save", "scroll down", "press enter", "type hello", "select all", "save it",
    ] {
        if !belongs(text, TASK, true, false) { wrong.push(text) }
    }
    assert!(wrong.is_empty(), "kept from the task: {wrong:#?}");
}
#[test]
fn their_own_window_is_not_the_tasks() {
    for text in ["scroll down", "click save", "copy that", "close this tab", "undo"] {
        assert!(!belongs(text, TASK, false, false), "{text}");
        assert!(belongs(text, TASK, true, false), "{text}");
    }
    assert!(belongs("then click save", TASK, false, false));
}
#[test]
fn a_drawing_task_takes_more_to_draw() {
    assert!(belongs("draw an arrow from the first box to the second", "draw a flow chart of the login in Excalidraw", true, false));
    assert!(!belongs("draw an arrow to the total", TASK, true, false));
}
#[test]
fn one_breath_is_one_order() {
    // "fill in the form" ... "and open the second page": said on at once, it goes on; a while later it is something else
    assert!(belongs("and open the second page", TASK, true, true));
    assert!(!belongs("and open Spotify", TASK, true, false));
}
#[test]
fn which_model_needs_no_model() {
    for text in ["what model are you", "What AI model are you using?", "hey, which model is this", "what model is it", "are you claude", "are you ChatGPT or Claude?", "are you using haiku", "who made you", "what's your model", "which llm do you use", "what model are you running on right now", "what model"] {
        assert!(asks_model(text), "{text}");
    }
    for text in ["what model of car is this", "which model is cheaper", "what model numbers are in the table", "are you done", "what is this", "are you claude enough to write a poem about the sea and the wind and the rain", "open the model", "what ai tools are there"] {
        assert!(!asks_model(text), "{text}");
    }
}
#[test]
fn the_mouse_is_theirs() {
    for text in ["give me my mouse back", "let me use the mouse", "I need my mouse", "stop using my mouse", "leave my mouse alone", "don't touch my mouse and keyboard", "hey, let go of the mouse", "do it without my mouse", "I want my keyboard back"] {
        assert!(wants_mouse(text), "{text}");
    }
    for text in ["search for a wireless mouse", "I need a new mouse", "what mouse should I buy", "move the mouse to the left", "click the mouse picture"] {
        assert!(!wants_mouse(text), "{text}");
    }
}
#[test]
fn goes_on_with_the_last_thing() {
    for text in ["no the other one", "make it red", "and the date too", "a bit bigger", "the second one", "sorry I meant the total", "again"] {
        assert!(follows(text, "circle the save button"), "{text}");
    }
    for text in ["what does that mean", "and pause the music", "then send it", "stop", "open the calculator", "how far are you"] {
        assert!(!follows(text, "circle the save button"), "{text}");
    }
}
