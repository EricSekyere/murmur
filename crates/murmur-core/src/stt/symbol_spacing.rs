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
            "/=", "=>", "->", "??", "<<", ">>", "+", "-", "*", "%", "^", "&", "|",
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
    ("open angle", (Attach, Tight)),
    ("close angle", (Tight, Preserve)),
];

/// Spoken punctuation people use in prose too, so it does not make a phrase code.
const PROSE_SYMBOLS: &[&str] = &["period", "comma", "colon", "question mark", "exclamation"];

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
        self.code |= !PROSE_SYMBOLS.contains(&spoken);
        let (left, right) = self.spacing(spoken, symbol);
        self.separate(left);
        self.out.push_str(symbol);
        self.right = right;
    }

    fn spacing(&mut self, spoken: &str, symbol: &str) -> (Edge, Edge) {
        if let Some(index) = ["'", "\"", "`"].iter().position(|quote| *quote == symbol) {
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
