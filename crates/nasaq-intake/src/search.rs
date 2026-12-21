//! Keyword search over source chunks (pipeline.md §5.5, "keyword search when no `embed` model"):
//! BM25 scoring, case-insensitive, with Arabic normalised so `الإعدادات` finds `الاعدادات`.

use std::collections::HashMap;

use crate::chunk::Chunk;

/// Lowercases and normalises Arabic: tashkeel and tatweel removed, alef forms (أ إ آ ٱ) made ا,
/// ta marbuta (ة) made ه, alef maqsura (ى) made ي.
pub fn normalize(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{0640}' | '\u{06D6}'..='\u{06ED}' => {}
            'أ' | 'إ' | 'آ' | 'ٱ' => out.push('ا'),
            'ة' => out.push('ه'),
            'ى' => out.push('ي'),
            c => out.extend(c.to_lowercase()),
        }
    }
    out
}

/// The search terms of a text: normalised words of letters and digits.
pub fn terms(text: &str) -> Vec<String> {
    normalize(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && (w.chars().count() > 1 || w.chars().all(|c| c.is_ascii_digit())))
        .map(str::to_string)
        .collect()
}

/// One search result.
#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub source: String,
    pub page: u32,
    pub score: f64,
    pub snippet: String,
}

/// Ranks `chunks` (each tagged with its source id) against `query` with BM25 (k1 1.2, b 0.75) and
/// returns the best `limit`, each with a snippet around the first match.
pub fn rank(chunks: &[(String, Chunk)], query: &str, limit: usize) -> Vec<Hit> {
    let q: Vec<String> = {
        let mut t = terms(query);
        t.sort();
        t.dedup();
        t
    };
    if q.is_empty() || chunks.is_empty() {
        return Vec::new();
    }
    let docs: Vec<Vec<String>> = chunks.iter().map(|(_, c)| terms(&c.text)).collect();
    let n = docs.len() as f64;
    let avg = docs.iter().map(Vec::len).sum::<usize>() as f64 / n;
    let mut df: HashMap<&str, usize> = HashMap::new();
    for d in &docs {
        let mut seen: Vec<&str> = d.iter().map(String::as_str).filter(|t| q.iter().any(|x| x == t)).collect();
        seen.sort_unstable();
        seen.dedup();
        for t in seen {
            *df.entry(t).or_default() += 1;
        }
    }
    let (k1, b) = (1.2, 0.75);
    let mut hits: Vec<Hit> = Vec::new();
    for ((source, chunk), d) in chunks.iter().zip(&docs) {
        let len = d.len() as f64;
        let mut score = 0.0;
        for t in &q {
            let tf = d.iter().filter(|x| *x == t).count() as f64;
            if tf == 0.0 {
                continue;
            }
            let dfi = *df.get(t.as_str()).unwrap_or(&0) as f64;
            let idf = ((n - dfi + 0.5) / (dfi + 0.5) + 1.0).ln();
            score += idf * tf * (k1 + 1.0) / (tf + k1 * (1.0 - b + b * len / avg.max(1.0)));
        }
        if score > 0.0 {
            hits.push(Hit {
                source: source.clone(),
                page: chunk.page,
                score: (score * 1000.0).round() / 1000.0,
                snippet: snippet(&chunk.text, &q),
            });
        }
    }
    hits.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));
    hits.truncate(limit.max(1));
    hits
}

/// About 240 characters around the first query term in `text`, on one line.
fn snippet(text: &str, q: &[String]) -> String {
    let chars: Vec<char> = text.chars().collect();
    let norm: Vec<String> = chars.iter().map(|c| normalize(&c.to_string())).collect();
    // Normalised text with a map back to char positions (removed marks map to nothing).
    let mut flat = String::new();
    let mut at: Vec<usize> = Vec::new();
    for (i, n) in norm.iter().enumerate() {
        for ch in n.chars() {
            flat.push(ch);
            at.push(i);
        }
    }
    let flat_chars: Vec<char> = flat.chars().collect();
    let pos = q
        .iter()
        .filter_map(|t| {
            let tc: Vec<char> = t.chars().collect();
            flat_chars.windows(tc.len().max(1)).position(|w| w == tc.as_slice())
        })
        .min()
        .and_then(|p| at.get(p).copied())
        .unwrap_or(0);
    let start = pos.saturating_sub(80);
    let end = (start + 240).min(chars.len());
    let mut s: String = chars[start..end].iter().collect();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        s.insert(0, '…');
    }
    if end < chars.len() {
        s.push('…');
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(page: u32, text: &str) -> Chunk {
        Chunk { page, line_start: 1, line_end: 1, text: text.into() }
    }

    #[test]
    fn arabic_is_normalised() {
        assert_eq!(normalize("الإعدادات"), "الاعدادات");
        assert_eq!(normalize("مُحَمَّد"), "محمد");
        assert_eq!(normalize("مدرسة"), "مدرسه");
        assert_eq!(normalize("على"), "علي");
        assert_eq!(normalize("Payment TERMS"), "payment terms");
        assert_eq!(terms("Spend-caps, per API key!"), ["spend", "caps", "per", "api", "key"]);
    }

    #[test]
    fn ranks_the_most_relevant_chunk_first() {
        let chunks = vec![
            ("SRC1".to_string(), chunk(1, "The login page has a logo and a footer.")),
            ("SRC1".to_string(), chunk(2, "Payment terms: invoices are due in 30 days. Late payment adds a fee.")),
            ("SRC2".to_string(), chunk(1, "Colors and fonts for the theme.")),
            ("SRC2".to_string(), chunk(3, "A payment button.")),
        ];
        let hits = rank(&chunks, "payment terms", 10);
        assert_eq!(hits.len(), 2);
        assert_eq!((hits[0].source.as_str(), hits[0].page), ("SRC1", 2));
        assert!(hits[0].score > hits[1].score);
        assert!(hits[0].snippet.contains("Payment terms"), "{}", hits[0].snippet);
        assert!(rank(&chunks, "nothing matches", 10).is_empty());
        assert_eq!(rank(&chunks, "payment", 1).len(), 1, "limit");
    }

    #[test]
    fn arabic_queries_find_text_with_other_spellings() {
        let chunks = vec![
            ("SRC1".to_string(), chunk(1, "صفحة الإعدادات تعرض حدود الإنفاق لكل مفتاح")),
            ("SRC1".to_string(), chunk(2, "تسجيل الدخول")),
        ];
        let hits = rank(&chunks, "الاعدادات", 5);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].page, 1);
        assert!(hits[0].snippet.contains("الإعدادات"), "the snippet shows the original text: {}", hits[0].snippet);
        assert_eq!(rank(&chunks, "صفحه", 5).len(), 1, "ta marbuta");
    }

    #[test]
    fn snippets_are_cut_around_the_match() {
        let long = format!("{} needle {}", "a ".repeat(200), "b ".repeat(200));
        let hits = rank(&[("SRC1".to_string(), chunk(1, &long))], "needle", 1);
        let s = &hits[0].snippet;
        assert!(s.starts_with('…') && s.ends_with('…') && s.contains("needle"), "{s}");
        assert!(s.chars().count() <= 245);
    }
}
