//! Web services a diagram can be sent to by hand.
//!
//! The local reader is the default and works offline. Some diagrams defeat it,
//! and for those a second opinion helps; but sending a page to a third party is
//! the reader's decision. So a service is described here and never called:
//! nothing is uploaded, and none of them publishes an API that would allow it.

use crate::json::{Value, json};

pub struct ExternalService {
    pub identifier: &'static str,
    pub display_name: &'static str,
    pub url: &'static str,
    pub author: &'static str,
    pub notes: &'static str,
    /// Someone has confirmed that an API exists and may be used.
    pub has_documented_api: bool,
}

pub const EXTERNAL_SERVICES: &[ExternalService] = &[ExternalService {
    identifier: "komtera-chessocr",
    display_name: "Chess OCR (helpman.komtera.lt)",
    url: "https://helpman.komtera.lt/chessocr/",
    author: "Viktoras Paliulionis",
    notes: "A free web tool: upload, paste or drag a chessboard image and it returns the \
            position. No API is published, so ChessBook opens it in your browser rather than \
            calling it. Copy the FEN back when it is done.",
    has_documented_api: false,
}];

impl ExternalService {
    /// The shape the dialog reads. It must be able to warn before anything
    /// leaves the machine.
    pub fn to_value(&self) -> Value {
        json!({
            "id": self.identifier,
            "display_name": self.display_name,
            "url": self.url,
            "author": self.author,
            "notes": self.notes,
            "has_documented_api": self.has_documented_api,
            "sends_image_off_this_machine": true,
        })
    }
}
