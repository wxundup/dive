//! What they type while Dive has the keyboard for a moment. It needs the real keyboard queue, so it is run by hand: cargo test -p dive-core --test loan -- --ignored
//! The key it presses is one that no keyboard has and no program knows.
#![cfg(windows)]
use dive_core::keys::Keys;
use dive_desk::loan;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

const NONE: u16 = 0xE8;

fn press() { press_as(0) }
fn press_as(mark: usize) {
    let key = |up| INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(NONE), wScan: 0, dwFlags: KEYBD_EVENT_FLAGS(if up { 2 } else { 0 }), time: 0, dwExtraInfo: mark } } };
    assert_eq!(unsafe { SendInput(&[key(false), key(true)], size_of::<INPUT>() as i32) }, 2);
}
#[test]
#[ignore = "sends a key to the PC in front"]
fn a_key_waits_and_comes_once() {
    let seen: Arc<Mutex<Vec<bool>>> = Arc::default();
    let to = seen.clone();
    let _listens = Keys::listen(Box::new(move |vk, down, _| if vk == NONE { to.lock().unwrap().push(down) })).expect("raw input");
    let nap = || std::thread::sleep(Duration::from_millis(60));
    press();
    nap();
    assert_eq!(*seen.lock().unwrap(), [true, false], "without a loan it comes at once");
    seen.lock().unwrap().clear();
    press_as(dive_desk::hands::OURS);
    nap();
    assert!(seen.lock().unwrap().is_empty(), "what Dive presses itself is not heard as if they had pressed it");

    let typed = Arc::new(AtomicUsize::new(0));
    let t = typed.clone();
    let begun = Instant::now();
    let held = loan::Keys::hold(0, move || { t.fetch_add(1, SeqCst); }).expect("a hook");
    let took = begun.elapsed();
    press();
    press();
    nap();
    assert!(seen.lock().unwrap().is_empty(), "it waits");
    let begun = Instant::now();
    drop(held);
    println!("begins in {took:?}, ends in {:?}", begun.elapsed());
    nap();
    assert_eq!(*seen.lock().unwrap(), [true, false, true, false], "each comes once, in the same order");
    seen.lock().unwrap().clear();
    press();
    nap();
    assert_eq!(*seen.lock().unwrap(), [true, false], "and after that it is as before");
    println!("theirs meanwhile: {}", typed.load(SeqCst));
}
