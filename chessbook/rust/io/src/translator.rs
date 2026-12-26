//! A service on the network: one request text in, its translation out.

use std::sync::{Mutex, MutexGuard, PoisonError};

use sigil_chess::translate::attempts::{Failure, Next, Spent, after_failure};
use sigil_chess::translate::service::{BASE_DELAY, Pacer, Service, retry_delay};

use crate::wait::{Clock, Listener, Stop, SystemClock, check, wait};
use crate::web::{Network, Trouble, Web};

/// Seconds a service may be silent.
pub const TIMEOUT: f64 = 30.0;

/// What a run has cost so far.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tally {
    pub requests: i64,
    /// 429s since the last answer.
    pub cooldowns: i64,
    /// The seconds all of them have cost.
    pub cooldown_used: f64,
    pub pacer: Pacer,
}

/// Whom to ask, and for what.
#[derive(Clone, Debug)]
pub struct Job {
    pub service: Service,
    pub url: String,
    pub source: String,
    pub target: String,
    /// The user's, for a service that needs one.
    pub key: String,
}

pub struct Translator<N = Web, C = SystemClock> {
    job: Job,
    network: N,
    clock: C,
    /// Locked for a moment at a time: a listener may look at it.
    tally: Mutex<Tally>,
}

impl Translator {
    pub fn new(job: Job, proxy: &str) -> Translator {
        Translator::with(job, Web::new(proxy, TIMEOUT), SystemClock::default())
    }
}

impl<N: Network, C: Clock> Translator<N, C> {
    fn with(job: Job, network: N, clock: C) -> Self {
        Translator { job, network, clock, tally: Mutex::default() }
    }

    pub fn tally(&self) -> Tally {
        *self.locked()
    }

    fn locked(&self) -> MutexGuard<'_, Tally> {
        self.tally.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn translate<L: Listener>(
        &self,
        text: &str,
        listener: &mut L,
    ) -> Result<String, Stop<L::Error>> {
        let mut attempts = 0;
        loop {
            check(listener)?;
            if self.job.service == Service::Google {
                let delay = self.clock.between(BASE_DELAY.0, BASE_DELAY.1);
                wait(delay * self.tally().pacer.multiplier, "", &self.clock, listener)?;
            }
            self.locked().requests += 1;
            let failure = match self.ask(text) {
                Ok(answer) => {
                    let mut tally = self.locked();
                    tally.pacer.record_success();
                    tally.cooldowns = 0;
                    return Ok(answer);
                }
                Err(trouble) => trouble.failure,
            };
            if let Failure::Status(429, _) = failure {
                let mut tally = self.locked();
                tally.pacer.record_rate_limited();
                tally.cooldowns += 1;
            } else {
                attempts += 1;
            }
            self.recover(&failure, attempts, listener)?;
        }
    }

    fn ask(&self, text: &str) -> Result<String, Trouble> {
        let Job { service, url, source, target, key } = &self.job;
        let answer = self.network.post(&service.request(url, text, source, target, key))?;
        service.read(answer).map_err(Trouble::malformed)
    }

    /// Waits until the request may be made again, or stops if it may not.
    fn recover<L: Listener>(
        &self,
        failure: &Failure,
        attempts: i64,
        listener: &mut L,
    ) -> Result<(), Stop<L::Error>> {
        let tally = self.tally();
        let spent = Spent {
            attempts,
            cooldowns: tally.cooldowns,
            rate_limited: tally.pacer.rate_limited,
            cooldown_used: tally.cooldown_used,
        };
        let (log, next) = after_failure(self.job.service, failure, spent);
        if let Some(line) = log {
            listener.log(&format!("  - {line}"))?;
        }
        let status = match failure {
            Failure::Status(status, _) => Some(*status),
            _ => None,
        };
        let reason = status.map_or_else(|| "rede".into(), |status| format!("HTTP {status}"));
        match next {
            Next::GiveUp(why) => Err(Stop::Service(why)),
            Next::Retry => {
                let delay = retry_delay(attempts, status) * self.clock.between(0.5, 1.5);
                wait(delay, &reason, &self.clock, listener)
            }
            Next::CoolDown(seconds) => {
                wait(seconds, &reason, &self.clock, listener)?;
                self.locked().cooldown_used += seconds;
                Ok(())
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::{Cell, RefCell};
    use std::collections::VecDeque;

    use sigil_chess::json::{Value, json};
    use sigil_chess::translate::service::{COOLDOWN_BUDGET_SECONDS, Request};

    use super::*;

    /// A service that answers from a list, and keeps what it was asked.
    #[derive(Default)]
    pub struct Script {
        pub answers: RefCell<VecDeque<Result<Value, Trouble>>>,
        pub asked: RefCell<Vec<Request>>,
    }

    impl Script {
        pub fn new(answers: impl IntoIterator<Item = Result<Value, Trouble>>) -> Script {
            Script { answers: RefCell::new(answers.into_iter().collect()), ..Script::default() }
        }
    }

    impl Network for Script {
        fn post(&self, request: &Request) -> Result<Value, Trouble> {
            self.asked.borrow_mut().push(request.clone());
            self.answers.borrow_mut().pop_front().expect("one request too many")
        }
    }

    /// Time that passes only by sleeping, and chance that stays in the middle.
    #[derive(Default)]
    struct Fake(Cell<f64>);

    impl Clock for Fake {
        fn now(&self) -> f64 {
            self.0.get()
        }

        fn sleep(&self, seconds: f64) {
            self.0.set(self.0.get() + seconds);
        }

        fn between(&self, low: f64, high: f64) -> f64 {
            (low + high) / 2.0
        }
    }

    #[derive(Default)]
    pub struct User {
        pub lines: Vec<String>,
        /// Total and reason of each pause, once.
        pub waits: Vec<(f64, String)>,
        pub cancels_at_first_wait: bool,
    }

    impl Listener for User {
        type Error = &'static str;

        fn log(&mut self, line: &str) -> Result<(), Self::Error> {
            self.lines.push(line.into());
            Ok(())
        }

        fn cancelled(&mut self) -> Result<bool, Self::Error> {
            Ok(self.cancels_at_first_wait && !self.waits.is_empty())
        }

        fn waiting(&mut self, _: f64, total: f64, reason: &str) -> Result<(), Self::Error> {
            let wait = (total, reason.to_string());
            if self.waits.last() != Some(&wait) {
                self.waits.push(wait);
            }
            Ok(())
        }
    }

    pub fn status(code: i64, after: &str) -> Result<Value, Trouble> {
        Err(Failure::Status(code, after.into()).into())
    }

    fn cut() -> Result<Value, Trouble> {
        Err(Failure::Network("cut".into()).into())
    }

    fn translator(name: &str, answers: Vec<Result<Value, Trouble>>) -> Translator<Script, Fake> {
        let job = Job {
            service: Service::from_name(name),
            url: "https://x".into(),
            source: "en".into(),
            target: "pt".into(),
            key: "k".into(),
        };
        Translator::with(job, Script::new(answers), Fake::default())
    }

    fn google(text: &str) -> Result<Value, Trouble> {
        Ok(json!([[[text, ""]]]))
    }

    fn answer(name: &str) -> Result<Value, Trouble> {
        match name {
            "deepl" => Ok(json!({"translations": [{"text": "ok"}]})),
            "google" => google("ok"),
            _ => Ok(json!({"data": {"translations": [{"translatedText": "ok"}]}})),
        }
    }

    #[test]
    fn a_429_is_waited_out_and_an_answer_ends_the_escalation() {
        let service = translator("google", vec![status(429, ""), status(429, ""), google("olá")]);
        let mut user = User::default();
        assert_eq!(service.translate("hello", &mut user).unwrap(), "olá");
        let asked: Vec<f64> = user
            .waits
            .iter()
            .filter(|(_, why)| why == "HTTP 429")
            .map(|(total, _)| *total)
            .collect();
        assert_eq!(asked, [20.0, 40.0]);
        let tally = service.tally();
        assert_eq!((tally.requests, tally.pacer.rate_limited, tally.cooldowns), (3, 2, 0));
        assert_eq!(tally.cooldown_used, 60.0);
        assert!(service.clock.now() >= 60.0);
    }

    #[test]
    fn a_service_with_a_key_waits_less_and_never_paces_itself() {
        for name in ["deepl", "google-cloud"] {
            let service = translator(name, vec![status(429, "90"), status(429, ""), answer(name)]);
            let mut user = User::default();
            assert_eq!(service.translate("x", &mut user).unwrap(), "ok");
            assert_eq!(user.waits, [(5.0, "HTTP 429".into()), (10.0, "HTTP 429".into())]);
            assert_eq!((service.tally().cooldown_used, service.clock.now()), (15.0, 15.0));
        }
    }

    #[test]
    fn the_budget_ends_the_wait_with_a_reason() {
        for name in ["google", "deepl", "google-cloud"] {
            let service = translator(name, (0..60).map(|_| status(429, "")).collect());
            let stop = service.translate("x", &mut User::default()).unwrap_err();
            assert!(matches!(stop, Stop::Service(why) if why.contains("HTTP 429")));
            assert!(service.tally().cooldown_used <= COOLDOWN_BUDGET_SECONDS);
        }
    }

    #[test]
    fn the_service_may_ask_for_a_longer_wait() {
        let service = translator("google", vec![status(429, "90"), google("ok")]);
        let mut user = User::default();
        service.translate("x", &mut user).unwrap();
        assert_eq!(user.waits[0], (90.0, "HTTP 429".into()));
        assert_eq!(
            user.lines,
            ["  - serviço pediu para esperar (HTTP 429): nova tentativa em 90 s"]
        );
    }

    #[test]
    fn cancel_ends_a_wait_at_once() {
        for name in ["google", "deepl", "google-cloud"] {
            let service = translator(name, vec![status(429, "")]);
            let mut user = User { cancels_at_first_wait: true, ..User::default() };
            assert_eq!(service.translate("x", &mut user), Err(Stop::Cancelled));
            assert!(service.clock.now() < 5.0);
            // The wait was not served, so it is not on the bill.
            assert_eq!(service.tally().cooldown_used, 0.0);
        }
    }

    #[test]
    fn passing_trouble_gets_three_attempts_and_other_trouble_one() {
        let service = translator("google", vec![status(503, ""), cut(), status(503, "")]);
        let stop = service.translate("x", &mut User::default()).unwrap_err();
        assert!(matches!(stop, Stop::Service(why) if why.contains("3 tentativas")));
        // Two short waits, 0.6 s and 1.2 s, and the pace of three requests.
        assert!((service.clock.now() - (1.8 + 3.0 * 0.35)).abs() < 1e-9);

        let refused = translator("google", vec![status(400, "")]);
        let stop = refused.translate("x", &mut User::default()).unwrap_err();
        assert_eq!((stop, refused.tally().requests), (Stop::Service("HTTP 400".into()), 1));
    }

    #[test]
    fn what_is_asked_goes_to_the_service_given() {
        let service = translator("google", vec![google("ok")]);
        service.translate("a b", &mut User::default()).unwrap();
        let asked = &service.network.asked.borrow()[0];
        assert_eq!(asked.url, "https://x");
        assert!(asked.body.ends_with(b"sl=en&tl=pt&dt=t&q=a+b"));
    }
}
