use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

const STROKES: &str = include_str!("../data/sequence-characters.txt");
const RANKING: &str = include_str!("../data/ranking-traditional.txt");
const SIMPLIFIED: &str = include_str!("../data/characters-simplified.txt");
const HK_PRIORITY: &str = "唔冇嘅喺啲咗撳嘢佢哋嗰咁嚟畀嗌㗎喎啱咩囉";

struct Dictionary {
    rows: Vec<(&'static [u8], &'static str)>,
    ranks: HashMap<char, usize>,
    simplified: HashSet<char>,
}

fn data_lines(data: &'static str) -> impl Iterator<Item = &'static str> {
    data.lines().filter(|line| !line.is_empty() && !line.starts_with('#'))
}

fn dictionary() -> &'static Dictionary {
    static DICT: OnceLock<Dictionary> = OnceLock::new();
    DICT.get_or_init(|| {
        let rows = data_lines(STROKES)
            .filter_map(|line| line.split_once('\t'))
            .map(|(code, text)| (code.as_bytes(), text))
            .collect();
        let mut ranks = HashMap::new();
        for (i, ch) in HK_PRIORITY.chars().chain(data_lines(RANKING).flat_map(str::chars)).enumerate() {
            ranks.entry(ch).or_insert(i);
        }
        let simplified = data_lines(SIMPLIFIED).flat_map(str::chars).collect();
        Dictionary { rows, ranks, simplified }
    })
}

pub fn key_to_stroke(key: char) -> Option<char> {
    Some(match key.to_ascii_uppercase() {
        'U' => '1', 'I' => '2', 'O' => '3', 'J' => '4', 'K' => '5', 'L' => '*',
        _ => return None,
    })
}

pub fn stroke_glyph(code: char) -> char {
    match code {
        '1' => '一', '2' => '丨', '3' => '丿', '4' => '丶', '5' => '乛', _ => '*',
    }
}

pub fn candidates(pattern: &str, limit: usize) -> Vec<char> {
    candidates_with_usage(pattern,limit,|_|0)
}

pub fn is_exact_character(pattern:&str,ch:char)->bool {
    is_precise_match(pattern,ch,true)
}

/// True only for a real dictionary candidate matching a precise (not wildcard) prefix.
pub fn is_learnable_character(pattern:&str,ch:char)->bool {
    is_precise_match(pattern,ch,false)
}

fn is_precise_match(pattern:&str,ch:char,exact:bool)->bool {
    !pattern.is_empty() && pattern.bytes().all(|s|matches!(s,b'1'..=b'5')) && !dictionary().simplified.contains(&ch)
        && dictionary().rows.iter().any(|(code,chars)|(!exact || code.len()==pattern.len()) && code.starts_with(pattern.as_bytes()) && chars.contains(ch))
}

pub fn candidates_with_usage(pattern: &str, limit: usize, mut count:impl FnMut(char)->u32) -> Vec<char> {
    if pattern.is_empty() || limit == 0 || !pattern.bytes().all(|b| matches!(b, b'1'..=b'5' | b'*')) {
        return Vec::new();
    }
    let pattern = pattern.as_bytes();
    let data = dictionary();
    // A character can have multiple documented stroke orders. Keep its best match.
    let mut found = HashMap::<char, bool>::new();
    for &(code, chars) in &data.rows {
        if code.len() < pattern.len() || !pattern.iter().zip(code).all(|(&p, &c)| p == b'*' || p == c) {
            continue;
        }
        let exact = code.len() == pattern.len();
        for ch in chars.chars().filter(|ch| !data.simplified.contains(ch)) {
            *found.entry(ch).or_default() |= exact;
        }
    }
    let precise=!pattern.contains(&b'*');
    let mut ordered: Vec<_> = found.into_iter().map(|(ch,exact)| {
        // Personal counts order candidates only within their match class.
        let frequency=if precise {count(ch)}else{0};
        (!exact,std::cmp::Reverse(frequency),data.ranks.get(&ch).copied().unwrap_or(usize::MAX),ch)
    }).collect();
    ordered.sort_unstable();
    ordered.into_iter().take(limit).map(|(_,_,_,ch)|ch).collect()
}
#[cfg(test)]
mod common_char_tests {
    use super::*;
    #[test]
    fn a_confirmed_prefix_can_promote_a_matching_character_under_full_code() {
        let code = "251";
        let baseline = candidates(code, 180);
        let exact = baseline.iter().take_while(|&&ch| is_exact_character(code, ch)).count();
        assert!(exact > 0);
        assert_ne!(baseline.get(exact), Some(&'曰'));
        let learned = candidates_with_usage(code, exact + 2, |ch| if ch == '曰' || ch == '你' { 50 } else { 0 });
        assert_eq!(&learned[..exact], &baseline[..exact]);
        assert_eq!(learned.get(exact), Some(&'曰'));
        assert!(!learned.contains(&'你'));
    }
    #[test]
    fn a_learned_exact_character_overtakes_same_code_but_never_a_different_code(){
        let baseline=candidates("2511",8);
        assert_eq!(baseline.first(),Some(&'日'));
        let mut scored=Vec::new();
        candidates_with_usage("2511",8,|ch|{scored.push(ch);0});
        assert!(scored.contains(&'曰'),"exact matches must reach the personal ranker");
        assert!(!scored.contains(&'你'),"unmatched characters must not reach the personal ranker");
        let learned=candidates_with_usage("2511",8,|ch|if ch=='曰'{8}else{0});
        assert_eq!(learned.first(),Some(&'曰'));
        assert_eq!(candidates_with_usage("2511",8,|_|0),baseline);
        assert_eq!(candidates_with_usage("25*1",8,|_|panic!("wildcards must not use personal counts")),candidates("25*1",8));
        assert!(learned.contains(&'日'));
        assert!(is_exact_character("2511",'曰'));
        assert!(!is_exact_character("251",'曰'));
        assert!(!is_exact_character("25*1",'曰'));
    }
}