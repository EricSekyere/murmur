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
