//! Murmur desktop app: tray, windows, and wiring between the audio worker,
//! STT engine, and frontend.

// `commands::get_status` builds one large `serde_json::json!` map whose
// token-by-token expansion overflows the default limit of 128.
#![recursion_limit = "256"]

mod about;
mod audio_worker;
mod calibration;
mod caption;
mod editor_context;
// Public: the command-mode executor is exercised by the UI layer.
mod code_mode;
pub mod command_exec;
mod command_mode;
mod commands;
mod dictation_trigger;
mod focus;
mod gain;
mod idle_unload;
mod input;
mod local_api;
mod meeting_commands;
mod meeting_worker;
mod menu;
mod mode_hotkey;
mod model_setup;
pub mod native_actions;
mod preview;
mod retained_audio;
mod retranscribe;
mod rewrite;
mod session;
mod sound;
mod state;
mod transcribe;
mod transcribe_file;
mod tray;
mod updater;
mod wake_supervisor;
mod watcher;
mod window_chrome;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::Context;
use murmur_core::config::Settings;
use murmur_core::output::OutputMode;
use murmur_core::stt::engine::SttEngine;
use tauri::{Emitter, Manager};
use tauri_plugin_global_shortcut::GlobalShortcutExt;

use state::AppState;

/// Run as a stdio MCP server (`murmur-app mcp`), which is what Claude / Cursor
/// spawn after the in-app "Connect to editor" button writes their config. Talks
/// JSON-RPC over stdin/stdout and never starts the GUI; the protocol owns
/// stdout, so the only diagnostics go to stderr. Returns a process exit code.
pub fn run_mcp() -> i32 {
    // A fresh stderr subscriber: file logging isn't set up in this mode, and
    // stdout must stay pure JSON-RPC.
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("warn")),
        )
        .try_init();

    let runtime = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            tracing::error!("Failed to start MCP runtime: {e}");
            return 1;
        }
    };
    match runtime.block_on(murmur_mcp::serve()) {
        Ok(()) => 0,
        Err(e) => {
            tracing::error!("MCP server error: {e}");
            1
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() -> anyhow::Result<()> {
    // Migrate the legacy config directory before logging runs: init_logging
    // creates the new murmur directory, and the migration only fires when that
    // directory does not yet exist.
    Settings::migrate_from_voitex();
    let _log_guard = init_logging();
    let settings = load_settings()?;
    let model = settings.model;
    let hotkey = settings.hotkey.clone();
    let show_widget_on_start = settings.show_widget;

    // Per-snippet error tolerance: a bad snippet is skipped with a warning
    // and never blocks startup.
    let (compiled_snippets, snippet_warnings) = murmur_core::snippets::compile(&settings.snippets);
    for warning in &snippet_warnings {
        tracing::warn!(%warning, "snippet compile warning");
    }

    let history_path = murmur_core::history::History::default_path()
        .context("Failed to determine history path")?;
    let history = murmur_core::history::History::load(&history_path);

    let insights_path = murmur_core::insights::Insights::default_path()
        .context("Failed to determine insights path")?;
    let mut insights = murmur_core::insights::Insights::load(&insights_path);
    // First run with the aggregate: seed it from whatever history is still
    // stored so records start with the recent past. Best effort — a failed
    // save must never block startup.
    if insights.is_empty() {
        insights.backfill_from_history(&history);
        if !insights.is_empty()
            && let Err(e) = insights.save(&insights_path)
        {
            tracing::warn!("Failed to save backfilled insights: {}", e);
        }
    }

    // Engine loads in the background so startup is instant; the UI shows a
    // loading banner until it is ready.
    let engine: Arc<Mutex<Option<SttEngine>>> = Arc::new(Mutex::new(None));
    let engine_for_setup = Arc::clone(&engine);

    let command_state = command_mode::CommandState::new(
        settings.mcp_allowed_servers.clone(),
        murmur_core::command::PermissionStore::load(),
    )
    .context("initializing command mode context")?;
    let command_shortcut = mode_hotkey::parse(command_mode::COMMAND_MODE_HOTKEY);
    let code_shortcut = mode_hotkey::parse(code_mode::CODE_MODE_HOTKEY);

    tauri::Builder::default()
        // Must be the first plugin: a second launch hands off to the running
        // instance and exits, so two copies can never run at once. Multiple
        // instances would double-capture audio and race on the clipboard
        // during clipboard+paste output (corrupting what gets pasted).
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            // An `mcp` launch is an editor spawning the stdio server; the normal
            // `main()` branch handles it before Tauri inits, but guard here too
            // so a stale/downgraded config that reaches the GUI never yanks the
            // window to the front on every editor connect.
            if args.iter().any(|a| a == "mcp") {
                return;
            }
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(move |app, shortcut, event| {
                    // The command-mode hotkey is a separate activation channel
                    // from dictation. Pressed only, so the key release does
                    // not re-toggle.
                    let pressed =
                        event.state == tauri_plugin_global_shortcut::ShortcutState::Pressed;
                    let dictation = mode_hotkey::is_dictation_hotkey(app, shortcut);
                    if !dictation && command_shortcut.as_ref() == Some(shortcut) {
                        if pressed {
                            command_mode::toggle_mode(app);
                        }
                        return;
                    }
                    if !dictation && code_shortcut.as_ref() == Some(shortcut) {
                        if pressed {
                            code_mode::toggle_mode(app);
                        }
                        return;
                    }
                    input::handle_hotkey_event(app, event.state);
                })
                .build(),
        )
        .manage(AppState {
            audio: std::sync::OnceLock::new(),
            engine,
            engine_loaded: std::sync::atomic::AtomicBool::new(false),
            last_activity: Mutex::new(Instant::now()),
            idle_unloaded: std::sync::atomic::AtomicBool::new(false),
            recording: Mutex::new(false),
            meeting_active: std::sync::atomic::AtomicBool::new(false),
            meeting: Mutex::new(None),
            session_generation: std::sync::atomic::AtomicU64::new(0),
            streaming_worker: Mutex::new(None),
            settings: Mutex::new(settings),
            snippets: Mutex::new(compiled_snippets),
            last_toggle: Mutex::new(Instant::now() - Duration::from_secs(10)),
            session_prev_text: Mutex::new(String::new()),
            last_delivered_len: Mutex::new(0),
            history: Mutex::new(history),
            retained_audio: Mutex::new(retained_audio::RetainedAudio::default()),
            retranscribing: std::sync::atomic::AtomicBool::new(false),
            history_path,
            insights: Mutex::new(insights),
            insights_path,
            session_dev_mode: Mutex::new(None),
            #[cfg(windows)]
            previous_foreground: Mutex::new(0),
            #[cfg(windows)]
            last_external_foreground: Mutex::new(0),
            startup_notice: Mutex::new(None),
            suppress_output: std::sync::atomic::AtomicBool::new(false),
            project_vocab: Mutex::new(Vec::new()),
            editor_context: Mutex::new(Default::default()),
            project_files: Mutex::new(Vec::new()),
            codebase_watcher: Mutex::new(None),
            indexing: std::sync::atomic::AtomicBool::new(false),
            index_pending: std::sync::atomic::AtomicBool::new(false),
            command_mode: std::sync::atomic::AtomicBool::new(false),
            code_mode: std::sync::atomic::AtomicBool::new(false),
            named_language: Mutex::new(None),
            command: tokio::sync::Mutex::new(command_state),
            #[cfg(feature = "full")]
            help: Arc::new(Mutex::new(None)),
            #[cfg(feature = "llm")]
            llm: Arc::new(Mutex::new(None)),
            wake_armed: std::sync::atomic::AtomicBool::new(false),
            wake_arm_pending: std::sync::atomic::AtomicBool::new(false),
            wake_tx: std::sync::OnceLock::new(),
        })
        .on_window_event(|window, event| {
            // Hide the main window on close so the tray can re-show it.
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.label() == "main"
            {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .invoke_handler(tauri::generate_handler![
            window_chrome::initialize_window_chrome,
            window_chrome::show_window_menu,
            window_chrome::window_menu_groups,
            window_chrome::invoke_menu_command,
            about::about_info,
            about::open_about_link,
            about::diagnostics_report,
            commands::get_status,
            commands::take_startup_notice,
            commands::set_output_suppressed,
            commands::toggle_recording,
            commands::get_history,
            commands::clear_history,
            commands::retranscribe_entry,
            commands::get_config,
            commands::download_model,
            commands::download_wake_models,
            commands::list_models,
            commands::change_model,
            commands::get_developer_mode,
            commands::set_developer_mode,
            commands::update_settings,
            commands::list_audio_devices,
            commands::set_widget_visible,
            commands::locate_widget,
            commands::pick_project_folder,
            commands::pick_and_transcribe_file,
            commands::set_codebase_vocabulary,
            commands::mark_whats_new_seen,
            commands::mcp_install,
            commands::get_usage_stats,
            commands::get_records,
            commands::get_daily_activity,
            commands::learn_vocabulary,
            meeting_commands::start_meeting,
            meeting_commands::stop_meeting,
            meeting_commands::list_meetings,
            meeting_commands::get_meeting,
            meeting_commands::export_meeting,
            meeting_commands::delete_meeting,
            meeting_commands::summarize_saved_meeting,
            meeting_commands::download_diarization_model,
            command_mode::run_command,
            command_mode::confirm_pending,
            command_mode::cancel_pending,
            command_mode::choose_candidate,
            command_mode::cancel_choice,
            rewrite::rewrite_selection,
            #[cfg(feature = "full")]
            commands::help_search,
            #[cfg(feature = "full")]
            commands::help_ready,
            #[cfg(feature = "full")]
            commands::help_articles,
            #[cfg(feature = "full")]
            commands::help_article,
            updater::install_update,
            updater::check_for_updates,
        ])
        .setup(move |app| setup_app(app, engine_for_setup, model, &hotkey, show_widget_on_start))
        .build(tauri::generate_context!())
        .context("error while building Murmur")?
        .run(|app, event| {
            // Every exit route (tray Quit, window close, updater restart) ends
            // here, so this is the one place a live meeting can be finished and
            // an armed wake stream closed before the audio worker is dropped.
            match event {
                tauri::RunEvent::Exit => {
                    wake_supervisor::on_exit(app);
                    shutdown_meeting(app);
                }
                tauri::RunEvent::Resumed => {
                    wake_supervisor::on_resume(app);
                }
                _ => {}
            }
        });

    Ok(())
}

/// How long quit waits for the meeting worker's last transcript chunk. Long
/// enough for one chunk's inference on a slow CPU, short enough that quit
/// still feels like quit; earlier chunks are already saved regardless.
const EXIT_MEETING_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Stop an active meeting on the way out, so its final transcript is saved and
/// — privacy-critical — its raw-audio spool is deleted. Quit is a deliberate
/// user action, not the crash case the startup sweep exists for. The sweep
/// afterwards is the backstop for a worker that never reached its own cleanup.
///
/// Speaker labels are deliberately sacrificed here: whole-meeting diarization
/// runs for minutes on CPU, and the main thread is blocked with no window to
/// show progress. The worker instead deletes the spool up front and saves
/// transcript only, and this waits at most [`EXIT_MEETING_TIMEOUT`] for the
/// final chunk. Every outcome (finished, timed out, worker panic) leaves no
/// audio on disk and keeps the transcript saved through the last chunk.
fn shutdown_meeting(app: &tauri::AppHandle) {
    let handle = app.try_state::<AppState>().and_then(|state| {
        state
            .meeting
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    });
    if let Some(handle) = handle {
        tracing::info!("Stopping the active meeting before exit; skipping speaker labels");
        if !handle.shutdown_for_exit(EXIT_MEETING_TIMEOUT) {
            tracing::warn!(
                timeout_secs = EXIT_MEETING_TIMEOUT.as_secs(),
                "Meeting worker did not finish in time; quitting anyway"
            );
        }
    }
    if let Ok(dir) = murmur_core::meeting::record::MeetingRecord::default_dir() {
        let removed = murmur_core::meeting::spool::sweep(&dir);
        if removed > 0 {
            tracing::warn!(removed, "Removed meeting audio spool file(s) at exit");
        }
    }
}

/// File-based logging so release builds have visible logs. The returned
/// guard must stay alive for the lifetime of the app.
fn init_logging() -> tracing_appender::non_blocking::WorkerGuard {
    let log_dir = log_dir_in(murmur_core::fsutil::config_base_dir());
    let _ = std::fs::create_dir_all(&log_dir);

    let file_appender = tracing_appender::rolling::daily(&log_dir, "app");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .with_writer(non_blocking)
        .with_ansi(false)
        .init();
    guard
}

fn load_settings() -> anyhow::Result<Settings> {
    let config_path = Settings::default_path().context("Failed to determine config path")?;
    let mut settings = Settings::load(&config_path).context("Failed to load settings")?;

    // Legacy configs: stdout is display-only and makes no sense for the
    // desktop app, where users expect text delivered to the active window.
    if settings.output_mode == OutputMode::Stdout {
        settings.output_mode = OutputMode::Auto;
        if let Err(e) = settings.save(&config_path) {
            tracing::warn!("Failed to persist output_mode migration: {}", e);
        }
        tracing::info!("Migrated desktop output mode from stdout to auto");
    }
    Ok(settings)
}

fn setup_app(
    app: &mut tauri::App,
    engine: Arc<Mutex<Option<SttEngine>>>,
    model: murmur_core::stt::models::SttModel,
    hotkey: &str,
    show_widget_on_start: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let state = app.state::<AppState>();
    let handle = audio_worker::Handle::spawn(app.handle().clone());
    let _ = state.audio.set(handle);

    // Wake supervisor: pump worker events, then reconcile the armed state
    // with the saved setting (arms at startup when always-listening is on).
    let wake_tx = wake_supervisor::spawn_event_pump(app.handle().clone());
    let _ = state.wake_tx.set(wake_tx);
    wake_supervisor::sync(app.handle());
    #[cfg(windows)]
    wake_supervisor::register_windows_resume_listener(app.handle().clone());

    // PRIVACY-CRITICAL startup cleanup: a crash mid-meeting can leave the
    // raw-audio diarization spool (`<meetings dir>/*.audio.tmp`) on disk.
    // Delete any leftovers before anything else can record.
    if let Ok(meetings_dir) = murmur_core::meeting::record::MeetingRecord::default_dir() {
        let removed = murmur_core::meeting::spool::sweep(&meetings_dir);
        if removed > 0 {
            tracing::warn!(removed, "Removed leftover meeting audio spool file(s)");
        }
    }

    // Pre-warm the mic at launch when the user opted in, so even the first
    // dictation of the run skips the cold device open. Send failure only
    // means the worker thread died, which its own error path surfaces.
    {
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        if settings.mic_warm_start
            && let Some(audio) = state.audio.get()
        {
            let _ = audio.send_set_warm(audio_worker::WarmParams {
                enabled: true,
                audio_device: settings.audio_device.clone(),
                echo_cancellation: settings.echo_cancellation,
            });
        }
    }

    #[cfg(windows)]
    focus::spawn_foreground_tracker(app.handle().clone());

    if about::is_dev_build(app.handle())
        && let Some(window) = app.get_webview_window("main")
    {
        let _ = window.set_title(about::display_name(app.handle()));
    }

    tray::build(app)?;
    menu::build(app)?;
    if let Err(error) = app.emit("application-menu-ready", ()) {
        tracing::warn!(%error, "could not notify the window that menus are ready");
    }
    register_hotkey(app, hotkey);
    mode_hotkey::register(app.handle(), command_mode::COMMAND_MODE_HOTKEY);
    mode_hotkey::register(app.handle(), code_mode::CODE_MODE_HOTKEY);
    configure_widget(app, show_widget_on_start);

    // The roaming caption is display-only: make it click-through so it never
    // intercepts input meant for the window beneath it.
    if let Some(caption) = app.get_webview_window("caption") {
        let _ = caption.set_ignore_cursor_events(true);
    }

    model_setup::spawn_download_and_init(app.handle().clone(), engine, model);
    input::spawn_global_input_listener(app.handle().clone());
    dictation_trigger::spawn(app.handle().clone());
    idle_unload::spawn(app.handle().clone());
    local_api::spawn(app.handle().clone());
    updater::spawn_check(app.handle().clone(), updater::CheckKind::Startup);
    spawn_project_index(app.handle().clone());
    spawn_mcp_connect(app.handle().clone());
    #[cfg(feature = "full")]
    spawn_help_index(app.handle().clone());
    watcher::rewatch(app.handle());

    tracing::info!("Murmur app started");
    Ok(())
}

/// Index the configured project in the background and store its symbols in
/// `project_vocab`, so transcription can bias toward them. No-ops when the
/// indexer is disabled or no project root is set. Safe to call again (e.g.
/// after a settings change) — it overwrites the cached result.
pub(crate) fn spawn_project_index(app: tauri::AppHandle) {
    use std::sync::atomic::Ordering;

    {
        let state = app.state::<AppState>();
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        if !settings.indexer.enabled || settings.indexer.project_roots.is_empty() {
            return;
        }
    }

    // Coalesce: if a scan is already running, flag that another is needed and
    // let the running one pick it up, instead of stacking concurrent full scans
    // (a burst of file-watcher events over a large tree would otherwise spawn an
    // unbounded number of indexing threads).
    {
        let state = app.state::<AppState>();
        if state.indexing.swap(true, Ordering::AcqRel) {
            state.index_pending.store(true, Ordering::Release);
            return;
        }
    }

    std::thread::spawn(move || {
        loop {
            run_one_index(&app);

            // A change that arrived during the scan set `index_pending`; run once
            // more for it. The re-check after releasing `indexing` re-claims a
            // change that landed in the tiny window between the swap and store.
            let state = app.state::<AppState>();
            if state.index_pending.swap(false, Ordering::AcqRel) {
                continue;
            }
            state.indexing.store(false, Ordering::Release);
            if !state.index_pending.load(Ordering::Acquire) {
                break;
            }
            if state.indexing.swap(true, Ordering::AcqRel) {
                break; // another invocation re-claimed it
            }
        }
    });
}

/// One project-index pass: read the current roots, scan, and publish the result.
fn run_one_index(app: &tauri::AppHandle) {
    use murmur_core::indexer::{IndexConfig, index_project_files, index_projects};

    let (enabled, roots, max_symbols, extensions) = {
        let state = app.state::<AppState>();
        let settings = state.settings.lock().unwrap_or_else(|e| e.into_inner());
        let idx = &settings.indexer;
        (
            idx.enabled,
            idx.project_roots.clone(),
            idx.max_symbols,
            idx.extensions.clone(),
        )
    };
    if !enabled || roots.is_empty() {
        return;
    }

    let cfg = IndexConfig {
        max_symbols,
        extensions,
        ..IndexConfig::default()
    };
    match index_projects(&roots, &cfg) {
        Ok(symbols) => {
            let count = symbols.len();
            tracing::info!(
                "Codebase index: {} symbols from {} folder(s)",
                count,
                roots.len()
            );
            let state = app.state::<AppState>();
            *state
                .project_vocab
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = symbols;
            let _ = app.emit(
                "codebase-index",
                serde_json::json!({ "count": count, "enabled": true }),
            );
        }
        Err(e) => {
            tracing::warn!("Codebase index failed: {:#}", e);
            let _ = app.emit(
                "codebase-index",
                serde_json::json!({ "count": 0, "enabled": true, "error": e.to_string() }),
            );
        }
    }

    // Path index for spoken file resolution ("open the … file" in command
    // mode). Best-effort like the vocabulary: a failure logs and keeps the
    // previous list.
    match index_project_files(&roots, &cfg) {
        Ok(files) => {
            tracing::info!(count = files.len(), "codebase file-path index ready");
            let state = app.state::<AppState>();
            *state
                .project_files
                .lock()
                .unwrap_or_else(|e| e.into_inner()) = files;
        }
        Err(e) => {
            tracing::warn!("Codebase file-path index failed: {:#}", e);
        }
    }
}

/// Prepare the local Help search engine in the background: download the small
/// embedder model if missing, then embed the bundled corpus off the async
/// reactor and store the ready engine in `AppState::help`. Emits `help-ready`
/// Connect allowlisted MCP servers and register what they offer.
///
/// Spawned rather than awaited: each server is a child process plus a
/// handshake, and startup must not wait on someone else's binary. Command
/// mode serves native commands from the moment it loads and gains the tools
/// whenever they arrive. Silent and cheap when nothing is allowlisted, which
/// is the default.
pub(crate) fn spawn_mcp_connect(app: tauri::AppHandle) {
    tauri::async_runtime::spawn(async move {
        let state = app.state::<crate::state::AppState>();
        // Discovery reads the user's MCP client config files, so keep it off
        // the reactor.
        let servers = match tokio::task::spawn_blocking(murmur_mcp::discover_servers).await {
            Ok(s) => s,
            Err(e) => {
                tracing::warn!(error = %e, "MCP server discovery failed");
                return;
            }
        };
        if servers.is_empty() {
            return;
        }

        // Read the allowlist under the lock, then release it. Handshakes are
        // bounded but slow, and every command hotkey press takes this same
        // lock, so connecting while holding it would freeze command mode for
        // as long as a slow server took to answer.
        let allowed = state.command.lock().await.allowed_servers();
        if allowed.is_empty() {
            return;
        }

        let mut backend = murmur_mcp::ActionBackend::new(allowed);
        let wanted: Vec<_> = servers
            .into_iter()
            .filter(|s| backend.is_allowed(&s.name))
            .collect();
        let mut connected = 0;
        for server in &wanted {
            match backend.connect(server).await {
                Ok(()) => connected += 1,
                Err(e) => {
                    tracing::warn!(server = %server.name, error = %e, "MCP server did not connect");
                }
            }
        }
        if connected == 0 {
            return;
        }
        let tools = match backend.list_tools().await {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!(error = %e, "could not list MCP tools");
                return;
            }
        };
        state.command.lock().await.install_backend(backend, tools);
    });
}

/// so the Help view can drop its "preparing" note. Non-fatal: on any failure
/// Help simply stays unavailable (the command returns no hits).
#[cfg(feature = "full")]
pub(crate) fn spawn_help_index(app: tauri::AppHandle) {
    use murmur_core::help::{self, HelpEngine};

    tauri::async_runtime::spawn(async move {
        if let Err(e) = help::download().await {
            tracing::warn!(
                "Help embedder download failed; Help search unavailable: {:#}",
                e
            );
            return;
        }

        // Corpus embedding is CPU-heavy: build off the reactor.
        let engine = match tokio::task::spawn_blocking(HelpEngine::load).await {
            Ok(Ok(engine)) => engine,
            Ok(Err(e)) => {
                tracing::warn!("Help engine load failed; Help search unavailable: {:#}", e);
                return;
            }
            Err(e) => {
                tracing::warn!("Help engine load task panicked; Help search unavailable: {e}");
                return;
            }
        };

        let Some(state) = app.try_state::<AppState>() else {
            return;
        };
        *state.help.lock().unwrap_or_else(|e| e.into_inner()) = Some(engine);
        let _ = app.emit("help-ready", serde_json::json!({ "ready": true }));
        tracing::info!("Help search ready");
    });
}

/// Show or hide the floating pill; shared by the tray and the View menu.
fn toggle_widget(app: &tauri::AppHandle) {
    if let Some(widget) = app.get_webview_window("widget") {
        // Visibility toggling is cosmetic; a race with window teardown is
        // safe to drop.
        let _ = if widget.is_visible().unwrap_or(false) {
            widget.hide()
        } else {
            widget.show()
        };
    }
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

fn register_hotkey(app: &tauri::App, hotkey: &str) {
    // Clear stale registrations from a previous instance (e.g. after a
    // force-kill that skipped cleanup).
    let _ = app.global_shortcut().unregister_all();

    let failure = match hotkey.parse::<tauri_plugin_global_shortcut::Shortcut>() {
        Ok(shortcut) => match app.global_shortcut().register(shortcut) {
            Ok(()) => {
                tracing::info!("Registered global hotkey: {}", hotkey);
                None
            }
            Err(e) => {
                tracing::warn!(
                    "Could not register hotkey '{}': {:?} (app still works via UI)",
                    hotkey,
                    e
                );
                Some(format!(
                    "Hotkey '{hotkey}' is already in use by another app. Murmur still works \
                     via the mic button or your double-tap key; pick a new hotkey in Settings."
                ))
            }
        },
        Err(e) => {
            tracing::warn!("Could not parse hotkey '{}': {:?}", hotkey, e);
            Some(format!(
                "Hotkey '{hotkey}' is not valid. Set a working hotkey in Settings."
            ))
        }
    };

    if let Some(message) = failure {
        let state = app.state::<AppState>();
        *state
            .startup_notice
            .lock()
            .unwrap_or_else(|e| e.into_inner()) = Some(message);
    }
}

/// The directory the app log lives in: the same config base every other file
/// uses. Reading APPDATA directly here sent a dev build's log (launched with
/// MURMUR_CONFIG_DIR set) into the production log directory.
fn log_dir_in(config_base: Option<std::path::PathBuf>) -> std::path::PathBuf {
    config_base
        .map(|base| base.join("murmur"))
        .unwrap_or_else(|| std::path::PathBuf::from("."))
}

/// Make the widget window truly transparent: clear the WebView2 background
/// and disable the DWM shadow at runtime (the config flag alone has been
/// unreliable on some Windows builds).
fn configure_widget(app: &tauri::App, show_on_start: bool) {
    if let Some(widget) = app.get_webview_window("widget") {
        let _ = widget.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
        let _ = widget.set_shadow(false);
        if !show_on_start {
            let _ = widget.hide();
        }
    }
}

#[cfg(test)]
mod log_dir_tests {
    use super::*;

    // fsutil::config_base_dir owns the MURMUR_CONFIG_DIR override semantics
    // (covered by murmur-core's tests); what these pin is that logging follows
    // that resolution instead of reading APPDATA on its own, which sent a dev
    // build's log into the production log directory.
    #[test]
    fn the_log_lands_under_the_resolved_config_base() {
        let base = std::env::temp_dir().join("murmur-log-dir-test");
        assert_eq!(log_dir_in(Some(base.clone())), base.join("murmur"));
    }

    #[test]
    fn no_config_base_falls_back_to_the_working_directory() {
        assert_eq!(log_dir_in(None), std::path::PathBuf::from("."));
    }
}
