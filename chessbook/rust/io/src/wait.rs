//! Waiting without looking frozen.

use std::hash::{BuildHasher, RandomState};
use std::thread;
use std::time::{Duration, Instant};

/// Whoever is waiting for a translation. An error of its own ends the request
/// and comes out of it untouched.
pub trait Listener {
    type Error;

    fn log(&mut self, line: &str) -> Result<(), Self::Error>;
    /// Whether the user pressed Cancel.
    fn cancelled(&mut self) -> Result<bool, Self::Error>;
    /// Told during every pause longer than a moment, in seconds, so that a
    /// dialog can count them down.
    fn waiting(&mut self, remaining: f64, total: f64, reason: &str) -> Result<(), Self::Error>;
}

/// Why there is no translation.
#[derive(Debug, PartialEq, Eq)]
pub enum Stop<E> {
    Cancelled,
    /// The service cannot answer, and why.
    Service(String),
    Listener(E),
}

impl<E> From<E> for Stop<E> {
    fn from(error: E) -> Stop<E> {
        Stop::Listener(error)
    }
}

/// Time and chance, which the tests stand in for.
pub trait Clock {
    /// Seconds since some moment.
    fn now(&self) -> f64;
    fn sleep(&self, seconds: f64);
    /// A number from `low` to `high`.
    fn between(&self, low: f64, high: f64) -> f64;
}

pub struct SystemClock(Instant);

impl Default for SystemClock {
    fn default() -> SystemClock {
        SystemClock(Instant::now())
    }
}

impl Clock for SystemClock {
    fn now(&self) -> f64 {
        self.0.elapsed().as_secs_f64()
    }

    fn sleep(&self, seconds: f64) {
        thread::sleep(Duration::try_from_secs_f64(seconds).unwrap_or_default());
    }

    fn between(&self, low: f64, high: f64) -> f64 {
        // The standard library has no generator, but seeds its maps at random.
        let chance = RandomState::new().hash_one(0) as f64 / u64::MAX as f64;
        low + (high - low) * chance
    }
}

/// Sleeps in short slices, so that Cancel and the countdown stay alive.
pub fn wait<L: Listener>(
    seconds: f64,
    reason: &str,
    clock: &impl Clock,
    listener: &mut L,
) -> Result<(), Stop<L::Error>> {
    let deadline = clock.now() + seconds;
    loop {
        let remaining = deadline - clock.now();
        if remaining <= 0.0 {
            return Ok(());
        }
        check(listener)?;
        if seconds >= 2.0 {
            listener.waiting(remaining, seconds, reason)?;
        }
        clock.sleep(remaining.min(0.5));
    }
}

/// Stops here if the user pressed Cancel.
pub fn check<L: Listener>(listener: &mut L) -> Result<(), Stop<L::Error>> {
    if listener.cancelled()? { Err(Stop::Cancelled) } else { Ok(()) }
}
