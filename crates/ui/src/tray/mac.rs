//! A Mac: an icon in the menu bar with its menu. It belongs to the main thread.
use super::{Face, Say};
use crate::paint::Shot;
use dive_types::{Value, json};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{NSImage, NSMenu, NSMenuItem, NSStatusBar, NSStatusItem, NSVariableStatusItemLength};
use objc2_core_foundation::{CFData, CGSize};
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo};
use objc2_foundation::{NSObject, NSObjectProtocol, NSString, ns_string};

define_class!(
    /// Is told what was picked in the menu.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "DiveTray"]
    #[ivars = Say]
    struct Picks;
    unsafe impl NSObjectProtocol for Picks {}
    impl Picks {
        #[unsafe(method(open:))]
        fn open(&self, _: &AnyObject) { (self.ivars())("open", Value::Null) }
        #[unsafe(method(listen:))]
        fn listen(&self, _: &AnyObject) { (self.ivars())("listen", json!(true)) }
        #[unsafe(method(stop:))]
        fn stop(&self, _: &AnyObject) { (self.ivars())("listen", json!(false)) }
        #[unsafe(method(quit:))]
        fn quit(&self, _: &AnyObject) { (self.ivars())("quit", Value::Null) }
    }
);
pub struct Icon {
    item: Retained<NSStatusItem>,
    menu: Menu,
}
impl Icon {
    /// say: "open", "listen" with on or off, "quit".
    pub fn start(say: Say) -> Icon {
        let menu = Menu::new(say);
        let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
        item.setMenu(Some(&menu.all));
        Icon { item, menu }
    }
    pub fn show(&self, f: Face) {
        let Some(m) = MainThreadMarker::new() else { return };
        if let Some(b) = self.item.button(m) {
            b.setImage(picture(if f.listening || f.by_key { &f.awake } else { &f.asleep }).as_deref());
            b.setToolTip(Some(ns_string!("Dive")));
        }
        self.menu.show(&f);
    }
}
impl Drop for Icon {
    fn drop(&mut self) {
        NSStatusBar::systemStatusBar().removeStatusItem(&self.item);
    }
}
pub struct Menu {
    pub all: Retained<NSMenu>,
    /// the line that changes
    listens: Retained<NSMenuItem>,
    #[allow(dead_code)] // a menu does not hold on to who it tells
    picks: Retained<Picks>,
}
impl Menu {
    pub fn new(say: Say) -> Menu {
        let m = MainThreadMarker::new().expect("a menu belongs to the main thread");
        let picks: Retained<Picks> = unsafe { msg_send![super(Picks::alloc(m).set_ivars(say)), init] };
        let all = NSMenu::new(m);
        all.setAutoenablesItems(false);
        let line = |name: &str, does| {
            // SAFETY: Picks has all of these.
            let i = unsafe { NSMenuItem::initWithTitle_action_keyEquivalent(NSMenuItem::alloc(m), &NSString::from_str(name), Some(does), ns_string!("")) };
            unsafe { i.setTarget(Some(&picks)) };
            i
        };
        let listens = line("Stop listening", sel!(stop:));
        all.addItem(&line("Open Dive", sel!(open:)));
        all.addItem(&listens);
        all.addItem(&NSMenuItem::separatorItem(m));
        all.addItem(&line("Quit", sel!(quit:)));
        Menu { all, listens, picks }
    }
    pub fn show(&self, f: &Face) {
        self.listens.setTitle(if f.listening { ns_string!("Stop listening") } else { ns_string!("Start listening") });
        unsafe { self.listens.setAction(Some(if f.listening { sel!(stop:) } else { sel!(listen:) })) };
        self.listens.setEnabled(!f.by_key);
    }
}
/// The menu bar takes only the shape and colors it itself: black on a light one, white on a dark one.
pub fn picture(s: &Shot) -> Option<Retained<NSImage>> {
    let (w, h) = (s.w as usize, s.h as usize);
    let (from, colors) = (CGDataProvider::with_cf_data(Some(&CFData::from_bytes(&s.bgra)))?, CGColorSpace::new_device_rgb()?);
    let how = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    let image = unsafe { CGImage::new(w, h, 8, 32, w * 4, Some(&colors), how, Some(&from), std::ptr::null(), true, CGColorRenderingIntent::RenderingIntentDefault) }?;
    let image = NSImage::initWithCGImage_size(NSImage::alloc(), &image, CGSize { width: w as f64 / 2.0, height: h as f64 / 2.0 });
    image.setTemplate(true);
    image.setAccessibilityDescription(Some(ns_string!("Dive")));
    Some(image)
}
