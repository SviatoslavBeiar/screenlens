use super::AiError;

const MAX_EVENT: usize = 256 * 1024;

#[derive(Default)]
pub struct Decoder {
    line: Vec<u8>,
    data: Vec<u8>,
    after_cr: bool,
    saw_line: bool,
}

impl Decoder {
    /// Returns true when the consumer sees an explicit terminal event.
    pub fn push(
        &mut self,
        chunk: &[u8],
        mut consume: impl FnMut(&str) -> Result<bool, AiError>,
    ) -> Result<bool, AiError> {
        for &byte in chunk {
            if std::mem::take(&mut self.after_cr) && byte == b'\n' {
                continue;
            }
            if !matches!(byte, b'\n' | b'\r') {
                if self.line.len() == MAX_EVENT {
                    return Err(AiError::MalformedStream);
                }
                self.line.push(byte);
                continue;
            }
            self.after_cr = byte == b'\r';
            let line = if std::mem::replace(&mut self.saw_line, true) {
                self.line.as_slice()
            } else {
                self.line
                    .strip_prefix(b"\xef\xbb\xbf")
                    .unwrap_or(&self.line)
            };
            if line.is_empty() && !self.data.is_empty() {
                let data = std::str::from_utf8(&self.data[..self.data.len() - 1])
                    .map_err(|_| AiError::MalformedStream)?;
                if consume(data)? {
                    return Ok(true);
                }
                self.data.clear();
            } else if line == b"data" || line.starts_with(b"data:") {
                let part = line.get(5..).unwrap_or_default();
                let part = part.strip_prefix(b" ").unwrap_or(part);
                if self.data.len() + part.len() >= MAX_EVENT {
                    return Err(AiError::MalformedStream);
                }
                self.data.extend_from_slice(part);
                self.data.push(b'\n');
            }
            self.line.clear();
        }
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn supports_utf8_crlf_split_boundaries_and_multiline_data() {
        let mut decoder = Decoder::default();
        let stream =
            "\u{feff}: comment\r\ndata: {\r\ndata: \"text\":\"żółć\"}\r\n\r\ndata: next\n\n";
        let mut events = Vec::new();
        for chunk in stream.as_bytes().chunks(1) {
            decoder
                .push(chunk, |data| {
                    events.push(data.to_owned());
                    Ok(false)
                })
                .unwrap();
        }
        assert_eq!(events, ["{\n\"text\":\"żółć\"}", "next"]);
    }

    #[test]
    fn rejects_invalid_utf8_and_bounds_lines_and_events() {
        let mut decoder = Decoder::default();
        assert_eq!(
            decoder.push(b"data: \xff\n\n", |_| Ok(false)),
            Err(AiError::MalformedStream)
        );
        assert_eq!(
            Decoder::default().push(&vec![b'a'; MAX_EVENT + 1], |_| Ok(false)),
            Err(AiError::MalformedStream)
        );
        let line = format!("data: {}\n", "a".repeat(MAX_EVENT / 2));
        let mut decoder = Decoder::default();
        decoder.push(line.as_bytes(), |_| Ok(false)).unwrap();
        assert_eq!(
            decoder.push(line.as_bytes(), |_| Ok(false)),
            Err(AiError::MalformedStream)
        );
    }
}
