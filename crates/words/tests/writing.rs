//! What is said about the words on the screen, and what sounds like it but is about something else.
use dive_words::writing::{Asked, Change::*, color_of, read};

fn of(text: &str) -> Vec<dive_words::writing::Change> { read(text).unwrap_or_else(|| panic!("not understood: {text}")).changes }
fn times(text: &str) -> f64 { match &of(text)[..] { [Times(n)] => *n, other => panic!("{text}: {other:?}") } }

#[test]
fn colors_and_what_is_behind() {
    for t in ["Can you actually write that in red?", "make it red", "red please", "Okay, make the text red.", "turn your text red", "change the color to red", "change the text color to red", "in red", "make it red instead", "Could you make that text red for me?"] {
        assert_eq!(of(t), [Color("red".into())], "{t}");
    }
    assert_eq!(of("make it dark blue"), [Color("#2a5a8c".into())]);
    for t in ["white background", "make the background white", "change the background to white", "put a white background behind it", "with a white background", "give it a white background", "can you change the background color to white", "on white"] {
        assert_eq!(of(t), [Paper("white".into())], "{t}");
    }
    for t in ["no background", "without the background", "remove the background", "get rid of the background", "make the background transparent", "lose the black box"] {
        assert_eq!(of(t), [Paper("none".into())], "{t}");
    }
    assert_eq!(of("black text on a yellow background"), [Color("black".into()), Paper("yellow".into())]);
    assert_eq!(of("make it white on blue"), [Color("white".into()), Paper("blue".into())]);
}
#[test]
fn colors_by_name() {
    assert_eq!(["red", "Dark Blue", "#FF2BD6", "hot pink", "lightblue", "neon-green"].map(|t| color_of(t).unwrap()), ["red", "#2a5a8c", "#ff2bd6", "#ff2c84", "#a6d1ff", "#1cff71"]);
    for t in ["wobbly", "", "#12", "red blue", "none"] { assert_eq!(color_of(t), None, "{t}") }
}
#[test]
fn sizes() {
    let (some, much, bit) = (times("make it bigger"), times("Can you make it way bigger?"), times("a little bigger"));
    assert!(bit > 1.1 && bit < some && some < much && much < 3.0, "{bit} {some} {much}");
    for t in ["bigger", "bigger please", "make the text bigger", "make your text bigger", "even bigger", "increase the font size", "I can't read that", "that's too small", "it's way too small", "make that text larger"] { assert!(times(t) > 1.3, "{t}") }
    for t in ["smaller", "make it a bit smaller", "too big", "shrink it", "that's too big", "decrease the size"] { assert!(times(t) < 0.9, "{t}") }
    assert_eq!((times("twice as big"), times("make it three times as big"), times("50% bigger"), times("make it half the size")), (2.0, 3.0, 1.5, 0.5));
    assert_eq!(of("font size 40"), [Points(40.0)]);
    assert_eq!(of("set the size to 32"), [Points(32.0)]);
}
#[test]
fn letters_places_and_several_things_at_once() {
    assert_eq!(of("write it in handwriting"), [Font("handwriting".into())]);
    assert_eq!(of("use comic sans"), [Font("comic sans".into())]);
    assert_eq!(of("use another font"), [Font("another".into())]);
    assert_eq!(of("maybe a more playful font for that"), [Font("comic sans".into())]);
    assert_eq!(of("give it a bit more elegant font"), [Font("serif".into())]);
    assert_eq!(of("try an old-fashioned typeface"), [Font("serif".into())]);
    assert_eq!(of("another font for that please"), [Font("another".into())]);
    assert_eq!(read("a less silly font"), None, "there is more than one answer to that");
    assert_eq!(of("change the font to georgia"), [Font("georgia".into())]);
    assert_eq!(of("in the old english text font"), [Font("old english text".into())]);
    assert_eq!(of("make it bold"), [Bold(true)]);
    assert_eq!(of("not bold"), [Bold(false)]);
    assert_eq!(of("underline it"), [Underline(true)]);
    assert_eq!(of("bold and italic"), [Bold(true), Italic(true)]);
    assert_eq!(of("put it on the left"), [Side("left".into())]);
    assert_eq!(of("move that to the top right corner of the screen"), [Side("top right".into())]);
    assert_eq!(of("put it in the middle"), [Side("middle".into())]);
    assert_eq!(of("put it here"), [Here]);
    assert_eq!(of("move it out of the way"), [Elsewhere]);
    assert!(matches!(of("move it up a bit")[..], [Nudge(x, y)] if x == 0.0 && y < 0.0));
    assert!(matches!(of("Make it big and red with a white background")[..], [Times(_), Color(_), Paper(_)]));
    assert!(matches!(of("bigger, bold and in green")[..], [Times(_), Bold(true), Color(_)]));
}
#[test]
fn away_back_and_always() {
    for t in ["Okay, nice. Get rid of that.", "clear that", "wipe it", "hide the text", "take that away", "clear the screen", "take it off the screen", "get rid of the text", "remove your text", "you can take the list down", "so that can go now", "that list can come down", "okay I'm back so that can go", "Okay, I've bought all of it, you can take the list down.", "I'm done with that. Get rid of it."] { assert_eq!(of(t), [Off], "{t}") }
    for t in ["bring it back", "write that again", "what did you say", "show me that again"] { assert_eq!(of(t), [Back], "{t}") }
    for t in ["back to normal", "go back to the usual text", "normal again", "reset it", "reset your text"] { assert_eq!(of(t), [Normal], "{t}") }
    for t in ["always write in red", "write in red from now on", "write your answers in red", "from now on make your text red", "write in red"] { assert!(read(t).unwrap().always, "{t}") }
    for t in ["write that in red", "make it red", "make your text red"] { assert!(!read(t).unwrap().always, "{t}") }
    assert_eq!(read("Always write bigger").unwrap(), Asked { changes: vec![Times(1.55)], named: false, always: true });
    assert!(read("make your text bigger").unwrap().named && !read("make it bigger").unwrap().named);
    assert!(read("clear the screen").unwrap().named && !read("get rid of that").unwrap().named);
}
#[test]
fn everything_else_is_left_to_the_model() {
    for t in ["make the window bigger", "make the logo red", "open the red folder", "write a poem in red", "delete that", "remove it", "delete that email", "turn it up", "make it louder", "put it in the bin", "move it to the archive", "write hello in big letters", "get rid of that tab", "close it", "move that file to the left folder", "bold the first line", "make the heading bigger", "change the background of my desktop", "highlight it in yellow and send it", "scroll down", "go back", "what did you find", "turn the volume down", "remove the background from this photo", "", "and", "it", "okay nice", "write that down", "make it a table", "color the cells red", "move the mouse to the left", "the red one", "put the red one on the left", "bigger picture please", "what about the green lamp", "I'm back, so open the door", "I've sent it, and that can go in the bin", "I'm cold, make it red"] {
        assert_eq!(read(t), None, "{t}");
    }
}
