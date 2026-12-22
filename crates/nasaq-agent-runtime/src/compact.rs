//! Context compression for long sessions (execution.md §8, ADR 0027): before a request would pass
//! [`Compaction::at_tokens`], old tool output is cut down by code, oldest first, until the
//! conversation is near [`Compaction::to_tokens`]. Deterministic, no model call.
//!
//! What stays whole: the system prompt and the first message (the task or the brick's context
//! pack, the stable prefix provider caches read), and the newest [`Compaction::keep_steps`] steps.
//! A part cut once is never changed again, and compressing down well below the trigger means it
//! happens rarely, so the prefix a provider has cached stays the same between compressions.

use nasaq_domain::{Message, Part, Role, Value};

/// When and how far to compress a conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Compaction {
    /// Compress before a request that would carry this many tokens.
    pub at_tokens: u64,
    /// Down to about this many.
    pub to_tokens: u64,
    /// The newest steps (a model reply and its tool results) always kept whole.
    pub keep_steps: usize,
}

impl Compaction {
    /// Compress at `at_tokens` down to half of it, keeping the newest four steps.
    pub fn at(at_tokens: u64) -> Self {
        Self { at_tokens, to_tokens: at_tokens / 2, keep_steps: 4 }
    }
}

/// What one compression did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Compacted {
    pub before_tokens: u64,
    pub after_tokens: u64,
    /// Parts cut (tool results, call arguments, long texts, pictures).
    pub parts: u32,
    /// Characters dropped.
    pub chars: u64,
}

/// What a cut part says in place of what was dropped; also how a cut part is recognised.
const MARK: &str = "[NASAQ dropped ";
/// Characters of a tool result kept at its start.
const KEEP_RESULT: usize = 300;
/// Results, arguments and texts at most this long are left as they are.
const SMALL: usize = 600;
/// An estimate for one picture.
const IMAGE_TOKENS: u64 = 1_500;

/// Tokens a request with `system_chars` of system prompt and `messages` would carry, estimated at
/// four characters a token (the same for every provider, so tests and runs agree).
pub fn estimate(system_chars: usize, messages: &[Message]) -> u64 {
    let mut chars = system_chars as u64;
    let mut images = 0u64;
    for m in messages {
        for p in &m.parts {
            match p {
                Part::Text { text } => chars += text.chars().count() as u64,
                Part::ToolResult { content, .. } => chars += content.chars().count() as u64 + 20,
                Part::ToolCall { name, arguments, .. } => chars += (name.len() + arguments.to_string().len()) as u64,
                Part::Image { .. } => images += 1,
            }
        }
    }
    chars / 4 + images * IMAGE_TOKENS
}

fn head(text: &str, n: usize) -> String {
    text.chars().take(n).collect()
}

/// Cuts one part; the characters it dropped (0: nothing to cut).
fn cut_part(part: &mut Part) -> u64 {
    match part {
        Part::ToolResult { content, .. } if content.chars().count() > SMALL && !content.contains(MARK) => {
            let n = content.chars().count();
            *content = format!(
                "{}\n{MARK}{} characters of this earlier output to stay within the context limit; run the tool again if you need them.]",
                head(content, KEEP_RESULT),
                n - KEEP_RESULT
            );
            (n - KEEP_RESULT) as u64
        }
        Part::ToolCall { arguments: Value::Object(map), .. } => {
            let mut dropped = 0u64;
            for v in map.values_mut() {
                if let Value::String(s) = v
                    && s.chars().count() > SMALL
                    && !s.starts_with(MARK)
                {
                    let n = s.chars().count();
                    *s = format!("{MARK}{n} characters of this earlier call's argument; the call ran as sent.]");
                    dropped += n as u64;
                }
            }
            dropped
        }
        Part::Text { text } if text.chars().count() > 4 * SMALL && !text.contains(MARK) => {
            let n = text.chars().count();
            *text = format!("{}\n{MARK}{} characters of this earlier text.]", head(text, 2 * SMALL), n - 2 * SMALL);
            (n - 2 * SMALL) as u64
        }
        Part::Image { .. } => {
            *part = Part::Text { text: format!("{MARK}an earlier picture.]") };
            IMAGE_TOKENS * 4
        }
        _ => 0,
    }
}

/// Compresses `messages` (the conversation without the system prompt) if a request would pass
/// `c.at_tokens`, or `reported` (the input tokens the provider counted for the last request) did.
pub fn compact(messages: &mut [Message], system_chars: usize, reported: u64, c: &Compaction) -> Option<Compacted> {
    let before = estimate(system_chars, messages);
    if before.max(reported) < c.at_tokens {
        return None;
    }
    // The newest steps stay whole: each is a model reply and the user turn with its results.
    let keep_from = messages.len().saturating_sub(c.keep_steps * 2);
    let mut done = Compacted { before_tokens: before, ..Compacted::default() };
    let mut now = before;
    for i in 1..keep_from {
        if now <= c.to_tokens {
            break;
        }
        let m = &mut messages[i];
        if m.role == Role::System {
            continue;
        }
        for p in &mut m.parts {
            let d = cut_part(p);
            if d > 0 {
                done.parts += 1;
                done.chars += d;
            }
        }
        now = estimate(system_chars, messages);
    }
    done.after_tokens = now;
    (done.parts > 0).then_some(done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn step(i: usize, out: usize) -> [Message; 2] {
        [
            Message {
                role: Role::Assistant,
                parts: vec![Part::ToolCall {
                    id: format!("c{i}"),
                    name: "fs_write".into(),
                    arguments: json!({ "path": "a.rs", "content": "x".repeat(out) }),
                }],
            },
            Message {
                role: Role::User,
                parts: vec![Part::ToolResult { call_id: format!("c{i}"), content: "y".repeat(out), is_error: false }],
            },
        ]
    }

    fn conversation(steps: usize, out: usize) -> Vec<Message> {
        let mut m = vec![Message::user("the brick's context pack ".repeat(40))];
        for i in 0..steps {
            m.extend(step(i, out));
        }
        m
    }

    #[test]
    fn below_the_limit_nothing_changes() {
        let mut m = conversation(3, 1000);
        let copy = m.clone();
        assert_eq!(compact(&mut m, 4000, 0, &Compaction::at(100_000)), None);
        assert_eq!(m, copy);
    }

    #[test]
    fn old_output_goes_first_and_the_prefix_and_newest_steps_stay() {
        let mut m = conversation(20, 8000);
        let c = Compaction::at(40_000);
        let before = estimate(4000, &m);
        assert!(before > c.at_tokens);
        let first = m[0].clone();
        let newest = m[m.len() - 8..].to_vec();
        let done = compact(&mut m, 4000, 0, &c).expect("compressed");
        assert!(done.after_tokens <= c.to_tokens, "{done:?}");
        assert_eq!(done.before_tokens, before);
        assert_eq!(m[0], first, "the task stays whole");
        assert_eq!(&m[m.len() - 8..], &newest[..], "the newest four steps stay whole");
        let Part::ToolResult { content, .. } = &m[2].parts[0] else { panic!() };
        assert!(content.starts_with(&"y".repeat(KEEP_RESULT)) && content.contains(MARK), "{content}");
        let Part::ToolCall { arguments, .. } = &m[1].parts[0] else { panic!() };
        assert!(arguments["content"].as_str().unwrap().starts_with(MARK));
        assert_eq!(arguments["path"], "a.rs");

        // Deterministic, and a second pass leaves cut parts as they are (the cached prefix holds).
        let mut again = conversation(20, 8000);
        compact(&mut again, 4000, 0, &c);
        assert_eq!(again, m);
        let cut = m.clone();
        m.extend(step(99, 10));
        let more = compact(&mut m, 4000, 0, &c);
        assert_eq!(more, None, "under the trigger again");
        assert_eq!(&m[..cut.len()], &cut[..]);
    }

    #[test]
    fn the_providers_count_triggers_too_and_pictures_are_dropped() {
        let mut m = conversation(6, 100);
        m[2].parts.push(Part::Image { media_type: "image/png".into(), data: "AAAA".into() });
        let c = Compaction { at_tokens: 5_000, to_tokens: 100, keep_steps: 1 };
        assert!(estimate(0, &m) < c.at_tokens);
        let done = compact(&mut m, 0, 6_000, &c).expect("the reported count passed the limit");
        assert!(done.parts >= 1);
        assert!(matches!(&m[2].parts[1], Part::Text { text } if text.contains("picture")));
    }
}
