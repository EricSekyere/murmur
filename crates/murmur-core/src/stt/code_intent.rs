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
    Step, class_header, count_loop, each_loop, function_header, if_then, item_name, print_line,
    step,
};
use super::intent_slots::{Slots, hold_strings};
use crate::command::Grammar;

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
    // Trimmed first, so the model's full stop is not held inside a closing
    // string.
    let (held, strings) = hold_strings(phrase.trim_end().trim_end_matches(['.', '!', '?']));
    // The speech model's commas ("If x is greater than ten, then print x.")
    // become words of their own, so a pattern's "then" still matches.
    let matched = grammar().match_phrase_keeping_case(&held.replace(", ", " , "))?;
    let slots = Slots {
        matched: &matched,
        strings: &strings,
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
        "print" if !slots.opens_with_paren("value") => print_line(&slots.code("value"), language),
        // "call get user open paren id close paren" says the call in full.
        "call" if slots.has_brackets("function") => slots
            .spoken("arguments")
            .is_empty()
            .then(|| slots.code("function"))?,
        "call" => format!("{}({})", slots.name("function"), slots.list("arguments")),
        "function" if !slots.has_brackets("name") && !slots.has_brackets("parameters") => {
            function_header(&slots.name("name"), &slots.list("parameters"), language)
        }
        "class" => class_header(&slots.type_name("name"), language),
        "if" => {
            let body = scaffold(&slots.spoken("body"), language, slots.expression)
                .unwrap_or_else(|| slots.code("body"));
            if_then(&slots.code("condition"), &body, language)
        }
        _ => return None,
    })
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
        assert_eq!(
            intent("call get user open paren id close paren", JavaScript).as_deref(),
            Some("get_user_open_paren_id_close_paren")
        );
        assert_eq!(
            intent("call add with one hundred and five", Python).as_deref(),
            Some("add(one_hundred_and_five)")
        );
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
            intent(
                "print the count and double quote the end double quote",
                Python
            )
            .as_deref(),
            Some("print(count_and_double_quote_the_end_double_quote)")
        );
        assert_eq!(
            intent("If the count is over ten, then print the count.", Python).as_deref(),
            Some("if count_is_over_ten: print(count)")
        );
    }

    #[test]
    fn a_word_inside_a_string_ends_no_slot() {
        assert_eq!(
            intent(
                "if name equals double quote then double quote then return",
                JavaScript
            )
            .as_deref(),
            Some("if (name_equals_double_quote_then_double_quote) return")
        );
        assert_eq!(
            intent(
                "call f with double quote rock and roll double quote and x",
                Go
            )
            .as_deref(),
            Some("f(double_quote_rock_and_roll_double_quote, x)")
        );
        assert_eq!(
            intent("Set message to \"go to bed\".", Python).as_deref(),
            Some("message = \"go_to_bed\"")
        );
    }

    #[test]
    fn syntax_and_sentences_are_not_intents() {
        assert_eq!(intent("for i in x", Python), None);
        assert_eq!(intent("x equals ten", Python), None);
        assert_eq!(intent("set x to ten new line set y to two", Python), None);
    }
}
