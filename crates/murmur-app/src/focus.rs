//! Delivering text to the window the user is dictating into.
//!
//! Murmur's windows are non-activating, so the target app normally keeps
//! focus for the whole record→transcribe cycle. Focus is only restored when
//! Murmur itself ended up in front (e.g. the user clicked the stop button).

use murmur_core::output::OutputMode;

#[cfg(windows)]
use crate::state::AppState;

/// How dispatched text is spaced relative to surrounding text.
pub(crate) enum TextJoin {
    /// Normal dictation: the phrase plus a trailing space.
    Phrase,
    /// Junction repair: leading + trailing space, splicing onto text whose
    /// terminal mark and space were just backspaced away.
    Joining,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OutputDestination {
    App,
    External,
    ClipboardOrStdout,
}

fn dispatch_to_target(
    mode: OutputMode,
    target_available: impl FnOnce() -> bool,
    dispatch: impl FnOnce() -> anyhow::Result<()>,
) -> anyhow::Result<OutputDestination> {
    let needs_target = !matches!(mode, OutputMode::Clipboard | OutputMode::Stdout);
    if needs_target && !target_available() {
        return Ok(OutputDestination::App);
    }
    dispatch()?;
    Ok(if needs_target {
        OutputDestination::External
    } else {
        OutputDestination::ClipboardOrStdout
    })
}

/// Output transcribed text according to the configured output mode,
/// restoring focus to the user's target window first when necessary.
pub(crate) fn output_text(
    text: &str,
    mode: OutputMode,
    join: TextJoin,
    #[cfg(windows)] previous_hwnd: usize,
    #[cfg(windows)] last_external_hwnd: usize,
) -> anyhow::Result<OutputDestination> {
    dispatch_to_target(
        mode,
        || {
            #[cfg(windows)]
            return ensure_external_target(previous_hwnd, last_external_hwnd);
            #[cfg(not(windows))]
            true
        },
        || match join {
            TextJoin::Phrase => murmur_core::output::dispatch_output(text, mode),
            TextJoin::Joining => murmur_core::output::dispatch_joining(text, mode),
        },
    )
}

/// Make sure the window dictation started in receives the text. With a real
/// start window, deliver only to it (focused or restorable); if it's gone,
/// return false so dictation stays in the app instead of typing into
/// whatever window is now live. The live-tracked fallback applies only when no
/// start window was captured (dictation triggered from Murmur's own UI).
/// Also used by the selection rewrite to focus its copy/paste target.
#[cfg(windows)]
pub(crate) fn ensure_external_target(previous_hwnd: usize, last_external_hwnd: usize) -> bool {
    let current_fg = foreground_window();
    let current_is_external = current_fg != 0 && !is_own_window(current_fg);

    // The window dictation started in is the authoritative target.
    let start_target =
        (previous_hwnd != 0 && !is_own_window(previous_hwnd)).then_some(previous_hwnd);
    if let Some(target) = start_target {
        // Deliver only to that window; if it's gone, keep the text in the app.
        return current_fg == target || restore_foreground_window(target);
    }

    // No start window captured: fall back to the last external window.
    if last_external_hwnd != 0
        && !is_own_window(last_external_hwnd)
        && restore_foreground_window(last_external_hwnd)
    {
        return true;
    }
    current_is_external
}

/// Restore focus to the window the user was working in before recording.
///
/// Tries a plain SetForegroundWindow first; if Windows refuses (foreground
/// lock), retries with AttachThreadInput, which shares input state with the
/// current foreground thread and lifts the restriction.
#[cfg(windows)]
fn restore_foreground_window(hwnd: usize) -> bool {
    unsafe extern "system" {
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
        fn BringWindowToTop(hwnd: usize) -> i32;
        fn GetCurrentThreadId() -> u32;
        fn SetForegroundWindow(hwnd: usize) -> i32;
        fn GetForegroundWindow() -> usize;
        fn GetWindowThreadProcessId(hwnd: usize, lpdw_process_id: *mut u32) -> u32;
        fn IsWindow(hwnd: usize) -> i32;
        fn IsWindowVisible(hwnd: usize) -> i32;
        fn IsIconic(hwnd: usize) -> i32;
        fn ShowWindow(hwnd: usize, n_cmd_show: i32) -> i32;
    }
    const SW_RESTORE: i32 = 9;

    if hwnd == 0 || unsafe { IsWindow(hwnd) } == 0 || unsafe { IsWindowVisible(hwnd) } == 0 {
        tracing::warn!(
            "Saved output target is not a visible window: hwnd=0x{:x}",
            hwnd
        );
        return false;
    }
    if unsafe { GetForegroundWindow() } == hwnd {
        return true;
    }

    unsafe {
        // Only un-minimize a genuinely minimized target. SW_RESTORE on a
        // maximized window un-maximizes it, which yanked a full-screen browser
        // out of full screen the moment dictation raised the target window.
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);
    }
    std::thread::sleep(std::time::Duration::from_millis(75));
    if unsafe { GetForegroundWindow() } == hwnd {
        return true;
    }

    let current_thread = unsafe { GetCurrentThreadId() };
    let mut pid = 0u32;
    let foreground_thread = unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
    let target_thread = unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };

    unsafe {
        if foreground_thread != 0 && foreground_thread != current_thread {
            AttachThreadInput(current_thread, foreground_thread, 1);
        }
        if target_thread != 0 && target_thread != current_thread {
            AttachThreadInput(current_thread, target_thread, 1);
        }

        // Only un-minimize a genuinely minimized target. SW_RESTORE on a
        // maximized window un-maximizes it, which yanked a full-screen browser
        // out of full screen the moment dictation raised the target window.
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        BringWindowToTop(hwnd);
        SetForegroundWindow(hwnd);

        if target_thread != 0 && target_thread != current_thread {
            AttachThreadInput(current_thread, target_thread, 0);
        }
        if foreground_thread != 0 && foreground_thread != current_thread {
            AttachThreadInput(current_thread, foreground_thread, 0);
        }
    }

    std::thread::sleep(std::time::Duration::from_millis(75));
    let restored = unsafe { GetForegroundWindow() } == hwnd;
    if !restored {
        tracing::warn!(
            "Failed to restore target window; refusing to inject text (target=0x{:x})",
            hwnd
        );
    }
    restored
}

#[cfg(windows)]
pub(crate) fn foreground_window() -> usize {
    unsafe extern "system" {
        fn GetForegroundWindow() -> usize;
    }
    unsafe { GetForegroundWindow() }
}

#[cfg(windows)]
fn window_process_id(hwnd: usize) -> Option<u32> {
    if hwnd == 0 {
        return None;
    }
    unsafe extern "system" {
        fn GetWindowThreadProcessId(hwnd: usize, lpdw_process_id: *mut u32) -> u32;
    }
    let mut process_id = 0u32;
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut process_id);
    }
    (process_id != 0).then_some(process_id)
}

#[cfg(windows)]
fn root_owner(hwnd: usize) -> usize {
    const GA_ROOTOWNER: u32 = 3;
    unsafe extern "system" {
        fn GetAncestor(hwnd: usize, flags: u32) -> usize;
    }
    unsafe { GetAncestor(hwnd, GA_ROOTOWNER) }
}

/// WebView2 renders Murmur's UI in an msedgewebview2.exe window that Murmur's
/// own window owns, so the owner decides as well as the window's process.
#[cfg(any(windows, test))]
fn belongs_to(own: u32, window: Option<u32>, root_owner: Option<u32>) -> bool {
    window == Some(own) || root_owner == Some(own)
}

#[cfg(windows)]
pub(crate) fn is_own_window(hwnd: usize) -> bool {
    belongs_to(
        std::process::id(),
        window_process_id(hwnd),
        window_process_id(root_owner(hwnd)),
    )
}

/// Remember the window text should be delivered to for this session.
#[cfg(windows)]
pub(crate) fn save_output_target_window(state: &AppState) {
    let foreground = foreground_window();
    let target = if foreground != 0 && !is_own_window(foreground) {
        *state
            .last_external_foreground
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = foreground;
        foreground
    } else {
        *state
            .last_external_foreground
            .lock()
            .unwrap_or_else(|e| e.into_inner())
    };

    *state
        .previous_foreground
        .lock()
        .unwrap_or_else(|e| e.into_inner()) = target;
    tracing::info!(
        "Saved output target window: foreground=0x{:x}, target=0x{:x}",
        foreground,
        target,
    );
}

/// Continuously track the last non-Murmur foreground window so output can
/// fall back to it even if the start-of-session snapshot goes stale.
#[cfg(windows)]
pub(crate) fn spawn_foreground_tracker(app: tauri::AppHandle) {
    use tauri::Manager;

    std::thread::spawn(move || {
        loop {
            let hwnd = foreground_window();
            if hwnd != 0
                && !is_own_window(hwnd)
                && let Some(state) = app.try_state::<AppState>()
            {
                *state
                    .last_external_foreground
                    .lock()
                    .unwrap_or_else(|e| e.into_inner()) = hwnd;
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const MURMUR: u32 = 100;
    const WEBVIEW2: u32 = 200;
    const EDITOR: u32 = 300;

    #[test]
    fn murmurs_webview_window_counts_as_its_own() {
        assert!(belongs_to(MURMUR, Some(MURMUR), Some(MURMUR)));
        // Focus inside the dashboard lands on a WebView2-process window that
        // Murmur's own window owns.
        assert!(belongs_to(MURMUR, Some(WEBVIEW2), Some(MURMUR)));
    }

    #[test]
    fn other_apps_windows_are_external() {
        assert!(!belongs_to(MURMUR, Some(EDITOR), Some(EDITOR)));
        assert!(!belongs_to(MURMUR, Some(WEBVIEW2), Some(EDITOR)));
        assert!(!belongs_to(MURMUR, None, None));
    }

    #[test]
    fn missing_target_keeps_text_in_app_without_external_side_effects() {
        for mode in [
            OutputMode::Auto,
            OutputMode::Keyboard,
            OutputMode::ClipboardPaste,
        ] {
            let destination = dispatch_to_target(
                mode,
                || false,
                || panic!("No target must not type, paste, or overwrite the clipboard"),
            )
            .unwrap();
            assert_eq!(destination, OutputDestination::App);
        }
    }

    #[test]
    fn available_target_dispatches_text() {
        let mut calls = 0;
        let destination = dispatch_to_target(
            OutputMode::Keyboard,
            || true,
            || {
                calls += 1;
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(destination, OutputDestination::External);
    }

    #[test]
    fn clipboard_and_stdout_do_not_require_a_target() {
        for mode in [OutputMode::Clipboard, OutputMode::Stdout] {
            let destination =
                dispatch_to_target(mode, || panic!("Must not change focus"), || Ok(())).unwrap();
            assert_eq!(destination, OutputDestination::ClipboardOrStdout);
        }
    }

    #[test]
    fn output_failure_is_not_reported_as_external_delivery() {
        let result = dispatch_to_target(
            OutputMode::Keyboard,
            || true,
            || anyhow::bail!("output unavailable"),
        );
        assert!(result.is_err());
    }
}
