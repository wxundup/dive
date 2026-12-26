//! Real windows of a Mac: a small app of our own is read and worked, once hidden as the programs of a background job are, and once behind the windows of the user.
//! It never comes to the front, and the real mouse, the real keyboard and the clipboard are not used. With `-- --ignored`, and when nobody has touched the Mac for ten minutes,
//! it is also worked the way they would see it, in front and with the real mouse and keyboard. Without the permission for accessibility, or while the Mac is locked, there is nothing to try.
#[cfg(not(target_os = "macos"))]
fn main() {}
#[cfg(target_os = "macos")]
fn main() { mac::main() }

#[cfg(target_os = "macos")]
mod mac {
    use dive_desk::hands::{Corner, Device, Hands, Input, corner};
    use dive_desk::screen::Eyes;
    use dive_desk::{apart, beside, bench::Bench, screen, win};
    use dive_types::{Element, Hands as _, Value, json};
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::*;
    use objc2_foundation::{NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString, ns_string};
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
    use std::time::{Duration, Instant};

    const NAME: &str = "Practice Pad";
    const TITLE: &str = "Übung";

    pub fn main() {
        if std::env::args().next().is_some_and(|a| Path::new(&a).file_name().is_some_and(|n| n == NAME)) { return app() }
        if std::env::args().nth(1).as_deref() == Some("--on-desk") { std::process::exit(apart::run_on(&format!("{}-test", apart::NAME), 3)) }
        if apart::here() { return hidden() }
        // `cargo test some_name` runs this one too, and it has no single tests to pick from
        if std::env::args().skip(1).any(|a| !a.starts_with('-') && !"mac".contains(&a)) { return }
        if !dive_mac::allowed::control() { return println!("skipped: this program may not use other apps") }
        if locked() { return println!("skipped: the Mac is locked, and then no app tells what its windows are") }
        let home = std::env::temp_dir().join(format!("dive_mac_{}", std::process::id()));
        let app = bundle(&home);
        let me = std::env::current_exe().unwrap();
        let went = Command::new(&me).args(["--on-desk", "--"]).arg(&me).env("HOME", &home).stdin(Stdio::null()).status();
        let result = std::panic::catch_unwind(|| {
            started(&app, works);
            if std::env::args().any(|a| a == "--ignored") { if alone() { started(&app, seen) } else { println!("skipped: somebody is using this Mac, and the rest takes their mouse and keyboard") } }
        });
        let _ = std::fs::remove_dir_all(&home);
        assert!(went.unwrap().success(), "the hidden part failed");
        if result.is_err() { std::process::exit(1) }
        println!("everything went right");
    }
    fn locked() -> bool {
        #[link(name = "ApplicationServices", kind = "framework")]
        unsafe extern "C" { fn CGSessionCopyCurrentDictionary() -> *mut objc2_core_foundation::CFDictionary; }
        let Some(d) = std::ptr::NonNull::new(unsafe { CGSessionCopyCurrentDictionary() }) else { return true };
        let d = unsafe { objc2_core_foundation::CFRetained::cast_unchecked::<objc2_core_foundation::CFDictionary<objc2_core_foundation::CFString, objc2_core_foundation::CFType>>(objc2_core_foundation::CFRetained::from_raw(d)) };
        d.get(&objc2_core_foundation::CFString::from_str("CGSSessionScreenIsLocked")).is_some()
    }
    /// The same program once more, as an app that macOS starts.
    fn bundle(home: &Path) -> PathBuf {
        let app = home.join("Applications").join(format!("{NAME}.app"));
        let inside = app.join("Contents/MacOS");
        std::fs::create_dir_all(&inside).unwrap();
        std::fs::copy(std::env::current_exe().unwrap(), inside.join(NAME)).unwrap();
        std::fs::write(app.join("Contents/Info.plist"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?><plist version=\"1.0\"><dict><key>CFBundleExecutable</key><string>{NAME}</string><key>CFBundleIdentifier</key><string>test.dive.pad.p{}</string><key>CFBundleName</key><string>{NAME}</string><key>CFBundlePackageType</key><string>APPL</string><key>LSUIElement</key><true/></dict></plist>", std::process::id())).unwrap();
        app
    }

    // --- the app -------------------------------------------------------------------------------

    define_class!(
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        struct Acts;
        unsafe impl NSObjectProtocol for Acts {}
        impl Acts {
            #[unsafe(method(press:))]
            fn press(&self, _: Option<&AnyObject>) { say("It was pressed") }
            #[unsafe(method(shows:))]
            fn shows(&self, _: Option<&AnyObject>) { NSApplication::sharedApplication(self.mtm()).setActivationPolicy(NSApplicationActivationPolicy::Accessory); }
            #[unsafe(method(mark:))]
            fn mark(&self, _: Option<&AnyObject>) { say("The menu was used") }
            #[unsafe(method(save:))]
            fn save(&self, _: Option<&AnyObject>) {
                let (m, p) = (self.mtm(), NSSavePanel::savePanel(self.mtm()));
                p.setNameFieldStringValue(ns_string!("Untitled"));
                let from = p.clone();
                let done = block2::RcBlock::new(move |how: NSModalResponse| {
                    let to = from.URL().and_then(|u| u.path()).map(|p| p.to_string()).unwrap_or_default();
                    if how == NSModalResponseOK { let _ = std::fs::write(&to, "saved"); }
                    say(&if how == NSModalResponseOK { format!("Saved {to}") } else { "Not saved".into() });
                });
                p.beginSheetModalForWindow_completionHandler(&NSApplication::sharedApplication(m).windows().firstObject().unwrap(), &done);
            }
            #[unsafe(method(rename:))]
            fn rename(&self, _: Option<&AnyObject>) { NSApplication::sharedApplication(self.mtm()).windows().firstObject().unwrap().setTitle(ns_string!("Renamed")) }
            #[unsafe(method(pick:))]
            fn pick(&self, from: &NSPopUpButton) { say(&format!("The colour is {}", from.titleOfSelectedItem().unwrap_or_default())) }
        }
    );
    fn say(what: &str) {
        let m = MainThreadMarker::new().unwrap();
        let w = NSApplication::sharedApplication(m).windows().firstObject().unwrap();
        let label = w.contentView().unwrap().viewWithTag(9).unwrap().downcast::<NSTextField>().unwrap();
        label.setStringValue(&NSString::from_str(what));
    }
    fn app() {
        let m = MainThreadMarker::new().unwrap();
        let app = NSApplication::sharedApplication(m);
        // macOS makes a program active that comes up, unless it is one that cannot be. A moment later it is one that may have windows
        app.setActivationPolicy(NSApplicationActivationPolicy::Prohibited);
        let acts: Retained<Acts> = unsafe { msg_send![Acts::alloc(m), init] };
        let to = Some::<&AnyObject>(&acts);
        let at = |x: f64, y: f64, w: f64, h: f64| NSRect::new(NSPoint::new(x, y), NSSize::new(w, h));
        unsafe {
            let bar = NSMenu::new(m);
            for (name, items) in [("Pad", vec![("Hide", sel!(hide:), "h")]), ("File", vec![("Mark", sel!(mark:), "m"), ("Rename", sel!(rename:), "r"), ("Save As…", sel!(save:), "S")]), ("Edit", vec![("Undo", sel!(undo:), "z"), ("Select All", sel!(selectAll:), "a")])] {
                let top = bar.addItemWithTitle_action_keyEquivalent(&NSString::from_str(name), None, ns_string!(""));
                let menu = NSMenu::initWithTitle(NSMenu::alloc(m), &NSString::from_str(name));
                for (name, what, key) in items { let i = menu.addItemWithTitle_action_keyEquivalent(&NSString::from_str(name), Some(what), &NSString::from_str(key)); if name == "Mark" || name == "Rename" || name == "Save As…" { i.setTarget(to) } }
                top.setSubmenu(Some(&menu));
            }
            app.setMainMenu(Some(&bar));
            let w = NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(m), at(200.0, 150.0, 760.0, 560.0), NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Miniaturizable | NSWindowStyleMask::Resizable, NSBackingStoreType::Buffered, false);
            w.setReleasedWhenClosed(false);
            w.setTitle(&NSString::from_str(TITLE));
            let v = w.contentView().unwrap();
            let button = |name: &str, x: f64, y: f64| { let b = NSButton::buttonWithTitle_target_action(&NSString::from_str(name), to, Some(sel!(press:)), m); b.setFrame(at(x, y, 130.0, 28.0)); v.addSubview(&b); b };
            button("Press me", 10.0, 520.0);
            button("Off", 150.0, 520.0).setEnabled(false);
            let tick = NSButton::checkboxWithTitle_target_action(ns_string!("Tick"), None, None, m);
            tick.setFrame(at(290.0, 520.0, 100.0, 28.0));
            v.addSubview(&tick);
            let pick = NSPopUpButton::initWithFrame_pullsDown(NSPopUpButton::alloc(m), at(400.0, 520.0, 130.0, 28.0), false);
            for c in ["Red", "Green", "Blue"] { pick.addItemWithTitle(&NSString::from_str(c)) }
            pick.setAccessibilityLabel(Some(ns_string!("Colour")));
            pick.setTarget(to);
            pick.setAction(Some(sel!(pick:)));
            v.addSubview(&pick);
            let slider = NSSlider::sliderWithValue_minValue_maxValue_target_action(20.0, 0.0, 100.0, None, None, m);
            slider.setFrame(at(540.0, 520.0, 200.0, 28.0));
            slider.setAccessibilityLabel(Some(ns_string!("Volume")));
            v.addSubview(&slider);
            let field = |hint: &str, y: f64| { let f = NSTextField::initWithFrame(NSTextField::alloc(m), at(10.0, y, 300.0, 24.0)); f.setPlaceholderString(Some(&NSString::from_str(hint))); v.addSubview(&f); f };
            let name = field("Name", 480.0);
            let secret = NSSecureTextField::initWithFrame(NSSecureTextField::alloc(m), at(320.0, 480.0, 200.0, 24.0));
            secret.setStringValue(ns_string!("hunter2"));
            v.addSubview(&secret);
            let label = NSTextField::labelWithString(ns_string!("Plain words"), m);
            label.setFrame(at(530.0, 480.0, 220.0, 24.0));
            label.setTag(9);
            v.addSubview(&label);
            let scroll = NSScrollView::initWithFrame(NSScrollView::alloc(m), at(10.0, 370.0, 740.0, 100.0));
            let text = NSTextView::initWithFrame(NSTextView::alloc(m), at(0.0, 0.0, 740.0, 100.0));
            text.setString(ns_string!("first line\nsecond line"));
            text.setAllowsUndo(true);
            scroll.setDocumentView(Some(&text));
            v.addSubview(&scroll);
            // as many as a full window has
            for i in 0..300 { let b = button(&format!("Cell {i}"), 0.0, 0.0); b.setFrame(at(10.0 + f64::from(i % 15) * 49.0, 5.0 + f64::from(i / 15) * 18.0, 48.0, 17.0)); b.setControlSize(NSControlSize::Mini) }
            w.setInitialFirstResponder(Some(&name));
            w.orderBack(None);
            let _: () = msg_send![&*acts, performSelector: sel!(shows:), withObject: None::<&AnyObject>, afterDelay: 0.4f64];
            std::mem::forget((w, acts));
        }
        // it ends by itself, whatever happens to the test
        std::thread::spawn(|| { std::thread::sleep(Duration::from_secs(60)); std::process::exit(0) });
        app.run();
    }

    // --- what is tried -----------------------------------------------------------------------------

    #[track_caller]
    fn get<'a>(all: &'a [Element], role: &str, name: &str) -> &'a Element { all.iter().find(|e| e.role == role && e.name == name).unwrap_or_else(|| panic!("no {role} {name:?} in {:?}", all.iter().take(20).collect::<Vec<_>>())) }
    #[track_caller]
    fn has(text: &str, what: &str) { assert!(text.contains(what), "“{what}” is missing in:\n{}", text.lines().take(40).collect::<Vec<_>>().join("\n")) }

    /// As a background job works its programs.
    fn hidden() {
        let before = screen::screens().len();
        let mut b = Bench::new().unwrap();
        let begun = Instant::now();
        let first = b.open(NAME, "").unwrap();
        println!("opened hidden and read in {:?}", begun.elapsed());
        for part in ["button \"Press me\"", "button \"Off\"", "checkbox \"Tick\"", "\"Colour\"", "\"Volume\"", "text \"Plain words\"", "second line", "button \"Cell 299\"", "menuitem \"File > Mark\""] { has(&first, part) }
        assert!(!first.contains("hunter2"));
        let mut act = |steps: Value| b.act(NAME, steps.as_array().unwrap()).unwrap_or_else(|e| format!("error: {e}"));
        has(&act(json!([{"do": "click", "on": "button \"Press me\""}])), "It was pressed");
        has(&act(json!([{"do": "click", "on": "menuitem \"File > Mark\""}])), "The menu was used");
        has(&act(json!([{"do": "click", "on": "checkbox \"Tick\""}])), "checkbox \"Tick\" on");
        let line = |role: &str, name: &str| first.lines().find(|l| l.starts_with(role) && l.contains(name)).map(|l| l.split(" = ").next().unwrap().to_string()).unwrap();
        if alone() { has(&act(json!([{"do": "choose", "on": line("combobox", "Colour"), "option": "Blue"}])), "The colour is Blue") }
        has(&act(json!([{"do": "type", "on": line("edit", "Name"), "text": "Mara & Jo 😀", "replace": true}])), "Mara & Jo 😀");
        // without real keys, which a hidden window never gets
        has(&act(json!([{"do": "type", "text": " typed: Größe"}])), "Mara & Jo 😀 typed: Größe");
        has(&act(json!([{"do": "keys", "keys": "ctrl+a"}, {"do": "type", "text": "only 😀"}])), "= 'only 😀'");
        has(&act(json!([{"do": "keys", "keys": "left backspace"}])), "= 'only😀'");
        has(&act(json!([{"do": "keys", "keys": "right backspace backspace"}])), "= 'onl'");
        has(&act(json!([{"do": "keys", "keys": "ctrl+m"}])), "Done"); // the shortcut of File > Mark
        has(&act(json!([{"do": "keys", "keys": "ctrl+p"}])), "ctrl+p does nothing in this program while it is hidden");
        has(&act(json!([{"do": "click", "on": "button \"Off\""}])), "disabled");
        // last, because its window waits for that dialog from now on
        has(&act(json!([{"do": "keys", "keys": "ctrl+shift+s"}])), "wants to show a dialog");
        assert_eq!(screen::screens().len(), before);
        assert_ne!(dive_mac::windows::active(), win::pid(apart::front()) as i32, "it came to the front");
        assert!(apart::theirs().iter().all(|w| !w.1.contains(TITLE)), "it shows");
    }

    /// Whether nobody has used the Mac for a while. A list that opens is seen for a moment, wherever its app is.
    fn alone() -> bool { dive_desk::hands::since_theirs() > 600.0 }
    /// Their mouse and keyboard, which nobody may use here.
    struct Theirs(Arc<AtomicUsize>);
    impl Device for Theirs {
        fn cursor(&self) -> (i32, i32) { (5, 5) }
        fn set_cursor(&self, _: i32, _: i32) { self.0.fetch_add(1, SeqCst); }
        fn down(&self, _: i32) -> bool { false }
        fn send(&self, _: &[Input]) -> bool { self.0.fetch_add(1, SeqCst); true }
        fn quiet(&self) -> f64 { 0.0 }
        fn desktop(&self) -> (i32, i32, i32, i32) { (0, 0, 4000, 4000) }
    }
    /// Starts the app behind the windows they use, does this with its window, and ends it.
    fn started(app: &Path, works: fn(isize, i32)) {
        // -g: it stays in the background. Started like any program it would take the keyboard from whoever is typing
        assert!(Command::new("/usr/bin/open").args(["-g", "-n"]).arg(app).status().unwrap().success());
        let begun = Instant::now();
        let (w, pid) = loop {
            if let Some(w) = dive_mac::windows::shown().into_iter().find(|w| w.app == NAME && w.layer == 0 && w.area.2 - w.area.0 > 700) { break (w.id, w.pid) }
            assert!(begun.elapsed() < Duration::from_secs(10), "its window did not come");
            std::thread::sleep(Duration::from_millis(50));
        };
        std::thread::sleep(Duration::from_millis(700));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| works(w, pid)));
        unsafe { libc::kill(pid, libc::SIGKILL) };
        if let Err(e) = result { std::panic::resume_unwind(e) }
    }
    /// In a window that lies behind the ones they use.
    fn works(w: isize, pid: i32) {
        if screen::front() == 0 { return println!("skipped: no window is in front, and then a window that is worked in comes there") }
        let front = || (dive_mac::windows::active(), dive_mac::windows::shown().into_iter().filter(|w| w.layer == 0).map(|w| w.id).collect::<Vec<_>>());
        let before = front();
        let far = |all: &[isize]| all.iter().position(|x| *x == w).map(|i| all.len() - i);
        // a list lifts it for a moment
        let still = |after: &str| {
            let begun = Instant::now();
            loop {
                let now = front();
                assert_ne!(now.0, pid, "it came to the front after: {after}");
                if far(&now.1) == far(&before.1) { break }
                assert!(begun.elapsed() < Duration::from_millis(600), "it does not lie as far behind as before, after: {after}. {:?} and not {:?}", far(&now.1), far(&before.1));
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        assert_ne!(before.0, pid);
        assert_eq!((win::title(w), screen::frame(w).is_some()), (format!("{TITLE} - {NAME}"), true));
        assert_eq!((dive_desk::hands::process_name(w).to_lowercase(), dive_desk::hands::windows().iter().any(|x| x.0 == w)), (NAME.to_lowercase(), true));
        let used = Arc::<AtomicUsize>::default();
        let (h, eyes, b) = beside::with(true, Box::new(Theirs(used.clone())));
        h.starts();
        h.begin();
        h.focus(w).unwrap();
        assert_eq!(b.window(), w);
        still("focus");
        let took: Vec<Duration> = (0..5).map(|_| { let t = Instant::now(); eyes.read(w, screen::screens()[0], 3.0).unwrap(); t.elapsed() }).collect();
        println!("reads a window of 320 controls in {took:?}");
        let look = |eyes: &Eyes| eyes.look(3.0, None, &[]);
        let v = look(&eyes);
        still("look");
        assert_eq!((get(&v.elements, "button", "Press me").state.as_str(), get(&v.elements, "button", "Off").state.as_str(), get(&v.elements, "checkbox", "Tick").state.as_str()), ("", "disabled", "off"));
        assert!(get(&v.elements, "button", "Cell 299").b <= screen::frame(w).unwrap().3);
        assert!(!format!("{:?}", v.elements).contains("hunter2"));
        let mid = |all: &[Element], role: &str, name: &str| get(all, role, name).center();
        let said = |what: &str| { let t = Instant::now(); loop { if look(&eyes).elements.iter().any(|e| e.name == what) { return } assert!(t.elapsed() < Duration::from_secs(3), "it does not say “{what}”: {:?}", look(&eyes).elements.iter().filter(|e| e.role == "text").collect::<Vec<_>>()) } };
        let click = |(x, y): (f64, f64)| h.click(x, y, "left", 1, None).unwrap();
        click(mid(&v.elements, "button", "Press me"));
        said("It was pressed");
        still("press");
        let (x, y) = mid(&v.elements, "slider", "Volume");
        assert_eq!(eyes.set_value(x as i32, y as i32, "75").unwrap(), "75");
        still("slider");
        if alone() {
            let (x, y) = mid(&v.elements, "combobox", "Colour");
            assert_eq!(eyes.set_value(x as i32, y as i32, "green").unwrap(), "Green");
            said("The colour is Green");
            still("choose");
            let no = eyes.set_value(x as i32, y as i32, "Pink").unwrap_err().to_string();
            assert!(no.contains("Red") && no.contains("Blue"), "{no}");
            still("choose what is not there");
        }
        // the keyboard goes to that window alone
        let field = mid(&v.elements, "edit", "Name");
        assert!(eyes.takes_text(field.0 as i32, field.1 as i32));
        click(field);
        still("click field");
        h.type_text("Käse, 2×").unwrap();
        let until = |what: &str| { let t = Instant::now(); while eyes.written().as_deref() != Some(what) { assert!(t.elapsed() < Duration::from_secs(3), "{:?} and not {what:?}", eyes.written()); std::thread::sleep(Duration::from_millis(20)) } };
        until("Käse, 2×");
        still("type");
        assert_eq!(eyes.cursor_at(field.0 as i32, field.1 as i32), Some(true));
        h.keys("ctrl+a").unwrap();
        h.type_text("new").unwrap();
        until("new");
        still("ctrl+a type");
        h.keys("ctrl+backspace").unwrap();
        until("");
        still("backspace");
        if alone() { frames(&h, w) }
        assert_eq!(used.load(SeqCst), 0, "their mouse or keyboard was used");
    }

    fn until(what: &str, is: &dyn Fn() -> bool) {
        let begun = Instant::now();
        while !is() { assert!(begun.elapsed() < Duration::from_secs(3), "{what} did not happen"); std::thread::sleep(Duration::from_millis(10)) }
        println!("{what}: {:?}", begun.elapsed());
    }
    /// Its size and its place, by the buttons in its corner and by the keys that Windows has for that.
    fn frames(h: &Hands, w: isize) {
        let there = || dive_mac::windows::one(w).is_some_and(|w| w.shown);
        let is = |a: dive_types::Area| move || screen::frame(w).is_some_and(|f| (f.0 - a.0).abs() < 3 && (f.1 - a.1).abs() < 3 && (f.2 - a.2).abs() < 3 && (f.3 - a.3).abs() < 3);
        let (was, all) = (screen::frame(w).unwrap(), screen::work_area(screen::screens()[0]));
        let half = all.0 + (all.2 - all.0) / 2;
        corner(w, Corner::Fill).unwrap();
        until("filling the screen", &is(all));
        corner(w, Corner::Back).unwrap();
        until("going back", &is(was));
        for (keys, area) in [("win+left", (all.0, all.1, half, all.3)), ("win+right", (half, all.1, all.2, all.3)), ("win+up", all)] { h.keys(keys).unwrap(); until(keys, &is(area)) }
        h.keys("win+down").unwrap();
        until("minimising", &|| !there());
        corner(w, Corner::Back).unwrap();
        until("coming back", &there);
        corner(w, Corner::Close).unwrap();
        until("closing", &|| !there());
    }

    /// In front, with their mouse and their keyboard.
    fn seen(w: isize, pid: i32) {
        let (h, eyes) = (Hands::new(), Eyes::new());
        let (theirs, mouse) = (screen::front(), win::cursor());
        h.begin();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| in_front(&h, &eyes, w, pid)));
        if theirs != 0 { let _ = h.focus(theirs); }
        let _ = h.move_to(mouse.0.into(), mouse.1.into());
        if let Err(e) = result { std::panic::resume_unwind(e) }
    }
    fn in_front(h: &Hands, eyes: &Eyes, w: isize, pid: i32) {
        let here = || assert!(alone(), "somebody is back");
        h.focus(w).unwrap();
        until("coming to the front", &|| screen::front() == w && dive_mac::windows::active() == pid);
        let look = || eyes.look(3.0, None, &[]).elements;
        let shows = |what: &str| until(what, &|| look().iter().any(|e| e.name == what));
        let click = |role: &str, name: &str, times: u32| { here(); let (x, y) = get(&look(), role, name).center(); h.click(x, y, "left", times, None).unwrap() };
        let keys = |k: &str| { here(); h.keys(k).unwrap() };
        click("button", "Press me", 1);
        shows("It was pressed");
        keys("ctrl+m");
        shows("The menu was used");
        // what the text around the cursor is, as dictating needs it
        let around = |b: &str, sel: &str, a: &str| { let want = Some(Some([b.to_string(), sel.to_string(), a.to_string()])); let t = Instant::now(); while screen::around(100, 100) != want { assert!(t.elapsed() < Duration::from_secs(2), "{:?} and not {want:?}", screen::around(100, 100)); std::thread::sleep(Duration::from_millis(10)) } };
        click("edit", "Name", 1);
        h.type_text("Käse, 2× 😀").unwrap();
        around("Käse, 2× 😀", "", "");
        keys("ctrl+a");
        around("", "Käse, 2× 😀", "");
        h.type_text("eins zwei drei").unwrap();
        keys("ctrl+left");
        around("eins zwei ", "", "drei");
        keys("shift+home");
        around("", "eins zwei ", "drei");
        keys("end");
        around("eins zwei drei", "", "");
        keys("ctrl+backspace");
        around("eins zwei ", "", "");
        keys("ctrl+z");
        around("eins zwei drei", "", "");
        // a list, opened and chosen from with the mouse
        click("combobox", "Colour", 1);
        until("the list", &|| look().iter().any(|e| e.role == "menuitem" && e.name == "Blue"));
        click("menuitem", "Blue", 1);
        shows("The colour is Blue");
        let slider = || get(&look(), "slider", "Volume").clone();
        let value = |e: &Element| e.state.chars().filter(|c| c.is_ascii_digit() || *c == '.').collect::<String>().parse::<f64>().unwrap_or_else(|_| panic!("{e:?}"));
        let s = slider();
        let before = value(&s);
        here();
        h.drag(&[(s.l as f64 + (s.r - s.l) as f64 * 0.2, s.center().1), (s.l as f64 + (s.r - s.l) as f64 * 0.8, s.center().1)], "left", None).unwrap();
        until("dragging the slider", &|| value(&slider()) > before + 30.0);
        // a new title is heard, and not looked for
        std::thread::scope(|s| {
            let watch = dive_mac::watch::Watch::new();
            s.spawn(|| { std::thread::sleep(Duration::from_millis(300)); keys("ctrl+r") });
            until("a new title", &|| { watch.wait(1.0); win::title(w).starts_with("Renamed") });
        });
        assert!(dive_desk::hands::since_theirs() > 600.0, "what Dive did itself is taken for theirs");
    }
}
