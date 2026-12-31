//! `sigil_chess._native`: the Rust core, as Python calls it.

mod online;

use std::panic::{AssertUnwindSafe, catch_unwind};

use pyo3::exceptions::*;
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyBytes, PyDict, PyFloat, PyInt, PyList, PyString};
use serde_json::{Map, Number, Value};
use sigil_chess::error::Error;
use sigil_chess::translate::api::translate;
use sigil_chess::translate::run::{Answer, Host};
use sigil_chess::{api, base64, bridge};

/// Converts a Python value. Objects of the model give their own `to_dict`.
fn to_value(object: &Bound<'_, PyAny>) -> PyResult<Value> {
    if object.is_none() {
        return Ok(Value::Null);
    }
    if let Ok(text) = object.cast::<PyString>() {
        return Ok(Value::String(text.to_cow()?.into_owned()));
    }
    if object.is_instance_of::<PyBool>() {
        return Ok(Value::Bool(object.extract()?));
    }
    if object.is_instance_of::<PyInt>() {
        return Ok(Value::from(object.extract::<i64>()?));
    }
    if object.is_instance_of::<PyFloat>() {
        return Ok(Number::from_f64(object.extract()?).map_or(Value::Null, Value::Number));
    }
    if let Ok(data) = object.cast::<PyBytes>() {
        return Ok(api::bytes_value(data.as_bytes()));
    }
    if let Ok(entries) = object.cast::<PyDict>() {
        let mut map = Map::with_capacity(entries.len());
        for (key, value) in entries.iter() {
            map.insert(key.str()?.to_cow()?.into_owned(), to_value(&value)?);
        }
        return Ok(Value::Object(map));
    }
    if let Ok(method) = object.getattr("to_dict") {
        return to_value(&method.call0()?);
    }
    if object.hasattr("__fspath__")? {
        return Ok(Value::String(object.str()?.to_cow()?.into_owned()));
    }
    object.try_iter()?.map(|item| to_value(&item?)).collect::<PyResult<Vec<_>>>().map(Value::Array)
}

fn to_python<'py>(py: Python<'py>, value: &Value) -> PyResult<Bound<'py, PyAny>> {
    Ok(match value {
        Value::Null => py.None().into_bound(py),
        Value::Bool(flag) => PyBool::new(py, *flag).to_owned().into_any(),
        Value::Number(number) => match number.as_i64() {
            Some(integer) => integer.into_pyobject(py)?.into_any(),
            None => PyFloat::new(py, number.as_f64().unwrap_or(f64::NAN)).into_any(),
        },
        Value::String(text) => PyString::new(py, text).into_any(),
        Value::Array(items) => {
            let list = PyList::empty(py);
            for item in items {
                list.append(to_python(py, item)?)?;
            }
            list.into_any()
        }
        Value::Object(entries) => {
            if let (1, Some(Value::String(text))) = (entries.len(), entries.get("$bytes")) {
                return Ok(PyBytes::new(py, &base64::decode(text).map_err(raised)?).into_any());
            }
            let dict = PyDict::new(py);
            for (key, item) in entries {
                dict.set_item(key, to_python(py, item)?)?;
            }
            dict.into_any()
        }
    })
}

/// The Python exception an error stands for.
fn raised(error: Error) -> PyErr {
    let message = error.message;
    match error.kind {
        "KeyError" => PyKeyError::new_err(message),
        "IndexError" => PyIndexError::new_err(message),
        "TypeError" => PyTypeError::new_err(message),
        "AttributeError" => PyAttributeError::new_err(message),
        "AssertionError" => PyAssertionError::new_err(message),
        "FileNotFoundError" => PyFileNotFoundError::new_err(message),
        "PermissionError" => PyPermissionError::new_err(message),
        "OSError" => PyOSError::new_err(message),
        "RuntimeError" => PyRuntimeError::new_err(message),
        "ImportError" => PyImportError::new_err(message),
        _ => PyValueError::new_err(message),
    }
}

/// Run a core function by name, with keyword-style arguments in a dict.
#[pyfunction]
#[pyo3(signature = (name, args=None))]
fn call<'py>(
    py: Python<'py>,
    name: &str,
    args: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let args = args.map_or(Ok(Value::Null), to_value)?;
    let reply = py.detach(|| guarded(|| api::call(name, &args).map_err(raised)))?;
    to_python(py, &reply)
}

/// Runs `work`, with a panic as a Python error.
fn guarded<T>(work: impl FnOnce() -> PyResult<T>) -> PyResult<T> {
    catch_unwind(AssertUnwindSafe(work))
        .unwrap_or_else(|panic| Err(PyRuntimeError::new_err(bridge::panic_text(&*panic))))
}

/// The service, the memory and the progress bar of a Python caller.
struct Caller<'a, 'py> {
    translator: &'a Bound<'py, PyAny>,
    /// The exception that means "no answer"; any other ends the run.
    service_error: &'a Bound<'py, PyAny>,
    cache: Option<&'a Bound<'py, PyAny>>,
    progress: Option<&'a Bound<'py, PyAny>>,
}

/// `str(object)`.
fn text(object: &Bound<'_, PyAny>) -> PyResult<String> {
    Ok(object.str()?.to_cow()?.into_owned())
}

impl Host for Caller<'_, '_> {
    type Error = PyErr;

    fn translate(&mut self, question: &str) -> PyResult<Answer> {
        let py = self.translator.py();
        match self.translator.call1((question,)) {
            Ok(answer) if answer.is_truthy()? => text(&answer).map(Ok),
            Ok(_) => Ok(Ok(String::new())),
            Err(error) if error.matches(py, self.service_error)? => {
                text(error.value(py).as_any()).map(Err)
            }
            Err(error) => Err(error),
        }
    }

    fn recall(&mut self, original: &str) -> PyResult<Option<String>> {
        let Some(cache) = self.cache else { return Ok(None) };
        cache.call_method1("get", (original,))?.extract()
    }

    fn store(&mut self, original: &str, translation: &str) -> PyResult<()> {
        self.cache.map_or(Ok(()), |cache| cache.set_item(original, translation))
    }

    fn progress(&mut self, done: usize, total: usize, original: &str) -> PyResult<()> {
        self.progress.map_or(Ok(()), |tell| tell.call1((done, total, original)).map(drop))
    }
}

/// Translate many texts, calling back for every request and every memory.
#[pyfunction]
#[pyo3(signature = (args, translator, service_error, cache=None, progress=None))]
fn translate_run<'py>(
    args: &Bound<'py, PyAny>,
    translator: &Bound<'py, PyAny>,
    service_error: &Bound<'py, PyAny>,
    cache: Option<&Bound<'py, PyAny>>,
    progress: Option<&Bound<'py, PyAny>>,
) -> PyResult<Bound<'py, PyAny>> {
    let value = to_value(args)?;
    let mut caller = Caller { translator, service_error, cache, progress };
    let outcome = guarded(|| translate(&value, &mut caller))?;
    to_python(args.py(), &outcome.to_value())
}

/// Run one of the calls of the bridge: JSON text in, JSON text out.
#[pyfunction]
fn bridge_call(py: Python<'_>, name: &str, request: &str) -> String {
    py.detach(|| bridge::call(name, request))
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add("__version__", env!("CARGO_PKG_VERSION"))?;
    module.add("BRIDGE_SCHEMA", bridge::SCHEMA)?;
    module.add_function(wrap_pyfunction!(bridge_call, module)?)?;
    module.add_function(wrap_pyfunction!(translate_run, module)?)?;
    module.add_class::<online::PyTranslator>()?;
    module.add_class::<online::PyModel>()?;
    module.add_class::<online::PyMemory>()?;
    module.add_function(wrap_pyfunction!(online::ollama_models, module)?)?;
    module.add_function(wrap_pyfunction!(online::write_epub, module)?)?;
    module.add_function(wrap_pyfunction!(call, module)?)
}
