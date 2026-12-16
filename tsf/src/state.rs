use hk_stroke_preview::{candidates_with_usage, key_to_stroke};

pub(crate) const PAGE_SIZE: usize = 9;
const MAX_PAGES: usize = 20;
pub(crate) const MAX_STROKES: usize = 64;
pub(crate) const SEARCH_LIMIT: usize = PAGE_SIZE * MAX_PAGES;

#[derive(Clone)]
pub struct Preview {
    pub strokes: String,
    pub candidates: Vec<char>,
    pub page: usize,
    pub pages: usize,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Key {
    Stroke(char), Backspace, Cancel, PageUp, PageDown, Pick(usize),
}

pub fn interpret(vk: usize) -> Option<Key> {
    Some(match vk {
        0x08 => Key::Backspace,
        0x1b => Key::Cancel,
        0x21 | 0x26 => Key::PageUp,
        0x22 | 0x28 => Key::PageDown,
        0x20 => Key::Pick(0),
        0x31..=0x39 => Key::Pick(vk - 0x31),
        0x61..=0x69 => Key::Pick(vk - 0x61), // VK_NUMPAD1 through VK_NUMPAD9
        0x41..=0x5a => Key::Stroke(key_to_stroke(char::from(vk as u8))?),
        _ => return None,
    })
}

#[derive(Default)]
pub struct State {
    pattern: String,
    matches: Vec<char>,
    page: usize,
}

impl State {
    pub(crate) fn matches(&self) -> &[char] { &self.matches }

    pub fn pattern(&self)->&str {&self.pattern}

    fn refresh(&mut self, count:&mut impl FnMut(char)->u32) {
        self.matches = candidates_with_usage(&self.pattern, SEARCH_LIMIT, count);
        self.page = 0;
    }
    pub(crate) fn restore_dictionary_order(&mut self) { self.refresh(&mut |_|0); }

    pub fn accepts(&self, key: Key) -> bool {
        match key {
            Key::Stroke(_) => true,
            Key::Pick(i) => self.selected(i).is_some(),
            _ => !self.pattern.is_empty(),
        }
    }

    pub fn clear(&mut self) {
        self.pattern.clear();
        self.matches.clear();
        self.page = 0;
    }

    pub fn preview(&self) -> Option<Preview> {
        if self.pattern.is_empty() { return None; }
        use hk_stroke_preview::stroke_glyph;
        Some(Preview {
            strokes: self.pattern.chars().map(stroke_glyph).collect(),
            candidates: self.matches.iter().skip(self.page * PAGE_SIZE).take(PAGE_SIZE).copied().collect(),
            page: self.page + 1,
            pages: self.matches.len().div_ceil(PAGE_SIZE).max(1),
        })
    }

    pub fn selected(&self, index: usize) -> Option<char> {
        self.matches.get(self.page * PAGE_SIZE + index).copied()
    }

    #[cfg(test)]
    pub fn apply(&mut self,key:Key){self.apply_with_usage(key,|_|0);}

    pub fn apply_with_usage(&mut self,key:Key,mut count:impl FnMut(char)->u32) {
        match key {
            Key::Stroke(stroke) if self.pattern.len() < MAX_STROKES => { self.pattern.push(stroke); self.refresh(&mut count); }
            Key::Backspace => { self.pattern.pop(); self.refresh(&mut count); }
            Key::Cancel => self.clear(),
            Key::PageUp => self.page = self.page.saturating_sub(1),
            Key::PageDown if (self.page + 1) * PAGE_SIZE < self.matches.len() => self.page += 1,
            _ => (),
        }
    }
}

#[cfg(test)]
impl State {
    fn stroke(&mut self, key: char) { self.apply(Key::Stroke(key_to_stroke(key).unwrap())); }
    fn first(&self) -> Option<char> { self.selected(0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vertical_arrows_page_without_changing_the_strokes() {
        let mut state=State::default();
        state.stroke('I');
        let first=state.preview().unwrap();
        assert!(first.pages>1);
        state.apply(interpret(0x28).expect("Down must reach the candidate list"));
        let second=state.preview().unwrap();
        assert_eq!(second.page,2);
        assert_eq!(second.strokes,first.strokes);
        assert_ne!(second.candidates,first.candidates);
        state.apply(interpret(0x26).expect("Up must reach the candidate list"));
        assert_eq!(state.preview().unwrap().candidates,first.candidates);
        let idle=State::default();
        assert!(!idle.accepts(interpret(0x28).unwrap()));
    }

    #[test]
    fn numpad_digits_match_the_number_row_without_claiming_other_numpad_keys() {
        let mut state = State::default();
        for (numpad, row) in (0x61..=0x69).zip(0x31..=0x39) {
            let key = interpret(numpad).expect("NumPad 1-9 must be recognized");
            assert_eq!(Some(key), interpret(row));
            assert!(!state.accepts(key), "idle digits must pass through");
        }
        for vk in [0x60, 0x6a, 0x6b, 0x6d, 0x6e, 0x6f, 0x0d, 0x2d, 0x23] {
            assert_eq!(interpret(vk), None);
        }
        state.stroke('I');
        state.apply(Key::PageDown);
        let page = state.preview().unwrap();
        assert_eq!(page.page, 2);
        assert!(state.accepts(interpret(0x62).unwrap()));
        assert_eq!(state.selected(1), page.candidates.get(1).copied());
    }

    #[test]
    fn full_code_plans_candidate_before_com_commit() {
        let mut state = State::default();
        for key in "IKUI".chars() { state.stroke(key); }
        assert_eq!(state.first(), Some('中'));
    }
}