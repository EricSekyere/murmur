//! Code said as intent rather than syntax: "loop over users" is
//! `for user in users:` in Python and `for (const user of users) {` in
//! JavaScript, and "set total to zero" is `total = 0`. Code mode only, since
//! in a sentence "set the table" is English.
//!
//! A phrase matches one pattern whole. Each slot is written by the ordinary
//! code pipeline (names in the file's style, digits, operators), and the
//! language gives the statement its shape.

use std::sync::OnceLock;

use super::code_language::CodeLanguage;
use super::code_templates::{
    Step, class_header, count_loop, each_loop, function_header, if_then, print_line, step,
};
use crate::command::{CaseStyle, Grammar, Match, SlotValue, format_identifier};

/// Patterns in priority order: the first to match the whole phrase wins, so a
/// longer form ("log x to the console", "call f with x") precedes its prefix.
const PATTERNS: &[(&str, &str)] = &[
    ("each", "(for each|for every) {item} (in|of) {collection}"),
    ("over", "(loop|iterate|go) (over|through) {collection}"),
    ("times", "(loop|repeat) {count} times"),
    ("range", "for {index} from {start} to {end}"),
    ("count", "(loop|count) from {start} to {end}"),
    ("set", "set {target} (to|equal to) {value}"),
    ("add", "(increment|increase) {target} by {amount}"),
    ("increment", "increment {target}"),
    ("subtract", "(decrement|decrease) {target} by {amount}"),
    ("decrement", "decrement {target}"),
    ("add", "add {amount} to {target}"),
    ("subtract", "subtract {amount} from {target}"),
    ("print", "log {value} to the console"),
    ("print", "(console log|print out|print|log) {value}"),
    ("call", "call {function} with {arguments}"),
    ("call", "call {function}"),
    (
        "function",
        "[define|create|make|write] [a|an] function [called|named] {name} \
         (taking|that takes|with parameters|with arguments|with) {parameters}",
    ),
    (
        "function",
        "[define|create|make|write] [a|an] function [called|named] {name}",
    ),
    (
        "class",
        "(define|create|make) [a|an] class [called|named] {name}",
    ),
    ("if", "if {condition} then {body}"),
];

/// A phrase longer than this is not one statement said as intent, and the
/// matcher's backtracking stays bounded.
const MAX_INTENT_WORDS: usize = 40;

/// The code for `phrase` said as intent, or `None` when it is syntax (or
/// prose) for the rest of the pipeline. `expression` writes one slot the way
/// code mode writes code: "max size" as `max_size`, "ten" as `10`.
pub(super) fn scaffold(
    phrase: &str,
    language: CodeLanguage,
    expression: &dyn Fn(&str) -> String,
) -> Option<String> {
    if phrase.split_whitespace().count() > MAX_INTENT_WORDS || spans_lines(phrase) {
        return None;
    }
    // The speech model's commas ("If x is greater than ten, then print x.")
    // become words of their own, so a pattern's "then" still matches.
    let matched = grammar().match_phrase_keeping_case(&phrase.replace(", ", " , "))?;
    let slots = Slots {
        matched: &matched,
        expression,
    };
    render(&matched.command_id, &slots, language)
}

fn grammar() -> &'static Grammar {
    static GRAMMAR: OnceLock<Grammar> = OnceLock::new();
    GRAMMAR.get_or_init(|| {
        let mut grammar = Grammar::new();
        for (id, pattern) in PATTERNS {
            if let Err(error) = grammar.add(*id, *pattern) {
                tracing::warn!(id, %error, "code intent pattern did not compile");
            }
        }
        grammar
    })
}

/// A spoken new line splits the phrase into lines, each its own statement.
fn spans_lines(phrase: &str) -> bool {
    let phrase = phrase.to_lowercase();
    phrase.contains('\n')
        || ["new line", "newline", "new paragraph"]
            .iter()
            .any(|layout| phrase.contains(layout))
}

fn render(id: &str, slots: &Slots<'_>, language: CodeLanguage) -> Option<String> {
    Some(match id {
        "each" => each_loop(&slots.name("item"), &slots.name("collection"), language),
        "over" => {
            let collection = slots.name("collection");
            each_loop(&item_name(&collection, language), &collection, language)
        }
        "times" => count_loop(None, "0", &slots.code("count"), language),
        "range" => {
            let index = slots.name("index");
            count_loop(
                Some(&index),
                &slots.code("start"),
                &slots.code("end"),
                language,
            )
        }
        "count" => count_loop(None, &slots.code("start"), &slots.code("end"), language),
        "set" => format!("{} = {}", slots.name("target"), slots.code("value")),
        "add" | "subtract" => {
            let amount = slots.code("amount");
            let way = if id == "add" { Step::Up } else { Step::Down };
            step(&slots.name("target"), way, Some(&amount), language)
        }
        "increment" | "decrement" => {
            let way = if id == "increment" {
                Step::Up
            } else {
                Step::Down
            };
            step(&slots.name("target"), way, None, language)
        }
        "print" if !opens_with_paren(&slots.spoken("value")) => {
            print_line(&slots.code("value"), language)
        }
        "call" => format!("{}({})", slots.name("function"), slots.list("arguments")),
        "function" if !spoken_brackets(&slots.spoken("name"), &slots.spoken("parameters")) => {
            function_header(&slots.name("name"), &slots.list("parameters"), language)
        }
        "class" => class_header(&slots.type_name("name"), language),
        "if" => {
            let body = slots.spoken("body");
            let body =
                scaffold(&body, language, slots.expression).unwrap_or_else(|| slots.write(&body));
            if_then(&slots.code("condition"), &body, language)
        }
        _ => return None,
    })
}

/// The matched slots, written as code on demand.
struct Slots<'a> {
    matched: &'a Match,
    expression: &'a dyn Fn(&str) -> String,
}

impl Slots<'_> {
    /// The slot's words as spoken, with the model's commas back in place.
    fn spoken(&self, slot: &str) -> String {
        match self.matched.slots.get(slot) {
            Some(SlotValue::Text(text)) => text
                .replace(" ,", ",")
                .trim_matches(|ch: char| ch == ',' || ch.is_whitespace())
                .to_string(),
            _ => String::new(),
        }
    }

    fn code(&self, slot: &str) -> String {
        self.write(&self.spoken(slot))
    }

    /// Spoken words as code, without the "the" that natural speech puts
    /// before a name: "if the count is over ten" is about `count`.
    fn write(&self, spoken: &str) -> String {
        (self.expression)(&without_the(spoken))
    }

    /// A name, without the article it was said with: "the total" is `total`.
    fn name(&self, slot: &str) -> String {
        (self.expression)(without_article(&self.spoken(slot)))
    }

    fn type_name(&self, slot: &str) -> String {
        format_identifier(without_article(&self.spoken(slot)), CaseStyle::Pascal)
    }

    /// "a and b" or "a comma b" as `a, b`.
    fn list(&self, slot: &str) -> String {
        list_items(&self.spoken(slot))
            .iter()
            .map(|item| (self.expression)(item))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// `spoken` without "the", except inside a spoken string.
fn without_the(spoken: &str) -> String {
    let mut quoted = false;
    spoken
        .split_whitespace()
        .filter(|word| {
            let lower = word.to_lowercase();
            if matches!(lower.as_str(), "quote" | "backtick") {
                quoted = !quoted;
            }
            quoted || lower != "the"
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn without_article(spoken: &str) -> &str {
    match spoken.split_once(' ') {
        Some((article, rest)) if ["the", "a", "an"].contains(&article.to_lowercase().as_str()) => {
            rest
        }
        _ => spoken,
    }
}

/// The items of a spoken list, split at "and", "comma" or the model's comma,
/// but not inside a spoken string: "double quote rock and roll double quote"
/// is one item.
fn list_items(spoken: &str) -> Vec<String> {
    let mut items = vec![String::new()];
    let mut quoted = false;
    for word in spoken.split_whitespace() {
        let bare = word.trim_end_matches(',');
        let lower = bare.to_lowercase();
        if matches!(lower.as_str(), "quote" | "backtick") {
            quoted = !quoted;
        }
        let separator = !quoted && matches!(lower.as_str(), "and" | "comma");
        if !separator && let Some(item) = items.last_mut() {
            if !item.is_empty() {
                item.push(' ');
            }
            item.push_str(if quoted { word } else { bare });
        }
        if separator || (!quoted && word.ends_with(',')) {
            items.push(String::new());
        }
    }
    items.retain(|item| !item.is_empty());
    items
}

/// "print open paren x close paren" is syntax already.
fn opens_with_paren(spoken: &str) -> bool {
    let lower = spoken.to_lowercase();
    lower.starts_with('(') || lower.starts_with("open paren") || lower.starts_with("paren")
}

/// "function add open paren a close paren open brace" is syntax already.
fn spoken_brackets(name: &str, parameters: &str) -> bool {
    [name, parameters].iter().any(|spoken| {
        let lower = spoken.to_lowercase();
        lower.contains(['(', '{']) || lower.contains("paren") || lower.contains("brace")
    })
}

/// "loop over users" names its item `user`; a collection with no plural to
/// undo ("data") gives `item`.
fn item_name(collection: &str, language: CodeLanguage) -> String {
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

#[cfg(test)]
mod tests {
    use super::*;
    use CodeLanguage::{Go, Java, JavaScript, Python, Rust, TypeScript};

    /// Stands in for the code pipeline: joins words with `_`, and spells the
    /// numbers the tests use.
    fn written(slot: &str) -> String {
        match slot {
            "zero" => "0".to_string(),
            "one" => "1".to_string(),
            "two" => "2".to_string(),
            "ten" => "10".to_string(),
            _ => slot.to_lowercase().replace(' ', "_"),
        }
    }

    fn intent(phrase: &str, language: CodeLanguage) -> Option<String> {
        scaffold(phrase, language, &written)
    }

    #[test]
    fn every_pattern_compiles() {
        for (id, pattern) in PATTERNS {
            assert!(Grammar::new().add(*id, *pattern).is_ok(), "{pattern}");
        }
    }

    #[test]
    fn a_loop_over_a_collection_names_its_item() {
        let said = "loop over the users";
        assert_eq!(intent(said, Python).as_deref(), Some("for user in users:"));
        assert_eq!(
            intent(said, JavaScript).as_deref(),
            Some("for (const user of users) {")
        );
        assert_eq!(
            intent(said, Java).as_deref(),
            Some("for (var user : users) {")
        );
        assert_eq!(
            intent(said, Go).as_deref(),
            Some("for _, user := range users {")
        );
        assert_eq!(intent(said, Rust).as_deref(), Some("for user in &users {"));
        assert_eq!(
            intent("For each entry in the log entries.", Python).as_deref(),
            Some("for entry in log_entries:")
        );
    }

    #[test]
    fn an_item_comes_from_the_collections_last_word() {
        assert_eq!(item_name("activeUsers", JavaScript), "user");
        assert_eq!(item_name("self.classes", Python), "item");
        assert_eq!(item_name("addresses", Python), "address");
        assert_eq!(item_name("entries", Python), "entry");
        assert_eq!(item_name("data", Python), "item");
    }

    #[test]
    fn a_counted_loop_takes_each_languages_shape() {
        assert_eq!(
            intent("repeat ten times", Python).as_deref(),
            Some("for _ in range(10):")
        );
        assert_eq!(
            intent("loop ten times", TypeScript).as_deref(),
            Some("for (let i = 0; i < 10; i++) {")
        );
        assert_eq!(
            intent("for i from one to ten", Python).as_deref(),
            Some("for i in range(1, 10):")
        );
        assert_eq!(
            intent("for i from zero to ten", Rust).as_deref(),
            Some("for i in 0..10 {")
        );
        assert_eq!(
            intent("loop from zero to ten", Go).as_deref(),
            Some("for i := 0; i < 10; i++ {")
        );
    }

    #[test]
    fn assignment_and_steps() {
        assert_eq!(
            intent("Set the total to zero.", Python).as_deref(),
            Some("total = 0")
        );
        assert_eq!(
            intent("increment count", Python).as_deref(),
            Some("count += 1")
        );
        assert_eq!(
            intent("increment count", JavaScript).as_deref(),
            Some("count++")
        );
        assert_eq!(
            intent("decrement retries by two", Go).as_deref(),
            Some("retries -= 2")
        );
        assert_eq!(
            intent("add ten to score", Java).as_deref(),
            Some("score += 10")
        );
    }

    #[test]
    fn calls_and_printing() {
        assert_eq!(
            intent("call show results with sum and count", JavaScript).as_deref(),
            Some("show_results(sum, count)")
        );
        assert_eq!(intent("call main", Go).as_deref(), Some("main()"));
        assert_eq!(intent("print x", Python).as_deref(), Some("print(x)"));
        assert_eq!(
            intent("log x to the console", JavaScript).as_deref(),
            Some("console.log(x)")
        );
        assert_eq!(
            intent("print x", Rust).as_deref(),
            Some("println!(\"{}\", x)")
        );
        assert_eq!(intent("print open paren x close paren", Python), None);
    }

    #[test]
    fn function_and_class_headers() {
        assert_eq!(
            intent(
                "define a function called get user taking id and name",
                Python
            )
            .as_deref(),
            Some("def get_user(id, name):")
        );
        assert_eq!(
            intent("function main", JavaScript).as_deref(),
            Some("function main() {")
        );
        assert_eq!(
            intent("create a class called user account", Go).as_deref(),
            Some("type UserAccount struct {")
        );
        assert_eq!(
            intent(
                "function add open paren a close paren open brace",
                JavaScript
            ),
            None
        );
    }

    #[test]
    fn a_condition_with_its_body() {
        assert_eq!(
            intent("If x, then print x.", Python).as_deref(),
            Some("if x: print(x)")
        );
        assert_eq!(
            intent("if done then call finish", JavaScript).as_deref(),
            Some("if (done) finish()")
        );
        assert_eq!(
            intent("if done then return", Rust).as_deref(),
            Some("if done { return }")
        );
    }

    #[test]
    fn the_is_dropped_outside_strings() {
        assert_eq!(
            without_the("the count and double quote the end double quote"),
            "count and double quote the end double quote"
        );
        assert_eq!(
            intent("If the count is over ten, then print the count.", Python).as_deref(),
            Some("if count_is_over_ten: print(count)")
        );
    }

    #[test]
    fn a_list_keeps_its_strings_whole() {
        assert_eq!(
            list_items("double quote rock and roll double quote and x"),
            ["double quote rock and roll double quote", "x"]
        );
        assert_eq!(list_items("a, b comma c"), ["a", "b", "c"]);
    }

    #[test]
    fn syntax_and_sentences_are_not_intents() {
        assert_eq!(intent("for i in x", Python), None);
        assert_eq!(intent("x equals ten", Python), None);
        assert_eq!(intent("set x to ten new line set y to two", Python), None);
    }
}
