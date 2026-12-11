use std::collections::HashMap;
use std::sync::LazyLock;

use super::code_language::CodeLanguage;
use super::symbol_spacing::{CODE_WORDS, SymbolWriter};
use super::{code_dictation, code_intent, code_layout, code_mode, language_rules, spoken_numbers};
use crate::voice_commands;

/// Post-processes STT output for developer mode: removes fillers, expands
/// spoken symbols, corrects tech terms, and applies casing formatters.
pub struct PostProcessor;

impl PostProcessor {
    /// Run the full post-processing pipeline on raw STT text, with no known
    /// programming language. See [`PostProcessor::process_in`].
    pub fn process(text: &str) -> String {
        Self::process_in(text, None)
    }

    /// Run the full post-processing pipeline on raw STT text dictated into a
    /// file of `language`, when known. A phrase that speaks a code symbol or
    /// casing command, or opens with one of the language's keywords, is code:
    /// it also loses the model's sentence formatting, and gets its spoken
    /// letters as variables and its spoken numbers as digits.
    pub fn process_in(text: &str, language: Option<CodeLanguage>) -> String {
        // Routing needs the original words, including the literal escape prefix.
        if voice_commands::is_routing_phrase_with(text, |_| false) {
            return text.to_string();
        }
        let text = code_dictation::map_layout(text, remove_fillers);
        let (expanded, spoken_symbol) = expand_symbols_signal(&text);
        let code = spoken_symbol
            || code_dictation::has_casing_run(&expanded, STOP_WORDS)
            || language.is_some_and(|language| language.opens_code_line(&text));
        if code {
            return shape_code(&code_phrase(&text, language), language);
        }
        let text = expand_symbols_with(&text, Phrase::Prose).0;
        let text = correct_tech_terms(&text, false);
        let text = apply_casing_formatters(&text, false);
        code_dictation::map_layout(&text, cleanup_whitespace)
    }

    /// Code mode: every phrase is code. On top of [`PostProcessor::process_in`]'s
    /// code handling, plain words become one name in the style of `language`
    /// ("max size" is `max_size` in Python), and "literally" keeps the next word
    /// as spoken. With no known language the words stay apart, since a terminal
    /// command is words too.
    /// A phrase that names its language ("in Python, ...") is written in that
    /// one, and a phrase said as intent ("loop over users") becomes the
    /// statement it describes.
    pub fn process_code(text: &str, language: Option<CodeLanguage>) -> String {
        if voice_commands::is_routing_phrase_with(text, |_| false) {
            return text.to_string();
        }
        let (language, text) = match CodeLanguage::spoken(text) {
            // "In Python." only names the language, which the app keeps for
            // the window.
            Some((_, "")) => return String::new(),
            Some((named, rest)) => (Some(named), rest),
            None => (language, text),
        };
        // Held before filler removal, which would drop the "literally".
        let (text, held) = code_mode::hold_literals(text);
        let text = code_dictation::map_layout(&text, remove_fillers);
        let Some(language) = language else {
            return held.restore(&code_phrase(&text, None));
        };
        let expression = |slot: &str| code_expression(slot, language);
        if let Some(code) = code_intent::scaffold(&text, language, &expression) {
            return held.restore(&code);
        }
        let text = code_phrase(&text, Some(language));
        let text = code_dictation::map_layout(&text, |line| {
            code_mode::name_words(&language_rules::decorate(line, language), language)
        });
        held.restore(&shape_code(&text, Some(language)))
    }

    /// Prose cleanup for ordinary (non-developer) dictation: strip clear
    /// disfluencies and format spoken enumerations, but leave code transforms
    /// (symbol expansion, tech-term correction, casing commands) alone.
    pub fn process_prose(text: &str) -> String {
        let text = remove_disfluencies(text);
        // List formatting runs last: it introduces newlines that
        // cleanup_whitespace would otherwise collapse back into spaces.
        let text = cleanup_whitespace(&text);
        format_spoken_lists(&text)
    }
}

/// A phrase known to be code, after filler removal, with the words its
/// language spells its own way. Re-expanded from the raw words so a spoken
/// "period" outlives the model's own closing mark, which is the one dropped.
/// Letters are settled before casing so "upper x" still produces its capital.
fn code_phrase(text: &str, language: Option<CodeLanguage>) -> String {
    let text = match language {
        Some(language) => language_rules::open_comment(text, language),
        None => text.to_string(),
    };
    let text = text.as_str();
    let letters =
        code_dictation::spoken_letters(&expand_symbols(&code_dictation::drop_sentence_case(text)));
    let text = code_dictation::detach_dunder(&letters, CodeLanguage::is_python_keyword);
    let text = correct_tech_terms(&text, true);
    let text = apply_casing_formatters(&text, true);
    // After casing, so number words already inside an identifier stay words.
    let text = spoken_numbers::to_digits(&text);
    let text = code_dictation::map_layout(&text, cleanup_whitespace);
    match language {
        Some(language) => {
            code_dictation::map_layout(&text, |line| language_rules::spell_words(line, language))
        }
        None => text,
    }
}

/// The line as its language lays it out, once names are settled.
/// One slot of a phrase said as intent, written as code mode writes code:
/// names joined in the file's style, numbers as digits.
fn code_expression(text: &str, language: CodeLanguage) -> String {
    let text = code_phrase(text, Some(language));
    code_dictation::map_layout(&text, |line| code_mode::name_words(line, language))
}

fn shape_code(text: &str, language: Option<CodeLanguage>) -> String {
    match language {
        Some(language) => {
            code_dictation::map_layout(text, |line| code_layout::shape_line(line, language))
        }
        None => text.to_string(),
    }
}

// ─── Spoken list formatting ──────────────────────────────────────────────────

/// Number words 0–10, index = value ("one" → 1).
const NUMBER_WORDS: &[&str] = &[
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten",
];

/// Turn a dictated "number one … number two …" enumeration into a numbered
/// list. Deliberately conservative: it only fires on the explicit "number N"
/// form (rare in flowing prose) with at least two markers whose values run
/// 1, 2, 3, … so ordinary sentences are never reshaped.
fn format_spoken_lists(text: &str) -> String {
    let markers = number_markers(text);
    if markers.len() < 2 || !markers.iter().enumerate().all(|(i, m)| m.2 == i as u32 + 1) {
        return text.to_string();
    }

    let mut out = String::new();
    let lead = text[..markers[0].0].trim();
    if !lead.is_empty() {
        out.push_str(lead);
        out.push('\n');
    }
    for (i, m) in markers.iter().enumerate() {
        let seg_end = markers.get(i + 1).map_or(text.len(), |next| next.0);
        let item = text[m.1..seg_end]
            .trim()
            .trim_start_matches([',', '.', ':'])
            .trim();
        out.push_str(&format!("{}. {}", m.2, item));
        if i + 1 < markers.len() {
            out.push('\n');
        }
    }
    out
}

/// Byte ranges and values of "number N" markers: (start of "number", end of the
/// count word, value).
fn number_markers(text: &str) -> Vec<(usize, usize, u32)> {
    let words = word_positions(text);
    let mut markers = Vec::new();
    let mut i = 0;
    while i + 1 < words.len() {
        if words[i].1.eq_ignore_ascii_case("number")
            && let Some(val) = parse_count(words[i + 1].1)
        {
            let end = words[i + 1].0 + words[i + 1].1.len();
            markers.push((words[i].0, end, val));
            i += 2;
            continue;
        }
        i += 1;
    }
    markers
}

/// (byte offset, word) for each whitespace-separated token.
fn word_positions(text: &str) -> Vec<(usize, &str)> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        if bytes[i].is_ascii_whitespace() {
            i += 1;
            continue;
        }
        let start = i;
        while i < text.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        out.push((start, &text[start..i]));
    }
    out
}

/// A count word ("one"…"ten") or a small digit, ignoring trailing punctuation.
fn parse_count(word: &str) -> Option<u32> {
    let w = word
        .trim_matches(|c: char| !c.is_alphanumeric())
        .to_ascii_lowercase();
    if let Ok(n) = w.parse::<u32>() {
        return (1..=99).contains(&n).then_some(n);
    }
    NUMBER_WORDS
        .iter()
        .position(|n| *n == w)
        .map(|p| p as u32)
        .filter(|&v| v >= 1)
}

// ─── Filler Removal ──────────────────────────────────────────────────────────

/// Canonical hesitation/filled-pause tokens, compared AFTER collapsing repeated
/// letters ("ummm"→"um", "uhhh"→"uh", "hmm"→"hm", "mmm"→"m"). Matched
/// whole-token only, so backchannel answers ("uh-huh", "mm-hm") — which are
/// distinct tokens that don't reduce to one of these — survive.
const HESITATIONS: &[&str] = &["um", "uh", "hm", "m", "er", "ah", "eh", "huh", "mhm"];

/// Function words that, repeated back-to-back, are a stutter rather than
/// meaning ("the the" → "the"). Excludes words that legitimately double
/// ("had had", "that that", "no no", "very very").
const STUTTER_WORDS: &[&str] = &[
    "i", "the", "a", "an", "to", "and", "you", "it", "we", "of", "in", "on", "my", "is", "are",
];

/// Multi-word fillers removed unconditionally.
const MULTI_FILLERS: &[&str] = &["you know", "i mean", "basically", "actually", "literally"];

fn remove_fillers(text: &str) -> String {
    let mut result = text.to_string();

    // Remove multi-word fillers first (case-insensitive)
    for filler in MULTI_FILLERS {
        result = remove_phrase_ci(&result, filler);
    }

    result = remove_leading_so(&result);

    // "like" only when preceded by comma or at sentence start
    result = remove_like_filler(&result);

    result = remove_hesitations(&result, |token| {
        // A single m, or Go's err, can be a code identifier; prose keeps its
        // existing policy.
        let word = token.trim_matches(|c: char| !c.is_alphanumeric());
        !word.eq_ignore_ascii_case("m") && !word.eq_ignore_ascii_case("err") && is_hesitation(token)
    });
    collapse_stutters(&result)
}

/// Drop a leading "so" disfluency ("so, let's…" → "let's…"), only at the very
/// start and only when followed by whitespace/comma so real words ("solo") are
/// untouched.
fn remove_leading_so(text: &str) -> String {
    let trimmed = text.trim_start();
    if !starts_with_word_ci(trimmed, "so") {
        return text.to_string();
    }
    let after = &trimmed[2..];
    if !(after.is_empty() || after.starts_with(' ') || after.starts_with(',')) {
        return text.to_string();
    }
    let prefix_ws = text.len() - trimmed.len();
    let skip = if after.starts_with(", ") {
        4
    } else if after.starts_with(',') || after.starts_with(' ') {
        3
    } else {
        2
    };
    format!(
        "{}{}",
        &text[..prefix_ws],
        &trimmed[skip.min(trimmed.len())..]
    )
}

/// Multi-word disfluencies safe to drop from prose. Unlike the developer-mode
/// MULTI_FILLERS, this omits "actually" / "literally" / "basically", which
/// carry meaning in ordinary writing.
const PROSE_MULTI_FILLERS: &[&str] = &["you know", "i mean"];

/// Prose-safe filler removal: clear verbal disfluencies only, keeping words
/// that are meaningful outside dictating code.
fn remove_disfluencies(text: &str) -> String {
    // "you know" / "i mean" are only dropped when they stand alone as a
    // comma-bracketed aside, so a meaningful "do you know the answer" survives.
    let mut result = remove_parenthetical_fillers(text, PROSE_MULTI_FILLERS);
    result = remove_leading_so(&result);
    result = remove_like_filler(&result);
    result = remove_hesitations(&result, is_hesitation);
    collapse_stutters(&result)
}

/// Drop standalone hesitation/filled-pause tokens in one linear pass. Each
/// whitespace token is normalized (surrounding punctuation stripped, repeated
/// letters collapsed, lowercased) and dropped if it is a pure hesitation.
/// Answers like "uh-huh" and words like "umbrella" are single tokens that don't
/// reduce to a hesitation, so they are kept.
fn remove_hesitations(text: &str, is_hesitation: impl Fn(&str) -> bool) -> String {
    let mut out = String::with_capacity(text.len());
    for token in text.split_whitespace() {
        if is_hesitation(token) {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(token);
    }
    out
}

fn is_hesitation(token: &str) -> bool {
    let core = token.trim_matches(|c: char| !c.is_alphanumeric());
    !core.is_empty() && HESITATIONS.contains(&collapse_repeats(core).to_ascii_lowercase().as_str())
}

/// Collapse runs of the same character to one ("uhhh"→"uh", "mmm"→"m"), so
/// elongated hesitations match their canonical form.
fn collapse_repeats(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev = None;
    for c in s.chars() {
        if Some(c) != prev {
            out.push(c);
            prev = Some(c);
        }
    }
    out
}

/// Collapse a back-to-back stutter of the same function word ("I I I think" →
/// "I think") in one linear pass. Only [`STUTTER_WORDS`] collapse, so emphatic
/// repeats ("very very") are preserved.
fn collapse_stutters(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_key: Option<String> = None;
    for token in text.split_whitespace() {
        let key = token
            .trim_matches(|c: char| !c.is_alphanumeric())
            .to_ascii_lowercase();
        if prev_key.as_deref() == Some(key.as_str()) && STUTTER_WORDS.contains(&key.as_str()) {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(token);
        prev_key = Some(key);
    }
    out
}

/// Remove a multi-word filler only when it is a stand-alone, comma-bracketed
/// aside ("I think, you know, it's fine" → "I think, it's fine"). A
/// grammatically integrated use ("do you know the answer") is never a lone
/// comma segment, so it is left untouched. Requires the model to have
/// punctuated the aside, which it reliably does for a spoken pause.
fn remove_parenthetical_fillers(text: &str, fillers: &[&str]) -> String {
    if !text.contains(',') {
        return text.to_string();
    }
    let segments: Vec<&str> = text.split(',').collect();
    let kept: Vec<&str> = segments
        .iter()
        .copied()
        .filter(|seg| {
            let norm = seg.trim().to_ascii_lowercase();
            !fillers.contains(&norm.as_str())
        })
        .collect();
    if kept.len() == segments.len() {
        return text.to_string();
    }
    kept.iter().map(|s| s.trim()).collect::<Vec<_>>().join(", ")
}

/// Push the UTF-8 character starting at byte `i` (a char boundary) onto
/// `result` and return the index just past it. Avoids `bytes[i] as char`,
/// which corrupts multibyte characters by treating a continuation byte as a
/// Latin-1 char.
fn push_char_at(result: &mut String, text: &str, i: usize) -> usize {
    match text[i..].chars().next() {
        Some(ch) => {
            result.push(ch);
            i + ch.len_utf8()
        }
        None => i + 1,
    }
}

/// Remove a phrase (case-insensitive, whole-word boundaries) from text.
fn remove_phrase_ci(text: &str, phrase: &str) -> String {
    // ASCII-lowercase is length-preserving, so `lower` stays byte-aligned with
    // `text` (a Unicode to_lowercase can change byte length, e.g. İ → i̇, which
    // would desync the offset-indexed match below). Fillers are ASCII words.
    let lower = text.to_ascii_lowercase();
    let phrase_lower = phrase.to_ascii_lowercase();
    let mut result = String::with_capacity(text.len());
    let mut i = 0;
    let plen = phrase_lower.len();

    while i < text.len() {
        if lower.get(i..i + plen).is_some_and(|s| s == phrase_lower)
            && is_word_boundary(text, i)
            && is_word_boundary_end(text, i + plen)
        {
            // Skip optional trailing comma+space or just space
            let after = i + plen;
            if text[after..].starts_with(", ") {
                i = after + 2;
            } else if text[after..].starts_with(' ') {
                i = after + 1;
            } else {
                i = after;
            }
        } else {
            i = push_char_at(&mut result, text, i);
        }
    }

    result
}

/// Remove "like" only when preceded by a comma or at the start of a sentence.
fn remove_like_filler(text: &str) -> String {
    // ASCII-lowercase keeps `lower` byte-aligned with `text` (see remove_phrase_ci).
    let lower = text.to_ascii_lowercase();
    let mut result = String::with_capacity(text.len());
    let mut i = 0;

    while i < text.len() {
        if lower.get(i..i + 4) == Some("like")
            && is_word_boundary(text, i)
            && is_word_boundary_end(text, i + 4)
        {
            // Check if preceded by comma or at start
            let before = &text[..i].trim_end();
            let at_start = before.is_empty()
                || before.ends_with('.')
                || before.ends_with('!')
                || before.ends_with('?');
            let after_comma = before.ends_with(',');

            if at_start || after_comma {
                // Remove the comma before "like" if present
                if after_comma {
                    // Trim trailing ", " or ","
                    let trimmed = result.trim_end().to_string();
                    result = if trimmed.ends_with(',') {
                        format!("{} ", &trimmed[..trimmed.len() - 1])
                    } else {
                        format!("{} ", trimmed)
                    };
                }
                // Skip "like" + trailing space
                i += 4;
                if text.as_bytes().get(i) == Some(&b' ') {
                    i += 1;
                }
                continue;
            }
        }
        i = push_char_at(&mut result, text, i);
    }

    result
}

fn starts_with_word_ci(text: &str, word: &str) -> bool {
    // ASCII-lowercase so `text` stays byte-aligned with its lowered form: a
    // Unicode lowering can change length (İ → i̇) and desync the offset below.
    // Callers pass ASCII words.
    text.to_ascii_lowercase()
        .starts_with(&word.to_ascii_lowercase())
        && is_word_boundary_end(text, word.len())
}

/// Whether `pos` starts a word: the preceding character is not alphanumeric.
///
/// Char-based, not byte-based: every byte of a multi-byte letter is >= 0x80,
/// so an ASCII check reads "中" or "é" as a boundary and lets symbol expansion
/// and filler removal fire inside a non-English word.
fn is_word_boundary(text: &str, pos: usize) -> bool {
    match text.get(..pos).and_then(|s| s.chars().next_back()) {
        Some(ch) => !ch.is_alphanumeric(),
        None => true,
    }
}

/// Whether `pos` ends a word: the following character is not alphanumeric.
fn is_word_boundary_end(text: &str, pos: usize) -> bool {
    match text.get(pos..).and_then(|s| s.chars().next()) {
        Some(ch) => !ch.is_alphanumeric(),
        None => true,
    }
}

// ─── Symbol Expansion ────────────────────────────────────────────────────────

/// Ordered longest-first for greedy matching.
static SYMBOL_MAP: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
    vec![
        // Multi-word operators (longest first)
        // Spelled out character by character.
        ("equals equals equals", "==="),
        ("equal equal equal", "==="),
        ("equals equals", "=="),
        ("equal equal", "=="),
        // Read as English. "equal to" alone is left out: "set x equal to five"
        // is an assignment.
        ("is not equal to", "!="),
        ("is equal to", "=="),
        ("not equal to", "!="),
        ("is greater than or equal to", ">="),
        ("is less than or equal to", "<="),
        ("greater than or equal to", ">="),
        ("less than or equal to", "<="),
        ("is greater than", ">"),
        ("is less than", "<"),
        // People say both "equals" and "equal"; the plural is listed first.
        ("triple equals", "==="),
        ("triple equal", "==="),
        ("double equals", "=="),
        ("double equal", "=="),
        ("not equals", "!="),
        ("not equal", "!="),
        ("strict not equals", "!=="),
        ("strict not equal", "!=="),
        ("greater than or equals", ">="),
        ("greater than or equal", ">="),
        ("less than or equals", "<="),
        ("less than or equal", "<="),
        ("double ampersand", "&&"),
        ("double pipe", "||"),
        ("double colon", "::"),
        ("double slash", "//"),
        ("fat arrow", "=>"),
        ("thin arrow", "->"),
        ("spread operator", "..."),
        ("null coalescing", "??"),
        ("optional chaining", "?."),
        ("left shift", "<<"),
        ("right shift", ">>"),
        ("plus equals", "+="),
        ("plus equal", "+="),
        ("minus equals", "-="),
        ("minus equal", "-="),
        ("times equals", "*="),
        ("times equal", "*="),
        ("divide equals", "/="),
        ("divide equal", "/="),
        ("plus plus", "++"),
        ("minus minus", "--"),
        // Brackets/parens
        ("open paren", "("),
        ("close paren", ")"),
        ("open parenthesis", "("),
        ("close parenthesis", ")"),
        ("open bracket", "["),
        ("close bracket", "]"),
        // Code-only words: see `CODE_WORDS`.
        ("to the power of", "**"),
        ("double star", "**"),
        ("divided by", "/"),
        ("empty list", "[]"),
        ("empty array", "[]"),
        ("empty dict", "{}"),
        ("empty object", "{}"),
        ("open square bracket", "["),
        ("close square bracket", "]"),
        ("open brace", "{"),
        ("close brace", "}"),
        ("open curly", "{"),
        ("close curly", "}"),
        ("open angle", "<"),
        ("close angle", ">"),
        // Single-word symbols
        ("semicolon", ";"),
        ("colon", ":"),
        ("comma", ","),
        ("period", "."),
        ("dot", "."),
        ("exclamation", "!"),
        ("bang", "!"),
        ("question mark", "?"),
        ("at sign", "@"),
        ("hash", "#"),
        ("dollar sign", "$"),
        ("percent", "%"),
        ("caret", "^"),
        ("ampersand", "&"),
        ("asterisk", "*"),
        ("star", "*"),
        ("times", "*"),
        ("pipe", "|"),
        ("tilde", "~"),
        ("backtick", "`"),
        ("backslash", "\\"),
        ("forward slash", "/"),
        ("slash", "/"),
        ("underscore", "_"),
        ("hyphen", "-"),
        ("dash", "-"),
        ("equals", "="),
        ("equal", "="),
        ("plus", "+"),
        ("minus", "-"),
        ("greater than", ">"),
        ("less than", "<"),
        ("single quote", "'"),
        ("double quote", "\""),
        ("new line", "\n"),
        ("newline", "\n"),
        ("tab", "\t"),
        ("space", " "),
    ]
});

/// Layout words that are ordinary words in a sentence unless they indent a
/// line: "open a new tab" keeps its word, "new line tab return x" indents.
const INDENTATION: &[&str] = &["tab", "space"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phrase {
    Code,
    Prose,
}

fn expand_symbols(text: &str) -> String {
    expand_symbols_with(text, Phrase::Code).0
}

/// Expand spoken symbols, also reporting whether any code symbol was spoken.
fn expand_symbols_signal(text: &str) -> (String, bool) {
    expand_symbols_with(text, Phrase::Code)
}

fn expand_symbols_with(text: &str, phrase: Phrase) -> (String, bool) {
    // ASCII-lowercase keeps `lower` byte-aligned with `text` (see remove_phrase_ci);
    // spoken-symbol keys are ASCII, so a length-changing char no longer desyncs
    // the offset-indexed match and silently drops the expansion.
    let lower = text.to_ascii_lowercase();
    let mut result = SymbolWriter::default();
    let mut i = 0;

    while i < text.len() {
        let mut matched = false;

        for &(spoken, symbol) in SYMBOL_MAP.iter() {
            let code_word = CODE_WORDS.contains(&spoken);
            let prose_word =
                code_word || (INDENTATION.contains(&spoken) && !result.at_line_start());
            if (phrase == Phrase::Prose && prose_word) || (code_word && result.in_string()) {
                continue;
            }
            let slen = spoken.len();
            if lower.get(i..i + slen) == Some(spoken)
                && is_word_boundary(text, i)
                && is_word_boundary_end(text, i + slen)
                && (!spoken.starts_with("times") || result.between_operands(&text[i + slen..]))
            {
                result.push_symbol(spoken, symbol);
                i += slen;
                matched = true;
                break;
            }
        }

        if !matched && let Some(ch) = text[i..].chars().next() {
            result.push_char(ch);
            i += ch.len_utf8();
        }
    }

    result.finish()
}

// ─── Tech Term Correction ────────────────────────────────────────────────────

static TECH_TERMS: LazyLock<HashMap<String, &str>> = LazyLock::new(|| {
    let entries: Vec<(&str, &str)> = vec![
        // Languages
        ("javascript", "JavaScript"),
        ("java script", "JavaScript"),
        ("typescript", "TypeScript"),
        ("type script", "TypeScript"),
        ("python", "Python"),
        ("golang", "Go"),
        ("go lang", "Go"),
        ("csharp", "C#"),
        ("c sharp", "C#"),
        ("c plus plus", "C++"),
        ("cplusplus", "C++"),
        ("rust", "Rust"),
        ("kotlin", "Kotlin"),
        ("swift", "Swift"),
        ("ruby", "Ruby"),
        ("php", "PHP"),
        ("scala", "Scala"),
        ("elixir", "Elixir"),
        ("haskell", "Haskell"),
        ("clojure", "Clojure"),
        ("lua", "Lua"),
        ("perl", "Perl"),
        ("zig", "Zig"),
        ("dart", "Dart"),
        // Frameworks & Libraries
        ("react", "React"),
        ("next js", "Next.js"),
        ("nextjs", "Next.js"),
        ("node js", "Node.js"),
        ("nodejs", "Node.js"),
        ("vue js", "Vue.js"),
        ("vuejs", "Vue.js"),
        ("nuxt js", "Nuxt.js"),
        ("nuxtjs", "Nuxt.js"),
        ("nest js", "NestJS"),
        ("nestjs", "NestJS"),
        ("express js", "Express.js"),
        ("expressjs", "Express.js"),
        ("angular", "Angular"),
        ("svelte", "Svelte"),
        ("django", "Django"),
        ("flask", "Flask"),
        ("fastapi", "FastAPI"),
        ("fast api", "FastAPI"),
        ("spring boot", "Spring Boot"),
        ("tailwind", "Tailwind"),
        ("tailwind css", "Tailwind CSS"),
        ("bootstrap", "Bootstrap"),
        ("jquery", "jQuery"),
        ("three js", "Three.js"),
        ("threejs", "Three.js"),
        ("electron", "Electron"),
        ("tauri", "Tauri"),
        ("remix", "Remix"),
        ("gatsby", "Gatsby"),
        ("astro", "Astro"),
        // React hooks
        ("use state", "useState"),
        ("use effect", "useEffect"),
        ("use memo", "useMemo"),
        ("use callback", "useCallback"),
        ("use ref", "useRef"),
        ("use context", "useContext"),
        ("use reducer", "useReducer"),
        ("use layout effect", "useLayoutEffect"),
        // Acronyms & protocols
        ("api", "API"),
        ("apis", "APIs"),
        ("sql", "SQL"),
        ("html", "HTML"),
        ("css", "CSS"),
        ("json", "JSON"),
        ("yaml", "YAML"),
        ("toml", "TOML"),
        ("xml", "XML"),
        ("csv", "CSV"),
        ("http", "HTTP"),
        ("https", "HTTPS"),
        ("jwt", "JWT"),
        ("oauth", "OAuth"),
        ("cli", "CLI"),
        ("gui", "GUI"),
        ("sdk", "SDK"),
        ("cdn", "CDN"),
        ("dns", "DNS"),
        ("tcp", "TCP"),
        ("udp", "UDP"),
        ("ssh", "SSH"),
        ("ssl", "SSL"),
        ("tls", "TLS"),
        ("ftp", "FTP"),
        ("wasm", "WASM"),
        ("webassembly", "WebAssembly"),
        ("web assembly", "WebAssembly"),
        ("graphql", "GraphQL"),
        ("graph ql", "GraphQL"),
        ("grpc", "gRPC"),
        ("rest", "REST"),
        ("restful", "RESTful"),
        ("ci cd", "CI/CD"),
        ("cicd", "CI/CD"),
        ("url", "URL"),
        ("uri", "URI"),
        ("uuid", "UUID"),
        ("regex", "regex"),
        ("ascii", "ASCII"),
        ("utf", "UTF"),
        ("utf8", "UTF-8"),
        ("utf 8", "UTF-8"),
        ("ide", "IDE"),
        ("orm", "ORM"),
        ("mvc", "MVC"),
        ("oop", "OOP"),
        ("crud", "CRUD"),
        ("cors", "CORS"),
        ("csrf", "CSRF"),
        ("xss", "XSS"),
        // Tools & platforms
        ("github", "GitHub"),
        ("git hub", "GitHub"),
        ("gitlab", "GitLab"),
        ("git lab", "GitLab"),
        ("bitbucket", "Bitbucket"),
        ("vs code", "VS Code"),
        ("vscode", "VS Code"),
        ("neovim", "Neovim"),
        ("vim", "Vim"),
        ("docker", "Docker"),
        ("kubernetes", "Kubernetes"),
        ("kubectl", "kubectl"),
        ("webpack", "Webpack"),
        ("vite", "Vite"),
        ("eslint", "ESLint"),
        ("prettier", "Prettier"),
        ("babel", "Babel"),
        ("rollup", "Rollup"),
        ("turbopack", "Turbopack"),
        ("npm", "npm"),
        ("yarn", "yarn"),
        ("pnpm", "pnpm"),
        ("bun", "Bun"),
        ("deno", "Deno"),
        ("cargo", "Cargo"),
        ("pip", "pip"),
        ("homebrew", "Homebrew"),
        ("git", "Git"),
        ("jira", "Jira"),
        ("confluence", "Confluence"),
        ("notion", "Notion"),
        ("figma", "Figma"),
        ("storybook", "Storybook"),
        ("playwright", "Playwright"),
        ("cypress", "Cypress"),
        ("jest", "Jest"),
        ("vitest", "Vitest"),
        ("mocha", "Mocha"),
        // Databases
        ("postgres", "PostgreSQL"),
        ("postgresql", "PostgreSQL"),
        ("mysql", "MySQL"),
        ("my sql", "MySQL"),
        ("sqlite", "SQLite"),
        ("mongo db", "MongoDB"),
        ("mongodb", "MongoDB"),
        ("redis", "Redis"),
        ("supabase", "Supabase"),
        ("firebase", "Firebase"),
        ("dynamo db", "DynamoDB"),
        ("dynamodb", "DynamoDB"),
        ("prisma", "Prisma"),
        ("drizzle", "Drizzle"),
        // Cloud & DevOps
        ("aws", "AWS"),
        ("gcp", "GCP"),
        ("azure", "Azure"),
        ("vercel", "Vercel"),
        ("netlify", "Netlify"),
        ("heroku", "Heroku"),
        ("terraform", "Terraform"),
        ("ansible", "Ansible"),
        ("nginx", "Nginx"),
        ("apache", "Apache"),
        ("lambda", "Lambda"),
        ("cloudflare", "Cloudflare"),
        ("digitalocean", "DigitalOcean"),
        ("digital ocean", "DigitalOcean"),
        // AI tools
        ("cursor", "Cursor"),
        ("claude", "Claude"),
        ("copilot", "Copilot"),
        ("chatgpt", "ChatGPT"),
        ("chat gpt", "ChatGPT"),
        ("openai", "OpenAI"),
        ("open ai", "OpenAI"),
        ("anthropic", "Anthropic"),
        ("llm", "LLM"),
        ("llms", "LLMs"),
        // Common dev terms
        ("dev ops", "DevOps"),
        ("devops", "DevOps"),
        ("localhost", "localhost"),
        ("env", "env"),
        ("dotenv", "dotenv"),
        ("stdout", "stdout"),
        ("stderr", "stderr"),
        ("stdin", "stdin"),
        ("async", "async"),
        ("await", "await"),
        ("boolean", "boolean"),
        ("null", "null"),
        ("undefined", "undefined"),
        ("nan", "NaN"),
        ("int", "int"),
        ("frontend", "frontend"),
        ("backend", "backend"),
        ("fullstack", "fullstack"),
        ("full stack", "fullstack"),
        ("middleware", "middleware"),
        ("webhook", "webhook"),
        ("websocket", "WebSocket"),
        ("web socket", "WebSocket"),
    ];

    let mut map = HashMap::with_capacity(entries.len());
    for (key, val) in entries {
        map.insert(key.to_lowercase(), val);
    }
    map
});

fn correct_tech_terms(text: &str, code: bool) -> String {
    code_dictation::correct_terms(text, &TECH_TERMS, code)
}

// ─── Casing Formatters ───────────────────────────────────────────────────────

/// Words that end a casing run. `as`, `extends` and `implements` join two
/// names, as in `except ValueError as e` and `class User extends Base`.
const STOP_WORDS: &[&str] = &[
    "and",
    "then",
    "or",
    "but",
    "the",
    "a",
    "an",
    "to",
    "in",
    "on",
    "for",
    "with",
    "from",
    "that",
    "this",
    "is",
    "it",
    "of",
    "as",
    "extends",
    "implements",
];

fn apply_casing_formatters(text: &str, code: bool) -> String {
    code_dictation::apply_casing(text, STOP_WORDS, code)
}

/// `pub(crate)` so parameterized snippet transforms reuse the exact casing
/// the spoken formatters produce instead of duplicating it.
pub(crate) fn apply_case(kind: &str, words: &[String]) -> String {
    match kind {
        "camel" => {
            let mut out = String::new();
            for (idx, w) in words.iter().enumerate() {
                if idx == 0 {
                    out.push_str(&w.to_lowercase());
                } else {
                    out.push_str(&capitalize(w));
                }
            }
            out
        }
        "pascal" => {
            let mut out = String::new();
            for w in words {
                out.push_str(&capitalize(w));
            }
            out
        }
        "snake" => words
            .iter()
            .map(|w| w.to_lowercase())
            .collect::<Vec<_>>()
            .join("_"),
        "kebab" => words
            .iter()
            .map(|w| w.to_lowercase())
            .collect::<Vec<_>>()
            .join("-"),
        "upper" => words
            .iter()
            .map(|w| w.to_uppercase())
            .collect::<Vec<_>>()
            .join("_"),
        _ => words.join(" "),
    }
}

/// Uppercase the first character. `pub(crate)` so `command::formatters` can
/// reuse it instead of duplicating the Unicode-aware first-char logic.
pub(crate) fn capitalize(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(c) => {
            let upper: String = c.to_uppercase().collect();
            upper + chars.as_str()
        }
    }
}

// ─── Whitespace Cleanup ──────────────────────────────────────────────────────

fn cleanup_whitespace(text: &str) -> String {
    // Collapse multiple spaces, trim
    let mut result = String::with_capacity(text.len());
    let mut prev_space = false;

    for ch in text.chars() {
        if ch == ' ' {
            if !prev_space && !result.is_empty() {
                result.push(' ');
            }
            prev_space = true;
        } else {
            prev_space = false;
            result.push(ch);
        }
    }

    result.trim().to_string()
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expand_symbols_stays_aligned_after_length_changing_lowercase() {
        // İ (U+0130) lowercases to a longer byte string; the offset-indexed
        // matcher must stay aligned and still expand "equals" rather than
        // silently skip it (the to_ascii_lowercase fix).
        let out = expand_symbols("İ equals x");
        assert!(out.contains('='), "expected expansion, got {out:?}");
        assert!(
            !out.contains("equals"),
            "'equals' should have been expanded: {out:?}"
        );
    }

    #[test]
    fn word_boundaries_respect_non_ascii_letters() {
        // Every byte of a multi-byte letter is >= 0x80, so an ASCII-only
        // boundary check treats "中" and "é" as separators and fires symbol
        // expansion and filler removal inside the word. Whisper's multilingual
        // output routinely abuts Latin tokens against CJK, which has no spaces.
        assert_eq!(expand_symbols("中equals文"), "中equals文");
        assert_eq!(expand_symbols("édoté"), "édoté");
        // Trailing position: only the *start* boundary can reject these, so
        // they exercise the predicate the cases above do not.
        assert_eq!(expand_symbols("中equals"), "中equals");
        assert_eq!(expand_symbols("édot"), "édot");
        // A real boundary next to non-ASCII text must still expand, exactly
        // as it does between ASCII words.
        assert_eq!(expand_symbols("ab equals c"), "ab = c");
        assert_eq!(expand_symbols("中文 equals 文"), "中文 = 文");

        // Developer mode, not prose: the prose filler list deliberately keeps
        // "actually", so process_prose would leave this alone either way.
        assert_eq!(
            PostProcessor::process("caféactually done"),
            "caféactually done"
        );
        // The predicate itself tightened, so "so" no longer prefix-matches a
        // longer non-ASCII word.
        assert_eq!(remove_leading_so("soñar dreams"), "soñar dreams");
        assert_eq!(
            remove_phrase_ci("北京you know上海", "you know"),
            "北京you know上海"
        );
        assert_eq!(remove_like_filler("中文, like中文"), "中文, like中文");
    }

    #[test]
    fn prose_strips_disfluencies_but_keeps_meaningful_words() {
        let out = PostProcessor::process_prose("um I think, you know, it works");
        let lower = out.to_lowercase();
        assert!(!lower.contains("um"), "{out:?}");
        assert!(!lower.contains("you know"), "{out:?}");
        assert!(
            out.contains("I think") && out.contains("it works"),
            "{out:?}"
        );
        // "actually"/"literally" are meaningful in prose (kept, unlike dev mode).
        let kept = PostProcessor::process_prose("I actually literally finished");
        assert!(
            kept.contains("actually") && kept.contains("literally"),
            "{kept:?}"
        );
        // "you know" used meaningfully (not a comma-bracketed aside) is kept.
        assert_eq!(
            PostProcessor::process_prose("do you know the answer"),
            "do you know the answer"
        );
        // "i mean" as a real clause is kept; as a parenthetical it's dropped.
        assert_eq!(
            PostProcessor::process_prose("I mean it when I say that"),
            "I mean it when I say that"
        );
    }

    #[test]
    fn handles_ellipsis_and_unicode_punctuation_without_panic() {
        // Parakeet emits native punctuation incl. '…' (3-byte char). Postprocess
        // must not slice mid-codepoint.
        for s in [
            "alright, let's just try to find a good way to…",
            "well… I mean, you know…",
            "number one buy milk… number two walk…",
            "café — résumé… naïve",
        ] {
            let _ = PostProcessor::process(s);
            let _ = PostProcessor::process_prose(s);
        }
    }

    #[test]
    fn hesitation_variants_elongation_and_backchannels() {
        // New variants + elongation are removed.
        assert_eq!(
            PostProcessor::process_prose("ummm I think uh it works"),
            "I think it works"
        );
        assert_eq!(PostProcessor::process_prose("mm yeah eh okay"), "yeah okay");
        // Real words that merely start with a hesitation are kept.
        assert_eq!(
            PostProcessor::process_prose("the umbrella is huge"),
            "the umbrella is huge"
        );
        // Backchannel answers (yes/no) are kept, not split into a stray "uh".
        assert_eq!(
            PostProcessor::process_prose("uh-huh that works"),
            "uh-huh that works"
        );
    }

    #[test]
    fn collapses_function_word_stutters_keeps_emphasis() {
        assert_eq!(
            PostProcessor::process_prose("I I I think the the answer"),
            "I think the answer"
        );
        // Emphatic / legitimate repeats are preserved.
        assert_eq!(
            PostProcessor::process_prose("it is very very important"),
            "it is very very important"
        );
    }

    #[test]
    fn spoken_number_list_only_fires_on_explicit_sequential_markers() {
        assert_eq!(
            PostProcessor::process_prose("my plan number one buy milk number two walk the dog"),
            "my plan\n1. buy milk\n2. walk the dog"
        );
        // Mentioning a number in prose is left alone.
        let prose = "the number one priority is shipping";
        assert_eq!(format_spoken_lists(prose), prose);
        // A single marker is not a list.
        assert_eq!(format_spoken_lists("number one thing"), "number one thing");
    }

    // ── Filler removal ───────────────────────────────────────────────────

    #[test]
    fn filler_removal_basic() {
        assert_eq!(
            remove_fillers("um I want to uh use this"),
            "I want to use this"
        );
    }

    #[test]
    fn filler_removal_multi_word() {
        assert_eq!(
            remove_fillers("you know I basically want this"),
            "I want this"
        );
    }

    #[test]
    fn filler_preserves_like_in_context() {
        assert_eq!(remove_fillers("I like React"), "I like React");
    }

    #[test]
    fn filler_removes_like_after_comma() {
        assert_eq!(
            remove_fillers("well, like I was saying"),
            "well I was saying"
        );
    }

    #[test]
    fn filler_removes_so_at_start() {
        assert_eq!(remove_fillers("so I want to code"), "I want to code");
    }

    #[test]
    fn filler_removal_preserves_non_ascii() {
        // Byte-as-char rewriting used to corrupt accents/non-Latin text.
        // Without a filler the text must pass through byte-for-byte.
        assert_eq!(
            remove_fillers("café déjà vu Iñtërnatização"),
            "café déjà vu Iñtërnatização"
        );
        // A filler is still removed and the surrounding accents survive.
        assert_eq!(remove_fillers("um café déjà vu"), "café déjà vu");
    }

    #[test]
    fn filler_preserves_so_mid_sentence() {
        assert_eq!(remove_fillers("I think so too"), "I think so too");
    }

    // ── Tech term correction ─────────────────────────────────────────────

    #[test]
    fn tech_terms_languages() {
        assert_eq!(
            correct_tech_terms("I use typescript and python", false),
            "I use TypeScript and Python"
        );
    }

    #[test]
    fn tech_terms_acronyms() {
        assert_eq!(
            correct_tech_terms("the api returns json over http", false),
            "the API returns JSON over HTTP"
        );
    }

    #[test]
    fn tech_terms_multi_word() {
        assert_eq!(
            correct_tech_terms("use next js with vs code", false),
            "use Next.js with VS Code"
        );
    }

    #[test]
    fn tech_terms_react_hooks() {
        assert_eq!(
            correct_tech_terms("call use state and use effect", false),
            "call useState and useEffect"
        );
    }

    #[test]
    fn tech_terms_with_punctuation() {
        assert_eq!(
            correct_tech_terms("I like typescript.", false),
            "I like TypeScript."
        );
    }

    // ── Symbol expansion ─────────────────────────────────────────────────

    #[test]
    fn symbol_parens() {
        assert_eq!(expand_symbols("open paren x close paren"), "(x)");
    }

    #[test]
    fn symbol_triple_equals() {
        assert_eq!(expand_symbols("x triple equals y"), "x === y");
    }

    #[test]
    fn symbol_word_boundary() {
        // "dot" inside "dotnet" should NOT be expanded
        assert_eq!(expand_symbols("dotnet framework"), "dotnet framework");
    }

    #[test]
    fn symbol_fat_arrow() {
        assert_eq!(expand_symbols("fat arrow function"), "=> function");
    }

    #[test]
    fn symbol_expansion_preserves_non_ascii() {
        // Byte-as-char rewriting used to corrupt non-ASCII; it must pass through.
        assert_eq!(
            expand_symbols("café déjà vu Iñtërnatização 日本語 🚀"),
            "café déjà vu Iñtërnatização 日本語 🚀"
        );
        // A symbol still expands and the surrounding accents survive.
        assert_eq!(expand_symbols("café equals déjà"), "café = déjà");
    }

    // ── Casing formatters ────────────────────────────────────────────────

    #[test]
    fn casing_camel() {
        assert_eq!(
            apply_casing_formatters("camel get user name", false),
            "getUserName"
        );
    }

    #[test]
    fn casing_snake() {
        assert_eq!(
            apply_casing_formatters("snake get user name", false),
            "get_user_name"
        );
    }

    #[test]
    fn casing_pascal() {
        assert_eq!(
            apply_casing_formatters("pascal user service", false),
            "UserService"
        );
    }

    #[test]
    fn casing_kebab() {
        assert_eq!(
            apply_casing_formatters("kebab my component", false),
            "my-component"
        );
    }

    #[test]
    fn casing_upper() {
        assert_eq!(
            apply_casing_formatters("upper max retries", false),
            "MAX_RETRIES"
        );
    }

    #[test]
    fn casing_stops_at_stop_word() {
        assert_eq!(
            apply_casing_formatters("camel get user and then do stuff", false),
            "getUser and then do stuff"
        );
    }

    #[test]
    fn casing_consecutive() {
        assert_eq!(
            apply_casing_formatters("camel get user snake set value", false),
            "getUser set_value"
        );
    }

    // ── Full pipeline ────────────────────────────────────────────────────

    #[test]
    fn full_pipeline_basic() {
        let input = "um basically I want to use typescript with react";
        let result = PostProcessor::process(input);
        assert_eq!(result, "I want to use TypeScript with React");
    }

    #[test]
    fn full_pipeline_casing() {
        let input = "create a function called camel get user name";
        let result = PostProcessor::process(input);
        assert_eq!(result, "create a function called getUserName");
    }

    #[test]
    fn full_pipeline_symbols() {
        let input = "open paren x close paren triple equals y";
        let result = PostProcessor::process(input);
        assert_eq!(result, "(x) === y");
    }

    #[test]
    fn full_pipeline_empty() {
        assert_eq!(PostProcessor::process(""), "");
    }

    #[test]
    fn full_pipeline_no_changes() {
        let input = "hello world";
        assert_eq!(PostProcessor::process(input), "hello world");
    }

    // ── Performance ──────────────────────────────────────────────────────

    #[test]
    fn performance_100_iterations() {
        let input = "um basically I want to use typescript with react and call use state in the component to handle the api response from the backend";
        let start = std::time::Instant::now();
        for _ in 0..100 {
            let _ = PostProcessor::process(input);
        }
        let elapsed = start.elapsed();
        // A guard against a pathological slowdown, such as a regex built per
        // call, not a benchmark: a debug build on a shared CI runner can run
        // ten times slower than a dev machine (548 ms once on macOS, against
        // about 60 ms locally).
        assert!(
            elapsed.as_millis() < 2000,
            "100 iterations took {}ms (limit: 2000ms)",
            elapsed.as_millis()
        );
    }
}
