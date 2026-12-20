//! A list to choose from with the arrow keys, optionally filtered by typing.

/// One choice.
#[derive(Debug, Clone)]
pub struct Item {
    pub label: String,
    /// Shown dimmed after the label.
    pub hint: String,
    /// What choosing it means; returned to the caller.
    pub value: String,
}

impl Item {
    pub fn new(label: impl Into<String>, hint: impl Into<String>, value: impl Into<String>) -> Self {
        Self { label: label.into(), hint: hint.into(), value: value.into() }
    }
}

/// Picker state: the items, the filter text, and which visible item is selected.
#[derive(Debug, Clone)]
pub struct Picker {
    pub items: Vec<Item>,
    /// `Some` when typing filters the list.
    pub filter: Option<String>,
    /// Index into `matches()`.
    pub sel: usize,
    /// First visible index into `matches()`.
    pub top: usize,
    /// How many rows to show at once.
    pub window: usize,
}

impl Picker {
    pub fn new(items: Vec<Item>, filterable: bool) -> Self {
        Self { items, filter: filterable.then(String::new), sel: 0, top: 0, window: 8 }
    }

    /// Start with the item whose value is `value` selected.
    pub fn select_value(mut self, value: &str) -> Self {
        if let Some(i) = self.matches().iter().position(|it| it.value == value) {
            self.sel = i;
            self.scroll();
        }
        self
    }

    /// Items that match the filter (all of them without a filter).
    pub fn matches(&self) -> Vec<&Item> {
        let words: Vec<String> =
            self.filter.as_deref().unwrap_or("").split_whitespace().map(str::to_lowercase).collect();
        self.items
            .iter()
            .filter(|it| {
                let hay = format!("{} {}", it.label, it.hint).to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .collect()
    }

    pub fn selected(&self) -> Option<&Item> {
        self.matches().get(self.sel).copied()
    }

    fn scroll(&mut self) {
        if self.sel < self.top {
            self.top = self.sel;
        } else if self.sel >= self.top + self.window {
            self.top = self.sel + 1 - self.window;
        }
    }

    pub fn up(&mut self) {
        let n = self.matches().len();
        if n > 0 {
            self.sel = if self.sel == 0 { n - 1 } else { self.sel - 1 };
            self.scroll();
        }
    }

    pub fn down(&mut self) {
        let n = self.matches().len();
        if n > 0 {
            self.sel = if self.sel + 1 >= n { 0 } else { self.sel + 1 };
            self.scroll();
        }
    }

    pub fn page(&mut self, down: bool) {
        let n = self.matches().len();
        if n > 0 {
            self.sel = if down { (self.sel + self.window).min(n - 1) } else { self.sel.saturating_sub(self.window) };
            self.scroll();
        }
    }

    /// Type into the filter (no effect without one). Resets the selection.
    pub fn type_char(&mut self, c: char) {
        if let Some(f) = &mut self.filter {
            f.push(c);
            self.sel = 0;
            self.top = 0;
        }
    }

    pub fn backspace(&mut self) {
        if let Some(f) = &mut self.filter {
            f.pop();
            self.sel = 0;
            self.top = 0;
        }
    }

    /// The visible slice, with its index into `matches()`.
    pub fn visible(&self) -> Vec<(usize, &Item)> {
        self.matches().into_iter().enumerate().skip(self.top).take(self.window).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picker(n: usize) -> Picker {
        Picker::new((0..n).map(|i| Item::new(format!("model-{i}"), "", i.to_string())).collect(), true)
    }

    #[test]
    fn arrows_wrap_and_scroll() {
        let mut p = picker(20);
        p.up();
        assert_eq!(p.selected().map(|i| i.value.as_str()), Some("19"));
        assert_eq!(p.top, 12);
        p.down();
        assert_eq!(p.sel, 0);
        assert_eq!(p.top, 0);
        p.page(true);
        assert_eq!(p.sel, 8);
        assert_eq!(p.visible().first().map(|(i, _)| *i), Some(1));
    }

    #[test]
    fn filter_matches_all_words() {
        let mut p = Picker::new(
            vec![
                Item::new("gpt-5", "openai", "a"),
                Item::new("claude-sonnet", "anthropic", "b"),
                Item::new("gpt-5-mini", "openai", "c"),
            ],
            true,
        );
        for c in "gpt mini".chars() {
            p.type_char(c);
        }
        assert_eq!(p.matches().len(), 1);
        assert_eq!(p.selected().map(|i| i.value.as_str()), Some("c"));
        p.backspace();
        p.backspace();
        p.backspace();
        p.backspace();
        assert_eq!(p.matches().len(), 2);
    }

    #[test]
    fn select_value_starts_on_current() {
        let p = picker(30).select_value("25");
        assert_eq!(p.sel, 25);
        assert!(p.top <= 25 && 25 < p.top + p.window);
    }
}
