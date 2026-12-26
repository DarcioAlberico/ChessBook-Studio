//! The way to the chess core: its calls, and work that takes too long to do
//! while the window waits.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;

use eframe::egui::Context;
use sigil_chess::bridge;
use sigil_chess::json::{Get, Value};

/// Games are trees, which the core walks by recursion: a window's own stack is
/// too short for a deep one.
const STACK: usize = 256 << 20;

/// Asks the core for something.
pub fn ask(name: &str, request: &Value) -> Result<Value, String> {
    let reply = bridge::answer(name, request);
    if reply.flag("ok") { Ok(reply) } else { Err(reply.text("error")) }
}

/// Does what goes through whole games, and waits for it.
pub fn deep<T: Send>(act: impl FnOnce() -> T + Send) -> Result<T, String> {
    thread::scope(|scope| {
        let thread = thread::Builder::new().stack_size(STACK).spawn_scoped(scope, act);
        let thread = thread.map_err(|error| error.to_string())?;
        thread.join().map_err(|panic| bridge::panic_text(&*panic))
    })
}

/// Work done beside the window, which tells it what it has as it goes. The work
/// is asked to stop once nobody waits for it.
pub struct Job<T> {
    news: Receiver<T>,
    stop: Arc<AtomicBool>,
}

/// What a job has said since it was last asked.
pub enum News<T> {
    Some(T),
    /// Nothing yet.
    Waiting,
    Done,
}

/// The side of the job.
pub struct Teller<T> {
    news: Sender<T>,
    stop: Arc<AtomicBool>,
    ctx: Context,
}

impl<T: Send + 'static> Job<T> {
    pub fn start(ctx: &Context, act: impl FnOnce(&Teller<T>) + Send + 'static) -> Job<T> {
        let (news, receiver) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let teller = Teller { news, stop: stop.clone(), ctx: ctx.clone() };
        // One that cannot start is over at once, and so is one that panics.
        let _ = thread::Builder::new().stack_size(STACK).spawn(move || {
            let _ = catch_unwind(AssertUnwindSafe(|| act(&teller)));
            let Teller { news, ctx, .. } = teller;
            drop(news);
            ctx.request_repaint();
        });
        Job { news: receiver, stop }
    }

    pub fn news(&self) -> News<T> {
        match self.news.try_recv() {
            Ok(news) => News::Some(news),
            Err(TryRecvError::Empty) => News::Waiting,
            Err(TryRecvError::Disconnected) => News::Done,
        }
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl<T> Teller<T> {
    pub fn tell(&self, news: T) {
        let _ = self.news.send(news);
        self.ctx.request_repaint();
    }

    pub fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
}

/// `text` as the editor of the C++ interface has it, which the core still
/// counts in.
pub fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

/// Where in `text` its first `count` UTF-16 units end.
pub fn byte_of(text: &str, count: usize) -> usize {
    let mut left = count;
    for (at, letter) in text.char_indices() {
        if left < letter.len_utf16() {
            return at;
        }
        left -= letter.len_utf16();
    }
    text.len()
}

/// How many UTF-16 units the first `at` bytes of `text` are.
pub fn unit_of(text: &str, at: usize) -> usize {
    text[..at].encode_utf16().count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_says_what_it_has_and_then_that_it_is_done() {
        let job = Job::start(&Context::default(), |teller| {
            teller.tell(1);
            panic!("isto e parte do teste");
        });
        let mut heard = Vec::new();
        loop {
            match job.news() {
                News::Some(news) => heard.push(news),
                News::Waiting => thread::yield_now(),
                News::Done => break,
            }
        }
        assert_eq!(heard, [1]);
    }

    #[test]
    fn places_are_counted_in_either_way() {
        let text = "aé♞𝄞b";
        for (at, _) in text.char_indices() {
            assert_eq!(byte_of(text, unit_of(text, at)), at);
        }
        assert_eq!(byte_of(text, 99), text.len());
    }
}
