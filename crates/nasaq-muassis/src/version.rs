//! Versions as tools print them, and whether one meets what a requirement asks for.
//!
//! A requirement is `stable`, `lts`, `latest`, `*` or empty (any version), `22` or `3.12` (that
//! prefix: `22.11.0` meets `22`), `>=20`, `>3`, `<=…`, `^1.2` / `~1.2` (same major / same minor),
//! or several joined by commas (`>=3.10,<3.13`).

use std::cmp::Ordering;

/// The first `1.2.3`-like run in `text` (`git version 2.47.1.windows.1` → `2.47.1`,
/// `v22.11.0` → `22.11.0`, `Python 3.12.4` → `3.12.4`).
pub fn extract(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i].is_ascii_digit() && (i == 0 || !(bytes[i - 1].is_ascii_digit() || bytes[i - 1] == b'.')) {
            let start = i;
            let mut dots = 0;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || (bytes[i] == b'.' && dots < 3)) {
                if bytes[i] == b'.' {
                    if i + 1 >= bytes.len() || !bytes[i + 1].is_ascii_digit() {
                        break;
                    }
                    dots += 1;
                }
                i += 1;
            }
            if dots >= 1 {
                return Some(text[start..i].to_string());
            }
        }
        i += 1;
    }
    None
}

/// The numeric parts of a version (`1.92.0` → `[1, 92, 0]`).
pub fn parts(v: &str) -> Vec<u64> {
    v.trim().trim_start_matches('v').split('.').map_while(|p| p.trim().parse().ok()).collect()
}

/// Compares two versions part by part (missing parts are 0).
pub fn compare(a: &str, b: &str) -> Ordering {
    let (a, b) = (parts(a), parts(b));
    for i in 0..a.len().max(b.len()) {
        match a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0)) {
            Ordering::Equal => continue,
            o => return o,
        }
    }
    Ordering::Equal
}

/// Whether `want` asks for no particular version.
pub fn any(want: &str) -> bool {
    matches!(want.trim().to_ascii_lowercase().as_str(), "" | "*" | "stable" | "lts" | "latest" | "any")
}

/// Whether version `have` meets `want`.
pub fn satisfies(have: &str, want: &str) -> bool {
    if any(want) {
        return true;
    }
    want.split(',').map(str::trim).filter(|w| !w.is_empty()).all(|w| one(have, w))
}

fn one(have: &str, want: &str) -> bool {
    let ops = [">=", "<=", ">", "<", "==", "=", "^", "~"];
    let (op, v) = ops.iter().find_map(|op| want.strip_prefix(op).map(|rest| (*op, rest.trim()))).unwrap_or(("", want));
    let c = compare(have, v);
    match op {
        ">=" => c != Ordering::Less,
        "<=" => c != Ordering::Greater,
        ">" => c == Ordering::Greater,
        "<" => c == Ordering::Less,
        "^" => parts(have).first() == parts(v).first() && c != Ordering::Less,
        "~" => parts(have).get(..2) == parts(v).get(..2) && c != Ordering::Less,
        _ => {
            let (h, w) = (parts(have), parts(v));
            !w.is_empty() && h.len() >= w.len() && h[..w.len()] == w[..]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_are_found_in_what_tools_print() {
        assert_eq!(extract("git version 2.47.1.windows.1").as_deref(), Some("2.47.1"));
        assert_eq!(extract("v22.11.0").as_deref(), Some("22.11.0"));
        assert_eq!(extract("Python 3.12.4").as_deref(), Some("3.12.4"));
        assert_eq!(extract("rustc 1.92.0 (abc 2025-12-01)").as_deref(), Some("1.92.0"));
        assert_eq!(extract("Flutter 3.27.1 • channel stable").as_deref(), Some("3.27.1"));
        assert_eq!(extract("uv 0.5.11 (c4d0caaee 2024-12-19)").as_deref(), Some("0.5.11"));
        assert_eq!(extract("Docker version 29.1.0, build abc").as_deref(), Some("29.1.0"));
        assert_eq!(extract("go version go1.23.4 windows/amd64").as_deref(), Some("1.23.4"));
        assert_eq!(extract("nothing here"), None);
    }

    #[test]
    fn requirements_are_met_by_prefix_range_or_anything() {
        assert!(satisfies("22.11.0", "22") && !satisfies("20.1.0", "22"));
        assert!(satisfies("3.12.4", "3.12") && !satisfies("3.11.9", "3.12"));
        assert!(satisfies("3.13.0", ">=3.10") && !satisfies("3.9.1", ">=3.10"));
        assert!(satisfies("3.12.0", ">=3.10,<3.13") && !satisfies("3.13.0", ">=3.10,<3.13"));
        assert!(satisfies("1.92.0", "stable") && satisfies("1.0", "lts") && satisfies("1", ""));
        assert!(satisfies("1.4.2", "^1.2") && !satisfies("2.0.0", "^1.2"));
        assert!(satisfies("1.2.9", "~1.2") && !satisfies("1.3.0", "~1.2"));
        assert!(satisfies("1.92.0", "1.92") && !satisfies("1.9.0", "1.92"));
        assert_eq!(compare("1.10.0", "1.9.9"), Ordering::Greater);
    }
}
