//! A minimal incremental Server-Sent Events decoder.
//!
//! Only the `data` field matters for model APIs: each event's data lines are
//! joined with `\n` and returned when a blank line ends the event. Comments
//! and other fields are ignored. Line endings may be `\n`, `\r\n` or `\r`,
//! split anywhere across chunks.

use crate::{Error, Result};

/// Default cap on one event's size: 16 MiB.
pub(crate) const DEFAULT_MAX_EVENT_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug)]
pub(crate) struct SseDecoder {
    line: Vec<u8>,
    data: String,
    has_data: bool,
    last_was_cr: bool,
    max_event_bytes: usize,
}

impl SseDecoder {
    pub(crate) fn new(max_event_bytes: usize) -> Self {
        SseDecoder {
            line: Vec::new(),
            data: String::new(),
            has_data: false,
            last_was_cr: false,
            max_event_bytes,
        }
    }

    /// Consumes a chunk and returns the data of every event it completes.
    pub(crate) fn push(&mut self, chunk: &[u8]) -> Result<Vec<String>> {
        let mut events = Vec::new();
        for &b in chunk {
            match b {
                b'\n' if self.last_was_cr => {
                    // Second half of a CRLF already handled at the CR.
                    self.last_was_cr = false;
                }
                b'\r' | b'\n' => {
                    self.last_was_cr = b == b'\r';
                    if let Some(event) = self.end_line()? {
                        events.push(event);
                    }
                }
                _ => {
                    self.last_was_cr = false;
                    self.line.push(b);
                    if self.line.len() + self.data.len() > self.max_event_bytes {
                        return Err(Error::InvalidResponse(format!(
                            "server-sent event exceeds {} bytes",
                            self.max_event_bytes
                        )));
                    }
                }
            }
        }
        Ok(events)
    }

    /// Ends the stream, returning the data of an unterminated final event.
    pub(crate) fn finish(mut self) -> Result<Option<String>> {
        if !self.line.is_empty() {
            self.process_line()?;
        }
        Ok(self.has_data.then_some(self.data))
    }

    fn end_line(&mut self) -> Result<Option<String>> {
        if self.line.is_empty() {
            if self.has_data {
                self.has_data = false;
                return Ok(Some(std::mem::take(&mut self.data)));
            }
            return Ok(None);
        }
        self.process_line()?;
        Ok(None)
    }

    fn process_line(&mut self) -> Result<()> {
        let line = std::mem::take(&mut self.line);
        let line = std::str::from_utf8(&line)
            .map_err(|e| Error::InvalidResponse(format!("server-sent event is not UTF-8: {e}")))?;
        if line.starts_with(':') {
            return Ok(());
        }
        let (field, value) = match line.split_once(':') {
            Some((f, v)) => (f, v.strip_prefix(' ').unwrap_or(v)),
            None => (line, ""),
        };
        if field == "data" {
            if self.has_data {
                self.data.push('\n');
            }
            self.data.push_str(value);
            self.has_data = true;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn decode_all(chunks: &[&[u8]]) -> Vec<String> {
        let mut d = SseDecoder::new(DEFAULT_MAX_EVENT_BYTES);
        let mut out = Vec::new();
        for c in chunks {
            out.extend(d.push(c).unwrap());
        }
        out.extend(d.finish().unwrap());
        out
    }

    #[test]
    fn basic_events() {
        let out = decode_all(&[b"data: {\"a\":1}\n\ndata: two\n\n"]);
        assert_eq!(out, ["{\"a\":1}", "two"]);
    }

    #[test]
    fn multi_line_data_comments_and_other_fields() {
        let out = decode_all(&[b": keep-alive\nevent: x\nid: 7\ndata: a\ndata:b\nretry: 5\n\n"]);
        assert_eq!(out, ["a\nb"]);
    }

    #[test]
    fn crlf_and_cr_line_endings() {
        assert_eq!(
            decode_all(&[b"data: a\r\n\r\ndata: b\r\rdata: c\n\n"]),
            ["a", "b", "c"]
        );
    }

    #[test]
    fn crlf_split_across_chunks() {
        assert_eq!(decode_all(&[b"data: a\r", b"\n\r", b"\n"]), ["a"]);
    }

    #[test]
    fn unterminated_final_event_is_returned() {
        assert_eq!(decode_all(&[b"data: last"]), ["last"]);
        assert_eq!(decode_all(&[b"data: last\n"]), ["last"]);
    }

    #[test]
    fn blank_lines_without_data_produce_nothing() {
        assert!(decode_all(&[b"\n\n: comment\n\n"]).is_empty());
    }

    #[test]
    fn empty_data_field_is_an_event() {
        assert_eq!(decode_all(&[b"data\n\n"]), [""]);
    }

    #[test]
    fn utf8_split_across_chunks() {
        let s = "data: héllo 🌍\n\n".as_bytes();
        let (a, b) = s.split_at(9);
        assert_eq!(decode_all(&[a, b]), ["héllo 🌍"]);
    }

    #[test]
    fn invalid_utf8_is_an_error() {
        let mut d = SseDecoder::new(1024);
        assert!(d.push(b"data: \xff\n").is_err());
    }

    #[test]
    fn oversized_event_is_an_error() {
        let mut d = SseDecoder::new(16);
        assert!(d.push(b"data: 0123456789\n").is_ok());
        assert!(d.push(b"data: 0123456789\n").is_err());
    }

    proptest! {
        #[test]
        fn chunking_does_not_change_events(
            payloads in prop::collection::vec("[a-z{}\":, ]{0,20}", 0..6),
            crlf in any::<bool>(),
            cuts in prop::collection::vec(any::<prop::sample::Index>(), 0..10),
        ) {
            let nl = if crlf { "\r\n" } else { "\n" };
            let mut text = String::new();
            for p in &payloads {
                text.push_str(&format!("data: {p}{nl}{nl}"));
            }
            let bytes = text.as_bytes();
            let mut points: Vec<usize> = cuts.iter().map(|i| i.index(bytes.len() + 1)).collect();
            points.sort_unstable();
            let mut chunks = Vec::new();
            let mut start = 0;
            for p in points {
                chunks.push(&bytes[start..p]);
                start = p;
            }
            chunks.push(&bytes[start..]);
            prop_assert_eq!(decode_all(&chunks), payloads);
        }
    }
}
