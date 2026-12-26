//! macOS tells when another window comes to the front, a title changes or the keyboard goes somewhere else, so nobody has to look again and again.
pub struct Windows(dive_mac::watch::Watch);
impl Windows { pub fn new() -> Self { Self(dive_mac::watch::Watch::new()) } }
impl Default for Windows { fn default() -> Self { Self::new() } }
impl crate::pc::Watch for Windows { fn wait(&self, seconds: f64) { self.0.wait(seconds) } }
