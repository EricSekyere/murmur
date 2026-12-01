//! Auto-update: checks GitHub releases on startup and applies updates on
//! request, in shipping builds only. Signature verification is handled by
//! tauri-plugin-updater against the public key in tauri.conf.json.

use serde::Serialize;
use tauri::{Emitter, Manager};
use tauri_plugin_updater::UpdaterExt;

#[derive(Serialize, Clone)]
struct UpdateAvailable {
    version: String,
    notes: String,
}

/// Who asked for the check. A startup check stays quiet when there is nothing
/// to report; a check the user asked for must always answer, otherwise the
/// menu item looks broken.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum CheckKind {
    Startup,
    Requested,
}

/// What a check may do in this build.
#[derive(Debug, PartialEq)]
enum Gate {
    Check,
    Skip,
    Disabled,
}

/// A local build reports a frozen or dev version, so every release looks newer
/// and installing it would replace the build under test.
fn gate(kind: CheckKind, local_build: bool) -> Gate {
    match (local_build, kind) {
        (false, _) => Gate::Check,
        (true, CheckKind::Startup) => Gate::Skip,
        (true, CheckKind::Requested) => Gate::Disabled,
    }
}

/// Check for an update and, if one is found, emit `update-available` so the UI
/// can offer it. On failure (no network, or a `latest.json` that 404s because
/// the repo is private) emit `update-check-failed` so the UI can note that
/// updates aren't reaching the user, instead of failing silently. A requested
/// check also emits `update-none` when already current, or `update-disabled`
/// in a local build. Never disrupts the app.
pub(crate) fn spawn_check(app: tauri::AppHandle, kind: CheckKind) {
    match gate(kind, crate::about::is_local_build(&app)) {
        Gate::Check => {}
        Gate::Skip => {
            tracing::debug!("Skipping the update check in a local build");
            return;
        }
        Gate::Disabled => {
            // Best effort: a toast the window never shows is no worse than no answer.
            let _ = app.emit("update-disabled", ());
            return;
        }
    }
    tauri::async_runtime::spawn(async move {
        let result = match app.updater() {
            Ok(updater) => updater.check().await,
            Err(e) => Err(e),
        };
        match result {
            Ok(Some(update)) => {
                tracing::info!("Update available: {}", update.version);
                let _ = app.emit(
                    "update-available",
                    UpdateAvailable {
                        version: update.version.clone(),
                        notes: update.body.clone().unwrap_or_default(),
                    },
                );
            }
            Ok(None) => {
                tracing::debug!("No update available");
                if kind == CheckKind::Requested {
                    let _ = app.emit("update-none", ());
                }
            }
            Err(e) => {
                tracing::warn!("Update check failed: {}", e);
                let _ = app.emit(
                    "update-check-failed",
                    serde_json::json!({ "error": e.to_string() }),
                );
            }
        }
    });
}

/// Check on the user's behalf, from the menu or the About panel.
#[tauri::command]
pub(crate) fn check_for_updates(app: tauri::AppHandle) {
    spawn_check(app, CheckKind::Requested);
}

/// Download, install, and relaunch into the new version. Returns an error
/// string for the UI if anything fails.
#[tauri::command]
pub(crate) async fn install_update(app: tauri::AppHandle) -> Result<(), String> {
    if crate::about::is_local_build(&app) {
        return Err("Updates are off in dev builds".to_string());
    }
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "No update available".to_string())?;

    tracing::info!("Installing update {}", update.version);
    update
        .download_and_install(|_chunk, _total| {}, || {})
        .await
        .map_err(|e| e.to_string())?;

    tauri::process::restart(&app.env());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipping_builds_always_check() {
        for kind in [CheckKind::Startup, CheckKind::Requested] {
            assert_eq!(gate(kind, false), Gate::Check);
        }
    }

    #[test]
    fn local_builds_never_offer_a_release_update() {
        assert_eq!(gate(CheckKind::Startup, true), Gate::Skip);
        assert_eq!(gate(CheckKind::Requested, true), Gate::Disabled);
    }
}
