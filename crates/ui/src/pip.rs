//! Pip, the character: a rabbit whose ears show what it thinks it hears. Here is what it looks like in every mood, what it does by itself,
//! how it is carried, and how it comes and goes. A pose is plain numbers, each on a spring of its own, so anything can be interrupted.
//! acts.rs has what it does by itself, fur.rs draws it.
pub use crate::acts::Act;
pub use crate::fur::{draw_paws, draw_pip};
use crate::acts::{at_work, first, pool};
use crate::paint::{Canvas, Shot};
use dive_types::Value;
use std::f32::consts::PI;
use std::hash::{DefaultHasher, Hash, Hasher};

/// Name, fur, its shade, muzzle and belly, inner ear, and the color the controls take from it.
pub const COATS: [(&str, [u32; 5]); 7] = [
    ("apricot", [0xf0a062, 0xc96c3c, 0xfff0dc, 0xe58d78, 0xf7b27f]),
    ("oat", [0xf1e3cf, 0xcfb391, 0xfffbf4, 0xeaa796, 0xecd9bd]),
    ("butter", [0xf5cb5c, 0xd49a2c, 0xfff4d2, 0xee9f74, 0xf8cf5f]),
    ("rose", [0xf3a3b0, 0xcf6d85, 0xffe9e8, 0xdc6f86, 0xf7b0bc]),
    ("moss", [0xa3c983, 0x6f9b54, 0xf0f8df, 0xd99a86, 0xb2d694]),
    ("sky", [0x86c2ea, 0x4c8fc2, 0xeaf6ff, 0xd893a4, 0x8fcbf2]),
    ("slate", [0x8c98a9, 0x5d6a7d, 0xe4e9ef, 0xc78f92, 0xb3bfce]),
];
pub const EARS: [&str; 4] = ["paddle", "round", "pointed", "floppy"];
pub const WEARS: [&str; 4] = ["none", "headphones", "beanie", "bow"];
/// How big Pip is, how far below the top edge of the screen, and how much of it shows above the bar.
pub const SIZE: f32 = 56.0;
pub const TOP: f32 = 9.0;
pub const EDGE: f32 = 0.83;
/// Room around it for ears and shadow, and while it swings, hops or dives.
pub const PAD: f32 = 20.0;
pub const FAR: f32 = 44.0;

/// What it looks like.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub coat: String,
    pub ears: String,
    pub wear: String,
}
impl Default for Look {
    fn default() -> Look {
        Look { coat: "apricot".into(), ears: "paddle".into(), wear: "none".into() }
    }
}
impl Look {
    /// From {"coat": ..., "ears": ..., "wear": ...}. What is missing stays as it comes.
    pub fn from(v: &Value) -> Look {
        let (get, d) = (|k: &str| v.get(k).and_then(Value::as_str).map(str::to_string), Look::default());
        Look { coat: get("coat").unwrap_or(d.coat), ears: get("ears").unwrap_or(d.ears), wear: get("wear").unwrap_or(d.wear) }
    }
    pub fn colors(&self) -> [u32; 5] {
        COATS.iter().find(|c| c.0 == self.coat).unwrap_or(&COATS[0]).1
    }
    /// The color the controls take from the fur.
    pub fn accent(&self) -> u32 {
        self.colors()[4]
    }
}

/// How hard a spring pulls, and how much it is held back. What hangs loose swings past, the rest hardly does.
type Pull = (f32, f32);
const EAR: Pull = (260.0, 19.0);
const LOOSE: Pull = (150.0, 9.0);
const SWING: Pull = (90.0, 7.5);
const HEAD: Pull = (210.0, 24.0);
const EYES: Pull = (900.0, 58.0);
const LID: Pull = (2400.0, 95.0);
const FACE: Pull = (420.0, 38.0);
const JUMP: Pull = (1100.0, 60.0);
const BODY: Pull = (460.0, 26.0);
const ARM: Pull = (420.0, 29.0);

macro_rules! pose {
    ($($(#[$doc:meta])* $name:ident: $pull:ident = $rest:expr,)*) => {
        #[derive(Clone, Copy, Debug, PartialEq)]
        pub struct Pose { $($(#[$doc])* pub $name: f32,)* }
        pub const REST: Pose = Pose { $($name: $rest,)* };
        const PULLS: [Pull; [$(stringify!($name)),*].len()] = [$($pull),*];
        impl Pose {
            fn parts(&mut self) -> [&mut f32; PULLS.len()] { [$(&mut self.$name),*] }
        }
    };
}
pose! {
    /// how far each ear is raised: 1 up, 0 at rest, -1 laid back
    ear_l: EAR = 0.25,
    ear_r: EAR = 0.45,
    /// the tip folded over to the front
    bend_l: EAR = 1.0,
    bend_r: EAR = 0.0,
    /// the tips trailing behind a movement
    lag: LOOSE = 0.0,
    /// where the eyes go, and the head
    look_x: EYES = 0.0,
    look_y: EYES = 0.0,
    turn_x: HEAD = 0.0,
    turn_y: HEAD = 0.0,
    /// 1 open, 0 shut
    lid: LID = 1.0,
    wide: FACE = 0.0,
    /// eyes smiling
    glad: FACE = 0.0,
    /// 1 determined, -1 worried
    brow: FACE = 0.0,
    smile: FACE = 0.5,
    open: FACE = 0.0,
    nose: LID = 0.0,
    puff: FACE = 0.0,
    tilt: HEAD = 0.0,
    lift: JUMP = 0.0,
    /// flat above 0, stretched below
    squash: BODY = 0.0,
    /// 0: tucked away behind the head
    body: FACE = 1.0,
    paws: FACE = 0.0,
    gray: FACE = 0.0,
    /// 1: carried by the tuft on its head
    hang: FACE = 0.0,
    sway: SWING = 0.0,
    legs: SWING = 0.0,
    kick: JUMP = 0.0,
    /// one eye shut: -1 the left one, 1 the right one
    wink: LID = 0.0,
    /// paws lifted from the bar or the ground, and a foot
    tap_l: LID = 0.0,
    tap_r: LID = 0.0,
    stamp: LID = 0.0,
    /// 1: a paw is where the two numbers after it say, seen from the middle of the face
    arm_l: ARM = 0.0,
    arm_lx: ARM = -16.0,
    arm_ly: ARM = 20.0,
    arm_r: ARM = 0.0,
    arm_rx: ARM = 16.0,
    arm_ry: ARM = 20.0,
    /// a carrot, and how much of it is left. Glasses. A butterfly, where it is and its wings
    carrot: FACE = 0.0,
    specs: FACE = 0.0,
    fly: FACE = 0.0,
    fly_x: EYES = 60.0,
    fly_y: EYES = -30.0,
    flap: LID = 0.0,
    /// 1: all of it in the hole, or behind the bar
    sink: JUMP = 0.0,
    hole: FACE = 0.0,
    dizzy: LID = 0.0,
    spin: LID = 0.0,
}
impl Pose {
    /// The same for the same picture.
    pub fn key(&self, look: &Look) -> u64 {
        let mut h = DefaultHasher::new();
        let mut all = *self;
        all.parts().iter().for_each(|v| v.to_bits().hash(&mut h));
        (&look.coat, &look.ears, &look.wear).hash(&mut h);
        h.finish()
    }
    /// It reaches further than it does standing still.
    pub fn far(&self) -> bool {
        self.hang > 0.01 || self.sink > 0.01 || self.hole > 0.01 || self.lift > 4.0 || self.sway.abs() > 2.0 || self.fly > 0.01 || self.arm_l.max(self.arm_r) > 0.01
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Idle,
    /// both ears up: this is for me
    Hear,
    /// one ear up, eyes elsewhere: someone is talking, not to me
    Overhear,
    Think,
    Work,
    Overwork,
    Ask,
    Done,
    Tell,
    Sorry,
    Sleep,
    /// looks up at what it is working on in the background
    Busy,
}
impl Mood {
    pub const ALL: [Mood; 12] = [Mood::Idle, Mood::Hear, Mood::Overhear, Mood::Think, Mood::Work, Mood::Overwork, Mood::Ask, Mood::Done, Mood::Tell, Mood::Sorry, Mood::Sleep, Mood::Busy];
    pub fn pose(self) -> Pose {
        let ears = |ear_l, ear_r, bend_l, bend_r| Pose { ear_l, ear_r, bend_l, bend_r, ..REST };
        match self {
            Mood::Idle => REST,
            Mood::Hear => Pose { wide: 0.45, smile: 0.7, turn_y: -0.12, ..ears(0.95, 1.0, 0.0, 0.0) },
            Mood::Overhear => Pose { look_x: -0.9, turn_x: -0.85, turn_y: -0.1, smile: 0.1, lid: 0.85, ..ears(-0.1, 0.9, 1.0, 0.0) },
            Mood::Think => Pose { look_x: 0.7, look_y: -0.9, turn_x: 0.45, turn_y: -0.6, tilt: -5.0, smile: 0.0, brow: -0.3, ..ears(0.3, 0.8, 0.85, 0.0) },
            Mood::Work => Pose { look_x: 0.35, look_y: 0.9, turn_x: 0.3, turn_y: 0.6, brow: 0.45, smile: 0.3, ..ears(0.35, 0.6, 0.0, 0.0) },
            Mood::Overwork => Pose { look_x: 0.35, look_y: 0.9, turn_x: 0.3, turn_y: 0.6, brow: 0.45, smile: 0.3, ..ears(-0.15, 0.95, 1.0, 0.0) },
            Mood::Ask => Pose { tilt: 9.0, wide: 0.55, turn_y: -0.2, brow: -0.45, smile: 0.2, ..ears(0.95, 0.15, 0.0, 0.0) },
            Mood::Done => Pose { glad: 1.0, smile: 1.0, open: 0.62, turn_y: -0.25, ..ears(0.85, 0.95, 0.0, 0.0) },
            Mood::Tell => Pose { smile: 0.8, turn_x: 0.2, turn_y: 0.1, wide: 0.15, ..ears(0.6, 0.75, 0.0, 0.0) },
            Mood::Sorry => Pose { look_x: 0.3, look_y: 0.7, turn_x: 0.25, turn_y: 0.55, brow: -1.0, smile: -0.9, tilt: -5.0, ..ears(-0.72, -0.62, 0.0, 0.0) },
            Mood::Sleep => Pose { lid: 0.0, gray: 0.5, turn_y: 0.6, tilt: -4.0, smile: 0.1, ..ears(-1.0, -0.94, 0.0, 0.0) },
            Mood::Busy => Pose { look_x: 0.45, look_y: -0.9, turn_x: 0.35, turn_y: -0.6, ..ears(0.3, 0.6, 0.9, 0.0) },
        }
    }
}

/// A still one: for the choices in the settings, and whole for the tray.
pub fn still(x: &Canvas, size: f32, look: &Look, mood: Mood, whole: bool) {
    let s = size * 0.8;
    x.moved((size - s) / 2.0, (size - s) * if whole { 0.4 } else { 0.8 }, |x| draw_pip(x, s, &Pose { body: if whole { 1.0 } else { 0.0 }, ..mood.pose() }, look, 100.0));
}
/// The icon for the tray and of dive.exe, awake or with its eyes shut. Where there is little room, only its head, and that as large as it goes.
pub fn icon(p: &crate::paint::Paint, size: u32, look: &Look, awake: bool) -> windows::core::Result<Shot> {
    let (mood, room) = (if awake { Mood::Hear } else { Mood::Sleep }, size as f32);
    p.picture(size, size, 1.0, |x| {
        if size >= 40 {
            return still(x, room, look, mood, true);
        }
        // from the tips of its ears to its chin are 91 of 100 parts, and ears to the side are 105 wide
        let up = awake && look.ears != "floppy";
        let s = room * if up { 1.08 } else { 0.95 };
        x.moved((room - s) / 2.0, room * if up { 1.0 } else { 0.84 } - s * 0.91, |x| draw_pip(x, s, &Pose { body: 0.0, wide: if awake { 0.6 } else { 0.0 }, ..mood.pose() }, look, 100.0));
    })
}

/// Whether it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Here,
    /// out of a hole, or from behind the bar
    Coming(f64),
    Leaving(f64),
    Gone,
}
/// How long it takes to hop into its hole, in milliseconds, and to come out of it.
pub const LEAVES: f64 = 1060.0;
const COMES: f64 = 760.0;

/// What moves it, and how it stands now. It only moves while something about it changes, and does something small now and then.
pub struct Pip {
    pub pose: Pose,
    speed: [f32; PULLS.len()],
    last: f64,
    voice: f32,
    shut: f64,
    nod: f64,
    blink_at: f64,
    act: Option<(Act, f64)>,
    /// that one was asked for since the last picture
    asked: bool,
    act_at: f64,
    /// what it did last, so that nothing comes twice in a row
    did: [Option<std::mem::Discriminant<Act>>; 6],
    /// how many small things it has done since anything happened. They get rarer
    bored: u32,
    talks: f64,
    way: Way,
    carried: Option<f64>,
    /// the last times it was swung to the other side, and until when that makes it dizzy
    swung: (f32, [f64; 5]),
    dizzy: f64,
    was: Option<(Mood, Look, bool)>,
    dice: u64,
    resting: bool,
}
/// What it is to look like now.
pub struct Want<'a> {
    pub mood: Mood,
    pub look: &'a Look,
    /// holds on to the bar
    pub held: bool,
    /// how loud the voice is, 0 to 1
    pub level: f32,
    /// no movement at all: Windows is set to show none
    pub calm: bool,
    /// how fast the hand that carries it moves, in its own pixels a second
    pub speed: (f32, f32),
    /// where the mouse is from the middle of its face, and whether it is on it
    pub mouse: Option<(f32, f32, bool)>,
}
impl Pip {
    pub fn new(now: f64) -> Pip {
        let dice = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) | 1;
        Pip {
            pose: REST, speed: [0.0; PULLS.len()], last: now, voice: 0.0, shut: -1e6, nod: -1e6, blink_at: now + 2500.0, act: None, asked: false, act_at: now + 4500.0, did: [None; 6], bored: 0, talks: -1e6,
            way: Way::Here, carried: None, swung: (0.0, [-1e6; 5]), dizzy: -1e6, was: None, dice, resting: false,
        }
    }
    fn chance(&mut self) -> f64 {
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        (self.dice >> 11) as f64 / (1u64 << 53) as f64
    }
    /// What it does by chance is the same each time from here on. For tests and pictures.
    pub fn seed(&mut self, n: u64) {
        self.dice = n | 1;
    }
    pub fn does(&self) -> Option<Act> {
        self.act.map(|a| a.0)
    }
    pub fn nod(&mut self, now: f64) {
        self.nod = now;
    }
    pub fn act(&mut self, act: Act, now: f64) {
        (self.act, self.asked) = (Some((act, now)), true);
    }
    /// Its mouth moves for this long.
    pub fn talk(&mut self, now: f64, ms: f64) {
        self.talks = now + ms;
    }
    /// A step of this kind has begun.
    pub fn works(&mut self, kind: &str, now: f64) {
        match at_work(kind) {
            // one that goes on is not begun anew with every step
            Some(act) if self.act.is_some_and(|(a, since)| a == act && now - since < act.takes() as f64 * 0.6) => {}
            Some(act) => self.act(act, now),
            None => self.nod = now,
        }
    }
    /// Hops into a hole. It is gone when `gone` says so. at_once: without saying goodbye.
    pub fn leave(&mut self, now: f64, at_once: bool) {
        if matches!(self.way, Way::Leaving(_) | Way::Gone) {
            return;
        }
        let bye = match self.chance() {
            _ if at_once => None,
            d if d < 0.22 => Some((Act::Wave(1.0), 1350.0)),
            d if d < 0.36 => Some((Act::Yawn, 1400.0)),
            d if d < 0.48 => Some((Act::Stretch, 1500.0)),
            _ => None,
        };
        self.act = bye.map(|b| (b.0, now));
        self.way = Way::Leaving(now + bye.map_or(0.0, |b| b.1));
    }
    /// Not there at all, from now on.
    pub fn vanish(&mut self) {
        (self.way, self.act, self.carried) = (Way::Gone, None, None);
    }
    pub fn gone(&self) -> bool {
        self.way == Way::Gone
    }
    pub fn leaving(&self) -> bool {
        matches!(self.way, Way::Leaving(_))
    }
    /// On its way into its hole or out of it.
    pub fn travels(&self) -> bool {
        matches!(self.way, Way::Leaving(_) | Way::Coming(_))
    }
    /// Is there again: it comes up from where it is now.
    pub fn come(&mut self, now: f64, calm: bool) {
        if matches!(self.way, Way::Leaving(_) | Way::Gone) {
            if self.gone() {
                (self.pose, self.speed) = (Pose { sink: 1.0, ..REST }, [0.0; PULLS.len()]);
            }
            // called back while it still stood there, it just stays
            self.way = if calm || self.pose.sink < 0.3 { Way::Here } else { Way::Coming(now) };
        }
    }
    pub fn carry(&mut self, now: f64) {
        (self.carried, self.act, self.way, self.swung) = (Some(now), None, Way::Here, (0.0, [-1e6; 5]));
    }
    /// fell: how far it is above where it is going to stand, in shares of its size.
    pub fn drop(&mut self, now: f64, fell: f32) {
        if self.carried.take().is_some() {
            self.pose.lift += fell * 100.0;
            self.act(Act::Land, now);
        }
    }
    /// One of these that it has not just done.
    fn pick(&mut self, all: &[Act]) -> Option<Act> {
        let new: Vec<Act> = all.iter().copied().filter(|a| !self.did.contains(&Some(std::mem::discriminant(a)))).collect();
        let from = if new.is_empty() { all } else { &new };
        let (n, side) = (self.chance(), if self.chance() < 0.5 { -1.0 } else { 1.0 });
        let act = from.get((n * from.len() as f64) as usize)?.turned(side);
        // a small choice repeats sooner
        let keep = (all.len() / 2).min(self.did.len());
        self.did.rotate_right(1);
        self.did[0] = Some(std::mem::discriminant(&act));
        self.did[keep..].fill(None);
        Some(act)
    }
    /// What it does next by itself, and when.
    fn choose(&mut self, now: f64, w: &Want) {
        let quiet = matches!(w.mood, Mood::Idle | Mood::Busy);
        let act = match (self.pick(pool(w.mood)), w.mouse) {
            (Some(Act::Glance(..)), Some((x, y, _))) if quiet => Act::Glance((x / 220.0).clamp(-1.0, 1.0), (y / 180.0).clamp(-0.9, 0.9)),
            (Some(act), _) => act,
            _ => return self.act_at = f64::INFINITY,
        };
        self.act = Some((act, now));
        self.bored += 1;
        let pause = if quiet { 2500.0 + self.chance() * 4500.0 + 2500.0 * self.bored.min(12) as f64 } else { 1500.0 + self.chance() * 3000.0 + 1200.0 * self.bored.min(8) as f64 };
        self.act_at = now + act.takes() as f64 + pause;
    }
    /// Moves it on to this moment (milliseconds). None while it moves, else when it wants to move again by itself.
    pub fn step(&mut self, now: f64, w: &Want) -> Option<f64> {
        let mut to = Pose { paws: if w.held { 1.0 } else { 0.0 }, body: if w.held { 0.0 } else { 1.0 }, ..w.mood.pose() };
        let changed = self.was.as_ref().is_none_or(|(m, l, h)| *m != w.mood || l != w.look || *h != w.held);
        let before = self.was.as_ref().map(|w| w.0);
        if changed {
            self.was = Some((w.mood, w.look.clone(), w.held));
        }
        let asked = std::mem::take(&mut self.asked);
        if w.calm {
            if self.carried.is_some() {
                (to.hang, to.body, to.paws) = (1.0, 1.0, 0.0);
            }
            // on the way in or out, it is there already
            self.way = if matches!(self.way, Way::Leaving(_) | Way::Gone) { Way::Gone } else { Way::Here };
            (self.pose, self.act) = (to, None);
            return Some(f64::INFINITY);
        }
        if std::mem::take(&mut self.resting) {
            self.last = now - 8.0;
        }
        let dt = ((now - self.last) / 1000.0).clamp(0.0, 0.032) as f32;
        self.last = now;
        if changed && before != Some(w.mood) && self.carried.is_none() {
            // what came with the new mood stays, and a step is played to its end while the next one is thought about
            let at_it = |m: Mood| matches!(m, Mood::Work | Mood::Overwork | Mood::Think);
            let keeps = self.act.is_some() && (asked || before.is_some_and(at_it) && at_it(w.mood));
            self.bored = 0;
            self.act_at = now + 2200.0 + self.chance() * 2500.0;
            if !keeps {
                self.act = self.act.filter(|a| a.0 == Act::Land);
                if let Some(act) = self.pick(first(w.mood)) {
                    self.act = Some((act, now));
                }
            }
        }
        let loud = if w.mood == Mood::Hear { w.level } else { 0.0 };
        self.voice += (loud - self.voice) * (1.0 - (-dt * if loud > self.voice { 20.0 } else { 7.0 }).exp());
        let voice = self.voice;
        if w.mood == Mood::Hear {
            (to.ear_l, to.ear_r) = (0.7 + voice * 0.6, 0.8 + voice * 0.5);
            (to.lift, to.wide, to.squash) = (voice * 2.4, 0.35 + voice * 0.4, -voice * 0.04);
        }
        if w.mood == Mood::Think {
            // the ears turn like dishes, the eyes wander
            to.ear_l += (now / 300.0).sin() as f32 * 0.16;
            to.ear_r += (now / 300.0 + 1.4).sin() as f32 * 0.14;
            to.look_x += (now / 900.0).sin() as f32 * 0.35;
        }
        if now < self.talks && w.mood == Mood::Tell {
            to.open = (((now / 62.0).sin() * (now / 171.0).sin()) as f32).abs() * 0.75;
            to.turn_y += (now / 210.0).sin() as f32 * 0.12;
        }
        if let Some((x, y, true)) = w.mouse.filter(|_| matches!(w.mood, Mood::Hear | Mood::Idle) && self.carried.is_none()) {
            // it looks at the mouse that is on it
            (to.look_x, to.look_y) = ((x / 34.0).clamp(-1.0, 1.0), (y / 30.0).clamp(-1.0, 1.0));
            (to.turn_x, to.turn_y) = (to.look_x * 0.55, to.look_y * 0.45);
        }
        if now > self.act_at && self.act.is_none() && w.mood != Mood::Sleep && self.way == Way::Here && self.carried.is_none() && !(w.mood == Mood::Hear && voice > 0.02) {
            self.choose(now, w);
        }
        if let Some((act, since)) = self.act {
            if now - since < act.takes() as f64 { act.play((now - since) as f32, &mut to, w.held) } else { self.act = None }
        }
        self.come_and_go(now, w, &mut to);
        self.swing(now, w, &mut to);
        if now > self.blink_at && w.mood != Mood::Sleep {
            self.shut = now;
            // now and then twice in a row
            self.blink_at = now + if self.chance() < 0.18 { 240.0 } else { 2800.0 + self.chance() * 4200.0 };
        }
        if now - self.shut < 100.0 && to.glad == 0.0 {
            to.lid = 0.0;
        }
        if now - self.nod < 130.0 {
            (to.lift, to.turn_y) = (to.lift - 2.4, to.turn_y + 0.5);
        }
        let mut still = true;
        let steps = (dt / 0.004).ceil().max(1.0);
        for (((v, to), speed), (stiff, damp)) in self.pose.parts().into_iter().zip(to.parts()).zip(&mut self.speed).zip(PULLS) {
            for _ in 0..steps as usize {
                *speed += (stiff * (*to - *v) - damp * *speed) * dt / steps;
                *v += *speed * dt / steps;
            }
            if (*to - *v).abs() < 0.004 && speed.abs() < 0.02 {
                (*v, *speed) = (*to, 0.0);
            } else {
                still = false;
            }
        }
        self.pose.lid = self.pose.lid.clamp(0.0, 1.0);
        let hears = w.mood == Mood::Hear && (loud > 0.0 || voice > 0.004); // in silence it can stand still
        let busy = self.act.is_some() || self.carried.is_some() || matches!(self.way, Way::Coming(_) | Way::Leaving(_)) || now < self.talks && w.mood == Mood::Tell || now < self.dizzy;
        if !still || changed || hears || busy || w.mood == Mood::Think || now - self.shut < 200.0 || now - self.nod < 200.0 {
            return None;
        }
        self.resting = true;
        Some(match w.mood {
            Mood::Sleep => f64::INFINITY,
            _ => self.blink_at.min(self.act_at).max(now + 40.0),
        })
    }
    /// Down into the hole with its ears last, and up again.
    fn come_and_go(&mut self, now: f64, w: &Want, to: &mut Pose) {
        match self.way {
            Way::Leaving(since) => {
                let t = (now - since) as f32;
                (to.body, to.paws) = (1.0, 0.0);
                if t < 0.0 {
                    return; // still saying goodbye
                }
                to.hole = 1.0;
                match t {
                    // sees it, crouches
                    t if t < 230.0 => (to.look_y, to.turn_y, to.squash, to.ear_l, to.ear_r, to.bend_l) = (1.0, 0.6, if t > 90.0 { 0.2 } else { 0.0 }, 0.5, 0.6, 0.0),
                    // up, with a deep breath
                    t if t < 450.0 => {
                        to.lift = 26.0 * ((t - 230.0) / 220.0 * PI * 0.8).sin();
                        (to.squash, to.puff, to.lid, to.smile) = (-0.13, 1.0, 0.0, 0.0);
                        (to.ear_l, to.ear_r, to.bend_l) = (-0.1, 0.0, 0.0);
                    }
                    // down. The ears stream up and stay for a moment
                    t => {
                        to.sink = if t < 640.0 { 0.82 * ((t - 450.0) / 170.0).clamp(0.0, 1.0).powi(2) } else if t < 830.0 { 0.8 } else { 1.12 };
                        (to.puff, to.lid, to.bend_l, to.squash) = (1.0, 0.0, 0.0, -0.08);
                        let twitch = if (690.0..760.0).contains(&t) { 0.7 } else { 0.0 };
                        (to.ear_l, to.ear_r) = (1.0 - twitch, 1.0 + if (760.0..820.0).contains(&t) { -0.6 } else { 0.0 });
                        if t > 930.0 {
                            to.hole = 0.0;
                        }
                    }
                }
                if t as f64 >= LEAVES {
                    self.way = Way::Gone;
                }
            }
            Way::Gone => (to.sink, to.hole) = (1.12, 0.0),
            Way::Coming(since) => {
                let t = (now - since) as f32;
                if w.held {
                    // from behind the bar, ears first
                    self.pose.body = 0.0;
                    if t < 90.0 { (to.squash, to.ear_l, to.ear_r) = (-0.16, 1.0, 1.0) }
                } else {
                    to.hole = if t < 560.0 { 1.0 } else { 0.0 };
                    (to.bend_l, to.ear_l, to.ear_r) = (0.0, 0.9, 1.0);
                    match t {
                        t if t < 110.0 => to.sink = 1.12,
                        t if t < 290.0 => (to.sink, to.ear_l) = (0.8, if t > 190.0 { 0.3 } else { 1.0 }),
                        t if t < 500.0 => (to.lift, to.squash) = (24.0 * ((t - 290.0) / 210.0 * PI).sin().max(0.0), -0.12),
                        t if t < 610.0 => to.squash = 0.2,
                        _ => {}
                    }
                }
                if t as f64 > if w.held { 260.0 } else { COMES } {
                    self.way = Way::Here;
                }
            }
            Way::Here => {}
        }
    }
    /// In somebody's hand: it swings behind the hand, kicks at first, and likes it after that.
    fn swing(&mut self, now: f64, w: &Want, to: &mut Pose) {
        let (vx, vy) = w.speed;
        if now < self.dizzy {
            (to.dizzy, to.spin, to.smile) = (1.0, (now / 95.0 % 1000.0) as f32, -0.3);
            to.tilt += (now / 170.0).sin() as f32 * 7.0;
        }
        let Some(since) = self.carried else { return };
        let t = (now - since) as f32;
        if vx.abs() > 700.0 && vx.signum() != self.swung.0 {
            self.swung.0 = vx.signum();
            self.swung.1.rotate_left(1);
            self.swung.1[4] = now;
            if now - self.swung.1[0] < 1300.0 {
                self.dizzy = now + 1900.0;
            }
        }
        (to.hang, to.body, to.paws) = (1.0, 1.0, 0.0);
        (to.sway, to.legs) = ((vx * 0.034).clamp(-40.0, 40.0), (vx * 0.0019).clamp(-1.6, 1.6));
        (to.squash, to.lag) = (-0.05 - (vy.abs() * 0.00011).min(0.13), (-vx * 0.0008).clamp(-0.8, 0.8));
        let lifted = (vy * 0.0008).clamp(-0.7, 0.6);
        (to.ear_l, to.ear_r, to.bend_l, to.bend_r) = (0.15 + lifted, 0.25 + lifted, 0.0, 0.0);
        (to.look_x, to.look_y) = ((vx * 0.002).clamp(-1.0, 1.0), (vy * 0.002).clamp(-1.0, 1.0));
        (to.turn_x, to.turn_y, to.tilt) = (to.look_x * 0.5, to.look_y * 0.4, 0.0);
        if t < 750.0 {
            (to.wide, to.open, to.smile, to.brow, to.glad) = (1.0, 0.5, 0.0, -0.5, 0.0);
            to.kick = (t / 42.0).sin() * (1.0 - t / 750.0);
        } else {
            let still = vx.hypot(vy) < 60.0;
            (to.wide, to.open, to.brow, to.smile) = (0.1, if still { 0.0 } else { 0.35 }, 0.0, 0.9);
            // paddles a little now and then
            to.kick = if (t as i32 / 1300) % 2 == 1 && (t as i32 % 1300) < 420 { (t / 55.0).sin() * 0.45 } else { 0.0 };
        }
    }
}
