// Hand-rolled RFC 4180 CSV parser.
//
// The standard libraries do this perfectly well; we re-implement it because
// the rules are not as obvious as they look and the edge cases are exactly
// the part of the article worth showing. The four rules that matter:
//
//   1. Fields are separated by `delim` (`,` by default).
//   2. Records are separated by CR, LF, or CRLF.
//   3. A field that contains the delimiter, a CR/LF, or a `"` MUST be
//      wrapped in `"..."`.
//   4. Inside a quoted field, the only way to write a `"` is `""` (two
//      consecutive double quotes). Backslash escapes do NOT exist in
//      RFC 4180; treating `\"` as an escape is a gnu-csv extension.
//
// The state machine below has four states: Start (between fields),
// Unquoted (in a bare field), Quoted (in a "..." field), and QuotedQuote
// (just saw a `"` inside a quoted field — could be end-of-field or an
// escaped quote depending on what comes next).

use std::io::{BufRead, BufReader, Read};

#[derive(Debug, Clone)]
pub struct Record {
    pub fields: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
enum State {
    Start,
    Unquoted,
    Quoted,
    QuotedQuote,
}

pub struct Reader<R: Read> {
    inner: BufReader<R>,
    delim: u8,
    buf: Vec<u8>,
    eof: bool,
    pos: usize,
}

impl<R: Read> Reader<R> {
    pub fn new(inner: R, delim: u8) -> Self {
        Self {
            inner: BufReader::with_capacity(64 * 1024, inner),
            delim,
            buf: Vec::new(),
            eof: false,
            pos: 0,
        }
    }

    /// Refill the read buffer with the next chunk from the source.
    /// Returns `false` once the source is exhausted.
    fn refill(&mut self) -> std::io::Result<bool> {
        if self.eof {
            return Ok(false);
        }
        let unread = self.buf.len().saturating_sub(self.pos);
        // Move the unread tail to the front so we can grow without realloc.
        if self.pos > 0 {
            self.buf.drain(..self.pos);
            self.pos = 0;
        }
        let chunk = self.inner.fill_buf()?;
        if chunk.is_empty() {
            self.eof = true;
            return Ok(unread > 0);
        }
        self.buf.extend_from_slice(chunk);
        let n = chunk.len();
        self.inner.consume(n);
        Ok(true)
    }

    fn next_byte(&mut self) -> std::io::Result<Option<u8>> {
        loop {
            if self.pos < self.buf.len() {
                let b = self.buf[self.pos];
                self.pos += 1;
                return Ok(Some(b));
            }
            if !self.refill()? {
                return Ok(None);
            }
        }
    }

    /// Pull the next record out of the stream. Returns `None` at EOF.
    pub fn next_record(&mut self) -> std::io::Result<Option<Record>> {
        let mut state = State::Start;
        let mut field = Vec::<u8>::new();
        let mut fields = Vec::<String>::new();
        let mut got_anything = false;

        while let Some(b) = self.next_byte()? {
            got_anything = true;
            match state {
                State::Start => match b {
                    b'"' => state = State::Quoted,
                    c if c == self.delim => {
                        fields.push(String::new());
                    }
                    b'\r' => {
                        // Lookahead: a CR may be followed by LF (CRLF). Either
                        // way the record ends here. We don't push back; LF
                        // alone is consumed below in any state.
                        fields.push(String::new());
                        // Peek at the next byte; consume only if it's LF.
                        if let Some(nb) = self.next_byte()? {
                            if nb != b'\n' {
                                // Not LF — push back by rewinding pos.
                                self.pos -= 1;
                            }
                        }
                        return Ok(Some(Record { fields }));
                    }
                    b'\n' => {
                        fields.push(String::new());
                        return Ok(Some(Record { fields }));
                    }
                    _ => {
                        field.push(b);
                        state = State::Unquoted;
                    }
                },
                State::Unquoted => match b {
                    c if c == self.delim => {
                        fields.push(String::from_utf8_lossy(&field).into_owned());
                        field.clear();
                        state = State::Start;
                    }
                    b'\r' => {
                        fields.push(String::from_utf8_lossy(&field).into_owned());
                        if let Some(nb) = self.next_byte()? {
                            if nb != b'\n' {
                                self.pos -= 1;
                            }
                        }
                        return Ok(Some(Record { fields }));
                    }
                    b'\n' => {
                        fields.push(String::from_utf8_lossy(&field).into_owned());
                        return Ok(Some(Record { fields }));
                    }
                    _ => field.push(b),
                },
                State::Quoted => match b {
                    b'"' => state = State::QuotedQuote,
                    _ => field.push(b),
                },
                State::QuotedQuote => match b {
                    b'"' => {
                        // Escaped quote: emit a literal `"` and stay in Quoted.
                        field.push(b'"');
                        state = State::Quoted;
                    }
                    c if c == self.delim => {
                        fields.push(String::from_utf8_lossy(&field).into_owned());
                        field.clear();
                        state = State::Start;
                    }
                    b'\r' => {
                        fields.push(String::from_utf8_lossy(&field).into_owned());
                        if let Some(nb) = self.next_byte()? {
                            if nb != b'\n' {
                                self.pos -= 1;
                            }
                        }
                        return Ok(Some(Record { fields }));
                    }
                    b'\n' => {
                        fields.push(String::from_utf8_lossy(&field).into_owned());
                        return Ok(Some(Record { fields }));
                    }
                    other => {
                        // Recover gracefully: a malformed sequence like
                        // `"foo"bar` is treated as `foobar`. Strict parsers
                        // would reject; we'd rather show *something*.
                        field.push(other);
                        state = State::Unquoted;
                    }
                },
            }
        }

        // EOF reached. If we have any state, emit a final record.
        if !got_anything {
            return Ok(None);
        }
        if state == State::Quoted {
            // Unterminated quoted field — recover by emitting what we have.
        }
        fields.push(String::from_utf8_lossy(&field).into_owned());
        Ok(Some(Record { fields }))
    }
}

/// Auto-detect the most likely delimiter from a header sample.
/// We count occurrences of each candidate in the first non-empty line and
/// pick the one with the highest count, defaulting to `,` if there's a tie
/// or if no candidate appeared.
pub fn guess_delimiter(sample: &str) -> u8 {
    let candidates = [b',', b'\t', b';', b'|'];
    let line = sample.lines().next().unwrap_or("");
    let mut best = (b',', 0usize);
    for &c in &candidates {
        let count = line.bytes().filter(|&b| b == c).count();
        if count > best.1 {
            best = (c, count);
        }
    }
    best.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: &str) -> Vec<Vec<String>> {
        let mut r = Reader::new(input.as_bytes(), b',');
        let mut out = Vec::new();
        while let Some(rec) = r.next_record().unwrap() {
            out.push(rec.fields);
        }
        out
    }

    #[test]
    fn plain_three_columns() {
        let rows = parse("a,b,c\n1,2,3\n");
        assert_eq!(rows, vec![vec!["a", "b", "c"], vec!["1", "2", "3"]]);
    }

    #[test]
    fn handles_crlf_line_endings() {
        let rows = parse("a,b\r\n1,2\r\n");
        assert_eq!(rows, vec![vec!["a", "b"], vec!["1", "2"]]);
    }

    #[test]
    fn handles_lf_only() {
        let rows = parse("a,b\n1,2\n");
        assert_eq!(rows, vec![vec!["a", "b"], vec!["1", "2"]]);
    }

    #[test]
    fn no_trailing_newline() {
        let rows = parse("a,b\n1,2");
        assert_eq!(rows, vec![vec!["a", "b"], vec!["1", "2"]]);
    }

    #[test]
    fn quoted_field_with_comma() {
        let rows = parse("a,b\n\"hello, world\",2\n");
        assert_eq!(rows[1][0], "hello, world");
    }

    #[test]
    fn quoted_field_with_newline() {
        let rows = parse("a,b\n\"line1\nline2\",ok\n");
        assert_eq!(rows[1][0], "line1\nline2");
    }

    #[test]
    fn escaped_quote_inside_quoted_field() {
        let rows = parse("a\n\"she said \"\"hi\"\"\"\n");
        assert_eq!(rows[1][0], r#"she said "hi""#);
    }

    #[test]
    fn empty_fields() {
        let rows = parse(",,\n");
        assert_eq!(rows, vec![vec!["", "", ""]]);
    }

    #[test]
    fn empty_input() {
        let rows = parse("");
        assert!(rows.is_empty());
    }

    #[test]
    fn unicode_fields_passthrough() {
        let rows = parse("name\nアリス\n佐藤\n");
        assert_eq!(rows[1][0], "アリス");
        assert_eq!(rows[2][0], "佐藤");
    }

    #[test]
    fn guess_delimiter_picks_tab() {
        assert_eq!(guess_delimiter("a\tb\tc"), b'\t');
    }

    #[test]
    fn guess_delimiter_picks_semicolon() {
        assert_eq!(guess_delimiter("a;b;c;d"), b';');
    }

    #[test]
    fn guess_delimiter_defaults_to_comma() {
        assert_eq!(guess_delimiter("singletoken"), b',');
    }

    #[test]
    fn quoted_field_immediately_followed_by_garbage() {
        // Recovery: "foo"bar should parse to fooba r-ish — we keep going
        // rather than returning an Err.
        let rows = parse("a\n\"foo\"bar\n");
        assert_eq!(rows[1][0], "foobar");
    }

    #[test]
    fn tab_delimited_with_explicit_delim() {
        let mut r = Reader::new("a\tb\tc\n1\t2\t3\n".as_bytes(), b'\t');
        let mut out = Vec::new();
        while let Some(rec) = r.next_record().unwrap() {
            out.push(rec.fields);
        }
        assert_eq!(out, vec![vec!["a", "b", "c"], vec!["1", "2", "3"]]);
    }
}
