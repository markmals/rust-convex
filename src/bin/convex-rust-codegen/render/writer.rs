/// Accumulates indented source lines, never leaving trailing whitespace.
#[derive(Debug, Default)]
pub(super) struct Writer {
    output: String,
    depth: usize,
}

const INDENT: &str = "    ";

/// Replaces control characters, which a comment cannot hold (a bare carriage return is an error
/// in a doc comment), with their `\u{…}` escapes.
fn escape_controls(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_control() {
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

    /// Writes `///` lines. Backend names inside the text cannot end the comment: a line break
    /// continues it on another `///` line, and other control characters are escaped.
    pub(super) fn documentation(&mut self, lines: &[String]) {
        self.comment("///", lines);
    }

    /// Writes comment lines with `marker` (`//`, `//!`, `///`), keeping all of `lines` inside
    /// the comment as [`Writer::documentation`] does.
    pub(super) fn comment(&mut self, marker: &str, lines: &[String]) {
        for line in lines.iter().flat_map(|line| line.split('\n')) {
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
    fn comments_keep_line_breaks_and_control_characters_inside_the_comment() {
        let mut writer = Writer::default();
        writer.documentation(&[
            "The `a\npub fn injected() {}` field.".to_owned(),
            "carriage\rreturn".to_owned(),
        ]);
        assert_eq!(
            writer.finish(),
            "/// The `a\n/// pub fn injected() {}` field.\n/// carriage\\u{d}return\n"
        );
    }
}
