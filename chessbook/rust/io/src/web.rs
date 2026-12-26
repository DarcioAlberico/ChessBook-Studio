//! One request, one JSON document.

use std::time::Duration;

use serde_json::Value;
use sigil_chess::json::{Get, text_of, truthy};
use sigil_chess::translate::attempts::Failure;
use sigil_chess::translate::service::Request;
use ureq::config::Config;
use ureq::http::Response;
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Body, Proxy};

/// More than any service sends. A limit, because the answer is kept in memory.
const MAX_ANSWER: u64 = 64 << 20;

/// A request without a usable answer. A service may say why in the body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trouble {
    pub failure: Failure,
    pub body: Vec<u8>,
}

impl Trouble {
    pub fn malformed(reason: impl ToString) -> Trouble {
        Failure::Malformed(reason.to_string()).into()
    }
}

impl From<Failure> for Trouble {
    fn from(failure: Failure) -> Trouble {
        Trouble { failure, body: Vec::new() }
    }
}

impl From<ureq::Error> for Trouble {
    fn from(error: ureq::Error) -> Trouble {
        Failure::Network(error.to_string()).into()
    }
}

/// Where requests go; the tests answer them instead.
pub trait Network {
    fn post(&self, request: &Request) -> Result<Value, Trouble>;
}

pub struct Web {
    /// Without one, a proxy that cannot be used: every request says so.
    agent: Result<Agent, Trouble>,
}

impl Web {
    /// `proxy` is the one to go through, empty for none. `timeout` is how many
    /// seconds the service may be silent, not how long it may take.
    pub fn new(proxy: &str, timeout: f64) -> Web {
        let proxy = Some(proxy).filter(|proxy| !proxy.is_empty()).map(Proxy::new).transpose();
        Web { agent: proxy.map(|proxy| agent(proxy, timeout)).map_err(Trouble::from) }
    }

    fn agent(&self) -> Result<&Agent, Trouble> {
        self.agent.as_ref().map_err(Trouble::clone)
    }

    /// The models an Ollama at `url` serves; `None` when it does not answer.
    pub fn ollama_models(&self, url: &str) -> Option<Vec<String>> {
        let url = format!("{}/api/tags", url.trim_end_matches('/'));
        let payload = read(self.agent().ok()?.get(url).call().ok()?).ok()?;
        let names = payload.list("models").iter().map(|model| model.field("name"));
        Some(names.filter(|name| truthy(name)).map(text_of).collect())
    }
}

fn agent(proxy: Option<Proxy>, timeout: f64) -> Agent {
    let timeout = Duration::try_from_secs_f64(timeout).ok();
    // The system's own certificates: an office or an antivirus that reads the
    // traffic adds its own there.
    let tls = TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build();
    let config = Config::builder()
        .http_status_as_error(false)
        // A run pauses between requests, and a connection kept meanwhile may
        // be closed by the service just as the next one is sent.
        .max_idle_connections(0)
        .proxy(proxy)
        .tls_config(tls)
        .timeout_connect(timeout)
        .timeout_per_read(timeout)
        .timeout_per_write(timeout);
    config.build().new_agent()
}

impl Network for Web {
    fn post(&self, request: &Request) -> Result<Value, Trouble> {
        let mut post = self.agent()?.post(&request.url);
        for (name, value) in &request.headers {
            post = post.header(*name, value);
        }
        read(post.send(&request.body[..])?)
    }
}

fn read(mut response: Response<Body>) -> Result<Value, Trouble> {
    let status = response.status();
    let after = response.headers().get("Retry-After");
    let after = after.map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());
    let body = response.body_mut().with_config().limit(MAX_ANSWER).read_to_vec();
    if !status.is_success() {
        let failure = Failure::Status(status.as_u16().into(), after.unwrap_or_default());
        return Err(Trouble { failure, body: body.unwrap_or_default() });
    }
    serde_json::from_slice(&body?).map_err(Trouble::malformed)
}
