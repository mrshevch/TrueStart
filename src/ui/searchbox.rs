//! The search box model: append, paste, Backspace, Ctrl+Backspace, Ctrl+A, no caret movement.

/// Longer than any name; a pasted book must not slow every keystroke after it.
const PASTE_MAX: usize = 256;

#[derive(Default)]
pub struct SearchBox {
    text: String,
    /// Ctrl+A: the next edit replaces the whole text.
    selected: bool,
    /// First half of a surrogate pair from WM_CHAR.
    high: Option<u16>,
}

impl SearchBox {
    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn selected(&self) -> bool {
        self.selected
    }

    pub fn insert(&mut self, c: char) {
        self.drop_selection();
        self.text.push(c);
    }

    pub fn backspace(&mut self) {
        if !self.drop_selection() {
            self.text.pop();
        }
    }

    /// Removes the last word (and any trailing whitespace after it); whitespace before the word stays.
    pub fn delete_word(&mut self) {
        if !self.drop_selection() {
            let t = self.text.trim_end().trim_end_matches(|c: char| !c.is_whitespace());
            self.text.truncate(t.len());
        }
    }

    /// One WM_CHAR unit: control codes edit, printable characters append, surrogate pairs are assembled.
    /// True if the text or selection changed.
    pub fn on_utf16(&mut self, u: u16) -> bool {
        if let Some(h) = self.high.take()
            && (0xDC00..=0xDFFF).contains(&u)
        {
            return char::decode_utf16([h, u]).next().and_then(Result::ok).is_some_and(|c| {
                self.insert(c);
                true
            });
        }
        match u {
            0x08 => self.backspace(),
            0x7F => self.delete_word(), // Ctrl+Backspace
            0x01 => self.select_all(),
            0xD800..=0xDBFF => {
                self.high = Some(u);
                return false;
            }
            _ => match char::from_u32(u as u32) {
                Some(c) if !c.is_control() => self.insert(c),
                _ => return false,
            },
        }
        true
    }

    /// Appends the first line of `t` without control characters. True if the text changed.
    pub fn paste(&mut self, t: &str) -> bool {
        let line = t.trim_start().split(['\r', '\n']).next().unwrap_or_default();
        let mut any = false;
        for c in line.chars().filter(|c| !c.is_control()).take(PASTE_MAX) {
            self.insert(c);
            any = true;
        }
        any
    }

    /// Appends all of `t`, with its line breaks. True if the text changed.
    pub fn paste_lines(&mut self, t: &str) -> bool {
        let t: String = t.replace("\r\n", "\n").replace('\r', "\n").chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect();
        if !t.is_empty() {
            self.drop_selection();
            self.text += &t;
        }
        !t.is_empty()
    }

    pub fn take(&mut self) -> String {
        let t = std::mem::take(&mut self.text);
        self.clear();
        t
    }

    /// Text that was taken comes back, before what has been typed since.
    pub fn put_back(&mut self, t: &str) {
        let new = self.take();
        self.text = if new.is_empty() { t.into() } else { format!("{t}\n{new}") };
    }

    pub fn select_all(&mut self) {
        self.selected = !self.text.is_empty();
    }

    pub fn clear(&mut self) {
        self.text.clear();
        self.selected = false;
        self.high = None;
    }

    /// Clears a selection; true if there was one.
    fn drop_selection(&mut self) -> bool {
        let was = std::mem::take(&mut self.selected);
        if was {
            self.text.clear();
        }
        was
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(s: &str) -> SearchBox {
        let mut b = SearchBox::default();
        s.chars().for_each(|c| b.insert(c));
        b
    }

    #[test]
    fn delete_word_removes_last_word() {
        let mut b = with("hello wor");
        b.delete_word();
        assert_eq!(b.text(), "hello ");
        b.delete_word();
        assert_eq!(b.text(), "");
    }

    #[test]
    fn char_events() {
        let mut b = with("ab cd");
        for u in [0x1B, 0x0D, 0x09] {
            assert!(!b.on_utf16(u));
        }
        assert_eq!(b.text(), "ab cd");
        assert!(b.on_utf16(0x08));
        assert_eq!(b.text(), "ab c");
        assert!(b.on_utf16(0x7F));
        assert_eq!(b.text(), "ab ");
        b.on_utf16(0x01);
        b.on_utf16('x' as u16);
        assert_eq!(b.text(), "x");
        assert!(!b.on_utf16(0xD83D));
        assert!(b.on_utf16(0xDE00));
        assert_eq!(b.text(), "x😀");
        // A high surrogate followed by a normal unit: the unit is still handled.
        b.on_utf16(0xD83D);
        assert!(b.on_utf16('y' as u16));
        assert_eq!(b.text(), "x😀y");
    }

    #[test]
    fn paste_takes_one_clean_line() {
        let mut b = with("a");
        assert!(b.paste("\r\nb\tc d\r\ne"));
        assert_eq!(b.text(), "abc d");
        assert!(!b.paste("\n"));
        b.select_all();
        b.paste(&"я".repeat(1000));
        assert_eq!(b.text().chars().count(), PASTE_MAX);
    }

    #[test]
    fn lines_are_kept_and_a_taken_text_comes_back() {
        let mut b = with("x");
        b.select_all();
        assert!(b.paste_lines("a\r\n\tb\0\rc"));
        assert_eq!(b.take(), "a\n\tb\nc");
        b.insert('d');
        b.put_back("abc");
        assert_eq!(b.text(), "abc\nd");
    }

    #[test]
    fn backspace_cyrillic() {
        let mut b = with("вд");
        b.backspace();
        assert_eq!(b.text(), "в");
    }

    #[test]
    fn select_all_then_insert_replaces() {
        let mut b = with("abc");
        b.select_all();
        b.insert('x');
        assert_eq!(b.text(), "x");
        assert!(!b.selected());
    }
}
