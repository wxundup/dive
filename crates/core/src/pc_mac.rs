use dive_desk::hands::{Corner, Device, Input as Sent, Real, corner, key};
use dive_types::Element;
use dive_words::access::Frame;

use super::Input;

pub fn is_window(hwnd: isize) -> bool { dive_desk::screen::frame(hwnd).is_some() }
/// Whether the main button is down, and whether it was pressed since this was asked last.
pub fn button() -> (bool, bool) { dive_mac::keys::main_button() }
pub fn input(what: Input) {
    let _ = match what {
        Input::Button(b, down) => Real.send(&[Sent::Button { button: match b { "right" => 1, "middle" => 2, _ => 0 }, up: !down }]),
        Input::Across(n) => Real.send(&[Sent::Across { by: n.clamp(-30, 30) }]),
        // the light of caps lock follows the lock and not its key
        Input::Tap(0x14) => dive_mac::keys::turn_caps_lock(|on| !on),
        Input::Tap(vk) => Real.send(&[key(vk, false), key(vk, true)]),
    };
}
/// Asks the window and does not wait for it.
pub fn frame(hwnd: isize, how: Frame) {
    let how = match how { Frame::Minimise => Corner::Minimise, Frame::Maximise => Corner::Fill, Frame::Restore => Corner::Back, Frame::Close => Corner::Close };
    std::thread::spawn(move || { let _ = corner(hwnd, how); });
}
/// The Dock, and what stands on the right of the menu bar.
pub fn bar() -> Vec<Element> { dive_desk::screen::taskbar() }
pub fn start(path: &str) { let _ = dive_desk::win::start(path); }
