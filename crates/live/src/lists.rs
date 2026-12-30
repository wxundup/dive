//! `lists [times] [only=words] [unseen | said] [told]`: people who talk without a stop while Dive is to begin with what is finished. Each sentence comes word by word, as fast as somebody speaks.
//! `|` marks where one thing is finished, and a cut anywhere else is wrong. Everything here is invented.
use std::sync::Arc;
use std::time::Duration;

use dive_types::now;
use dive_words::list;
use parking_lot::Mutex;

use crate::pretend::{FakeEyes, FakeHands};
use crate::util::{Args, median, side_by_side, temp, untemp};

/// words in a second
const PACE: f64 = 2.8;

/// the lists of bench/work/lists.json, which are also carried out for real
const SAID: [(&str, &str); 9] = [
    ("Practice Manager", "Mrs Porter's just walked in with the cat, | the Dunmores are sick of getting texts from us about jabs, so stop those, | oh and we're nearly out of the flea stuff for dogs, get another twenty in"),
    ("Practice Manager", "Mr Rao's just handed me forty eight quid in notes for the dog, | Harriet tapped their card for the rabbit's one, | and Duke's been on the scales, thirty four point six kilos, stick that on their record"),
    ("Kestrel KN-9", "it's coming out really stiff, loosen it off to about seven, | I want the picture facing the other way, like you'd see it in a mirror, | and make it knock itself off when it gets to row one fifty"),
    ("Kestrel KN-9", "the baby's asleep next door so this thing mustn't make a sound, | the scarf should look like it's snowing on it, | and stop it by itself at row one fifty"),
    ("Desk 3", "the cloth at the back should be blue instead of the pink, | we won't need the changeover one any more, get rid of it, | and make the fades between them nice and slow, the slowest one"),
    ("LoftBook", "Slate Queen never made it home off that race, gone, take them off the books, | Harbour Jack's wing has come right, mark them as fit again, | and put Copper Duke and Miss Ashby together in box four"),
    ("Kiln 2", "open the vent right up, | nobody's going to be here when it finishes so I don't want it buzzing, | and the slow bisque should start itself at ten o'clock tonight"),
    ("Kestrel KN-9", "loosen it off to about seven, no, make that eight, | and I want the picture mirrored, | and it should stop by itself at row one twenty"),
    ("Practice Manager", "Duke's just been on the scales, thirty three, no sorry, thirty four point six kilos, put that on their record, | and Mrs Porter's here with the cat, | and get another twenty of the flea stuff for dogs"),
];
const CASES: [(&str, &str); 34] = [
    ("Signwright - Orders", "Juniper Hall want two A-frame signs, one for the car park and one for the gate, | and Ollie's moved their fitting to three o'clock, | oh and we're nearly out of the blue vinyl"),
    ("Signwright - Orders", "the bakery rang, they want their sign a bit smaller, sixty by forty, | and the invoice for the gym never went out"),
    ("Practice Manager", "Rex isn't coming on Friday, | Mabel needs a repeat of her drops, the small bottle, | and the Dunmores have a new phone number, it's 0412 55 91"),
    ("Practice Manager", "so the thing with Bella is she had the wrong weight in, it's eleven kilos not seventeen, | and can you book her back in for two weeks' time"),
    ("Quayside Inn - Front desk", "room four's checked out, | room nine wants a late breakfast tomorrow, about ten, | and there's a leak in twelve so take that one off"),
    ("Quayside Inn - Front desk", "the Okafors are staying two more nights | and they'd like the cot as well"),
    ("Verdant controller", "the orchids are getting scorched, | the seedlings want a bit more water, maybe five minutes more, | and it's minus four tonight so shut the vents"),
    ("Class 4B - Register", "Noor's got the dentist, | Leo's just walked in, | and Ivy is ill till Wednesday, their mum rang"),
    ("Inbox - Mail", "I need the invoice from Halvorsen, the October one, | and after that tell Priya I'm running ten minutes late"),
    ("Notes - Editor", "add milk, eggs, a bag of flour and two lemons to the list"),
    ("Notes - Editor", "put down milk and eggs | and then make the whole thing bigger | and turn the background off"),
    ("Player", "something calm please, with a piano, not too loud, | and dim the screen a bit"),
    ("Settings", "make the text larger, | turn off the notifications till five | and I want the dark look"),
    ("Kestrel KN-9", "I want it mirrored, | and the background should be the other colour, | and then start it at row ten"),
    ("Kiln 2 - firing", "when it reaches twelve hundred hold it there for fifteen minutes and then let it cool slowly"),
    ("Kiln 2 - firing", "Jonas has moved out so that shelf's free, | Priya's bowls go in kiln one, | and hold it at the top ten minutes longer"),
    ("Budget - Sheet", "in the budget rent is twelve fifty now, | food went up to four hundred | and the gym's gone, I quit"),
    ("Budget - Sheet", "I was thinking about the numbers from last month and I think there's something off with the travel one, it should be three hundred"),
    ("Calendar", "lunch with Theo on Thursday at one, the place by the river, | and the dentist moves to the ninth"),
    ("Calendar", "book the small room for Monday from ten to eleven for me and Lena and one from the design team"),
    ("Calendar", "move the standup to nine, no, half past nine, | and invite Omar"),
    ("Shop - Browser", "two of the green mugs, one of the blue ones and the big teapot"),
    ("Shop - Browser", "I'd like the green one in medium | and see if there's a code for free delivery"),
    ("Files", "rename the first one to spring draft, | the second one's called autumn | and get rid of the copies"),
    ("Files", "all the pictures from Saturday, the ones with the dog, put them in a folder called Biscuit"),
    ("Den | #garden", "tell Marlo the gate code is four four one nine and that the hose is behind the shed"),
    ("Den | #garden", "Marie wants to know when we start, say ten, | and the picture Theo posted, save that"),
    ("Slides", "the title's too long, cut it down to Harvest, | swap slide two and three, | and the chart on the last one wants a bigger legend"),
    ("Slides", "if there's a slide about costs left take it out, | the logo goes in the corner, top right, | and add one at the end that says thank you"),
    ("Studio mixer", "bring the vocals up, the drums down a touch, | and there's a hum on channel six"),
    ("Pigeon loft - Stud book", "Blue Lady's laid, two eggs, on Sunday, | Old Tom has a ring now, GB 26 41190, | and the grizzle went to Harker's for sixty"),
    ("Pigeon loft - Stud book", "you know what the thing is with these birds, they never do what you want, anyway | pair Duchess with the red cock"),
    ("Desktop", "open the browser | and go to the weather for Bergen, | and put my notes next to it"),
    ("Desktop", "can you see how much space is left on the drive, | and while you're at it empty the bin"),
];
/// Written after the prompt was: these show whether it holds.
const UNSEEN: [(&str, &str); 22] = [
    ("Boatyard - Slips", "Merriweather's come off the slip, | the Kittiwake needs antifouling, two coats, the red, | and someone's parked a trailer in bay six"),
    ("Boatyard - Slips", "the crane's broken so nothing gets lifted before Thursday, | and Mr Dahl has paid"),
    ("Library desk", "Mrs Pell brought back three of hers, not the atlas though, | the heating book's gone missing | and keep the new one about bees for me"),
    ("Library desk", "extend everything Amir has by a week or if you can two weeks"),
    ("Museum control", "gallery three's too warm, | the lamp over the coins has gone, | and shut the east door at four today not five"),
    ("Lights - Show", "a bit more on the singer, the warm one, | take the back down to half, | and when she stops everything goes blue"),
    ("Lights - Show", "cue seven's late, like two seconds late, | and eight should fade not snap"),
    ("Mail", "write to Nora that the parts are here and she can come any day before six except Wednesday"),
    ("Mail", "the one from the bank can go, | flag the one from school, | and what did Henrik want"),
    ("Recipe box", "double everything, | swap the butter for oil | and give me a list of what I need to buy"),
    ("Recipe box", "it's for six people, two of them don't eat meat, one has a nut thing, so find something that works for all of them"),
    ("Timetable", "Miss Farrow's off sick so Mr Lund takes year five, | the hall's booked on Tuesday, | and swimming's cancelled till March"),
    ("Timetable", "maths goes to second period, wait, third period, | and art's in the big room now"),
    ("Garage jobs", "the Volvo's done, | the van needs a new battery, the big one, | ring the owner of the green Fiat"),
    ("Garage jobs", "put four hours on the Volvo, two for me and two for Sam"),
    ("Editor", "cut the bit about the storm, | the second paragraph reads a bit stiff, | and call it The Long Winter"),
    ("Editor", "what I'm trying to say here is that people don't read the label, so make that sound nicer"),
    ("Photos", "straighten it, | a bit warmer, | and lose the guy on the left"),
    ("Hive log", "hive two swarmed yesterday, about noon, | I put a super on four | and three's got mites, not many"),
    ("Hive log", "hive one, eight frames of brood, calm, no queen seen, but there were eggs"),
    ("Taxi desk", "car nine's free, | the lady at the station is waiting for one, she has a wheelchair, | and tell seven to take a break"),
    ("Desktop", "take a picture of this and send it to, hang on, no just save it, | then close all of these"),
];

struct Cut { at: usize, when: f64, by: &'static str }

pub fn run(args: &Args) -> bool {
    let (folder, only, told) = (temp("dive_lists_"), args.value("only"), args.has("told"));
    let all: &[(&str, &str)] = if args.has("unseen") { &UNSEEN } else if args.has("said") { &SAID } else { &CASES };
    let jobs: Vec<_> = (0..args.number().unwrap_or(1)).flat_map(|_| all.iter()).filter(|c| only.is_empty() || c.1.contains(&only)).collect();
    let (took, late, sums) = (Mutex::new(vec![]), Mutex::new(vec![]), Mutex::new([0usize; 5]));
    side_by_side(&jobs, 4, || {
        let desk = Arc::new(crate::answers::Empty);
        let agent = dive_agent::Agent::new(dive_agent::Setup::with(&folder, Arc::new(FakeHands::new(desk.clone())), Arc::new(FakeEyes(desk))));
        for _ in 0..5 { if agent.who_for("1: open the notes\n2 (still being said): and then", list::PROMPT).is_ok() { break } }
        agent
    }, |agent, (window, text)| {
        let (mut words, mut ends) = (vec![], vec![]);
        for w in text.split_whitespace() { if w == "|" { ends.push(words.len()) } else { words.push(w.to_string()) } }
        let began = now();
        let state = Mutex::new((0usize, Vec::<Cut>::new(), false, 0usize)); // from here on, the cuts, somebody is asking, an end that waits for more words
        std::thread::scope(|s| {
            let (mut asked, mut last) = ((vec![], 0), 0.0);
            for n in 1..=words.len() {
                std::thread::sleep(Duration::from_secs_f64((n as f64 / PACE - (now() - began)).max(0.0)));
                let (so_far, upto) = (words[..n].to_vec(), state.lock().0);
                let pause = ends.iter().copied().filter(|e| *e <= n).max().unwrap_or(0); // there they take a breath
                let end = list::by_rules(&so_far, upto, pause, true);
                {
                    let mut st = state.lock();
                    if st.0 == upto && let Some(end) = list::settled(&so_far, upto, pause, st.3) {
                        (st.0, st.3) = (end, 0);
                        st.1.push(Cut { at: end, when: now() - began, by: "model" });
                        continue;
                    }
                }
                if end > 0 {
                    let mut st = state.lock();
                    if st.0 == upto { st.0 = end; st.1.push(Cut { at: end, when: now() - began, by: "rule" }) }
                    continue;
                }
                let cuts = list::cuts(&so_far, upto, pause);
                if state.lock().2 || now() - last < list::APART || !list::news(&asked, &cuts, n) || !list::asks(&so_far, upto, &cuts) { continue }
                (asked, last) = ((cuts.clone(), n), now());
                state.lock().2 = true;
                let (q, state, took, agent) = (list::question(&so_far, upto, &cuts, window, &so_far[..upto].join(" ")), &state, &took, &agent);
                s.spawn(move || {
                    let at = now();
                    let reply = agent.who_for(&q, list::PROMPT);
                    let got = reply.as_ref().ok().and_then(|r| list::finished(r, &cuts));
                    took.lock().push(now() - at);
                    if told { println!("{:5.1} to {:4.1} {} => {reply:?} so {got:?}", at - began, now() - began, q.replace('\n', " / ")) }
                    let mut st = state.lock();
                    st.2 = false;
                    if let Some(end) = got && st.0 == upto { st.3 = end } // the next word shows whether it holds
                });
            }
        });
        (state.into_inner().1, ends, words)
    }, |(_, text), (cuts, ends, words)| {
        let mut s = sums.lock();
        let of = |a: usize, b: usize| words[a..b].join(" ");
        let wrong: Vec<_> = cuts.iter().filter(|c| !ends.contains(&c.at)).collect();
        // an end that was passed over but came with a later cut is a batch, and fine
        let missed = ends.iter().filter(|e| !cuts.iter().any(|c| c.at >= **e)).count();
        s[0] += ends.len();
        s[1] += ends.len() - missed;
        s[2] += wrong.len();
        s[3] += usize::from(wrong.is_empty());
        s[4] += 1;
        let mut late = late.lock();
        for e in ends { if let Some(c) = cuts.iter().find(|c| c.at >= *e) { late.push(c.when - *e as f64 / PACE) } }
        for w in &wrong { println!("  wrong cut ({}) after {:?}, before {:?}", w.by, of(w.at.saturating_sub(6), w.at), of(w.at, (w.at + 5).min(words.len()))) }
        if missed > 0 { println!("  {missed} not begun early: {text}") }
    }, |agent| agent.close());
    untemp(&folder);
    let [ends, begun, wrong, clean, sentences] = sums.into_inner();
    println!("{begun} of {ends} finished things begun while they still talked, {:.2} s after their last word | {wrong} wrong cuts, {clean} of {sentences} sentences without one | an answer takes {:.2} s", median(&late.into_inner()), median(&took.into_inner()));
   
    wrong == 0
}
