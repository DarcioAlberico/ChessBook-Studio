//! The page of the web view written as a PDF, with the headings as its bookmarks.
//! Only what the tools for developers ask of the web view does that.

use std::cell::RefCell;
use std::rc::Rc;

use sigil_chess::base64;
use sigil_chess::json::{Get, Value, json};
use webview2_com::CallDevToolsProtocolMethodCompletedHandler;
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows_core::HSTRING;

type Answer<T> = Result<T, String>;
type Done = Box<dyn FnOnce(Answer<Vec<u8>>)>;

/// How much of it comes at a time: a book may have more than one answer holds.
const PIECE: usize = 1 << 20;

struct Writer {
    view: ICoreWebView2,
    data: RefCell<Vec<u8>>,
    /// Whoever waits for it, until it is told.
    done: RefCell<Option<Done>>,
}

/// Writes it as `options` of `Page.printToPDF` say. `done` is told once, on this
/// thread, and only after this is over if it can be written at all.
pub fn write(view: ICoreWebView2, options: Value, done: Done) {
    let writer = Writer { view, data: RefCell::default(), done: RefCell::new(Some(done)) };
    // A diagram may be letters of a font, which comes after the page itself.
    let fonts = json!({"expression": "document.fonts.ready.then(() => 0)", "awaitPromise": true});
    Rc::new(writer).ask("Runtime.evaluate", &fonts, move |writer, _| {
        writer.ask("Page.printToPDF", &options, |writer, answer| {
            writer.read(answer.text("stream"));
        });
    });
}

impl Writer {
    fn tell(&self, answer: Answer<Vec<u8>>) {
        if let Some(done) = self.done.take() {
            done(answer);
        }
    }

    /// Goes on to `then` with the answer. Without one, it is all over.
    fn ask(
        self: Rc<Self>,
        method: &str,
        parameters: &Value,
        then: impl FnOnce(Rc<Writer>, Value) + 'static,
    ) {
        let writer = self.clone();
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
            move |answered, text: String| {
                let answer = answered.map_err(|error| format!("{error} {text}"));
                let answer =
                    answer.and_then(|()| text.parse::<Value>().map_err(|error| error.to_string()));
                match answer {
                    Ok(answer) => then(writer, answer),
                    Err(reason) => writer.tell(Err(reason)),
                }
                Ok(())
            },
        ));
        let (method, parameters) =
            (HSTRING::from(method), HSTRING::from(parameters.to_string().as_str()));
        // SAFETY: the view is of this thread, and the texts live as long as the call.
        let asked = unsafe { self.view.CallDevToolsProtocolMethod(&method, &parameters, &handler) };
        if let Err(error) = asked {
            self.tell(Err(error.to_string()));
        }
    }

    fn read(self: Rc<Self>, stream: String) {
        let wanted = json!({"handle": stream, "size": PIECE});
        self.ask("IO.read", &wanted, move |writer, answer| {
            let text = answer.text("data");
            let piece = if answer.flag("base64Encoded") {
                base64::decode(&text).map_err(|error| error.message)
            } else {
                Ok(text.into_bytes())
            };
            match piece {
                Ok(piece) => writer.data.borrow_mut().extend(piece),
                Err(reason) => return writer.tell(Err(reason)),
            }
            if !answer.flag("eof") {
                return writer.read(stream);
            }
            writer.tell(Ok(writer.data.take()));
            writer.ask("IO.close", &json!({"handle": stream}), |_, _| ());
        });
    }
}
