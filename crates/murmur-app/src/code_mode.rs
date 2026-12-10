//! Code mode: while it is on, every dictated phrase is code in the language of
//! the file being edited, rather than developer mode's guess per phrase.

use tauri::Manager;

use crate::state::AppState;

pub(crate) const CODE_MODE_HOTKEY: &str = "ctrl+shift+comma";

pub(crate) fn toggle_mode(app: &tauri::AppHandle) {
    let state = app.state::<AppState>();
    crate::mode_hotkey::toggle(app, &state.code_mode, "code-mode-changed");
}
