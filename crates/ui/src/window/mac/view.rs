//! The window itself, what macOS tells it about the mouse and the keyboard, and how text gets into it.
use super::*;
use accesskit_macos::{Adapter, NSPoint as Point};
use objc2::runtime::{ProtocolObject, Sel};
use objc2::{DefinedClass, MainThreadOnly};
use objc2_foundation::{NSAttributedString, NSAttributedStringKey, NSNotFound, NSNotification, NSRange, NSRangePointer, NSUInteger};

/// One of Dive's windows, and what a screen reader is told about it.
struct Ours {
    h: Hand,
    pane: Retained<Pane>,
    reader: Option<Adapter>,
}
thread_local! {
    static OURS: RefCell<Vec<Ours>> = const { RefCell::new(vec![]) };
}
pub(crate) fn ours() -> Vec<Hand> {
    OURS.with(|o| o.borrow().iter().map(|o| o.h).collect())
}
pub(crate) fn pane(h: Hand) -> Option<Retained<Pane>> {
    OURS.with(|o| o.borrow().iter().find(|o| o.h == h).map(|o| o.pane.clone()))
}
/// None when a reader is being told something already.
pub(crate) fn reads<T>(h: Hand, f: impl FnOnce(&mut Adapter) -> T) -> Option<T> {
    OURS.with(|o| o.try_borrow_mut().ok()?.iter_mut().find(|o| o.h == h)?.reader.as_mut().map(f))
}
pub(crate) fn read_by(h: Hand, acts: Acts) {
    let Some(view) = pane(h).and_then(|p| p.contentView()) else { return };
    // SAFETY: the view is there, and this is the main thread.
    let reader = unsafe { Adapter::new(Retained::as_ptr(&view).cast_mut().cast(), false, acts) };
    OURS.with(|o| if let Some(o) = o.borrow_mut().iter_mut().find(|o| o.h == h) { o.reader = Some(reader) });
}
pub(crate) fn gone(h: Hand) {
    let it = OURS.with(|o| { let mut o = o.borrow_mut(); o.iter().position(|o| o.h == h).map(|i| o.remove(i)) });
    if let Some(it) = it {
        drop(it.reader);
        it.pane.setDelegate(None);
        it.pane.orderOut(None);
        it.pane.close();
        // it may be in the middle of telling something, so it stays until that is over
        let _ = Retained::autorelease_ptr(it.pane);
        // Timers of AppKit itself use it too, and AppKit only lets go of that after an event. While nobody touches anything there is none, so here is one that says nothing.
        let nothing = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(NSEventType::ApplicationDefined, CGPoint::default(), NSEventModifierFlags::empty(), 0.0, 0, None, 0, 0, 0);
        if let (Some(m), Some(e)) = (MainThreadMarker::new(), nothing) { NSApplication::sharedApplication(m).postEvent_atStart(&e, false) }
    }
}
/// The tree comes with the next turn.
struct Later;
impl accesskit::ActivationHandler for Later {
    fn request_initial_tree(&mut self) -> Option<accesskit::TreeUpdate> {
        push(Event::Reader);
        dive_mac::later(|_| turn());
        None
    }
}
pub(crate) fn who(v: &NSView) -> Hand {
    v.window().map_or(Hand::default(), |w| Hand(w.windowNumber()))
}
// What a reader asks the view of a window for.
pub(crate) fn all_children(v: &NSView) -> *mut AnyObject {
    reads(who(v), |a| a.view_children(&mut Later).cast()).unwrap_or(std::ptr::null_mut())
}
pub(crate) fn focused_in(v: &NSView) -> *mut AnyObject {
    reads(who(v), |a| a.focus(&mut Later).cast()).unwrap_or(std::ptr::null_mut())
}
pub(crate) fn hit_in(v: &NSView, at: CGPoint) -> *mut AnyObject {
    reads(who(v), |a| a.hit_test(Point { x: at.x, y: at.y }, &mut Later).cast()).unwrap_or(std::ptr::null_mut())
}

// ---- the window ----

pub(crate) struct Has {
    /// it may have the keyboard
    takes: Cell<bool>,
    /// where it is to be as soon as its next picture is there
    waits: Cell<Option<Area>>,
    /// for a test: so many pixels to a point
    dense: Option<f32>,
}
define_class!(
    /// A window without a frame. It can have the keyboard while another app stays the active one, as the search of macOS does.
    #[unsafe(super(NSPanel))]
    #[thread_kind = MainThreadOnly]
    #[name = "DivePane"]
    #[ivars = Has]
    pub(crate) struct Pane;
    impl Pane {
        #[unsafe(method(canBecomeKeyWindow))]
        fn can_be_key(&self) -> bool { self.ivars().takes.get() }
        #[unsafe(method(canBecomeMainWindow))]
        fn can_be_main(&self) -> bool { false }
        /// It goes where it is told to. AppKit would keep it on one screen.
        #[unsafe(method(constrainFrameRect:toScreen:))]
        fn constrain(&self, r: CGRect, _: Option<&NSScreen>) -> CGRect { r }
        #[unsafe(method(accessibilityFocusedUIElement))]
        fn focused(&self) -> *mut AnyObject { self.contentView().map_or(std::ptr::null_mut(), |v| focused_in(&v)) }
    }
);
impl Pane {
    /// Makes one and remembers it. above: over everything, menus as well.
    pub(crate) fn make(m: MainThreadMarker, a: Area, above: bool, dense: Option<f32>, view: &NSView) -> Hand {
        let me = Self::alloc(m).set_ivars(Has { takes: Cell::new(false), waits: Cell::new(None), dense });
        let style = NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel;
        let p: Retained<Pane> = unsafe { msg_send![super(me), initWithContentRect: upward(a), styleMask: style, backing: NSBackingStoreType::Buffered, defer: false] };
        unsafe { p.setReleasedWhenClosed(false) };
        p.setOpaque(false);
        p.setHasShadow(false);
        p.setColorSpace(Some(&NSColorSpace::sRGBColorSpace())); // that of the pictures. Else the processor converts each of them for the screen
        p.setHidesOnDeactivate(false);
        p.setCanHide(false);
        p.setAnimationBehavior(NSWindowAnimationBehavior::None);
        p.setLevel(if above { 1000 } else { NSFloatingWindowLevel });
        let stays = if above { NSWindowCollectionBehavior::Stationary } else { NSWindowCollectionBehavior::Transient };
        p.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::FullScreenAuxiliary | NSWindowCollectionBehavior::IgnoresCycle | stays);
        // where there is nothing at all a click would fall through
        let ground = if above { NSColor::colorWithSRGBRed_green_blue_alpha(0.0, 0.0, 0.0, 1.0 / 255.0) } else { NSColor::clearColor() };
        p.setBackgroundColor(Some(&ground));
        p.setTitle(ns_string!("Dive"));
        p.setContentView(Some(view));
        let h = Hand(p.windowNumber());
        OURS.with(|o| o.borrow_mut().push(Ours { h, pane: p, reader: None }));
        h
    }
    pub(crate) fn takes(&self, on: bool) {
        self.ivars().takes.set(on);
    }
    /// How many real pixels there are to a point.
    pub(crate) fn dense(&self) -> f32 {
        self.ivars().dense.unwrap_or(self.backingScaleFactor() as f32)
    }
    /// Where it is, or is about to be.
    pub(crate) fn there(&self) -> Area {
        self.ivars().waits.get().unwrap_or_else(|| downward(self.frame()))
    }
    pub(crate) fn put(&self, a: Area) {
        let size = |a: Area| (a.right - a.left, a.bottom - a.top);
        let same = size(a) == size(downward(self.frame()));
        self.ivars().waits.set(Some(a));
        if same { self.settle() }
    }
    /// Goes where it is to be.
    pub(crate) fn settle(&self) {
        if let Some(a) = self.ivars().waits.get() {
            self.setFrame_display(upward(a), false);
            self.ivars().waits.set(None);
        }
    }
}
/// The mouse is told to this view also while another app is the active one.
pub(crate) fn tracks(v: &NSView) {
    let how = NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::CursorUpdate | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
    let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), CGRect::default(), how, Some(v), None) };
    v.addTrackingArea(&area);
}
pub(super) fn window(m: MainThreadMarker, a: Area, dense: Option<f32>) -> Hand {
    let me = View::alloc(m).set_ivars(Writes::default());
    let v: Retained<View> = unsafe { msg_send![super(me), initWithFrame: CGRect { origin: CGPoint::default(), size: upward(a).size }] };
    v.setLayer(Some(&CALayer::new()));
    v.setWantsLayer(true);
    tracks(&v);
    let h = Pane::make(m, a, false, dense, &v);
    if let Some(p) = pane(h) {
        p.setDelegate(Some(ProtocolObject::from_ref(&*v)));
        p.makeFirstResponder(Some(&v));
    }
    h
}

// ---- what is in it ----

#[derive(Default)]
struct Writes {
    /// a field for text has the keyboard
    on: Cell<bool>,
    /// an input method has something that is not finished
    begun: Cell<bool>,
}
fn view(h: Hand) -> Option<Retained<View>> {
    pane(h)?.contentView()?.downcast::<View>().ok()
}
/// Whether text is written now, and whether an input method is at something in the field.
pub(super) fn writes(h: Hand, on: bool, begun: bool) {
    let Some(v) = view(h) else { return };
    v.ivars().on.set(on);
    if !begun && v.ivars().begun.replace(false) {
        // it went elsewhere in the middle of a word
        if let Some(c) = NSView::inputContext(&v) { c.discardMarkedText() }
    }
}
/// The caret stands somewhere else.
pub(super) fn moved(h: Hand) {
    if let Some(c) = view(h).and_then(|v| v.inputContext()) { c.invalidateCharacterCoordinates() }
}
pub(super) fn held(f: NSEventModifierFlags) -> Held {
    // where Windows has Ctrl for whole words, a Mac has Option
    Held { shift: f.contains(NSEventModifierFlags::Shift), ctrl: f.contains(NSEventModifierFlags::Option) }
}
fn plain(s: &AnyObject) -> String {
    match s.downcast_ref::<NSAttributedString>() {
        Some(s) => s.string().to_string(),
        None => s.downcast_ref::<NSString>().map_or(String::new(), ToString::to_string),
    }
}
/// This part of what is in the field.
fn written(r: NSRange) -> Option<Retained<NSAttributedString>> {
    let all: Vec<u16> = asked(|r| r.app.field().filter(|f| !f.secret).map(|f| f.shown().text))?.encode_utf16().collect();
    let part = all.get(r.location..r.location.checked_add(r.length)?.min(all.len())).filter(|p| !p.is_empty())?;
    Some(NSAttributedString::from_nsstring(&NSString::from_str(&String::from_utf16_lossy(part))))
}
/// What a key does by itself, where no text is written.
fn meant(e: &NSEvent) -> Option<Press> {
    let (f, again) = (e.modifierFlags(), e.isARepeat());
    let (held, far) = (held(f), f.contains(NSEventModifierFlags::Command));
    let key = match e.keyCode() {
        36 | 76 => Key::Enter,
        48 => Key::Tab,
        49 => Key::Space,
        51 if far => return Some(Press::Rest(Move::Start)),
        51 => Key::Back,
        53 => Key::Esc,
        115 => Key::Home,
        116 => Key::PageUp,
        117 => Key::Delete,
        119 => Key::End,
        121 => Key::PageDown,
        123 if far => Key::Home,
        124 if far => Key::End,
        123 => Key::Left,
        124 => Key::Right,
        125 => Key::Down,
        126 => Key::Up,
        _ => return None,
    };
    Some(Press::Key(key, held, again))
}
/// What a key does together with Command.
fn with_command(e: &NSEvent) -> Option<Event> {
    let (f, again) = (e.modifierFlags(), e.isARepeat());
    if !f.contains(NSEventModifierFlags::Command) || f.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Option) {
        return None;
    }
    let letter = |c: char| Press::Key(Key::Letter(c), Held { shift: f.contains(NSEventModifierFlags::Shift), ctrl: true }, again);
    // with Command also a keyboard with other letters says these
    Some(match e.characters()?.to_string().to_lowercase().as_str() {
        "w" => Event::Close,
        "." => Event::Key(Press::Key(Key::Esc, Held::default(), again)),
        "c" => Event::Key(Press::Copy),
        "x" => Event::Key(Press::Cut),
        "v" => Event::Key(Press::Paste),
        "a" => Event::Key(letter('a')),
        "z" => Event::Key(letter('z')),
        _ => return None,
    })
}
/// What macOS makes of a key where text is written.
fn command(s: Sel, shift: bool, again: bool) -> Option<Press> {
    let name = s.name().to_str().unwrap_or("").trim_end_matches(':');
    let (name, marks) = name.strip_suffix("AndModifySelection").map_or((name, false), |n| (n, true));
    let (letter, word) = (Held { shift: marks, ctrl: false }, Held { shift: marks, ctrl: true });
    let (key, held) = match name {
        "insertNewline" | "insertLineBreak" | "insertNewlineIgnoringFieldEditor" => (Key::Enter, Held { shift, ctrl: false }),
        "insertTab" | "insertTabIgnoringFieldEditor" => (Key::Tab, letter),
        "insertBacktab" => (Key::Tab, Held { shift: true, ctrl: false }),
        "cancelOperation" => (Key::Esc, letter),
        "moveLeft" | "moveBackward" => (Key::Left, letter),
        "moveRight" | "moveForward" => (Key::Right, letter),
        "moveWordLeft" | "moveWordBackward" => (Key::Left, word),
        "moveWordRight" | "moveWordForward" => (Key::Right, word),
        "moveUp" => (Key::Up, letter),
        "moveDown" => (Key::Down, letter),
        "moveToBeginningOfLine" | "moveToLeftEndOfLine" | "moveToBeginningOfParagraph" | "moveToBeginningOfDocument" | "moveParagraphBackward" | "scrollToBeginningOfDocument" => (Key::Home, Held { shift: marks || shift && name.starts_with("scroll"), ctrl: false }),
        "moveToEndOfLine" | "moveToRightEndOfLine" | "moveToEndOfParagraph" | "moveToEndOfDocument" | "moveParagraphForward" | "scrollToEndOfDocument" => (Key::End, Held { shift: marks || shift && name.starts_with("scroll"), ctrl: false }),
        "scrollPageUp" | "pageUp" => (Key::PageUp, letter),
        "scrollPageDown" | "pageDown" => (Key::PageDown, letter),
        "deleteBackward" | "deleteBackwardByDecomposingPreviousCharacter" => (Key::Back, letter),
        "deleteForward" => (Key::Delete, letter),
        "deleteWordBackward" => (Key::Back, word),
        "deleteWordForward" => (Key::Delete, word),
        "deleteToBeginningOfLine" | "deleteToBeginningOfParagraph" => return Some(Press::Rest(Move::Start)),
        "deleteToEndOfLine" | "deleteToEndOfParagraph" => return Some(Press::Rest(Move::End)),
        _ => return None,
    };
    Some(Press::Key(key, held, again))
}

define_class!(
    /// The inside of the window.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DiveView"]
    #[ivars = Writes]
    struct View;
    unsafe impl NSObjectProtocol for View {}
    unsafe impl NSWindowDelegate for View {
        #[unsafe(method(windowDidBecomeKey:))]
        fn became_key(&self, _: &NSNotification) { noted(Event::Active(true)) }
        #[unsafe(method(windowDidResignKey:))]
        fn no_key(&self, _: &NSNotification) { noted(Event::Active(false)) }
        #[unsafe(method(windowDidMove:))]
        fn went(&self, _: &NSNotification) { noted(Event::Size) }
        #[unsafe(method(windowDidResize:))]
        fn grew(&self, _: &NSNotification) { noted(Event::Size) }
        #[unsafe(method(windowShouldClose:))]
        fn closes(&self, _: &NSWindow) -> bool { noted(Event::Close); false }
    }
    impl View {
        #[unsafe(method(acceptsFirstResponder))]
        fn first(&self) -> bool { true }
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_click(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn other_pixels(&self) { noted(Event::Dpi(0)) }
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn other_colors(&self) { noted(Event::Screens) }

        #[unsafe(method(mouseMoved:))]
        fn moved(&self, e: &NSEvent) { self.mouse(e) }
        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, e: &NSEvent) { self.mouse(e) }
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, e: &NSEvent) { self.mouse(e) }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, _: &NSEvent) { noted(Event::Left) }
        #[unsafe(method(cursorUpdate:))]
        fn cursor(&self, _: &NSEvent) { point() }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) {
            let (x, y, ..) = self.at(e);
            noted(Event::Down(x, y, e.clickCount().max(1) as u32));
        }
        #[unsafe(method(mouseUp:))]
        fn up(&self, e: &NSEvent) {
            let (x, y, ..) = self.at(e);
            noted(Event::Up(x, y));
        }
        #[unsafe(method(scrollWheel:))]
        fn wheel(&self, e: &NSEvent) {
            let (x, y, ..) = self.at(e);
            // two fingers say how far, a wheel says how many lines
            let slides = e.hasPreciseScrollingDeltas();
            let by = -e.scrollingDeltaY() as f32 * if slides { 1.0 } else { 100.0 / 3.0 };
            if by != 0.0 { noted(Event::Wheel(x, y, by, slides)) }
        }

        #[unsafe(method(keyDown:))]
        fn key(&self, e: &NSEvent) {
            NSCursor::setHiddenUntilMouseMoves(self.ivars().on.get() && !QUIET.get());
            if self.ivars().on.get() { return self.interpretKeyEvents(&NSArray::from_slice(&[e])) }
            let written = asked(|r| r.app.field().map(|_| ())).is_some();
            match meant(e) {
                Some(Press::Key(Key::Space, ..)) if written => self.typed(e),
                Some(k) => noted(Event::Key(k)),
                None => self.typed(e),
            }
        }
        /// Keys together with Command. They come here first.
        #[unsafe(method(performKeyEquivalent:))]
        fn shortcut(&self, e: &NSEvent) -> bool {
            let does = with_command(e);
            let mine = does.is_some();
            if let Some(does) = does { noted(does) }
            mine
        }
        /// Only where text is written there is something for an input method, or for the list of emoji.
        #[unsafe(method_id(inputContext))]
        fn context(&self) -> Option<Retained<NSTextInputContext>> {
            if self.ivars().on.get() { unsafe { msg_send![super(self), inputContext] } } else { None }
        }

        #[unsafe(method(accessibilityChildren))]
        fn children(&self) -> *mut AnyObject { all_children(self) }
        #[unsafe(method(accessibilityFocusedUIElement))]
        fn focused(&self) -> *mut AnyObject { focused_in(self) }
        #[unsafe(method(accessibilityHitTest:))]
        fn hit(&self, at: CGPoint) -> *mut AnyObject { hit_in(self, at) }
    }
    unsafe impl NSTextInputClient for View {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert(&self, s: &AnyObject, over: NSRange) {
            self.takes(over);
            self.ivars().begun.set(false);
            let s: String = plain(s).chars().filter(|c| !c.is_control()).collect();
            noted(if s.is_empty() { Event::Compose(None) } else { Event::Text(s) });
        }
        #[unsafe(method(doCommandBySelector:))]
        fn does(&self, s: Sel) {
            let e = NSApplication::sharedApplication(self.mtm()).currentEvent();
            let shift = e.as_ref().is_some_and(|e| e.modifierFlags().contains(NSEventModifierFlags::Shift));
            let again = e.is_some_and(|e| e.r#type() == NSEventType::KeyDown && e.isARepeat());
            if let Some(k) = command(s, shift, again) { noted(Event::Key(k)) }
        }
        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn marks(&self, s: &AnyObject, at: NSRange, over: NSRange) {
            self.takes(over);
            let s = plain(s);
            self.ivars().begun.set(!s.is_empty());
            noted(Event::Compose(Some((s, at.location + at.length)).filter(|s| !s.0.is_empty())));
        }
        /// What is begun stays as it is.
        #[unsafe(method(unmarkText))]
        fn done(&self) {
            self.ivars().begun.set(false);
            if let Some((s, _)) = asked(|r| r.app.field()?.compose.clone()) { noted(Event::Text(s)) }
        }
        #[unsafe(method(selectedRange))]
        fn selected(&self) -> NSRange {
            let Some(s) = asked(|r| Some(r.app.field()?.shown())) else { return NSRange::new(NSNotFound as usize, 0) };
            if s.composing.is_some() { NSRange::new(s.caret, 0) } else { NSRange::new(s.marked.0, s.marked.1 - s.marked.0) }
        }
        #[unsafe(method(markedRange))]
        fn marked(&self) -> NSRange {
            asked(|r| r.app.field()?.shown().composing).map_or(NSRange::new(NSNotFound as usize, 0), |(a, b)| NSRange::new(a, b - a))
        }
        #[unsafe(method(hasMarkedText))]
        fn has_marked(&self) -> bool { asked(|r| r.app.field()?.shown().composing).is_some() }
        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn part(&self, r: NSRange, is: NSRangePointer) -> Option<Retained<NSAttributedString>> {
            let part = written(r);
            // SAFETY: macOS gives nothing or a place for it.
            if let (Some(is), Some(p)) = (unsafe { is.as_mut() }, &part) { *is = NSRange::new(r.location, p.length()) }
            part
        }
        #[unsafe(method_id(validAttributesForMarkedText))]
        fn looks(&self) -> Retained<NSArray<NSAttributedStringKey>> { NSArray::new() }
        /// Where on the screen these letters stand: a list of words or of accents goes next to them.
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn stand(&self, of: NSRange, is: NSRangePointer) -> CGRect {
            if let Some(is) = unsafe { is.as_mut() } { *is = of }
            asked(|r| {
                let (a, b) = (r.app.letter(of.location)?, r.app.letter(of.location.saturating_add(of.length))?);
                let (off, whole) = (r.app.off, r.whole);
                let px = |v: f32| (v * r.scale).round() as i32;
                let (left, top) = (whole.left + px(a.x + off.0), whole.top + px(a.y + off.1));
                Some(upward(Area { left, top, right: (whole.left + px(b.x + off.0)).max(left + 1), bottom: top + px(a.h) }))
            }).unwrap_or_default()
        }
        #[unsafe(method(characterIndexForPoint:))]
        fn index(&self, _: CGPoint) -> NSUInteger { NSNotFound as usize }
    }
);
impl View {
    /// Where the mouse was then: in the window, and on the screen.
    fn at(&self, e: &NSEvent) -> (i32, i32, i32, i32) {
        let (x, y) = mouse_at(e);
        let a = pane(who(self)).map_or(Area::default(), |p| p.there());
        (x - a.left, y - a.top, x, y)
    }
    fn mouse(&self, e: &NSEvent) {
        let (x, y, a, b) = self.at(e);
        noted(Event::Move(x, y, a, b));
    }
    /// Letters as they are, without any input method.
    fn typed(&self, e: &NSEvent) {
        if e.modifierFlags().intersects(NSEventModifierFlags::Command | NSEventModifierFlags::Control) { return }
        // keys without letters have places in a part of Unicode that belongs to nobody
        let s: String = e.characters().map(|c| c.to_string()).unwrap_or_default().chars().filter(|c| !c.is_control() && !('\u{f700}'..='\u{f8ff}').contains(c)).collect();
        if !s.is_empty() { noted(Event::Text(s)) }
    }
    /// What comes next replaces these letters. Without any it is written at the caret.
    fn takes(&self, r: NSRange) {
        if r.location != NSNotFound as usize && asked(|r| r.app.field()?.compose.as_ref().map(|_| ())).is_none() { noted(Event::Key(Press::Take(r.location, r.location + r.length))) }
    }
}
