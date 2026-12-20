//! The text being typed: characters, cursor, selection, and how it wraps on screen.

use unicode_width::UnicodeWidthChar;

/// Editable text with a cursor and an optional selection (anchor to cursor).
#[derive(Debug, Default, Clone)]
pub struct Buf {
    chars: Vec<char>,
    cursor: usize,
    anchor: Option<usize>,
}

impl Buf {
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn chars(&self) -> &[char] {
        &self.chars
    }

    pub fn cursor(&self) -> usize {
        self.cursor
    }

    /// Replace everything and put the cursor at the end.
    pub fn set(&mut self, s: &str) {
        self.chars = s.chars().collect();
        self.cursor = self.chars.len();
        self.anchor = None;
    }

    pub fn clear(&mut self) {
        self.set("");
    }

    /// The selected range, if any.
    pub fn selection(&self) -> Option<(usize, usize)> {
        let a = self.anchor?;
        (a != self.cursor).then(|| (a.min(self.cursor), a.max(self.cursor)))
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection().map(|(a, b)| self.chars[a..b].iter().collect())
    }

    pub fn select_all(&mut self) {
        self.anchor = Some(0);
        self.cursor = self.chars.len();
    }

    pub fn deselect(&mut self) {
        self.anchor = None;
    }

    fn delete_selection(&mut self) -> bool {
        if let Some((a, b)) = self.selection() {
            self.chars.drain(a..b);
            self.cursor = a;
            self.anchor = None;
            true
        } else {
            self.anchor = None;
            false
        }
    }

    pub fn insert(&mut self, c: char) {
        self.delete_selection();
        self.chars.insert(self.cursor, c);
        self.cursor += 1;
    }

    pub fn insert_str(&mut self, s: &str) {
        self.delete_selection();
        for c in s.replace("\r\n", "\n").replace('\r', "\n").chars() {
            self.chars.insert(self.cursor, c);
            self.cursor += 1;
        }
    }

    pub fn backspace(&mut self) {
        if !self.delete_selection() && self.cursor > 0 {
            self.cursor -= 1;
            self.chars.remove(self.cursor);
        }
    }

    pub fn delete(&mut self) {
        if !self.delete_selection() && self.cursor < self.chars.len() {
            self.chars.remove(self.cursor);
        }
    }

    pub fn delete_word_back(&mut self) {
        if self.delete_selection() {
            return;
        }
        let start = self.word_left_of(self.cursor);
        self.chars.drain(start..self.cursor);
        self.cursor = start;
    }

    fn word_left_of(&self, mut i: usize) -> usize {
        while i > 0 && self.chars[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && !self.chars[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    }

    fn word_right_of(&self, mut i: usize) -> usize {
        let n = self.chars.len();
        while i < n && !self.chars[i].is_whitespace() {
            i += 1;
        }
        while i < n && self.chars[i].is_whitespace() {
            i += 1;
        }
        i
    }

    /// Move the cursor to `to`; with `select`, extend the selection instead of clearing it.
    fn go(&mut self, to: usize, select: bool) {
        if select {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        self.cursor = to.min(self.chars.len());
    }

    pub fn left(&mut self, select: bool, word: bool) {
        if !select && let Some((a, _)) = self.selection() {
            return self.go(a, false);
        }
        let to = if word { self.word_left_of(self.cursor) } else { self.cursor.saturating_sub(1) };
        self.go(to, select);
    }

    pub fn right(&mut self, select: bool, word: bool) {
        if !select && let Some((_, b)) = self.selection() {
            return self.go(b, false);
        }
        let to = if word { self.word_right_of(self.cursor) } else { self.cursor + 1 };
        self.go(to, select);
    }

    fn line_start(&self, i: usize) -> usize {
        self.chars[..i].iter().rposition(|&c| c == '\n').map_or(0, |p| p + 1)
    }

    fn line_end(&self, i: usize) -> usize {
        self.chars[i..].iter().position(|&c| c == '\n').map_or(self.chars.len(), |p| i + p)
    }

    pub fn home(&mut self, select: bool) {
        self.go(self.line_start(self.cursor), select);
    }

    pub fn end(&mut self, select: bool) {
        self.go(self.line_end(self.cursor), select);
    }

    /// Move up one line of a multi-line entry. Returns false on the first line.
    pub fn up(&mut self, select: bool) -> bool {
        let start = self.line_start(self.cursor);
        if start == 0 {
            return false;
        }
        let col = self.cursor - start;
        let prev_start = self.line_start(start - 1);
        let prev_len = (start - 1) - prev_start;
        self.go(prev_start + col.min(prev_len), select);
        true
    }

    /// Move down one line of a multi-line entry. Returns false on the last line.
    pub fn down(&mut self, select: bool) -> bool {
        let end = self.line_end(self.cursor);
        if end == self.chars.len() {
            return false;
        }
        let col = self.cursor - self.line_start(self.cursor);
        let next_start = end + 1;
        let next_len = self.line_end(next_start) - next_start;
        self.go(next_start + col.min(next_len), select);
        true
    }
}

/// One screen row of wrapped input: the characters with their buffer indexes.
pub type Row = Vec<(usize, char)>;

/// Wrap `chars` into rows of at most `avail` columns. Returns the rows and the cursor's
/// (row, column). A cursor exactly at the wrap edge moves to a new row.
pub fn layout(chars: &[char], cursor: usize, avail: usize) -> (Vec<Row>, (usize, usize)) {
    let avail = avail.max(4);
    let mut rows: Vec<Row> = Vec::new();
    let mut row: Row = Vec::new();
    let (mut r, mut col) = (0usize, 0usize);
    let mut cur = None;
    for (i, &ch) in chars.iter().enumerate() {
        if ch == '\n' {
            if i == cursor {
                cur = Some((r, col));
            }
            rows.push(std::mem::take(&mut row));
            r += 1;
            col = 0;
            continue;
        }
        let cw = ch.width().unwrap_or(0);
        if col + cw > avail {
            rows.push(std::mem::take(&mut row));
            r += 1;
            col = 0;
        }
        if i == cursor {
            cur = Some((r, col));
        }
        row.push((i, ch));
        col += cw;
    }
    rows.push(row);
    let mut cur = cur.unwrap_or((r, col));
    if cur.1 >= avail {
        cur = (cur.0 + 1, 0);
        rows.push(Vec::new());
    }
    (rows, cur)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(rows: &[Row]) -> Vec<String> {
        rows.iter().map(|r| r.iter().map(|(_, c)| c).collect()).collect()
    }

    #[test]
    fn layout_wraps_and_places_cursor() {
        let c: Vec<char> = "abcdef".chars().collect();
        let (rows, cur) = layout(&c, 6, 4);
        assert_eq!(text(&rows), ["abcd", "ef"]);
        assert_eq!(cur, (1, 2));
        let c: Vec<char> = "ab\ncd".chars().collect();
        let (rows, cur) = layout(&c, 3, 10);
        assert_eq!(text(&rows), ["ab", "cd"]);
        assert_eq!(cur, (1, 0));
        let c: Vec<char> = "abcd".chars().collect();
        let (rows, cur) = layout(&c, 4, 4);
        assert_eq!(text(&rows), ["abcd", ""]);
        assert_eq!(cur, (1, 0));
    }

    #[test]
    fn wide_characters_count_two_columns() {
        let c: Vec<char> = "你好世界".chars().collect();
        let (rows, cur) = layout(&c, 4, 6);
        assert_eq!(text(&rows), ["你好世", "界"]);
        assert_eq!(cur, (1, 2));
    }

    #[test]
    fn selection_and_words() {
        let mut b = Buf::default();
        b.set("hello big world");
        b.left(true, true);
        assert_eq!(b.selected_text().as_deref(), Some("world"));
        b.insert_str("there");
        assert_eq!(b.text(), "hello big there");
        b.left(false, true);
        b.left(false, true);
        assert_eq!(b.cursor(), 6);
        b.delete_word_back();
        assert_eq!(b.text(), "big there");
        b.select_all();
        b.backspace();
        assert!(b.is_empty());
    }

    #[test]
    fn up_and_down_move_between_lines() {
        let mut b = Buf::default();
        b.set("abc\nde");
        assert!(b.up(false));
        assert_eq!(b.cursor(), 2);
        assert!(!b.up(false));
        assert!(b.down(false));
        assert_eq!(b.cursor(), 6);
        assert!(!b.down(false));
    }

    #[test]
    fn paste_normalises_line_endings() {
        let mut b = Buf::default();
        b.insert_str("a\r\nb\rc");
        assert_eq!(b.text(), "a\nb\nc");
    }
}
