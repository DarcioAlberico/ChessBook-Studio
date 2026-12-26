//! The translation services: what each is asked, how its answer is read, how
//! long to wait for it, and what a run reports. The connection itself is in the
//! `io` crate.

use std::fmt::Write;
use std::sync::LazyLock;

use regex::Regex;

use super::entities::{escape, unescape};
use super::glossary::{Kind, rules_for, seed_rules};
use super::sentinel;
use crate::error::{Error, Result};
use crate::json::{Dump, Get, Value, json, text_of, truthy};
use crate::pystr;
use crate::regexes::compile;

// -- pace ---------------------------------------------------------------------

/// Seconds between requests, picked at random in this range. A request carries
/// dozens of texts, so the pace can be brisk, but the free endpoint allows
/// about five requests a second and answers a faster run with a 429.
pub const BASE_DELAY: (f64, f64) = (0.25, 0.45);
pub const PACE_FIRST_MULTIPLIER: f64 = 6.0;
pub const PACE_GROWTH: f64 = 5.0;
pub const PACE_MAX_MULTIPLIER: f64 = 60.0;
pub const PACE_DECAY: f64 = 0.5;
pub const PACE_CLEAN_STREAK: i64 = 25;

/// A 429 is the service asking for a slower pace; a 5xx is its own trouble.
pub const RETRY_BASE_SECONDS: f64 = 0.6;
pub const RETRY_BASE_429_SECONDS: f64 = 2.0;
pub const RETRY_MAX_SECONDS: f64 = 20.0;

/// How long one run may wait for a service that keeps answering 429.
pub const COOLDOWN_BUDGET_SECONDS: f64 = 15.0 * 60.0;

/// The interval between requests, which reacts to what the service answers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pacer {
    pub multiplier: f64,
    /// Good answers since the pace last changed.
    pub clean_run: i64,
    pub rate_limited: i64,
}

impl Default for Pacer {
    fn default() -> Pacer {
        Pacer { multiplier: 1.0, clean_run: 0, rate_limited: 0 }
    }
}

impl Pacer {
    pub fn record_rate_limited(&mut self) {
        self.rate_limited += 1;
        self.clean_run = 0;
        self.multiplier =
            (self.multiplier * PACE_GROWTH).clamp(PACE_FIRST_MULTIPLIER, PACE_MAX_MULTIPLIER);
    }

    pub fn record_success(&mut self) {
        if self.multiplier <= 1.0 {
            return;
        }
        self.clean_run += 1;
        if self.clean_run >= PACE_CLEAN_STREAK {
            self.clean_run = 0;
            self.multiplier = (self.multiplier * PACE_DECAY).max(1.0);
        }
    }
}

fn doubling(first: f64, times: i64, limit: f64) -> f64 {
    let times = times.clamp(-1000, 1000) as i32;
    (first * 2f64.powi(times)).min(limit)
}

/// Seconds before asking again after failure number `attempt`, before chance
/// spreads them.
pub fn retry_delay(attempt: i64, status: Option<i64>) -> f64 {
    let base = if status == Some(429) { RETRY_BASE_429_SECONDS } else { RETRY_BASE_SECONDS };
    doubling(base, attempt.saturating_sub(1), RETRY_MAX_SECONDS)
}

/// How a service is waited out when it answers 429: a doubling pause.
///
/// A 429 that greets the very first request is not throttling but a block on
/// this address, and no number of quick retries gets through it. So it costs a
/// wait, not an attempt, until the run's budget is spent.
#[derive(Clone, Copy)]
pub struct Cooldown {
    first: f64,
    max: f64,
}

impl Cooldown {
    pub const FREE: Cooldown = Cooldown { first: 20.0, max: 300.0 };
    /// A service with a key that keeps refusing has a quota, not a hiccup.
    pub const KEYED: Cooldown = Cooldown { first: 5.0, max: 60.0 };

    /// Seconds to wait after the `count`th 429 in a row, honouring the
    /// service's own `Retry-After`; `None` once that would exceed the budget
    /// of which `used` seconds are gone.
    pub fn wait(self, count: i64, used: f64, retry_after: &str) -> Option<f64> {
        let mut wait = doubling(self.first, count.saturating_sub(1), self.max);
        let digits = sentinel::ascii_digits(pystr::strip(retry_after));
        if !digits.is_empty() && digits.bytes().all(|c| c.is_ascii_digit()) {
            wait = wait.max(digits.parse().unwrap_or(f64::INFINITY));
        }
        (used + wait <= COOLDOWN_BUDGET_SECONDS).then_some(wait)
    }
}

// -- languages and prompts ----------------------------------------------------

pub const LANGUAGE_NAMES: [(&str, &str); 29] = [
    ("en", "English"),
    ("pt", "Brazilian Portuguese"),
    ("pt-br", "Brazilian Portuguese"),
    ("pt-pt", "European Portuguese"),
    ("es", "Spanish"),
    ("fr", "French"),
    ("de", "German"),
    ("it", "Italian"),
    ("ru", "Russian"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("cs", "Czech"),
    ("hu", "Hungarian"),
    ("ro", "Romanian"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("el", "Greek"),
    ("sv", "Swedish"),
    ("da", "Danish"),
    ("fi", "Finnish"),
    ("nb", "Norwegian"),
    ("no", "Norwegian"),
    ("ja", "Japanese"),
    ("zh", "Chinese"),
    ("ko", "Korean"),
    ("ar", "Arabic"),
    ("he", "Hebrew"),
    ("ca", "Catalan"),
    ("auto", "the source language (detect it)"),
];

/// A language's English name, or its code when it is not a known one.
pub fn language_name(code: &str) -> String {
    let code = pystr::strip(code).to_lowercase();
    let main = code.split('-').next().unwrap_or_default();
    let name = |wanted: &str| LANGUAGE_NAMES.iter().find(|(known, _)| *known == wanted);
    name(&code).or_else(|| name(main)).map_or_else(|| code.clone(), |(_, name)| name.to_string())
}

/// `knight=cavalo, bishop=bispo, ...` from the seed, for a model's prompt.
pub fn glossary_hint(target: &str, limit: usize) -> String {
    let pairs: Vec<String> = rules_for(seed_rules(), Kind::Suggestion, "", target)
        .iter()
        .filter(|rule| rule.pattern.to_lowercase() != rule.replacement.to_lowercase())
        .take(limit.max(1))
        .map(|rule| format!("{}={}", rule.pattern, rule.replacement))
        .collect();
    pairs.join(", ")
}

pub fn system_prompt(source: &str, target: &str) -> String {
    let hint = match glossary_hint(target, 60) {
        hint if hint.is_empty() => hint,
        hint => format!(" Preferred terms: {hint}."),
    };
    format!(
        "You are a professional translator of chess books. Translate the user's text from \
         {} to {}. The text may contain placeholders such as [[0]] or [[12]] standing \
         for chess moves or formatting: keep every placeholder exactly as written, in its place, \
         with the same count and numbers; never translate, drop, add or renumber them. \
         Translate everything else faithfully and idiomatically, keeping chess terminology.\
         {hint} Output only the translation, nothing else.",
        language_name(source),
        language_name(target),
    )
}

/// `⟦n⟧` becomes `[[n]]`, which is what two local models were measured to copy
/// most reliably. Also returns how many there are.
pub fn to_model_placeholders(text: &str) -> (String, usize) {
    let text_out = sentinel::rewrite(text, |digits| format!("[[{digits}]]"));
    (text_out, sentinel::indices(text).len())
}

pub fn from_model_placeholders(text: &str) -> String {
    static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| compile(r"\[\[\s*(\d+)\s*\]\]"));
    PLACEHOLDER.replace_all(text, "⟦$1⟧").into_owned()
}

// -- requests -------------------------------------------------------------------

/// A POST to make.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Vec<u8>,
}

impl Request {
    /// A form keeps the text, and any key, out of the URL, where Cyrillic
    /// would also triple in size.
    fn form(url: &str, fields: &[(&str, &str)]) -> Request {
        let fields: Vec<String> = fields
            .iter()
            .map(|(name, value)| format!("{}={}", form_encoded(name), form_encoded(value)))
            .collect();
        Request {
            url: url.into(),
            headers: vec![(
                "Content-Type",
                "application/x-www-form-urlencoded;charset=utf-8".into(),
            )],
            body: fields.join("&").into_bytes(),
        }
    }

    fn header(mut self, name: &'static str, value: impl Into<String>) -> Request {
        self.headers.push((name, value.into()));
        self
    }
}

fn form_encoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b' ' => out.push('+'),
            b'_' | b'.' | b'-' | b'~' => out.push(byte.into()),
            _ if byte.is_ascii_alphanumeric() => out.push(byte.into()),
            _ => _ = write!(out, "%{byte:02X}"),
        }
    }
    out
}

/// The services that take one form and answer one JSON document.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    /// The public endpoint behind Google Translate: no key, and no promises.
    Google,
    GoogleCloud,
    DeepL,
}

/// Whose language is told apart from "let the service guess".
fn declared(language: &str) -> Option<&str> {
    Some(language).filter(|language| !matches!(*language, "" | "auto"))
}

fn main_language(code: &str) -> &str {
    code.split('-').next().unwrap_or_default()
}

/// DeepL wants a region for some targets and none for a source.
pub fn deepl_language(code: &str, is_target: bool) -> String {
    let code = pystr::strip(code).to_lowercase();
    match code.as_str() {
        "pt" | "pt-br" if is_target => "PT-BR".into(),
        "en" if is_target => "EN-US".into(),
        _ => main_language(&code).to_uppercase(),
    }
}

impl Service {
    pub fn from_name(name: &str) -> Service {
        match name {
            "deepl" => Service::DeepL,
            "google-cloud" => Service::GoogleCloud,
            _ => Service::Google,
        }
    }

    /// Where the service is; a DeepL key says which of its two addresses.
    pub fn url(self, key: &str) -> String {
        match self {
            Service::Google => "https://translate.googleapis.com/translate_a/single".into(),
            Service::GoogleCloud => {
                "https://translation.googleapis.com/language/translate/v2".into()
            }
            Service::DeepL => {
                let host =
                    if key.ends_with(":fx") { "api-free.deepl.com" } else { "api.deepl.com" };
                format!("https://{host}/v2/translate")
            }
        }
    }

    /// What to ask `url` for the translation of `text`; `key` is the user's,
    /// for a service that needs one.
    pub fn request(self, url: &str, text: &str, source: &str, target: &str, key: &str) -> Request {
        match self {
            Service::Google => Request::form(
                url,
                &[("client", "gtx"), ("sl", source), ("tl", target), ("dt", "t"), ("q", text)],
            )
            .header("User-Agent", "Mozilla/5.0 (ChessBook Studio)"),
            Service::GoogleCloud => {
                let mut fields = vec![
                    ("q", text),
                    ("target", main_language(target)),
                    ("format", "text"),
                    ("key", key),
                ];
                fields.extend(declared(source).map(|code| ("source", main_language(code))));
                Request::form(url, &fields)
            }
            Service::DeepL => {
                // Sentinels travel as XML tags, which the API is told to leave
                // alone, and the prose around them is escaped to match.
                let text =
                    sentinel::rewrite(&escape(text), |digits| format!("<x i=\"{digits}\"/>"));
                let target = deepl_language(target, true);
                let source = declared(source).map(|code| deepl_language(code, false));
                let mut fields = vec![
                    ("text", text.as_str()),
                    ("target_lang", &target),
                    ("tag_handling", "xml"),
                    ("ignore_tags", "x"),
                    ("preserve_formatting", "1"),
                ];
                fields.extend(source.as_deref().map(|code| ("source_lang", code)));
                Request::form(url, &fields).header("Authorization", format!("DeepL-Auth-Key {key}"))
            }
        }
    }

    /// The translation in a service's answer.
    pub fn read(self, payload: Value) -> Result<String> {
        match self {
            Service::Google => read_google(payload),
            Service::GoogleCloud => {
                let translations = item(item(payload, "data")?, "translations")?;
                Ok(text_of(&item(first(translations)?, "translatedText")?))
            }
            Service::DeepL => {
                // The placeholder comes back self-closed, or as an empty pair.
                static TAG: LazyLock<Regex> =
                    LazyLock::new(|| compile(r#"<x\s+i="(\d+)"\s*(?:/>|>\s*</x>)"#));
                let text = text_of(&item(first(item(payload, "translations")?)?, "text")?);
                Ok(unescape(&TAG.replace_all(&text, "⟦$1⟧")).into_owned())
            }
        }
    }
}

/// One paragraph for a model served by Ollama. Thinking is switched off: it
/// cost 500 tokens and five seconds a paragraph for no better translation.
pub fn chat_request(url: &str, model: &str, system: &str, text: &str, attempt: i64) -> Request {
    let user = if attempt > 1 {
        format!(
            "Translate the text below. Copy each [[n]] placeholder unchanged and in place; \
             there must be exactly the same placeholders in your answer.\n\n{text}"
        )
    } else {
        text.into()
    };
    let body = json!({
        "model": model,
        "stream": false,
        "think": false,
        "keep_alive": "15m",
        "options": {"temperature": 0.0, "num_ctx": 4096, "num_predict": 2048},
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ],
    });
    Request {
        url: format!("{url}/api/chat"),
        headers: vec![("Content-Type", "application/json".into())],
        body: Dump { ensure_ascii: true, ..Dump::default() }.write(&body).into_bytes(),
    }
}

/// The translation in Ollama's answer.
pub fn read_chat(payload: &Value) -> Result<String> {
    let entries = |value: &'_ Value| {
        let name = type_name(value);
        value
            .as_object()
            .cloned()
            .ok_or_else(|| Error::value(format!("'{name}' object has no attribute 'get'")))
    };
    let reply = entries(payload)?;
    let message = Some(reply.field("message")).filter(|message| truthy(message));
    let message = message.map(entries).transpose()?.unwrap_or_default();
    let content = Some(message.field("content")).filter(|content| truthy(content));
    Ok(content.map(|content| pystr::strip(&text_of(content)).to_string()).unwrap_or_default())
}

// -- answers ----------------------------------------------------------------------

// The reasons below reach the user inside "resposta inesperada do serviço",
// worded as the Python this code comes from worded them.

fn type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "NoneType",
        Value::Bool(_) => "bool",
        Value::Number(number) if number.is_f64() => "float",
        Value::Number(_) => "int",
        Value::String(_) => "str",
        Value::Array(_) => "list",
        Value::Object(_) => "dict",
    }
}

fn not_subscriptable(value: &Value) -> Error {
    Error::value(format!("'{}' object is not subscriptable", type_name(value)))
}

/// `value[key]`.
fn item(value: Value, key: &str) -> Result<Value> {
    match value {
        Value::Object(mut entries) => {
            entries.shift_remove(key).ok_or_else(|| Error::value(pystr::repr(key)))
        }
        Value::Array(_) => Err(Error::value("list indices must be integers or slices, not str")),
        Value::String(_) => Err(Error::value("string indices must be integers, not 'str'")),
        other => Err(not_subscriptable(&other)),
    }
}

/// `value[0]`.
fn first(value: Value) -> Result<Value> {
    match value {
        Value::Array(items) => {
            items.into_iter().next().ok_or_else(|| Error::value("list index out of range"))
        }
        Value::String(text) => match text.chars().next() {
            Some(c) => Ok(Value::from(c.to_string())),
            None => Err(Error::value("string index out of range")),
        },
        Value::Object(_) => Err(Error::value("0")),
        other => Err(not_subscriptable(&other)),
    }
}

/// The free endpoint answers `[[["Olá", "Hello", ...], ...], ...]`.
fn read_google(payload: Value) -> Result<String> {
    let segments = match first(payload)? {
        Value::Array(segments) => segments,
        Value::String(text) => text.chars().map(|c| Value::from(c.to_string())).collect(),
        Value::Object(entries) => entries.into_iter().map(|(key, _)| Value::from(key)).collect(),
        other => {
            let name = type_name(&other);
            return Err(Error::value(format!("'{name}' object is not iterable")));
        }
    };
    let mut texts = Vec::new();
    for segment in segments.into_iter().filter(truthy) {
        texts.push(first(segment)?);
    }
    texts.retain(truthy);
    texts
        .iter()
        .enumerate()
        .map(|(index, text)| {
            text.as_str().ok_or_else(|| {
                let name = type_name(text);
                Error::value(format!("sequence item {index}: expected str instance, {name} found"))
            })
        })
        .collect()
}

// -- configuration ------------------------------------------------------------------

/// What `translator.json` says before the user edits it.
pub fn default_config() -> Value {
    json!({
        "_help": "Serviços do tradutor do ChessBook Studio. 'provider' é o padrão do diálogo: \
                  google (gratuito, sem chave, sujeito a bloqueio por excesso de uso), ollama \
                  (modelo local, sem cota), deepl (chave em deepl_key; termina em ':fx' na conta \
                  gratuita) ou google-cloud (chave de API em google_cloud_key).",
        "provider": "google",
        "deepl_key": "",
        "google_cloud_key": "",
        "ollama": {
            "url": "http://localhost:11434",
            "model": "gemma4:e4b",
            "fallback_model": "translategemma:4b",
        },
    })
}

/// The defaults with the texts of the user's file over them; anything else in
/// the file is ignored.
pub fn merge_config(loaded: &Value) -> Value {
    let mut config = default_config();
    for (key, value) in loaded.as_object().into_iter().flatten() {
        if let ("ollama", Some(options)) = (key.as_str(), value.as_object()) {
            for (option, value) in options.iter().filter(|(_, value)| value.is_string()) {
                config["ollama"][option] = value.clone();
            }
        } else if value.is_string() {
            config[key] = value.clone();
        }
    }
    config
}

/// `(id, label, model)` of every service usable now, Google first. `models`
/// are those a running Ollama serves.
pub fn available_providers(config: &Value, models: &[String]) -> Vec<[String; 3]> {
    let provider = |id: &str, label: &str| [id.into(), label.into(), String::new()];
    let mut providers = vec![provider("google", "Google Translate (gratuito, sem chave)")];
    if let Some(first) = models.first() {
        let wanted = config.field("ollama").text("model");
        let (model, note) = if models.contains(&wanted) {
            (&wanted, String::new())
        } else {
            let note = format!(" — '{wanted}' não está instalado; usando o primeiro disponível");
            (first, note)
        };
        providers.push([
            "ollama".into(),
            format!("Ollama local — {model}{note}"),
            model.to_string(),
        ]);
    }
    if config.flag("deepl_key") {
        providers.push(provider("deepl", "DeepL (chave configurada)"));
    }
    if config.flag("google_cloud_key") {
        providers.push(provider("google-cloud", "Google Cloud Translation (chave configurada)"));
    }
    providers
}

// -- report ---------------------------------------------------------------------------

/// The failures and warnings of a run, as text for the translator to review.
///
/// `report` has the counts by name, `failures` (`text`, `reason`) and
/// `warnings` (the original, its sentences); `translations` gives what each
/// original with a warning became.
pub fn qa_report(
    report: &Value,
    translations: &Value,
    source: &str,
    target: &str,
    unit_name: &str,
) -> String {
    let count = |key: &str| report.integer(key, 0);
    let failures = report.list("failures");
    let warnings = report.entries("warnings");
    let rule = "=".repeat(72);
    let mut lines = vec![
        format!("Relatório de QA — tradução {source} -> {target}"),
        String::new(),
        format!("{unit_name} distintos: {}", count("total")),
        format!("  traduzidos agora:     {}", count("translated")),
        format!("  da memória:           {}", count("cached")),
        format!("  esvaziados (cleanup): {}", count("cleaned_empty")),
        format!("  falhas:               {}", failures.len()),
        format!("  com aviso de QA:      {}", warnings.len()),
        format!(
            "Requisições ao serviço: {} (lotes desalinhados: {})",
            count("requests"),
            count("misaligned_batches")
        ),
    ];
    if report.flag("aborted") {
        lines.push("EXECUÇÃO ABORTADA pelo disjuntor: o serviço parou de responder.".into());
    }
    let mut section = |title: &str, body: Vec<String>| {
        if !body.is_empty() {
            lines.extend([String::new(), rule.clone(), title.into(), rule.clone()]);
            lines.extend(body);
        }
    };
    let failed = failures.iter().flat_map(|failure| {
        [String::new(), format!("[{}]", failure.text("reason")), failure.text("text")]
    });
    let flagged = warnings.iter().flat_map(|(original, sentences)| {
        let sentences = sentences.as_array().into_iter().flatten().map(text_of);
        [
            String::new(),
            format!("ORIGINAL:  {original}"),
            format!("TRADUÇÃO:  {}", translations.text(original)),
        ]
        .into_iter()
        .chain(sentences.map(|sentence| format!("  - {sentence}")))
    });
    section("FALHAS (o texto ficou no idioma original)", failed.collect());
    section("AVISOS DE QA (revisar)", flagged.collect());
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_429_slows_the_run_down_and_good_answers_speed_it_up() {
        let mut pacer = Pacer::default();
        pacer.record_rate_limited();
        pacer.record_rate_limited();
        assert_eq!((pacer.multiplier, pacer.rate_limited), (30.0, 2));
        (0..PACE_CLEAN_STREAK).for_each(|_| pacer.record_success());
        assert_eq!(pacer.multiplier, 15.0);
    }

    #[test]
    fn a_wait_doubles_until_the_budget_ends() {
        let wait = |count, used, after| Cooldown::FREE.wait(count, used, after);
        assert_eq!((wait(1, 0.0, ""), wait(2, 20.0, "")), (Some(20.0), Some(40.0)));
        assert_eq!((wait(9, 0.0, ""), wait(1, 0.0, " 90 ")), (Some(300.0), Some(90.0)));
        assert_eq!((wait(9, 601.0, ""), wait(1, 0.0, "901")), (None, None));
        assert_eq!((retry_delay(2, Some(503)), retry_delay(9000, None)), (1.2, 20.0));
    }

    #[test]
    fn deepl_speaks_xml() {
        assert_eq!(Service::DeepL.url("k:fx"), "https://api-free.deepl.com/v2/translate");
        assert_eq!(Service::DeepL.url("k"), "https://api.deepl.com/v2/translate");
        let request = Service::DeepL.request("https://x", "A ⟦0⟧ < B", "en-US", "pt", "k:fx");
        assert_eq!(
            String::from_utf8(request.body).unwrap(),
            "text=A+%3Cx+i%3D%220%22%2F%3E+%26lt%3B+B&target_lang=PT-BR&tag_handling=xml\
             &ignore_tags=x&preserve_formatting=1&source_lang=EN"
        );
        let answer = json!({"translations": [{"text": "Um <x i=\"0\"></x> &lt; B"}]});
        assert_eq!(Service::DeepL.read(answer).unwrap(), "Um ⟦0⟧ < B");
    }

    #[test]
    fn an_unexpected_answer_says_what_is_wrong_with_it() {
        let read = |service: Service, payload| service.read(payload).unwrap_err().message;
        assert_eq!(read(Service::DeepL, json!({})), "'translations'");
        assert_eq!(read(Service::Google, json!([null])), "'NoneType' object is not iterable");
        assert_eq!(
            read_chat(&json!([])).unwrap_err().message,
            "'list' object has no attribute 'get'"
        );
        let google = json!([[["Um ", "A "], null, [null, "x"], ["dois"]]]);
        assert_eq!(Service::Google.read(google).unwrap(), "Um dois");
    }
}
