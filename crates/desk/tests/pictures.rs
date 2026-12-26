//! Pictures from memory of our own, reading them, and waiting for them to stand still. Nothing here looks at the real screen.
#![cfg(windows)]
use dive_desk::screen::{self, Canvas};
use dive_desk::sight;
use dive_types::{Fault, Picture};
use std::cell::Cell;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::core::w;

/// Black words on white, as an app would paint them.
fn page(wide: i32, tall: i32, rows: &[&str]) -> Canvas {
    let c = Canvas::new(wide, tall).unwrap();
    unsafe {
        FillRect(c.dc(), &RECT { left: 0, top: 0, right: wide, bottom: tall }, HBRUSH(GetStockObject(WHITE_BRUSH).0));
        let font = CreateFontW(28, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let old = SelectObject(c.dc(), font.into());
        SetTextColor(c.dc(), COLORREF(0));
        for (i, r) in rows.iter().enumerate() { let _ = TextOutW(c.dc(), 40, 30 + i as i32 * 60, &r.encode_utf16().collect::<Vec<_>>()); }
        SelectObject(c.dc(), old);
        let _ = DeleteObject(font.into());
    }
    c
}

#[test]
fn a_grab_has_every_pixel_in_its_place() {
    for (w, h) in [(37, 21), (1280, 720)] { // the large one is shared out over threads
        let mut c = Canvas::new(w, h).unwrap();
        for (i, p) in c.pixels_mut().chunks_mut(4).enumerate() { let i = i as u32; p.copy_from_slice(&[i as u8, (i >> 8) as u8, (i >> 16) as u8 ^ 7, 9]) }
        let p = screen::grab_from(c.dc(), (3, 2, w, h));
        assert_eq!((p.w, p.h), (w as usize - 3, h as usize - 2));
        for (x, y) in [(0, 0), (5, 1), (w as usize - 4, h as usize - 3), (17, 11)] {
            let i = ((y + 2) * w as usize + x + 3) as u32;
            assert_eq!(p.at(x, y), [(i >> 16) as u8 ^ 7, (i >> 8) as u8, i as u8]);
        }
    }
}
#[test]
fn a_small_copy_shows_what_changed() {
    let (a, small) = (page(1600, 900, &["Hello"]), Canvas::new(160, 90).unwrap());
    let before = screen::small_from(a.dc(), &small, (0, 0, 1600, 900));
    assert_eq!((before.len(), before[0]), (14400, 255));
    assert!(!screen::changed(&before, &screen::small_from(a.dc(), &small, (0, 0, 1600, 900))));
    let dark = |l, r| unsafe { FillRect(a.dc(), &RECT { left: l, top: 500, right: r, bottom: 540 }, HBRUSH(GetStockObject(BLACK_BRUSH).0)); };
    dark(100, 102); // a blinking cursor
    assert!(!screen::changed(&before, &screen::small_from(a.dc(), &small, (0, 0, 1600, 900))));
    dark(100, 400); // a menu
    assert!(screen::changed(&before, &screen::small_from(a.dc(), &small, (0, 0, 1600, 900))));
}
#[test]
fn waits_until_it_stands_still() {
    let ok = || Ok(());
    let t = Instant::now();
    let n = Cell::new(0u8);
    let mut moving = || { if t.elapsed() < Duration::from_millis(250) { n.set(n.get() ^ 200) } vec![n.get(); 14400] };
    screen::settle_with(&mut moving, &ok, 0.9).unwrap();
    assert!((240..400).contains(&t.elapsed().as_millis()), "{:?}", t.elapsed());
    let t = Instant::now();
    screen::settle_with(&mut || vec![7; 14400], &ok, 0.9).unwrap();
    assert!((80..130).contains(&t.elapsed().as_millis()), "{:?}", t.elapsed());
    let (t, n) = (Instant::now(), Cell::new(0u8));
    screen::settle_with(&mut || { n.set(n.get() ^ 200); vec![n.get(); 14400] }, &ok, 0.3).unwrap(); // a video never does
    assert!((300..400).contains(&t.elapsed().as_millis()));
    let t = Instant::now();
    assert_eq!(screen::settle_with(&mut || vec![0; 14400], &|| Err(Fault::Stopped), 0.9), Err(Fault::Stopped));
    assert!(t.elapsed() < Duration::from_millis(10));
    // a wait that ends early: it changes after 200 ms and is still from then on
    let t = Instant::now();
    screen::ready_with(&mut || vec![if t.elapsed() < Duration::from_millis(200) { 0 } else { 99 }; 14400], &ok, 2.0).unwrap();
    assert!((340..480).contains(&t.elapsed().as_millis()), "{:?}", t.elapsed());
    let t = Instant::now();
    screen::ready_with(&mut || vec![0; 14400], &ok, 0.3).unwrap();
    assert!((300..400).contains(&t.elapsed().as_millis()));
}
#[test]
fn reads_words_from_a_picture() {
    let c = page(900, 300, &["Settings and privacy", "Save changes  gold marigold", "Total 42 euros"]);
    let p = screen::grab_from(c.dc(), (0, 0, 900, 300));
    let lines = sight::read(&p).unwrap();
    assert_eq!(lines.len(), 3, "{lines:?}");
    let b = sight::find(&lines, "Save changes");
    assert_eq!(b.len(), 1);
    assert!((35.0..60.0).contains(&b[0].0) && (85.0..110.0).contains(&b[0].1), "{b:?}");
    assert_eq!(sight::find(&lines, "gold").len(), 1);
    assert_eq!(sight::read(&Picture::new(0, 0)).unwrap(), Vec::<Vec<_>>::new());
    assert!(sight::read(&Picture { w: 60, h: 40, rgb: vec![255; 7200] }).unwrap().is_empty());
    std::thread::scope(|s| for _ in 0..4 { s.spawn(|| assert_eq!(sight::read(&p).unwrap(), lines)); });
}
