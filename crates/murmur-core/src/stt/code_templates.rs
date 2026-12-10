//! How each language writes a statement said as intent: a loop over a
//! collection is `for user in users:` in Python and
//! `for _, user := range users {` in Go.

use super::code_language::CodeLanguage;

fn c_like(language: CodeLanguage) -> bool {
    matches!(
        language,
        CodeLanguage::JavaScript | CodeLanguage::TypeScript | CodeLanguage::Java
    )
}

pub(super) fn each_loop(item: &str, collection: &str, language: CodeLanguage) -> String {
    match language {
        CodeLanguage::Python => format!("for {item} in {collection}:"),
        CodeLanguage::JavaScript | CodeLanguage::TypeScript => {
            format!("for (const {item} of {collection}) {{")
        }
        CodeLanguage::Java => format!("for (var {item} : {collection}) {{"),
        CodeLanguage::Go => format!("for _, {item} := range {collection} {{"),
        // Borrowed, so the loop does not consume a plain collection.
        CodeLanguage::Rust if collection.contains(['(', '&', '.']) => {
            format!("for {item} in {collection} {{")
        }
        CodeLanguage::Rust => format!("for {item} in &{collection} {{"),
    }
}

/// Plurals the suffix rules get wrong: "cookies" is not `cooky`.
const IRREGULAR_PLURALS: &[(&str, &str)] = &[
    ("aliases", "alias"),
    ("analyses", "analysis"),
    ("buses", "bus"),
    ("children", "child"),
    ("cookies", "cookie"),
    ("indices", "index"),
    ("matrices", "matrix"),
    ("movies", "movie"),
    ("people", "person"),
    ("statuses", "status"),
    ("vertices", "vertex"),
    ("zombies", "zombie"),
];

/// The same word in both numbers, so the loop's item cannot be named for it.
const SAME_IN_PLURAL: &[&str] = &["news", "series", "species"];

/// "loop over users" names its item `user`; a collection with no plural to
/// undo ("data") gives `item`.
pub(super) fn item_name(collection: &str, language: CodeLanguage) -> String {
    let last = collection
        .rsplit(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
        .find(|part| !part.is_empty())
        .unwrap_or_default();
    let segment = last.rsplit('_').next().unwrap_or(last);
    let segment = segment
        .rfind(char::is_uppercase)
        .map_or(segment, |at| &segment[at..]);
    singular(&segment.to_lowercase())
        .filter(|item| !language.is_reserved(item))
        .unwrap_or_else(|| "item".to_string())
}

fn singular(word: &str) -> Option<String> {
    if SAME_IN_PLURAL.contains(&word) {
        return None;
    }
    if let Some((_, one)) = IRREGULAR_PLURALS.iter().find(|(many, _)| *many == word) {
        return Some((*one).to_string());
    }
    let stem = if let Some(stem) = word.strip_suffix("ies") {
        format!("{stem}y")
    } else if ["sses", "xes", "ches", "shes"]
        .iter()
        .any(|suffix| word.ends_with(suffix))
    {
        word[..word.len() - 2].to_string()
    } else if word.ends_with('s') && !word.ends_with("ss") {
        word[..word.len() - 1].to_string()
    } else {
        return None;
    };
    (stem.len() > 1 && stem.chars().all(|ch| ch.is_ascii_alphabetic())).then_some(stem)
}

/// A loop from `start` up to, not including, `end`, as Python's `range` reads.
/// Without a spoken index, Python and Rust leave it unnamed.
pub(super) fn count_loop(
    index: Option<&str>,
    start: &str,
    end: &str,
    language: CodeLanguage,
) -> String {
    let unnamed = if matches!(language, CodeLanguage::Python | CodeLanguage::Rust) {
        "_"
    } else {
        "i"
    };
    let i = index.unwrap_or(unnamed);
    match language {
        CodeLanguage::Python if start == "0" => format!("for {i} in range({end}):"),
        CodeLanguage::Python => format!("for {i} in range({start}, {end}):"),
        CodeLanguage::Rust => format!("for {i} in {start}..{end} {{"),
        CodeLanguage::Go => format!("for {i} := {start}; {i} < {end}; {i}++ {{"),
        CodeLanguage::Java => format!("for (int {i} = {start}; {i} < {end}; {i}++) {{"),
        CodeLanguage::JavaScript | CodeLanguage::TypeScript => {
            format!("for (let {i} = {start}; {i} < {end}; {i}++) {{")
        }
    }
}

/// Which way "increment", "add", "decrement" or "subtract" moves a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    Up,
    Down,
}

/// `count += 1`, or `count++` where the language has it.
pub(super) fn step(
    target: &str,
    way: Step,
    amount: Option<&str>,
    language: CodeLanguage,
) -> String {
    let sign = match way {
        Step::Up => '+',
        Step::Down => '-',
    };
    match amount {
        None if !matches!(language, CodeLanguage::Python | CodeLanguage::Rust) => {
            format!("{target}{sign}{sign}")
        }
        None => format!("{target} {sign}= 1"),
        Some(amount) => format!("{target} {sign}= {amount}"),
    }
}

pub(super) fn print_line(value: &str, language: CodeLanguage) -> String {
    match language {
        CodeLanguage::Python => format!("print({value})"),
        CodeLanguage::JavaScript | CodeLanguage::TypeScript => format!("console.log({value})"),
        CodeLanguage::Rust => format!("println!(\"{{}}\", {value})"),
        CodeLanguage::Go => format!("fmt.Println({value})"),
        CodeLanguage::Java => format!("System.out.println({value})"),
    }
}

/// The parameters are as spoken; a typed language's types are the user's.
pub(super) fn function_header(name: &str, parameters: &str, language: CodeLanguage) -> String {
    match language {
        CodeLanguage::Python => format!("def {name}({parameters}):"),
        CodeLanguage::JavaScript | CodeLanguage::TypeScript => {
            format!("function {name}({parameters}) {{")
        }
        CodeLanguage::Rust => format!("fn {name}({parameters}) {{"),
        CodeLanguage::Go => format!("func {name}({parameters}) {{"),
        CodeLanguage::Java => format!("void {name}({parameters}) {{"),
    }
}

pub(super) fn class_header(name: &str, language: CodeLanguage) -> String {
    match language {
        CodeLanguage::Python => format!("class {name}:"),
        CodeLanguage::Rust => format!("struct {name} {{"),
        CodeLanguage::Go => format!("type {name} struct {{"),
        CodeLanguage::JavaScript | CodeLanguage::TypeScript | CodeLanguage::Java => {
            format!("class {name} {{")
        }
    }
}

pub(super) fn if_then(condition: &str, body: &str, language: CodeLanguage) -> String {
    match language {
        CodeLanguage::Python => format!("if {condition}: {body}"),
        _ if c_like(language) => format!("if ({condition}) {body}"),
        _ => format!("if {condition} {{ {body} }}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use CodeLanguage::{JavaScript, Python};

    #[test]
    fn an_item_comes_from_the_collections_last_word() {
        assert_eq!(item_name("activeUsers", JavaScript), "user");
        assert_eq!(item_name("self.classes", Python), "item");
        assert_eq!(item_name("addresses", Python), "address");
        assert_eq!(item_name("entries", Python), "entry");
        assert_eq!(item_name("data", Python), "item");
    }

    #[test]
    fn irregular_plurals_name_their_item() {
        assert_eq!(item_name("cookies", Python), "cookie");
        assert_eq!(item_name("user_statuses", Python), "status");
        assert_eq!(item_name("people", JavaScript), "person");
        assert_eq!(item_name("indices", Python), "index");
        assert_eq!(item_name("series", Python), "item");
    }
}
