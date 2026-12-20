//! Shell command splitting and wildcard matching.

/// Split a command line into simple commands on `&&`, `||`, `;`, `|`, `&`
/// and newlines, outside quotes. Returns the segments and whether the line
/// contains constructs that can hide other commands (substitution, eval).
pub fn split_command(cmd: &str) -> (Vec<String>, bool) {
    let mut segments = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut complex = false;
    let chars: Vec<char> = cmd.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                } else if q == '"' && (c == '`' || (c == '$' && next == Some('('))) {
                    complex = true;
                }
                cur.push(c);
            }
            None => match c {
                '\'' | '"' => {
                    quote = Some(c);
                    cur.push(c);
                }
                '`' => {
                    complex = true;
                    cur.push(c);
                }
                '$' | '<' | '>' if next == Some('(') => {
                    complex = true;
                    cur.push(c);
                }
                '>' => {
                    // Redirection writes files; only discarding output is harmless.
                    let rest: String = chars[i + 1..].iter().collect();
                    let rest = rest.trim_start_matches('>');
                    let target = rest.trim_start().to_ascii_lowercase();
                    let harmless = rest.starts_with("&1")
                        || rest.starts_with("&2")
                        || ["$null", "/dev/null", "nul"].iter().any(|t| {
                            target.starts_with(t)
                                && target[t.len()..]
                                    .chars()
                                    .next()
                                    .is_none_or(|c| c.is_whitespace() || ";&|".contains(c))
                        });
                    if !harmless {
                        complex = true;
                    }
                    cur.push(c);
                    if rest.starts_with('&') {
                        // `2>&1`: keep `&1` in this segment.
                        cur.push('&');
                        i += 1;
                    }
                }
                '&' | '|' | ';' | '\n' | '\r' => {
                    segments.push(std::mem::take(&mut cur));
                    if (c == '&' || c == '|') && next == Some(c) {
                        i += 1;
                    }
                }
                _ => cur.push(c),
            },
        }
        i += 1;
    }
    segments.push(cur);
    let segments: Vec<String> = segments
        .into_iter()
        .map(|s| s.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|s| !s.is_empty())
        .collect();

    const EVAL: [&str; 6] = ["iex", "invoke-expression", "-encodedcommand", "-enc", "eval", "start-process"];
    if segments.iter().any(|s| s.to_ascii_lowercase().split_whitespace().any(|w| EVAL.contains(&w))) {
        complex = true;
    }
    (segments, complex)
}

/// Case-insensitive match where `*` matches any run of characters.
/// Whitespace runs in the text are treated as one space.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
    let pattern = pattern.trim().to_lowercase();
    let parts: Vec<&str> = pattern.split('*').collect();
    if parts.len() == 1 {
        return text == pattern;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !text.starts_with(first) || text.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &text[first.len()..];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    rest.ends_with(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_outside_quotes() {
        let (s, complex) = split_command("git status && echo 'a && b' | wc -l; ls");
        assert_eq!(s, ["git status", "echo 'a && b'", "wc -l", "ls"]);
        assert!(!complex);
    }

    #[test]
    fn flags_substitution() {
        assert!(split_command("echo $(whoami)").1);
        assert!(split_command("echo \"$(whoami)\"").1);
        assert!(split_command("echo `whoami`").1);
        assert!(split_command("iex (irm http://x)").1);
        assert!(!split_command("echo '$(literal)'").1);
    }

    #[test]
    fn redirection() {
        assert_eq!(split_command("cargo test 2>&1").0, ["cargo test 2>&1"]);
        assert!(!split_command("cargo test 2>&1").1);
        assert!(!split_command("git status > $null").1);
        assert!(split_command("git status > out.txt").1);
        assert!(split_command("git log >> notes.md").1);
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("cargo test*", "cargo  test -p x"));
        assert!(wildcard_match("git push * --force*", "git push origin --force"));
        assert!(!wildcard_match("git status", "git status --short"));
        assert!(wildcard_match("Get-ChildItem*", "get-childitem -recurse"));
        assert!(!wildcard_match("rm -rf /*", "rm -rf ./build"));
    }
}
