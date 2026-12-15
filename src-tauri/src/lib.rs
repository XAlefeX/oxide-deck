pub mod auth;
pub mod engine;
pub mod inspector;
pub mod models;
pub mod recovery;
pub mod toolchain;

use auth::{
    detect_system_browsers, disconnect_youtube_account, has_valid_saved_youtube_cookies,
    import_cookies_from_text, open_companion_extension_folder, open_youtube_login_popup,
    scan_downloads_for_cookies, sync_cookies_from_browser,
};
use engine::EngineState;
use inspector::inspect_youtube_media;
use models::{
    AppError, AppSettings, BrowserSyncResult, DetectedBrowser, DownloadJob, EnqueueBatchRequest,
    EnqueueLocalRequest, HardwareInfo, InitialAppState, InspectedMedia, YouTubeAuthMode,
};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};
use toolchain::{probe_hardware, shell_open_path, shell_open_url, shell_reveal_in_folder};

#[tauri::command]
async fn get_initial_state(state: State<'_, EngineState>) -> Result<InitialAppState, AppError> {
    let settings = state.0.settings.read().await.clone();
    let hardware = state.0.hardware.read().await.clone();
    let jobs = state.0.jobs.read().await.clone();
    Ok(InitialAppState {
        settings,
        hardware,
        jobs,
    })
}

#[tauri::command]
async fn update_settings(
    new_settings: AppSettings,
    state: State<'_, EngineState>,
) -> Result<InitialAppState, AppError> {
    let mut normalized = new_settings.normalized();
    let has_saved = has_valid_saved_youtube_cookies(&state.0.config_dir);
    let has_custom = normalized
        .custom_cookies_file
        .as_deref()
        .map(|p| Path::new(p).is_file())
        .unwrap_or(false);
    normalized.youtube_account_connected = match normalized.youtube_auth_mode {
        YouTubeAuthMode::None => false,
        YouTubeAuthMode::AppLogin => has_saved,
        YouTubeAuthMode::BrowserCookies => true,
        YouTubeAuthMode::CookieFile => has_custom,
    };
    let _ = tokio::fs::create_dir_all(&normalized.download_dir).await;

    let settings_path = state.0.config_dir.join("settings.json");
    if let Ok(bytes) = serde_json::to_vec_pretty(&normalized) {
        let _ = tokio::fs::write(&settings_path, bytes).await;
    }

    let hw = probe_hardware(&normalized).await;

    {
        *state.0.settings.write().await = normalized.clone();
        *state.0.hardware.write().await = hw.clone();
    }

    state.0.scheduler_notify.notify_waiters();

    let jobs = state.0.jobs.read().await.clone();
    Ok(InitialAppState {
        settings: normalized,
        hardware: hw,
        jobs,
    })
}

#[tauri::command]
async fn list_system_browsers() -> Result<Vec<DetectedBrowser>, AppError> {
    Ok(detect_system_browsers().await)
}

#[tauri::command]
async fn sync_browser_cookies(
    browser_id: String,
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<BrowserSyncResult, AppError> {
    sync_cookies_from_browser(&app, state.inner(), &browser_id).await
}

#[tauri::command]
async fn import_cookies_clipboard(
    raw_text: String,
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<BrowserSyncResult, AppError> {
    import_cookies_from_text(&app, state.inner(), &raw_text).await
}

#[tauri::command]
async fn open_external_youtube() -> Result<(), AppError> {
    shell_open_url("https://www.youtube.com").map_err(AppError::Operation)
}

#[tauri::command]
async fn open_extension_setup_folder(
    state: State<'_, EngineState>,
) -> Result<String, AppError> {
    open_companion_extension_folder(state.inner()).await
}

#[tauri::command]
async fn open_cookie_extension_store() -> Result<(), AppError> {
    shell_open_url(
        "https://chromewebstore.google.com/detail/get-cookiestxt-locally/cclelndahbckbenkjhflpdbgdldlbecc",
    )
    .map_err(AppError::Operation)
}

#[tauri::command]
async fn scan_downloads_cookies(
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<BrowserSyncResult, AppError> {
    scan_downloads_for_cookies(&app, state.inner()).await
}

#[tauri::command]
async fn connect_youtube_account(
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<(), AppError> {
    open_youtube_login_popup(app, state.inner().clone()).await
}

#[tauri::command]
async fn logout_youtube_account(
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<AppSettings, AppError> {
    disconnect_youtube_account(&app, state.inner()).await
}

#[tauri::command]
async fn refresh_hardware_info(state: State<'_, EngineState>) -> Result<HardwareInfo, AppError> {
    let settings = state.0.settings.read().await.clone();
    let hw = probe_hardware(&settings).await;
    *state.0.hardware.write().await = hw.clone();
    Ok(hw)
}

#[tauri::command]
async fn inspect_youtube_url(
    url: String,
    prefer_playlist: Option<bool>,
    state: State<'_, EngineState>,
) -> Result<InspectedMedia, AppError> {
    let settings = state.0.settings.read().await.clone();
    inspect_youtube_media(&url, prefer_playlist, &settings, &state.0.config_dir).await
}

#[tauri::command]
async fn enqueue_youtube_jobs(
    request: EnqueueBatchRequest,
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<Vec<DownloadJob>, AppError> {
    state.enqueue_youtube_batch(&app, request).await
}

#[tauri::command]
async fn enqueue_local_conversions(
    request: EnqueueLocalRequest,
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<Vec<DownloadJob>, AppError> {
    state.enqueue_local_files(&app, request).await
}

#[tauri::command]
async fn cancel_job(
    job_id: String,
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<(), AppError> {
    state.cancel_job(&app, &job_id).await
}

#[tauri::command]
async fn retry_job(
    job_id: String,
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<(), AppError> {
    state.retry_job(&app, &job_id).await
}

#[tauri::command]
async fn retry_all_failed_jobs(
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<usize, AppError> {
    state.retry_all_failed_jobs(&app).await
}

#[tauri::command]
async fn remove_job(
    job_id: String,
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<(), AppError> {
    state.remove_job(&app, &job_id).await
}

#[tauri::command]
async fn clear_finished_jobs(
    app: AppHandle,
    state: State<'_, EngineState>,
) -> Result<(), AppError> {
    state.clear_finished(&app).await
}

#[tauri::command]
async fn open_output_folder(
    custom_path: Option<String>,
    state: State<'_, EngineState>,
) -> Result<(), AppError> {
    let dir = match custom_path {
        Some(p) if !p.trim().is_empty() => PathBuf::from(p),
        _ => PathBuf::from(&state.0.settings.read().await.download_dir),
    };
    let _ = tokio::fs::create_dir_all(&dir).await;
    shell_open_path(&dir).map_err(AppError::Operation)
}

#[tauri::command]
async fn play_media_file(file_path: String) -> Result<(), AppError> {
    let p = PathBuf::from(&file_path);
    shell_open_path(&p).map_err(AppError::Operation)
}

#[tauri::command]
async fn reveal_in_explorer(file_path: String) -> Result<(), AppError> {
    let p = PathBuf::from(&file_path);
    shell_reveal_in_folder(&p).map_err(AppError::Operation)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let engine = tauri::async_runtime::block_on(EngineState::initialize(&handle));
            app.manage(engine);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_initial_state,
            update_settings,
            list_system_browsers,
            sync_browser_cookies,
            import_cookies_clipboard,
            open_external_youtube,
            open_extension_setup_folder,
            open_cookie_extension_store,
            scan_downloads_cookies,
            connect_youtube_account,
            logout_youtube_account,
            refresh_hardware_info,
            inspect_youtube_url,
            enqueue_youtube_jobs,
            enqueue_local_conversions,
            cancel_job,
            retry_job,
            retry_all_failed_jobs,
            remove_job,
            clear_finished_jobs,
            open_output_folder,
            play_media_file,
            reveal_in_explorer,
        ])
        .run(tauri::generate_context!())
        .expect("erro fatal ao executar Oxide Deck");
}
