//! Spoken numbers as digits, for phrases already known to be code.
//!
//! People say one value many ways ("one hundred and twenty", "a hundred
//! twenty", "one twenty", "one two zero"), and the speech model may already
//! have written digits; every form must land as the same literal.

use super::code_dictation::{Token, attached_to_joiner, horizontal_gap, tokens};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Word {
    Digit(u64),
    Teen(u64),
    Tens(u64),
    Scale(u64),
}

const DIGITS: [&str; 10] = [
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine",
];
const TEENS: [&str; 10] = [
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = [
    "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety",
];
const SCALES: [(&str, u64); 4] = [
    ("hundred", 100),
    ("thousand", 1_000),
    ("million", 1_000_000),
    ("billion", 1_000_000_000),
];

fn word(text: &str) -> Option<Word> {
    let lower = text.to_ascii_lowercase();
    let position = |table: &[&str]| table.iter().position(|w| *w == lower);
    if let Some(i) = position(&DIGITS) {
        return Some(Word::Digit(i as u64));
    }
    if let Some(i) = position(&TEENS) {
        return Some(Word::Teen(10 + i as u64));
    }
    if let Some(i) = position(&TENS) {
        return Some(Word::Tens(20 + 10 * i as u64));
    }
    SCALES
        .iter()
        .find(|(name, _)| *name == lower)
        .map(|(_, value)| Word::Scale(*value))
}

const IRREGULAR_ORDINALS: [&str; 7] = [
    "first", "second", "third", "fifth", "eighth", "ninth", "twelfth",
];
/// Before a lone "one", these make it the pronoun ("the one", "each one").
const DETERMINERS: [&str; 13] = [
    "the", "a", "an", "this", "that", "each", "every", "no", "any", "some", "which", "another",
    "other",
];

fn is_ordinal(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    if IRREGULAR_ORDINALS.contains(&lower.as_str()) {
        return true;
    }
    let stem = match lower.strip_suffix("ieth") {
        Some(tens) => format!("{tens}y"),
        None => lower.strip_suffix("th").unwrap_or_default().to_string(),
    };
    word(&stem).is_some()
}

/// A spoken number the words around it say is not a value: the start of an
/// ordinal ("twenty fifth") or the pronoun one ("the one", "one of them").
fn reads_as_words(
    text: &str,
    toks: &[Token<'_>],
    start: usize,
    end: usize,
    words: &[Word],
) -> bool {
    let after = toks.get(end).filter(|_| spaced(text, toks, end));
    let ordinal_at = |i| spaced(text, toks, i) && toks.get(i).is_some_and(|t| is_ordinal(t.text));
    // "one hundred and twentieth": the run stops at "and" when an ordinal follows it.
    if ordinal_at(end) || (is(after, "and") && ordinal_at(end + 1)) {
        return true;
    }
    let lone_one = words == [Word::Digit(1)] && is(toks.get(start), "one");
    let before = start
        .checked_sub(1)
        .filter(|_| spaced(text, toks, start))
        .and_then(|i| toks.get(i));
    lone_one
        && (before.is_some_and(|t| DETERMINERS.contains(&t.text.to_ascii_lowercase().as_str()))
            || is(after, "of"))
}

fn is(token: Option<&Token<'_>>, text: &str) -> bool {
    token.is_some_and(|t| t.text.eq_ignore_ascii_case(text))
}

/// Whether token `i` follows token `i - 1` across ordinary spaces on one line.
fn spaced(text: &str, toks: &[Token<'_>], i: usize) -> bool {
    i > 0 && i < toks.len() && horizontal_gap(&text[toks[i - 1].end..toks[i].start])
}

fn glued(toks: &[Token<'_>], i: usize) -> bool {
    i > 0 && i < toks.len() && toks[i - 1].end == toks[i].start
}

/// "twenty-four": a tens word, a hyphen and a digit with no spaces between.
fn hyphen_digit(toks: &[Token<'_>], hyphen: usize) -> Option<u64> {
    if toks.get(hyphen)?.text != "-" || !glued(toks, hyphen) || !glued(toks, hyphen + 1) {
        return None;
    }
    match word(toks[hyphen + 1].text)? {
        Word::Digit(d) if d > 0 => Some(d),
        _ => None,
    }
}

/// A run of number words ending before token `end`; `digits` is `None` when
/// the words do not form a number, so the run is left exactly as spoken.
struct Run {
    end: usize,
    digits: Option<String>,
}

/// Rendered with scale words as arithmetic ("one hundred twenty" = 120), and
/// without them as concatenated chunks, which is how people read numbers
/// aloud ("one twenty", "nineteen eighty four", "four oh four").
fn render(words: &[Word]) -> Option<String> {
    if words.iter().any(|w| matches!(w, Word::Scale(_))) {
        return scaled(words).map(|n| n.to_string());
    }
    let mut out = String::new();
    let mut i = 0;
    while i < words.len() {
        match (words[i], words.get(i + 1)) {
            (Word::Tens(t), Some(Word::Digit(d))) if *d > 0 => {
                out.push_str(&(t + d).to_string());
                i += 2;
            }
            (Word::Digit(v) | Word::Teen(v) | Word::Tens(v), _) => {
                out.push_str(&v.to_string());
                i += 1;
            }
            (Word::Scale(_), _) => return None,
        }
    }
    Some(out)
}

fn scaled(words: &[Word]) -> Option<u64> {
    let (mut total, mut group) = (0u64, 0u64);
    let mut last: Option<Word> = None;
    for &w in words {
        let after_value = matches!(last, Some(Word::Digit(_) | Word::Teen(_)));
        match w {
            Word::Digit(d) if !after_value => group = group.checked_add(d)?,
            Word::Teen(v) | Word::Tens(v)
                if !after_value && !matches!(last, Some(Word::Tens(_))) =>
            {
                group = group.checked_add(v)?;
            }
            Word::Scale(100) => group = group.max(1).checked_mul(100)?,
            Word::Scale(scale) => {
                total = total.checked_add(group.max(1).checked_mul(scale)?)?;
                group = 0;
            }
            _ => return None,
        }
        last = Some(w);
    }
    total.checked_add(group)
}

fn number_at(text: &str, toks: &[Token<'_>], start: usize) -> Option<Run> {
    let negative = is(toks.get(start), "negative");
    let mut j = start + usize::from(negative);
    if negative && !spaced(text, toks, j) {
        return None;
    }
    let mut words = Vec::new();
    // "a hundred" means one hundred; any other "a" is just the article.
    if is(toks.get(j), "a")
        && spaced(text, toks, j + 1)
        && matches!(
            toks.get(j + 1).and_then(|t| word(t.text)),
            Some(Word::Scale(_))
        )
    {
        words.push(Word::Digit(1));
        j += 1;
    }
    let end = collect_words(text, toks, j, &mut words);
    if end == j {
        return None;
    }
    let rendered = render(&words).filter(|_| !reads_as_words(text, toks, start, end, &words));
    let Some(rendered) = rendered else {
        return Some(Run { end, digits: None });
    };
    let (fraction, end) = fraction(text, toks, end);
    let sign = if negative { "-" } else { "" };
    Some(Run {
        end,
        digits: Some(format!("{sign}{rendered}{fraction}")),
    })
}

/// Read number words from `first` into `words`, returning the index after them.
fn collect_words(text: &str, toks: &[Token<'_>], first: usize, words: &mut Vec<Word>) -> usize {
    let mut j = first;
    while let Some(tok) = toks.get(j) {
        if j > first && !spaced(text, toks, j) {
            break;
        }
        let next = toks
            .get(j + 1)
            .filter(|_| spaced(text, toks, j + 1))
            .and_then(|t| word(t.text));
        if let Some(&last) = words.last() {
            if tok.text.eq_ignore_ascii_case("and")
                && matches!(last, Word::Scale(_))
                && next.is_some()
            {
                j += 1;
                continue;
            }
            if tok.text.eq_ignore_ascii_case("oh")
                && !matches!(last, Word::Scale(_))
                && matches!(next, Some(Word::Digit(_)))
            {
                words.push(Word::Digit(0));
                j += 1;
                continue;
            }
        }
        let Some(w) = word(tok.text) else { break };
        if let (Word::Tens(t), Some(d)) = (w, hyphen_digit(toks, j + 1)) {
            words.push(Word::Tens(t));
            words.push(Word::Digit(d));
            j += 3;
            continue;
        }
        // "foo underscore one" names an identifier, not a value.
        if attached_to_joiner(text, tok) {
            break;
        }
        words.push(w);
        j += 1;
    }
    j
}

/// "point one four" after a number: the decimal part, and the index after it.
fn fraction(text: &str, toks: &[Token<'_>], point: usize) -> (String, usize) {
    if !is(toks.get(point), "point") || !spaced(text, toks, point) {
        return (String::new(), point);
    }
    let mut decimals = String::new();
    let mut k = point + 1;
    while let Some(Word::Digit(d)) = toks
        .get(k)
        .filter(|_| spaced(text, toks, k))
        .and_then(|t| word(t.text))
    {
        decimals.push_str(&d.to_string());
        k += 1;
    }
    if decimals.is_empty() {
        return (decimals, point);
    }
    (format!(".{decimals}"), k)
}

/// Whether an "and" between `before` and `after` is inside one number, as in
/// "one hundred and five", rather than joining two things.
pub(super) fn and_joins_number(before: &str, after: &str) -> bool {
    matches!(word(before), Some(Word::Scale(_)))
        && matches!(
            word(after),
            Some(Word::Digit(_) | Word::Teen(_) | Word::Tens(_))
        )
}

/// Replace every spoken number in `text` with its digits, leaving the rest
/// of the text, including its spacing and layout, untouched.
pub(super) fn to_digits(text: &str) -> String {
    let toks = tokens(text);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < toks.len() {
        match number_at(text, &toks, i) {
            Some(run) => {
                if let Some(digits) = run.digits {
                    out.push_str(&text[cursor..toks[i].start]);
                    out.push_str(&digits);
                    cursor = toks[run.end - 1].end;
                }
                i = run.end;
            }
            None => i += 1,
        }
    }
    out.push_str(&text[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_way_of_saying_one_twenty_is_one_number() {
        for spoken in [
            "120",
            "one hundred twenty",
            "one hundred and twenty",
            "a hundred twenty",
            "a hundred and twenty",
            "one twenty",
            "one two zero",
        ] {
            assert_eq!(to_digits(spoken), "120", "{spoken}");
        }
    }

    #[test]
    fn forms_people_read_aloud() {
        for (spoken, digits) in [
            ("zero", "0"),
            ("thirteen", "13"),
            ("twenty-four", "24"),
            ("twenty four", "24"),
            ("nineteen eighty four", "1984"),
            ("twenty twenty four", "2024"),
            ("four oh four", "404"),
            ("nineteen hundred eighty four", "1984"),
            ("two thousand five hundred", "2500"),
            ("twelve hundred", "1200"),
            ("one million two hundred thousand", "1200000"),
            ("three point one four", "3.14"),
            ("negative five", "-5"),
            ("zero zero seven", "007"),
        ] {
            assert_eq!(to_digits(spoken), digits, "{spoken}");
        }
    }

    #[test]
    fn words_that_only_sometimes_mean_numbers_stay_words() {
        for text in [
            "a value",
            "oh no",
            "this and that",
            "point taken",
            "negative",
            "foo_one",
            "foo.one",
        ] {
            assert_eq!(to_digits(text), text, "{text}");
        }
        assert_eq!(to_digits("one and two"), "1 and 2");
        assert_eq!(to_digits("x = thirteen;\ny = one"), "x = 13;\ny = 1");
    }

    #[test]
    fn ordinals_and_the_pronoun_one_stay_words() {
        for text in [
            "on the twenty fifth",
            "the third item",
            "the twentieth time",
            "one hundred and twentieth street",
            "wait one second",
            "fix the one in utils",
            "each one = x",
            "one of them",
        ] {
            assert_eq!(to_digits(text), text, "{text}");
        }
        assert_eq!(to_digits("x = one"), "x = 1");
        assert_eq!(to_digits("the one hundred"), "the 100");
    }

    #[test]
    fn an_and_after_a_scale_is_inside_the_number() {
        assert!(and_joins_number("hundred", "five"));
        assert!(and_joins_number("Thousand", "twenty"));
        assert!(!and_joins_number("five", "six"));
        assert!(!and_joins_number("hundred", "x"));
    }

    #[test]
    fn malformed_or_huge_scales_never_panic() {
        let huge = vec!["hundred"; 40].join(" ");
        assert_eq!(to_digits(&huge), huge);
        assert_eq!(to_digits("one two hundred"), "one two hundred");
    }
}
