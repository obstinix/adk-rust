//! ROUGE-1 as ADK computes it for `response_match_score`.
//!
//! ADK scores with the `rouge_score` package and a Unicode-aware tokenizer
//! (`final_response_match_v1.py`); `rouge_score` stems with NLTK's Porter
//! stemmer in its default `NLTK_EXTENSIONS` mode. Both are ported here so
//! scores match ADK's. The stemmer is adapted from NLTK's
//! `nltk/stem/porter.py` (Apache License 2.0, Copyright (C) 2001-2026 NLTK
//! Project).

use std::collections::HashMap;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Precision, recall and F-measure of ROUGE-1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RougeScore {
    /// Share of the candidate's tokens found in the reference.
    pub precision: f64,
    /// Share of the reference's tokens found in the candidate.
    pub recall: f64,
    /// Harmonic mean of precision and recall.
    pub fmeasure: f64,
}

/// ROUGE-1 of `candidate` against `reference`, tokenized and stemmed as ADK
/// does.
pub fn rouge1(candidate: &str, reference: &str) -> RougeScore {
    let count = |text: &str| {
        let mut counts: HashMap<String, usize> = HashMap::new();
        for token in tokenize(text) {
            *counts.entry(token).or_default() += 1;
        }
        counts
    };
    let target = count(reference);
    let prediction = count(candidate);
    let overlap: usize = target
        .iter()
        .map(|(t, n)| (*n).min(prediction.get(t).copied().unwrap_or(0)))
        .sum();
    let precision = overlap as f64 / prediction.values().sum::<usize>().max(1) as f64;
    let recall = overlap as f64 / target.values().sum::<usize>().max(1) as f64;
    let fmeasure = if precision + recall > 0.0 {
        2.0 * precision * recall / (precision + recall)
    } else {
        0.0
    };
    RougeScore {
        precision,
        recall,
        fmeasure,
    }
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3040..=0x309F | 0x30A0..=0x30FF | 0xAC00..=0xD7AF)
}

fn is_non_spaced_script(c: char) -> bool {
    matches!(c as u32, 0x0E00..=0x0E7F | 0x0E80..=0x0EFF | 0x1780..=0x17FF | 0x1000..=0x109F)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || is_combining_mark(c)
}

/// ADK's `_UnicodeAwareTokenizer`: NFKC, lowercase, CJK split per character,
/// Thai/Lao/Khmer/Myanmar per grapheme cluster, ASCII words through
/// `rouge_score`'s default tokenizer with stemming.
pub(crate) fn tokenize(text: &str) -> Vec<String> {
    let text = text.nfkc().collect::<String>().to_lowercase();
    let mut chars: Vec<char> = Vec::with_capacity(text.len());
    for c in text.chars() {
        if !is_word_char(c) {
            chars.push(' ');
        } else if is_cjk(c) {
            chars.extend([' ', c, ' ']);
        } else if is_non_spaced_script(c) {
            if is_combining_mark(c) {
                chars.push(c);
            } else {
                chars.extend([' ', c]);
            }
        } else {
            if c.is_alphanumeric() && chars.last().is_some_and(|&p| is_non_spaced_script(p)) {
                chars.push(' ');
            }
            chars.push(c);
        }
    }
    let joined: String = chars.into_iter().collect();
    let mut tokens = Vec::new();
    for word in joined.split_whitespace() {
        if word.is_ascii() {
            tokens.extend(default_tokenize(word));
        } else {
            tokens.push(word.to_owned());
        }
    }
    tokens
}

/// `rouge_score.tokenize.tokenize` with a stemmer.
fn default_tokenize(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()))
        .filter(|t| !t.is_empty())
        .map(|t| if t.len() > 3 { stem(t) } else { t.to_owned() })
        .filter(|t| {
            !t.is_empty()
                && t.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
        .collect()
}

// ---- NLTK's Porter stemmer (NLTK_EXTENSIONS mode) ---------------------------

const IRREGULAR: &[(&str, &str)] = &[
    ("sky", "sky"),
    ("skies", "sky"),
    ("dying", "die"),
    ("lying", "lie"),
    ("tying", "tie"),
    ("news", "news"),
    ("innings", "inning"),
    ("inning", "inning"),
    ("outings", "outing"),
    ("outing", "outing"),
    ("cannings", "canning"),
    ("canning", "canning"),
    ("howe", "howe"),
    ("proceed", "proceed"),
    ("exceed", "exceed"),
    ("succeed", "succeed"),
];

fn is_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

fn is_consonant(word: &[u8], mut i: usize) -> bool {
    if is_vowel(word[i]) {
        return false;
    }
    if word[i] == b'y' {
        let mut negate = false;
        while i > 0 && word[i] == b'y' {
            negate = !negate;
            i -= 1;
        }
        return !is_vowel(word[i]) != negate;
    }
    true
}

fn consonant_flags(stem: &[u8]) -> Vec<bool> {
    let mut flags: Vec<bool> = Vec::with_capacity(stem.len());
    for (i, &b) in stem.iter().enumerate() {
        let flag = if is_vowel(b) {
            false
        } else if b == b'y' {
            i == 0 || !flags[i - 1]
        } else {
            true
        };
        flags.push(flag);
    }
    flags
}

/// The number of vowel-consonant sequences, `m` in Porter's paper.
fn measure(stem: &str) -> usize {
    consonant_flags(stem.as_bytes())
        .windows(2)
        .filter(|w| !w[0] && w[1])
        .count()
}

fn positive_measure(stem: &str) -> bool {
    measure(stem) > 0
}

fn measure_gt_1(stem: &str) -> bool {
    measure(stem) > 1
}

fn contains_vowel(stem: &str) -> bool {
    consonant_flags(stem.as_bytes()).iter().any(|c| !c)
}

fn ends_double_consonant(word: &str) -> bool {
    let w = word.as_bytes();
    w.len() >= 2 && w[w.len() - 1] == w[w.len() - 2] && is_consonant(w, w.len() - 1)
}

fn ends_cvc(word: &str) -> bool {
    let w = word.as_bytes();
    let n = w.len();
    (n >= 3
        && is_consonant(w, n - 3)
        && !is_consonant(w, n - 2)
        && is_consonant(w, n - 1)
        && !matches!(w[n - 1], b'w' | b'x' | b'y'))
        || (n == 2 && !is_consonant(w, 0) && is_consonant(w, 1))
}

type Rule<'a> = (&'a str, &'a str, &'a dyn Fn(&str) -> bool);

/// Applies the first rule whose suffix `word` ends with.
fn apply_rules(word: &str, rules: &[Rule<'_>]) -> String {
    for (suffix, replacement, condition) in rules {
        if let Some(stem) = word.strip_suffix(suffix) {
            return if condition(stem) {
                format!("{stem}{replacement}")
            } else {
                word.to_owned()
            };
        }
    }
    word.to_owned()
}

fn always(_: &str) -> bool {
    true
}

fn step1a(word: &str) -> String {
    if word.len() == 4 {
        if let Some(stem) = word.strip_suffix("ies") {
            return format!("{stem}ie");
        }
    }
    apply_rules(
        word,
        &[
            ("sses", "ss", &always),
            ("ies", "i", &always),
            ("ss", "ss", &always),
            ("s", "", &always),
        ],
    )
}

fn step1b(word: &str) -> String {
    if let Some(stem) = word.strip_suffix("ied") {
        return if word.len() == 4 {
            format!("{stem}ie")
        } else {
            format!("{stem}i")
        };
    }
    if let Some(stem) = word.strip_suffix("eed") {
        return if measure(stem) > 0 {
            format!("{stem}ee")
        } else {
            word.to_owned()
        };
    }
    let Some(stem) = ["ed", "ing"]
        .iter()
        .filter_map(|s| word.strip_suffix(s))
        .find(|stem| contains_vowel(stem))
    else {
        return word.to_owned();
    };
    for (suffix, replacement) in [("at", "ate"), ("bl", "ble"), ("iz", "ize")] {
        if let Some(base) = stem.strip_suffix(suffix) {
            return format!("{base}{replacement}");
        }
    }
    if ends_double_consonant(stem) {
        let last = stem.as_bytes()[stem.len() - 1];
        return if matches!(last, b'l' | b's' | b'z') {
            stem.to_owned()
        } else {
            stem[..stem.len() - 1].to_owned()
        };
    }
    if measure(stem) == 1 && ends_cvc(stem) {
        format!("{stem}e")
    } else {
        stem.to_owned()
    }
}

fn step1c(word: &str) -> String {
    let condition = |stem: &str| stem.len() > 1 && is_consonant(stem.as_bytes(), stem.len() - 1);
    apply_rules(word, &[("y", "i", &condition)])
}

fn step2(word: &str) -> String {
    if let Some(stem) = word.strip_suffix("alli") {
        if positive_measure(stem) {
            return step2(&format!("{stem}al"));
        }
    }
    let logi = |_: &str| positive_measure(&word[..word.len() - 3]);
    apply_rules(
        word,
        &[
            ("ational", "ate", &positive_measure),
            ("tional", "tion", &positive_measure),
            ("enci", "ence", &positive_measure),
            ("anci", "ance", &positive_measure),
            ("izer", "ize", &positive_measure),
            ("bli", "ble", &positive_measure),
            ("alli", "al", &positive_measure),
            ("entli", "ent", &positive_measure),
            ("eli", "e", &positive_measure),
            ("ousli", "ous", &positive_measure),
            ("ization", "ize", &positive_measure),
            ("ation", "ate", &positive_measure),
            ("ator", "ate", &positive_measure),
            ("alism", "al", &positive_measure),
            ("iveness", "ive", &positive_measure),
            ("fulness", "ful", &positive_measure),
            ("ousness", "ous", &positive_measure),
            ("aliti", "al", &positive_measure),
            ("iviti", "ive", &positive_measure),
            ("biliti", "ble", &positive_measure),
            ("fulli", "ful", &positive_measure),
            ("logi", "log", &logi),
        ],
    )
}

fn step3(word: &str) -> String {
    apply_rules(
        word,
        &[
            ("icate", "ic", &positive_measure),
            ("ative", "", &positive_measure),
            ("alize", "al", &positive_measure),
            ("iciti", "ic", &positive_measure),
            ("ical", "ic", &positive_measure),
            ("ful", "", &positive_measure),
            ("ness", "", &positive_measure),
        ],
    )
}

fn step4(word: &str) -> String {
    let ion = |stem: &str| measure(stem) > 1 && (stem.ends_with('s') || stem.ends_with('t'));
    apply_rules(
        word,
        &[
            ("al", "", &measure_gt_1),
            ("ance", "", &measure_gt_1),
            ("ence", "", &measure_gt_1),
            ("er", "", &measure_gt_1),
            ("ic", "", &measure_gt_1),
            ("able", "", &measure_gt_1),
            ("ible", "", &measure_gt_1),
            ("ant", "", &measure_gt_1),
            ("ement", "", &measure_gt_1),
            ("ment", "", &measure_gt_1),
            ("ent", "", &measure_gt_1),
            ("ion", "", &ion),
            ("ou", "", &measure_gt_1),
            ("ism", "", &measure_gt_1),
            ("ate", "", &measure_gt_1),
            ("iti", "", &measure_gt_1),
            ("ous", "", &measure_gt_1),
            ("ive", "", &measure_gt_1),
            ("ize", "", &measure_gt_1),
        ],
    )
}

fn step5a(word: &str) -> String {
    if let Some(stem) = word.strip_suffix('e') {
        let m = measure(stem);
        if m > 1 || (m == 1 && !ends_cvc(stem)) {
            return stem.to_owned();
        }
    }
    word.to_owned()
}

fn step5b(word: &str) -> String {
    let condition = |_: &str| measure(&word[..word.len() - 1]) > 1;
    apply_rules(word, &[("ll", "l", &condition)])
}

/// The Porter stem of a lowercase ASCII word.
pub(crate) fn stem(word: &str) -> String {
    let word = word.to_ascii_lowercase();
    if let Some((_, s)) = IRREGULAR.iter().find(|(w, _)| *w == word) {
        return (*s).to_owned();
    }
    if word.len() <= 2 {
        return word;
    }
    let mut s = step1a(&word);
    s = step1b(&s);
    s = step1c(&s);
    s = step2(&s);
    s = step3(&s);
    s = step4(&s);
    s = step5a(&s);
    step5b(&s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classic_porter_examples() {
        for (word, expected) in [
            ("caresses", "caress"),
            ("ponies", "poni"),
            ("ties", "tie"),
            ("cats", "cat"),
            ("feed", "feed"),
            ("agreed", "agre"),
            ("plastered", "plaster"),
            ("motoring", "motor"),
            ("sing", "sing"),
            ("conflated", "conflat"),
            ("hopping", "hop"),
            ("falling", "fall"),
            ("filing", "file"),
            ("happy", "happi"),
            ("relational", "relat"),
            ("generalization", "gener"),
            ("electrical", "electr"),
            ("adjustment", "adjust"),
            ("controll", "control"),
            ("dying", "die"),
            ("skies", "sky"),
        ] {
            assert_eq!(stem(word), expected, "{word}");
        }
    }

    /// Values produced by NLTK 3.10's `PorterStemmer` and `rouge_score` with
    /// ADK's tokenizer; see `tests/fixtures/README.md`.
    #[test]
    fn matches_python_golden_values() {
        let golden: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/rouge_golden.json")).unwrap();
        let mut stems = 0;
        for pair in golden["stems"].as_array().unwrap() {
            let (word, expected) = (pair[0].as_str().unwrap(), pair[1].as_str().unwrap());
            assert_eq!(stem(word), expected, "stem of {word:?}");
            stems += 1;
        }
        assert!(stems > 3000);
        for case in golden["rouge"].as_array().unwrap() {
            let (candidate, reference) = (case[0].as_str().unwrap(), case[1].as_str().unwrap());
            let tokens: Vec<String> = serde_json::from_value(case[3].clone()).unwrap();
            assert_eq!(tokenize(candidate), tokens, "tokens of {candidate:?}");
            let expected = case[2].as_f64().unwrap();
            let actual = rouge1(candidate, reference).fmeasure;
            assert!(
                (actual - expected).abs() < 1e-9,
                "{candidate:?}: {actual} != {expected}"
            );
        }
    }

    #[test]
    fn rouge_scores() {
        let s = rouge1("the cat sat", "the cat sat");
        assert_eq!(s.fmeasure, 1.0);
        assert_eq!(rouge1("", "anything").fmeasure, 0.0);
        let s = rouge1("the cat", "the cat sat on the mat");
        assert!((s.precision - 1.0).abs() < 1e-12);
        assert!((s.recall - 2.0 / 6.0).abs() < 1e-12);
    }
}
