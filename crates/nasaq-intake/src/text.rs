//! The built-in text Qari (pipeline.md §5.5, ADR 0008): text-like files read in Rust, locally and
//! for free. It detects the encoding, the format and its structure (keys, columns, headings, code
//! symbols), and writes the one-line summary the digest is built from. Nothing here calls a model.

use std::collections::BTreeSet;
use std::sync::OnceLock;

use regex::Regex;

use crate::model::{Confidence, SourceKind, Structure};

/// Longest text file read whole (larger ones are refused as "too large to read here").
pub const MAX_TEXT_BYTES: usize = 20 * 1024 * 1024;

/// Text decoded from bytes.
#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    /// The text with `\n` line endings.
    pub text: String,
    /// `utf-8`, `utf-8-bom`, `utf-16le`, `utf-16be` or `lossy`.
    pub encoding: &'static str,
    pub confidence: Confidence,
}

/// Decodes text: UTF-8 (with or without a BOM), UTF-16 LE/BE (BOM, or a clear pattern of zero
/// bytes); otherwise UTF-8 with the bad bytes replaced, at low confidence. `None`: binary.
pub fn decode(bytes: &[u8]) -> Option<Decoded> {
    let (text, encoding, confidence) = if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        match std::str::from_utf8(rest) {
            Ok(t) => (t.to_string(), "utf-8-bom", Confidence::High),
            Err(_) => (String::from_utf8_lossy(rest).into_owned(), "lossy", Confidence::Low),
        }
    } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        (utf16(rest, false), "utf-16le", Confidence::High)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        (utf16(rest, true), "utf-16be", Confidence::High)
    } else if let Some(big_endian) = utf16_without_bom(bytes) {
        (utf16(bytes, big_endian), if big_endian { "utf-16be" } else { "utf-16le" }, Confidence::Medium)
    } else {
        if bytes.iter().take(8192).any(|b| *b == 0) {
            return None;
        }
        match std::str::from_utf8(bytes) {
            Ok(t) => (t.to_string(), "utf-8", Confidence::High),
            Err(_) => (String::from_utf8_lossy(bytes).into_owned(), "lossy", Confidence::Low),
        }
    };
    if text.chars().take(8192).filter(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t' | '\u{c}')).count() > 32 {
        return None;
    }
    Some(Decoded { text: text.replace("\r\n", "\n").replace('\r', "\n"), encoding, confidence })
}

fn utf16(bytes: &[u8], big_endian: bool) -> String {
    let (pairs, _) = bytes.as_chunks::<2>();
    let units: Vec<u16> = pairs
        .iter()
        .map(|c| if big_endian { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) })
        .collect();
    String::from_utf16_lossy(&units)
}

/// UTF-16 without a BOM: most ASCII text has a zero in every other byte. `Some(true)`: big endian.
fn utf16_without_bom(bytes: &[u8]) -> Option<bool> {
    let sample = &bytes[..bytes.len().min(2000) & !1];
    if sample.len() < 8 {
        return None;
    }
    let pairs = sample.len() / 2;
    let even = sample.iter().step_by(2).filter(|b| **b == 0).count();
    let odd = sample.iter().skip(1).step_by(2).filter(|b| **b == 0).count();
    if odd * 10 >= pairs * 7 && even * 10 <= pairs {
        Some(false)
    } else if even * 10 >= pairs * 7 && odd * 10 <= pairs {
        Some(true)
    } else {
        None
    }
}

/// The file name's extension, lowercased (`theme.JSON` → `json`; `.env.example` → `example`).
fn ext(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    match base.rsplit_once('.') {
        Some((stem, e)) if !stem.is_empty() || base.matches('.').count() > 1 => e.to_ascii_lowercase(),
        _ => String::new(),
    }
}

fn base(name: &str) -> String {
    name.rsplit(['/', '\\']).next().unwrap_or(name).to_ascii_lowercase()
}

/// An `.env` template (`.env.example`, `.env.sample`, `.env.template`, `.env.dist`): names only.
pub fn is_env_template(name: &str) -> bool {
    let b = base(name);
    b.starts_with(".env.") && ["example", "sample", "template", "dist", "defaults"].iter().any(|s| b.ends_with(s))
}

/// Why a file looks like a secret (keys, `.env`, credentials), so it is never read or copied.
pub fn looks_secret(name: &str, bytes: &[u8]) -> Option<String> {
    let b = base(name);
    if (b == ".env" || b.starts_with(".env.")) && !is_env_template(name) {
        return Some("it looks like an environment file with secrets (.env); only `.env.example` is read".into());
    }
    let policy = nasaq_policy::Policy::defaults(nasaq_policy::Mode::Ask);
    let subject = nasaq_domain::Subject::Path(b.clone());
    if let nasaq_policy::Decision::Deny(_) = policy.evaluate("fs_read", nasaq_domain::Capability::Read, &subject) {
        return Some("it matches the secret-file rules (keys, certificates, credentials)".into());
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(64 * 1024)]);
    if head.contains("-----BEGIN") && head.contains("PRIVATE KEY-----") {
        return Some("it holds a private key".into());
    }
    None
}

/// What kind of file this is, by its first bytes, then its name.
pub fn kind(name: &str, bytes: &[u8]) -> SourceKind {
    let e = ext(name);
    if bytes.starts_with(b"%PDF") || e == "pdf" {
        return SourceKind::Pdf;
    }
    if bytes.starts_with(b"PK") && matches!(e.as_str(), "docx" | "docm" | "dotx") {
        return SourceKind::Docx;
    }
    let image_magic = bytes.starts_with(&[0x89, b'P', b'N', b'G'])
        || bytes.starts_with(&[0xFF, 0xD8, 0xFF])
        || bytes.starts_with(b"GIF8")
        || (bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
        || (bytes.len() > 12 && &bytes[4..8] == b"ftyp" && matches!(&bytes[8..12], b"avif" | b"avis"));
    if image_magic || matches!(e.as_str(), "png" | "jpg" | "jpeg" | "webp" | "avif" | "gif" | "bmp" | "tif" | "tiff") {
        return SourceKind::Image;
    }
    if e == "svg" {
        return SourceKind::Image;
    }
    if matches!(e.as_str(), "doc" | "xls" | "xlsx" | "ppt" | "pptx" | "odt" | "zip" | "exe" | "dll" | "so") {
        return SourceKind::Other;
    }
    if decode(&bytes[..bytes.len().min(64 * 1024)]).is_some() { SourceKind::Text } else { SourceKind::Other }
}

/// The code language for an extension, if it is code.
pub fn code_language(e: &str) -> Option<&'static str> {
    Some(match e {
        "rs" => "rust",
        "py" | "pyi" => "python",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "tsx" | "mts" | "cts" => "typescript",
        "dart" => "dart",
        "go" => "go",
        "java" => "java",
        "cs" => "csharp",
        "kt" | "kts" => "kotlin",
        "swift" => "swift",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "cpp",
        "rb" => "ruby",
        "php" => "php",
        "sh" | "bash" | "zsh" => "shell",
        "ps1" | "psm1" => "powershell",
        "sql" => "sql",
        "css" | "scss" | "sass" | "less" => "css",
        "vue" => "vue",
        "svelte" => "svelte",
        "lua" => "lua",
        "r" => "r",
        "scala" => "scala",
        _ => return None,
    })
}

/// The format of a text file, from its name.
pub fn format(name: &str) -> String {
    if is_env_template(name) {
        return "env-example".into();
    }
    let e = ext(name);
    match e.as_str() {
        "json" | "jsonc" | "json5" => "json".into(),
        "jsonl" | "ndjson" => "jsonl".into(),
        "yaml" | "yml" => "yaml".into(),
        "toml" => "toml".into(),
        "csv" => "csv".into(),
        "tsv" | "tab" => "tsv".into(),
        "xml" | "plist" | "xsd" => "xml".into(),
        "html" | "htm" | "xhtml" => "html".into(),
        "ini" | "cfg" | "conf" | "properties" | "editorconfig" => "ini".into(),
        "md" | "markdown" | "mdx" => "markdown".into(),
        "svg" => "svg".into(),
        _ => match code_language(&e) {
            Some(l) => l.into(),
            None => "text".into(),
        },
    }
}

/// What reading a text file found.
#[derive(Debug, Clone, PartialEq)]
pub struct TextRead {
    /// The text to keep and search (for an `.env` template: names only).
    pub text: String,
    pub structure: Structure,
    pub confidence: Confidence,
    /// The digest's description: `design tokens: 12 colors, 2 fonts`.
    pub summary: String,
    /// Problems to show (`not valid JSON: …`).
    pub flags: Vec<String>,
}

/// Reads a text-like file with the built-in Qari. `Err`: it isn't text.
pub fn read(name: &str, bytes: &[u8]) -> Result<TextRead, String> {
    if bytes.len() > MAX_TEXT_BYTES {
        return Err(format!("it is larger than {} MB, too large to read as text here", MAX_TEXT_BYTES / 1024 / 1024));
    }
    let d = decode(bytes).ok_or_else(|| "it isn't text (binary content)".to_string())?;
    let fmt = format(name);
    let mut st = Structure {
        format: fmt.clone(),
        encoding: Some(d.encoding.to_string()),
        lines: Some(d.text.lines().count()),
        language: language(&d.text),
        ..Default::default()
    };
    let mut flags = Vec::new();
    let mut confidence = d.confidence;
    if d.encoding == "lossy" {
        flags.push("the encoding isn't UTF-8 or UTF-16; some characters were replaced".into());
    }
    let mut text = d.text.clone();
    let summary = match fmt.as_str() {
        "json" => match serde_json::from_str::<serde_json::Value>(&d.text) {
            Ok(v) => structured(&mut st, &v, "JSON"),
            Err(e) => {
                flags.push(format!("not valid JSON: {e}"));
                confidence = confidence.min(Confidence::Medium);
                format!("JSON text, {} lines (doesn't parse)", st.lines.unwrap_or(0))
            }
        },
        "jsonl" => {
            let rows: Vec<serde_json::Value> =
                d.text.lines().filter(|l| !l.trim().is_empty()).filter_map(|l| serde_json::from_str(l).ok()).collect();
            if let Some(obj) = rows.first().and_then(|r| r.as_object()) {
                st.keys = obj.keys().take(40).cloned().collect();
            }
            st.rows = Some(rows.len());
            format!("JSON lines: {} records{}", rows.len(), list_suffix(&st.keys))
        }
        "yaml" => match serde_yaml::from_str::<serde_json::Value>(&d.text) {
            Ok(v) => structured(&mut st, &v, "YAML"),
            Err(e) => {
                flags.push(format!("not valid YAML: {e}"));
                confidence = confidence.min(Confidence::Medium);
                format!("YAML text, {} lines (doesn't parse)", st.lines.unwrap_or(0))
            }
        },
        "toml" => match toml::from_str::<toml::Table>(&d.text) {
            Ok(t) => {
                let v = serde_json::to_value(&t).unwrap_or_default();
                structured(&mut st, &v, "TOML")
            }
            Err(e) => {
                flags.push(format!("not valid TOML: {}", e.message()));
                confidence = confidence.min(Confidence::Medium);
                format!("TOML text, {} lines (doesn't parse)", st.lines.unwrap_or(0))
            }
        },
        "csv" | "tsv" => {
            let sep = if fmt == "tsv" { '\t' } else { delimiter(&d.text) };
            let mut lines = d.text.lines().filter(|l| !l.trim().is_empty());
            st.columns = lines.next().map(|h| split_row(h, sep)).unwrap_or_default();
            st.rows = Some(lines.count());
            format!("table: {} rows × {} columns{}", st.rows.unwrap_or(0), st.columns.len(), list_suffix(&st.columns))
        }
        "markdown" => {
            st.headings = d
                .text
                .lines()
                .filter_map(|l| {
                    let t = l.trim_start();
                    let hashes = t.chars().take_while(|c| *c == '#').count();
                    (1..=6).contains(&hashes).then(|| t[hashes..].trim()).filter(|h| !h.is_empty()).map(str::to_string)
                })
                .take(40)
                .collect();
            let title = st.headings.first().map(|h| format!(" titled \"{}\"", clip(h, 60))).unwrap_or_default();
            format!(
                "Markdown document{title}: {} lines, {} heading{}",
                st.lines.unwrap_or(0),
                st.headings.len(),
                if st.headings.len() == 1 { "" } else { "s" }
            )
        }
        "html" => {
            st.headings = tag_texts(&d.text, &["title", "h1", "h2", "h3"]);
            let title = st.headings.first().map(|h| format!(" titled \"{}\"", clip(h, 60))).unwrap_or_default();
            format!("HTML page{title}: {} lines", st.lines.unwrap_or(0))
        }
        "xml" => {
            let root = regex(r"<([A-Za-z_][\w:.-]*)[\s>]")
                .captures_iter(&d.text)
                .map(|c| c[1].to_string())
                .find(|t| !t.starts_with("xml") && !t.starts_with('!'));
            format!("XML{}: {} lines", root.map(|r| format!(" <{r}>")).unwrap_or_default(), st.lines.unwrap_or(0))
        }
        "svg" => {
            let root = regex(r"(?is)<svg\b[^>]*>").find(&d.text).map(|m| m.as_str().to_string()).unwrap_or_default();
            let attr = |n: &str| {
                regex(&format!(r#"\b{n}\s*=\s*["']\s*([\d.]+)"#))
                    .captures(&root)
                    .and_then(|c| c[1].parse::<f64>().ok())
                    .map(|v| v as u32)
            };
            st.width = attr("width");
            st.height = attr("height");
            st.headings = tag_texts(&d.text, &["title", "text"]);
            let size = match (st.width, st.height) {
                (Some(w), Some(h)) => format!(" {w}×{h}"),
                _ => String::new(),
            };
            let words = if st.headings.is_empty() {
                String::new()
            } else {
                format!("; text: {}", clip(&st.headings.join(", "), 80))
            };
            if regex(r"(?i)<script\b").is_match(&d.text) {
                flags.push("the SVG contains scripts (never run)".into());
            }
            format!("SVG image{size} (vector, read as text){words}")
        }
        "ini" => {
            st.keys = d
                .text
                .lines()
                .filter_map(|l| l.trim().strip_prefix('[').and_then(|s| s.strip_suffix(']')).map(str::to_string))
                .take(40)
                .collect();
            if st.keys.is_empty() {
                st.keys = env_names(&d.text);
            }
            format!("settings file: {} sections or keys{}", st.keys.len(), list_suffix(&st.keys))
        }
        "env-example" => {
            st.keys = env_names(&d.text);
            text = st.keys.iter().map(|k| format!("{k}=")).collect::<Vec<_>>().join("\n") + "\n";
            flags.push("an .env template: only the variable names are kept, never the values".into());
            format!("environment variables: {}", clip(&st.keys.join(", "), 120))
        }
        "text" => {
            let words = d.text.split_whitespace().count();
            format!("text: {} lines, {words} words", st.lines.unwrap_or(0))
        }
        lang => {
            st.symbols = symbols(lang, &d.text);
            let shown = if st.symbols.is_empty() {
                String::new()
            } else {
                format!("; {}", clip(&st.symbols.iter().take(6).cloned().collect::<Vec<_>>().join(", "), 100))
            };
            format!("{} code: {} lines{shown}", title_case(lang), st.lines.unwrap_or(0))
        }
    };
    Ok(TextRead { text, structure: st, confidence, summary, flags })
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|_| Regex::new("$^").expect("an empty regex compiles"))
}

/// The natural language of `text`: `ar`, `en` (Latin script) or `mixed`, when it has letters enough.
pub fn language(text: &str) -> Option<String> {
    let (mut arabic, mut latin) = (0usize, 0usize);
    for c in text.chars().take(200_000) {
        if ('\u{0600}'..='\u{06FF}').contains(&c) || ('\u{0750}'..='\u{077F}').contains(&c) {
            if c.is_alphabetic() {
                arabic += 1;
            }
        } else if c.is_ascii_alphabetic() || ('\u{00C0}'..='\u{024F}').contains(&c) {
            latin += 1;
        }
    }
    let total = arabic + latin;
    if total < 20 {
        return None;
    }
    Some(if arabic * 10 >= total * 8 {
        "ar".into()
    } else if latin * 10 >= total * 8 {
        "en".into()
    } else {
        "mixed".into()
    })
}

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max { s.to_string() } else { s.chars().take(max).collect::<String>() + "…" }
}

fn title_case(s: &str) -> String {
    match s {
        "javascript" => "JavaScript".into(),
        "typescript" => "TypeScript".into(),
        "csharp" => "C#".into(),
        "cpp" => "C++".into(),
        "css" | "sql" | "php" => s.to_ascii_uppercase(),
        "powershell" => "PowerShell".into(),
        _ => {
            let mut c = s.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        }
    }
}

fn list_suffix(items: &[String]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let shown: Vec<&str> = items.iter().take(5).map(String::as_str).collect();
    let more = if items.len() > 5 { ", …" } else { "" };
    format!(" ({}{more})", shown.join(", "))
}

/// Keys and the design-token summary of a JSON, YAML or TOML value.
fn structured(st: &mut Structure, v: &serde_json::Value, what: &str) -> String {
    match v {
        serde_json::Value::Object(o) => st.keys = o.keys().take(60).cloned().collect(),
        serde_json::Value::Array(a) => st.rows = Some(a.len()),
        _ => {}
    }
    let mut colors = BTreeSet::new();
    let mut fonts = BTreeSet::new();
    let mut spacing = false;
    tokens(v, "", &mut colors, &mut fonts, &mut spacing);
    if colors.len() >= 3 {
        let mut s = format!(
            "design tokens: {} color{}, {} font{}",
            colors.len(),
            if colors.len() == 1 { "" } else { "s" },
            fonts.len(),
            if fonts.len() == 1 { "" } else { "s" }
        );
        if spacing {
            s.push_str(", spacing scale");
        }
        return s;
    }
    match v {
        serde_json::Value::Object(o) => format!("{what} object: {} keys{}", o.len(), list_suffix(&st.keys)),
        serde_json::Value::Array(a) => format!("{what} list: {} items", a.len()),
        _ => format!("{what} value"),
    }
}

fn is_color(s: &str) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        regex(
            r"(?i)^\s*(#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})|(rgb|rgba|hsl|hsla|oklch|oklab|lab|lch)\([^)]*\))\s*$",
        )
    })
    .is_match(s)
}

fn tokens(
    v: &serde_json::Value,
    key: &str,
    colors: &mut BTreeSet<String>,
    fonts: &mut BTreeSet<String>,
    spacing: &mut bool,
) {
    let k = key.to_ascii_lowercase();
    if k.contains("spacing") || k == "space" || k.contains("spaces") {
        *spacing = true;
    }
    match v {
        serde_json::Value::String(s) => {
            if is_color(s) {
                colors.insert(s.trim().to_ascii_lowercase());
            } else if k.contains("font") && !k.contains("size") && !k.contains("weight") && !k.contains("height") {
                let family = s.split(',').next().unwrap_or(s).trim().trim_matches(['"', '\'']).to_string();
                if !family.is_empty() && !family.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                    fonts.insert(family);
                }
            }
        }
        serde_json::Value::Array(a) => {
            for x in a {
                tokens(x, key, colors, fonts, spacing);
            }
        }
        serde_json::Value::Object(o) => {
            for (sub, x) in o {
                let path = if k.contains("font") { format!("{key}.{sub}") } else { sub.clone() };
                tokens(x, &path, colors, fonts, spacing);
            }
        }
        _ => {}
    }
}

/// A CSV's separator: the most common of `,` `;` `|` and tab in its first line.
fn delimiter(text: &str) -> char {
    let first = text.lines().next().unwrap_or("");
    [',', ';', '\t', '|'].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(',')
}

fn split_row(line: &str, sep: char) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '"' => quoted = !quoted,
            c if c == sep && !quoted => out.push(std::mem::take(&mut cur).trim().to_string()),
            c => cur.push(c),
        }
    }
    out.push(cur.trim().to_string());
    out.into_iter().take(60).collect()
}

/// `NAME=value` lines (`export` allowed): the names.
fn env_names(text: &str) -> Vec<String> {
    let re = regex(r"^\s*(?:export\s+)?([A-Za-z_][A-Za-z0-9_.]*)\s*[=:]");
    text.lines().filter_map(|l| re.captures(l).map(|c| c[1].to_string())).take(200).collect()
}

fn tag_texts(text: &str, tags: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for t in tags {
        let re = regex(&format!(r"(?is)<{t}\b[^>]*>(.*?)</{t}>"));
        for c in re.captures_iter(text).take(20) {
            let inner = regex(r"<[^>]+>").replace_all(&c[1], "");
            let inner = inner.split_whitespace().collect::<Vec<_>>().join(" ");
            if !inner.is_empty() {
                out.push(clip(&inner, 120));
            }
        }
    }
    out.truncate(40);
    out
}

/// Top-level symbols of code, by simple per-language patterns.
pub fn symbols(lang: &str, text: &str) -> Vec<String> {
    let patterns: &[&str] = match lang {
        "rust" => &[
            r"^(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(?:const\s+)?(fn|struct|enum|trait|mod|type|union|macro_rules!)\s+([A-Za-z_]\w*)",
            r"^(impl)(?:<[^>]*>)?\s+([A-Za-z_][\w:<>, ]*)",
        ],
        "python" => &[r"^(?:async\s+)?(def|class)\s+([A-Za-z_]\w*)"],
        "javascript" | "typescript" | "vue" | "svelte" => &[
            r"^(?:export\s+)?(?:default\s+)?(?:declare\s+)?(?:abstract\s+)?(?:async\s+)?(function\*?|class|interface|type|enum|const|let|var|namespace)\s+([A-Za-z_$][\w$]*)",
        ],
        "dart" => &[
            r"^(?:abstract\s+|sealed\s+|base\s+|final\s+)*(class|enum|mixin|extension|typedef)\s+([A-Za-z_]\w*)",
            r"^(?:Future<[^>]*>|Stream<[^>]*>|void|int|double|bool|String|dynamic|[A-Z]\w*(?:<[^>]*>)?)\s+([a-z_]\w*)\s*\(",
        ],
        "go" => &[r"^(func)\s+(?:\([^)]*\)\s*)?([A-Za-z_]\w*)", r"^(type)\s+([A-Za-z_]\w*)"],
        "java" | "csharp" | "kotlin" | "scala" | "swift" => &[
            r"^\s*(?:(?:public|private|protected|internal|static|abstract|sealed|final|partial|open|data|export)\s+)*(class|interface|enum|record|struct|object|protocol|fun|func|namespace)\s+([A-Za-z_]\w*)",
        ],
        "c" | "cpp" => &[r"^(?:static\s+|inline\s+)*(struct|class|enum|union|namespace)\s+([A-Za-z_]\w*)"],
        "ruby" => &[r"^\s*(def|class|module)\s+([A-Za-z_][\w.?!]*)"],
        "php" => &[r"^\s*(?:abstract\s+|final\s+)?(function|class|interface|trait)\s+([A-Za-z_]\w*)"],
        "shell" => &[r"^(?:(function)\s+)?([A-Za-z_][\w-]*)\s*\(\)"],
        "powershell" => &[r"(?i)^(function|filter|class)\s+([A-Za-z_][\w-]*)"],
        _ => &[],
    };
    let res: Vec<Regex> = patterns.iter().map(|p| regex(p)).collect();
    let mut out = Vec::new();
    for line in text.lines() {
        for re in &res {
            if let Some(c) = re.captures(line) {
                let (kind, name) = match (c.get(1), c.get(2)) {
                    (Some(k), Some(n)) => (k.as_str().to_string(), n.as_str().trim().to_string()),
                    (Some(n), None) => (String::new(), n.as_str().to_string()),
                    (None, Some(n)) => ("fn".to_string(), n.as_str().trim().to_string()),
                    _ => continue,
                };
                // Dart's function pattern captures the name in group 1 only.
                let kind = if lang == "dart" && c.get(2).is_none() { "fn".to_string() } else { kind };
                let s = if kind.is_empty() { name } else { format!("{kind} {name}") };
                if !out.contains(&s) {
                    out.push(s);
                }
                break;
            }
        }
        if out.len() >= 40 {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings_are_detected() {
        let d = decode("héllo\r\nworld".as_bytes()).unwrap();
        assert_eq!((d.text.as_str(), d.encoding, d.confidence), ("héllo\nworld", "utf-8", Confidence::High));
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend_from_slice("مرحبا".as_bytes());
        assert_eq!(decode(&bom).unwrap().encoding, "utf-8-bom");
        assert_eq!(decode(&bom).unwrap().text, "مرحبا");

        let le: Vec<u8> =
            [0xFF, 0xFE].into_iter().chain("hi there".encode_utf16().flat_map(|u| u.to_le_bytes())).collect();
        let d = decode(&le).unwrap();
        assert_eq!((d.text.as_str(), d.encoding), ("hi there", "utf-16le"));
        let be: Vec<u8> =
            [0xFE, 0xFF].into_iter().chain("hi there".encode_utf16().flat_map(|u| u.to_be_bytes())).collect();
        assert_eq!(decode(&be).unwrap().encoding, "utf-16be");
        let bare: Vec<u8> = "plain ascii text here".encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let d = decode(&bare).unwrap();
        assert_eq!(
            (d.text.as_str(), d.encoding, d.confidence),
            ("plain ascii text here", "utf-16le", Confidence::Medium)
        );

        let latin1 = b"caf\xe9 cr\xe8me";
        let d = decode(latin1).unwrap();
        assert_eq!((d.encoding, d.confidence), ("lossy", Confidence::Low));
        assert!(decode(&[0x00, 0x01, 0x02, 0xFF, 0x00, 0x13, 0x00, 0x00, 0x7F, 0x00, 0x00]).is_none(), "binary");
    }

    #[test]
    fn kinds_come_from_bytes_then_names() {
        assert_eq!(kind("x.bin", b"%PDF-1.7"), SourceKind::Pdf);
        assert_eq!(kind("shot.png", &[0x89, b'P', b'N', b'G', 0x0D]), SourceKind::Image);
        assert_eq!(kind("logo.svg", b"<svg></svg>"), SourceKind::Image);
        assert_eq!(kind("spec.docx", b"PK\x03\x04"), SourceKind::Docx);
        assert_eq!(kind("notes", b"just text"), SourceKind::Text);
        assert_eq!(kind("blob", &[0, 159, 146, 150, 0, 0]), SourceKind::Other);
        assert_eq!(kind("deck.pptx", b"PK\x03\x04"), SourceKind::Other);
    }

    #[test]
    fn secrets_are_recognised_and_env_templates_are_not() {
        assert!(looks_secret(".env", b"KEY=1").is_some());
        assert!(looks_secret("config/.env.production", b"").is_some());
        assert!(looks_secret(".env.development", b"").is_some());
        assert!(looks_secret("server.pem", b"").is_some());
        assert!(looks_secret("id_rsa", b"").is_some());
        assert!(looks_secret("notes.txt", b"-----BEGIN OPENSSH PRIVATE KEY-----\nabc").is_some());
        assert!(looks_secret(".env.example", b"API_KEY=changeme").is_none());
        assert!(looks_secret("theme.json", b"{}").is_none());
    }

    #[test]
    fn json_design_tokens_and_keys() {
        let theme = r##"{"colors":{"bg":"#0b0f14","surface":"#141a22","primary":"#3ec9a7","text":"rgb(240, 240, 240)"},
            "fontFamily":{"sans":"IBM Plex Sans Arabic, sans-serif","mono":"IBM Plex Mono"},"fontSize":{"sm":"12px"},
            "spacing":{"1":"4px","2":"8px"}}"##;
        let r = read("theme.json", theme.as_bytes()).unwrap();
        assert_eq!(r.summary, "design tokens: 4 colors, 2 fonts, spacing scale");
        assert_eq!(r.structure.keys, ["colors", "fontFamily", "fontSize", "spacing"]);
        assert_eq!(r.structure.format, "json");
        let r = read("package.json", br#"{"name":"app","version":"1.0.0","scripts":{}}"#).unwrap();
        assert!(r.summary.starts_with("JSON object: 3 keys ("), "{}", r.summary);
        let mut keys = r.structure.keys.clone();
        keys.sort();
        assert_eq!(keys, ["name", "scripts", "version"]);
        let bad = read("broken.json", b"{\"a\": ").unwrap();
        assert!(bad.flags[0].starts_with("not valid JSON"), "{:?}", bad.flags);
        assert_eq!(bad.confidence, Confidence::Medium);
    }

    #[test]
    fn yaml_toml_csv_and_markdown_structure() {
        let y = read("ci.yml", b"name: ci\non:\n  push: {}\njobs:\n  test: {}\n").unwrap();
        let mut keys = y.structure.keys.clone();
        keys.sort();
        assert_eq!(keys, ["jobs", "name", "on"]);
        let t = read("Cargo.toml", b"[package]\nname = \"x\"\n[dependencies]\nserde = \"1\"\n").unwrap();
        assert_eq!(t.structure.keys, ["dependencies", "package"]);
        let c = read("users.csv", b"id,name,\"email, work\"\n1,a,a@x\n2,b,b@x\n\n").unwrap();
        assert_eq!(c.structure.columns, ["id", "name", "email, work"]);
        assert_eq!(c.structure.rows, Some(2));
        assert_eq!(c.summary, "table: 2 rows × 3 columns (id, name, email, work)");
        let semi = read("x.csv", b"a;b;c\n1;2;3\n").unwrap();
        assert_eq!(semi.structure.columns.len(), 3);
        let tsv = read("x.tsv", b"a\tb\n1\t2\n").unwrap();
        assert_eq!(tsv.structure.columns, ["a", "b"]);
        let m = read("spec.md", "# Spend caps\n\nText.\n\n## Warnings\n- at 80%\n".as_bytes()).unwrap();
        assert_eq!(m.structure.headings, ["Spend caps", "Warnings"]);
        assert!(m.summary.starts_with("Markdown document titled \"Spend caps\""), "{}", m.summary);
    }

    #[test]
    fn code_language_and_symbols() {
        let rs = "use x;\npub fn main() {}\nstruct Cap { a: u8 }\nimpl Cap {\n    fn inner() {}\n}\npub(crate) async fn go() {}\n";
        let r = read("src/main.rs", rs.as_bytes()).unwrap();
        assert_eq!(r.structure.format, "rust");
        assert_eq!(r.structure.symbols, ["fn main", "struct Cap", "impl Cap", "fn go"], "top level only");
        assert!(r.summary.starts_with("Rust code: 7 lines; fn main"), "{}", r.summary);
        let py = "import os\nclass App:\n    def method(self): pass\ndef run():\n    pass\nasync def serve(): ...\n";
        assert_eq!(symbols("python", py), ["class App", "def run", "def serve"]);
        let ts = "export default class Store {}\nexport const api = 1;\ninterface Props {}\nexport async function load() {}\n";
        assert_eq!(symbols("typescript", ts), ["class Store", "const api", "interface Props", "function load"]);
        let dart =
            "class Home extends StatelessWidget {}\nvoid main() {}\nFuture<void> boot() async {}\nenum Tone { a }\n";
        assert_eq!(symbols("dart", dart), ["class Home", "fn main", "fn boot", "enum Tone"]);
        let go = "package x\nfunc (s *S) Run() {}\nfunc main() {}\ntype S struct{}\n";
        assert_eq!(symbols("go", go), ["func Run", "func main", "type S"]);
        let java = "package a;\npublic final class Main {\n  public static void main() {}\n}\ninterface Port {}\n";
        assert_eq!(symbols("java", java), ["class Main", "interface Port"]);
        let cs = "namespace Shop {\n    public sealed class Cart {}\n    internal record Item(int Id);\n}\n";
        assert_eq!(symbols("csharp", cs), ["namespace Shop", "class Cart", "record Item"]);
    }

    #[test]
    fn env_templates_keep_names_only() {
        let r = read(".env.example", b"API_KEY=sk-live-1234\nexport DB_URL=postgres://u:p@h/db\n# comment\n").unwrap();
        assert_eq!(r.structure.keys, ["API_KEY", "DB_URL"]);
        assert_eq!(r.text, "API_KEY=\nDB_URL=\n");
        assert!(!r.summary.contains("sk-live"));
        assert_eq!(r.summary, "environment variables: API_KEY, DB_URL");
    }

    #[test]
    fn svg_html_and_language() {
        let svg = r#"<svg width="64" height="32" viewBox="0 0 64 32"><title>Logo</title><text>NASAQ</text></svg>"#;
        let r = read("logo.svg", svg.as_bytes()).unwrap();
        assert_eq!((r.structure.width, r.structure.height), (Some(64), Some(32)));
        assert_eq!(r.summary, "SVG image 64×32 (vector, read as text); text: Logo, NASAQ");
        let h = read("index.html", b"<html><head><title>Shop</title></head><body><h1>Cart</h1></body></html>").unwrap();
        assert_eq!(h.structure.headings, ["Shop", "Cart"]);
        assert_eq!(language("هذا نص عربي طويل بما يكفي لمعرفة اللغة المستخدمة").as_deref(), Some("ar"));
        assert_eq!(language("This is a plain English sentence for the check.").as_deref(), Some("en"));
        assert_eq!(language("short"), None);
        assert_eq!(
            language("هذا نص عربي طويل بما يكفي with a long English part mixed in as well").as_deref(),
            Some("mixed")
        );
    }
}
