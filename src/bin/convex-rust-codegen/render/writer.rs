/// Accumulates indented source lines, never leaving trailing whitespace.
#[derive(Debug, Default)]
pub(super) struct Writer {
    output: String,
    depth: usize,
}

const INDENT: &str = "    ";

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

    pub(super) fn documentation(&mut self, lines: &[String]) {
        for line in lines {
            if line.is_empty() {
                self.line("///");
            } else {
                self.line(&format!("/// {line}"));
            }
        }
    }

    pub(super) fn finish(self) -> String {
        self.output
    }
}
