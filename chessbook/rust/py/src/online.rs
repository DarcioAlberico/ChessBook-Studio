//! The services, the memory and the EPUB file, as Python calls them.
//!
//! The interpreter is let go while the network, the disk or a pause is waited
//! for, and taken back for each of the caller's functions.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyDict, PyType};
use sigil_chess::translate::service::Service;
use sigil_chess_io::translator::{Job, Translator};
use sigil_chess_io::wait::{Listener, Stop};
use sigil_chess_io::web::Web;
use sigil_chess_io::{archive, memory, model};

use crate::raised;

/// The functions of a Python caller.
struct Caller {
    log: Py<PyAny>,
    cancelled: Py<PyAny>,
    on_wait: Option<Py<PyAny>>,
}

impl Listener for Caller {
    type Error = PyErr;

    fn log(&mut self, line: &str) -> PyResult<()> {
        Python::attach(|py| self.log.call1(py, (line,)).map(drop))
    }

    fn cancelled(&mut self) -> PyResult<bool> {
        Python::attach(|py| self.cancelled.call0(py)?.is_truthy(py))
    }

    fn waiting(&mut self, remaining: f64, total: f64, reason: &str) -> PyResult<()> {
        let Some(on_wait) = &self.on_wait else { return Ok(()) };
        Python::attach(|py| on_wait.call1(py, (remaining, total, reason)).map(drop))
    }
}

/// The exceptions that stand for a service without an answer and for Cancel.
struct Exceptions {
    service: Py<PyType>,
    cancelled: Py<PyType>,
}

impl Exceptions {
    fn raise(&self, py: Python<'_>, stop: Stop<PyErr>) -> PyErr {
        match stop {
            Stop::Listener(error) => error,
            Stop::Cancelled => PyErr::from_type(self.cancelled.bind(py).clone(), ()),
            Stop::Service(why) => PyErr::from_type(self.service.bind(py).clone(), (why,)),
        }
    }
}

/// A service on the network that takes one text and gives its translation.
#[pyclass(name = "Translator", module = "sigil_chess._native", frozen)]
pub struct PyTranslator {
    translator: Translator,
    exceptions: Exceptions,
}

#[pymethods]
impl PyTranslator {
    #[new]
    #[pyo3(signature = (service, *, url, source, target, key, proxy, service_error, cancelled_error))]
    #[expect(clippy::too_many_arguments, reason = "they are named by the caller")]
    fn new(
        service: &str,
        url: String,
        source: String,
        target: String,
        key: String,
        proxy: &str,
        service_error: Py<PyType>,
        cancelled_error: Py<PyType>,
    ) -> PyTranslator {
        let job = Job { service: Service::from_name(service), url, source, target, key };
        PyTranslator {
            translator: Translator::new(job, proxy),
            exceptions: Exceptions { service: service_error, cancelled: cancelled_error },
        }
    }

    fn translate(
        &self,
        py: Python<'_>,
        text: &str,
        log: Py<PyAny>,
        cancelled: Py<PyAny>,
        on_wait: Option<Py<PyAny>>,
    ) -> PyResult<String> {
        let mut caller = Caller { log, cancelled, on_wait };
        py.detach(|| self.translator.translate(text, &mut caller))
            .map_err(|stop| self.exceptions.raise(py, stop))
    }

    /// What the run has cost so far.
    fn tally<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let tally = self.translator.tally();
        let out = PyDict::new(py);
        out.set_item("requests", tally.requests)?;
        out.set_item("cooldowns", tally.cooldowns)?;
        out.set_item("cooldown_used", tally.cooldown_used)?;
        out.set_item("multiplier", tally.pacer.multiplier)?;
        out.set_item("clean_run", tally.pacer.clean_run)?;
        out.set_item("rate_limited", tally.pacer.rate_limited)?;
        Ok(out)
    }
}

/// A model served by a local Ollama.
#[pyclass(name = "Model", module = "sigil_chess._native", frozen)]
pub struct PyModel {
    model: model::Model,
    exceptions: Exceptions,
}

#[pymethods]
impl PyModel {
    #[new]
    #[pyo3(signature = (url, models, *, source, target, proxy, timeout, service_error, cancelled_error))]
    #[expect(clippy::too_many_arguments, reason = "they are named by the caller")]
    fn new(
        url: &str,
        models: Vec<String>,
        source: &str,
        target: &str,
        proxy: &str,
        timeout: f64,
        service_error: Py<PyType>,
        cancelled_error: Py<PyType>,
    ) -> PyModel {
        PyModel {
            model: model::Model::new(url, models, source, target, proxy, timeout),
            exceptions: Exceptions { service: service_error, cancelled: cancelled_error },
        }
    }

    fn translate(
        &self,
        py: Python<'_>,
        text: &str,
        log: Py<PyAny>,
        cancelled: Py<PyAny>,
    ) -> PyResult<String> {
        let mut caller = Caller { log, cancelled, on_wait: None };
        py.detach(|| self.model.translate(text, &mut caller))
            .map_err(|stop| self.exceptions.raise(py, stop))
    }

    #[getter]
    fn requests(&self) -> i64 {
        self.model.requests()
    }

    #[getter]
    fn retries(&self) -> i64 {
        self.model.retries()
    }

    #[getter]
    fn system_prompt(&self) -> &str {
        &self.model.system_prompt
    }
}

/// The models an Ollama at `url` serves; `None` when it does not answer.
#[pyfunction]
pub fn ollama_models(py: Python<'_>, url: &str, proxy: &str, timeout: f64) -> Option<Vec<String>> {
    py.detach(|| Web::new(proxy, timeout).ollama_models(url))
}

/// The translations already paid for, for one pair of languages.
#[pyclass(name = "Memory", module = "sigil_chess._native", frozen)]
pub struct PyMemory(Mutex<Option<memory::Memory>>);

impl PyMemory {
    fn lock(&self) -> MutexGuard<'_, Option<memory::Memory>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with<T: Send>(
        &self,
        py: Python<'_>,
        work: impl FnOnce(&memory::Memory) -> sigil_chess::error::Result<T> + Send,
    ) -> PyResult<T> {
        py.detach(|| match &*self.lock() {
            Some(memory) => work(memory).map_err(raised),
            None => Err(PyValueError::new_err("the translation memory is closed")),
        })
    }
}

#[pymethods]
impl PyMemory {
    #[new]
    fn new(py: Python<'_>, path: PathBuf, source: &str, target: &str) -> PyResult<PyMemory> {
        let memory = py.detach(|| memory::Memory::open(&path, source, target)).map_err(raised)?;
        Ok(PyMemory(Mutex::new(Some(memory))))
    }

    fn get(&self, py: Python<'_>, original: &str) -> PyResult<Option<String>> {
        self.with(py, |memory| memory.get(original))
    }

    fn set(&self, py: Python<'_>, original: &str, translated: &str) -> PyResult<()> {
        self.with(py, |memory| memory.set(original, translated))
    }

    fn delete(&self, py: Python<'_>, original: &str) -> PyResult<()> {
        self.with(py, |memory| memory.delete(original))
    }

    fn originals(&self, py: Python<'_>) -> PyResult<Vec<String>> {
        self.with(py, memory::Memory::originals)
    }

    fn count(&self, py: Python<'_>) -> PyResult<i64> {
        self.with(py, memory::Memory::count)
    }

    fn close(&self, py: Python<'_>) {
        py.detach(|| self.lock().take());
    }
}

/// Writes a book's files, path to bytes, as an EPUB.
#[pyfunction]
pub fn write_epub(py: Python<'_>, target: PathBuf, files: &Bound<'_, PyDict>) -> PyResult<()> {
    let files: Vec<(String, Bound<'_, PyBytes>)> = files
        .iter()
        .map(|(path, data)| Ok((path.extract()?, data.cast_into::<PyBytes>()?)))
        .collect::<PyResult<_>>()?;
    let files: Vec<(String, &[u8])> =
        files.iter().map(|(path, data)| (path.clone(), data.as_bytes())).collect();
    py.detach(|| archive::write_epub(&target, &files)).map_err(raised)
}
