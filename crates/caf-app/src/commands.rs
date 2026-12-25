//! Thin Tauri command bindings for CAMark.

use crate::exporter::{self, ExportResult};
use crate::fs_workspace::{self, FileNode};
use crate::vault_docs::{self, VaultDocInput, VaultDocument};
use caf_core::{CafError, ai, backup, crash, feedback, notes, prefs, profiles, vault};

async fn run_blocking<F, R>(f: F) -> Result<R, CafError>
where
    F: FnOnce() -> Result<R, CafError> + Send + 'static,
    R: Send + 'static,
{
    tokio::task::spawn_blocking(f).await.map_err(|e| {
        caf_core::CafError::Io(caf_core::error::IoError::Generic(format!(
            "Task join error: {e}"
        )))
    })?
}

/// Edition of the running binary, so the UI can tell "enter your serial" from "get CAMark Pro".
/// Display only: Pro features are guarded by `caf_core::pro`.
#[tauri::command]
pub fn app_edition(edition: tauri::State<'_, crate::Edition>) -> crate::Edition {
    *edition
}

// Window management commands
#[tauri::command]
pub async fn window_minimize(#[allow(unused_variables)] window: tauri::Window) {
    #[cfg(not(target_os = "android"))]
    let _ = window.minimize();
}

#[tauri::command]
pub async fn window_maximize(#[allow(unused_variables)] window: tauri::Window) {
    #[cfg(not(target_os = "android"))]
    {
        if let Ok(max) = window.is_maximized() {
            if max {
                let _ = window.unmaximize();
            } else {
                let _ = window.maximize();
            }
        } else {
            let _ = window.maximize();
        }
    }
}

#[tauri::command]
pub async fn window_close(#[allow(unused_variables)] window: tauri::Window) {
    #[cfg(desktop)]
    let _ = window.close();
}

#[tauri::command]
pub async fn window_show(#[allow(unused_variables)] window: tauri::Window) {
    #[cfg(desktop)]
    {
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
pub async fn window_start_dragging(#[allow(unused_variables)] window: tauri::Window) {
    #[cfg(not(target_os = "android"))]
    let _ = window.start_dragging();
}

/// Splash: frontend jendela utama sudah siap. Rust menampilkan jendela utama begitu splash
/// terlihat minimal `[splash] min_ms` (lihat `splash.rs`).
#[tauri::command]
pub async fn splash_ready(app: tauri::AppHandle) {
    crate::splash::ready(&app);
}

/// Splash: teruskan langkah boot (teks + persen 0-100) ke kartu splash.
#[tauri::command]
pub async fn splash_step(app: tauri::AppHandle, text: String, pct: Option<f64>) {
    crate::splash::step(&app, &text, pct);
}

// Vault & Security commands
#[tauri::command]
pub async fn is_vault_initialized() -> Result<bool, CafError> {
    run_blocking(vault::is_vault_initialized).await
}

#[tauri::command]
pub async fn validate_vault_password(password: String) -> Result<bool, CafError> {
    run_blocking(move || vault::validate_password(&password)).await
}

#[tauri::command]
pub async fn lock_vault() -> Result<(), CafError> {
    run_blocking(move || {
        vault::lock();
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn change_master_password(
    old_password: String,
    new_password: String,
) -> Result<(), CafError> {
    run_blocking(move || vault::change_master_password(&old_password, &new_password)).await
}

#[tauri::command]
pub async fn reset_vault() -> Result<(), CafError> {
    run_blocking(vault::reset_vault).await
}

// Multi-Profile commands
#[tauri::command]
pub async fn list_profiles() -> Result<Vec<profiles::ProfileRecord>, CafError> {
    run_blocking(profiles::list_profiles).await
}

#[tauri::command]
pub async fn save_profile(
    input: profiles::ProfileInput,
) -> Result<profiles::ProfileRecord, CafError> {
    run_blocking(move || profiles::save_profile(input)).await
}

#[tauri::command]
pub async fn verify_pin(profile_id: String, pin: String) -> Result<bool, CafError> {
    run_blocking(move || profiles::verify_pin(&profile_id, &pin)).await
}

// Sample Vertical Slice (Notes)
#[tauri::command]
pub async fn list_notes() -> Result<Vec<notes::NoteRecord>, CafError> {
    run_blocking(notes::list_notes).await
}

#[tauri::command]
pub async fn save_note(
    input: notes::NoteInput,
) -> Result<notes::NoteRecord, CafError> {
    run_blocking(move || notes::save_note(input)).await
}

#[tauri::command]
pub async fn delete_note(id: String) -> Result<(), CafError> {
    run_blocking(move || notes::delete_note(&id)).await
}

// AI commands
#[tauri::command]
pub async fn get_ai_settings() -> Result<ai::AiSettings, CafError> {
    run_blocking(ai::get_settings).await
}

#[tauri::command]
pub async fn save_ai_settings(settings: ai::AiSettings) -> Result<(), CafError> {
    run_blocking(move || ai::save_settings(&settings)).await
}

#[tauri::command]
pub async fn test_ai_connection(
    base_url: String,
    model: String,
    api_key: Option<String>,
) -> Result<String, CafError> {
    run_blocking(move || ai::test_connection(&base_url, &model, api_key.as_deref())).await
}

#[tauri::command]
pub async fn set_ai_api_key(api_key: String) -> Result<(), CafError> {
    run_blocking(move || ai::set_ai_api_key(&api_key)).await
}

#[tauri::command]
pub async fn clear_ai_api_key() -> Result<(), CafError> {
    run_blocking(ai::clear_ai_api_key).await
}

#[tauri::command]
pub async fn ai_preview_context(level: ai::PrivacyLevel) -> Result<ai::ContextPayload, CafError> {
    run_blocking(move || ai::preview_context_for_current_session(level)).await
}

#[tauri::command]
pub async fn ai_chat(
    prompt: String,
    doc_context: Option<caf_core::ai::DocContext>,
    privacy_level: Option<ai::PrivacyLevel>,
    consent_given: Option<bool>,
) -> Result<ai::AiChatResponse, CafError> {
    run_blocking(move || {
        let session = caf_core::session::get_current_session()
            .unwrap_or_else(|_| caf_core::session::Session::new("default", "member"));
        ai::chat_with_doc_context(
            &session,
            &prompt,
            privacy_level,
            consent_given.unwrap_or(false),
            doc_context.as_ref(),
        )
    })
    .await
}

// Feedback & Crash commands
#[tauri::command]
pub async fn submit_feedback(
    rating: i32,
    content: String,
    name: Option<String>,
    profession: Option<String>,
) -> Result<(), CafError> {
    run_blocking(move || {
        feedback::submit_feedback(rating, &content, name.as_deref(), profession.as_deref())
    })
    .await
}

#[tauri::command]
pub async fn get_pending_crash_report() -> Result<Option<crash::ScrubbedCrashReport>, CafError> {
    run_blocking(crash::pending_crash_report).await
}

#[tauri::command]
pub async fn submit_crash_report(id: String) -> Result<(), CafError> {
    run_blocking(move || crash::submit_crash_report(&id)).await
}

#[tauri::command]
pub async fn dismiss_crash_report(id: String, never_again: Option<bool>) -> Result<(), CafError> {
    run_blocking(move || crash::dismiss_crash_report(&id, never_again.unwrap_or(false))).await
}

// Backup commands
#[tauri::command]
pub async fn export_encrypted_backup(password: String) -> Result<Vec<u8>, CafError> {
    run_blocking(move || backup::export_backup(&password)).await
}

#[tauri::command]
pub async fn import_encrypted_backup(data: Vec<u8>, password: String) -> Result<(), CafError> {
    run_blocking(move || backup::import_backup(&data, &password)).await
}

// Performance & Preferences
#[tauri::command]
pub async fn get_performance_prefs() -> Result<prefs::PerformancePrefs, CafError> {
    run_blocking(prefs::load_performance_prefs).await
}

#[tauri::command]
pub async fn set_performance_prefs(prefs: prefs::PerformancePrefs) -> Result<(), CafError> {
    run_blocking(move || prefs::save_performance_prefs(&prefs)).await
}

/// Memory used by CAMark and the WebKit processes it started, for Settings → Performance.
#[tauri::command]
pub async fn performance_memory_usage() -> Result<crate::perf::MemoryUsage, CafError> {
    run_blocking(|| Ok(crate::perf::memory_usage())).await
}

/// Drops the WebView's memory and disk caches now. Returns false where unsupported.
#[tauri::command]
pub async fn performance_clear_cache(window: tauri::WebviewWindow) -> Result<bool, CafError> {
    Ok(crate::window::clear_caches(&window))
}

// CAMark Filesystem Workspace commands
#[tauri::command]
pub async fn workspace_list_directory(dir_path: String) -> Result<Vec<FileNode>, String> {
    fs_workspace::list_dir(dir_path).await
}

#[tauri::command]
pub async fn workspace_read_file(
    file_path: String,
) -> Result<fs_workspace::WorkspaceFileContent, String> {
    fs_workspace::read_file(file_path).await
}

#[tauri::command]
pub async fn workspace_read_file_base64(file_path: String) -> Result<String, String> {
    fs_workspace::read_file_base64(file_path).await
}

#[tauri::command]
pub async fn workspace_write_file(
    file_path: String,
    content: String,
    expected_stamp: String,
) -> Result<String, fs_workspace::WorkspaceSaveError> {
    fs_workspace::write_file(file_path, content, expected_stamp).await
}

#[tauri::command]
pub async fn workspace_create_file(file_path: String) -> Result<(), String> {
    fs_workspace::create_file(file_path).await
}

#[tauri::command]
pub async fn workspace_create_directory(dir_path: String) -> Result<(), String> {
    fs_workspace::create_directory(dir_path).await
}

#[tauri::command]
pub async fn workspace_rename_file(old_path: String, new_path: String) -> Result<(), String> {
    fs_workspace::rename_file(old_path, new_path).await
}

#[tauri::command]
pub async fn workspace_delete_file(file_path: String) -> Result<(), String> {
    fs_workspace::delete_file(file_path).await
}

#[tauri::command]
pub async fn workspace_reveal_file(file_path: String) -> Result<(), String> {
    fs_workspace::reveal_file(file_path).await
}

#[tauri::command]
pub async fn workspace_copy_file(src_path: String, dest_path: String) -> Result<(), String> {
    fs_workspace::copy_file(src_path, dest_path).await
}

#[tauri::command]
pub async fn workspace_open_file_app(file_path: String) -> Result<(), String> {
    fs_workspace::open_with_default_app(file_path).await
}

/// I-01: Persist a pasted / dropped image into the active document's `assets/`
/// folder and return the markdown-relative link to embed. `data_b64` is the
/// image bytes base64-encoded; `mime` is the source MIME type (validated
/// against a whitelist); `doc_path` is the active document's path (used only
/// to locate the containing folder — the asset always lands in `<doc_dir>/assets`
/// so the markdown link stays a short `assets/<name>` that survives moving the
/// whole workspace).
#[tauri::command]
pub async fn workspace_save_image(
    doc_path: String,
    data_b64: String,
    mime: String,
    asset_folder: Option<String>,
) -> Result<fs_workspace::WorkspaceImageResult, String> {
    fs_workspace::save_image(doc_path, data_b64, mime, asset_folder).await
}

/// I-02: carry a note's asset folder across a rename/move so relative image
/// links keep resolving. No-op when the note stays in the same folder.
#[tauri::command]
pub fn workspace_move_note_assets(
    old_doc_path: String,
    new_doc_path: String,
    asset_folder: Option<String>,
) -> Result<(), String> {
    let folder = asset_folder.unwrap_or_else(|| "assets".to_string());
    fs_workspace::move_note_assets(&old_doc_path, &new_doc_path, &folder)
}

#[tauri::command]
pub async fn workspace_search(
    workspace_root: String,
    query: String,
    case_sensitive: bool,
    whole_word: bool,
    max_results: Option<usize>,
) -> Result<fs_workspace::SearchWorkspaceResult, String> {
    fs_workspace::search_workspace(
        workspace_root,
        query,
        case_sensitive,
        whole_word,
        max_results,
    )
    .await
}

#[tauri::command]
pub fn get_initial_file_path() -> Option<String> {
    fs_workspace::get_initial_file_path()
}

#[tauri::command]
pub async fn workspace_watch_directory(
    app: tauri::AppHandle,
    dir_path: String,
) -> Result<(), String> {
    crate::fs_watcher::start_watching(app, dir_path)
}

#[tauri::command]
pub async fn workspace_unwatch_directory() -> Result<(), String> {
    crate::fs_watcher::stop_watching();
    Ok(())
}

// CAMark Encrypted Vault Document commands
#[tauri::command]
pub async fn vault_list_documents(caller_profile_id: String) -> Result<Vec<VaultDocument>, String> {
    vault_docs::list_documents(caller_profile_id).await
}

#[tauri::command]
pub async fn vault_save_document(
    input: VaultDocInput,
    caller_profile_id: String,
) -> Result<VaultDocument, String> {
    vault_docs::save_document(input, caller_profile_id).await
}

#[tauri::command]
pub async fn vault_delete_document(id: String) -> Result<(), String> {
    vault_docs::delete_document(id).await
}

// CAMark Standalone HTML Exporter commands
#[tauri::command]
pub async fn export_document_html(
    html_content: String,
    doc_title: String,
    target_path: String,
) -> Result<ExportResult, String> {
    exporter::export_html(html_content, doc_title, target_path).await
}

#[tauri::command]
pub async fn export_document_pdf(
    html_content: String,
    doc_title: String,
    target_path: String,
) -> Result<ExportResult, String> {
    caf_core::pro::require_pro_feature("pdf_export").map_err(|e| e.to_string())?;
    exporter::export_pdf(html_content, doc_title, target_path).await
}

#[tauri::command]
pub async fn ai_copilot_action(action: String, selected_text: String) -> Result<String, CafError> {
    caf_core::pro::require_pro_feature("ai_copilot")?;
    run_blocking(move || run_copilot_sync(&action, &selected_text)).await
}

fn run_copilot_sync(action: &str, text: &str) -> Result<String, CafError> {
    caf_core::pro::require_pro_feature("ai_copilot")?;
    let sys = match action {
        "toc" => "Generate a Markdown Table of Contents from these headings.",
        "summary" => "Generate a clear, high-impact executive summary.",
        "humanize" => "Improve and humanize this Markdown text naturally.",
        "table" => "Convert this text into a properly aligned GFM table.",
        _ => "Format and polish this Markdown text.",
    };
    let prompt = format!("{}\n\n```markdown\n{}\n```", sys, text);
    let s = caf_core::session::get_current_session()
        .unwrap_or_else(|_| caf_core::session::Session::new("default", "member"));
    let resp = ai::chat(&s, &prompt, None, true)?;
    Ok(resp.message)
}

// Pro & GCC Auth Commands
#[tauri::command]
pub async fn pro_status() -> Result<caf_core::pro::ProStatus, CafError> {
    run_blocking(|| {
        // Once per app start: ask GCC whether the stored key is still good for this device.
        caf_core::license_client::revalidate_once();
        caf_core::pro::get_pro_status()
    })
    .await
}

/// Enforces that a named Pro feature is accessible on this machine.
/// Rejects with `Err(CafError::Pro(ProError::FeatureLocked))` if Free.
#[tauri::command]
pub async fn verify_pro_feature(feature: String) -> Result<bool, CafError> {
    run_blocking(move || {
        caf_core::pro::require_pro_feature(&feature)?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn pro_server_available() -> Result<bool, CafError> {
    run_blocking(|| Ok(caf_core::pro::server_available())).await
}

#[tauri::command]
pub async fn pro_login(
    email: String,
    password: String,
) -> Result<caf_core::pro::ProAccount, CafError> {
    run_blocking(move || caf_core::pro::login(&email, &password)).await
}

#[tauri::command]
pub async fn pro_register(
    email: String,
    password: String,
    name: String,
    locale: String,
) -> Result<(), CafError> {
    run_blocking(move || caf_core::pro::register(&email, &password, &name, &locale)).await
}

#[tauri::command]
pub async fn pro_activate_license(
    license_key: String,
) -> Result<caf_core::pro::ProStatus, CafError> {
    run_blocking(move || caf_core::pro::activate_license(&license_key)).await
}

#[tauri::command]
pub async fn pro_logout() -> Result<(), CafError> {
    run_blocking(caf_core::pro::logout).await
}
