//! The film on a Mac: a row of pictures, two pixels for each point, one whenever something changed. There is no ffmpeg on a Mac, and one picture shows more than a small film.
use std::thread::JoinHandle;

use super::*;
use crate::alone::{self, Alone};
use dive_desk::screen;

pub fn run(work: impl FnOnce(PathBuf) + Send + 'static) { alone::run("film", work) }
pub struct Stage(Arc<Alone>);
pub struct Film { over: Arc<AtomicBool>, takes: JoinHandle<usize> }
impl Stage {
    pub fn new(folder: &Path, scene: &Scene) -> Stage { Stage(Alone::new(folder, Some((&scene.file(), scene.title)), scene.open)) }
    pub fn app(&self, folder: PathBuf, brains: dive_core::Brains, web: dive_agent::web::Web, fit: impl FnOnce(dive_core::Pc) -> dive_core::Pc + Send + 'static) -> Arc<App> {
        let (screen, mac) = (self.0.clone(), self.0.clone());
        App::start_with(folder, alone::window(), ended, move |w| screen.world(w), move |folder| {
            Options { folder, brains: Some(brains), linger: 30.0, hands: Some(mac.clone()), eyes: Some(mac.clone()), pc: Some(fit(Default::default())), agent_pc: Some(dive_agent::Pc { web, ..mac.agent_pc() }), ..Default::default() }
        })
    }
    /// The page comes by itself when Dive brings it to the front, see Alone::focus.
    pub fn turn(&mut self) {}
    /// to: a folder. Each picture is called after the second it was taken in.
    pub fn films(&self, to: &Path, start: Instant, fps: f64) -> Film {
        std::fs::create_dir_all(to).expect("a folder for the pictures");
        let (over, mac, to) = (Arc::new(AtomicBool::new(false)), self.0.clone(), to.to_path_buf());
        let ends = over.clone();
        let takes = std::thread::spawn(move || {
            let (mut last, mut taken) = (vec![], 0);
            while !ends.load(SeqCst) {
                let at = start.elapsed();
                let p = mac.photo();
                let small = screen::small(&p, 320, 180);
                if last.is_empty() || small.iter().zip(&last).any(|(a, b): (&u8, &u8)| a.abs_diff(*b) > 8) {
                    image::RgbImage::from_raw(p.w as u32, p.h as u32, p.rgb).expect("a picture").save(to.join(format!("{:06.2}.png", at.as_secs_f64()))).expect("a file");
                    (last, taken) = (small, taken + 1);
                }
                std::thread::sleep((at + Duration::from_secs_f64(1.0 / fps)).saturating_sub(start.elapsed()));
            }
            taken
        });
        Film { over, takes }
    }
    pub fn ends(self, film: Film, _secs: f64) {
        film.over.store(true, SeqCst);
        println!("{} pictures", film.takes.join().expect("the pictures"));
        self.0.close();
    }
}
