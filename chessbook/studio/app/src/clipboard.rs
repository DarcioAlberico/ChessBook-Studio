//! What was copied and pasted lately, to be pasted again.

use eframe::egui::{Context, Event, OutputCommand};

/// How many there are at most, each with a key of its own.
pub const MOST: usize = 20;

/// The last one first.
#[derive(Default)]
pub struct Ring(pub Vec<String>);

impl Ring {
    pub fn keep(&mut self, text: &str) {
        if !text.is_empty() {
            self.0.retain(|own| own != text);
            self.0.insert(0, text.into());
            self.0.truncate(MOST);
        }
    }

    /// What was pasted in this pass, which may come from another program.
    pub fn mind_pasted(&mut self, ctx: &Context) {
        let pasted: Vec<String> = ctx.input(|input| {
            let text = |event: &Event| match event {
                Event::Paste(text) => Some(text.replace("\r\n", "\n")),
                _ => None,
            };
            input.events.iter().filter_map(text).collect()
        });
        pasted.iter().for_each(|text| self.keep(text));
    }

    /// And what was copied, whatever it was copied from.
    pub fn mind_copied(&mut self, ctx: &Context) {
        let copied: Vec<String> = ctx.output(|output| {
            let text = |command: &OutputCommand| match command {
                OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            };
            output.commands.iter().filter_map(text).collect()
        });
        copied.iter().for_each(|text| self.keep(text));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_copied_comes_first_and_once() {
        let mut ring = Ring::default();
        for text in ["a", "b", "", "a"] {
            ring.keep(text);
        }
        assert_eq!(ring.0, ["a", "b"]);
        (0..30).for_each(|number| ring.keep(&number.to_string()));
        assert_eq!((ring.0.len(), ring.0[0].as_str()), (MOST, "29"));
    }
}
