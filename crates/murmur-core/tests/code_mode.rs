//! Code mode: every phrase is code, plain words become names in the file's
//! style, and words stay words in strings, comments and after "literally".

use murmur_core::stt::code_language::CodeLanguage::{self, JavaScript, Python, Rust, TypeScript};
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
    assert_eq!(code(Python, "if user is not done"), "if user is not done");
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
        "x = 1 #default value"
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
