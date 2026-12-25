//! What the core reports, as the shape tells it: its moods, the words it writes on the side, the pictures, and the question next to its button.
use dive_glass::cues::Cue;
use dive_glass::notes::{Do, Note, Place, Style};
use dive_glass::one::{Mood, Moon, Say};
use dive_glass::sketch::{Area, Spot};
use dive_types::Value;

/// The number of the words on the side. The core counts its own from 1.
const SMALL: u64 = 1 << 40;
/// How large those are, in points.
const POINTS: f64 = 26.0;

#[derive(Default)]
pub struct Teller {
    mood: Mood,
    /// the last state: its phase, and what was heard
    phase: String,
    heard: bool,
    asked: String,
    /// where the button is that the next question is about
    pub about: Option<Area>,
    /// the picture that is on show, and whether it belongs to an answer that stays
    card: Option<(Value, bool)>,
    small: String,
    asleep: bool,
    deaf: bool,
    overhears: bool,
    /// something is read on the web
    reads: bool,
    /// what goes on in the background, and what of all that was told already
    works: Vec<(String, Moon)>,
    moons: Vec<(String, Moon)>,
    /// the task has done something already
    acts: bool,
    captions: Option<bool>,
}
impl Teller {
    /// dot: where the shape rests, for words that belong to nothing else.
    pub fn take(&mut self, m: &Value, dot: Option<Area>) -> Vec<Say> {
        let mut out = vec![];
        match m["type"].as_str().unwrap_or("") {
            "state" => self.state(m, dot, &mut out),
            "heard" => if std::mem::take(&mut self.heard) { out.push(Say::Heard(m["text"].as_str().unwrap_or("").into(), true)) },
            "level" => out.push(Say::Voice(m["value"].as_f64().unwrap_or(0.0))),
            "listening" => {
                self.asleep = m["asleep"] == true;
                let deaf = m["on"] == false;
                if deaf != self.deaf || m["asleep"].is_null() { out.push(Say::Answers(deaf)) }
                self.deaf = deaf;
                self.feels(&mut out);
            }
            "overhear" => { self.overhears = m["on"] == true; self.feels(&mut out) }
            "jobs" => {
                self.works = m["jobs"].as_array().into_iter().flatten().filter_map(|j| Some((j["id"].to_string(), match j["status"].as_str() {
                    Some("done" | "stopped" | "error") => return None,
                    Some("asking") => Moon::Asks,
                    _ if j["waits"] == true => Moon::Keeps,
                    _ => Moon::Runs,
                }))).collect();
                self.moons(&mut out);
            }
            "settings" => {
                let on = m["settings"]["captions"].as_bool();
                if on.is_some() && on != self.captions {
                    self.captions = on;
                    out.push(Say::Captions(on == Some(true)));
                }
            }
            _ => {}
        }
        out
    }
    /// Whether this question is still open.
    pub fn asks(&self, words: Option<&str>) -> bool { self.phase == "asking" && words == Some(&question(&self.asked)) }
    /// A mark or an answer was taken away by the task itself.
    pub fn unshown(&mut self) -> Option<Say> { self.card.take().map(|_| Say::Show(None)) }

    fn state(&mut self, m: &Value, dot: Option<Area>, out: &mut Vec<Say>) {
        let word = |k: &str| m[k].as_str().unwrap_or("");
        let (phase, text, hint) = (word("phase"), word("text"), word("hint"));
        let on = |k: &str| m[k] == true;
        let was = std::mem::replace(&mut self.phase, phase.into());
        self.reads = phase == "research";
        // what they say into a running task does not make it begin anew
        self.acts = match m["kind"].as_str() { Some("you") if was != "listening" => self.acts, Some(k) => !matches!(k, "you" | "say" | "aside"), None => m["steps"].as_u64().unwrap_or(0) > 0 };

        // --- what they said, at the foot of the screen
        let hears = phase == "listening" && !on("mode") || phase == "asking" && !word("heard").is_empty();
        let said = if phase == "asking" { word("heard") } else { m["raw"].as_str().unwrap_or(text) };
        if hears && !said.is_empty() {
            self.heard = true;
            out.push(Say::Heard(said.into(), false));
        } else if self.heard && !hears {
            self.heard = false;
            out.push(Say::Heard(String::new(), true));
        }

        // --- the question
        if phase == "asking" {
            let same = was == "asking" && self.asked == text;
            // a script has to be read, so the window shows it, and the question stands beside that
            if !same {
                self.asked = text.into();
                out.push(Say::Mood(Mood::Asks));
                self.mood = Mood::Asks;
                out.push(Say::Cue(Cue { k: "ask".into(), area: self.about, words: Some(question(text)), ..Default::default() }));
            }
        } else if was == "asking" {
            (self.asked, self.about) = (String::new(), None);
        }

        // --- the picture of an answer
        let card = Some(&m["card"]).filter(|c| c.is_object());
        match card {
            Some(c) => {
                if self.card.as_ref().is_none_or(|k| k.0 != *c) {
                    let mut views = views(c);
                    let title = title(c, &mut views);
                    if !views.is_empty() { out.push(Say::Show(Some((title, views)))) } else if self.card.is_some() { out.push(Say::Show(None)) }
                }
                self.card = Some((c.clone(), on("kept")));
            }
            // while they talk, and while it goes on working, what is on show stays
            None => if self.card.as_ref().is_some_and(|k| if k.1 { !on("kept") } else { !matches!(phase, "listening" | "working" | "asking") }) {
                self.card = None;
                out.push(Say::Show(None));
            },
        }

        // --- words on the side
        let small = match phase {
            "starting" => if text == "Starting" { String::new() } else { text.into() },
            "error" | "stopped" => lines(text, hint),
            "listening" if on("mode") => lines(text, hint),
            // "Dropped", when they took it back
            "listening" if text.is_empty() && m["running"] == false => hint.into(),
            // what they answered was no yes and no no
            "asking" if !usual(hint) => hint.into(),
            _ if on("small") => lines(text, hint),
            _ => String::new(),
        };
        if small != self.small {
            self.small.clone_from(&small);
            out.push(Say::Note(if small.is_empty() { Do::Off(SMALL) } else {
                let near = if phase == "asking" { self.about } else { dot };
                Do::Write(Note { id: SMALL, text: small, style: Style { size: Some(POINTS), ..Default::default() }, place: near.map_or(Place::Free, Place::Near), ..Default::default() })
            }));
        }

        self.feels(out);
    }
    fn moons(&mut self, out: &mut Vec<Say>) {
        let all: Vec<_> = self.works.iter().cloned().chain(self.reads.then(|| ("research".into(), Moon::Runs))).collect();
        if all != self.moons {
            self.moons.clone_from(&all);
            out.push(Say::Moons(all));
        }
    }
    fn feels(&mut self, out: &mut Vec<Say>) {
        self.moons(out);
        let mood = match self.phase.as_str() {
            "starting" | "" => Mood::Starts,
            "listening" => Mood::Listens,
            "working" => if self.acts { Mood::Works } else { Mood::Thinks },
            "asking" => Mood::Asks,
            "done" => Mood::Done,
            "error" => Mood::Wrong,
            _ if self.asleep => Mood::Sleeps,
            _ if self.overhears => Mood::Overhears,
            _ => Mood::Rest,
        };
        if mood != self.mood {
            self.mood = mood;
            out.push(Say::Mood(mood));
        }
    }
}
/// What is always below a question: how to answer it. The question itself and the shape already say that.
fn usual(hint: &str) -> bool { hint.starts_with("Say yes or no") || hint.starts_with("Hold ") }
/// What is asked, as a question. A longer text stays as it is.
fn question(text: &str) -> String {
    let t = text.trim_end();
    if t.contains('\n') || t.ends_with(['?', '!', ':', '…']) { t.into() } else { format!("{}?", t.trim_end_matches('.')) }
}
fn lines(text: &str, hint: &str) -> String { if hint.is_empty() { text.into() } else if text.is_empty() { hint.into() } else { format!("{}\n{hint}", text.trim_end()) } }
/// The title. With many bars their unit stands there once, as in the film, instead of at every value.
fn title(card: &Value, views: &mut [Value]) -> String {
    let mut title = card["title"].as_str().unwrap_or("").to_string();
    if let [bars] = &mut views.iter_mut().filter(|v| v["kind"] == "bars").collect::<Vec<_>>()[..] {
        let unit = bars["unit"].as_str().unwrap_or("").to_string();
        if !title.is_empty() && !matches!(unit.as_str(), "" | "%" | "$" | "€" | "£" | "¥") && bars["items"].as_array().is_some_and(|i| i.len() > 4) {
            if !title.contains(&unit) { title = format!("{title}, {unit}") }
            bars["titled"] = true.into();
        }
    }
    title
}
fn views(card: &Value) -> Vec<Value> {
    match card["views"].as_array() {
        Some(all) => all.clone(),
        None => Some(card["view"].clone()).filter(|v| v.is_object()).into_iter().collect(),
    }
}
/// A place in screen pixels, from the window.
pub fn spot(v: &Value) -> Option<Spot> { Some((v.get(0)?.as_f64()?, v.get(1)?.as_f64()?)) }

#[cfg(test)]
mod tests {
    use super::*;
    use dive_types::json;
    /// The window for a script opens late, and its question is still the one that was asked.
    #[test]
    fn a_question_is_known_again() {
        let mut t = Teller::default();
        for (text, words) in [("Delete the three files", "Delete the three files?"), ("Buy it for €24.50?", "Buy it for €24.50?")] {
            let said = t.take(&json!({"type": "state", "phase": "asking", "text": text}), None);
            let Some(Say::Cue(c)) = said.into_iter().find(|s| matches!(s, Say::Cue(_))) else { panic!("no question") };
            assert_eq!(c.words.as_deref(), Some(words));
            assert!(t.asks(c.words.as_deref()));
        }
        t.take(&json!({"type": "state", "phase": "idle", "text": ""}), None);
        assert!(!t.asks(Some("Buy it for €24.50?")));
    }
}
