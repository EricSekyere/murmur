//! Code mode: every phrase is code, plain words become names in the file's
//! style, and words stay words in strings, comments and after "literally".

use murmur_core::stt::code_language::CodeLanguage::{
    self, Go, Java, JavaScript, Python, Rust, TypeScript,
};
use murmur_core::stt::postprocess::PostProcessor;

fn code(language: CodeLanguage, said: &str) -> String {
    PostProcessor::process_code(said, Some(language))
}

#[test]
fn plain_words_become_one_name_in_the_files_style() {
    assert_eq!(code(Python, "max size equals ten"), "max_size = 10");
    assert_eq!(code(Python, "Max size equals ten."), "max_size = 10");
    assert_eq!(
        code(Python, "def get user open paren user id close paren colon"),
        "def get_user(user_id):"
    );
    assert_eq!(
        code(Python, "self dot max size equals ten"),
        "self.max_size = 10"
    );
    assert_eq!(
        code(JavaScript, "const max size equals ten"),
        "const maxSize = 10"
    );
    assert_eq!(
        code(TypeScript, "function get user open paren id close paren"),
        "function getUser(id)"
    );
    assert_eq!(
        code(Rust, "let mut retry count equals zero"),
        "let mut retry_count = 0"
    );
}

#[test]
fn keywords_stay_apart_from_names() {
    assert_eq!(code(Python, "if user is not done"), "if user is not done:");
    assert_eq!(code(Python, "return max size"), "return max_size");
    assert_eq!(
        code(
            JavaScript,
            "import use state from single quote react single quote"
        ),
        "import useState from 'react'"
    );
}

#[test]
fn a_spoken_casing_command_still_wins() {
    assert_eq!(
        code(
            JavaScript,
            "pascal user equals new pascal user open paren close paren"
        ),
        "User = new User()"
    );
}

#[test]
fn words_stay_words_in_strings_and_comments() {
    assert_eq!(
        code(
            Python,
            "print open paren double quote hello world double quote close paren"
        ),
        "print(\"hello world\")"
    );
    assert_eq!(
        code(Python, "x equals one hash default value"),
        "x = 1  # default value"
    );
}

#[test]
fn literally_keeps_the_next_word_as_spoken() {
    assert_eq!(code(Python, "x equals literally dot"), "x = dot");
    assert_eq!(code(Python, "Literally period."), "period");
    assert_eq!(code(Python, "return literally max size"), "return max size");
    assert_eq!(code(Python, "literally camel case"), "camel case");
}

#[test]
fn without_a_language_words_stay_apart() {
    assert_eq!(
        PostProcessor::process_code("max size equals ten", None),
        "max size = 10"
    );
    assert_eq!(
        PostProcessor::process_code("npm run build", None),
        "npm run build"
    );
}

#[test]
fn a_lone_keyword_is_code_in_code_mode_and_prose_otherwise() {
    for keyword in ["Continue.", "Break.", "Pass."] {
        let bare = keyword.trim_end_matches('.').to_lowercase();
        assert_eq!(code(Python, keyword), bare);
        assert_eq!(PostProcessor::process_in(keyword, Some(Python)), keyword);
    }
}

#[test]
fn developer_mode_reads_ambiguous_sentences_as_prose() {
    for sentence in ["Try again.", "Continue."] {
        assert_eq!(PostProcessor::process_in(sentence, Some(Python)), sentence);
    }
    assert_eq!(
        PostProcessor::process_in("Const values cannot be reassigned.", Some(JavaScript)),
        "Const values cannot be reassigned."
    );
}

#[test]
fn python_writes_its_own_constants_and_blocks() {
    assert_eq!(code(Python, "x equals none"), "x = None");
    assert_eq!(
        code(Python, "if user found equals equals false"),
        "if user_found == False:"
    );
    assert_eq!(code(Python, "def get user"), "def get_user():");
    assert_eq!(code(Python, "at property"), "@property");
    assert_eq!(code(Python, "class user"), "class User:");
    assert_eq!(
        code(Python, "except value error as error"),
        "except ValueError as error:"
    );
    assert_eq!(code(Python, "comment fix this later"), "# fix this later");
}

#[test]
fn the_c_family_writes_its_own_logic_and_conditions() {
    assert_eq!(
        code(JavaScript, "if x triple equals y open brace"),
        "if (x === y) {"
    );
    assert_eq!(
        code(JavaScript, "while not done and retry count less than three"),
        "while (!done && retryCount < 3)"
    );
    assert_eq!(
        code(
            JavaScript,
            "const map equals new map open paren close paren"
        ),
        "const map = new Map()"
    );
    assert_eq!(
        code(TypeScript, "comment fix this later"),
        "// fix this later"
    );
    assert_eq!(code(Rust, "pub mod utils"), "pub mod utils");
    assert_eq!(code(Rust, "let y equals x mod two"), "let y = x % 2");
    assert_eq!(code(Java, "at override"), "@Override");
    assert_eq!(
        code(
            Java,
            "at suppress warnings open paren double quote unchecked double quote close paren"
        ),
        "@SuppressWarnings(\"unchecked\")"
    );
}

#[test]
fn operator_words_are_code_only_in_a_code_phrase() {
    assert_eq!(
        code(Python, "area equals width times height"),
        "area = width * height"
    );
    assert_eq!(code(Python, "y equals x to the power of two"), "y = x ** 2");
    assert_eq!(code(Python, "items equals empty list"), "items = []");
    // "times" is also a name.
    assert_eq!(code(Python, "for t in times"), "for t in times:");
    assert_eq!(code(Python, "times equals empty list"), "times = []");
    assert_eq!(code(Python, "x times equals two"), "x *= 2");
    assert_eq!(
        code(
            Python,
            "total equals price times open paren one plus tax close paren"
        ),
        "total = price * (1 + tax)"
    );
    assert_eq!(
        PostProcessor::process_prose("I said it three times."),
        "I said it three times."
    );
}

#[test]
fn the_speech_models_punctuation_becomes_layout() {
    assert_eq!(code(Python, "Else, if x greater than ten."), "elif x > 10:");
    assert_eq!(
        code(Python, "If x is greater than ten, return y."),
        "if x > 10: return y"
    );
    assert_eq!(code(JavaScript, "if not done return"), "if (!done) return");
    assert_eq!(
        code(
            JavaScript,
            "if x greater than zero open brace return true semicolon close brace"
        ),
        "if (x > 0) { return true; }"
    );
}

#[test]
fn soft_keywords_and_short_names_survive() {
    assert_eq!(code(Python, "match status"), "match status:");
    assert_eq!(
        code(Python, "match equals re dot match open paren x close paren"),
        "match = re.match(x)"
    );
    assert_eq!(
        code(Go, "if err not equals nil open brace"),
        "if err != nil {"
    );
}

#[test]
fn only_the_files_own_comment_marker_starts_a_comment() {
    assert_eq!(
        code(Python, "x equals ten double slash max size"),
        "x = 10 // max_size"
    );
    assert_eq!(
        code(JavaScript, "this dot hash enabled equals not ready"),
        "this.#enabled = !ready"
    );
    assert_eq!(
        code(JavaScript, "x equals double quote good times double quote"),
        "x = \"good times\""
    );
    assert_eq!(
        code(
            JavaScript,
            "x equals double quote a backslash double quote b double quote"
        ),
        "x = \"a\\\" b\""
    );
}

#[test]
fn intent_becomes_the_statement_it_describes() {
    assert_eq!(code(Python, "Loop over the users."), "for user in users:");
    assert_eq!(
        code(JavaScript, "Loop over the users."),
        "for (const user of users) {"
    );
    assert_eq!(
        code(Go, "For each user in users."),
        "for _, user := range users {"
    );
    assert_eq!(code(Rust, "Loop over the users."), "for user in &users {");
    assert_eq!(code(Java, "Print total."), "System.out.println(total)");
    assert_eq!(code(Python, "Set max size to ten."), "max_size = 10");
    assert_eq!(code(JavaScript, "Set max size to ten."), "maxSize = 10");
    assert_eq!(
        code(
            Python,
            "If the count is greater than ten, then print the count."
        ),
        "if count > 10: print(count)"
    );
    assert_eq!(
        code(
            Python,
            "Define a function called fetch data taking url and retries."
        ),
        "def fetch_data(url, retries):"
    );
    assert_eq!(
        code(TypeScript, "Create a class called http client."),
        "class HttpClient {"
    );
}

#[test]
fn intent_slots_keep_strings_as_spoken() {
    assert_eq!(
        code(Python, "set name to double quote Bob Smith double quote"),
        "name = \"Bob Smith\""
    );
    assert_eq!(
        code(
            JavaScript,
            "call greet with double quote rock and roll double quote and x"
        ),
        "greet(\"rock and roll\", x)"
    );
}

#[test]
fn a_phrase_can_name_its_language() {
    assert_eq!(
        PostProcessor::process_code("In Python, loop over users.", None),
        "for user in users:"
    );
    assert_eq!(code(Python, "In Rust, print x."), "println!(\"{}\", x)");
}

#[test]
fn intent_is_code_mode_only() {
    for sentence in [
        "Loop over the users.",
        "Set the table to ten.",
        "Print the report.",
    ] {
        assert_eq!(PostProcessor::process_in(sentence, Some(Python)), sentence);
    }
    assert_eq!(code(Python, "print open paren x close paren"), "print(x)");
}

#[test]
fn intent_slots_keep_strings_and_numbers_whole() {
    assert_eq!(
        code(JavaScript, "call add with one hundred and five"),
        "add(105)"
    );
    assert_eq!(
        code(
            JavaScript,
            "if done then call log with double quote then double quote"
        ),
        "if (done) log(\"then\")"
    );
    assert_eq!(
        code(
            Python,
            "if name is equal to double quote then double quote then return"
        ),
        "if name == \"then\": return"
    );
    assert_eq!(
        code(JavaScript, "set greeting to \"hello, world\"."),
        "greeting = \"hello, world\""
    );
}

#[test]
fn a_call_said_with_brackets_is_written_once() {
    assert_eq!(code(Python, "call foo open paren close paren"), "foo()");
    assert_eq!(
        code(JavaScript, "call get user open paren id close paren"),
        "getUser(id)"
    );
}

#[test]
fn a_loop_names_its_item_for_irregular_plurals() {
    assert_eq!(
        code(Python, "loop over the cookies"),
        "for cookie in cookies:"
    );
    assert_eq!(
        code(JavaScript, "loop over the people"),
        "for (const person of people) {"
    );
}

#[test]
fn a_language_named_alone_types_nothing() {
    assert_eq!(PostProcessor::process_code("In Python.", None), "");
    assert_eq!(
        PostProcessor::process_code("In java script.", Some(Python)),
        ""
    );
}
