//! Arabic (and other right-to-left) text for terminals that don't lay it out themselves.
//!
//! Windows Terminal, conhost, kitty, Alacritty, WezTerm and xterm draw characters in the order they
//! arrive, one cell each: Arabic comes out reversed and with its letters unjoined. For those, NASAQ
//! joins the letters (Arabic presentation forms) and reorders each screen row with the Unicode
//! bidirectional algorithm before writing it. Terminals that already do this (GNOME Terminal and
//! other VTE terminals, Konsole, mlterm) get the text unchanged. `NASAQ_BIDI=on|off` overrides.
//!
//! Only what is drawn changes: the conversation, the clipboard and saved files keep the text as written.

use std::sync::OnceLock;

use unicode_bidi::{BidiInfo, Level};
use unicode_width::UnicodeWidthChar;

/// Whether NASAQ should shape and reorder right-to-left text itself.
pub fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| decide(|k| std::env::var(k).ok()))
}

fn decide(env: impl Fn(&str) -> Option<String>) -> bool {
    match env("NASAQ_BIDI").as_deref().map(str::to_ascii_lowercase).as_deref() {
        Some("on" | "1" | "true") => return true,
        Some("off" | "0" | "false") => return false,
        _ => {}
    }
    // Terminals that do bidi and Arabic shaping on their own.
    let does_its_own = env("VTE_VERSION").is_some()
        || env("KONSOLE_VERSION").is_some()
        || env("TERM").is_some_and(|t| t.starts_with("mlterm"));
    !does_its_own
}

/// Whether `s` has right-to-left letters (Hebrew, Arabic and their presentation forms).
pub fn has_rtl(s: &str) -> bool {
    s.chars().any(is_rtl)
}

fn is_rtl(c: char) -> bool {
    matches!(c, '\u{0590}'..='\u{08FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

/// Marks at the start of a line that stay at the left edge (bullets, bars, tool ticks, indents).
const MARKERS: &str = "◆◇▌▸•✓✗↳│─╶╌●◦›*-";

#[derive(Clone, Debug, PartialEq)]
struct Cell {
    ch: char,
    /// Combining marks (harakat) drawn with `ch`.
    marks: String,
    /// Colour codes active for this cell.
    sgr: String,
}

/// Split styled text into cells, each with its active colour codes; combining marks join their base.
fn parse(s: &str) -> Vec<Cell> {
    let mut cells: Vec<Cell> = Vec::new();
    let mut sgr = String::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            let mut seq = String::from(c);
            for n in chars.by_ref() {
                seq.push(n);
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
            if seq == "\x1b[0m" || seq == "\x1b[m" {
                sgr.clear();
            } else {
                sgr.push_str(&seq);
            }
        } else if c.width() == Some(0) && !cells.is_empty() && c != '\u{200d}' {
            cells.last_mut().expect("checked non-empty").marks.push(c);
        } else {
            cells.push(Cell { ch: c, marks: String::new(), sgr: sgr.clone() });
        }
    }
    cells
}

fn render(cells: impl IntoIterator<Item = Cell>) -> String {
    let mut out = String::new();
    let mut cur = String::new();
    for cell in cells {
        if cell.sgr != cur {
            if !cur.is_empty() {
                out.push_str("\x1b[0m");
            }
            out.push_str(&cell.sgr);
            cur = cell.sgr;
        }
        out.push(cell.ch);
        out.push_str(&cell.marks);
    }
    if !cur.is_empty() {
        out.push_str("\x1b[0m");
    }
    out
}

/// How an Arabic letter joins: to both sides (`Dual`), only to the letter before it (`Right`),
/// or a joining space-holder like tatweel.
#[derive(Clone, Copy, PartialEq)]
enum Join {
    Dual(u32),
    Right(u32),
    Tatweel,
}

/// Presentation forms: for `Dual(b)` isolated, final, initial, medial are b, b+1, b+2, b+3;
/// for `Right(b)` isolated and final are b and b+1.
fn joining(c: char) -> Option<Join> {
    use Join::{Dual as D, Right as R};
    Some(match c {
        'آ' => R(0xFE81),
        'أ' => R(0xFE83),
        'ؤ' => R(0xFE85),
        'إ' => R(0xFE87),
        'ئ' => D(0xFE89),
        'ا' => R(0xFE8D),
        'ب' => D(0xFE8F),
        'ة' => R(0xFE93),
        'ت' => D(0xFE95),
        'ث' => D(0xFE99),
        'ج' => D(0xFE9D),
        'ح' => D(0xFEA1),
        'خ' => D(0xFEA5),
        'د' => R(0xFEA9),
        'ذ' => R(0xFEAB),
        'ر' => R(0xFEAD),
        'ز' => R(0xFEAF),
        'س' => D(0xFEB1),
        'ش' => D(0xFEB5),
        'ص' => D(0xFEB9),
        'ض' => D(0xFEBD),
        'ط' => D(0xFEC1),
        'ظ' => D(0xFEC5),
        'ع' => D(0xFEC9),
        'غ' => D(0xFECD),
        'ف' => D(0xFED1),
        'ق' => D(0xFED5),
        'ك' => D(0xFED9),
        'ل' => D(0xFEDD),
        'م' => D(0xFEE1),
        'ن' => D(0xFEE5),
        'ه' => D(0xFEE9),
        'و' => R(0xFEED),
        'ى' => R(0xFEEF),
        'ي' => D(0xFEF1),
        'پ' => D(0xFB56),
        'چ' => D(0xFB7A),
        'ژ' => R(0xFB8A),
        'ک' => D(0xFB8E),
        'گ' => D(0xFB92),
        'ی' => D(0xFBFC),
        'ـ' => Join::Tatweel,
        _ => return None,
    })
}

/// Replace Arabic letters with the form that joins them to their neighbours.
/// One cell in, one cell out, so cursor positions stay valid.
fn shape(cells: &mut [Cell]) {
    let kinds: Vec<Option<Join>> = cells.iter().map(|c| joining(c.ch)).collect();
    let joins_next = |k: Option<Join>| matches!(k, Some(Join::Dual(_) | Join::Tatweel));
    let joinable = |k: Option<Join>| k.is_some();
    for i in 0..cells.len() {
        let prev = i.checked_sub(1).and_then(|p| kinds[p]);
        let next = kinds.get(i + 1).copied().flatten();
        let from_prev = joins_next(prev);
        let form = match kinds[i] {
            Some(Join::Dual(b)) => match (from_prev, joinable(next)) {
                (true, true) => b + 3,
                (true, false) => b + 1,
                (false, true) => b + 2,
                (false, false) => b,
            },
            Some(Join::Right(b)) => {
                if from_prev {
                    b + 1
                } else {
                    b
                }
            }
            _ => continue,
        };
        if let Some(c) = char::from_u32(form) {
            cells[i].ch = c;
        }
    }
}

fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        other => other,
    }
}

/// How many leading cells are indent or markers, kept at the left edge as they are.
fn prefix_len(cells: &[Cell]) -> usize {
    cells.iter().take_while(|c| c.ch.is_whitespace() || MARKERS.contains(c.ch)).count()
}

/// The paragraph direction of `cells`: from its first strong letter, else left to right.
fn direction(cells: &[Cell]) -> Level {
    let text: String = cells.iter().map(|c| c.ch).collect();
    let info = BidiInfo::new(&text, None);
    info.paragraphs.first().map_or(Level::ltr(), |p| p.level)
}

/// Visual order of `cells` (indices, left to right) and the level of each cell.
fn order(cells: &[Cell], level: Level) -> (Vec<usize>, Vec<Level>) {
    if cells.is_empty() {
        return (Vec::new(), Vec::new());
    }
    let text: String = cells.iter().map(|c| c.ch).collect();
    let info = BidiInfo::new(&text, Some(level));
    let para = &info.paragraphs[0];
    let levels = info.reordered_levels_per_char(para, para.range.clone());
    (BidiInfo::reorder_visual(&levels), levels)
}

/// `cells` in display order: joined, reordered, brackets mirrored inside right-to-left runs.
fn visual(mut cells: Vec<Cell>, level: Level) -> Vec<Cell> {
    shape(&mut cells);
    let (idx, levels) = order(&cells, level);
    idx.into_iter()
        .map(|i| {
            let mut c = cells[i].clone();
            if levels[i].is_rtl() {
                c.ch = mirror(c.ch);
            }
            c
        })
        .collect()
}

/// One screen row ready to draw: markers stay left, the rest is joined and reordered.
/// Text without right-to-left letters comes back unchanged.
pub fn visual_line(line: &str) -> String {
    if !has_rtl(line) {
        return line.to_string();
    }
    let mut cells = parse(line);
    let rest = cells.split_off(prefix_len(&cells));
    let level = direction(&rest);
    let mut out = cells;
    out.extend(visual(rest, level));
    render(out)
}

/// A printed line as screen rows of at most `width` columns, wrapped at spaces, each row
/// reordered on its own (in the direction of the whole line). Continuation rows are indented to
/// line up after the markers, and right-to-left paragraphs are aligned to the right edge.
pub fn display_rows(line: &str, width: usize) -> Vec<String> {
    if !has_rtl(line) {
        return vec![line.to_string()];
    }
    let mut cells = parse(line);
    let rest = cells.split_off(prefix_len(&cells));
    let prefix = cells;
    let indent: usize = prefix.iter().map(|c| c.ch.width().unwrap_or(0)).sum();
    let room = width.saturating_sub(indent).max(8);
    let level = direction(&rest);
    let mut rows = Vec::new();
    for (n, row) in wrap_cells(rest, room).into_iter().enumerate() {
        let mut out: Vec<Cell> = if n == 0 {
            prefix.clone()
        } else {
            (0..indent).map(|_| Cell { ch: ' ', marks: String::new(), sgr: String::new() }).collect()
        };
        let shown = visual(row, level);
        if level.is_rtl() {
            let used: usize = shown.iter().map(|c| c.ch.width().unwrap_or(0)).sum();
            out.extend((used..room).map(|_| Cell { ch: ' ', marks: String::new(), sgr: String::new() }));
        }
        out.extend(shown);
        rows.push(render(out));
    }
    rows
}

/// Word-wrap cells into rows of at most `room` columns; spaces at a break are dropped.
fn wrap_cells(cells: Vec<Cell>, room: usize) -> Vec<Vec<Cell>> {
    let mut rows: Vec<Vec<Cell>> = vec![Vec::new()];
    let mut w = 0;
    for cell in cells {
        let cw = cell.ch.width().unwrap_or(0);
        if w + cw > room {
            let row = rows.last_mut().expect("rows is never empty");
            let carry = match row.iter().rposition(|c| c.ch == ' ') {
                Some(sp) if sp > 0 => {
                    let tail = row.split_off(sp + 1);
                    row.pop();
                    tail
                }
                _ => Vec::new(),
            };
            w = carry.iter().map(|c| c.ch.width().unwrap_or(0)).sum();
            rows.push(carry);
            if cell.ch == ' ' && rows.last().is_some_and(Vec::is_empty) {
                continue;
            }
        }
        w += cw;
        rows.last_mut().expect("rows is never empty").push(cell);
    }
    rows
}

/// Where the cursor goes on screen for a row drawn with [`visual_line`], given its position
/// before reordering (a column, counting each cell as one).
pub fn visual_cursor(line: &str, col: usize) -> usize {
    if !has_rtl(line) {
        return col;
    }
    let cells = parse(line);
    let p = prefix_len(&cells);
    if col <= p || cells.len() <= p {
        return col;
    }
    let rest = &cells[p..];
    let (idx, levels) = order(rest, direction(rest));
    let mut pos = vec![0; rest.len()];
    for (v, &i) in idx.iter().enumerate() {
        pos[i] = v;
    }
    let k = col - p;
    let v = if k < rest.len() {
        // Before cell k: to its left in a left-to-right run, to its right in a right-to-left one.
        pos[k] + usize::from(levels[k].is_rtl())
    } else {
        // After the last cell: past its far side in reading direction.
        let last = rest.len() - 1;
        if levels[last].is_rtl() { pos[last] } else { pos[last] + 1 }
    };
    p + v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plain(s: &str) -> String {
        let mut out = String::new();
        let mut chars = s.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                for n in chars.by_ref() {
                    if n.is_ascii_alphabetic() {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    #[test]
    fn latin_text_is_untouched() {
        assert_eq!(visual_line("◆ hello (world)"), "◆ hello (world)");
        assert_eq!(display_rows("plain", 4), ["plain"]);
    }

    #[test]
    fn arabic_is_joined_and_reversed_for_display() {
        // سلام: س initial, ل medial, ا final (alef joins only backwards), م isolated.
        let shown = visual_line("سلام");
        assert_eq!(shown, "\u{FEE1}\u{FE8E}\u{FEE0}\u{FEB3}");
        assert_eq!(visual_line("ب"), "\u{FE8F}", "a lone letter is isolated");
    }

    #[test]
    fn markers_stay_left_and_latin_inside_arabic_keeps_its_order() {
        let shown = plain(&visual_line("◆ أنا NASAQ"));
        assert!(shown.starts_with("◆ "), "{shown}");
        assert!(shown.contains("NASAQ"), "Latin word not reversed: {shown}");
        // Right to left: the Latin word comes first on screen, the Arabic word (أنا) last.
        assert!(shown.find("NASAQ") < shown.find('\u{FE8E}'), "{shown}");
    }

    #[test]
    fn brackets_are_mirrored_in_right_to_left_runs() {
        let shown = plain(&visual_line("قال (نعم)"));
        assert!(shown.starts_with('('), "{shown}");
        assert!(shown.contains(") "), "{shown}");
    }

    #[test]
    fn colours_follow_their_letters() {
        let red = "\x1b[31m";
        let line = format!("ا {red}ب\x1b[0m");
        let shown = visual_line(&line);
        // ب is now first on screen, and still red.
        assert!(shown.starts_with(&format!("{red}\u{FE8F}\x1b[0m")), "{shown:?}");
    }

    #[test]
    fn rows_wrap_at_spaces_and_keep_reading_order() {
        let rows = display_rows("◆ واحد اثنان ثلاثة اربعة", 14);
        assert!(rows.len() > 1, "{rows:?}");
        assert!(plain(&rows[0]).starts_with("◆ "));
        assert!(plain(&rows[1]).starts_with("  "), "continuation lines up after the marker");
        // The first word read (واحد) is on the first row.
        assert!(plain(&rows[0]).contains('\u{FEAA}'), "{rows:?}");
        // Right-to-left rows end at the right edge.
        for row in &rows {
            assert_eq!(plain(row).chars().count(), 14, "{row:?}");
        }
        let ltr = display_rows("◆ use سلام here", 30);
        assert_eq!(plain(&ltr[0]).trim_end(), plain(&ltr[0]), "left-to-right rows aren't padded");
        assert!(plain(&ltr[0]).chars().count() < 30);
    }

    #[test]
    fn cursor_follows_the_reordering() {
        // "▸ ab": nothing to reorder.
        assert_eq!(visual_cursor("▸ ab", 3), 3);
        // "▸ سلام" with the cursor after the last letter: it sits at the left end of the word.
        assert_eq!(visual_cursor("▸ سلام", 6), 2);
        // Before the first letter: at the right end.
        assert_eq!(visual_cursor("▸ سلام", 2), 2, "inside the markers: unchanged");
        assert_eq!(visual_cursor("▸ سلام", 3), 5);
    }

    #[test]
    fn terminals_that_lay_out_arabic_themselves_are_left_alone() {
        let env = |pairs: &'static [(&'static str, &'static str)]| {
            move |k: &str| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string())
        };
        assert!(decide(env(&[])));
        assert!(!decide(env(&[("VTE_VERSION", "7600")])));
        assert!(!decide(env(&[("KONSOLE_VERSION", "240202")])));
        assert!(decide(env(&[("VTE_VERSION", "7600"), ("NASAQ_BIDI", "on")])));
        assert!(!decide(env(&[("NASAQ_BIDI", "off")])));
    }
}
