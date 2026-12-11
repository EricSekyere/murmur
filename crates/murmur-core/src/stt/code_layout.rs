//! The layout a language gives a line of code: Python's block colon and
//! `def main():`, the C family's `if (x) {`, Prettier's `{ x }`, and a spaced
//! comment marker. Runs after code mode has joined names, so `def get user`
//! is already `def get_user`.

use super::code_dictation::{Token, quoted_tokens, string_chars, tokens};
use super::code_language::CodeLanguage;
use super::code_mode::glued;
use super::language_rules::{comment_boundary, comment_marker};

/// Python's statements that open a block, and so end with a colon.
const PYTHON_BLOCKS: &[&str] = &[
    "if", "elif", "else", "for", "while", "def", "class", "try", "except", "finally", "with",
];

/// Python's soft keywords, which open a block only at the start of a
/// statement: `match status:`, but `match = re.match(x)`.
const PYTHON_SOFT_BLOCKS: &[&str] = &["match", "case"];

/// Statements whose condition the C family writes in parentheses.
const CONDITIONS: &[&str] = &["if", "for", "while", "switch", "catch"];

/// Statements that can follow a condition on its own line: `if x: return y`.
const BODY_STATEMENTS: &[&str] = &["return", "break", "continue", "pass", "raise", "throw"];

/// Shapes a line the way `language` writes it.
pub(super) fn shape_line(text: &str, language: CodeLanguage) -> String {
    let (code, comment) = text.split_at(comment_boundary(text, language));
    let code = drop_comma_after_else(code.trim_end());
    let mut code = space_conditions(&code);
    match language {
        CodeLanguage::Python => code = python_block(&glue_string_prefixes(&code)),
        CodeLanguage::JavaScript | CodeLanguage::TypeScript | CodeLanguage::Java => {
            code = parenthesise_condition(&code);
        }
        CodeLanguage::Rust | CodeLanguage::Go => {}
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
        (false, false) if language == CodeLanguage::Python => format!("{code}  {comment}"),
        (false, false) => format!("{code} {comment}"),
    }
}

/// The speech model punctuates "Else, if x" as a sentence.
fn drop_comma_after_else(code: &str) -> String {
    let start = code.len() - code.trim_start_matches(['}', ' ']).len();
    match code[start..].strip_prefix("else, if ") {
        Some(rest) => format!("{}else if {rest}", &code[..start]),
        None => code.to_string(),
    }
}

/// `if(x)` reads as a call; a statement keeps its space: `if (x)`. A member
/// is a call (`promise.catch(e)`), and a string is left as written.
fn space_conditions(code: &str) -> String {
    let words = tokens(code);
    let quoted = quoted_tokens(&words, code.len());
    let mut out = String::with_capacity(code.len() + 2);
    let mut cursor = 0;
    for (i, pair) in words.windows(2).enumerate() {
        let [keyword, paren] = pair else { continue };
        let statement = (CONDITIONS.contains(&keyword.text) || keyword.text == "elif")
            && !quoted[i]
            && standalone(code, keyword);
        if statement && paren.text == "(" && keyword.end == paren.start {
            out.push_str(&code[cursor..keyword.end]);
            out.push(' ');
            cursor = keyword.end;
        }
    }
    out.push_str(&code[cursor..]);
    out
}

/// A word on its own, not a member (`promise.catch`) or part of a longer
/// name (`if_ready`, `never_throw`): the tokens split at `.` and `_`.
fn standalone(code: &str, word: &Token<'_>) -> bool {
    let before = &code[..word.start];
    !before.ends_with('.') && !glued(before, &code[word.end..])
}

/// The statement keyword a line opens with, after any `}` and `else` that
/// close the block before it (`} else if`).
fn statement(code: &str, words: &[Token<'_>]) -> Option<usize> {
    let start = words
        .iter()
        .position(|word| !matches!(word.text, "}" | "async"))?;
    let else_if =
        words[start].text == "else" && words.get(start + 1).is_some_and(|next| next.text == "if");
    let keyword = if else_if { start + 1 } else { start };
    standalone(code, &words[keyword]).then_some(keyword)
}

/// Python's `match` or `case` opening a statement, with an operand after it.
pub(super) fn python_soft_keyword(
    code: &str,
    words: &[Token<'_>],
    i: usize,
    language: CodeLanguage,
) -> bool {
    language == CodeLanguage::Python
        && PYTHON_SOFT_BLOCKS.contains(&words[i].text)
        && statement(code, words) == Some(i)
        && words.get(i + 1).is_some_and(|next| {
            // `case_` is one name.
            next.start > words[i].end
                && next
                    .text
                    .starts_with(|ch: char| ch.is_alphanumeric() || "_([{'\"".contains(ch))
        })
}

/// Python: `else if` is `elif`, a bare `def main` takes its parentheses, and a
/// block statement ends with one colon, before a body on the same line
/// (`if x: return y`).
fn python_block(code: &str) -> String {
    let code = match code.strip_prefix("else if ") {
        Some(rest) => format!("elif {rest}"),
        None => code.to_string(),
    };
    let words = tokens(&code);
    let Some(keyword) = statement(&code, &words).filter(|&keyword| {
        PYTHON_BLOCKS.contains(&words[keyword].text)
            || python_soft_keyword(&code, &words, keyword, CodeLanguage::Python)
    }) else {
        return code;
    };
    let code = if words[keyword].text == "def" {
        def_parentheses(&code, &words, keyword)
    } else {
        code.clone()
    };
    if has_top_level_colon(&code) {
        return code;
    }
    let words = tokens(&code);
    let (end, body) = condition_span(&code, &words, keyword, None);
    let rest = &code[body..];
    if rest.is_empty() {
        format!("{}:", &code[..end])
    } else {
        format!("{}: {rest}", &code[..end])
    }
}

/// `def main` is `def main()`. The whole identifier, which may be `get_user`
/// after code mode names it.
fn def_parentheses(code: &str, words: &[Token<'_>], keyword: usize) -> String {
    let name_start = words.get(keyword + 1).map_or(code.len(), |name| name.start);
    let name_len = code[name_start..]
        .find(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .unwrap_or(code.len() - name_start);
    let mut code = code.to_string();
    if name_len > 0 && matches!(code[name_start + name_len..].trim(), "" | ":") {
        code.insert_str(name_start + name_len, "()");
    }
    code
}

/// A colon outside brackets and strings: a one-liner (`if x: return y`) or the
/// block colon already spoken.
fn has_top_level_colon(code: &str) -> bool {
    let mut depth = 0_i32;
    for (_, ch, quoted) in string_chars(code) {
        match ch {
            _ if quoted => {}
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ':' if depth <= 0 => return true,
            _ => {}
        }
    }
    false
}

/// Where the condition after `words[keyword]` ends, and where the rest of the
/// line starts: at `opener` (the C family's `{`) or at a statement on the same
/// line (`if x return y`), outside brackets and strings. A comma the speech
/// model put before it ("If x, return y.") is dropped.
fn condition_span(
    code: &str,
    words: &[Token<'_>],
    keyword: usize,
    opener: Option<&str>,
) -> (usize, usize) {
    let quoted = quoted_tokens(words, code.len());
    let mut depth = 0_i32;
    for (i, word) in words.iter().enumerate().skip(keyword + 1) {
        if quoted[i] {
            continue;
        }
        match word.text {
            "(" | "[" => depth += 1,
            ")" | "]" => depth -= 1,
            text if depth == 0
                && (opener == Some(text)
                    || (i > keyword + 1
                        && BODY_STATEMENTS.contains(&text)
                        && standalone(code, word))) =>
            {
                return (end_before(code, word.start), word.start);
            }
            _ => {}
        }
    }
    (end_before(code, code.len()), code.len())
}

/// The end of `code[..at]` without trailing spaces or a model comma.
fn end_before(code: &str, at: usize) -> usize {
    let before = code[..at].trim_end();
    before.strip_suffix(',').unwrap_or(before).trim_end().len()
}

/// The C family: "if x triple equals y" is `if (x === y)`, with a block's `{`
/// and a same-line statement outside the parentheses: `if (!done) return`.
fn parenthesise_condition(code: &str) -> String {
    let words = tokens(code);
    let Some(keyword) =
        statement(code, &words).filter(|&keyword| CONDITIONS.contains(&words[keyword].text))
    else {
        return code.to_string();
    };
    let Some(first) = words.get(keyword + 1) else {
        return code.to_string();
    };
    let (end, rest) = condition_span(code, &words, keyword, Some("{"));
    let condition = code.get(first.start..end).unwrap_or_default();
    if condition.is_empty() || parenthesised(condition) {
        return code.to_string();
    }
    let rest = &code[rest..];
    let gap = if rest.is_empty() { "" } else { " " };
    format!("{}({condition}){gap}{rest}", &code[..first.start])
}

/// Whether one pair of parentheses encloses all of `condition`: `(x + y)`
/// does, `(x + y) > 0` does not.
fn parenthesised(condition: &str) -> bool {
    if !condition.starts_with('(') || !condition.ends_with(')') {
        return false;
    }
    let mut depth = 0_i32;
    for (at, ch, quoted) in string_chars(condition) {
        match ch {
            _ if quoted => {}
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return at == condition.len() - 1;
                }
            }
            _ => {}
        }
    }
    false
}

/// Prettier's spacing inside a brace pair on one line: `{ useState }`.
fn space_braces(code: &str) -> String {
    let mut gaps = Vec::new();
    let mut opens = Vec::new();
    for (at, ch, quoted) in string_chars(code) {
        match ch {
            _ if quoted => {}
            '{' => opens.push(at),
            '}' => {
                let Some(open) = opens.pop() else { continue };
                let inside = &code[open + 1..at];
                if inside.trim().is_empty() {
                    continue;
                }
                if !inside.starts_with(' ') {
                    gaps.push(open + 1);
                }
                if !inside.ends_with(' ') {
                    gaps.push(at);
                }
            }
            _ => {}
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
    let mut was_quoted = false;
    for (_, ch, quoted) in string_chars(code) {
        if quoted && !was_quoted {
            let before = out.trim_end_matches(' ');
            let word_start = before
                .char_indices()
                .rev()
                .find(|(_, ch)| !(ch.is_alphanumeric() || *ch == '_'))
                .map_or(0, |(at, ch)| at + ch.len_utf8());
            let prefix = before[word_start..].to_ascii_lowercase();
            if before.len() < out.len() && STRING_PREFIXES.contains(&prefix.as_str()) {
                out.truncate(before.len());
            }
        }
        was_quoted = quoted;
        out.push(ch);
    }
    out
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
    fn the_speech_models_commas_become_layout() {
        assert_eq!(shape_line("else, if x > 10", Python), "elif x > 10:");
        assert_eq!(
            shape_line("if x > 10, return y", Python),
            "if x > 10: return y"
        );
        assert_eq!(shape_line("else,", Python), "else:");
        assert_eq!(
            shape_line("} else, if x < 0 {", JavaScript),
            "} else if (x < 0) {"
        );
    }

    #[test]
    fn python_soft_keywords_open_blocks_only_as_statements() {
        assert_eq!(shape_line("match status", Python), "match status:");
        assert_eq!(shape_line("case _", Python), "case _:");
        assert_eq!(shape_line("case_ = 1", Python), "case_ = 1");
    }

    #[test]
    fn a_keyword_inside_a_name_is_part_of_the_name() {
        assert_eq!(shape_line("if_ready = 1", Python), "if_ready = 1");
        assert_eq!(shape_line("try_count = 0", Python), "try_count = 0");
        assert_eq!(
            shape_line("if x never_throw_down", Python),
            "if x never_throw_down:"
        );
        assert_eq!(shape_line("my_if(x)", JavaScript), "my_if(x)");
        assert_eq!(shape_line("$if(x)", JavaScript), "$if(x)");
        assert_eq!(
            shape_line("match = re.match(x)", Python),
            "match = re.match(x)"
        );
    }

    #[test]
    fn a_colon_goes_before_an_inline_comment() {
        assert_eq!(shape_line("if x #check", Python), "if x:  # check");
        assert_eq!(shape_line("x = 1 #default", Python), "x = 1  # default");
        assert_eq!(shape_line("#todo", Python), "# todo");
        assert_eq!(shape_line("x = a // b", Python), "x = a // b");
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
    fn a_condition_ends_before_its_body() {
        assert_eq!(
            shape_line("if x > 0 { return true; }", JavaScript),
            "if (x > 0) { return true; }"
        );
        assert_eq!(
            shape_line("if !done return", JavaScript),
            "if (!done) return"
        );
        assert_eq!(
            shape_line("if x > 10, return y", JavaScript),
            "if (x > 10) return y"
        );
        assert_eq!(shape_line("if (x + y) > 0", JavaScript), "if ((x + y) > 0)");
        assert_eq!(
            shape_line("if (a) && (b) {", JavaScript),
            "if ((a) && (b)) {"
        );
        assert_eq!(shape_line("if x.return {", JavaScript), "if (x.return) {");
    }

    #[test]
    fn a_member_is_not_a_statement() {
        assert_eq!(
            shape_line("promise.catch(e)", JavaScript),
            "promise.catch(e)"
        );
    }

    #[test]
    fn strings_keep_their_text() {
        assert_eq!(shape_line("x = \"if(x)\"", Python), "x = \"if(x)\"");
        assert_eq!(shape_line("s = '{a}'", JavaScript), "s = '{a}'");
        assert_eq!(
            shape_line("s = \"a \\\" {b}\" + {c}", JavaScript),
            "s = \"a \\\" {b}\" + { c }"
        );
        assert_eq!(shape_line("if x == \"a:b\"", Python), "if x == \"a:b\":");
    }

    #[test]
    fn javascript_spaces_the_inside_of_braces() {
        assert_eq!(
            shape_line("import {useState} from 'react'", JavaScript),
            "import { useState } from 'react'"
        );
        assert_eq!(shape_line("x = {a: {b}}", JavaScript), "x = { a: { b } }");
        assert_eq!(shape_line("x = {}", JavaScript), "x = {}");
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
    fn markers_are_left_alone() {
        assert_eq!(
            shape_line("#!/usr/bin/env python", Python),
            "#!/usr/bin/env python"
        );
        assert_eq!(shape_line("//! Crate docs", Rust), "//! Crate docs");
        assert_eq!(shape_line("if {", JavaScript), "if {");
    }
}
