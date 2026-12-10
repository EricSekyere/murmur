//! The fixed hotkeys that toggle command mode and code mode: activation
//! channels separate from the dictation hotkey.

use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

use crate::code_mode::CODE_MODE_HOTKEY;
use crate::command_mode::COMMAND_MODE_HOTKEY;

/// Each mode hotkey and the mode it toggles.
const MODES: [(&str, &str); 2] = [
    (COMMAND_MODE_HOTKEY, "command mode"),
    (CODE_MODE_HOTKEY, "code mode"),
];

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

/// The mode `shortcut` toggles, if it is a mode hotkey.
pub(crate) fn mode_for(shortcut: &Shortcut) -> Option<&'static str> {
    MODES
        .iter()
        .find(|(hotkey, _)| {
            hotkey
                .parse::<Shortcut>()
                .is_ok_and(|mode| mode == *shortcut)
        })
        .map(|(_, mode)| *mode)
}

/// Whether `shortcut` is the user's dictation hotkey. It wins over a mode
/// hotkey on the same keys, which a config from before that mode existed can
/// hold.
pub(crate) fn is_dictation_hotkey(app: &tauri::AppHandle, shortcut: &Shortcut) -> bool {
    let Some(state) = app.try_state::<crate::AppState>() else {
        return false;
    };
    let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
    settings
        .hotkey
        .parse::<Shortcut>()
        .is_ok_and(|dictation| dictation == *shortcut)
}

/// Register a mode hotkey. Failure is non-fatal: dictation is unaffected and
/// the mode stays reachable from the menu.
pub(crate) fn register(app: &tauri::AppHandle, hotkey: &'static str) {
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

    #[test]
    fn a_mode_hotkey_names_its_mode() {
        let code = parse(CODE_MODE_HOTKEY);
        assert_eq!(code.as_ref().and_then(mode_for), Some("code mode"));
        let dictation = "ctrl+shift+space".parse::<Shortcut>().ok();
        assert_eq!(dictation.as_ref().and_then(mode_for), None);
    }
}
