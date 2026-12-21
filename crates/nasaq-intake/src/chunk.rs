//! Pages and chunks: extracted text is kept as `text.md` with `===== page N =====` markers, and
//! cut into chunks of about [`TARGET`] characters on paragraph or line boundaries for search.

use serde::{Deserialize, Serialize};

/// About how long a chunk is, in characters.
pub const TARGET: usize = 1500;
/// A chunk may grow to this before a line break is forced.
const HARD: usize = 3000;

/// The text of one page (a file without pages is page 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub page: u32,
    pub text: String,
}

/// A piece of a source for search, with where it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chunk {
    pub page: u32,
    /// First and last line, counted from 1 within the page.
    pub line_start: u32,
    pub line_end: u32,
    pub text: String,
}

/// The pages as `text.md`: each page under its `===== page N =====` marker.
pub fn to_markdown(pages: &[Page]) -> String {
    let mut out = String::new();
    for p in pages {
        out.push_str(&format!("===== page {} =====\n", p.page));
        out.push_str(p.text.trim_end_matches('\n'));
        out.push_str("\n\n");
    }
    out
}

/// Reads `text.md` back into pages. Text before the first marker is page 1.
pub fn from_markdown(text: &str) -> Vec<Page> {
    let mut pages: Vec<Page> = Vec::new();
    let mut current: Option<Page> = None;
    for line in text.split_inclusive('\n') {
        let bare = line.trim_end_matches(['\n', '\r']);
        if let Some(n) =
            bare.strip_prefix("===== page ").and_then(|r| r.strip_suffix(" =====")).and_then(|n| n.parse().ok())
        {
            if let Some(p) = current.take() {
                pages.push(p);
            }
            current = Some(Page { page: n, text: String::new() });
            continue;
        }
        current.get_or_insert_with(|| Page { page: 1, text: String::new() }).text.push_str(line);
    }
    pages.extend(current);
    for p in &mut pages {
        // `to_markdown` adds one blank line after each page.
        let trimmed = p.text.trim_end_matches('\n').len();
        p.text.truncate(trimmed);
        if !p.text.is_empty() {
            p.text.push('\n');
        }
    }
    pages
}

/// Cuts pages into chunks: lines are gathered until about [`TARGET`] characters, breaking at a
/// blank line once past two thirds of it; a single very long line is split.
pub fn chunks(pages: &[Page]) -> Vec<Chunk> {
    let mut out = Vec::new();
    for p in pages {
        let mut buf = String::new();
        let mut start = 1u32;
        let mut last = 0u32;
        let flush = |buf: &mut String, start: u32, end: u32, out: &mut Vec<Chunk>| {
            if !buf.trim().is_empty() {
                out.push(Chunk {
                    page: p.page,
                    line_start: start,
                    line_end: end.max(start),
                    text: buf.trim_end().to_string(),
                });
            }
            buf.clear();
        };
        for (i, line) in p.text.lines().enumerate() {
            let n = i as u32 + 1;
            if buf.is_empty() {
                start = n;
            }
            let len = buf.chars().count();
            let blank = line.trim().is_empty();
            if blank && len >= TARGET * 2 / 3 {
                flush(&mut buf, start, last, &mut out);
                continue;
            }
            if !buf.is_empty() && len + line.chars().count() > TARGET && len > 0 {
                flush(&mut buf, start, last, &mut out);
                start = n;
            }
            if line.chars().count() > HARD {
                // One huge line (minified JSON, a long paragraph): split it.
                let chars: Vec<char> = line.chars().collect();
                for piece in chars.chunks(TARGET) {
                    buf.extend(piece);
                    flush(&mut buf, n, n, &mut out);
                }
                last = n;
                continue;
            }
            if buf.is_empty() && blank {
                continue;
            }
            buf.push_str(line);
            buf.push('\n');
            last = n;
        }
        flush(&mut buf, start, last, &mut out);
    }
    out
}

/// Parses a pages spec (`4-6`, `3`, `1,5,9-`) into sorted page numbers within `1..=count`.
pub fn parse_pages(spec: &str, count: u32) -> Result<Vec<u32>, String> {
    let mut pages = std::collections::BTreeSet::new();
    for part in spec.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let (a, b) = match part.split_once('-') {
            Some((a, b)) => (a.trim(), b.trim()),
            None => (part, part),
        };
        let num = |s: &str, default: u32| -> Result<u32, String> {
            if s.is_empty() {
                Ok(default)
            } else {
                s.parse::<u32>().map_err(|_| format!("`{part}` isn't a page or a range like 4-6"))
            }
        };
        let (start, end) = (num(a, 1)?, num(b, count)?);
        if start == 0 || end < start {
            return Err(format!("`{part}` isn't a page range"));
        }
        pages.extend(start..=end.min(count));
    }
    if pages.is_empty() {
        return Err(format!("no page of {count} matches `{spec}`"));
    }
    Ok(pages.into_iter().collect())
}

/// `page 2` or `pages 1-3,5`, for messages.
pub fn pages_label(spec: &str) -> String {
    if spec.contains([',', '-']) { format!("pages {spec}") } else { format!("page {spec}") }
}

/// Page numbers written short: `[1,2,3,5]` → `1-3,5`.
pub fn pages_spec(pages: &[u32]) -> String {
    let mut sorted = pages.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    let mut parts = Vec::new();
    let mut i = 0;
    while i < sorted.len() {
        let start = sorted[i];
        let mut end = start;
        while i + 1 < sorted.len() && sorted[i + 1] == end + 1 {
            i += 1;
            end = sorted[i];
        }
        parts.push(if start == end { start.to_string() } else { format!("{start}-{end}") });
        i += 1;
    }
    parts.join(",")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_round_trip_through_markdown() {
        let pages = vec![
            Page { page: 1, text: "first\nline two\n".into() },
            Page { page: 2, text: String::new() },
            Page { page: 3, text: "third\n".into() },
        ];
        let md = to_markdown(&pages);
        assert!(md.starts_with("===== page 1 =====\nfirst\nline two\n\n===== page 2 =====\n"), "{md}");
        assert_eq!(from_markdown(&md), pages);
        assert_eq!(from_markdown("no markers\n"), vec![Page { page: 1, text: "no markers\n".into() }]);
    }

    #[test]
    fn chunks_break_on_paragraphs_and_keep_line_ranges() {
        let para = |w: &str| format!("{}\n", (0..12).map(|_| w.repeat(10)).collect::<Vec<_>>().join(" "));
        // Each paragraph is 251 characters; 12 of them make about 3000.
        let mut text = String::new();
        for i in 0..12 {
            text.push_str(&para(&format!("w{i}")));
            text.push('\n');
        }
        let pages = vec![Page { page: 1, text: text.clone() }, Page { page: 2, text: "short page\n".into() }];
        let cs = chunks(&pages);
        assert!(cs.len() >= 3, "{}", cs.len());
        assert!(cs.iter().all(|c| c.text.chars().count() <= TARGET + 200), "about TARGET each");
        assert_eq!(cs[0].line_start, 1);
        assert!(cs[1].line_start > cs[0].line_end, "ranges don't overlap");
        let last = cs.last().unwrap();
        assert_eq!((last.page, last.line_start, last.line_end, last.text.as_str()), (2, 1, 1, "short page"));
        let rebuilt: usize = cs.iter().filter(|c| c.page == 1).map(|c| c.text.matches("w1").count()).sum();
        assert_eq!(rebuilt, text.matches("w1").count(), "nothing is lost");
    }

    #[test]
    fn one_huge_line_is_split() {
        let line = "x".repeat(HARD * 2);
        let cs = chunks(&[Page { page: 1, text: format!("{line}\n") }]);
        assert_eq!(cs.len(), 4);
        assert!(cs.iter().all(|c| c.line_start == 1 && c.line_end == 1));
    }

    #[test]
    fn page_specs() {
        assert_eq!(parse_pages("4-6", 10).unwrap(), [4, 5, 6]);
        assert_eq!(parse_pages("1, 3,9-", 10).unwrap(), [1, 3, 9, 10]);
        assert_eq!(parse_pages("-2", 10).unwrap(), [1, 2]);
        assert_eq!(parse_pages("8-20", 10).unwrap(), [8, 9, 10], "clamped to the document");
        assert!(parse_pages("0", 10).is_err());
        assert!(parse_pages("6-4", 10).is_err());
        assert!(parse_pages("x", 10).is_err());
        assert!(parse_pages("12", 10).is_err());
        assert_eq!(pages_spec(&[5, 1, 2, 3, 9, 10]), "1-3,5,9-10");
        assert_eq!(pages_spec(&[4]), "4");
    }
}
