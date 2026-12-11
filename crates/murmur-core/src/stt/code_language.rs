//! The programming language the user is dictating into, read from the editor
//! window, and the words that make a phrase code in that language.
//!
//! A phrase with no spoken symbol ("for i in range ten") looks like prose
//! until the language is known; in a Python file its leading `for` says code.

use super::code_dictation::tokens;
use crate::command::CaseStyle;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeLanguage {
    Python,
    JavaScript,
    TypeScript,
    Rust,
    Go,
    Java,
}

/// Editor processes whose window title names the open file. Other apps are
/// never read, so a browser tab titled "main.py" does not turn on code mode.
const EDITORS: &[&str] = &[
    "code",
    "code - insiders",
    "cursor",
    "windsurf",
    "vscodium",
    "codium",
    "sublime_text",
    "notepad++",
    "idea64",
    "pycharm64",
    "webstorm64",
    "goland64",
    "rustrover64",
    "clion64",
];

const EXTENSIONS: &[(&str, CodeLanguage)] = &[
    ("py", CodeLanguage::Python),
    ("pyw", CodeLanguage::Python),
    ("pyi", CodeLanguage::Python),
    ("js", CodeLanguage::JavaScript),
    ("jsx", CodeLanguage::JavaScript),
    ("mjs", CodeLanguage::JavaScript),
    ("cjs", CodeLanguage::JavaScript),
    ("ts", CodeLanguage::TypeScript),
    ("tsx", CodeLanguage::TypeScript),
    ("mts", CodeLanguage::TypeScript),
    ("cts", CodeLanguage::TypeScript),
    ("rs", CodeLanguage::Rust),
    ("go", CodeLanguage::Go),
    ("java", CodeLanguage::Java),
];

/// How a language is said, longest first so "java script" is not Java.
const SPOKEN_NAMES: &[(&str, CodeLanguage)] = &[
    ("java script", CodeLanguage::JavaScript),
    ("javascript", CodeLanguage::JavaScript),
    ("type script", CodeLanguage::TypeScript),
    ("typescript", CodeLanguage::TypeScript),
    ("python", CodeLanguage::Python),
    ("golang", CodeLanguage::Go),
    ("go", CodeLanguage::Go),
    ("rust", CodeLanguage::Rust),
    ("java", CodeLanguage::Java),
];

/// `text` after its opening `words`, matched whole and without case.
fn after_words<'a>(text: &'a str, words: &str) -> Option<&'a str> {
    let head = text.get(..words.len())?;
    let rest = &text[words.len()..];
    (head.eq_ignore_ascii_case(words) && !rest.starts_with(char::is_alphanumeric))
        .then(|| rest.trim_start())
}

/// Words that open a line of code in each language. Operators such as `and`
/// or `in` are left out: they never start a line but often start a sentence.
const PYTHON: &[&str] = &[
    "assert", "async", "await", "break", "class", "continue", "def", "del", "elif", "else",
    "except", "finally", "for", "from", "global", "if", "import", "lambda", "nonlocal", "pass",
    "print", "raise", "return", "try", "while", "with", "yield",
];
const JAVASCRIPT: &[&str] = &[
    "async", "await", "break", "case", "catch", "class", "const", "console", "continue", "default",
    "delete", "do", "else", "export", "finally", "for", "function", "if", "import", "let", "new",
    "return", "switch", "throw", "try", "typeof", "var", "while", "yield",
];
/// TypeScript's own words; it also takes every JavaScript keyword.
const TYPESCRIPT: &[&str] = &[
    "abstract",
    "declare",
    "enum",
    "implements",
    "interface",
    "namespace",
    "private",
    "protected",
    "public",
    "readonly",
    "type",
];
const RUST: &[&str] = &[
    "async", "await", "break", "const", "continue", "else", "enum", "fn", "for", "if", "impl",
    "let", "loop", "match", "mod", "mut", "pub", "return", "static", "struct", "trait", "type",
    "unsafe", "use", "where", "while",
];
const GO: &[&str] = &[
    "break", "case", "const", "continue", "defer", "else", "for", "func", "if", "import",
    "package", "return", "struct", "switch", "type", "var",
];
const JAVA: &[&str] = &[
    "boolean",
    "break",
    "case",
    "catch",
    "char",
    "class",
    "continue",
    "do",
    "double",
    "else",
    "final",
    "finally",
    "float",
    "for",
    "if",
    "import",
    "int",
    "interface",
    "long",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "static",
    "switch",
    "throw",
    "try",
    "void",
    "while",
];

/// Syntax that is not a line opener but is never part of a name, so code
/// mode leaves it apart: `if user is not done`, `import useState from 'react'`.
const PYTHON_SYNTAX: &[&str] = &[
    "and", "as", "in", "is", "not", "or", "none", "true", "false",
];
const JAVASCRIPT_SYNTAX: &[&str] = &[
    "as",
    "extends",
    "false",
    "from",
    "in",
    "instanceof",
    "null",
    "of",
    "super",
    "this",
    "true",
    "undefined",
    "void",
];
const TYPESCRIPT_SYNTAX: &[&str] = &[
    "any", "boolean", "keyof", "never", "number", "string", "unknown",
];
const RUST_SYNTAX: &[&str] = &[
    "as", "bool", "crate", "dyn", "extern", "false", "in", "move", "ref", "self", "str", "super",
    "true",
];
const GO_SYNTAX: &[&str] = &[
    "bool",
    "chan",
    "default",
    "fallthrough",
    "go",
    "goto",
    "int",
    "interface",
    "map",
    "nil",
    "range",
    "select",
    "string",
    "true",
    "false",
];
const JAVA_SYNTAX: &[&str] = &[
    "abstract",
    "byte",
    "default",
    "enum",
    "extends",
    "false",
    "implements",
    "instanceof",
    "null",
    "short",
    "super",
    "synchronized",
    "this",
    "throws",
    "true",
    "var",
];

/// Words common in English sentences that are never code syntax in these
/// languages. `a`, `it`, `of` and `is` are missing on purpose: they are
/// variable names, a JavaScript `for...of`, or Python's `is`.
const ENGLISH: &[&str] = &[
    "the", "an", "to", "you", "your", "we", "our", "they", "their", "he", "she", "his", "her",
    "him", "them", "my", "me", "was", "were", "been", "be", "have", "has", "had", "would", "could",
    "should", "cannot", "please", "again", "that", "which", "who", "there",
];

impl CodeLanguage {
    /// The language of the file an editor window shows, from the window's
    /// process name (with or without `.exe`) and title. `None` for any other
    /// app, or a title naming no file of a known language.
    pub fn from_window(process: &str, title: &str) -> Option<Self> {
        let process = process.to_ascii_lowercase();
        let process = process.strip_suffix(".exe").unwrap_or(&process);
        if !EDITORS.contains(&process) {
            return None;
        }
        title
            .split_whitespace()
            .map(|word| word.trim_matches(|c: char| !c.is_alphanumeric()))
            .filter_map(|word| {
                word.rsplit_once('.')
                    .map(|(_, ext)| ext.to_ascii_lowercase())
            })
            .find_map(|ext| Self::from_extension(&ext))
    }

    /// A phrase that opens by naming its language, "In Python, loop over
    /// users", as that language and the rest of the phrase. The words say
    /// what a terminal, an untitled file or a chat panel's window cannot.
    /// "In Python." alone names the language with no code to follow, and its
    /// rest is empty.
    pub fn spoken(phrase: &str) -> Option<(Self, &str)> {
        let rest = after_words(phrase.trim_start(), "in")?;
        SPOKEN_NAMES.iter().find_map(|(name, language)| {
            let rest = after_words(rest, name)?
                .trim_start_matches([',', ':'])
                .trim_start();
            let code = if rest.contains(char::is_alphanumeric) {
                rest
            } else {
                ""
            };
            Some((*language, code))
        })
    }

    /// The language's name, for screen readers: "Python".
    pub fn name(self) -> &'static str {
        match self {
            Self::Python => "Python",
            Self::JavaScript => "JavaScript",
            Self::TypeScript => "TypeScript",
            Self::Rust => "Rust",
            Self::Go => "Go",
            Self::Java => "Java",
        }
    }

    /// A short label for a badge: "PY".
    pub fn label(self) -> &'static str {
        match self {
            Self::Python => "PY",
            Self::JavaScript => "JS",
            Self::TypeScript => "TS",
            Self::Rust => "RS",
            Self::Go => "GO",
            Self::Java => "JAVA",
        }
    }

    fn from_extension(ext: &str) -> Option<Self> {
        EXTENSIONS
            .iter()
            .find(|(known, _)| *known == ext)
            .map(|(_, language)| *language)
    }

    fn is_keyword(self, word: &str) -> bool {
        let word = word.to_ascii_lowercase();
        let word = word.as_str();
        match self {
            Self::Python => PYTHON.contains(&word),
            Self::JavaScript => JAVASCRIPT.contains(&word),
            Self::TypeScript => TYPESCRIPT.contains(&word) || JAVASCRIPT.contains(&word),
            Self::Rust => RUST.contains(&word),
            Self::Go => GO.contains(&word),
            Self::Java => JAVA.contains(&word),
        }
    }

    /// A keyword or other syntax word, which code mode never joins into a name.
    pub(super) fn is_reserved(self, word: &str) -> bool {
        let syntax: &[&[&str]] = match self {
            Self::Python => &[PYTHON_SYNTAX],
            Self::JavaScript => &[JAVASCRIPT_SYNTAX],
            Self::TypeScript => &[JAVASCRIPT_SYNTAX, TYPESCRIPT_SYNTAX],
            Self::Rust => &[RUST_SYNTAX],
            Self::Go => &[GO_SYNTAX],
            Self::Java => &[JAVA_SYNTAX],
        };
        self.is_keyword(word) || syntax.iter().any(|words| words.contains(&word))
    }

    /// A keyword followed by a type name, which code mode writes in Pascal
    /// case: `class User`, `new Map`, `except ValueError`. Java's `@` is one
    /// too, since an annotation is a type: `@Override`.
    pub(super) fn introduces_type(self, word: &str) -> bool {
        let introducers: &[&str] = match self {
            Self::Python => &["class", "except"],
            Self::JavaScript => &["class", "extends", "new", "instanceof"],
            Self::TypeScript => &[
                "class",
                "extends",
                "new",
                "instanceof",
                "interface",
                "implements",
                "type",
                "enum",
            ],
            Self::Java => &[
                "class",
                "extends",
                "new",
                "instanceof",
                "interface",
                "implements",
                "enum",
                "throws",
                "@",
            ],
            Self::Rust => &["struct", "enum", "trait", "impl"],
            Self::Go => &[],
        };
        introducers.contains(&word)
    }

    /// How code mode joins plain words into a name.
    pub(super) fn name_style(self) -> CaseStyle {
        match self {
            Self::Python | Self::Rust => CaseStyle::Snake,
            Self::JavaScript | Self::TypeScript | Self::Go | Self::Java => CaseStyle::Camel,
        }
    }

    /// Dunder names are Python's, so `def __init__` is spaced from its keyword
    /// whatever language the editor shows.
    pub(super) fn is_python_keyword(word: &str) -> bool {
        Self::Python.is_keyword(word)
    }

    /// Whether `text` reads as a line of code: it opens with one of this
    /// language's keywords, says more than that keyword, and has none of the
    /// words only English uses. The window title cannot tell the code pane from
    /// an editor's chat panel, so "If the tests fail, fix them" and a lone
    /// "Continue." stay sentences; code mode is for when they are code.
    pub(super) fn opens_code_line(self, text: &str) -> bool {
        let words: Vec<_> = tokens(text)
            .into_iter()
            .filter(|word| word.text.starts_with(char::is_alphanumeric))
            .collect();
        words.len() > 1
            && self.is_keyword(words[0].text)
            && !words
                .iter()
                .any(|word| ENGLISH.contains(&word.text.to_ascii_lowercase().as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editors_name_the_open_files_language() {
        for (process, title, language) in [
            (
                "Code.exe",
                "● main.py - voitex - Visual Studio Code",
                CodeLanguage::Python,
            ),
            (
                "Cursor.exe",
                "app.tsx - web - Cursor",
                CodeLanguage::TypeScript,
            ),
            ("idea64.exe", "voitex – Main.java", CodeLanguage::Java),
            (
                "sublime_text.exe",
                "C:\\src\\lib.rs (voitex) - Sublime Text",
                CodeLanguage::Rust,
            ),
            (
                "code",
                "server.go - api - Visual Studio Code",
                CodeLanguage::Go,
            ),
            (
                "Code.exe",
                "index.js - site - Visual Studio Code",
                CodeLanguage::JavaScript,
            ),
        ] {
            assert_eq!(
                CodeLanguage::from_window(process, title),
                Some(language),
                "{title}"
            );
        }
    }

    #[test]
    fn other_apps_and_other_files_have_no_language() {
        for (process, title) in [
            ("firefox.exe", "main.py · GitHub"),
            ("Code.exe", "README.md - voitex - Visual Studio Code"),
            ("Code.exe", "Untitled-1 - Visual Studio Code"),
            ("Code.exe", "Welcome - Visual Studio Code"),
            ("WindowsTerminal.exe", "main.py"),
        ] {
            assert_eq!(CodeLanguage::from_window(process, title), None, "{title}");
        }
    }

    #[test]
    fn a_phrase_is_code_when_it_opens_with_a_keyword_of_the_language() {
        assert!(CodeLanguage::Python.opens_code_line("For i in x"));
        assert!(CodeLanguage::Python.opens_code_line("for item in items"));
        assert!(CodeLanguage::TypeScript.opens_code_line("const x"));
        assert!(CodeLanguage::TypeScript.opens_code_line("interface User"));
        assert!(!CodeLanguage::JavaScript.opens_code_line("interface User"));
        assert!(!CodeLanguage::Python.opens_code_line("Hello there"));
        assert!(!CodeLanguage::Python.opens_code_line("Formatting matters"));
    }

    #[test]
    fn sentences_that_open_with_a_keyword_stay_sentences() {
        for sentence in [
            "If the tests fail, fix them.",
            "For now we should leave it.",
            "And then run it.",
            "In that case, retry.",
            "Return to the previous screen.",
            "While you are there, update the docs.",
        ] {
            assert!(
                !CodeLanguage::Python.opens_code_line(sentence),
                "{sentence}"
            );
        }
    }

    #[test]
    fn a_phrase_can_name_its_language() {
        assert_eq!(
            CodeLanguage::spoken("In Python, loop over users."),
            Some((CodeLanguage::Python, "loop over users."))
        );
        assert_eq!(
            CodeLanguage::spoken("in java script set x to ten"),
            Some((CodeLanguage::JavaScript, "set x to ten"))
        );
        assert_eq!(
            CodeLanguage::spoken("in Java: print x"),
            Some((CodeLanguage::Java, "print x"))
        );
        assert_eq!(CodeLanguage::spoken("in pythonic style"), None);
        assert_eq!(
            CodeLanguage::spoken("in Python."),
            Some((CodeLanguage::Python, ""))
        );
        // Not Java followed by "script".
        assert_eq!(
            CodeLanguage::spoken("In java script."),
            Some((CodeLanguage::JavaScript, ""))
        );
        assert_eq!(CodeLanguage::spoken("index equals zero"), None);
    }
}
