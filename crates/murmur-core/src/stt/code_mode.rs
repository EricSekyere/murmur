//! What code mode adds to developer dictation: plain words become one name in
//! the file's style, and "literally" keeps the next word as spoken.

use crate::command::{CaseStyle, format_identifier};

use super::code_dictation::{horizontal_gap, quoted_tokens, tokens};
use super::code_language::CodeLanguage;
use super::code_layout::python_soft_keyword;
use super::language_rules::comment_boundary;

const ESCAPE: &str = "literally";

/// Starts the placeholder for an escaped word while the pipeline runs.
const HELD: &str = "murmurheld";

/// Words held out of the pipeline, in order, until [`HeldWords::restore`].
/// A placeholder is the marker, an index and `x`: it carries a digit, so it is
/// never a plain word, a number word or a spoken symbol, and nothing rewrites
/// or joins it. Each use has its own marker, so placeholders never collide.
pub(super) struct HeldWords {
    marker: &'static str,
    words: Vec<String>,
}

/// Replaces each "literally <word>" with a placeholder that the pipeline
/// passes through untouched.
pub(super) fn hold_literals(text: &str) -> (String, HeldWords) {
    let words = tokens(text);
    let mut out = String::with_capacity(text.len());
    let mut held = HeldWords::new(HELD);
    let mut cursor = 0;
    let mut i = 0;
    while let [escape, word, ..] = &words[i..] {
        let escaped = escape.text.eq_ignore_ascii_case(ESCAPE)
            && word.text.starts_with(char::is_alphanumeric)
            && horizontal_gap(&text[escape.end..word.start]);
        if escaped {
            out.push_str(&text[cursor..escape.start]);
            out.push_str(&held.hold(word.text));
            cursor = word.end;
        }
        i += if escaped { 2 } else { 1 };
    }
    out.push_str(&text[cursor..]);
    (out, held)
}

pub(super) fn is_held(word: &str) -> bool {
    word.starts_with(HELD)
}

impl HeldWords {
    pub(super) fn new(marker: &'static str) -> Self {
        Self {
            marker,
            words: Vec::new(),
        }
    }

    /// The placeholder that stands in for `words` until restored.
    pub(super) fn hold(&mut self, words: &str) -> String {
        let placeholder = format!("{}{}x", self.marker, self.words.len());
        self.words.push(words.to_string());
        placeholder
    }

    pub(super) fn restore(&self, text: &str) -> String {
        let mut out = String::with_capacity(text.len());
        let mut cursor = 0;
        for word in tokens(text) {
            let held = word
                .text
                .strip_prefix(self.marker)
                .and_then(|rest| rest.strip_suffix('x'))
                .and_then(|index| index.parse::<usize>().ok())
                .and_then(|index| self.words.get(index));
            if let Some(held) = held {
                out.push_str(&text[cursor..word.start]);
                out.push_str(held);
                cursor = word.end;
            }
        }
        out.push_str(&text[cursor..]);
        out
    }
}

/// Joins each run of two or more plain words into one name in the language's
/// style: "max size equals ten" is `max_size = 10` in Python and
/// `maxSize = 10` in JavaScript. After a keyword that names a type, even one
/// word is a type name: `class User`. Keywords, and words in a string or
/// comment, stay apart.
pub(super) fn name_words(text: &str, language: CodeLanguage) -> String {
    let words = tokens(text);
    let code_end = comment_boundary(text, language);
    let quoted = quoted_tokens(&words, code_end);
    let plain = |i: usize| {
        let word = &words[i];
        let before = &text[..word.start];
        // A member may share a keyword's spelling: `items.forEach`.
        let member = before.ends_with('.');
        word.start < code_end
            && !quoted[i]
            && word.text.bytes().all(|byte| byte.is_ascii_lowercase())
            && (member || !language.is_reserved(word.text))
            && !python_soft_keyword(text, &words, i, language)
            && !glued(before, &text[word.end..])
    };
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < words.len() {
        let mut end = i;
        while end < words.len()
            && plain(end)
            && (end == i || horizontal_gap(&text[words[end - 1].end..words[end].start]))
        {
            end += 1;
        }
        let type_name = i > 0 && {
            let previous = &words[i - 1];
            let gap = &text[previous.end..words[i].start];
            language.introduces_type(previous.text)
                && (horizontal_gap(gap) || (previous.text == "@" && gap.is_empty()))
        };
        if end - i > 1 || (end > i && type_name) {
            let style = if type_name {
                CaseStyle::Pascal
            } else {
                language.name_style()
            };
            let span = words[i].start..words[end - 1].end;
            out.push_str(&text[cursor..span.start]);
            out.push_str(&format_identifier(&text[span.clone()], style));
            cursor = span.end;
        }
        i = end.max(i + 1);
    }
    out.push_str(&text[cursor..]);
    out
}

/// Part of a longer identifier, as `name` is in `user_name`.
pub(super) fn glued(before: &str, after: &str) -> bool {
    before.ends_with(['_', '$']) || after.starts_with(['_', '$'])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_words_come_back_where_they_were() {
        let (held, words) = hold_literals("x equals literally dot and literally comma");
        assert!(!held.contains("literally"));
        assert_eq!(words.restore(&held), "x equals dot and comma");
    }

    #[test]
    fn a_trailing_escape_holds_nothing() {
        let (held, words) = hold_literals("it was literally");
        assert_eq!(held, "it was literally");
        assert_eq!(words.restore(&held), "it was literally");
    }

    #[test]
    fn a_word_glued_to_an_identifier_is_not_joined() {
        assert_eq!(
            name_words("user_name id", CodeLanguage::Python),
            "user_name id"
        );
    }
}
