//! The spoken-code corpus: what people say while writing code, and what
//! developer mode should type for it. The cases live in
//! `fixtures/spoken_code/`; run with `--nocapture` for the coverage report.

use murmur_core::stt::code_language::CodeLanguage;
use murmur_core::stt::postprocess::PostProcessor;

struct Case<'a> {
    line: usize,
    section: &'a str,
    gap: bool,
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
        let (gap, rest) = match line.strip_prefix("gap:") {
            Some(rest) => (true, rest.trim_start()),
            None => (false, line),
        };
        let (spoken, expected) = match rest.strip_prefix("prose:") {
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
            gap,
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

/// The first input the pipeline gets wrong, with what it produced.
fn first_miss(case: &Case, language: CodeLanguage) -> Option<(String, String, String)> {
    variants(case).into_iter().find_map(|(input, expected)| {
        let got = PostProcessor::process_in(&input, Some(language));
        (got != expected).then_some((input, got, expected))
    })
}

fn check(name: &str, corpus: &str, language: CodeLanguage) {
    let cases = parse(corpus);
    let mut sections: Vec<(&str, usize, usize)> = Vec::new();
    let mut gaps = Vec::new();
    let mut regressions = Vec::new();
    let mut closed = Vec::new();
    let mut inputs = 0;

    for case in &cases {
        inputs += variants(case).len();
        let miss = first_miss(case, language);
        match sections.last_mut() {
            Some((section, total, passing)) if *section == case.section => {
                *total += 1;
                *passing += usize::from(miss.is_none());
            }
            _ => sections.push((case.section, 1, usize::from(miss.is_none()))),
        }
        match (miss, case.gap) {
            (Some(miss), true) => gaps.push((case, miss)),
            (Some(miss), false) => regressions.push((case, miss)),
            (None, true) => closed.push(case),
            (None, false) => {}
        }
    }

    let passing: usize = sections.iter().map(|(_, _, passing)| passing).sum();
    println!(
        "\n{name}: {passing}/{} phrases right ({inputs} inputs with variants), {} known gaps",
        cases.len(),
        gaps.len()
    );
    for (section, total, passing) in &sections {
        println!("  {passing:>3}/{total:<3} {section}");
    }
    let describe = |(case, (input, got, expected)): &(&Case, (String, String, String))| {
        format!(
            "  line {}: {input:?}\n    got  {got:?}\n    want {expected:?}",
            case.line
        )
    };
    if !gaps.is_empty() {
        println!("known gaps:");
        for gap in &gaps {
            println!("{}", describe(gap));
        }
    }

    let mut problems: Vec<String> = regressions.iter().map(describe).collect();
    problems.extend(closed.iter().map(|case| {
        format!(
            "  line {}: {:?} now passes; remove its gap: marker",
            case.line, case.spoken
        )
    }));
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
