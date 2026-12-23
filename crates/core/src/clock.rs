//! How the threads of the core wait. Python slept ten milliseconds and looked again; here a bell rings when something changed that somebody may wait for,
//! so an answer is acted on at once and nothing runs while nothing happens. Tests bring a clock of their own, which only moves when everybody waits.
use std::time::Duration;

use parking_lot::{Condvar, Mutex};

pub trait Clock: Send + Sync {
    /// Seconds since 1970.
    fn now(&self) -> f64;
    /// How often the bell rang so far.
    fn rings(&self) -> u64;
    fn ring(&self);
    /// Until that moment, or until the bell has rung more than `seen` times.
    fn wait(&self, at: f64, seen: u64);
    /// Announces a thread that is about to start. Only a made-up clock has to know.
    fn guest(&self) -> Option<Box<dyn Guest>> {
        None
    }
}
/// A thread as a made-up clock knows it. Dropping it says that the thread has ended, or never came.
pub trait Guest: Send {
    fn enter(&self);
}

#[derive(Default)]
pub struct Real {
    rung: Mutex<u64>,
    bell: Condvar,
}
impl Clock for Real {
    fn now(&self) -> f64 {
        dive_types::now()
    }
    fn rings(&self) -> u64 {
        *self.rung.lock()
    }
    fn ring(&self) {
        *self.rung.lock() += 1;
        self.bell.notify_all();
    }
    fn wait(&self, at: f64, seen: u64) {
        let mut rung = self.rung.lock();
        while *rung == seen {
            let left = at - self.now();
            if left <= 0.0 {
                return;
            }
            if left > 1e6 {
                self.bell.wait(&mut rung);
            } else {
                self.bell.wait_for(&mut rung, Duration::from_secs_f64(left));
            }
        }
    }
}
