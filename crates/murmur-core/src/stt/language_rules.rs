//! The words a code phrase spells its file's language's way: Python's
//! `True`, the C family's `&&`, a decorator's `@`, and the comment marker.
//!
//! Words are spelled before code mode joins names, so `x and y` is `x && y`
//! rather than one name. The line's layout is `code_layout`'s.

use super::code_dictation::{horizontal_gap, marker_start, quoted_tokens, tokens};
use super::code_language::CodeLanguage;
use super::code_mode::glued;

fn is_python(language: CodeLanguage) -> bool {
    language == CodeLanguage::Python
}

pub(super) fn comment_marker(language: CodeLanguage) -> &'static str {
    if is_python(language) { "#" } else { "//" }
}

/// Where a comment begins in `language`: only its own marker counts, since
/// `this.#count` is a JavaScript field and `a // b` is Python's floor division.
pub(super) fn comment_boundary(text: &str, language: CodeLanguage) -> usize {
    marker_start(text, comment_marker(language))
}

/// "comment fix this later" opens a comment, as a spoken "hash" would.
/// "comment out" is an instruction to the editor, not a comment.
pub(super) fn open_comment(text: &str, language: CodeLanguage) -> String {
    let words = tokens(text);
    match words.as_slice() {
        [first, next, ..]
            if first.text.eq_ignore_ascii_case("comment")
                && !next.text.eq_ignore_ascii_case("out")
                && horizontal_gap(&text[first.end..next.start]) =>
        {
            format!(
                "{}{} {}",
                &text[..first.start],
                comment_marker(language),
                &text[next.start..]
            )
        }
        _ => text.to_string(),
    }
}

/// A word's spelling in `language`, where it has one of its own.
fn spelling(word: &str, language: CodeLanguage) -> Option<&'static str> {
    let python = is_python(language);
    match word {
        "true" if python => Some("True"),
        "false" if python => Some("False"),
        "none" if python => Some("None"),
        // Python spells its logic as words, which are keywords already.
        "and" if !python => Some("&&"),
        "or" if !python => Some("||"),
        "not" if !python => Some("!"),
        "mod" | "modulo" => Some("%"),
        _ => None,
    }
}

/// Rust's `mod` declaring a module, which opens a line or follows `pub`,
/// `pub(crate)` or an attribute (`#[cfg(test)] mod tests`). After any other
/// operand, such as `f()` or `items[0]`, it is the remainder.
fn declares_module(before: &str, language: CodeLanguage) -> bool {
    let before = before.trim_end();
    let last_word = |text: &str| text.trim_end().rsplit(char::is_whitespace).next() == Some("pub");
    language == CodeLanguage::Rust
        && (before.is_empty()
            || last_word(before)
            || bracket_opening(before, '(', ')').is_some_and(|open| last_word(&before[..open]))
            || bracket_opening(before, '[', ']').is_some_and(|open| before[..open].ends_with('#')))
}

/// Where the bracket that `text`'s last character closes was opened.
fn bracket_opening(text: &str, open: char, close: char) -> Option<usize> {
    if !text.ends_with(close) {
        return None;
    }
    let mut depth = 0_usize;
    for (at, ch) in text.char_indices().rev() {
        if ch == close {
            depth += 1;
        } else if ch == open {
            depth -= 1;
            if depth == 0 {
                return Some(at);
            }
        }
    }
    None
}

/// A line that opens with "at" is a decorator or annotation: `@property`.
/// Code mode only, since in a sentence "at the start" is English.
pub(super) fn decorate(text: &str, language: CodeLanguage) -> String {
    if matches!(language, CodeLanguage::Go | CodeLanguage::Rust) {
        return text.to_string();
    }
    match tokens(text).as_slice() {
        [at, name, ..]
            if at.text.eq_ignore_ascii_case("at")
                && name.text.starts_with(char::is_alphabetic)
                && horizontal_gap(&text[at.end..name.start]) =>
        {
            format!("{}@{}", &text[..at.start], &text[name.start..])
        }
        _ => text.to_string(),
    }
}

/// Spells the words a language writes its own way, outside strings and
/// comments: `True` in Python, `&&` and `!done` in the C family.
pub(super) fn spell_words(text: &str, language: CodeLanguage) -> String {
    let words = tokens(text);
    let code_end = comment_boundary(text, language);
    let quoted = quoted_tokens(&words, code_end);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    for (i, word) in words.iter().enumerate() {
        let before = &text[..word.start];
        // After a dot a word is a member's name: `promise.not`, `x.none`.
        if word.start >= code_end
            || quoted[i]
            || before.ends_with('.')
            || glued(before, &text[word.end..])
            || (word.text == "mod" && declares_module(before, language))
        {
            continue;
        }
        let Some(replacement) = spelling(word.text, language) else {
            continue;
        };
        out.push_str(&text[cursor..word.start]);
        out.push_str(replacement);
        // `!` joins the word after it: `!done`.
        cursor = match words.get(i + 1) {
            Some(next) if replacement == "!" && horizontal_gap(&text[word.end..next.start]) => {
                next.start
            }
            _ => word.end,
        };
    }
    out.push_str(&text[cursor..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use CodeLanguage::{JavaScript, Python, Rust};

    #[test]
    fn python_spells_its_constants() {
        assert_eq!(spell_words("x = none", Python), "x = None");
        assert_eq!(spell_words("x = 'none'", Python), "x = 'none'");
        assert_eq!(spell_words("is_true = 1", Python), "is_true = 1");
    }

    #[test]
    fn the_c_family_spells_its_logic() {
        assert_eq!(
            spell_words("if (x and not done)", JavaScript),
            "if (x && !done)"
        );
        assert_eq!(spell_words("y = x mod 2", JavaScript), "y = x % 2");
        assert_eq!(spell_words("pub mod utils", Rust), "pub mod utils");
        assert_eq!(spell_words("mod tests {", Rust), "mod tests {");
        assert_eq!(
            spell_words("#[cfg(test)] mod tests", Rust),
            "#[cfg(test)] mod tests"
        );
        assert_eq!(spell_words("pub(crate) mod x;", Rust), "pub(crate) mod x;");
        assert_eq!(spell_words("y = x mod 2", Rust), "y = x % 2");
    }

    #[test]
    fn a_leading_at_is_a_decorator() {
        assert_eq!(decorate("at property", Python), "@property");
        assert_eq!(decorate("at app.route('/')", Python), "@app.route('/')");
        assert_eq!(decorate("look at x", Python), "look at x");
        assert_eq!(decorate("at 5", Python), "at 5");
        assert_eq!(decorate("at derive", Rust), "at derive");
    }

    #[test]
    fn a_member_is_not_spelled() {
        assert_eq!(spell_words("x.not", JavaScript), "x.not");
    }

    #[test]
    fn strings_and_comments_keep_their_words() {
        assert_eq!(
            spell_words("x = \"say \\\" none\"", Python),
            "x = \"say \\\" none\""
        );
        assert_eq!(spell_words("x = 1 # none", Python), "x = 1 # none");
        // Not comments in these languages.
        assert_eq!(
            spell_words("this.#enabled = not ready", JavaScript),
            "this.#enabled = !ready"
        );
        assert_eq!(spell_words("x = a // b or c", Python), "x = a // b or c");
    }

    #[test]
    fn rust_operators_are_not_module_declarations() {
        assert_eq!(spell_words("let x = f() mod 2", Rust), "let x = f() % 2");
        assert_eq!(
            spell_words("let y = items[0] mod 2", Rust),
            "let y = items[0] % 2"
        );
        assert_eq!(
            spell_words("pub(in crate::a) mod b;", Rust),
            "pub(in crate::a) mod b;"
        );
    }

    #[test]
    fn comment_out_is_an_instruction() {
        assert_eq!(
            open_comment("comment out the line above", Python),
            "comment out the line above"
        );
    }
}
