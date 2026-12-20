//! Minimal Server-Sent Events parser: feeds raw bytes, yields `data:` payloads.

#[derive(Default)]
pub struct Parser {
    buf: Vec<u8>,
    data: Vec<String>,
}

impl Parser {
    /// Push a chunk; return the data payloads of every event it completed.
    pub fn push(&mut self, chunk: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(chunk);
        let mut out = Vec::new();
        while let Some(pos) = self.buf.iter().position(|&b| b == b'\n') {
            let mut line: Vec<u8> = self.buf.drain(..=pos).collect();
            line.pop(); // '\n'
            if line.last() == Some(&b'\r') {
                line.pop();
            }
            let line = String::from_utf8_lossy(&line);
            if line.is_empty() {
                if !self.data.is_empty() {
                    out.push(self.data.join("\n"));
                    self.data.clear();
                }
            } else if let Some(rest) = line.strip_prefix("data:") {
                self.data.push(rest.strip_prefix(' ').unwrap_or(rest).to_string());
            }
            // `event:`, `id:`, `retry:` and `:` comments are ignored; the
            // payloads we read carry their own type.
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_across_chunks_and_crlf() {
        let mut p = Parser::default();
        assert!(p.push(b"event: x\r\ndata: {\"a\"").is_empty());
        assert!(p.push(b":1}\r\n").is_empty());
        assert_eq!(p.push(b"\r\n: ping\n\ndata: [DONE]\n\n"), vec!["{\"a\":1}", "[DONE]"]);
    }

    #[test]
    fn multibyte_utf8_split() {
        let mut p = Parser::default();
        let s = "data: مرحبا\n\n".as_bytes();
        assert!(p.push(&s[..8]).is_empty());
        assert_eq!(p.push(&s[8..]), vec!["مرحبا"]);
    }
}
