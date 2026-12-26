use objc2::rc::Retained;
use objc2_core_foundation::{CFAbsoluteTimeGetCurrent, CFTimeZone};
use objc2_foundation::{NSDate, NSDateFormatter, NSDateFormatterStyle, NSString};
use std::cell::RefCell;
use std::collections::HashMap;

pub struct Moment {
    secs: f64,
    /// days between two moments, as the calendar here counts them
    gone: i64,
}
thread_local! {
    /// Making one takes a hundred times longer than writing with it, and the same times are written again with every picture.
    static WRITERS: RefCell<HashMap<&'static str, Retained<NSDateFormatter>>> = Default::default();
    static WRITTEN: RefCell<HashMap<(u64, &'static str), String>> = Default::default();
}
impl Moment {
    pub fn of(secs: f64) -> Option<Moment> {
        let here = CFTimeZone::system()?;
        // CoreFoundation counts from 2001
        let day = |at: f64| ((at + here.seconds_from_gmt(at)) / 86400.0).floor() as i64;
        Some(Moment { secs, gone: day(CFAbsoluteTimeGetCurrent()) - day(secs - 978_307_200.0) })
    }
    pub fn today(&self) -> bool {
        self.gone == 0
    }
    /// How many days ago it was.
    pub fn gone(&self) -> u64 {
        self.gone.max(0) as u64
    }
    /// format: "" is the time of day, with 12 or 24 hours as they have it.
    fn written(&self, format: &'static str) -> String {
        let key = (self.secs.to_bits(), format);
        if let Some(s) = WRITTEN.with_borrow(|w| w.get(&key).cloned()) {
            return s;
        }
        let s = WRITERS.with_borrow_mut(|w| {
            w.entry(format).or_insert_with(|| {
                let f = NSDateFormatter::new();
                if format.is_empty() { f.setTimeStyle(NSDateFormatterStyle::ShortStyle) } else { f.setDateFormat(Some(&NSString::from_str(format))) }
                f
            }).stringFromDate(&NSDate::dateWithTimeIntervalSince1970(self.secs)).to_string()
        }).replace('\u{202f}', " "); // the narrow space in front of PM is not in the font
        WRITTEN.with_borrow_mut(|w| {
            if w.len() > 500 { w.clear() }
            w.insert(key, s.clone());
        });
        s
    }
    pub fn time(&self) -> String {
        self.written("")
    }
    pub fn short(&self) -> String {
        self.written("EEE")
    }
    pub fn weekday(&self) -> String {
        self.written("EEEE")
    }
    pub fn date(&self) -> String {
        self.written("d MMMM")
    }
}
