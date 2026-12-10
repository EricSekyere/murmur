//! The slots of a phrase said as intent, written as code on demand. Strings
//! are held as one word while the phrase is matched, so no word inside one
//! ("then", "to", "and") can end a slot.

use super::code_mode::HeldWords;
use super::spoken_numbers::and_joins_number;
use crate::command::{CaseStyle, Match, SlotValue, format_identifier};

/// Starts the placeholder for a held string.
const STRING: &str = "murmurstring";

/// `phrase` with each string held as one word: a spoken
/// "double quote go to bed double quote" or a typed `"go to bed"`.
pub(super) fn hold_strings(phrase: &str) -> (String, HeldWords) {
    let words: Vec<&str> = phrase.split_whitespace().collect();
    let mut strings = HeldWords::new(STRING);
    let mut held = Vec::with_capacity(words.len());
    let mut at = 0;
    while at < words.len() {
        let Some(end) = string_end(&words, at) else {
            held.push(words[at].to_string());
            at += 1;
            continue;
        };
        // A comma after the closing quote separates; it is not in the string.
        let closing = words[end].trim_end_matches(',');
        let after = &words[end][closing.len()..];
        let string = [&words[at..end], &[closing]].concat().join(" ");
        held.push(format!("{}{after}", strings.hold(&string)));
        at = end + 1;
    }
    (held.join(" "), strings)
}

/// The word that closes a string opening at `words[at]`, if one does.
fn string_end(words: &[&str], at: usize) -> Option<usize> {
    let bare = |word: &str| word.trim_end_matches([',', '.']).to_lowercase();
    let spoken = match bare(words[at]).as_str() {
        "double" | "single" if words.get(at + 1).is_some_and(|next| bare(next) == "quote") => {
            Some(("quote", at + 2))
        }
        "quote" => Some(("quote", at + 1)),
        "backtick" => Some(("backtick", at + 1)),
        _ => None,
    };
    if let Some((closing, from)) = spoken {
        return (from..words.len()).find(|&end| bare(words[end]) == closing);
    }
    let mark = words[at]
        .chars()
        .next()
        .filter(|ch| matches!(ch, '"' | '`'))?;
    // An even count (`"then"`) is a whole string already.
    let opens_or_closes = |word: &str| word.matches(mark).count() % 2 == 1;
    if !opens_or_closes(words[at]) {
        return None;
    }
    (at + 1..words.len()).find(|&end| opens_or_closes(words[end]))
}

/// The matched slots, written as code on demand.
pub(super) struct Slots<'a> {
    pub(super) matched: &'a Match,
    pub(super) strings: &'a HeldWords,
    pub(super) expression: &'a dyn Fn(&str) -> String,
}

impl Slots<'_> {
    /// The slot's words, strings still held, with the model's commas back.
    fn held(&self, slot: &str) -> String {
        match self.matched.slots.get(slot) {
            Some(SlotValue::Text(text)) => text
                .replace(" ,", ",")
                .trim_matches(|ch: char| ch == ',' || ch.is_whitespace())
                .to_string(),
            _ => String::new(),
        }
    }

    pub(super) fn spoken(&self, slot: &str) -> String {
        self.strings.restore(&self.held(slot))
    }

    /// The slot as code, without the "the" that natural speech puts before a
    /// name: "if the count is over ten" is about `count`.
    pub(super) fn code(&self, slot: &str) -> String {
        self.written(&without_the(&self.held(slot)))
    }

    /// A name, without the article it was said with: "the total" is `total`.
    pub(super) fn name(&self, slot: &str) -> String {
        self.written(without_article(&self.held(slot)))
    }

    pub(super) fn type_name(&self, slot: &str) -> String {
        format_identifier(without_article(&self.spoken(slot)), CaseStyle::Pascal)
    }

    /// "a and b" or "a comma b" as `a, b`.
    pub(super) fn list(&self, slot: &str) -> String {
        list_items(&self.held(slot))
            .iter()
            .map(|item| self.written(item))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// Whether the slot opens with a bracket: "print open paren x close
    /// paren" is syntax already.
    pub(super) fn opens_with_paren(&self, slot: &str) -> bool {
        let lower = self.held(slot).to_lowercase();
        lower.starts_with('(') || lower.starts_with("open paren") || lower.starts_with("paren")
    }

    /// Whether the slot was said with brackets: "function add open paren a
    /// close paren open brace" is syntax already.
    pub(super) fn has_brackets(&self, slot: &str) -> bool {
        let lower = self.held(slot).to_lowercase();
        lower.contains(['(', '{']) || lower.contains("paren") || lower.contains("brace")
    }

    fn written(&self, held: &str) -> String {
        (self.expression)(&self.strings.restore(held))
    }
}

/// Held words without "the"; a held string keeps its own.
fn without_the(held: &str) -> String {
    held.split_whitespace()
        .filter(|word| !word.eq_ignore_ascii_case("the"))
        .collect::<Vec<_>>()
        .join(" ")
}

fn without_article(spoken: &str) -> &str {
    match spoken.split_once(' ') {
        Some((article, rest)) if ["the", "a", "an"].contains(&article.to_lowercase().as_str()) => {
            rest
        }
        _ => spoken,
    }
}

/// The items of a spoken list, split at "and", "comma" or the model's comma.
/// The "and" inside "one hundred and five" is part of the number.
fn list_items(held: &str) -> Vec<String> {
    let words: Vec<&str> = held.split_whitespace().collect();
    let mut items = vec![String::new()];
    for (at, word) in words.iter().enumerate() {
        let bare = word.trim_end_matches(',');
        let separator = match bare.to_lowercase().as_str() {
            "comma" => true,
            "and" => !at
                .checked_sub(1)
                .and_then(|before| words.get(before))
                .zip(words.get(at + 1))
                .is_some_and(|(before, after)| and_joins_number(before, after)),
            _ => false,
        };
        if !separator && let Some(item) = items.last_mut() {
            if !item.is_empty() {
                item.push(' ');
            }
            item.push_str(bare);
        }
        if separator || word.ends_with(',') {
            items.push(String::new());
        }
    }
    items.retain(|item| !item.is_empty());
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn held(phrase: &str) -> (String, String) {
        let (held, strings) = hold_strings(phrase);
        let restored = strings.restore(&held);
        (held, restored)
    }

    #[test]
    fn a_string_is_held_as_one_word() {
        let (held_phrase, restored) =
            held("if name equals double quote then double quote then return");
        assert_eq!(held_phrase, "if name equals murmurstring0x then return");
        assert_eq!(
            restored,
            "if name equals double quote then double quote then return"
        );
        let (held_phrase, _) = held("set message to \"go to bed\" now");
        assert_eq!(held_phrase, "set message to murmurstring0x now");
        let (held_phrase, _) = held("call f with backtick a and b backtick, c");
        assert_eq!(held_phrase, "call f with murmurstring0x, c");
    }

    #[test]
    fn an_open_string_or_a_one_word_string_is_left_alone() {
        let (held_phrase, _) = held("print double quote hello");
        assert_eq!(held_phrase, "print double quote hello");
        let (held_phrase, _) = held("if name is \"then\" then return");
        assert_eq!(held_phrase, "if name is \"then\" then return");
    }

    #[test]
    fn a_list_splits_between_items_not_inside_numbers() {
        assert_eq!(list_items("a, b comma c"), ["a", "b", "c"]);
        assert_eq!(
            list_items("one hundred and five and x"),
            ["one hundred and five", "x"]
        );
        assert_eq!(list_items("murmurstring0x and x"), ["murmurstring0x", "x"]);
    }

    #[test]
    fn the_is_dropped_but_a_held_string_keeps_its_own() {
        assert_eq!(
            without_the("the count and murmurstring0x"),
            "count and murmurstring0x"
        );
        assert_eq!(without_article("the total"), "total");
        assert_eq!(without_article("a"), "a");
    }
}
