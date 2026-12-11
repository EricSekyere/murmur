//! The spoken-code corpus: what people say while writing code, and what
//! developer mode and code mode should type for it. The cases live in
//! `fixtures/spoken_code/`; run with `--nocapture` for the coverage report.

use murmur_core::stt::code_language::CodeLanguage;
use murmur_core::stt::postprocess::PostProcessor;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Marker {
    /// Both modes must get it.
    None,
    /// Both modes miss it today.
    Gap,
    /// Only code mode is expected to get it: developer mode cannot tell it
    /// from a sentence ("Continue.") or has no way to join the words.
    CodeOnly,
}

#[derive(Clone, Copy)]
enum Mode {
    Developer,
    Code,
}

struct Case<'a> {
    line: usize,
    section: &'a str,
    marker: Marker,
    spoken: &'a str,
    /// `None` for prose, which must come out unchanged.
    expected: Option<&'a str>,
}

fn parse(corpus: &str) -> Vec<Case<'_>> {
    let mut section = "";
    let mut cases = Vec::new();
    for (index, raw) in corpus.lines().enumerate() {
        let line = raw.trim();
        if let Some(name) = line.strip_prefix("## ") {
            section = name;
            continue;
        }
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (marker, rest) = if let Some(rest) = line.strip_prefix("gap:") {
            (Marker::Gap, rest.trim_start())
        } else if let Some(rest) = line.strip_prefix("code:") {
            (Marker::CodeOnly, rest.trim_start())
        } else {
            (Marker::None, line)
        };
        let (spoken, expected) = match rest.strip_prefix("prose:") {
            Some(_) if marker == Marker::CodeOnly => {
                panic!("line {}: prose is never checked in code mode", index + 1)
            }
            Some(sentence) => (sentence.trim(), None),
            None => {
                let (spoken, expected) = rest
                    .split_once(" => ")
                    .unwrap_or_else(|| panic!("line {}: expected `spoken => code`", index + 1));
                (spoken.trim(), Some(expected.trim()))
            }
        };
        cases.push(Case {
            line: index + 1,
            section,
            marker,
            spoken,
            expected,
        });
    }
    cases
}

/// One phrase per combination of `{a|b}` alternatives.
fn expand(spoken: &str) -> Vec<String> {
    let Some(open) = spoken.find('{') else {
        return vec![spoken.to_string()];
    };
    let close = open + spoken[open..].find('}').expect("unclosed {");
    let (head, tail) = (&spoken[..open], &spoken[close + 1..]);
    spoken[open + 1..close]
        .split('|')
        .flat_map(|choice| expand(&format!("{head}{choice}{tail}")))
        .collect()
}

/// Parakeet sentence-cases a phrase, capitalises spoken letters and ends it
/// with a full stop: "for i in x" arrives as "For I in X.".
fn as_parakeet_writes(spoken: &str) -> String {
    let words: Vec<String> = spoken
        .split(' ')
        .enumerate()
        .map(|(position, word)| {
            let letter = word.len() == 1 && word != "a" && word.as_bytes()[0].is_ascii_alphabetic();
            if letter {
                return word.to_ascii_uppercase();
            }
            let mut chars = word.chars();
            match (position, chars.next()) {
                (0, Some(first)) => first.to_uppercase().chain(chars).collect(),
                _ => word.to_string(),
            }
        })
        .collect();
    format!("{}.", words.join(" "))
}

/// Every input the case must handle, with the output it must produce.
fn variants(case: &Case) -> Vec<(String, String)> {
    match case.expected {
        None => vec![(case.spoken.to_string(), case.spoken.to_string())],
        Some(expected) => expand(case.spoken)
            .into_iter()
            .flat_map(|phrase| [as_parakeet_writes(&phrase), phrase])
            .map(|input| (input, expected.to_string()))
            .collect(),
    }
}

/// An input a mode gets wrong: the input, what it produced, what was wanted.
type Miss = (String, String, String);

/// The first input `mode` gets wrong.
fn first_miss(case: &Case, language: CodeLanguage, mode: Mode) -> Option<Miss> {
    variants(case).into_iter().find_map(|(input, expected)| {
        let got = match mode {
            Mode::Developer => PostProcessor::process_in(&input, Some(language)),
            Mode::Code => PostProcessor::process_code(&input, Some(language)),
        };
        (got != expected).then_some((input, got, expected))
    })
}

fn describe(line: usize, mode: &str, (input, got, expected): &Miss) -> String {
    format!("  line {line} ({mode}): {input:?}\n    got  {got:?}\n    want {expected:?}")
}

/// What is wrong with a case's results given its marker. `code` is `None` for
/// prose, which code mode never sees.
fn verdict(case: &Case, developer: Option<&Miss>, code: Option<Option<&Miss>>) -> Option<String> {
    let line = case.line;
    let code_miss = code.flatten();
    match case.marker {
        Marker::None => developer
            .map(|miss| describe(line, "developer mode", miss))
            .or_else(|| code_miss.map(|miss| describe(line, "code mode", miss))),
        Marker::CodeOnly if developer.is_none() => Some(format!(
            "  line {line}: {:?} passes in developer mode too; remove its code: marker",
            case.spoken
        )),
        Marker::CodeOnly => code_miss.map(|miss| describe(line, "code mode", miss)),
        Marker::Gap if developer.is_none() => Some(format!(
            "  line {line}: {:?} now passes; remove its gap: marker",
            case.spoken
        )),
        Marker::Gap if code.is_some_and(|miss| miss.is_none()) => Some(format!(
            "  line {line}: {:?} now passes in code mode; change gap: to code:",
            case.spoken
        )),
        Marker::Gap => None,
    }
}

/// Phrases right per section: developer mode over every case, code mode over
/// the code cases.
struct Tally<'a> {
    section: &'a str,
    developer: (usize, usize),
    code: (usize, usize),
}

fn count(score: &mut (usize, usize), right: bool) {
    score.0 += usize::from(right);
    score.1 += 1;
}

fn check(name: &str, corpus: &str, language: CodeLanguage) {
    let cases = parse(corpus);
    let mut tallies: Vec<Tally> = Vec::new();
    let mut gaps = Vec::new();
    let mut problems = Vec::new();
    let mut inputs = 0;

    for case in &cases {
        inputs += variants(case).len();
        let developer = first_miss(case, language, Mode::Developer);
        let code = case
            .expected
            .map(|_| first_miss(case, language, Mode::Code));
        if tallies
            .last()
            .is_none_or(|tally| tally.section != case.section)
        {
            tallies.push(Tally {
                section: case.section,
                developer: (0, 0),
                code: (0, 0),
            });
        }
        if let Some(tally) = tallies.last_mut() {
            count(&mut tally.developer, developer.is_none());
            if let Some(miss) = &code {
                count(&mut tally.code, miss.is_none());
            }
        }
        problems.extend(verdict(
            case,
            developer.as_ref(),
            code.as_ref().map(Option::as_ref),
        ));
        if case.marker == Marker::Gap
            && let Some(miss) = code.flatten().or(developer)
        {
            gaps.push(describe(case.line, "gap", &miss));
        }
    }

    let total = |score: fn(&Tally) -> (usize, usize)| {
        tallies
            .iter()
            .map(score)
            .fold((0, 0), |(right, all), (r, a)| (right + r, all + a))
    };
    let (developer_right, developer_all) = total(|tally| tally.developer);
    let (code_right, code_all) = total(|tally| tally.code);
    println!(
        "\n{name}: developer mode {developer_right}/{developer_all}, \
         code mode {code_right}/{code_all} ({inputs} inputs with variants), {} known gaps",
        gaps.len()
    );
    println!("  developer   code   section");
    for tally in &tallies {
        let code = match tally.code {
            (_, 0) => "-".to_string(),
            (right, all) => format!("{right}/{all}"),
        };
        let (right, all) = tally.developer;
        println!(
            "  {:>9}  {code:>5}   {}",
            format!("{right}/{all}"),
            tally.section
        );
    }
    if !gaps.is_empty() {
        println!("known gaps:\n{}", gaps.join("\n"));
    }
    assert!(
        problems.is_empty(),
        "{name} spoken-code corpus:\n{}",
        problems.join("\n")
    );
}

#[test]
fn python_corpus() {
    check(
        "python",
        include_str!("fixtures/spoken_code/python.txt"),
        CodeLanguage::Python,
    );
}

#[test]
fn javascript_corpus() {
    check(
        "javascript",
        include_str!("fixtures/spoken_code/javascript.txt"),
        CodeLanguage::JavaScript,
    );
}

#[test]
fn alternatives_expand_to_every_combination() {
    assert_eq!(
        expand("x {a|b} y {c|d}"),
        ["x a y c", "x a y d", "x b y c", "x b y d"]
    );
    assert_eq!(expand("no braces"), ["no braces"]);
}

#[test]
fn parakeet_variant_sentence_cases_and_capitalises_letters() {
    assert_eq!(as_parakeet_writes("for i in x colon"), "For I in X colon.");
    assert_eq!(
        as_parakeet_writes("def add open paren a comma b"),
        "Def add open paren a comma B."
    );
}
