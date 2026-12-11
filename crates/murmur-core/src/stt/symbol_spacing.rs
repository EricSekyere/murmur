//! Spacing at spoken-symbol boundaries, before identifier formatting.

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum Edge {
    Tight,
    /// Joins the next word, but an operator after it keeps its space:
    /// `__name__ == x`.
    Join,
    Attach,
    Space,
    #[default]
    Preserve,
}

use Edge::{Attach, Join, Preserve, Space, Tight};

const SYMBOL_CLASSES: &[(&[&str], (Edge, Edge))] = &[
    (&["_"], (Tight, Join)),
    (&[".", "::", "?.", "/", "\\", "++", "--"], (Tight, Tight)),
    (
        &[
            "=", "==", "===", "!=", "!==", "<", ">", "<=", ">=", "&&", "||", "+=", "-=", "*=",
            "/=", "=>", "->", "??", "<<", ">>", "+", "-", "*", "**", "%", "^", "&", "|",
        ],
        (Space, Space),
    ),
    (&["(", "["], (Attach, Tight)),
    (&["{"], (Preserve, Tight)),
    (&[")", "]", "}", ",", ";", ":"], (Tight, Preserve)),
    (&["!", "~", "@", "#", "$", "..."], (Preserve, Tight)),
    (&["?"], (Tight, Preserve)),
];

const SPOKEN_SPACING: &[(&str, (Edge, Edge))] = &[
    // Dash/hyphen name an identifier separator; "minus" requests subtraction.
    ("dash", (Tight, Tight)),
    ("hyphen", (Tight, Tight)),
    ("period", (Tight, Preserve)),
    // Division, unlike the path separator "slash".
    ("divided by", (Space, Space)),
    ("open angle", (Attach, Tight)),
    ("close angle", (Tight, Preserve)),
];

/// Spoken punctuation people use in prose too, so it does not make a phrase code.
const PROSE_SYMBOLS: &[&str] = &["period", "comma", "colon", "question mark", "exclamation"];

/// Operator words English uses too ("three times", "divided by four"):
/// expanded only in a phrase already known to be code, so never a sign of code.
pub(super) const CODE_WORDS: &[&str] = &[
    "to the power of",
    "double star",
    "divided by",
    "times",
    "empty list",
    "empty array",
    "empty dict",
    "empty object",
];

/// Words after which "times" is a name (`for t in times`) or English
/// ("at all times"), not multiplication.
const NOT_OPERANDS: &[&str] = &[
    "in", "of", "for", "if", "while", "return", "yield", "await", "is", "and", "or", "not", "the",
    "at", "on", "all", "other", "many", "some", "several", "few", "these", "those", "both",
];

#[derive(Default)]
pub(super) struct SymbolWriter {
    out: String,
    gap: String,
    right: Edge,
    quotes: [bool; 3],
    code: bool,
}

impl SymbolWriter {
    pub(super) fn push_char(&mut self, ch: char) {
        if ch == ' ' {
            self.gap.push(ch);
            return;
        }
        let layout = matches!(ch, '\n' | '\r' | '\t');
        self.separate(if layout { Tight } else { Preserve });
        self.out.push(ch);
        self.right = if layout { Tight } else { Preserve };
    }

    pub(super) fn push_symbol(&mut self, spoken: &str, symbol: &str) {
        if symbol.chars().all(char::is_whitespace) {
            for ch in symbol.chars() {
                self.push_char(ch);
            }
            return;
        }
        self.code |= !PROSE_SYMBOLS.contains(&spoken) && !CODE_WORDS.contains(&spoken);
        let (left, right) = self.spacing(spoken, symbol);
        self.separate(left);
        self.out.push_str(symbol);
        self.right = right;
    }

    fn spacing(&mut self, spoken: &str, symbol: &str) -> (Edge, Edge) {
        if let Some(index) = ["'", "\"", "`"].iter().position(|quote| *quote == symbol) {
            // `\"` is a quote character inside the string, not its end.
            if self.quotes[index] && self.out.ends_with('\\') {
                return (Tight, Preserve);
            }
            self.quotes[index] = !self.quotes[index];
            return if self.quotes[index] {
                (Preserve, Tight)
            } else {
                (Tight, Preserve)
            };
        }
        if let Some((_, edges)) = SPOKEN_SPACING.iter().find(|(name, _)| *name == spoken) {
            return *edges;
        }
        // Star/asterisk default to multiplication because unary use needs language context.
        // Slash/forward slash join path components; division remains explicit via "divide equals".
        SYMBOL_CLASSES
            .iter()
            .find(|(symbols, _)| symbols.contains(&symbol))
            .map_or((Preserve, Preserve), |(_, edges)| *edges)
    }

    fn separate(&mut self, left: Edge) {
        if !self.out.is_empty() {
            let gap = match (left, self.right) {
                (Tight, _) | (_, Tight) => "",
                (Space, _) | (_, Space) => " ",
                (Attach, _) | (_, Attach) | (_, Join) => "",
                _ => &self.gap,
            };
            self.out.push_str(gap);
        }
        self.gap.clear();
    }

    /// Whether an infix word such as "times" sits between two operands here,
    /// with `rest` the text after it. `times = []` and `for t in times` name a
    /// variable.
    pub(super) fn between_operands(&self, rest: &str) -> bool {
        let written = self.out.trim_end();
        let word_start = written
            .char_indices()
            .rev()
            .find(|(_, ch)| !(ch.is_alphanumeric() || *ch == '_'))
            .map_or(0, |(at, ch)| at + ch.len_utf8());
        let previous = &written[word_start..];
        let operand_before = written.ends_with([')', ']'])
            || (!previous.is_empty()
                && !NOT_OPERANDS
                    .iter()
                    .any(|word| word.eq_ignore_ascii_case(previous)));
        let operand_after = rest
            .trim_start()
            .starts_with(|ch: char| ch.is_alphanumeric() || ch == '(');
        operand_before && operand_after
    }

    /// Inside a spoken string, where operator words are text: "good times".
    pub(super) fn in_string(&self) -> bool {
        self.quotes.iter().any(|open| *open)
    }

    /// Nothing written yet on this line, so a tab or space indents it.
    pub(super) fn at_line_start(&self) -> bool {
        self.out
            .chars()
            .next_back()
            .is_none_or(|ch| matches!(ch, '\n' | '\r' | '\t'))
    }

    /// The written text, and whether a code symbol was spoken.
    pub(super) fn finish(self) -> (String, bool) {
        (self.out, self.code)
    }
}
