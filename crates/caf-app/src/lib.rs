//! Tauri binding layer for CAMark.

#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(
    test,
    allow(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::indexing_slicing,
        clippy::todo,
        clippy::unimplemented
    )
)]

#[cfg(desktop)]
mod app_paths;
mod close_guard;
mod commands;
pub mod exporter;
pub mod fs_watcher;
pub mod fs_workspace;
mod line_endings;
mod perf;
#[cfg(windows)]
mod session_end;
mod splash;
pub mod vault_docs;
mod window;

fn normalize_cli_path(arg: &str, cwd: Option<&str>) -> Option<String> {
    let raw = arg.trim().trim_matches('"').trim_matches('\'');
    if raw.is_empty() || raw.starts_with('-') {
        return None;
    }

    // Strip file:// schema if passed from desktop environment or file manager
    let decoded = if let Some(stripped) = raw.strip_prefix("file://") {
        let path_part = stripped.strip_prefix("localhost").unwrap_or(stripped);
        app_paths::from_file_url(&url_decode(path_part))
    } else if raw.contains('%') {
        let dec = url_decode(raw);
        if std::path::Path::new(&dec).exists() {
            dec
        } else {
            raw.to_string()
        }
    } else {
        raw.to_string()
    };

    let path = std::path::Path::new(&decoded);
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else if let Some(c) = cwd {
        std::path::Path::new(c).join(path)
    } else if let Ok(current) = std::env::current_dir() {
        current.join(path)
    } else {
        path.to_path_buf()
    };

    let filename = resolved
        .file_name()
        .map(|f| f.to_string_lossy().to_string())
        .unwrap_or_default();
    if !fs_workspace::is_supported_file(&filename) {
        return None;
    }

    if resolved.exists() {
        let canonical = resolved.canonicalize().unwrap_or(resolved);
        Some(app_paths::to_app_path(&canonical))
    } else {
        Some(app_paths::to_app_path(&resolved))
    }
}

fn url_decode(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut bytes = s.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let h1 = bytes.next().unwrap_or(b'0');
            let h2 = bytes.next().unwrap_or(b'0');
            let hex_str = [h1, h2];
            if let Ok(byte_val) =
                u8::from_str_radix(std::str::from_utf8(&hex_str).unwrap_or("00"), 16)
            {
                result.push(byte_val as char);
            }
        } else if b == b'+' {
            result.push(' ');
        } else {
            result.push(b as char);
        }
    }
    result
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    run_with_start(std::time::Instant::now());
}

/// Which app is running. It says nothing about the licence: a Pro build without one is still Free.
/// The frontend reads it through the `app_edition` command ("community" / "pro").
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Edition {
    Community,
    Pro,
}

/// Starts the app built from this repo: Community edition, its own context, no extra plugins.
pub fn run_with_start(start: std::time::Instant) {
    // `generate_context!` expands to Tauri-generated code that calls `std::process::exit`;
    // the call is not ours and cannot be routed through a Result.
    #[allow(clippy::disallowed_methods)]
    let context = tauri::generate_context!();
    run_with(start, Edition::Community, context, Vec::new());
}

/// Extension point for an app crate outside this repo (docs/adr/0004-pro-extension-point.md):
/// the same app, plus `plugins`.
///
/// `context` has to come from `tauri::generate_context!()` in the *calling* crate. The ACL is
/// resolved into the context at compile time, so a plugin this crate does not know about is only
/// callable (`plugin:<name>|<command>`) when the caller's own capabilities grant it.
///
/// Plugins are initialized before the `setup` hook below runs: a plugin's own setup must not
/// touch the data directory (on Android its path is only set in that hook) or expect the main
/// window. A plugin that reuses the name of a built-in one replaces it.
pub fn run_with(
    _start: std::time::Instant,
    edition: Edition,
    context: tauri::Context,
    plugins: Vec<Box<dyn tauri::plugin::Plugin<tauri::Wry>>>,
) {
    caf_core::crash::install_panic_hook();

    #[allow(clippy::expect_used, clippy::disallowed_methods)]
    let mut builder = tauri::Builder::default()
        .manage(edition)
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init());

    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            use tauri::{Emitter, Manager};
            for arg in args.iter() {
                if let Some(path_str) = normalize_cli_path(arg, Some(&cwd)) {
                    let _ = app.emit("open-file", &path_str);
                    break;
                }
            }
            if let Some(w) = app.get_webview_window("main") {
                let window_clone = w.clone();
                tauri::async_runtime::spawn(async move {
                    let _ = window_clone.unminimize();
                    let _ = window_clone.show();
                    let _ = window_clone.set_focus();
                });

                #[cfg(target_os = "linux")]
                {
                    let _ = std::process::Command::new("wmctrl")
                        .arg("-x")
                        .arg("-a")
                        .arg("camark")
                        .spawn();
                }
            }
        }));
    }

    for plugin in plugins {
        builder = builder.plugin_boxed(plugin);
    }

    for arg in std::env::args().skip(1) {
        if let Some(path_str) = normalize_cli_path(&arg, None) {
            fs_workspace::set_initial_file(path_str);
            break;
        }
    }

    let app = builder
        // splash.html selesai dimuat -> baru tampilkan jendela splash (tidak ada kilatan kosong).
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Finished)
                && webview.label() == splash::LABEL
            {
                use tauri::Manager;
                splash::page_loaded(webview.app_handle());
            }
        })
        .setup(move |app| {
            #[cfg(target_os = "android")]
            {
                use tauri::Manager;
                if let Ok(app_data) = app.path().app_data_dir() {
                    let _ = caf_core::paths::set_custom_data_dir(app_data);
                }
            }

            // Splash dulu (muncul lebih cepat), lalu jendela utama yang tersembunyi sampai siap.
            let splash_window = splash::create(app);
            #[allow(unused_variables)]
            let main_window = window::create_main_window(app, splash_window)?;
            #[cfg(desktop)]
            close_guard::install(&main_window);

            #[cfg(desktop)]
            app.handle()
                .plugin(tauri_plugin_updater::Builder::new().build())?;

            #[cfg(target_os = "linux")]
            {
                use tauri::Manager;
                // Terapkan preferensi GPU ke semua webview (main + splash) agar perilaku
                // rendering konsisten di kedua jendela.
                for label in ["main", splash::LABEL] {
                    if let Some(window) = app.get_webview_window(label) {
                        window
                            .with_webview(|webview| {
                                use webkit2gtk::{SettingsExt, WebViewExt};
                                let inner = webview.inner();
                                if let Some(settings) = inner.settings() {
                                    // Settings → Performance → GPU acceleration. Off means
                                    // WebKit composites in software: less GPU memory, more CPU.
                                    // On keeps WebKit's own default policy. Applies on restart.
                                    let enable_gpu = caf_core::prefs::load_performance_prefs()
                                        .map(|p| p.gpu_acceleration)
                                        .unwrap_or(true);
                                    settings.set_enable_webgl(enable_gpu);
                                    if !enable_gpu {
                                        settings.set_hardware_acceleration_policy(
                                            webkit2gtk::HardwareAccelerationPolicy::Never,
                                        );
                                    }
                                }
                            })
                            .ok();
                    }
                }
            }

            // Last in setup: every window of this thread exists by now.
            #[cfg(windows)]
            session_end::install();

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::app_edition,
            commands::window_minimize,
            commands::window_maximize,
            commands::window_close,
            commands::window_show,
            commands::window_start_dragging,
            commands::splash_ready,
            commands::splash_step,
            commands::is_vault_initialized,
            commands::validate_vault_password,
            commands::lock_vault,
            commands::change_master_password,
            commands::reset_vault,
            commands::list_profiles,
            commands::save_profile,
            commands::verify_pin,
            commands::list_notes,
            commands::save_note,
            commands::delete_note,
            commands::get_ai_settings,
            commands::save_ai_settings,
            commands::test_ai_connection,
            commands::set_ai_api_key,
            commands::clear_ai_api_key,
            commands::ai_preview_context,
            commands::ai_chat,
            commands::submit_feedback,
            commands::get_pending_crash_report,
            commands::submit_crash_report,
            commands::dismiss_crash_report,
            commands::export_encrypted_backup,
            commands::import_encrypted_backup,
            commands::get_performance_prefs,
            commands::set_performance_prefs,
            commands::performance_memory_usage,
            commands::performance_clear_cache,
            commands::workspace_list_directory,
            commands::workspace_read_file,
            commands::workspace_read_file_base64,
            commands::workspace_write_file,
            commands::workspace_create_file,
            commands::workspace_create_directory,
            commands::workspace_rename_file,
            commands::workspace_delete_file,
            commands::workspace_reveal_file,
            commands::workspace_copy_file,
            commands::workspace_open_file_app,
            commands::workspace_save_image,
            commands::workspace_move_note_assets,
            commands::workspace_search,
            commands::workspace_watch_directory,
            commands::workspace_unwatch_directory,
            commands::get_initial_file_path,
            commands::vault_list_documents,
            commands::vault_save_document,
            commands::vault_delete_document,
            commands::export_document_html,
            commands::pro_status,
            commands::verify_pro_feature,
            commands::pro_server_available,
            commands::pro_login,
            commands::pro_register,
            commands::pro_activate_license,
            commands::pro_logout,
        ]);

    if let Err(e) = app.run(context) {
        eprintln!("error while running tauri application: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::normalize_cli_path;

    #[test]
    fn a_file_opened_from_outside_gets_an_app_path() {
        let dir = tempfile::tempdir().expect("tempdir");
        let dir = dir.path().canonicalize().expect("canonicalize");
        std::fs::write(dir.join("a.md"), "x").expect("write");
        let folder = crate::app_paths::to_app_path(&dir);
        let expected = Some(format!("{folder}/a.md"));

        assert_eq!(normalize_cli_path("a.md", Some(&folder)), expected);
        let native = dir.join("a.md").to_string_lossy().into_owned();
        assert_eq!(normalize_cli_path(&native, None), expected);
        let url = format!("file:///{}/a.md", folder.trim_start_matches('/'));
        assert_eq!(normalize_cli_path(&url, None), expected);
    }
}
