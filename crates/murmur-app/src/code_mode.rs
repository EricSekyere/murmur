//! Code mode: while it is on, every dictated phrase is code in the language of
//! the file being edited, rather than developer mode's guess per phrase.

use murmur_core::stt::code_language::CodeLanguage;
use tauri::Manager;

use crate::state::AppState;

pub(crate) const CODE_MODE_HOTKEY: &str = "ctrl+shift+comma";

pub(crate) fn toggle_mode(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    crate::mode_hotkey::toggle(app, &state.code_mode, "code-mode-changed");
}

/// The foreground window: its handle, process and title.
#[derive(Debug)]
pub(crate) struct Window {
    handle: usize,
    process: String,
    title: String,
}

impl Window {
    fn language(&self) -> Option<CodeLanguage> {
        CodeLanguage::from_window(&self.process, &self.title)
    }

    /// The same window showing the same file, even once an edit marks it
    /// unsaved: VS Code puts a `●` before the title, other editors a `*`.
    fn same_as(&self, other: &Window) -> bool {
        let clean = |title: &str| title.trim_matches(['●', '•', '*', ' ']).to_string();
        self.handle == other.handle
            && self.process == other.process
            && clean(&self.title) == clean(&other.title)
    }
}

/// A language a phrase named, kept for the window it was named in.
pub(crate) struct NamedLanguage {
    window: Window,
    language: CodeLanguage,
}

#[cfg(windows)]
fn foreground_window() -> Option<Window> {
    let window = murmur_core::output::keyboard::foreground_window_info_public()?;
    Some(Window {
        handle: window.handle,
        process: window.process_name?,
        title: window.title,
    })
}

#[cfg(not(windows))]
fn foreground_window() -> Option<Window> {
    None
}

/// The language of the file open in the foreground editor, from its window
/// title. The title names the user's file, so only the language is logged.
pub(crate) fn editor_language() -> Option<CodeLanguage> {
    let language = foreground_window()?.language();
    tracing::debug!(?language, "editor language");
    language
}

/// The language a code-mode phrase is written in.
pub(crate) fn phrase_language(state: &AppState, transcript: &str) -> Option<CodeLanguage> {
    let mut named = state
        .named_language
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let language = resolve(&mut named, foreground_window(), transcript);
    tracing::debug!(?language, "code mode language");
    language
}

/// The language a phrase names ("in Python, ..."), else the editor's file,
/// else the one last named in this same window. An untitled file or a
/// browser editor has no file name to read, so naming the language once
/// covers its later phrases there, including after a visit to another
/// window. With no window to tell them apart, a named language covers its
/// own phrase only.
fn resolve(
    named: &mut Option<NamedLanguage>,
    window: Option<Window>,
    transcript: &str,
) -> Option<CodeLanguage> {
    if let Some((language, _)) = CodeLanguage::spoken(transcript) {
        *named = window.map(|window| NamedLanguage { window, language });
        return Some(language);
    }
    let window = window?;
    window.language().or_else(|| {
        named
            .as_ref()
            .filter(|named| named.window.same_as(&window))
            .map(|named| named.language)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn window(process: &str, title: &str) -> Option<Window> {
        on(1, process, title)
    }

    fn on(handle: usize, process: &str, title: &str) -> Option<Window> {
        Some(Window {
            handle,
            process: process.to_string(),
            title: title.to_string(),
        })
    }

    const UNTITLED: &str = "Untitled-1 - Visual Studio Code";

    #[test]
    fn a_named_language_covers_later_phrases_in_its_window() {
        let mut named = None;
        let said = resolve(
            &mut named,
            window("code", UNTITLED),
            "In Python, set x to ten.",
        );
        assert_eq!(said, Some(CodeLanguage::Python));
        let later = resolve(&mut named, window("code", UNTITLED), "loop over users");
        assert_eq!(later, Some(CodeLanguage::Python));
        let edited = resolve(
            &mut named,
            window("code", &format!("● {UNTITLED}")),
            "print x",
        );
        assert_eq!(edited, Some(CodeLanguage::Python));
    }

    #[test]
    fn another_window_or_a_named_file_uses_its_own() {
        let mut named = None;
        resolve(&mut named, window("code", UNTITLED), "in rust print x");
        let terminal = resolve(&mut named, window("WindowsTerminal", "PowerShell"), "ls");
        assert_eq!(terminal, None);
        let file = resolve(
            &mut named,
            window("code", "main.py - project - Visual Studio Code"),
            "print x",
        );
        assert_eq!(file, Some(CodeLanguage::Python));
    }

    #[test]
    fn a_named_language_outlasts_a_visit_elsewhere() {
        let mut named = None;
        resolve(&mut named, window("code", UNTITLED), "In Python.");
        resolve(&mut named, window("chrome", "Docs"), "search for range");
        let back = resolve(&mut named, window("code", UNTITLED), "print x");
        assert_eq!(back, Some(CodeLanguage::Python));
    }

    #[test]
    fn another_window_with_the_same_title_is_not_the_named_one() {
        let mut named = None;
        resolve(&mut named, on(1, "code", UNTITLED), "in rust print x");
        assert_eq!(
            resolve(&mut named, on(2, "code", UNTITLED), "print x"),
            None
        );
    }

    #[test]
    fn without_a_window_a_name_covers_its_own_phrase() {
        let mut named = None;
        assert_eq!(
            resolve(&mut named, None, "in go print x"),
            Some(CodeLanguage::Go)
        );
        assert_eq!(resolve(&mut named, None, "print x"), None);
    }
}
