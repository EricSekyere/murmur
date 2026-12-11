use super::*;
use murmur_core::snippets::{self, CompiledSnippets};
use murmur_core::voice_commands::{self, Snippet, VoiceCommand};

fn finish(spoken: &str, developer_mode: bool, snippets: &CompiledSnippets) -> String {
    let result = TranscriptionResult {
        text: spoken.into(),
        processing_time_ms: 0,
        segments: Vec::new(),
    };
    finish_text(
        &result,
        TranscriptionProfile::Relaxed,
        2.0,
        false,
        if developer_mode {
            Formatting::Developer(None)
        } else {
            Formatting::Prose
        },
        |phrase| snippets.matches(phrase),
    )
    .expect("valid dictated phrase")
}

#[test]
fn developer_commands_survive_the_empty_output_gate() {
    let snippets = CompiledSnippets::default();
    for (spoken, expected) in [
        ("new line", VoiceCommand::NewLine),
        ("New paragraph.", VoiceCommand::NewParagraph),
        ("press tab", VoiceCommand::Tab),
        ("Press escape.", VoiceCommand::Escape),
        ("scratch that", VoiceCommand::ScratchThat),
        ("undo that", VoiceCommand::Undo),
    ] {
        for developer_mode in [false, true] {
            assert_eq!(
                voice_commands::parse(&finish(spoken, developer_mode, &snippets)),
                expected
            );
        }
    }
}

#[test]
fn developer_literal_escape_is_routed_as_verbatim_text() {
    let snippets = CompiledSnippets::default();
    for (spoken, expected) in [
        ("literally scratch that", "scratch that"),
        ("literally undo that", "undo that"),
        ("literally new line", "new line"),
        ("Literally, scratch that.", "scratch that."),
    ] {
        for developer_mode in [false, true] {
            let text = finish(spoken, developer_mode, &snippets);
            assert_eq!(
                voice_commands::literal_escape_with(&text, |p| snippets.matches(p)).as_deref(),
                Some(expected)
            );
            assert_eq!(voice_commands::parse(&text), VoiceCommand::Text);
        }
    }
}

#[test]
fn developer_static_and_parameterized_snippets_use_raw_words() {
    let (snippets, warnings) = snippets::compile(&[
        Snippet {
            trigger: "my underscore".into(),
            expansion: "saved_value".into(),
        },
        Snippet {
            trigger: "make snake {name}".into(),
            expansion: "got {name}".into(),
        },
    ]);
    assert!(warnings.is_empty());
    for developer_mode in [false, true] {
        for (spoken, expected) in [
            ("My underscore.", "saved_value"),
            ("make snake use state", "got use state"),
        ] {
            let text = finish(spoken, developer_mode, &snippets);
            assert_eq!(snippets.expand(&text).as_deref(), Some(expected));
        }
        let text = finish(
            "Literally, make snake use state.",
            developer_mode,
            &snippets,
        );
        assert_eq!(
            voice_commands::literal_escape_with(&text, |p| snippets.matches(p)).as_deref(),
            Some("make snake use state.")
        );
    }
}

#[test]
fn snippet_matching_precedes_cleanup_in_both_modes() {
    let (snippets, warnings) = snippets::compile(&[
        Snippet {
            trigger: "m equals 10".into(),
            expansion: "saved".into(),
        },
        Snippet {
            trigger: "make {name}".into(),
            expansion: "got {name}".into(),
        },
    ]);
    assert!(warnings.is_empty());
    for developer_mode in [false, true] {
        let text = finish("m equals 10", developer_mode, &snippets);
        assert_eq!(snippets.expand(&text).as_deref(), Some("saved"));
        let text = finish("make m value", developer_mode, &snippets);
        assert_eq!(snippets.expand(&text).as_deref(), Some("got m value"));
    }
}

#[test]
fn a_hesitation_before_a_command_still_runs_it() {
    let (snippets, _) = snippets::compile(&[Snippet {
        trigger: "my value".into(),
        expansion: "expanded".into(),
    }]);
    for developer_mode in [false, true] {
        for (spoken, expected) in [
            ("um scratch that", VoiceCommand::ScratchThat),
            ("Um, scratch that.", VoiceCommand::ScratchThat),
            ("uh undo that", VoiceCommand::Undo),
        ] {
            let text = finish(spoken, developer_mode, &snippets);
            assert_eq!(voice_commands::parse(&text), expected, "{spoken}");
        }
        let text = finish("um my value", developer_mode, &snippets);
        assert_eq!(snippets.expand(&text).as_deref(), Some("expanded"));
    }
    // Only the developer filler list drops "actually"; prose keeps it as a word.
    let text = finish("actually scratch that", true, &snippets);
    assert_eq!(voice_commands::parse(&text), VoiceCommand::ScratchThat);
}

#[test]
fn the_editors_language_reaches_developer_formatting() {
    let result = TranscriptionResult {
        text: "For I in X.".into(),
        processing_time_ms: 0,
        segments: Vec::new(),
    };
    let finish_in = |formatting| {
        finish_text(
            &result,
            TranscriptionProfile::Relaxed,
            2.0,
            false,
            formatting,
            |_| false,
        )
    };
    assert_eq!(
        finish_in(Formatting::Developer(Some(CodeLanguage::Python))).as_deref(),
        Ok("for i in x:")
    );
    assert_eq!(
        finish_in(Formatting::Developer(None)).as_deref(),
        Ok("For I in X.")
    );
}
