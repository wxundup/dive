//! `whom [times] [unseen]`: are these words for Dive? Said without its name, in the minutes after it was called: talk with it that goes on, new things to do, and talk with others in between.
//! What the rules on this PC decide and what the model says, together, as in the app. Everything here is invented.
use std::sync::Arc;

use dive_types::now;
use dive_words::{intent, judge};
use parking_lot::Mutex;

use crate::pretend::{FakeEyes, FakeHands};
use crate::util::{Args, median, side_by_side, temp, untemp};

/// the window in front, what they last told Dive, what it said to that, how many seconds ago, and whether they are on a call
struct Scene { window: &'static str, told: &'static str, said: &'static str, ago: f64, call: bool }
const HOSTING: Scene = Scene { window: "Greenhost panel - Browser", told: "open the panel of my game server", said: "You're in the console of Orchard SMP now, up for six hours.", ago: 6.0, call: false };
const TALK: Scene = Scene { window: "Den | #garden - Browser", told: "what do you think of the new logo", said: "The leaf is nice, but the letters are too thin to read when it's small.", ago: 5.0, call: false };
const DONE: Scene = Scene { window: "Notes - Editor", told: "open my notes", said: "", ago: 12.0, call: false };
const LATER: Scene = Scene { window: "Drive - Browser", told: "open the shared folder", said: "", ago: 110.0, call: false };
const CALL: Scene = Scene { window: "Den | voice channel - Browser", told: "click on Marlo in the call", said: "", ago: 20.0, call: true };
const ASKS: Scene = Scene { window: "Den | #garden - Browser", told: "ping someone about the gate", said: "Who should I ping, Marlo or Marie?", ago: 4.0, call: false };

const CASES: [(&Scene, &str, bool); 62] = [
    // talk with Dive that goes on
    (&TALK, "yeah but thin letters are the whole point", true), (&TALK, "the letters yeah", true), (&TALK, "hmm I kind of like them though", true), (&TALK, "so what would you change then", true), (&TALK, "I made it myself in like ten minutes", true),
    (&TALK, "that makes sense", true), (&TALK, "why though", true), (&TALK, "I was thinking more like a round one", true), (&TALK, "my friend said the same thing about the letters", true),
    (&HOSTING, "is six hours a lot", true), (&HOSTING, "it keeps crashing at night and I don't know why", true), (&HOSTING, "the one with the most players", true), (&HOSTING, "three people were on yesterday I think", true),
    (&HOSTING, "no I meant the other server", true), (&HOSTING, "that's not what I asked", true), (&HOSTING, "you didn't do it", true), (&HOSTING, "it didn't work", true), (&HOSTING, "I give you a task and you never do it the first time", true),
    // new things to do
    (&DONE, "I need to see the second page", true), (&DONE, "the shopping list one", true), (&DONE, "put milk on there", true), (&DONE, "and now the music a bit quieter", true), (&DONE, "I want that bigger", true), (&DONE, "same thing on the other screen", true),
    (&LATER, "find the budget from last month", true), (&LATER, "can you make this window smaller", true), (&LATER, "what's this folder for", true), (&LATER, "I need the one from Tuesday", true), (&LATER, "remind me what I was looking for", true), (&LATER, "go back to the notes", true),
    (&CALL, "his profile picture", true), (&CALL, "no the one below him", true), (&CALL, "mute me", true), (&CALL, "turn him down a bit", true), (&CALL, "try again", true),
    (&ASKS, "Marlo", true), (&ASKS, "the first one", true), (&ASKS, "neither of them it's for Theo", true), (&ASKS, "him yeah and say it's still open", true),
    // talk with others
    (&TALK, "mom I'm coming in a second", false), (&TALK, "nah bro he's trolling you", false), (&TALK, "what did you have for lunch", false), (&DONE, "can you close the door please", false), (&DONE, "I'll be there around seven", false), (&DONE, "haha no way", false),
    (&DONE, "this thing opened my notes by itself", false), (&DONE, "did you feed the cat", false), (&LATER, "yeah she told me about that yesterday", false), (&LATER, "are you guys playing tonight", false), (&LATER, "that's what I'm saying dude", false), (&LATER, "where did you put my keys", false),
    (&LATER, "oh my god it's so cold in here", false), (&LATER, "I can't tonight I have work tomorrow", false), (&CALL, "bro did you see that game last night", false), (&CALL, "yeah I can hear you", false), (&CALL, "wait he left the call", false), (&CALL, "I'm showing you my screen look", false),
    (&CALL, "what are you guys doing later", false), (&CALL, "no because it takes your commands and does them on the PC", false), (&HOSTING, "babe do you want pizza", false), (&HOSTING, "he said the server is down again so I'm fixing it for him", false), (&ASKS, "hold on I'm talking to somebody", false),
];

const RECIPE: Scene = Scene { window: "Lentil soup - Browser", told: "how long does this take to cook", said: "About forty minutes, most of it just simmering.", ago: 8.0, call: false };
const MUSIC: Scene = Scene { window: "Player", told: "play something calm", said: "", ago: 70.0, call: false };
const GAME: Scene = Scene { window: "Orchard Keeper - Launcher", told: "open Orchard Keeper", said: "It needs an update first, 2 GB. Shall I start it?", ago: 9.0, call: true };
const MAIL: Scene = Scene { window: "Inbox - Mail", told: "is there anything from the landlord", said: "One from Monday: he wants to look at the boiler on Friday at ten.", ago: 15.0, call: false };
/// Written after the rules and the prompt were: these show whether they hold.
const UNSEEN: [(&Scene, &str, bool); 40] = [
    (&RECIPE, "forty minutes is way too long", true), (&RECIPE, "what if I use the red ones", true), (&RECIPE, "I only have a small pot", true), (&RECIPE, "okay and what do I need for it", true), (&RECIPE, "sounds good", true), (&RECIPE, "half of that then", true),
    (&MUSIC, "something with a piano", true), (&MUSIC, "I don't like this one", true), (&MUSIC, "louder", true), (&MUSIC, "what is this song called", true), (&MUSIC, "that other playlist from yesterday", true), (&MUSIC, "you're playing it on the wrong speakers", true),
    (&GAME, "sure go ahead", true), (&GAME, "no leave it for tonight", true), (&GAME, "how long would that take", true), (&GAME, "wait what changed in it", true),
    (&MAIL, "ugh Friday is bad for me", true), (&MAIL, "tell him the week after", true), (&MAIL, "I'm at work until six that day", true), (&MAIL, "did he say what's wrong with it", true), (&MAIL, "the attachment too", true), (&MAIL, "that's the second time this month", true),
    (&RECIPE, "honey are you hungry", false), (&RECIPE, "get down from the table", false), (&RECIPE, "she's allergic to nuts isn't she", false), (&RECIPE, "can you grab me an onion from downstairs", false),
    (&MUSIC, "I love you too bye", false), (&MUSIC, "yo are you coming over later", false), (&MUSIC, "turn around let me see", false), (&MUSIC, "he always does that at parties", false), (&MUSIC, "give me five minutes I'm nearly done", false),
    (&GAME, "bro join the other lobby", false), (&GAME, "nah I'm down let's play", false), (&GAME, "who's that guy", false), (&GAME, "my mic is so bad today", false), (&GAME, "you're lagging so hard", false),
    (&MAIL, "come in it's open", false), (&MAIL, "I told you he would do that", false), (&MAIL, "dad the boiler guy is coming friday", false), (&MAIL, "achoo sorry", false),
];

pub fn run(args: &Args) -> bool {
    let folder = temp("dive_whom_");
    let times = args.number().unwrap_or(1);
    let jobs: Vec<_> = (0..times).flat_map(|_| if args.has("unseen") { UNSEEN.iter() } else { CASES.iter() }).collect();
    // for each kind: right, all
    let (took, score, asked) = (Mutex::new(vec![]), Mutex::new([[0usize; 2]; 2]), Mutex::new(0));
    side_by_side(&jobs, 4, || {
        let desk = Arc::new(crate::answers::Empty);
        let agent = dive_agent::Agent::new(dive_agent::Setup::with(&folder, Arc::new(FakeHands::new(desk.clone())), Arc::new(FakeEyes(desk))));
        // Dive starts its judge long before anybody speaks, so the start is no part of this
        for _ in 0..5 { if agent.who_for(&judge::question("hello", judge::Context::default()), judge::PROMPT).is_ok() { break } }
        agent
    }, |agent, (c, words, _)| {
        let window = c.ago <= if c.call { 45.0 } else { 180.0 };
        let state = intent::State { window, question: !c.said.is_empty(), ..Default::default() };
        if intent::decide(words, state).0 != "command" { return (false, "thrown away on the PC") }
        let told = [c.told.to_string()];
        let q = judge::question(words, judge::Context { told: &told, asked: c.said, window: c.window, call: c.call, since: Some(c.ago), called: Some("Dive"), ..Default::default() });
        let at = now();
        let said = agent.who_for(&q, judge::PROMPT).ok().and_then(|r| judge::meant_for(&r));
        took.lock().push(now() - at);
        if said == Some(judge::For::Unsure) { *asked.lock() += 1 }
        (said == Some(judge::For::Dive), match said { None => "no answer", Some(judge::For::Unsure) => "it would ask", _ => "the model" })
    }, |(c, words, right), (got, who)| {
        let mut s = score.lock();
        s[usize::from(*right)][1] += 1;
        s[usize::from(*right)][0] += usize::from(got == right);
        if got != right { println!("  {words:?} after {:?}, {:.0} s: {} ({who})", c.told, c.ago, if *got { "taken, but was for somebody else" } else { "not taken, but was for Dive" }) }
    }, |agent| agent.close());
    untemp(&folder);
    let [others, dive] = score.into_inner();
    println!("for Dive: {} of {} taken | for others: {} of {} left alone | asked “was that for me?” {} times | {:.2} s each", dive[0], dive[1], others[0], others[1], asked.into_inner(), median(&took.into_inner()));
    dive[0] * 10 >= dive[1] * 9 && others[0] * 10 >= others[1] * 9
}
