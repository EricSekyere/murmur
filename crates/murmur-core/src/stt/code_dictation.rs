//! Layout-aware token handling for developer dictation.

use std::collections::HashMap;

use crate::command::{CaseStyle, format_identifier};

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

pub(super) fn attached_to_joiner(text: &str, token: &Token<'_>) -> bool {
    let is_joiner = |ch| matches!(ch, '_' | '-' | '/' | '\\' | '.' | ':' | '?');
    if text[..token.start]
        .chars()
        .next_back()
        .is_some_and(is_joiner)
    {
        return true;
    }
    let tail = &text[token.end..];
    if tail.starts_with(['_', '-', '/', '\\']) {
        return true;
    }
    // A sentence-ending dot/colon/question mark is punctuation, not a member access.
    tail.starts_with(['.', ':', '?'])
        && tail
            .trim_start_matches(is_joiner)
            .starts_with(char::is_alphanumeric)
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

pub(super) fn correct_terms(text: &str, terms: &HashMap<String, &str>) -> String {
    let words = tokens(text);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < words.len() {
        let hit = (1..=3).rev().find_map(|count| {
            let window = words.get(i..i + count)?;
            if window.iter().any(|word| attached_to_joiner(text, word))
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
            terms.get(&key).map(|replacement| (count, *replacement))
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

fn case_words(
    text: &str,
    words: &[Token<'_>],
    keyword: usize,
    stop_words: &[&str],
) -> std::ops::Range<usize> {
    let mut start = keyword + 1;
    if words.get(start).is_some_and(|word| {
        word.text.eq_ignore_ascii_case("case")
            && horizontal_gap(&text[words[keyword].end..word.start])
    }) {
        start += 1;
    }
    let mut end = start;
    while let Some(word) = words.get(end) {
        if !word.text.chars().all(char::is_alphanumeric)
            || !horizontal_gap(&text[words[end - 1].end..word.start])
            || case_style(word.text).is_some()
            || stop_words.contains(&word.text.to_ascii_lowercase().as_str())
        {
            break;
        }
        end += 1;
    }
    start..end
}

/// Whether a casing keyword in `text` would format at least one word.
pub(super) fn has_casing_run(text: &str, stop_words: &[&str]) -> bool {
    let words = tokens(text);
    (0..words.len()).any(|i| {
        case_style(words[i].text).is_some()
            && !attached_to_joiner(text, &words[i])
            && !case_words(text, &words, i, stop_words).is_empty()
    })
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

/// Where a spoken comment begins: a `#` that is not part of a word (`C#`), or `//`.
fn comment_start(text: &str) -> usize {
    let hash = text
        .match_indices('#')
        .map(|(at, _)| at)
        .find(|&at| !text[..at].ends_with(char::is_alphanumeric));
    hash.into_iter()
        .chain(text.find("//"))
        .min()
        .unwrap_or(text.len())
}

pub(super) fn apply_casing(text: &str, stop_words: &[&str]) -> String {
    let words = tokens(text);
    let mut out = String::with_capacity(text.len());
    let mut cursor = 0;
    let mut i = 0;
    while i < words.len() {
        if let Some(style) = case_style(words[i].text)
            && !attached_to_joiner(text, &words[i])
        {
            let run = case_words(text, &words, i, stop_words);
            if !run.is_empty() {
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
