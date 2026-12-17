// SPDX-License-Identifier: BSD-3-Clause

use std::{collections::VecDeque, time::Instant};

const BYTE_LIMIT: usize = 256 * 1024;
const TEXT_LIMIT: usize = 512 * 1024;
pub(super) const ROW_LIMIT: usize = 4096;
const COLUMN_LIMIT: usize = 1024;

#[derive(Default)]
enum Parser {
    #[default]
    Text,
    Escape,
    Csi(String),
    Osc {
        escape_pending: bool,
    },
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AnsiStyle {
    pub(crate) color: Option<u8>,
    pub(crate) bold: bool,
}

pub(crate) struct StyledSpan {
    pub(crate) range: std::ops::Range<usize>,
    pub(crate) style: AnsiStyle,
}

fn push_span(spans: &mut Vec<StyledSpan>, range: std::ops::Range<usize>, style: AnsiStyle) {
    if range.is_empty() || style == AnsiStyle::default() {
        return;
    }
    if let Some(last) = spans
        .last_mut()
        .filter(|last| last.range.end == range.start && last.style == style)
    {
        last.range.end = range.end;
    } else {
        spans.push(StyledSpan { range, style });
    }
}

#[derive(Default)]
pub(crate) struct TerminalLine {
    pub(crate) text: String,
    pub(crate) time_ms: u64,
    pub(crate) spans: Vec<StyledSpan>,
    columns: usize,
}

impl TerminalLine {
    fn byte_offset(&self, column: usize) -> usize {
        self.text
            .char_indices()
            .nth(column)
            .map_or(self.text.len(), |(offset, _)| offset)
    }

    fn put(&mut self, col: usize, value: char, style: AnsiStyle) {
        if col >= self.columns {
            self.text
                .extend(std::iter::repeat_n(' ', col - self.columns));
            let start = self.text.len();
            self.text.push(value);
            push_span(&mut self.spans, start..self.text.len(), style);
            self.columns = col + 1;
        } else {
            let start = self.byte_offset(col);
            let end = self.byte_offset(col + 1);
            self.replace_style(start, end, value.len_utf8(), style);
            self.text
                .replace_range(start..end, value.encode_utf8(&mut [0; 4]));
        }
    }

    fn replace_style(&mut self, start: usize, end: usize, length: usize, style: AnsiStyle) {
        if self.spans.is_empty() {
            push_span(&mut self.spans, start..start + length, style);
            return;
        }
        let mut spans = Vec::with_capacity(self.spans.len() + 1);
        for span in &self.spans {
            if span.range.start < start {
                push_span(
                    &mut spans,
                    span.range.start..span.range.end.min(start),
                    span.style,
                );
            }
        }
        push_span(&mut spans, start..start + length, style);
        for span in &self.spans {
            if span.range.end > end {
                push_span(
                    &mut spans,
                    start + length + span.range.start.max(end) - end
                        ..start + length + span.range.end - end,
                    span.style,
                );
            }
        }
        self.spans = spans;
    }

    fn erase(&mut self, mode: u8, col: usize) {
        match mode {
            1 => {
                let len = (col + 1).min(self.columns);
                let end = self.byte_offset(len);
                self.replace_style(0, end, len, AnsiStyle::default());
                self.text.replace_range(..end, &" ".repeat(len));
            }
            2 => {
                self.text.clear();
                self.spans.clear();
                self.columns = 0;
            }
            _ => {
                let end = self.byte_offset(col);
                self.text.truncate(end);
                self.spans.retain_mut(|span| {
                    span.range.end = span.range.end.min(end);
                    !span.range.is_empty()
                });
                self.columns = self.columns.min(col);
            }
        }
    }
}

#[derive(Default)]
pub(crate) struct RttBuffer {
    raw: VecDeque<u8>,
    lines: VecDeque<TerminalLine>,
    text_bytes: usize,
    parser: Parser,
    style: AnsiStyle,
    utf8_remainder: Vec<u8>,
    row: usize,
    column: usize,
    started: Option<Instant>,
    revision: u64,
    // Logical index of lines[0], so selections follow rows across ring eviction.
    first_row: u64,
}

impl RttBuffer {
    pub(crate) fn is_empty(&self) -> bool {
        self.raw.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        *self = Self {
            revision: self.revision.wrapping_add(1),
            first_row: self.first_row + self.lines.len() as u64,
            ..Self::default()
        };
    }

    pub(crate) fn end_stream(&mut self) {
        self.parser = Parser::Text;
        self.style = AnsiStyle::default();
        self.utf8_remainder.clear();
        if self.lines.back().is_some_and(|line| !line.text.is_empty()) {
            self.row = self.lines.len() - 1;
            self.next_line(
                self.started
                    .map_or(0, |started| started.elapsed().as_millis() as u64),
            );
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub(crate) fn raw_bytes(&self) -> Vec<u8> {
        self.raw.iter().copied().collect()
    }

    pub(crate) fn hex_len(&self) -> usize {
        self.raw.len().div_ceil(16)
    }

    pub(crate) fn hex_line(&self, row: usize) -> String {
        use std::fmt::Write as _;
        let mut line = String::with_capacity(47);
        for byte in self.raw.iter().skip(row * 16).take(16) {
            let _ = write!(line, "{byte:02X} ");
        }
        line
    }

    pub(crate) fn lines(&self) -> &VecDeque<TerminalLine> {
        &self.lines
    }

    pub(super) fn first_row(&self) -> u64 {
        self.first_row
    }

    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    pub(crate) fn push_bytes(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        let keep = BYTE_LIMIT.saturating_sub(bytes.len());
        self.raw.drain(..self.raw.len().saturating_sub(keep));
        self.raw
            .extend(&bytes[bytes.len().saturating_sub(BYTE_LIMIT)..]);
        self.revision = self.revision.wrapping_add(1);
        let time_ms = self
            .started
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_millis() as u64;
        if self.lines.is_empty() {
            self.lines.push_back(TerminalLine {
                time_ms,
                ..Default::default()
            });
        }

        if self.utf8_remainder.is_empty() {
            self.decode(bytes, time_ms);
        } else {
            let mut joined = std::mem::take(&mut self.utf8_remainder);
            joined.extend_from_slice(bytes);
            self.decode(&joined, time_ms);
        }
    }

    fn decode(&mut self, mut bytes: &[u8], time_ms: u64) {
        while !bytes.is_empty() {
            match std::str::from_utf8(bytes) {
                Ok(text) => {
                    self.parse(text, time_ms);
                    return;
                }
                Err(error) => {
                    let (valid, rest) = bytes.split_at(error.valid_up_to());
                    self.parse(
                        std::str::from_utf8(valid).expect("valid UTF-8 prefix"),
                        time_ms,
                    );
                    let Some(invalid) = error.error_len() else {
                        self.utf8_remainder.extend_from_slice(rest);
                        return;
                    };
                    self.parse("\u{fffd}", time_ms);
                    bytes = &rest[invalid..];
                }
            }
        }
    }

    fn parse(&mut self, text: &str, time_ms: u64) {
        for ch in text.chars() {
            match &mut self.parser {
                Parser::Text => match ch {
                    '\x1b' => self.parser = Parser::Escape,
                    '\r' => self.column = 0,
                    '\n' => self.next_line(time_ms),
                    '\x08' => self.column = self.column.saturating_sub(1),
                    '\t' => self.column = ((self.column + 8) & !7).min(COLUMN_LIMIT),
                    ch if !ch.is_control() => {
                        if self.column >= COLUMN_LIMIT {
                            self.next_line(time_ms);
                        }
                        let line = &mut self.lines[self.row];
                        let previous = line.text.len();
                        line.put(self.column, ch, self.style);
                        self.text_bytes = self.text_bytes - previous + line.text.len();
                        self.column += 1;
                        self.trim();
                    }
                    _ => {}
                },
                Parser::Escape => {
                    self.parser = match ch {
                        '[' => Parser::Csi(String::new()),
                        ']' => Parser::Osc {
                            escape_pending: false,
                        },
                        '\x1b' => Parser::Escape,
                        _ => Parser::Text,
                    };
                }
                Parser::Csi(args) => match ch {
                    '@'..='~' => {
                        let args = std::mem::take(args);
                        self.parser = Parser::Text;
                        self.csi(&args, ch, time_ms);
                    }
                    '\x1b' => self.parser = Parser::Escape,
                    ' '..='?' if args.len() < 32 => args.push(ch),
                    _ => {}
                },
                Parser::Osc { escape_pending } => {
                    if ch == '\x07' || (*escape_pending && ch == '\\') {
                        self.parser = Parser::Text;
                    } else {
                        *escape_pending = ch == '\x1b';
                    }
                }
            }
        }
    }

    fn next_line(&mut self, time_ms: u64) {
        self.column = 0;
        self.row += 1;
        if self.row == self.lines.len() {
            self.lines.push_back(TerminalLine {
                time_ms,
                ..Default::default()
            });
        }
        self.trim();
    }

    fn trim(&mut self) {
        while self.lines.len() > ROW_LIMIT || self.text_bytes > TEXT_LIMIT {
            if self.row > 0 {
                self.text_bytes -= self.lines.pop_front().unwrap().text.len();
                self.first_row += 1;
                self.row -= 1;
            } else {
                // A cursor rewrite evicted the tail. Invalidate all prior row indices.
                self.first_row += self.lines.len() as u64;
                self.text_bytes -= self.lines.pop_back().unwrap().text.len();
            }
        }
    }

    fn csi(&mut self, args: &str, action: char, time_ms: u64) {
        let (a, b) = args.split_once(';').unwrap_or((args, ""));
        let count = |s: &str| s.parse::<usize>().unwrap_or(1).clamp(1, COLUMN_LIMIT);
        let n = count(a);
        match action {
            'm' => {
                for arg in args.split(';') {
                    match if arg.is_empty() {
                        Ok(0)
                    } else {
                        arg.parse::<u8>()
                    } {
                        Ok(0) => self.style = AnsiStyle::default(),
                        Ok(1) => self.style.bold = true,
                        Ok(22) => self.style.bold = false,
                        Ok(39) => self.style.color = None,
                        Ok(code @ 30..=37) => self.style.color = Some(code - 30),
                        Ok(code @ 90..=97) => self.style.color = Some(code - 90 + 8),
                        _ => {}
                    }
                }
            }
            'A' => self.row = self.row.saturating_sub(n),
            'B' => self.row = (self.row + n).min(self.lines.len() - 1),
            'C' => self.column = (self.column + n).min(COLUMN_LIMIT),
            'D' => self.column = self.column.saturating_sub(n),
            'G' => self.column = n - 1,
            'H' | 'f' => {
                self.row = (n - 1).min(self.lines.len() - 1);
                self.column = count(b) - 1;
            }
            'K' => {
                let line = &mut self.lines[self.row];
                let previous = line.text.len();
                line.erase(a.parse().unwrap_or(0), self.column);
                self.text_bytes = self.text_bytes - previous + line.text.len();
            }
            'J' if matches!(a, "2" | "3") => {
                self.text_bytes = 0;
                self.first_row += self.lines.len() as u64;
                self.lines.clear();
                self.lines.push_back(TerminalLine {
                    time_ms,
                    ..Default::default()
                });
                self.row = 0;
                self.column = 0;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ansi_sgr_colors_and_reset_split_into_styled_spans_across_chunks() {
        let mut buffer = RttBuffer::default();
        for chunk in ["A\x1b[9", "1;1m中", "文\x1b[", "0mB"] {
            buffer.push_bytes(chunk.as_bytes());
        }
        let line = &buffer.lines()[0];
        assert_eq!(line.text, "A中文B");
        assert_eq!(line.spans.len(), 1);
        assert_eq!(line.spans[0].range, 1..7);
        assert_eq!(
            line.spans[0].style,
            AnsiStyle {
                color: Some(9),
                bold: true
            }
        );
        buffer.push_bytes(b"\rXY\x1b[K");
        assert!(buffer.lines()[0].spans.is_empty());
    }

    #[test]
    fn split_multibyte_utf8_and_ansi_across_chunks_does_not_corrupt() {
        let mut buffer = RttBuffer::default();
        for &byte in "中文\x1b[32m就绪\x1b[0m\n".as_bytes() {
            buffer.push_bytes(&[byte]);
        }
        assert_eq!(buffer.lines[0].text, "中文就绪");
        assert!(buffer.lines[1].text.is_empty());
    }

    #[test]
    fn ring_eviction_never_splits_utf8_or_exceeds_row_limit() {
        let mut buffer = RttBuffer::default();
        let data = "中文\n".repeat(160_000);
        for chunk in data.as_bytes().chunks(4096) {
            buffer.push_bytes(chunk);
        }
        assert_eq!(buffer.raw.len(), BYTE_LIMIT);
        assert_eq!(buffer.lines.len(), ROW_LIMIT);
        assert!(buffer
            .lines
            .iter()
            .take(ROW_LIMIT - 1)
            .all(|line| line.text == "中文"));
    }

    #[test]
    fn carriage_return_and_erase_line_update_incrementally() {
        let mut buffer = RttBuffer::default();
        for chunk in [b"Booting...\r".as_slice(), b"OK\x1b[", b"K\r\n"] {
            buffer.push_bytes(chunk);
        }
        assert_eq!(buffer.lines[0].text, "OK");
        assert!(buffer.lines[1].text.is_empty());
    }
}
