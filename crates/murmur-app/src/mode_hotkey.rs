//! The fixed hotkeys that toggle command mode and code mode: activation
//! channels separate from the dictation hotkey.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::Emitter;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

/// The parsed shortcut; `None` (with a warning) should `hotkey` ever fail to
/// parse.
pub(crate) fn parse(hotkey: &'static str) -> Option<Shortcut> {
    match hotkey.parse() {
        Ok(shortcut) => Some(shortcut),
        Err(e) => {
            tracing::warn!(hotkey, error = ?e, "mode hotkey failed to parse");
            None
        }
    }
}

/// Register a mode hotkey. Failure is non-fatal: dictation is unaffected and
/// the mode stays reachable from the menu.
pub(crate) fn register(app: &tauri::App, hotkey: &'static str) {
    let Some(shortcut) = parse(hotkey) else {
        return;
    };
    match app.global_shortcut().register(shortcut) {
        Ok(()) => tracing::info!(hotkey, "registered mode hotkey"),
        Err(e) => tracing::warn!(hotkey, error = ?e, "could not register mode hotkey"),
    }
}

/// Flip a mode flag and announce the new state to every window, so the
/// window and the pill always show which mode is on.
pub(crate) fn toggle(app: &tauri::AppHandle, flag: &AtomicBool, event: &str) {
    let active = !flag.fetch_xor(true, Ordering::AcqRel);
    tracing::info!(event, active, "mode toggled");
    if let Err(error) = app.emit(event, serde_json::json!({ "active": active })) {
        tracing::warn!(event, %error, "could not announce the mode change");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_mode_hotkeys_parse_and_differ() {
        let command = parse(crate::command_mode::COMMAND_MODE_HOTKEY);
        let code = parse(crate::code_mode::CODE_MODE_HOTKEY);
        assert!(command.is_some() && code.is_some());
        assert_ne!(command, code);
    }
}
