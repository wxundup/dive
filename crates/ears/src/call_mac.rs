//! Does somebody else on the call speak right now? macOS tells how loud another app is only to a program that may record all sound of the Mac.
//! Dive does not ask for that much, so here nobody is ever heard on the call, and the other ways to tell voices apart have to do.
pub struct Meter;
impl Meter {
    pub fn new(_: impl Fn() -> Vec<String> + 'static) -> Self { Self }
    pub fn level(&mut self) -> f32 { 0.0 }
}
