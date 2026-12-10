use murmur_core::stt::code_language::CodeLanguage;
use murmur_core::stt::postprocess::PostProcessor;
use murmur_core::voice_commands::{self, VoiceCommand};

#[test]
fn developer_literal_escape_reaches_routing_before_commands() {
    for (spoken, expected) in [
        ("literally scratch that", "scratch that"),
        ("literally undo that", "undo that"),
        ("literally new line", "new line"),
        ("Literally, scratch that.", "scratch that."),
        ("Literal, press tab.", "press tab."),
    ] {
        let processed = PostProcessor::process(spoken);
        assert_eq!(
            voice_commands::literal_escape(&processed, &[]).as_deref(),
            Some(expected),
            "{spoken}"
        );
        assert_eq!(voice_commands::parse(&processed), VoiceCommand::Text);
    }
    assert_eq!(PostProcessor::process("it literally works"), "it works");
}

#[test]
fn developer_whole_phrase_commands_keep_their_routing() {
    for (spoken, expected) in [
        ("new line", VoiceCommand::NewLine),
        ("Newline.", VoiceCommand::NewLine),
        ("NEW PARAGRAPH!", VoiceCommand::NewParagraph),
        ("scratch that", VoiceCommand::ScratchThat),
        ("Delete that.", VoiceCommand::ScratchThat),
        ("copy that", VoiceCommand::Copy),
        ("Copy selection.", VoiceCommand::Copy),
        ("undo that", VoiceCommand::Undo),
        ("redo that", VoiceCommand::Redo),
        ("press tab", VoiceCommand::Tab),
        ("Tab key.", VoiceCommand::Tab),
        ("press escape", VoiceCommand::Escape),
        ("Escape key.", VoiceCommand::Escape),
    ] {
        let processed = PostProcessor::process(spoken);
        assert!(!processed.is_empty(), "{spoken}");
        assert_eq!(voice_commands::parse(&processed), expected, "{spoken}");
    }
}

#[test]
fn developer_layout_survives_every_pass() {
    for (spoken, expected) in [
        ("foo new line bar", "foo\nbar"),
        ("x equals 1 tab y", "x = 1\ty"),
        (
            "typescript new line tab use state new line api",
            "TypeScript\n\tuseState\nAPI",
        ),
        ("foo new line tab bar new line", "foo\n\tbar\n"),
        ("tab foo", "\tfoo"),
        ("foo\n\tbar", "foo\n\tbar"),
        ("use new line state", "use\nstate"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn developer_casing_stops_at_syntax_and_layout() {
    for (spoken, expected) in [
        ("snake max size equals 10", "max_size = 10"),
        ("camel get user open paren id close paren", "getUser(id)"),
        (
            "snake max size equals 10 semicolon new line print open paren max size close paren",
            "max_size = 10;\nprint(max size)",
        ),
        (
            "camel get user open paren id close paren semicolon new line return user",
            "getUser(id);\nreturn user",
        ),
        (
            "snake max size new line return user",
            "max_size\nreturn user",
        ),
        ("snake max size tab return user", "max_size\treturn user"),
        ("camel get user, return user", "getUser, return user"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn developer_casing_keeps_numbers_in_identifiers() {
    for (spoken, expected) in [
        ("camel base 64 encode", "base64Encode"),
        ("snake sha 256 digest", "sha_256_digest"),
        ("pascal vector 3", "Vector3"),
        ("upper max retries 3", "MAX_RETRIES_3"),
        ("snake max 10 values", "max_10_values"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn developer_casing_accepts_optional_case() {
    for (spoken, expected) in [
        ("camel case get user name", "getUserName"),
        ("snake case get user name", "get_user_name"),
        ("pascal case user service", "UserService"),
        ("kebab case my component", "my-component"),
        ("upper max retries", "MAX_RETRIES"),
        ("camel case", "camel case"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn developer_casing_resplits_corrected_tech_terms() {
    assert_eq!(PostProcessor::process("camel use state"), "useState");
    assert_eq!(PostProcessor::process("snake use state"), "use_state");
    assert_eq!(
        PostProcessor::process("snake use layout effect"),
        "use_layout_effect"
    );
}

#[test]
fn developer_symbols_follow_spacing_classes() {
    for (spoken, expected) in [
        ("foo underscore bar", "foo_bar"),
        ("console dot log", "console.log"),
        ("foo double colon bar", "foo::bar"),
        ("foo optional chaining bar", "foo?.bar"),
        ("ab equals c", "ab = c"),
        ("x triple equals y", "x === y"),
        ("open paren x close paren", "(x)"),
        ("open bracket x comma y close bracket", "[x, y]"),
        ("open brace x colon y semicolon close brace", "{x: y;}"),
        ("single quote john single quote", "'john'"),
        ("double quote john double quote", "\"john\""),
        ("backtick john backtick", "`john`"),
        ("x equals single quote john single quote", "x = 'john'"),
        (
            "single quote john single quote comma single quote jane single quote",
            "'john', 'jane'",
        ),
        ("foo hyphen bar", "foo-bar"),
        ("foo dash bar", "foo-bar"),
        ("x minus y", "x - y"),
        ("x star y", "x * y"),
        ("src forward slash lib", "src/lib"),
        ("src slash lib", "src/lib"),
        ("hello period world", "hello. world"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn developer_binary_operators_have_spaces() {
    for (spoken, symbol) in [
        ("equals", "="),
        ("double equals", "=="),
        ("triple equals", "==="),
        ("not equals", "!="),
        ("strict not equals", "!=="),
        ("less than", "<"),
        ("greater than", ">"),
        ("less than or equal", "<="),
        ("greater than or equal", ">="),
        ("double ampersand", "&&"),
        ("double pipe", "||"),
        ("plus equals", "+="),
        ("minus equals", "-="),
        ("times equals", "*="),
        ("divide equals", "/="),
        ("fat arrow", "=>"),
        ("thin arrow", "->"),
        ("null coalescing", "??"),
        ("left shift", "<<"),
        ("right shift", ">>"),
        ("plus", "+"),
        ("minus", "-"),
        ("asterisk", "*"),
    ] {
        assert_eq!(
            PostProcessor::process(&format!("x {spoken} y")),
            format!("x {symbol} y")
        );
    }
}

#[test]
fn developer_operator_spacing_survives_an_adjacent_opening_bracket() {
    assert_eq!(
        PostProcessor::process("x equals open paren y close paren"),
        "x = (y)"
    );
    assert_eq!(
        PostProcessor::process("x equals open bracket y close bracket"),
        "x = [y]"
    );
    assert_eq!(
        PostProcessor::process("foo new line open paren y close paren"),
        "foo\n(y)"
    );
}

#[test]
fn developer_keeps_single_m_but_removes_elongated_hesitations() {
    assert_eq!(PostProcessor::process("m equals 10"), "m = 10");
    assert_eq!(
        PostProcessor::process("mm mmm hmm ummm m equals 10"),
        "m = 10"
    );
    assert_eq!(PostProcessor::process_prose("mm yeah eh okay"), "yeah okay");
    assert_eq!(PostProcessor::process_prose("m equals 10"), "equals 10");
}

#[test]
fn developer_keeps_joined_identifier_components_literal() {
    for text in ["foo_snake bar", "foo-camel bar", "src/rust/lib", "my_json"] {
        assert_eq!(PostProcessor::process(text), text);
    }
    assert_eq!(
        PostProcessor::process("open paren snake max size close paren"),
        "(max_size)"
    );
    assert_eq!(PostProcessor::process("camel foo2 bar"), "foo2Bar");
}

#[test]
fn developer_spoken_angle_brackets_are_distinct_from_comparisons() {
    assert_eq!(
        PostProcessor::process("pascal vec open angle T close angle"),
        "Vec<T>"
    );
    assert_eq!(PostProcessor::process("x less than y"), "x < y");
}

#[test]
fn code_phrases_drop_the_models_sentence_formatting() {
    for (spoken, expected) in [
        ("X equals thirteen.", "x = 13"),
        ("X equal thirteen.", "x = 13"),
        ("Int x equals 13.", "int x = 13"),
        ("Camel get user name.", "getUserName"),
        ("Foo open paren close paren semicolon.", "foo();"),
        ("X equals y period.", "x = y."),
        // Code spells a name its own way; product names are for prose.
        ("Typescript equals one.", "typescript = 1"),
        // The model capitalises every phrase, so that capital says nothing.
        ("Vec open angle T close angle.", "vec<T>"),
        ("If x greater than or equals one twenty.", "if x >= 120"),
        ("X not equal y.", "x != y"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn prose_in_developer_mode_keeps_its_words_and_sentence_case() {
    for text in [
        "I have one question.",
        "Hello there.",
        "We shipped twenty three fixes.",
    ] {
        assert_eq!(PostProcessor::process(text), text);
    }
    assert_eq!(PostProcessor::process("Hello there period"), "Hello there.");
}

#[test]
fn code_phrases_accept_every_spoken_form_of_a_number() {
    for spoken in [
        "x equals 120",
        "x equals one hundred twenty",
        "x equals one hundred and twenty",
        "x equals a hundred twenty",
        "x equals a hundred and twenty",
        "x equals one twenty",
        "x equals one two zero",
    ] {
        assert_eq!(PostProcessor::process(spoken), "x = 120", "{spoken}");
    }
    for (spoken, expected) in [
        ("x equals zero", "x = 0"),
        ("x equals twenty-four", "x = 24"),
        ("x equals twenty four", "x = 24"),
        ("year equals nineteen eighty four", "year = 1984"),
        ("year equals twenty twenty four", "year = 2024"),
        ("status equals four oh four", "status = 404"),
        ("x equals two thousand five hundred", "x = 2500"),
        ("x equals twelve hundred", "x = 1200"),
        ("x equals one million", "x = 1000000"),
        ("pi equals three point one four", "pi = 3.14"),
        ("x equals negative five", "x = -5"),
        ("foo open paren one comma two close paren", "foo(1, 2)"),
        ("items open bracket zero close bracket", "items[0]"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn number_words_inside_identifiers_stay_words() {
    assert_eq!(PostProcessor::process("camel get one item"), "getOneItem");
    assert_eq!(
        PostProcessor::process("foo underscore one equals two"),
        "foo_one = 2"
    );
}

#[test]
fn in_a_known_language_a_keyword_starts_code() {
    let python = Some(CodeLanguage::Python);
    for (spoken, expected) in [
        ("For I in X.", "for i in x:"),
        ("For I in range ten colon.", "for i in range 10:"),
        ("While count less than ten colon", "while count < 10:"),
        ("While count less than ten", "while count < 10:"),
        ("Return zero.", "return 0"),
        ("Def main open paren close paren colon", "def main():"),
    ] {
        assert_eq!(
            PostProcessor::process_in(spoken, python),
            expected,
            "{spoken}"
        );
    }
    let js = Some(CodeLanguage::JavaScript);
    assert_eq!(PostProcessor::process_in("Return zero.", js), "return 0");
    // Prose in a code file, and keywords of other languages, stay prose.
    assert_eq!(
        PostProcessor::process_in("Hello there.", python),
        "Hello there."
    );
    assert_eq!(PostProcessor::process_in("Const x.", python), "Const x.");
    // Without a language nothing changes for a symbol-free phrase.
    assert_eq!(PostProcessor::process("For I in X."), "For I in X.");
}

#[test]
fn spoken_comparisons_become_operators() {
    for (spoken, expected) in [
        ("In T if T equals equals two.", "in t if t == 2"),
        ("x equals equals equals y", "x === y"),
        ("x equal equal y", "x == y"),
        ("If T is equal to two", "if t == 2"),
        ("if x is not equal to y", "if x != y"),
        ("if x not equal to y", "if x != y"),
        ("if x greater than or equal to y", "if x >= y"),
        ("if x less than or equal to y", "if x <= y"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn code_phrases_lowercase_spoken_letters_unless_capital_is_said() {
    for (spoken, expected) in [
        (
            "For open paren let I equals zero semicolon I less than ten semicolon I plus plus close paren",
            "for(let i = 0; i < 10; i++)",
        ),
        ("x equals capital T", "x = T"),
        ("Vec open angle T close angle", "vec<T>"),
        ("upper x equals one", "X = 1"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
    assert_eq!(PostProcessor::process("I like X."), "I like X.");
}

#[test]
fn comments_and_strings_keep_the_letters_as_spoken() {
    for (spoken, expected) in [
        ("x equals one hash I fixed X.", "x = 1 #I fixed X"),
        ("slash slash I fixed X", "//I fixed X"),
        (
            "print open paren double quote I am X double quote close paren",
            "print(\"I am X\")",
        ),
        (
            "x equals one hash ported from c sharp",
            "x = 1 #ported from C#",
        ),
        ("HashMap open angle K comma V close angle", "HashMap<K, V>"),
        (
            "pascal box open angle dyn pascal fn open paren T close paren thin arrow U close angle",
            "Box<dyn Fn(T) -> U>",
        ),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn casing_after_a_member_dot_names_the_member() {
    for (spoken, expected) in [
        ("foo dot snake bar", "foo.bar"),
        ("items dot camel for each", "items.forEach"),
        (
            "document dot camel query selector open paren x close paren",
            "document.querySelector(x)",
        ),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn in_code_a_name_may_open_with_a_stop_word() {
    for (spoken, expected) in [
        ("camel is valid equals true", "isValid = true"),
        ("camel to string open paren close paren", "toString()"),
        ("camel on click equals handler", "onClick = handler"),
        ("x equals snake is ready and done", "x = is_ready and done"),
        // In a sentence the casing words are ordinary English.
        ("The camel is an animal.", "The camel is an animal."),
        ("The snake is green.", "The snake is green."),
        (
            "Along the upper or southern side ran a terrace.",
            "Along the upper or southern side ran a terrace.",
        ),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn casing_stops_where_two_names_are_joined() {
    for (spoken, expected) in [
        (
            "class pascal user extends pascal base open brace",
            "class User extends Base {",
        ),
        (
            "except pascal value error as e colon",
            "except ValueError as e:",
        ),
        (
            "class pascal user implements pascal runnable open brace",
            "class User implements Runnable {",
        ),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn code_keeps_its_own_spelling_of_tech_terms() {
    for (spoken, expected) in [
        ("x equals url", "x = url"),
        ("fetch open paren url close paren", "fetch(url)"),
        (
            "import react from single quote react single quote",
            "import react from 'react'",
        ),
        ("lambda x colon x plus one", "lambda x: x + 1"),
        (
            "x equals use state open paren zero close paren",
            "x = useState(0)",
        ),
        ("x equals null", "x = null"),
        ("x equals one hash call the api", "x = 1 #call the API"),
        (
            "url equals single quote http colon slash slash api dot dev single quote",
            "url = 'http://api.dev'",
        ),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
    assert_eq!(
        PostProcessor::process("I use typescript with the github api."),
        "I use TypeScript with the GitHub API."
    );
}

#[test]
fn prose_keeps_the_words_tab_space_and_a_capitalised_opener() {
    for sentence in [
        "Open a new tab.",
        "New tab, please.",
        "Add a space here.",
        "Await the result before you use it.",
        "Null values are rejected.",
    ] {
        assert_eq!(PostProcessor::process(sentence), sentence);
    }
    assert_eq!(PostProcessor::process("tab foo"), "\tfoo");
    assert_eq!(
        PostProcessor::process("foo new line tab tab bar"),
        "foo\n\t\tbar"
    );
}

#[test]
fn a_keyword_never_runs_into_a_dunder_name() {
    for (spoken, expected) in [
        (
            "def underscore underscore init underscore underscore open paren self close paren colon",
            "def __init__(self):",
        ),
        (
            "if underscore underscore name underscore underscore equals equals x",
            "if __name__ == x",
        ),
        ("class underscore name equals x", "class_name = x"),
        ("x underscore underscore y", "x__y"),
    ] {
        assert_eq!(PostProcessor::process(spoken), expected, "{spoken}");
    }
}

#[test]
fn a_casing_word_after_an_article_is_english() {
    for sentence in [
        "She went up to the upper floor again.",
        "He rode on a camel because he was tired.",
        "Use the snake case style here.",
        "Her upper lip trembled.",
        "A big rattler or a garter snake is all the same to them.",
    ] {
        assert_eq!(PostProcessor::process(sentence), sentence);
    }
    assert_eq!(PostProcessor::process("upper max retries"), "MAX_RETRIES");
    assert_eq!(
        PostProcessor::process("x equals camel get user"),
        "x = getUser"
    );
}

#[test]
fn a_one_word_casing_run_does_not_make_a_sentence_code() {
    assert_eq!(
        PostProcessor::process("Famous snake killers, a garter snake is all the same."),
        "Famous killers, a garter snake is all the same."
    );
}
