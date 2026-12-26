//! A model served by a local Ollama, one paragraph per request.
//!
//! No quota and no network, which is what makes it the answer when the public
//! endpoint has blocked the address. What a language model does not do
//! reliably is copy placeholders: a damaged answer is asked for again, then
//! asked of the fallback model, and only then handed to the pipeline, which
//! fails that paragraph alone.

use std::sync::atomic::{AtomicI64, Ordering::Relaxed};

use serde_json::Value;
use sigil_chess::json::{Get, text_of, truthy};
use sigil_chess::translate::attempts::Failure;
use sigil_chess::translate::sentinel;
use sigil_chess::translate::service::{
    chat_request, from_model_placeholders, read_chat, system_prompt, to_model_placeholders,
};

use crate::wait::{Listener, Stop, check};
use crate::web::{Network, Trouble, Web};

pub struct Model<N = Web> {
    network: N,
    pub url: String,
    /// The one to ask, and the one to ask when it fails.
    pub models: Vec<String>,
    pub system_prompt: String,
    requests: AtomicI64,
    retries: AtomicI64,
}

impl Model {
    pub fn new(
        url: &str,
        models: Vec<String>,
        source: &str,
        target: &str,
        proxy: &str,
        timeout: f64,
    ) -> Model {
        Model::with(Web::new(proxy, timeout), url, models, source, target)
    }
}

impl<N: Network> Model<N> {
    fn with(network: N, url: &str, models: Vec<String>, source: &str, target: &str) -> Self {
        Model {
            network,
            url: url.trim_end_matches('/').into(),
            models,
            system_prompt: system_prompt(source, target),
            requests: AtomicI64::new(0),
            retries: AtomicI64::new(0),
        }
    }

    pub fn requests(&self) -> i64 {
        self.requests.load(Relaxed)
    }

    /// Answers that came back damaged.
    pub fn retries(&self) -> i64 {
        self.retries.load(Relaxed)
    }

    pub fn translate<L: Listener>(
        &self,
        text: &str,
        listener: &mut L,
    ) -> Result<String, Stop<L::Error>> {
        check(listener)?;
        let (prompt, expected) = to_model_placeholders(text);
        let mut answer = String::new();
        for model in &self.models {
            for attempt in 1..=2 {
                answer = self.chat(model, &prompt, attempt).map_err(Stop::Service)?;
                if sentinel::intact(&answer, expected) {
                    return Ok(answer);
                }
                self.retries.fetch_add(1, Relaxed);
                listener.log(&format!(
                    "  - {model} alterou os marcadores do bloco; tentativa {}",
                    attempt + 1
                ))?;
                check(listener)?;
            }
        }
        Ok(answer)
    }

    fn chat(&self, model: &str, text: &str, attempt: i64) -> Result<String, String> {
        self.requests.fetch_add(1, Relaxed);
        let request = chat_request(&self.url, model, &self.system_prompt, text, attempt);
        let answer = self.network.post(&request).and_then(|payload| {
            let answer = read_chat(&payload).map_err(Trouble::malformed)?;
            Ok((payload, answer))
        });
        let (payload, answer) = answer.map_err(|trouble| self.explain(model, &trouble))?;
        if payload.text("done_reason") == "length" {
            return Err(format!(
                "resposta cortada: o parágrafo passou do limite do modelo {model}"
            ));
        }
        Ok(from_model_placeholders(&answer))
    }

    fn explain(&self, model: &str, trouble: &Trouble) -> String {
        match &trouble.failure {
            Failure::Status(status, _) => {
                let body: Value = serde_json::from_slice(&trouble.body).unwrap_or_default();
                let detail = Some(body.field("error")).filter(|detail| truthy(detail));
                let detail = detail.map_or_else(|| "sem detalhe".into(), text_of);
                format!("Ollama respondeu HTTP {status} para o modelo {model}: {detail}")
            }
            Failure::Network(reason) => format!("Ollama não respondeu em {}: {reason}", self.url),
            Failure::Malformed(reason) => format!("resposta inesperada do Ollama: {reason}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use sigil_chess::json::json;

    use super::*;
    use crate::translator::tests::{Script, User};

    fn says(text: &str) -> Result<Value, Trouble> {
        Ok(json!({"message": {"content": text}, "done_reason": "stop"}))
    }

    fn model(answers: Vec<Result<Value, Trouble>>) -> Model<Script> {
        let models = vec!["small".into(), "big".into()];
        Model::with(Script::new(answers), "http://x/", models, "en", "pt")
    }

    #[test]
    fn a_damaged_answer_is_asked_again_and_then_of_the_other_model() {
        let broken = || says("Era [[0]] forte.");
        let model = model(vec![broken(), broken(), says(" Era [[0]] [[ 1 ]] forte. ")]);
        let mut user = User::default();
        let answer = model.translate("Was ⟦0⟧ ⟦1⟧ strong.", &mut user).unwrap();
        assert_eq!(answer, "Era ⟦0⟧ ⟦1⟧ forte.");
        assert_eq!((model.requests(), model.retries()), (3, 2));
        assert_eq!(user.lines[1], "  - small alterou os marcadores do bloco; tentativa 3");
        let asked = model.network.asked.borrow();
        let body: Value = serde_json::from_slice(&asked[2].body).unwrap();
        assert_eq!((asked[2].url.as_str(), &body["model"]), ("http://x/api/chat", &json!("big")));
        assert_eq!(body["messages"][1]["content"], "Was [[0]] [[1]] strong.");
    }

    #[test]
    fn the_last_damaged_answer_is_the_pipelines_to_refuse() {
        let model = model((0..4).map(|_| says("nada")).collect());
        assert_eq!(model.translate("⟦0⟧ x", &mut User::default()).unwrap(), "nada");
    }

    #[test]
    fn every_failure_says_what_happened() {
        let why = |answer| match model(vec![answer]).translate("x", &mut User::default()) {
            Err(Stop::Service(why)) => why,
            other => panic!("{other:?}"),
        };
        let status = |body: &[u8]| {
            Err(Trouble { failure: Failure::Status(404, String::new()), body: body.into() })
        };
        assert_eq!(
            why(status(br#"{"error": "model not found"}"#)),
            "Ollama respondeu HTTP 404 para o modelo small: model not found"
        );
        assert!(why(status(b"<html>")).ends_with("small: sem detalhe"));
        assert!(why(Ok(json!([]))).starts_with("resposta inesperada do Ollama"));
        let cut = Err(Failure::Network("cut".into()).into());
        assert_eq!(why(cut), "Ollama não respondeu em http://x: cut");
        let long = json!({"message": {"content": "Primeira. A segu"}, "done_reason": "length"});
        assert!(why(Ok(long)).starts_with("resposta cortada"));
    }
}
