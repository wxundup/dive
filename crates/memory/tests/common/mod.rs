#![allow(dead_code)]
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use chrono::TimeZone;
use parking_lot::Mutex;

pub const HOUR: f64 = 3600.0;
pub const DAY: f64 = 86400.0;

/// A local moment, as time.mktime.
pub fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> f64 {
    chrono::Local.with_ymd_and_hms(y, m, d, h, min, 0).unwrap().timestamp() as f64
}
pub fn monday() -> f64 {
    at(2026, 12, 7, 10, 0)
}

#[derive(Clone)]
pub struct Clock(pub Arc<Mutex<f64>>);
impl Clock {
    pub fn new() -> Self {
        Clock(Arc::new(Mutex::new(monday())))
    }
    pub fn now(&self) -> f64 {
        *self.0.lock()
    }
    pub fn set(&self, t: f64) {
        *self.0.lock() = t;
    }
    pub fn later(&self, s: f64) {
        *self.0.lock() += s;
    }
}

/// A folder of its own that goes away again.
pub struct Folder(pub PathBuf);
impl Folder {
    pub fn new() -> Self {
        static N: AtomicU64 = AtomicU64::new(0);
        let p = std::env::temp_dir().join(format!("divemem-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Folder(p)
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
