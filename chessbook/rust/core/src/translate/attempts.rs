//! What to do when a service with one answer per request gives none: wait and
//! ask again, or stop and tell the user why.

use super::service::{COOLDOWN_BUDGET_SECONDS, Cooldown, Service};

/// Failures in a row of one request before it is given up.
pub const MAX_ATTEMPTS: i64 = 3;

/// Trouble of the service's own, which may be over in a moment.
const PASSING: [i64; 4] = [500, 502, 503, 504];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// An HTTP status that is not a success, and its `Retry-After`.
    Status(i64, String),
    /// The connection failed, perhaps in the middle of the answer.
    Network(String),
    /// The answer is not the documented one.
    Malformed(String),
}

/// What the requests before this one have cost.
#[derive(Clone, Copy, Debug, Default)]
pub struct Spent {
    /// Failed attempts at this request, this one included.
    pub attempts: i64,
    /// 429s since the last good answer, this one included.
    pub cooldowns: i64,
    /// 429s in the whole run, this one included.
    pub rate_limited: i64,
    /// Seconds waited because of them.
    pub cooldown_used: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Next {
    GiveUp(String),
    /// The service asked for a pause, of so many seconds.
    CoolDown(f64),
    /// Ask again after a moment, longer after each attempt.
    Retry,
}

/// A line for the log, if there is something to say, and what to do.
pub fn after_failure(service: Service, failure: &Failure, spent: Spent) -> (Option<String>, Next) {
    match service {
        Service::Google => free(failure, spent),
        Service::GoogleCloud => keyed("Google Cloud", failure, spent, |status| match status {
            400 | 401 | 403 => Some("chave do Google Cloud recusada"),
            _ => None,
        }),
        Service::DeepL => keyed("DeepL", failure, spent, |status| match status {
            401 | 403 => Some("chave do DeepL recusada"),
            456 => Some("cota mensal do DeepL esgotada"),
            _ => None,
        }),
    }
}

/// The public endpoint is asked again, for it promises nothing.
fn free(failure: &Failure, spent: Spent) -> (Option<String>, Next) {
    let (trouble, status) = match failure {
        // Not an attempt: the text is fine, the address is not.
        Failure::Status(429, retry_after) => {
            return match Cooldown::FREE.wait(spent.cooldowns, spent.cooldown_used, retry_after) {
                Some(wait) => (
                    Some(format!(
                        "serviço pediu para esperar (HTTP 429): nova tentativa em {wait:.0} s"
                    )),
                    Next::CoolDown(wait),
                ),
                None => give_up(format!(
                    "o serviço limitou o ritmo (HTTP 429) por mais de {:.0} minutos seguidos; \
                     tente mais tarde",
                    COOLDOWN_BUDGET_SECONDS / 60.0
                )),
            };
        }
        Failure::Status(status, _) if !PASSING.contains(status) => {
            return give_up(format!("HTTP {status}"));
        }
        Failure::Malformed(reason) => {
            return give_up(format!("resposta inesperada do serviço: {reason}"));
        }
        Failure::Status(status, _) => {
            (format!("serviço respondeu HTTP {status}"), format!(" (HTTP {status})"))
        }
        Failure::Network(reason) => (format!("falha de rede ({reason})"), String::new()),
    };
    let next = if spent.attempts >= MAX_ATTEMPTS {
        Next::GiveUp(format!("sem resposta após {MAX_ATTEMPTS} tentativas{status}"))
    } else {
        Next::Retry
    };
    (Some(format!("{trouble}; tentativa {}/{MAX_ATTEMPTS}", spent.attempts)), next)
}

fn give_up(reason: String) -> (Option<String>, Next) {
    (None, Next::GiveUp(reason))
}

/// An official API means what it says: only a 429 is worth another request.
/// `refusal` words the statuses that mean a refusal rather than trouble.
fn keyed(
    name: &str,
    failure: &Failure,
    spent: Spent,
    refusal: fn(i64) -> Option<&'static str>,
) -> (Option<String>, Next) {
    match failure {
        Failure::Status(429, _) => {
            match Cooldown::KEYED.wait(spent.rate_limited, spent.cooldown_used, "") {
                Some(wait) => (
                    Some(format!(
                        "{name} pediu para esperar (HTTP 429): nova tentativa em {wait:.0} s"
                    )),
                    Next::CoolDown(wait),
                ),
                None => give_up(format!(
                    "{name} limitou o ritmo (HTTP 429) por tempo demais; tente mais tarde"
                )),
            }
        }
        Failure::Status(status, _) => give_up(match refusal(*status) {
            Some(reason) => format!("{reason} (HTTP {status})"),
            None => format!("{name} respondeu (HTTP {status})"),
        }),
        Failure::Network(reason) => give_up(format!("falha de rede ao chamar o {name}: {reason}")),
        Failure::Malformed(reason) => give_up(format!("resposta inesperada do {name}: {reason}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn next(service: Service, status: i64, spent: Spent) -> Next {
        after_failure(service, &Failure::Status(status, String::new()), spent).1
    }

    #[test]
    fn passing_trouble_is_retried_three_times() {
        let spent = |attempts| Spent { attempts, ..Spent::default() };
        assert_eq!(next(Service::Google, 503, spent(2)), Next::Retry);
        assert_eq!(
            next(Service::Google, 503, spent(3)),
            Next::GiveUp("sem resposta após 3 tentativas (HTTP 503)".into())
        );
        assert_eq!(next(Service::Google, 400, spent(1)), Next::GiveUp("HTTP 400".into()));
        let (log, _) = after_failure(Service::Google, &Failure::Network("cut".into()), spent(1));
        assert_eq!(log.unwrap(), "falha de rede (cut); tentativa 1/3");
    }

    #[test]
    fn a_429_is_waited_out_until_the_budget_ends() {
        let spent = Spent { cooldowns: 1, rate_limited: 3, ..Spent::default() };
        assert_eq!(next(Service::Google, 429, spent), Next::CoolDown(20.0));
        assert_eq!(next(Service::DeepL, 429, spent), Next::CoolDown(20.0));
        let spent = Spent { cooldown_used: 899.0, ..spent };
        for service in [Service::Google, Service::GoogleCloud] {
            assert!(matches!(next(service, 429, spent), Next::GiveUp(why) if why.contains("429")));
        }
    }

    #[test]
    fn a_refused_key_is_named() {
        let reason = |service, status| match next(service, status, Spent::default()) {
            Next::GiveUp(reason) => reason,
            other => panic!("{other:?}"),
        };
        assert_eq!(reason(Service::DeepL, 456), "cota mensal do DeepL esgotada (HTTP 456)");
        assert_eq!(reason(Service::GoogleCloud, 400), "chave do Google Cloud recusada (HTTP 400)");
        assert_eq!(reason(Service::DeepL, 500), "DeepL respondeu (HTTP 500)");
    }
}
