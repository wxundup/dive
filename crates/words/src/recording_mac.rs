/// The apps that are recording right now, as CoreAudio keeps track of it for the orange point in the menu bar.
pub fn callers() -> impl Iterator<Item = String> { dive_mac::sound::recording().into_iter() }
