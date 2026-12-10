//! What a code phrase owes its file's language: Python's `True` and block
//! colon, the C family's `&&` and `if (`, and each language's comment marker.
//!
//! Words are spelled before code mode joins names, so `x and y` is `x && y`
//! rather than one name; a line is shaped after, so `def get user` becomes
//! `def get_user():` rather than splitting the name.

use super::code_dictation::{
    Token, comment_start, horizontal_gap, marker_start, quoted_tokens, tokens,
};
use super::code_language::CodeLanguage;
use super::code_mode::glued;

/// Python's statements that open a block, and so end with a colon.
const PYTHON_BLOCKS: &[&str] = &[
    "if", "elif", "else", "for", "while", "def", "class", "try", "except", "finally", "with",
];

/// Statements whose condition the C family writes in parentheses.
const CONDITIONS: &[&str] = &["if", "for", "while", "switch", "catch"];

fn is_python(language: CodeLanguage) -> bool {
    language == CodeLanguage::Python
}

/// Languages that write a condition in parentheses: `if (x)`. Go and Rust
/// do not.
fn parenthesises_conditions(language: CodeLanguage) -> bool {
    matches!(
        language,
        CodeLanguage::JavaScript | CodeLanguage::TypeScript | CodeLanguage::Java
    )
}

fn comment_marker(language: CodeLanguage) -> &'static str {
    if is_python(language) { "#" } else { "//" }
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
/// `pub(crate)` or an attribute: `#[cfg(test)] mod tests`.
fn declares_module(before: &str, language: CodeLanguage) -> bool {
    let before = before.trim_end();
    language == CodeLanguage::Rust
        && (before.is_empty()
            || before.ends_with([')', ']'])
            || before.rsplit(char::is_whitespace).next() == Some("pub"))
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
    let code_end = comment_start(text);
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

/// Shapes a line the way `language` writes it: Python's block colon and
/// `def main():`, the C family's `if (x)`, and a spaced comment marker.
pub(super) fn shape_line(text: &str, language: CodeLanguage) -> String {
    // Only the language's own marker: `this.#count` is a JavaScript field and
    // `a // b` is Python's floor division.
    let (code, comment) = text.split_at(marker_start(text, comment_marker(language)));
    let mut code = space_conditions(code.trim_end());
    if is_python(language) {
        code = python_block(&glue_string_prefixes(&code));
    } else if parenthesises_conditions(language) {
        code = parenthesise_condition(&code);
    }
    if matches!(
        language,
        CodeLanguage::JavaScript | CodeLanguage::TypeScript
    ) {
        code = space_braces(&code);
    }
    let comment = spaced_comment(comment, language);
    match (code.is_empty(), comment.is_empty()) {
        (_, true) => code,
        (true, false) => comment,
        // PEP 8 keeps two spaces before an inline comment.
        (false, false) if is_python(language) => format!("{code}  {comment}"),
        (false, false) => format!("{code} {comment}"),
    }
}

/// `if(x)` reads as a call; a statement keeps its space: `if (x)`. A member
/// is a call: `promise.catch(e)`.
fn space_conditions(code: &str) -> String {
    let words = tokens(code);
    let mut out = String::with_capacity(code.len() + 2);
    let mut cursor = 0;
    for pair in words.windows(2) {
        let [keyword, paren] = pair else { continue };
        let statement = (CONDITIONS.contains(&keyword.text) || keyword.text == "elif")
            && !code[..keyword.start].ends_with('.');
        if statement && paren.text == "(" && keyword.end == paren.start {
            out.push_str(&code[cursor..keyword.end]);
            out.push(' ');
            cursor = keyword.end;
        }
    }
    out.push_str(&code[cursor..]);
    out
}

/// Prettier's spacing inside a brace pair on one line: `{ useState }`.
fn space_braces(code: &str) -> String {
    let mut gaps = Vec::new();
    let mut opens = Vec::new();
    let mut quote = None;
    for (at, ch) in code.char_indices() {
        match quote {
            Some(open) if ch == open => quote = None,
            Some(_) => {}
            None => match ch {
                '\'' | '"' | '`' => quote = Some(ch),
                '{' => opens.push(at),
                '}' => {
                    let Some(open) = opens.pop() else { continue };
                    let inside = &code[open + 1..at];
                    if !inside.trim().is_empty() {
                        if !inside.starts_with(' ') {
                            gaps.push(open + 1);
                        }
                        if !inside.ends_with(' ') {
                            gaps.push(at);
                        }
                    }
                }
                _ => {}
            },
        }
    }
    gaps.sort_unstable();
    let mut out = String::with_capacity(code.len() + gaps.len());
    let mut cursor = 0;
    for gap in gaps {
        out.push_str(&code[cursor..gap]);
        out.push(' ');
        cursor = gap;
    }
    out.push_str(&code[cursor..]);
    out
}

/// Python's string prefixes belong to the string: `f"hello"`, `rb'\d'`.
const STRING_PREFIXES: &[&str] = &["f", "r", "b", "u", "rb", "br", "fr", "rf"];

fn glue_string_prefixes(code: &str) -> String {
    let mut out = String::with_capacity(code.len());
    let mut quote = None;
    for ch in code.chars() {
        match quote {
            Some(open) if ch == open => quote = None,
            Some(_) => {}
            None if matches!(ch, '\'' | '"') => {
                quote = Some(ch);
                let before = out.trim_end_matches(' ');
                let word_start = before
                    .char_indices()
                    .rev()
                    .find(|(_, ch)| !(ch.is_alphanumeric() || *ch == '_'))
                    .map_or(0, |(at, ch)| at + ch.len_utf8());
                let prefix = &before[word_start..];
                if before.len() < out.len()
                    && STRING_PREFIXES.contains(&prefix.to_ascii_lowercase().as_str())
                {
                    out.truncate(before.len());
                }
            }
            None => {}
        }
        out.push(ch);
    }
    out
}

/// The statement keyword a line opens with, after any `}` and `else` that
/// close the block before it (`} else if`).
fn statement(words: &[Token<'_>]) -> Option<usize> {
    let start = words
        .iter()
        .position(|word| !matches!(word.text, "}" | "async"))?;
    match words.get(start) {
        Some(word)
            if word.text == "else"
                && words.get(start + 1).is_some_and(|next| next.text == "if") =>
        {
            Some(start + 1)
        }
        Some(_) => Some(start),
        None => None,
    }
}

/// Python: `else if` is `elif`, a bare `def main` takes its parentheses, and a
/// block statement ends with a colon unless the line already has one.
fn python_block(code: &str) -> String {
    let code = match code.strip_prefix("else if ") {
        Some(rest) => format!("elif {rest}"),
        None => code.to_string(),
    };
    let words = tokens(&code);
    let Some(keyword) = statement(&words) else {
        return code;
    };
    if !PYTHON_BLOCKS.contains(&words[keyword].text) {
        return code;
    }
    let mut code = code.clone();
    // The whole identifier, which may be `get_user` after code mode names it.
    if words[keyword].text == "def" {
        let name_start = words.get(keyword + 1).map_or(code.len(), |name| name.start);
        let name_len = code[name_start..]
            .find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
            .unwrap_or(code.len() - name_start);
        if name_len > 0 && matches!(code[name_start + name_len..].trim(), "" | ":") {
            code.insert_str(name_start + name_len, "()");
        }
    }
    if !has_top_level_colon(&code) {
        code.push(':');
    }
    code
}

/// A colon outside brackets and strings: a one-liner (`if x: return y`) or the
/// block colon already spoken.
fn has_top_level_colon(code: &str) -> bool {
    let mut depth = 0_i32;
    let mut quote = None;
    for ch in code.chars() {
        match quote {
            Some(open) if ch == open => quote = None,
            Some(_) => {}
            None => match ch {
                '\'' | '"' | '`' => quote = Some(ch),
                '(' | '[' | '{' => depth += 1,
                ')' | ']' | '}' => depth -= 1,
                ':' if depth <= 0 => return true,
                _ => {}
            },
        }
    }
    false
}

/// The C family: "if x triple equals y" is `if (x === y)`, keeping a trailing
/// `{` outside the parentheses.
fn parenthesise_condition(code: &str) -> String {
    let words = tokens(code);
    let Some(keyword) = statement(&words) else {
        return code.to_string();
    };
    let (Some(first), Some(last)) = (words.get(keyword + 1), words.last()) else {
        return code.to_string();
    };
    if !CONDITIONS.contains(&words[keyword].text) || matches!(first.text, "(" | "{") {
        return code.to_string();
    }
    let brace = last.text == "{" && words.len() > keyword + 2;
    let end = if brace { last.start } else { code.len() };
    let condition = code[first.start..end].trim_end();
    let tail = if brace { " {" } else { "" };
    format!("{}({condition}){tail}", &code[..first.start])
}

/// The comment with one space after its marker: `# fix this`, `// fix this`.
/// Repeated marks stay together (`## Usage`), and a `!` is part of the marker
/// (`#!/usr/bin/env python`, Rust's `//!`).
fn spaced_comment(comment: &str, language: CodeLanguage) -> String {
    let marker = comment_marker(language);
    let Some(rest) = comment.strip_prefix(marker) else {
        return comment.to_string();
    };
    let body = rest.trim_start_matches(&marker[..1]);
    if body.starts_with('!') {
        return comment.to_string();
    }
    let marks = &rest[..rest.len() - body.len()];
    match body.trim_start() {
        "" => format!("{marker}{marks}"),
        body => format!("{marker}{marks} {body}"),
    }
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
    fn python_blocks_end_with_one_colon() {
        assert_eq!(shape_line("if x > 10", Python), "if x > 10:");
        assert_eq!(shape_line("if x > 10:", Python), "if x > 10:");
        assert_eq!(shape_line("if x: return y", Python), "if x: return y");
        assert_eq!(shape_line("def f(x: int)", Python), "def f(x: int):");
        assert_eq!(shape_line("def main", Python), "def main():");
        assert_eq!(shape_line("else if x", Python), "elif x:");
        assert_eq!(shape_line("x = 1", Python), "x = 1");
    }

    #[test]
    fn a_colon_goes_before_an_inline_comment() {
        assert_eq!(shape_line("if x #check", Python), "if x:  # check");
        assert_eq!(shape_line("x = 1 #default", Python), "x = 1  # default");
        assert_eq!(shape_line("#todo", Python), "# todo");
    }

    #[test]
    fn the_c_family_parenthesises_a_condition() {
        assert_eq!(shape_line("if x === y", JavaScript), "if (x === y)");
        assert_eq!(shape_line("if(x === y) {", JavaScript), "if (x === y) {");
        assert_eq!(
            shape_line("} else if x < 0 {", JavaScript),
            "} else if (x < 0) {"
        );
        assert_eq!(
            shape_line("for const item of items", JavaScript),
            "for (const item of items)"
        );
        assert_eq!(shape_line("x = 1 //note", JavaScript), "x = 1 // note");
    }

    #[test]
    fn a_member_is_not_a_statement() {
        assert_eq!(
            shape_line("promise.catch(e)", JavaScript),
            "promise.catch(e)"
        );
        assert_eq!(spell_words("x.not", JavaScript), "x.not");
    }

    #[test]
    fn javascript_spaces_the_inside_of_braces() {
        assert_eq!(
            shape_line("import {useState} from 'react'", JavaScript),
            "import { useState } from 'react'"
        );
        assert_eq!(shape_line("x = {a: {b}}", JavaScript), "x = { a: { b } }");
        assert_eq!(shape_line("x = {}", JavaScript), "x = {}");
        assert_eq!(shape_line("s = '{a}'", JavaScript), "s = '{a}'");
        assert_eq!(
            shape_line("use std::{fmt, io};", Rust),
            "use std::{fmt, io};"
        );
    }

    #[test]
    fn python_string_prefixes_join_the_string() {
        assert_eq!(
            shape_line("x = f \"hi {name}\"", Python),
            "x = f\"hi {name}\""
        );
        assert_eq!(shape_line("x = rb '\\d'", Python), "x = rb'\\d'");
        assert_eq!(shape_line("x = elif \"a\"", Python), "x = elif \"a\"");
        assert_eq!(
            shape_line("x = 'a' if f else 'b'", Python),
            "x = 'a' if f else 'b'"
        );
        assert_eq!(shape_line("x = naïf \"a\"", Python), "x = naïf \"a\"");
        assert_eq!(shape_line("x = é f \"a\"", Python), "x = é f\"a\"");
    }

    #[test]
    fn markers_and_instructions_are_left_alone() {
        assert_eq!(
            shape_line("#!/usr/bin/env python", Python),
            "#!/usr/bin/env python"
        );
        assert_eq!(shape_line("//! Crate docs", Rust), "//! Crate docs");
        assert_eq!(
            open_comment("comment out the line above", Python),
            "comment out the line above"
        );
        assert_eq!(shape_line("if {", JavaScript), "if {");
    }
}
