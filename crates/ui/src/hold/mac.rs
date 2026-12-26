//! A Mac: three windows with a black that nobody can see, because clicks fall through where there is nothing at all. None of them ever has the keyboard.
use super::{Mouse, What};
use crate::window::{Area, Event, Hand, Pane, all_children, focused_in, hit_in, mouse_at, noted, pane, tracks};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSCursor, NSEvent, NSView};
use objc2_core_foundation::{CGPoint, CGRect};

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "DiveHandle"]
    #[ivars = What]
    struct Handle;
    impl Handle {
        #[unsafe(method(acceptsFirstMouse:))]
        fn first_click(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(mouseMoved:))]
        fn moved(&self, e: &NSEvent) { self.tell(Mouse::Move, e) }
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, e: &NSEvent) { self.tell(Mouse::Move, e) }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, _: &NSEvent) {}
        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, e: &NSEvent) { self.tell(Mouse::Move, e) }
        #[unsafe(method(mouseDown:))]
        fn down(&self, e: &NSEvent) { self.tell(Mouse::Down, e) }
        #[unsafe(method(mouseUp:))]
        fn up(&self, e: &NSEvent) { self.tell(Mouse::Up, e) }
        #[unsafe(method(cursorUpdate:))]
        fn cursor(&self, _: &NSEvent) { NSCursor::pointingHandCursor().set() }

        #[unsafe(method(accessibilityChildren))]
        fn children(&self) -> *mut AnyObject { all_children(self) }
        #[unsafe(method(accessibilityFocusedUIElement))]
        fn focused(&self) -> *mut AnyObject { focused_in(self) }
        #[unsafe(method(accessibilityHitTest:))]
        fn hit(&self, at: CGPoint) -> *mut AnyObject { hit_in(self, at) }
    }
);
impl Handle {
    fn tell(&self, m: Mouse, e: &NSEvent) {
        let (x, y) = mouse_at(e);
        noted(Event::Hold(*self.ivars(), m, x, y));
    }
}
pub(crate) fn make(m: MainThreadMarker) -> Result<[Hand; 3], &'static str> {
    let all = [What::Dot, What::Yes, What::No].map(|what| {
        let me = Handle::alloc(m).set_ivars(what);
        let v: Retained<Handle> = unsafe { msg_send![super(me), initWithFrame: CGRect::default()] };
        tracks(&v);
        let h = Pane::make(m, Area { left: 0, top: 0, right: 1, bottom: 1 }, true, None, &v);
        // nothing of it takes the mouse yet
        if let Some(p) = pane(h) { p.setIgnoresMouseEvents(true) }
        h
    });
    if all.iter().any(|h| h.is_invalid()) { Err("the handles could not be made") } else { Ok(all) }
}
/// Over this place on the screen. anew: it took no mouse until now.
pub(super) fn lay(h: Hand, [left, top, right, bottom]: [i32; 4], anew: bool) {
    let Some(p) = pane(h) else { return };
    p.put(Area { left, top, right, bottom });
    p.settle();
    if anew { p.setIgnoresMouseEvents(false) }
    p.orderFrontRegardless();
}
/// It takes the mouse nowhere. stays: it is there all the same.
pub(super) fn lift(h: Hand, stays: bool) {
    let Some(p) = pane(h) else { return };
    p.setIgnoresMouseEvents(true);
    if stays { p.orderFrontRegardless() } else { p.orderOut(None) }
}
pub(super) fn hide(h: Hand) {
    if let Some(p) = pane(h) { p.orderOut(None) }
}
pub(super) fn destroy(h: Hand) {
    crate::window::gone(h);
}
