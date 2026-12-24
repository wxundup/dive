//! Everything Pip does by itself: what each of the small scenes looks like, and which of them fit the moment.
//! A scene only says where things should be at a time. The springs of the pose carry them there, so any scene can break into any other.
use crate::pip::{Mood, Pose};
use std::f32::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// lets go of a hand and lands on its feet
    Land,
    // small ones
    Sniff,
    Flick(f32),
    /// looks over there and back. With a mouse on the screen: at that
    Glance(f32, f32),
    Scan,
    Peer(f32),
    Nod,
    Shake,
    Wink(f32),
    // with its paws
    Wash,
    Scratch(f32),
    Wave(f32),
    Peekaboo,
    Cup(f32),
    Chin(f32),
    Brow,
    Facepalm,
    Show(f32),
    Cheer,
    // with all of it
    Yawn,
    Stretch,
    Sneeze,
    Scissor,
    Groove,
    Hop,
    Binky(f32),
    Thump,
    Droop,
    Loaf,
    Duck,
    // with something in its paws, on its nose, or around it
    Nibble,
    Butterfly(f32),
    Read,
    // at work
    Type,
    Press,
    Drum,
    Follow,
    Paint,
}
use Act::*;

const IDLE: &[Act] = &[Sniff, Flick(1.0), Glance(1.0, 0.0), Scan, Peer(1.0), Wash, Yawn, Stretch, Sneeze, Wave(1.0), Scissor, Groove, Hop, Binky(1.0), Thump, Nibble, Butterfly(1.0), Loaf, Peekaboo, Scratch(1.0)];
const BUSY: &[Act] = &[Sniff, Flick(1.0), Glance(1.0, -0.6), Scan, Chin(1.0), Read, Groove, Scissor, Scratch(1.0), Nibble];
const WORK: &[Act] = &[Sniff, Flick(1.0), Glance(1.0, -0.3), Scan, Brow, Scratch(1.0), Nod, Peer(1.0), Groove, Duck];
const THINK: &[Act] = &[Chin(1.0), Scratch(1.0), Peer(1.0), Glance(1.0, -0.8), Scissor, Sniff];
const ASK: &[Act] = &[Drum, Peer(1.0), Glance(1.0, 0.0), Wave(1.0), Flick(1.0), Duck];
const TELL: &[Act] = &[Show(1.0), Nod, Peer(1.0), Flick(1.0), Sniff, Wink(1.0)];
const HEAR: &[Act] = &[Cup(1.0), Nod, Peer(1.0), Flick(1.0), Sniff];
const OTHERS: &[Act] = &[Glance(-1.0, 0.0), Flick(1.0), Sniff, Wash, Drum, Scan];
const DONE: &[Act] = &[Hop, Binky(1.0), Cheer, Wink(1.0), Nod];
const SORRY: &[Act] = &[Shake, Facepalm, Droop];

/// What it may do by itself in this mood.
pub fn pool(mood: Mood) -> &'static [Act] {
    match mood {
        Mood::Idle => IDLE,
        Mood::Busy => BUSY,
        Mood::Work | Mood::Overwork => WORK,
        Mood::Think => THINK,
        Mood::Ask => ASK,
        Mood::Tell | Mood::Done => TELL,
        Mood::Hear => HEAR,
        Mood::Overhear => OTHERS,
        Mood::Sorry => &[Droop, Sniff, Glance(1.0, 0.4)],
        Mood::Sleep => &[],
    }
}
/// How it begins to be in this mood.
pub fn first(mood: Mood) -> &'static [Act] {
    match mood {
        Mood::Done => DONE,
        Mood::Sorry => SORRY,
        Mood::Ask => &[Peer(1.0), Cup(1.0), Wave(1.0)],
        _ => &[],
    }
}
/// What it does while a step of this kind is done.
pub fn at_work(kind: &str) -> Option<Act> {
    Some(match kind {
        "type" => Type,
        "key" | "click" | "hover" | "reflex" => Press,
        "drag" | "move" => Show(1.0),
        "research" | "search" | "read" | "url" => Read,
        "scroll" => Follow,
        "mark" | "draw" | "board" | "show" | "overlay" => Paint,
        "open" | "focus" | "aside" => Peer(1.0),
        "wait" | "when" => Drum,
        "unmark" => Wash,
        _ => return None,
    })
}

/// From 0 to 1 and back within this time, slow at both ends.
fn bump(t: f32, from: f32, to: f32) -> f32 {
    let k = ((t - from) / (to - from)).clamp(0.0, 1.0);
    (k * PI).sin().powi(2)
}
fn within(t: f32, from: f32, to: f32) -> bool {
    t >= from && t < to
}
fn shake(t: f32, to: &mut Pose) {
    let k = (1.0 - t / 480.0).clamp(0.0, 1.0);
    let v = (t / 26.0).sin() * k;
    (to.tilt, to.turn_x, to.lag) = (to.tilt + v * 15.0, to.turn_x + v * 0.8, -v * 1.1);
    if k > 0.2 {
        (to.lid, to.ear_l, to.ear_r) = (0.0, 0.05, 0.1);
    }
}
impl Pose {
    /// One paw goes there, seen from the middle of the face.
    fn paw(&mut self, side: f32, x: f32, y: f32) {
        if side < 0.0 { (self.arm_l, self.arm_lx, self.arm_ly) = (1.0, x, y) } else { (self.arm_r, self.arm_rx, self.arm_ry) = (1.0, x, y) }
    }
    fn paws_at(&mut self, x: f32, y: f32) {
        self.paw(-1.0, -x, y);
        self.paw(1.0, x, y);
    }
}
impl Act {
    /// The same to the other side.
    pub fn turned(self, side: f32) -> Act {
        match self {
            Flick(v) => Flick(v * side),
            Glance(x, y) => Glance(x * side, y),
            Peer(v) => Peer(v * side),
            Wink(v) => Wink(v * side),
            Scratch(v) => Scratch(v * side),
            Wave(v) => Wave(v * side),
            Cup(v) => Cup(v * side),
            Chin(v) => Chin(v * side),
            Show(v) => Show(v * side),
            Binky(v) => Binky(v * side),
            Butterfly(v) => Butterfly(v * side),
            other => other,
        }
    }
    /// Milliseconds.
    pub fn takes(self) -> f32 {
        match self {
            Flick(_) => 330.0,
            Press => 420.0,
            Shake => 560.0,
            Hop | Nod => 640.0,
            Land | Sniff => 900.0,
            Binky(_) => 950.0,
            Wink(_) => 1000.0,
            Thump => 1100.0,
            Cheer => 1300.0,
            Show(_) => 1400.0,
            Glance(..) | Cup(_) | Drum | Brow | Scratch(_) => 1500.0,
            Peer(_) => 1600.0,
            Yawn | Sneeze | Wave(_) => 1700.0,
            Scissor | Droop | Follow | Paint => 1800.0,
            Stretch | Facepalm | Type => 1900.0,
            Chin(_) => 2200.0,
            Wash | Scan | Peekaboo | Duck => 2300.0,
            Read => 3200.0,
            Groove => 3700.0,
            Nibble => 4600.0,
            Loaf => 5000.0,
            Butterfly(_) => 5200.0,
        }
    }
    /// Changes where everything is going at this moment, t in milliseconds. held: it holds on to the bar, which hides all below its nose.
    pub fn play(self, t: f32, to: &mut Pose, held: bool) {
        let up = if held { 7.0 } else { 0.0 }; // so that its paws are seen
        let beat = |ms: f32| (t / ms).sin();
        match self {
            Land => {
                if within(t, 60.0, 190.0) {
                    (to.squash, to.lid, to.ear_l, to.ear_r) = (0.26, 0.0, -0.3, -0.25);
                }
                if within(t, 330.0, 800.0) {
                    shake(t - 330.0, to);
                }
            }
            Sniff => {
                to.nose = beat(58.0).max(0.0) * if t < 760.0 { 1.0 } else { 0.0 };
                (to.turn_y, to.look_y) = (to.turn_y - 0.3 * bump(t, 0.0, 900.0), to.look_y - 0.2);
            }
            Flick(side) => {
                let v = if within(t, 0.0, 90.0) || within(t, 170.0, 250.0) { 0.75 } else { 0.0 };
                if side < 0.0 { to.ear_l -= v } else { to.ear_r -= v }
            }
            Glance(x, y) => if t < 1050.0 {
                // the eyes go first, the head follows
                (to.look_x, to.look_y) = (x, y);
                if t > 90.0 {
                    (to.turn_x, to.turn_y) = (x * 0.8, y * 0.7);
                }
                (to.ear_l, to.ear_r) = (to.ear_l - 0.2 * x, to.ear_r + 0.2 * x);
            },
            Scan => {
                let x = if within(t, 0.0, 750.0) { -1.0 } else if within(t, 850.0, 1750.0) { 1.0 } else { 0.0 };
                (to.look_x, to.turn_x, to.look_y, to.turn_y) = (x, x * 0.85, -0.15, -0.15);
                (to.ear_l, to.ear_r, to.bend_l) = (0.7 - x * 0.35, 0.7 + x * 0.35, 0.0);
            }
            Peer(side) => if t < 1250.0 {
                to.tilt += side * 10.0;
                to.turn_x += side * 0.2;
                to.wide = to.wide.max(0.35);
                (to.ear_l, to.ear_r) = (to.ear_l + 0.3 * side, to.ear_r - 0.3 * side);
            },
            Nod => (to.turn_y, to.lid) = (if within(t, 0.0, 140.0) || within(t, 270.0, 410.0) { 0.95 } else { -0.15 }, if within(t, 40.0, 130.0) { 0.0 } else { to.lid }),
            Shake => shake(t, to),
            Wink(side) => if within(t, 120.0, 720.0) {
                (to.wink, to.glad, to.open, to.smile) = (side, 0.0, 0.0, 1.0);
                (to.tilt, to.turn_x) = (side * 8.0, -side * 0.2);
            },
            Wash => if t < 1950.0 {
                let rub = if t > 260.0 { ((t - 260.0) / 118.0).sin() } else { 0.0 };
                to.paw(-1.0, -13.5 - rub * 2.0, 8.0 + rub * 7.0);
                to.paw(1.0, 13.5 - rub * 2.0, 8.0 - rub * 7.0);
                (to.lid, to.turn_y, to.smile, to.lift) = (0.0, 0.45, 0.4, up);
                (to.tilt, to.ear_l, to.ear_r) = (to.tilt + rub * 3.0, 0.0, 0.1);
            },
            Scratch(side) => if t < 1250.0 {
                to.paw(side, side * 26.0, -15.0 + beat(38.0) * 3.4);
                (to.tilt, to.lid, to.lift, to.smile) = (side * 9.0, 0.45, up, 0.7);
                if side < 0.0 { to.ear_l = 0.1 + beat(38.0) * 0.2 } else { to.ear_r = 0.1 + beat(38.0) * 0.2 }
            },
            Wave(side) => if t < 1400.0 {
                to.paw(side, side * (39.0 + beat(72.0) * 5.0), -5.0 - beat(72.0).abs() * 2.0);
                (to.tilt, to.smile, to.open, to.lift) = (-side * 7.0, 1.0, 0.45, up * 0.7);
                (to.ear_l, to.ear_r, to.bend_l) = (0.7, 0.75, 0.0);
            },
            Peekaboo => {
                if t < 1150.0 {
                    to.paws_at(14.5, -0.5);
                    (to.lid, to.turn_y, to.smile) = (0.0, 0.25, 0.9);
                    (to.ear_l, to.ear_r) = (-0.35, -0.3);
                } else if t < 1950.0 {
                    to.paws_at(38.0, 2.0);
                    (to.wide, to.open, to.smile, to.squash) = (0.9, 0.8, 1.0, -0.06);
                    (to.ear_l, to.ear_r, to.bend_l) = (1.0, 1.0, 0.0);
                }
                to.lift = up;
            }
            Cup(side) => if t < 1200.0 {
                to.paw(side, side * 27.0, -14.0);
                (to.tilt, to.turn_x, to.look_x) = (side * 9.0, side * 0.35, side * 0.5);
                (to.ear_l, to.ear_r, to.bend_l, to.lift) = (1.0, 1.0, 0.0, up * 0.7);
            },
            Chin(side) => if t < 1900.0 {
                to.paw(side, side * 7.0, 20.5 - beat(170.0).max(0.0) * 2.2);
                (to.look_x, to.look_y, to.turn_x, to.turn_y) = (-side * 0.7, -0.9, -side * 0.4, -0.5);
                (to.tilt, to.brow, to.lift) = (-side * 6.0, -0.35, up);
            },
            Brow => {
                if t < 950.0 {
                    let k = ((t - 220.0) / 600.0).clamp(0.0, 1.0);
                    to.paw(1.0, -12.0 + 34.0 * k, -14.0 - bump(k, 0.0, 1.0) * 3.0);
                    (to.lid, to.tilt, to.lift) = (0.35, 6.0 - 12.0 * k, up * 0.7);
                }
                (to.puff, to.open) = (if t < 950.0 { 1.0 } else { 0.0 }, if within(t, 950.0, 1250.0) { 0.35 } else { 0.0 });
            }
            Facepalm => if t < 1550.0 {
                to.paw(1.0, 6.0, -3.5);
                (to.lid, to.turn_y, to.lift) = (0.0, 0.7, up * 0.7);
                to.tilt = -6.0 + if t > 420.0 { beat(120.0) * 4.0 } else { 0.0 };
                (to.ear_l, to.ear_r) = (-0.85, -0.8);
            },
            Show(side) => if t < 1100.0 {
                to.paw(side, side * (38.0 + beat(150.0) * 1.5), 11.0);
                (to.turn_x, to.look_x, to.tilt, to.lift) = (side * 0.6, side * 0.8, side * 5.0, up * 0.7);
            },
            Cheer => {
                to.paws_at(37.0 + beat(60.0) * 2.0, -13.0);
                (to.lift, to.squash) = (up * 0.5 + 9.0 * (t / 200.0 * PI).sin().abs(), -0.05);
                (to.glad, to.open, to.ear_l, to.ear_r) = (1.0, 0.95, 1.0, 1.0);
            }
            Yawn => {
                if t < 1150.0 {
                    let k = bump(t, -250.0, 1400.0);
                    (to.open, to.lid, to.smile) = (1.15 * k, 0.0, 0.0);
                    (to.turn_y, to.ear_l, to.ear_r, to.squash) = (-0.75 * k, -0.35, -0.3, -0.07 * k);
                    if within(t, 260.0, 1050.0) {
                        to.paw(1.0, 11.0, 17.0);
                        to.lift = up;
                    }
                } else if within(t, 1230.0, 1330.0) {
                    to.lid = 0.0;
                }
            }
            Stretch => {
                if t < 620.0 {
                    (to.squash, to.lid, to.ear_l, to.ear_r, to.turn_y) = (0.24, 0.0, -0.7, -0.65, 0.4);
                } else if t < 1400.0 {
                    to.paws_at(31.0, -24.0);
                    (to.squash, to.lid, to.open, to.turn_y) = (-0.17, 0.0, 0.5, -0.5);
                    (to.ear_l, to.ear_r, to.bend_l, to.tilt) = (1.0, 1.0, 0.0, beat(130.0) * 2.5);
                } else if within(t, 1500.0, 1600.0) {
                    to.lid = 0.0;
                }
            }
            Sneeze => {
                if t < 880.0 {
                    let k = t / 880.0;
                    (to.turn_y, to.lid, to.open, to.brow) = (-0.95 * k, 0.75 - 0.6 * k, 0.55 * k, -0.7 * k);
                    (to.nose, to.lag, to.squash) = (beat(36.0).max(0.0) * k, 0.0, -0.08 * k);
                } else if t < 1020.0 {
                    (to.turn_y, to.lid, to.squash, to.open) = (1.2, 0.0, 0.2, 0.3);
                    (to.ear_l, to.ear_r, to.bend_l) = (-0.6, -0.55, 0.0);
                } else {
                    to.nose = if within(t, 1200.0, 1560.0) { beat(50.0).max(0.0) } else { 0.0 };
                    to.wide = if t < 1250.0 { 0.8 } else { 0.0 };
                }
            }
            Scissor => {
                let v = if (t / 230.0) as i32 % 2 == 0 { 1.0 } else { -1.0 };
                (to.ear_l, to.ear_r, to.bend_l) = (0.3 + v * 0.62, 0.3 - v * 0.62, 0.0);
                (to.look_x, to.look_y, to.turn_y) = (v * 0.5, -0.8, -0.3);
            }
            Groove => {
                // two sways a second, and all of it goes along
                let v = (t / 460.0 * PI).sin();
                (to.tilt, to.turn_x, to.sway) = (v * 10.0, v * 0.35, v * 3.0);
                (to.squash, to.lag) = ((t / 460.0 * PI * 2.0).cos() * 0.045 + 0.02, -v * 0.35);
                (to.glad, to.smile, to.bend_l) = (1.0, 0.9, 0.0);
                (to.tap_l, to.tap_r) = (v.max(0.0), (-v).max(0.0));
            }
            Hop => {
                match t {
                    t if t < 110.0 => (to.squash, to.ear_l, to.ear_r) = (0.17, 0.1, 0.15),
                    t if t < 330.0 => (to.lift, to.squash) = (15.0 * ((t - 110.0) / 220.0 * PI).sin().max(0.35), -0.1),
                    t if t < 440.0 => (to.squash, to.ear_l, to.ear_r) = (0.15, 0.3, 0.35),
                    _ => {}
                }
                to.tilt += if within(t, 110.0, 330.0) { 7.0 } else { 0.0 };
            }
            Binky(side) => match t {
                t if t < 140.0 => (to.squash, to.ear_l, to.ear_r, to.turn_x) = (0.22, 0.0, 0.05, -side * 0.5),
                t if t < 480.0 => {
                    let k = (t - 140.0) / 340.0;
                    (to.lift, to.squash) = (25.0 * (k * PI).sin().max(0.4), -0.13);
                    // head one way, feet the other
                    (to.sway, to.tilt, to.turn_x) = (-side * 20.0 * (k * PI).sin(), side * 20.0, side * (k * 2.0 - 1.0));
                    (to.glad, to.open, to.ear_l, to.ear_r, to.bend_l) = (1.0, 0.9, 1.0, 1.0, 0.0);
                }
                t if t < 600.0 => (to.squash, to.ear_l, to.ear_r) = (0.22, -0.2, -0.1),
                _ => {}
            },
            Thump => {
                let v = if t < 840.0 && (t % 280.0) < 130.0 { 1.0 } else { 0.0 };
                (to.stamp, to.tap_r) = (v, v);
                (to.brow, to.smile, to.look_x) = (0.5, 0.0, 0.4);
                to.squash = if t < 840.0 && within(t % 280.0, 130.0, 190.0) { 0.05 } else { 0.0 };
            }
            Droop => {
                (to.ear_l, to.ear_r, to.bend_l, to.turn_y) = (-1.0, -0.95, 0.0, 0.7);
                (to.puff, to.open) = (if within(t, 350.0, 800.0) { 1.0 } else { 0.0 }, if within(t, 800.0, 1200.0) { 0.3 } else { 0.0 });
                to.squash = if within(t, 350.0, 800.0) { -0.06 } else { 0.07 };
            }
            Loaf => if t < 4500.0 {
                (to.squash, to.lid, to.smile) = (0.17, if within(t, 1700.0, 3100.0) { 0.0 } else { 0.42 }, 0.7);
                (to.ear_l, to.ear_r, to.bend_l, to.turn_y) = (-0.6, -0.5, 0.0, 0.3);
            },
            Duck => {
                if t < 1750.0 {
                    // only its eyes come over the edge
                    to.sink = if held { 0.2 } else { 0.0 };
                    to.squash = if held { 0.0 } else { 0.22 };
                    let x = if within(t, 350.0, 850.0) { -1.0 } else if within(t, 950.0, 1500.0) { 1.0 } else { 0.0 };
                    (to.look_x, to.turn_x, to.wide) = (x, x * 0.4, 0.4);
                    (to.ear_l, to.ear_r, to.bend_l) = (0.2 - x * 0.3, 0.2 + x * 0.3, 0.0);
                } else if t < 1950.0 {
                    (to.lift, to.squash, to.open, to.ear_l, to.ear_r) = (9.0, -0.08, 0.7, 1.0, 1.0);
                }
            }
            Nibble => {
                let eats = within(t, 350.0, 3500.0);
                if t < 3700.0 {
                    to.paws_at(7.5, 19.5);
                    to.carrot = if t < 200.0 { 1.0 } else { 1.0 - 0.82 * ((t - 350.0) / 3150.0).clamp(0.0, 1.0) };
                    // bites in rows, with a look around in between
                    let bites = eats && (t % 1150.0) < 800.0;
                    (to.open, to.nose, to.puff) = (if bites { 0.1 + 0.3 * beat(34.0).max(0.0) } else { 0.0 }, if bites { beat(34.0).max(0.0) } else { 0.0 }, 0.55);
                    (to.turn_y, to.lid) = (0.2, if bites { 0.6 } else { 1.0 });
                    to.look_x = if bites { 0.0 } else { 0.7 };
                    to.lift = up;
                } else {
                    (to.glad, to.smile, to.puff) = (1.0, 1.0, if t < 4200.0 { 0.5 + 0.4 * beat(70.0) } else { 0.0 });
                }
            }
            Butterfly(side) => {
                let sits = within(t, 3250.0, 4250.0);
                let (x, y) = if sits { (0.0, 2.0) } else if t < 3250.0 {
                    let k = t / 3250.0;
                    // round and round, nearer every time
                    (side * (46.0 * (1.0 - k)) * (t / 420.0).cos(), -21.0 + 15.0 * (t / 300.0).sin() * (1.0 - k) + 16.0 * k * k)
                } else {
                    let k = (t - 4250.0) / 900.0;
                    (-side * 60.0 * k, 2.0 - 52.0 * k)
                };
                (to.fly_x, to.fly_y, to.flap) = (x, y, if sits { (t / 170.0).sin() } else { beat(24.0) });
                to.fly = if t < 4950.0 { 1.0 } else { 0.0 };
                (to.look_x, to.look_y) = ((x / 24.0).clamp(-1.0, 1.0), (y / 24.0).clamp(-1.0, 1.0));
                (to.turn_x, to.turn_y) = (to.look_x * 0.75, to.look_y * 0.7);
                (to.wide, to.open, to.bend_l) = (if sits { 1.0 } else { 0.5 }, if sits { 0.0 } else { 0.25 }, 0.0);
                (to.ear_l, to.ear_r) = (0.6, 0.65);
                if sits {
                    (to.look_x, to.look_y, to.turn_y, to.squash) = (0.0, 0.9, 0.1, 0.03);
                }
            }
            Read => if t < 2900.0 {
                let line = (t - 250.0).max(0.0) % 820.0 / 820.0;
                to.specs = 1.0;
                (to.look_x, to.look_y) = (if line < 0.86 { -0.9 + 2.1 * line } else { -0.9 }, 0.75);
                (to.turn_x, to.turn_y, to.brow) = (to.look_x * 0.3, 0.45, 0.0);
                (to.ear_l, to.ear_r) = (0.45, 0.5);
            },
            Type => if t < 1650.0 {
                // now this one, now that one, never quite even
                (to.tap_l, to.tap_r) = ((beat(41.0) + beat(97.0) * 0.6).max(0.0).min(1.0), ((t / 41.0 + 2.6).sin() + beat(73.0) * 0.6).max(0.0).min(1.0));
                (to.look_y, to.turn_y, to.brow) = (1.0, 0.7, 0.55);
                to.look_x = beat(230.0) * 0.4;
                to.squash = 0.012 * beat(41.0);
            },
            Press => {
                to.tap_r = if t < 130.0 { 1.0 } else { 0.0 };
                (to.look_x, to.look_y, to.turn_y) = (0.6, 0.9, if within(t, 130.0, 240.0) { 0.95 } else { 0.45 });
                to.squash = if within(t, 130.0, 210.0) { 0.06 } else { 0.0 };
            }
            Drum => {
                let v = t % 520.0;
                (to.tap_l, to.tap_r) = (if within(v, 0.0, 90.0) { 0.7 } else { 0.0 }, if within(v, 130.0, 220.0) { 0.7 } else { 0.0 });
                (to.look_x, to.look_y, to.turn_x, to.tilt) = (-0.7, -0.5, -0.3, -4.0);
            }
            Follow => {
                let v = t % 600.0 / 600.0;
                (to.look_y, to.turn_y) = (-0.7 + 1.7 * v, -0.3 + 0.9 * v);
                (to.ear_l, to.ear_r) = (0.5, 0.55);
            }
            Paint => if t < 1550.0 {
                to.paw(1.0, 39.0 + (t / 150.0).cos() * 5.0, 6.0 + (t / 150.0).sin() * 5.0);
                (to.look_x, to.look_y, to.turn_x, to.turn_y) = (0.9, 0.4 + (t / 150.0).sin() * 0.3, 0.55, 0.2);
                (to.tilt, to.brow, to.lift) = (5.0, 0.4, up * 0.7);
            },
        }
    }
}
