/// Accumulates indented source lines, never leaving trailing whitespace.
#[derive(Debug, Default)]
pub(super) struct Writer {
    output: String,
    depth: usize,
}

const INDENT: &str = "    ";

/// The bidirectional formatting characters rustc rejects in comments
/// (`text_direction_codepoint_in_comment`).
const BIDI_CONTROLS: [char; 9] = [
    '\u{202A}', '\u{202B}', '\u{202C}', '\u{202D}', '\u{202E}', '\u{2066}', '\u{2067}', '\u{2068}',
    '\u{2069}',
];

/// Replaces control characters and bidirectional formatting characters, which a comment cannot
/// hold safely, with their `\u{…}` escapes.
fn escape_controls(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() || BIDI_CONTROLS.contains(&character) {
                character.escape_unicode().to_string()
            } else {
                character.to_string()
            }
        })
        .collect()
}

impl Writer {
    pub(super) fn line(&mut self, text: &str) {
        if !text.is_empty() {
            for _ in 0..self.depth {
                self.output.push_str(INDENT);
            }
            self.output.push_str(text);
        }
        self.output.push('\n');
    }

    pub(super) fn blank(&mut self) {
        self.output.push('\n');
    }

    /// Writes a line that opens a block, and indents what follows.
    pub(super) fn open(&mut self, text: &str) {
        self.line(text);
        self.depth += 1;
    }

    /// Outdents, then writes the line that closes the block.
    pub(super) fn close(&mut self, text: &str) {
        self.depth = self.depth.saturating_sub(1);
        self.line(text);
    }

    /// Writes `///` lines, keeping backend text inside them as [`Writer::comment`] does.
    pub(super) fn documentation(&mut self, lines: &[String]) {
        self.comment("///", lines);
    }

    /// Writes one comment line with `marker` (`//`, `//!`, `///`) per element of `lines`. Line
    /// breaks and other control characters inside an element, and the bidirectional-text
    /// characters rustc forbids in comments, are written as `\u{…}` escapes, so backend text
    /// can neither end the comment nor start a new line of Markdown.
    pub(super) fn comment(&mut self, marker: &str, lines: &[String]) {
        for line in lines {
            let text = escape_controls(line);
            if text.is_empty() {
                self.line(marker);
            } else {
                self.line(&format!("{marker} {text}"));
            }
        }
    }

    pub(super) fn finish(self) -> String {
        self.output
    }
}

#[cfg(test)]
mod tests {
    use super::Writer;

    #[test]
    fn comments_escape_line_breaks_and_direction_overrides() {
        let mut writer = Writer::default();
        let text = "The `a\npub fn injected() {}` field \u{202E}reversed\r.".to_owned();
        writer.documentation(&[text, String::new()]);
        assert_eq!(
            writer.finish(),
            "/// The `a\\u{a}pub fn injected() {}` field \\u{202e}reversed\\u{d}.\n///\n"
        );
    }
}
