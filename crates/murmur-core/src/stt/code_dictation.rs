//! Layout-aware token handling for developer dictation.

use std::collections::HashMap;

use crate::command::{CaseStyle, format_identifier};

use super::code_mode;

pub(super) struct Token<'a> {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: &'a str,
}

pub(super) fn tokens(text: &str) -> Vec<Token<'_>> {
    let mut result = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        if ch.is_whitespace() {
            continue;
        }
        let mut end = start + ch.len_utf8();
        if ch.is_alphanumeric() {
            while let Some((offset, next)) = chars.next_if(|(_, c)| c.is_alphanumeric()) {
                end = offset + next.len_utf8();
            }
        }
        result.push(Token {
            start,
            end,
            text: &text[start..end],
        });
    }
    result
}

fn is_layout(ch: char) -> bool {
    matches!(ch, '\n' | '\r' | '\t')
}

pub(super) fn horizontal_gap(text: &str) -> bool {
    !text.is_empty() && text.chars().all(|c| c.is_whitespace() && !is_layout(c))
}

fn is_joiner(ch: char) -> bool {
    matches!(ch, '_' | '-' | '/' | '\\' | '.' | ':' | '?')
}

fn joined_before(text: &str, token: &Token<'_>) -> bool {
    text[..token.start]
        .chars()
        .next_back()
        .is_some_and(is_joiner)
}

fn joined_after(text: &str, token: &Token<'_>) -> bool {
    let tail = &text[token.end..];
    // A sentence-ending dot/colon/question mark is punctuation, not a member access.
    tail.starts_with(['_', '-', '/', '\\'])
        || (tail.starts_with(['.', ':', '?'])
            && tail
                .trim_start_matches(is_joiner)
                .starts_with(char::is_alphanumeric))
}

pub(super) fn attached_to_joiner(text: &str, token: &Token<'_>) -> bool {
    joined_before(text, token) || joined_after(text, token)
}

pub(super) fn map_layout(text: &str, transform: impl Fn(&str) -> String) -> String {
    let mut out = String::with_capacity(text.len());
    for segment in text.split_inclusive(is_layout) {
        let content = segment.trim_end_matches(is_layout);
        out.push_str(&transform(content));
        out.push_str(&segment[content.len()..]);
    }
    out
}

/// Corrects the spelling of tech terms. In a code phrase only corrections that
/// are code themselves apply, and none inside a string, so `fetch(url)`,
/// `import django` and `'react'` keep their spelling; a comment is prose and
/// gets every correction.
pub(super) fn correct_terms(text: &str, terms: &HashMap<String, &str>, code: bool) -> String {
    let words = tokens(text);
    let code_end = if code { comment_start(text) } else { 0 };
    let quoted = quoted_tokens(&words, code_end);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < words.len() {
        let hit = (1..=3).rev().find_map(|count| {
            let window = words.get(i..i + count)?;
            if window.iter().any(|word| attached_to_joiner(text, word))
                || quoted[i..i + count].contains(&true)
                || !window
                    .windows(2)
                    .all(|pair| horizontal_gap(&text[pair[0].end..pair[1].start]))
            {
                return None;
            }
            let key = window
                .iter()
                .map(|w| w.text.to_lowercase())
                .collect::<Vec<_>>()
                .join(" ");
            let replacement = *terms.get(&key)?;
            let keep = (window[0].start < code_end && !is_code_spelling(&key, replacement))
                || (key == replacement && opens_sentence(text, &window[0]));
            (!keep).then_some((count, replacement))
        });
        if let Some((count, replacement)) = hit {
            out.push_str(&text[cursor..words[i].start]);
            out.push_str(replacement);
            cursor = words[i + count - 1].end;
            i += count;
        } else {
            i += 1;
        }
    }
    out.push_str(&text[cursor..]);
    out
}

/// Which tokens before `end` sit inside a string literal.
pub(super) fn quoted_tokens(words: &[Token<'_>], end: usize) -> Vec<bool> {
    let mut open: Option<&str> = None;
    let mut previous: Option<&Token<'_>> = None;
    words
        .iter()
        .map(|word| {
            // `\"` inside a string is a quote character, not the closing one.
            let escaped = previous.is_some_and(|prev| prev.text == "\\" && prev.end == word.start);
            previous = Some(word);
            (word, escaped)
        })
        .map(|(word, escaped)| match open {
            _ if word.start >= end => false,
            Some(quote) if word.text == quote && !escaped => {
                open = None;
                false
            }
            Some(_) => true,
            None => {
                if matches!(word.text, "'" | "\"" | "`") {
                    open = Some(word.text);
                }
                false
            }
        })
        .collect()
}

/// A correction that is code itself: a lowercase spelling (`null`, `async`) or
/// spoken words joined into one identifier (`use state` to `useState`).
fn is_code_spelling(key: &str, replacement: &str) -> bool {
    !replacement.chars().any(char::is_uppercase)
        || (key.contains(' ')
            && replacement.starts_with(char::is_lowercase)
            && !replacement.contains(' '))
}

/// A capitalised word opening a sentence: "Await the result" keeps its capital
/// even though `await` is spelled lowercase.
fn opens_sentence(text: &str, word: &Token<'_>) -> bool {
    let before = text[..word.start].trim_end();
    (before.is_empty() || before.ends_with(['.', '!', '?']))
        && word.text.starts_with(char::is_uppercase)
}

fn case_style(word: &str) -> Option<CaseStyle> {
    match word.to_ascii_lowercase().as_str() {
        "camel" => Some(CaseStyle::Camel),
        "snake" => Some(CaseStyle::Snake),
        "pascal" => Some(CaseStyle::Pascal),
        "kebab" => Some(CaseStyle::Kebab),
        "upper" => Some(CaseStyle::Constant),
        _ => None,
    }
}

/// Stop words that open names: `isValid`, `onClick`, `toString`, `forEach`.
const NAME_OPENERS: &[&str] = &["is", "on", "to", "for", "with", "from"];

/// The words a casing keyword formats. In a code phrase the name may open with
/// one of [`NAME_OPENERS`] ("camel is valid equals true"); in a sentence that
/// would turn "the upper or southern side" into a constant.
fn case_words(
    text: &str,
    words: &[Token<'_>],
    keyword: usize,
    stop_words: &[&str],
    code: bool,
) -> std::ops::Range<usize> {
    let mut start = keyword + 1;
    if words.get(start).is_some_and(|word| {
        word.text.eq_ignore_ascii_case("case")
            && horizontal_gap(&text[words[keyword].end..word.start])
    }) {
        start += 1;
    }
    let joins = |at: usize| {
        words.get(at).is_some_and(|word| {
            word.text.chars().all(char::is_alphanumeric)
                && horizontal_gap(&text[words[at - 1].end..word.start])
                && case_style(word.text).is_none()
                && !code_mode::is_held(word.text)
        })
    };
    let lower = |at: usize| words[at].text.to_ascii_lowercase();
    let stop = |at: usize| stop_words.contains(&lower(at).as_str());
    let mut end = start;
    if code
        && joins(end)
        && NAME_OPENERS.contains(&lower(end).as_str())
        && joins(end + 1)
        && !stop(end + 1)
    {
        end += 1;
    }
    while joins(end) && !stop(end) {
        end += 1;
    }
    start..end
}

/// The casing a keyword at `token` asks for. After a member-access dot it
/// names the member ("items dot camel for each" is `items.forEach`); joined
/// any other way it is part of a name ("foo underscore snake" is `foo_snake`).
fn casing_keyword(text: &str, token: &Token<'_>) -> Option<CaseStyle> {
    let member = text[..token.start].ends_with('.');
    let attached = joined_after(text, token) || (joined_before(text, token) && !member);
    case_style(token.text).filter(|_| !attached && !after_determiner(text, token))
}

/// Words that introduce a noun: "the upper floor", "a camel driver" and "the
/// snake case style" use the casing words as English, never as commands.
const DETERMINERS: &[&str] = &[
    "the", "a", "an", "this", "that", "these", "those", "my", "your", "his", "her", "its", "our",
    "their",
];

fn after_determiner(text: &str, token: &Token<'_>) -> bool {
    let before = &text[..token.start];
    let word_end = before.trim_end_matches(' ');
    word_end.len() < before.len()
        && word_end
            .rsplit(|ch: char| !ch.is_alphanumeric())
            .next()
            .is_some_and(|word| {
                DETERMINERS
                    .iter()
                    .any(|determiner| determiner.eq_ignore_ascii_case(word))
            })
}

/// Whether a casing keyword in `text` would reshape a name. A single word
/// under camel, snake or kebab comes out as spoken, so "famous snake killers"
/// is no sign of code.
pub(super) fn has_casing_run(text: &str, stop_words: &[&str]) -> bool {
    let words = tokens(text);
    (0..words.len()).any(|i| {
        casing_keyword(text, &words[i]).is_some_and(|style| {
            reshapes(style, case_words(text, &words, i, stop_words, false).len())
        })
    })
}

/// A run of two or more words, or one word to capitalise, is a name; one word
/// under camel, snake or kebab would come out as spoken, so the keyword is
/// English there.
fn reshapes(style: CaseStyle, run: usize) -> bool {
    run > 1 || (run == 1 && matches!(style, CaseStyle::Pascal | CaseStyle::Constant))
}

/// The speech model writes every phrase as a sentence. Code wants neither the
/// capital on its first word nor the closing mark; a capital inside the word
/// ("TypeScript", "API") is deliberate and kept.
pub(super) fn drop_sentence_case(text: &str) -> String {
    let body = text.trim_end();
    let body = body.strip_suffix(['.', '?', '!']).unwrap_or(body);
    let Some(first) = tokens(body).into_iter().next() else {
        return body.to_string();
    };
    let mut chars = first.text.chars();
    let titlecase = chars.next().is_some_and(char::is_uppercase) && chars.all(char::is_lowercase);
    if !titlecase {
        return body.to_string();
    }
    format!(
        "{}{}{}",
        &body[..first.start],
        first.text.to_lowercase(),
        &body[first.end..]
    )
}

/// The speech model capitalizes a spoken letter ("for I in X"), but a one-letter
/// name in code is a variable, so it is lowercased. "capital T" keeps the
/// capital, as do type parameters inside `Name<...>`; strings and comments are
/// prose and stay as spoken.
pub(super) fn spoken_letters(text: &str) -> String {
    let words = tokens(&text[..comment_start(text)]);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut generics = 0_usize;
    let mut in_string = false;
    let mut i = 0;
    while let Some(word) = words.get(i) {
        let before = &text[..word.start];
        match word.text {
            "\"" => in_string = !in_string,
            "<" if before.ends_with(char::is_alphanumeric) => generics += 1,
            ">" if !before.ends_with(['-', '=']) => generics = generics.saturating_sub(1),
            _ => {}
        }
        let capitalized = words.get(i + 1).filter(|next| {
            word.text.eq_ignore_ascii_case("capital")
                && is_letter(next.text)
                && horizontal_gap(&text[word.end..next.start])
        });
        let replacement = if in_string {
            None
        } else if let Some(letter) = capitalized {
            i += 1;
            Some((letter.end, letter.text.to_ascii_uppercase()))
        } else if generics == 0 && is_letter(word.text) {
            Some((word.end, word.text.to_ascii_lowercase()))
        } else {
            None
        };
        if let Some((end, letter)) = replacement {
            out.push_str(&text[cursor..word.start]);
            out.push_str(&letter);
            cursor = end;
        }
        i += 1;
    }
    out.push_str(&text[cursor..]);
    out
}

fn is_letter(word: &str) -> bool {
    word.len() == 1 && word.as_bytes()[0].is_ascii_alphabetic()
}

/// Where a spoken comment begins: a `#` that is not part of a word (`C#`), or
/// `//`, outside a string (`'#app'`, `'http://...'`).
pub(super) fn comment_start(text: &str) -> usize {
    marker_start(text, "#").min(marker_start(text, "//"))
}

/// Where `marker` first appears outside a string; a `#` inside a word (`C#`)
/// does not count.
pub(super) fn marker_start(text: &str, marker: &str) -> usize {
    let mut previous = None;
    for (at, ch, quoted) in string_chars(text) {
        if !quoted
            && text[at..].starts_with(marker)
            && !(marker == "#" && previous.is_some_and(char::is_alphanumeric))
        {
            return at;
        }
        previous = Some(ch);
    }
    text.len()
}

/// Each character of `text` with whether it belongs to a string literal,
/// quotes included. A backslash escapes the next character, so `"say \" hi"`
/// is one string.
pub(super) fn string_chars(text: &str) -> impl Iterator<Item = (usize, char, bool)> + '_ {
    let mut quote = None;
    let mut escaped = false;
    text.char_indices().map(move |(at, ch)| {
        let quoted = match quote {
            Some(_) if escaped => {
                escaped = false;
                true
            }
            Some(_) if ch == '\\' => {
                escaped = true;
                true
            }
            Some(open) if ch == open => {
                quote = None;
                true
            }
            Some(_) => true,
            None if matches!(ch, '\'' | '"' | '`') => {
                quote = Some(ch);
                true
            }
            None => false,
        };
        (at, ch, quoted)
    })
}

/// "def underscore underscore init" writes `def__init__`; a keyword never runs
/// into a dunder name.
pub(super) fn detach_dunder(text: &str, is_keyword: impl Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(text.len() + 1);
    let mut cursor = 0;
    for word in tokens(text) {
        if is_keyword(word.text)
            && text[word.end..].starts_with("__")
            && !joined_before(text, &word)
        {
            out.push_str(&text[cursor..word.end]);
            out.push(' ');
            cursor = word.end;
        }
    }
    out.push_str(&text[cursor..]);
    out
}

pub(super) fn apply_casing(text: &str, stop_words: &[&str], code: bool) -> String {
    let words = tokens(text);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < words.len() {
        if let Some(style) = casing_keyword(text, &words[i]) {
            let run = case_words(text, &words, i, stop_words, code);
            // In a sentence, "famous snake killers" keeps its snake.
            if !run.is_empty() && (code || reshapes(style, run.len())) {
                let end = words[run.end - 1].end;
                out.push_str(&text[cursor..words[i].start]);
                out.push_str(&format_identifier(
                    &text[words[run.start].start..end],
                    style,
                ));
                cursor = end;
                i = run.end;
                continue;
            }
        }
        i += 1;
    }
    out.push_str(&text[cursor..]);
    out
}
