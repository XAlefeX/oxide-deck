use crate::auth::{apply_youtube_auth_args, has_valid_saved_youtube_cookies};
use crate::models::{
    format_clip_filename_suffix, sanitize_filename, AppError, AppSettings, AudioFormat,
    DownloadJob, EnqueueBatchRequest, EnqueueLocalRequest, HardwareAccelMode, HardwareInfo,
    JobStage, MediaMode, VideoContainer, VideoQuality,
};
use crate::recovery::{
    is_age_or_login_required_error, is_placeholder_or_missing_title,
    is_recoverable_unavailable_error, recover_unavailable_video,
};
use crate::toolchain::{
    apply_media_env, probe_hardware, resolve_binaries, silent_command, ResolvedBinaries,
};
use chrono::Utc;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::sync::{Mutex, Notify, RwLock, Semaphore};
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub const EVENT_JOB_UPDATED: &str = "oxide://job-updated";
pub const EVENT_QUEUE_SNAPSHOT: &str = "oxide://queue-snapshot";
const MAX_HISTORY_ITEMS: usize = 2500;

pub struct EngineInner {
    pub settings: RwLock<AppSettings>,
    pub hardware: RwLock<HardwareInfo>,
    pub jobs: RwLock<Vec<DownloadJob>>,
    pub cancel_tokens: Mutex<HashMap<String, CancellationToken>>,
    pub active_workers: AtomicUsize,
    pub disk_io_sem: Semaphore,
    pub scheduler_notify: Notify,
    pub config_dir: PathBuf,
}

#[derive(Clone)]
pub struct EngineState(pub Arc<EngineInner>);

struct ActiveWorkerGuard {
    inner: Arc<EngineInner>,
    job_id: String,
}

impl Drop for ActiveWorkerGuard {
    fn drop(&mut self) {
        self.inner.active_workers.fetch_sub(1, Ordering::SeqCst);
        let inner = Arc::clone(&self.inner);
        let job_id = self.job_id.clone();
        tokio::spawn(async move {
            inner.cancel_tokens.lock().await.remove(&job_id);
            inner.scheduler_notify.notify_waiters();
        });
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParsedProgress {
    pub percent: Option<f64>,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub speed_text: String,
    pub eta_text: String,
}

pub fn format_speed(bps: f64) -> String {
    if !bps.is_finite() || bps <= 0.0 {
        return String::new();
    }
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    if bps >= MB {
        format!("{:.1} MB/s", bps / MB)
    } else {
        format!("{:.0} KB/s", bps / KB)
    }
}

pub fn format_eta(secs: u64) -> String {
    let mins = secs / 60;
    let rem = secs % 60;
    if mins >= 60 {
        let hrs = mins / 60;
        let m = mins % 60;
        format!("{hrs:02}:{m:02}:{rem:02}")
    } else {
        format!("{mins:02}:{rem:02}")
    }
}

fn parse_num_f64(field: &str) -> Option<f64> {
    let clean = field.trim().trim_end_matches('%').trim();
    if clean.is_empty() || clean.eq_ignore_ascii_case("NA") || clean.eq_ignore_ascii_case("none") {
        return None;
    }
    clean
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite() && *v >= 0.0)
}

pub fn parse_ytdlp_progress_line(line: &str) -> Option<ParsedProgress> {
    let payload = line.trim().strip_prefix("OXIDE_DL|")?;
    let parts: Vec<&str> = payload.split('|').collect();
    if parts.len() < 6 {
        return None;
    }

    let raw_pct = parse_num_f64(parts[0]);
    let downloaded_bytes = parse_num_f64(parts[1]).map(|v| v as u64).unwrap_or(0);
    let exact_total = parse_num_f64(parts[2]).map(|v| v as u64).filter(|&v| v > 0);
    let est_total = parse_num_f64(parts[3]).map(|v| v as u64).filter(|&v| v > 0);
    let total_bytes = exact_total.or(est_total);

    // Quando o servidor fornece total exato, calcula pelos bytes reais.
    // Em fluxos segmentados/HLS onde total_bytes = NA, prioriza progress._percent_str
    // para evitar saltos falsos para 100% causados por estimativas iniciais baixas.
    let computed_pct = match (exact_total, raw_pct, est_total) {
        (Some(tot), _, _) if tot > 0 && downloaded_bytes > 0 => {
            Some(((downloaded_bytes as f64 / tot as f64) * 100.0).clamp(0.0, 100.0))
        }
        (None, Some(p), _) => Some(p.clamp(0.0, 100.0)),
        (None, None, Some(est)) if est > 0 && downloaded_bytes > 0 => {
            Some(((downloaded_bytes as f64 / est as f64) * 100.0).clamp(0.0, 99.5))
        }
        _ => None,
    };

    let speed_text = parse_num_f64(parts[4]).map(format_speed).unwrap_or_default();
    let eta_text = parse_num_f64(parts[5])
        .map(|v| format_eta(v.round() as u64))
        .unwrap_or_default();

    Some(ParsedProgress {
        percent: computed_pct,
        downloaded_bytes,
        total_bytes,
        speed_text,
        eta_text,
    })
}

pub fn parse_ffmpeg_section_stderr(line: &str, target_clip_secs: f64) -> Option<ParsedProgress> {
    if !line.contains("time=") {
        return None;
    }

    let time_pos = line.find("time=")? + 5;
    let time_token = line[time_pos..].split_whitespace().next()?;
    if time_token.starts_with('-') || time_token.eq_ignore_ascii_case("N/A") {
        return None;
    }

    let mut parts = time_token.split(':');
    let h: f64 = parts.next()?.parse().ok()?;
    let m: f64 = parts.next()?.parse().ok()?;
    let s: f64 = parts.next()?.parse().ok()?;
    let elapsed_secs = h * 3600.0 + m * 60.0 + s;

    let pct = if target_clip_secs > 0.0 {
        Some(((elapsed_secs / target_clip_secs) * 100.0).clamp(1.0, 99.5))
    } else {
        None
    };

    let mut downloaded_bytes = 0u64;
    if let Some(sz_idx) = line.find("size=") {
        let rest = line[sz_idx + 5..].trim_start();
        let token = rest.split_whitespace().next().unwrap_or("");
        let lower = token.to_ascii_lowercase();
        if let Some(num_str) = lower.strip_suffix("kib").or_else(|| lower.strip_suffix("kb")) {
            if let Ok(kb) = num_str.trim().parse::<f64>() {
                downloaded_bytes = (kb * 1024.0) as u64;
            }
        } else if let Some(num_str) = lower.strip_suffix("mib").or_else(|| lower.strip_suffix("mb"))
        {
            if let Ok(mb) = num_str.trim().parse::<f64>() {
                downloaded_bytes = (mb * 1024.0 * 1024.0) as u64;
            }
        }
    }

    let mut speed_text = String::new();
    if let Some(sp_idx) = line.find("speed=") {
        let rest = line[sp_idx + 6..].trim_start();
        let token = rest.split_whitespace().next().unwrap_or("");
        if !token.is_empty() && !token.eq_ignore_ascii_case("N/A") {
            speed_text = token.to_string();
        }
    }

    Some(ParsedProgress {
        percent: pct,
        downloaded_bytes,
        total_bytes: None,
        speed_text,
        eta_text: String::new(),
    })
}

fn load_json_file<T: serde::de::DeserializeOwned>(path: &Path) -> Option<T> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn save_json_file<T: serde::Serialize>(path: &Path, value: &T) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(bytes) = serde_json::to_vec_pretty(value) {
        let _ = std::fs::write(path, bytes);
    }
}

#[cfg(windows)]
fn available_drive_free_bytes(path: &Path) -> u64 {
    use std::os::windows::ffi::OsStrExt;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetDiskFreeSpaceExW(
            lp_directory_name: *const u16,
            lp_free_bytes_available_to_caller: *mut u64,
            lp_total_number_of_bytes: *mut u64,
            lp_total_number_of_free_bytes: *mut u64,
        ) -> i32;
    }

    let root = path
        .components()
        .next()
        .map(|c| format!("{}\\", c.as_os_str().to_string_lossy()))
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let wide: Vec<u16> = std::ffi::OsStr::new(&root)
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    let mut free_avail: u64 = 0;
    // SAFETY: `wide` é uma string UTF-16 terminada em nulo válida e `free_avail` tem alinhamento válido.
    let ok = unsafe {
        GetDiskFreeSpaceExW(
            wide.as_ptr(),
            &mut free_avail,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        )
    };
    if ok != 0 {
        free_avail
    } else {
        0
    }
}

#[cfg(not(windows))]
fn available_drive_free_bytes(_path: &Path) -> u64 {
    0
}

fn drive_letter_upper(path: &Path) -> Option<char> {
    let s = path.to_string_lossy();
    let bytes = s.as_bytes();
    if bytes.len() >= 2 && bytes[1] == b':' && bytes[0].is_ascii_alphabetic() {
        Some((bytes[0] as char).to_ascii_uppercase())
    } else {
        None
    }
}

/// Para vídeos em lote, usa o drive rápido do sistema (geralmente NVMe `C:\`) como staging temporário
/// quando a pasta de destino fica em outro disco (como SSD SATA/HDD), evitando que escrita + `[Merger]`
/// saturem o cache de escrita do disco de destino; caso contrário faz staging local com `rename` instantâneo.
fn pick_staging_dir(base_out_dir: &Path, mode: MediaMode, job_id: &str) -> PathBuf {
    if mode == MediaMode::Video {
        let sys_temp = std::env::temp_dir().join("oxide_deck_stage");
        let dst_drive = drive_letter_upper(base_out_dir);
        let tmp_drive = drive_letter_upper(&sys_temp);
        if dst_drive.is_some()
            && tmp_drive.is_some()
            && dst_drive != tmp_drive
            && available_drive_free_bytes(&sys_temp) >= 20 * 1024 * 1024 * 1024
        {
            return sys_temp.join(job_id);
        }
    }
    base_out_dir.join(".oxide_tmp").join(job_id)
}

fn is_heavy_4k_video(job: &DownloadJob) -> bool {
    job.source_kind != "local"
        && job.mode == MediaMode::Video
        && matches!(
            job.video_quality,
            Some(VideoQuality::Best | VideoQuality::Q2160p | VideoQuality::Q1440p)
        )
}

fn resolve_unique_output_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    for n in 2..=9999 {
        let candidate = dir.join(format!("{stem} ({n}).{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    dir.join(format!("{stem}_{}.{ext}", Uuid::new_v4().simple()))
}

fn build_output_stem(job: &DownloadJob) -> String {
    let base = match job.playlist_index {
        Some(idx) if job.playlist_title.is_some() => {
            format!("{idx:03} - {}", sanitize_filename(&job.title))
        }
        _ => sanitize_filename(&job.title),
    };

    if let Some(clip_tag) = format_clip_filename_suffix(job.clip_start_secs, job.clip_end_secs) {
        format!("{base} {clip_tag}")
    } else {
        base
    }
}

fn build_engine_badge(
    source_kind: &str,
    mode: MediaMode,
    audio_fmt: Option<AudioFormat>,
    accel: HardwareAccelMode,
    hw: &HardwareInfo,
    configured_threads: usize,
    fragments: usize,
    lang: crate::models::AppLanguage,
) -> String {
    let is_en = lang.is_en();
    if source_kind == "youtube"
        && (mode == MediaMode::Video
            || audio_fmt
                .map(AudioFormat::is_direct_without_conversion)
                .unwrap_or(false))
    {
        return if is_en {
            format!("HTTPS Direct · {fragments}x Stream")
        } else {
            format!("Direto HTTPS · {fragments}x Stream")
        };
    }

    let threads = if configured_threads == 0 {
        hw.cpu_cores
    } else {
        configured_threads.min(hw.cpu_cores.max(1))
    };

    match (mode, accel) {
        (MediaMode::Video, HardwareAccelMode::HybridAuto | HardwareAccelMode::GpuPriority)
            if hw.has_gpu_encoder =>
        {
            if is_en {
                format!("GPU Accel + {threads}T")
            } else {
                format!("Aceleração GPU + {threads}T")
            }
        }
        _ => {
            if is_en {
                format!("Direct Pipeline · {threads}T")
            } else {
                format!("Pipeline Direto · {threads}T")
            }
        }
    }
}

impl EngineState {
    pub async fn initialize(app: &AppHandle) -> Self {
        let config_dir = app.path().app_config_dir().unwrap_or_else(|_| {
            dirs::config_dir()
                .unwrap_or_else(|| PathBuf::from("."))
                .join("studio.oxidedeck.desktop")
        });
        let _ = std::fs::create_dir_all(&config_dir);

        let settings_path = config_dir.join("settings.json");
        let mut settings = load_json_file::<AppSettings>(&settings_path)
            .unwrap_or_default()
            .normalized();
        let has_saved_cookie = has_valid_saved_youtube_cookies(&config_dir);
        let has_custom_cookie = settings
            .custom_cookies_file
            .as_deref()
            .map(|p| Path::new(p).is_file())
            .unwrap_or(false);
        settings.youtube_account_connected = match settings.youtube_auth_mode {
            crate::models::YouTubeAuthMode::None => false,
            crate::models::YouTubeAuthMode::AppLogin => has_saved_cookie,
            crate::models::YouTubeAuthMode::BrowserCookies => true,
            crate::models::YouTubeAuthMode::CookieFile => has_custom_cookie,
        };
        let _ = std::fs::create_dir_all(&settings.download_dir);
        save_json_file(&settings_path, &settings);

        let history_path = config_dir.join("jobs_history.json");
        let mut jobs = load_json_file::<Vec<DownloadJob>>(&history_path).unwrap_or_default();
        for job in &mut jobs {
            if matches!(
                job.stage,
                JobStage::Queued
                    | JobStage::Downloading
                    | JobStage::Recovering
                    | JobStage::Converting
            ) {
                job.stage = JobStage::Cancelled;
                job.speed_text.clear();
                job.eta_text.clear();
                job.error_message = Some("Sessão encerrada antes da conclusão.".into());
            }
        }

        let _ = tokio::fs::remove_dir_all(std::env::temp_dir().join("oxide_deck_stage")).await;
        let _ = tokio::fs::remove_dir_all(PathBuf::from(&settings.download_dir).join(".oxide_tmp")).await;

        let hardware = probe_hardware(&settings).await;

        let state = Self(Arc::new(EngineInner {
            settings: RwLock::new(settings),
            hardware: RwLock::new(hardware),
            jobs: RwLock::new(jobs),
            cancel_tokens: Mutex::new(HashMap::new()),
            active_workers: AtomicUsize::new(0),
            disk_io_sem: Semaphore::new(1),
            scheduler_notify: Notify::new(),
            config_dir,
        }));

        state.spawn_scheduler(app.clone());
        crate::auth::start_cookie_bridge(app.clone(), state.clone()).await;
        state
    }

    pub fn persist_jobs_snapshot(&self, jobs: &[DownloadJob]) {
        let history_path = self.0.config_dir.join("jobs_history.json");
        let capped: Vec<DownloadJob> = jobs.iter().take(MAX_HISTORY_ITEMS).cloned().collect();
        save_json_file(&history_path, &capped);
    }

    pub async fn emit_job_update(&self, app: &AppHandle, job_id: &str, persist: bool) {
        let (job_opt, snapshot_opt) = {
            let jobs = self.0.jobs.read().await;
            let found = jobs.iter().find(|j| j.id == job_id).cloned();
            let snap = persist.then(|| jobs.clone());
            (found, snap)
        };
        if let Some(job) = job_opt {
            let _ = app.emit(EVENT_JOB_UPDATED, &job);
        }
        if let Some(snap) = snapshot_opt {
            self.persist_jobs_snapshot(&snap);
        }
    }

    pub async fn emit_full_queue(&self, app: &AppHandle) {
        let snap = self.0.jobs.read().await.clone();
        self.persist_jobs_snapshot(&snap);
        let _ = app.emit(EVENT_QUEUE_SNAPSHOT, &snap);
    }

    fn spawn_scheduler(&self, app: AppHandle) {
        let engine = self.clone();
        tokio::spawn(async move {
            loop {
                loop {
                    let max_conc = engine.0.settings.read().await.max_concurrent_downloads;
                    let current = engine.0.active_workers.load(Ordering::SeqCst);
                    if current >= max_conc {
                        break;
                    }

                    // Despacha em ordem natural (#01, #02...), porém limita streams pesados 4K/2K a no máximo 2 simultâneos
                    // para impedir que 5-10 vídeos de 1+ GB saturem a rede, provoquem throttle ou travem o SSD/HDD.
                    let next_job_opt = {
                        let mut jobs = engine.0.jobs.write().await;
                        let active_heavy = jobs
                            .iter()
                            .filter(|j| {
                                matches!(
                                    j.stage,
                                    JobStage::Downloading | JobStage::Recovering | JobStage::Converting
                                ) && is_heavy_4k_video(j)
                            })
                            .count();
                        let heavy_cap = max_conc.min(2);

                        let chosen_idx = jobs.iter().position(|j| {
                            j.stage == JobStage::Queued
                                && (!is_heavy_4k_video(j) || active_heavy < heavy_cap)
                        });

                        if let Some(idx) = chosen_idx {
                            let job = &mut jobs[idx];
                            job.stage = if job.source_kind == "local" {
                                JobStage::Converting
                            } else {
                                JobStage::Downloading
                            };
                            job.error_message = None;
                            Some(job.clone())
                        } else {
                            None
                        }
                    };

                    let Some(job) = next_job_opt else {
                        break;
                    };

                    let slot_idx = engine.0.active_workers.fetch_add(1, Ordering::SeqCst);
                    let token = CancellationToken::new();
                    engine
                        .0
                        .cancel_tokens
                        .lock()
                        .await
                        .insert(job.id.clone(), token.clone());

                    engine.emit_job_update(&app, &job.id, false).await;

                    let worker_engine = engine.clone();
                    let worker_app = app.clone();
                    tokio::spawn(async move {
                        let _guard = ActiveWorkerGuard {
                            inner: Arc::clone(&worker_engine.0),
                            job_id: job.id.clone(),
                        };
                        // Pequeno jitter escalonado evita burst de 10 handshakes simultâneos no mesmo milissegundo
                        if slot_idx > 0 {
                            tokio::time::sleep(Duration::from_millis((slot_idx as u64 % 8) * 90))
                                .await;
                        }
                        worker_engine
                            .execute_job_pipeline(&worker_app, job, token)
                            .await;
                    });
                }

                engine.0.scheduler_notify.notified().await;
            }
        });
    }

    pub async fn enqueue_youtube_batch(
        &self,
        app: &AppHandle,
        req: EnqueueBatchRequest,
    ) -> Result<Vec<DownloadJob>, AppError> {
        if req.items.is_empty() {
            return Err(AppError::Operation(
                "Selecione ao menos um item para adicionar à fila.".into(),
            ));
        }

        let settings = self.0.settings.read().await.clone();
        let hw = self.0.hardware.read().await.clone();

        let (quality_label, vq, vc, af) = match req.mode {
            MediaMode::Video => {
                let q = req.video_quality.unwrap_or(VideoQuality::Q1080p);
                let c = req.video_container.unwrap_or(VideoContainer::Mp4);
                (
                    format!("{} · {}", q.label(), c.label()),
                    Some(q),
                    Some(c),
                    None,
                )
            }
            MediaMode::Audio => {
                let a = req.audio_format.unwrap_or(AudioFormat::Mp3_320);
                (a.label().to_string(), None, None, Some(a))
            }
        };

        let badge = build_engine_badge(
            "youtube",
            req.mode,
            af,
            settings.hardware_accel,
            &hw,
            settings.cpu_threads,
            settings.concurrent_fragments,
            settings.language,
        );

        let now_ms = Utc::now().timestamp_millis();
        let mut created = Vec::with_capacity(req.items.len());

        for (offset, item) in req.items.into_iter().enumerate() {
            if let (Some(s), Some(e)) = (item.clip_start_secs, item.clip_end_secs) {
                if e <= s {
                    return Err(AppError::Operation(
                        "No corte de trecho, o tempo final precisa ser maior que o tempo inicial."
                            .into(),
                    ));
                }
            }

            let job = DownloadJob {
                id: Uuid::new_v4().to_string(),
                source_kind: "youtube".into(),
                url: item.url,
                title: item.title,
                uploader: item.uploader,
                thumbnail: item.thumbnail,
                playlist_title: req.playlist_title.clone(),
                playlist_index: item.playlist_index,
                duration_secs: item.duration_secs,
                clip_start_secs: item.clip_start_secs,
                clip_end_secs: item.clip_end_secs,
                mode: req.mode,
                quality_label: quality_label.clone(),
                video_quality: vq,
                video_container: vc,
                audio_format: af,
                stage: JobStage::Queued,
                download_percent: 0.0,
                convert_percent: 0.0,
                speed_text: String::new(),
                eta_text: String::new(),
                downloaded_bytes: 0,
                total_bytes: None,
                engine_badge: badge.clone(),
                recovery_source: None,
                output_path: None,
                error_message: None,
                created_at_ms: now_ms + (offset as i64),
            };
            created.push(job);
        }

        {
            let mut jobs = self.0.jobs.write().await;
            // Mantém ordem natural (#01, #02, #03...) no topo dos itens enfileirados!
            for (idx, job) in created.iter().enumerate() {
                jobs.insert(idx, job.clone());
            }
        }

        self.emit_full_queue(app).await;
        self.0.scheduler_notify.notify_waiters();
        Ok(created)
    }

    pub async fn enqueue_local_files(
        &self,
        app: &AppHandle,
        req: EnqueueLocalRequest,
    ) -> Result<Vec<DownloadJob>, AppError> {
        if req.file_paths.is_empty() {
            return Err(AppError::Operation(
                "Nenhum arquivo local selecionado.".into(),
            ));
        }

        if let (Some(s), Some(e)) = (req.clip_start_secs, req.clip_end_secs) {
            if e <= s {
                return Err(AppError::Operation(
                    "No corte de trecho, o tempo final precisa ser maior que o tempo inicial."
                        .into(),
                ));
            }
        }

        let settings = self.0.settings.read().await.clone();
        let hw = self.0.hardware.read().await.clone();

        let (quality_label, vc, af) = match req.mode {
            MediaMode::Audio => {
                let a = req.audio_format.unwrap_or(AudioFormat::Mp3_320);
                (a.label().to_string(), None, Some(a))
            }
            MediaMode::Video => {
                let c = req.video_container.unwrap_or(VideoContainer::Mp4);
                (format!("Conversão GPU/CPU · {}", c.label()), Some(c), None)
            }
        };

        let badge = build_engine_badge(
            "local",
            req.mode,
            af,
            settings.hardware_accel,
            &hw,
            settings.cpu_threads,
            settings.concurrent_fragments,
            settings.language,
        );

        let now_ms = Utc::now().timestamp_millis();
        let mut created = Vec::with_capacity(req.file_paths.len());

        for (offset, path_str) in req.file_paths.into_iter().enumerate() {
            let p = PathBuf::from(&path_str);
            if !p.is_file() {
                continue;
            }
            let stem = p
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Arquivo Local")
                .to_string();
            let size = std::fs::metadata(&p).map(|m| m.len()).ok();

            created.push(DownloadJob {
                id: Uuid::new_v4().to_string(),
                source_kind: "local".into(),
                url: path_str,
                title: stem,
                uploader: Some("Arquivo Local".into()),
                thumbnail: None,
                playlist_title: None,
                playlist_index: None,
                duration_secs: None,
                clip_start_secs: req.clip_start_secs,
                clip_end_secs: req.clip_end_secs,
                mode: req.mode,
                quality_label: quality_label.clone(),
                video_quality: None,
                video_container: vc,
                audio_format: af,
                stage: JobStage::Queued,
                download_percent: 100.0,
                convert_percent: 0.0,
                speed_text: String::new(),
                eta_text: String::new(),
                downloaded_bytes: size.unwrap_or(0),
                total_bytes: size,
                engine_badge: badge.clone(),
                recovery_source: None,
                output_path: None,
                error_message: None,
                created_at_ms: now_ms + (offset as i64),
            });
        }

        {
            let mut jobs = self.0.jobs.write().await;
            for (idx, job) in created.iter().enumerate() {
                jobs.insert(idx, job.clone());
            }
        }

        self.emit_full_queue(app).await;
        self.0.scheduler_notify.notify_waiters();
        Ok(created)
    }

    pub async fn cancel_job(&self, app: &AppHandle, job_id: &str) -> Result<(), AppError> {
        if let Some(tok) = self.0.cancel_tokens.lock().await.get(job_id).cloned() {
            tok.cancel();
            return Ok(());
        }

        let mut changed = false;
        {
            let mut jobs = self.0.jobs.write().await;
            if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
                if job.stage == JobStage::Queued {
                    job.stage = JobStage::Cancelled;
                    job.speed_text.clear();
                    job.eta_text.clear();
                    changed = true;
                }
            }
        }
        if changed {
            self.emit_job_update(app, job_id, true).await;
        }
        Ok(())
    }

    pub async fn retry_job(&self, app: &AppHandle, job_id: &str) -> Result<(), AppError> {
        let mut retried = false;
        {
            let mut jobs = self.0.jobs.write().await;
            if let Some(job) = jobs.iter_mut().find(|j| j.id == job_id) {
                if matches!(job.stage, JobStage::Failed | JobStage::Cancelled) {
                    job.stage = JobStage::Queued;
                    job.download_percent = if job.source_kind == "local" {
                        100.0
                    } else {
                        0.0
                    };
                    job.convert_percent = 0.0;
                    job.speed_text.clear();
                    job.eta_text.clear();
                    job.error_message = None;
                    retried = true;
                }
            }
        }
        if retried {
            self.emit_job_update(app, job_id, true).await;
            self.0.scheduler_notify.notify_waiters();
        }
        Ok(())
    }

    pub async fn retry_all_failed_jobs(&self, app: &AppHandle) -> Result<usize, AppError> {
        let mut count = 0usize;
        {
            let mut jobs = self.0.jobs.write().await;
            for job in jobs.iter_mut() {
                if matches!(job.stage, JobStage::Failed | JobStage::Cancelled) {
                    job.stage = JobStage::Queued;
                    job.download_percent = if job.source_kind == "local" {
                        100.0
                    } else {
                        0.0
                    };
                    job.convert_percent = 0.0;
                    job.speed_text.clear();
                    job.eta_text.clear();
                    job.error_message = None;
                    count += 1;
                }
            }
        }
        if count > 0 {
            self.emit_full_queue(app).await;
            self.0.scheduler_notify.notify_waiters();
        }
        Ok(count)
    }

    pub async fn remove_job(&self, app: &AppHandle, job_id: &str) -> Result<(), AppError> {
        if let Some(tok) = self.0.cancel_tokens.lock().await.get(job_id).cloned() {
            tok.cancel();
        }
        {
            let mut jobs = self.0.jobs.write().await;
            jobs.retain(|j| j.id != job_id);
        }
        self.emit_full_queue(app).await;
        Ok(())
    }

    pub async fn clear_finished(&self, app: &AppHandle) -> Result<(), AppError> {
        {
            let mut jobs = self.0.jobs.write().await;
            jobs.retain(|j| {
                !matches!(
                    j.stage,
                    JobStage::Completed | JobStage::Cancelled
                )
            });
        }
        self.emit_full_queue(app).await;
        Ok(())
    }

    async fn execute_job_pipeline(
        &self,
        app: &AppHandle,
        mut job: DownloadJob,
        cancel_token: CancellationToken,
    ) {
        let settings = self.0.settings.read().await.clone();
        let hw = self.0.hardware.read().await.clone();
        let bins = resolve_binaries(&settings);

        let base_out_dir = PathBuf::from(&settings.download_dir);
        let target_dir = match (&job.playlist_title, settings.create_playlist_subfolders) {
            (Some(pl_title), true) if !pl_title.trim().is_empty() => {
                base_out_dir.join(sanitize_filename(pl_title))
            }
            _ => base_out_dir.clone(),
        };

        if let Err(e) = tokio::fs::create_dir_all(&target_dir).await {
            self.fail_job(app, &job.id, format!("Falha ao criar pasta de destino: {e}"))
                .await;
            return;
        }

        let staging_dir = pick_staging_dir(&base_out_dir, job.mode, &job.id);
        if let Err(e) = tokio::fs::create_dir_all(&staging_dir).await {
            self.fail_job(
                app,
                &job.id,
                format!("Falha ao criar diretório temporário: {e}"),
            )
            .await;
            return;
        }

        let pipeline_res = if job.source_kind == "local" {
            let local_input = PathBuf::from(&job.url);
            self.run_conversion_stage(
                app,
                &job,
                &local_input,
                None,
                &target_dir,
                &settings,
                &hw,
                &bins,
                true,
                true,
                false,
                &cancel_token,
            )
            .await
        } else {
            let mut dl_res = self
                .run_download_stage(app, &job, &staging_dir, &settings, &bins, &cancel_token)
                .await;

            // Se o usuário selecionou BrowserCookies direto com o Brave/Chrome aberto e o Windows bloqueou o arquivo SQLite,
            // tenta automaticamente sem `--cookies-from-browser` (usando cache salvo se existir) para nunca travar vídeos públicos!
            if let Err(PipelineStop::Error(ref e_msg)) = dl_res {
                if e_msg.contains("Could not copy Chrome cookie database")
                    || e_msg.contains("Failed to decrypt with DPAPI")
                    || e_msg.contains("Permission denied")
                {
                    let _ = tokio::fs::remove_dir_all(&staging_dir).await;
                    let _ = tokio::fs::create_dir_all(&staging_dir).await;
                    let mut fallback_settings = settings.clone();
                    fallback_settings.youtube_auth_mode =
                        if has_valid_saved_youtube_cookies(&self.0.config_dir) {
                            crate::models::YouTubeAuthMode::AppLogin
                        } else {
                            crate::models::YouTubeAuthMode::None
                        };
                    dl_res = self
                        .run_download_stage(
                            app,
                            &job,
                            &staging_dir,
                            &fallback_settings,
                            &bins,
                            &cancel_token,
                        )
                        .await;
                }
            }

            // Se falhou porque o vídeo foi deletado/removido/bloqueado (ou exige idade sem login),
            // aciona automaticamente o Motor de Recuperação Wayback Machine + Reupload Exato!
            let maybe_err_msg = match &dl_res {
                Err(PipelineStop::Error(msg)) => Some(msg.clone()),
                _ => None,
            };

            if let Some(err_msg) = maybe_err_msg {
                let should_try_recovery = settings.auto_recover_deleted
                    && (is_recoverable_unavailable_error(&err_msg, &job.title)
                        || (is_age_or_login_required_error(&err_msg)
                            && !settings.youtube_account_connected
                            && !is_placeholder_or_missing_title(&job.title)));

                if should_try_recovery {
                    {
                        let mut jobs = self.0.jobs.write().await;
                        if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                            j.stage = JobStage::Recovering;
                            j.speed_text = "Buscando Wayback / Reupload...".into();
                            j.eta_text.clear();
                        }
                    }
                    self.emit_job_update(app, &job.id, false).await;

                    let mut was_cancelled = false;
                    let rec_opt = tokio::select! {
                        _ = cancel_token.cancelled() => {
                            let _ = tokio::fs::remove_dir_all(&staging_dir).await;
                            dl_res = Err(PipelineStop::Cancelled);
                            was_cancelled = true;
                            None
                        }
                        found = recover_unavailable_video(
                            &job.url,
                            &job.title,
                            job.uploader.as_deref(),
                            job.duration_secs,
                            &settings,
                            &self.0.config_dir,
                        ) => found,
                    };

                    if let Some(recovered) = rec_opt {
                        // Limpa pasta temporária e baixa a partir do espelho verificado!
                        let _ = tokio::fs::remove_dir_all(&staging_dir).await;
                        let _ = tokio::fs::create_dir_all(&staging_dir).await;

                        job.url = recovered.download_url.clone();
                        if let Some(new_title) = recovered.resolved_title {
                            if is_placeholder_or_missing_title(&job.title) {
                                job.title = new_title.clone();
                            }
                        }
                        if job.uploader.is_none() {
                            job.uploader = recovered.resolved_uploader.clone();
                        }
                        if job.duration_secs.is_none() {
                            job.duration_secs = recovered.resolved_duration_secs;
                        }
                        job.recovery_source = Some(recovered.source_badge.clone());

                        {
                            let mut jobs = self.0.jobs.write().await;
                            if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                                j.stage = JobStage::Downloading;
                                j.title = job.title.clone();
                                j.uploader = job.uploader.clone();
                                j.duration_secs = job.duration_secs;
                                j.recovery_source = job.recovery_source.clone();
                                j.speed_text = "Baixando mídia recuperada...".into();
                            }
                        }
                        self.emit_job_update(app, &job.id, false).await;

                        dl_res = self
                            .run_download_stage(
                                app,
                                &job,
                                &staging_dir,
                                &settings,
                                &bins,
                                &cancel_token,
                            )
                            .await;
                    } else if !was_cancelled && is_age_or_login_required_error(&err_msg) {
                        dl_res = Err(PipelineStop::Error(
                            "Vídeo exige confirmação de idade/conta: abra Configurações (⚙️) e clique em 'Conectar Conta YouTube'.".into(),
                        ));
                    } else if !was_cancelled && is_placeholder_or_missing_title(&job.title) {
                        dl_res = Err(PipelineStop::Error(
                            "Vídeo removido do YouTube e sem título original arquivado no Wayback Machine.".into(),
                        ));
                    }
                } else if is_age_or_login_required_error(&err_msg) {
                    dl_res = Err(PipelineStop::Error(
                        "Vídeo exige conta logada no YouTube: abra Configurações (⚙️) e clique em 'Conectar Conta YouTube'.".into(),
                    ));
                }
            }

            match dl_res {
                Ok((downloaded_media, thumb_opt)) => {
                    let is_direct_audio = job.mode == MediaMode::Audio
                        && job
                            .audio_format
                            .map(AudioFormat::is_direct_without_conversion)
                            .unwrap_or(false);

                    if job.mode == MediaMode::Video || is_direct_audio {
                        self.move_downloaded_media_with_progress(
                            app,
                            &downloaded_media,
                            &target_dir,
                            &job,
                            &settings,
                            &cancel_token,
                        )
                        .await
                    } else {
                        // Pipeline contínuo em barra única (90% -> 100%) para MP3/FLAC/M4A
                        self.run_conversion_stage(
                            app,
                            &job,
                            &downloaded_media,
                            thumb_opt.as_deref(),
                            &target_dir,
                            &settings,
                            &hw,
                            &bins,
                            false,
                            false,
                            true, // unified_single_bar: avança download_percent 90 -> 100% na mesma barra!
                            &cancel_token,
                        )
                        .await
                    }
                }
                Err(err) => Err(err),
            }
        };

        let _ = tokio::fs::remove_dir_all(&staging_dir).await;

        match pipeline_res {
            Ok(final_path) => {
                let final_size = tokio::fs::metadata(&final_path)
                    .await
                    .map(|m| m.len())
                    .ok();
                {
                    let mut jobs = self.0.jobs.write().await;
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                        j.stage = JobStage::Completed;
                        j.download_percent = 100.0;
                        j.convert_percent = 100.0;
                        j.speed_text.clear();
                        j.eta_text.clear();
                        if let Some(sz) = final_size {
                            j.downloaded_bytes = sz;
                            j.total_bytes = Some(sz);
                        }
                        j.output_path = Some(final_path.to_string_lossy().into_owned());
                        j.error_message = None;
                    }
                }
                self.emit_job_update(app, &job.id, true).await;
            }
            Err(PipelineStop::Cancelled) => {
                {
                    let mut jobs = self.0.jobs.write().await;
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                        j.stage = JobStage::Cancelled;
                        j.speed_text.clear();
                        j.eta_text.clear();
                        j.error_message = None;
                    }
                }
                self.emit_job_update(app, &job.id, true).await;
            }
            Err(PipelineStop::Error(msg)) => {
                self.fail_job(app, &job.id, msg).await;
            }
        }
    }

    async fn fail_job(&self, app: &AppHandle, job_id: &str, message: String) {
        {
            let mut jobs = self.0.jobs.write().await;
            if let Some(j) = jobs.iter_mut().find(|j| j.id == job_id) {
                j.stage = JobStage::Failed;
                j.speed_text.clear();
                j.eta_text.clear();
                j.error_message = Some(message);
            }
        }
        self.emit_job_update(app, job_id, true).await;
    }

    async fn run_download_stage(
        &self,
        app: &AppHandle,
        job: &DownloadJob,
        staging_dir: &Path,
        settings: &AppSettings,
        bins: &ResolvedBinaries,
        cancel_token: &CancellationToken,
    ) -> Result<(PathBuf, Option<PathBuf>), PipelineStop> {
        let mut cmd = silent_command(&bins.ytdlp);
        apply_media_env(&mut cmd, bins);
        apply_youtube_auth_args(&mut cmd, settings, &self.0.config_dir);

        let effective_frags = if is_heavy_4k_video(job) {
            settings.concurrent_fragments.min(4)
        } else {
            settings.concurrent_fragments
        };

        cmd.args([
            "--no-playlist",
            "--newline",
            "--no-colors",
            "--no-warnings",
            "--no-mtime",
            "--remote-components",
            "ejs:github",
            "--socket-timeout",
            "15",
            "--buffer-size",
            "64K",
            "--retries",
            "10",
            "--fragment-retries",
            "10",
            "--extractor-retries",
            "5",
            "--file-access-retries",
            "5",
            "--retry-sleep",
            "http:exp=1:5",
            "--retry-sleep",
            "fragment:exp=1:5",
            "--concurrent-fragments",
            &effective_frags.to_string(),
            "--progress-template",
            "download:OXIDE_DL|%(progress._percent_str)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s",
        ]);

        if let Some(ffmpeg_parent) = bins.ffmpeg.parent() {
            if !ffmpeg_parent.as_os_str().is_empty() {
                cmd.arg("--ffmpeg-location").arg(ffmpeg_parent);
            }
        }

        if let Some(kbps) = settings.speed_limit_kbps {
            if kbps > 0 {
                cmd.arg("--limit-rate").arg(format!("{kbps}K"));
            }
        }

        let has_clip = job.clip_start_secs.is_some() || job.clip_end_secs.is_some();
        let clip_duration_secs = match (job.clip_start_secs, job.clip_end_secs) {
            (Some(s), Some(e)) if e > s => {
                cmd.arg("--download-sections")
                    .arg(format!("*{s:.2}-{e:.2}"))
                    .arg("--force-keyframes-at-cuts");
                Some(e - s)
            }
            (Some(s), None) if s > 0.0 => {
                cmd.arg("--download-sections")
                    .arg(format!("*{s:.2}-inf"))
                    .arg("--force-keyframes-at-cuts");
                job.duration_secs.map(|d| (d - s).max(1.0))
            }
            (None, Some(e)) if e > 0.0 => {
                cmd.arg("--download-sections")
                    .arg(format!("*0.00-{e:.2}"))
                    .arg("--force-keyframes-at-cuts");
                Some(e)
            }
            _ => None,
        };

        let is_direct_audio = job.mode == MediaMode::Audio
            && job
                .audio_format
                .map(AudioFormat::is_direct_without_conversion)
                .unwrap_or(false);

        match job.mode {
            MediaMode::Audio => {
                if is_direct_audio {
                    cmd.args([
                        "-f",
                        "bestaudio[protocol=https][ext=m4a]/bestaudio[ext=m4a]/bestaudio[protocol=https]/bestaudio/best",
                    ]);
                } else {
                    cmd.args(["-f", "bestaudio[protocol=https]/bestaudio/best"]);
                    if clip_duration_secs.is_some() {
                        cmd.args(["--ppa", "Downloader+ffmpeg_o:-b:a 256k"]);
                    }
                    if settings.embed_metadata_and_thumb
                        && job
                            .audio_format
                            .map(AudioFormat::is_mp3)
                            .unwrap_or(true)
                    {
                        // Baixa a miniatura bruta (.webp/.jpg) sem invocar um FFmpeg extra dentro do yt-dlp;
                        // a conversão para capa ID3v2 MJPEG ocorre em memória no passo único de finalização!
                        cmd.arg("--write-thumbnail");
                    }
                }
            }
            MediaMode::Video => {
                let vq = job.video_quality.unwrap_or(VideoQuality::Q1080p);
                let container = job.video_container.unwrap_or(VideoContainer::Mp4);
                let selector = match vq.max_height() {
                    Some(h) => format!(
                        "bestvideo[height<={h}][protocol=https]+bestaudio[protocol=https]/bestvideo[height<={h}]+bestaudio/best[height<={h}]/best"
                    ),
                    None => "bestvideo[protocol=https]+bestaudio[protocol=https]/bestvideo+bestaudio/best".to_string(),
                };
                let sort_order = match container {
                    VideoContainer::Mp4 => "res,fps,proto:https,ext:mp4:m4a",
                    VideoContainer::Mkv => "res,fps,proto:https",
                    VideoContainer::Webm => "res,fps,proto:https,ext:webm:opus",
                };
                cmd.arg("-f").arg(selector);
                cmd.arg("-S").arg(sort_order);
                cmd.arg("--merge-output-format").arg(container.ext());
            }
        }

        // Quando áudio vai finalizar em MP3 na barra única, reserva os últimos 10% (90% -> 100%) para a finalização rápida
        let dl_scale_factor = if job.mode == MediaMode::Audio && !is_direct_audio {
            0.90
        } else {
            1.0
        };

        let out_template = staging_dir.join("raw.%(ext)s");
        cmd.arg("-o").arg(&out_template);
        cmd.arg(&job.url);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            PipelineStop::Error(format!(
                "Não foi possível iniciar o yt-dlp ({}): {e}",
                bins.ytdlp.display()
            ))
        })?;

        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| PipelineStop::Error("Falha ao abrir stdout do yt-dlp".into()))?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| PipelineStop::Error("Falha ao abrir stderr do yt-dlp".into()))?;

        let stderr_engine = self.clone();
        let stderr_app = app.clone();
        let stderr_job_id = job.id.clone();
        let target_clip = clip_duration_secs.unwrap_or(0.0);

        let stderr_handle = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr);
            let mut buf = [0u8; 2048];
            let mut line_acc = Vec::with_capacity(512);
            let mut last_err = String::new();
            let mut max_clip_pct = 0.0_f64;
            let mut last_emit = Instant::now() - Duration::from_millis(200);

            while let Ok(n) = reader.read(&mut buf).await {
                if n == 0 {
                    break;
                }
                for &b in &buf[..n] {
                    if b == b'\r' || b == b'\n' {
                        if !line_acc.is_empty() {
                            let line_str = String::from_utf8_lossy(&line_acc).trim().to_string();
                            line_acc.clear();
                            if !line_str.is_empty() {
                                if has_clip {
                                    if let Some(prog) =
                                        parse_ffmpeg_section_stderr(&line_str, target_clip)
                                    {
                                        if let Some(p) = prog.percent {
                                            let scaled = p * dl_scale_factor;
                                            if scaled > max_clip_pct {
                                                max_clip_pct = scaled;
                                            }
                                        }
                                        if last_emit.elapsed() >= Duration::from_millis(90) {
                                            last_emit = Instant::now();
                                            {
                                                let mut jobs =
                                                    stderr_engine.0.jobs.write().await;
                                                if let Some(j) = jobs
                                                    .iter_mut()
                                                    .find(|j| j.id == stderr_job_id)
                                                {
                                                    if max_clip_pct > j.download_percent {
                                                        j.download_percent = max_clip_pct;
                                                    }
                                                    if prog.downloaded_bytes > 0 {
                                                        j.downloaded_bytes =
                                                            prog.downloaded_bytes;
                                                    }
                                                    if !prog.speed_text.is_empty() {
                                                        j.speed_text = prog.speed_text;
                                                    }
                                                }
                                            }
                                            stderr_engine
                                                .emit_job_update(
                                                    &stderr_app,
                                                    &stderr_job_id,
                                                    false,
                                                )
                                                .await;
                                        }
                                        continue;
                                    }
                                }
                                if line_str.starts_with("ERROR:")
                                    || line_str.contains("HTTP Error")
                                    || line_str.contains("Forbidden")
                                    || line_str.contains("unavailable")
                                    || line_str.contains("Sign in")
                                    || last_err.is_empty()
                                {
                                    last_err = line_str;
                                }
                            }
                        }
                    } else {
                        line_acc.push(b);
                    }
                }
            }
            if !line_acc.is_empty() {
                let tail = String::from_utf8_lossy(&line_acc).trim().to_string();
                if !tail.is_empty() {
                    last_err = tail;
                }
            }
            last_err
        });

        let mut stdout_lines = BufReader::new(stdout).lines();
        let mut stream_index = 0usize;
        let mut completed_streams_bytes: u64 = 0;
        let mut current_stream_dl: u64 = 0;
        let mut current_stream_total: u64 = 0;
        let mut max_seen_pct = 0.0_f64;
        let mut last_emit = Instant::now() - Duration::from_millis(200);

        loop {
            tokio::select! {
                _ = cancel_token.cancelled() => {
                    let _ = child.kill().await;
                    return Err(PipelineStop::Cancelled);
                }
                line_res = stdout_lines.next_line() => {
                    match line_res {
                        Ok(Some(line)) => {
                            let trimmed = line.trim();
                            if trimmed.starts_with("[download] Destination:") {
                                if stream_index > 0 {
                                    completed_streams_bytes = completed_streams_bytes
                                        .saturating_add(current_stream_total.max(current_stream_dl));
                                }
                                current_stream_dl = 0;
                                current_stream_total = 0;
                                stream_index += 1;
                            } else if trimmed.starts_with("[Merger]")
                                || trimmed.starts_with("[Fixup")
                                || trimmed.contains("Downloading video thumbnail")
                            {
                                let finalize_msg = if settings.language.is_en() {
                                    if trimmed.starts_with("[Merger]") {
                                        "Merging video & audio..."
                                    } else {
                                        "Finalizing media..."
                                    }
                                } else if trimmed.starts_with("[Merger]") {
                                    "Mesclando vídeo e áudio..."
                                } else {
                                    "Finalizando mídia..."
                                };
                                let acc_bytes = completed_streams_bytes
                                    .saturating_add(current_stream_total.max(current_stream_dl));
                                {
                                    let mut jobs = self.0.jobs.write().await;
                                    if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                                        let target_pct = if job.mode == MediaMode::Audio && !is_direct_audio {
                                            90.0
                                        } else {
                                            97.8
                                        };
                                        if j.download_percent < target_pct {
                                            j.download_percent = target_pct;
                                        }
                                        if acc_bytes > j.downloaded_bytes {
                                            j.downloaded_bytes = acc_bytes;
                                        }
                                        j.speed_text = finalize_msg.into();
                                        j.eta_text.clear();
                                    }
                                }
                                self.emit_job_update(app, &job.id, false).await;
                            } else if let Some(prog) = parse_ytdlp_progress_line(trimmed) {
                                if prog.downloaded_bytes > current_stream_dl {
                                    current_stream_dl = prog.downloaded_bytes;
                                }
                                if let Some(t) = prog.total_bytes {
                                    current_stream_total = current_stream_total.max(t);
                                }

                                // Vídeo em 4K corresponde a ~95–99% dos bytes; áudio é apenas ~1–5%.
                                let weighted_pct = match (job.mode, stream_index) {
                                    (MediaMode::Video, 0 | 1) => prog.percent.map(|p| p * 0.95),
                                    (MediaMode::Video, _) => prog.percent.map(|p| 95.0 + p * 0.025),
                                    (MediaMode::Audio, _) => prog.percent.map(|p| p * dl_scale_factor),
                                };

                                if let Some(p) = weighted_pct {
                                    if p > max_seen_pct {
                                        max_seen_pct = p.clamp(0.0, 97.9);
                                    }
                                }

                                if last_emit.elapsed() >= Duration::from_millis(80) {
                                    last_emit = Instant::now();
                                    let cum_dl = completed_streams_bytes.saturating_add(current_stream_dl);
                                    let cum_tot = completed_streams_bytes
                                        .saturating_add(current_stream_total.max(current_stream_dl));
                                    {
                                        let mut jobs = self.0.jobs.write().await;
                                        if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                                            if max_seen_pct > j.download_percent {
                                                j.download_percent = max_seen_pct;
                                            }
                                            if cum_dl > 0 {
                                                j.downloaded_bytes = cum_dl;
                                            }
                                            if cum_tot > 0 {
                                                j.total_bytes = Some(cum_tot);
                                            }
                                            j.speed_text = prog.speed_text;
                                            j.eta_text = prog.eta_text;
                                        }
                                    }
                                    self.emit_job_update(app, &job.id, false).await;
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            let _ = child.kill().await;
                            return Err(PipelineStop::Error(format!("Erro ao ler progresso do yt-dlp: {e}")));
                        }
                    }
                }
            }
        }

        let status = tokio::select! {
            _ = cancel_token.cancelled() => {
                let _ = child.kill().await;
                return Err(PipelineStop::Cancelled);
            }
            st = child.wait() => st.map_err(|e| PipelineStop::Error(format!("Falha ao aguardar yt-dlp: {e}")))?,
        };

        let last_stderr = stderr_handle.await.unwrap_or_default();
        if !status.success() {
            let reason = if last_stderr.is_empty() {
                format!("yt-dlp encerrou com código {:?}", status.code())
            } else {
                last_stderr.replace("ERROR: ", "")
            };
            return Err(PipelineStop::Error(reason));
        }

        let mut media_file: Option<(PathBuf, u64)> = None;
        let mut thumb_file: Option<PathBuf> = None;

        let mut rd = tokio::fs::read_dir(staging_dir)
            .await
            .map_err(|e| PipelineStop::Error(format!("Erro ao ler pasta temporária: {e}")))?;

        while let Ok(Some(entry)) = rd.next_entry().await {
            let p = entry.path();
            if !p.is_file() {
                continue;
            }
            let ext = p
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();

            if matches!(ext.as_str(), "jpg" | "jpeg" | "png" | "webp") {
                thumb_file = Some(p);
            } else if !matches!(ext.as_str(), "part" | "ytdl" | "json") {
                let len = entry.metadata().await.map(|m| m.len()).unwrap_or(0);
                if media_file
                    .as_ref()
                    .map(|(_, best)| len >= *best)
                    .unwrap_or(true)
                {
                    media_file = Some((p, len));
                }
            }
        }

        let Some((downloaded_path, _)) = media_file else {
            return Err(PipelineStop::Error(
                "O download terminou, mas nenhum arquivo de mídia foi gerado.".into(),
            ));
        };

        Ok((downloaded_path, thumb_file))
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_conversion_stage(
        &self,
        app: &AppHandle,
        job: &DownloadJob,
        input_media: &Path,
        thumb_path: Option<&Path>,
        target_dir: &Path,
        settings: &AppSettings,
        hw: &HardwareInfo,
        bins: &ResolvedBinaries,
        force_video_transcode_for_local: bool,
        apply_ffmpeg_clip: bool,
        unified_single_bar: bool,
        cancel_token: &CancellationToken,
    ) -> Result<PathBuf, PipelineStop> {
        {
            let mut jobs = self.0.jobs.write().await;
            if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                if unified_single_bar {
                    j.stage = JobStage::Downloading;
                    if j.download_percent < 91.0 {
                        j.download_percent = 91.0;
                    }
                    j.speed_text = if settings.language.is_en() {
                        "Finalizing MP3...".into()
                    } else {
                        "Gravando MP3...".into()
                    };
                } else {
                    j.stage = JobStage::Converting;
                    j.download_percent = 100.0;
                    if j.convert_percent < 1.0 {
                        j.convert_percent = 1.0;
                    }
                    j.speed_text = if settings.language.is_en() {
                        "Starting engine...".into()
                    } else {
                        "Iniciando motor...".into()
                    };
                }
                j.eta_text.clear();
            }
        }
        self.emit_job_update(app, &job.id, false).await;

        // Evita spawnar `ffprobe.exe` desnecessário no fim de cada música do YouTube quando já sabemos a duração!
        let probe = if job.source_kind != "local"
            && job.mode == MediaMode::Audio
            && job.duration_secs.is_some()
        {
            ProbedMediaInfo {
                duration_secs: job.duration_secs,
                video_codec: None,
                audio_codec: None,
                has_video: false,
            }
        } else {
            probe_media_info(&bins.ffprobe, input_media).await
        };
        let expected_secs = if apply_ffmpeg_clip {
            match (job.clip_start_secs, job.clip_end_secs) {
                (Some(s), Some(e)) if e > s => Some(e - s),
                (Some(s), None) => probe.duration_secs.map(|d| (d - s).max(1.0)),
                (None, Some(e)) => Some(e),
                _ => probe.duration_secs.or(job.duration_secs),
            }
        } else {
            probe
                .duration_secs
                .or_else(|| match (job.clip_start_secs, job.clip_end_secs) {
                    (Some(s), Some(e)) if e > s => Some(e - s),
                    _ => job.duration_secs,
                })
        };

        let duration_us = expected_secs
            .map(|s| (s * 1_000_000.0) as u64)
            .filter(|&d| d > 0);

        let clean_title = build_output_stem(job);
        let target_ext = match job.mode {
            MediaMode::Audio => job.audio_format.unwrap_or(AudioFormat::Mp3_320).ext(),
            MediaMode::Video => job.video_container.unwrap_or(VideoContainer::Mp4).ext(),
        };

        let final_path = resolve_unique_output_path(target_dir, &clean_title, target_ext);

        let threads_str = if settings.cpu_threads == 0 {
            "0".to_string()
        } else {
            settings.cpu_threads.to_string()
        };

        let use_gpu = matches!(
            settings.hardware_accel,
            HardwareAccelMode::HybridAuto | HardwareAccelMode::GpuPriority
        );

        let clip_bounds = if apply_ffmpeg_clip {
            (job.clip_start_secs, job.clip_end_secs)
        } else {
            match (job.clip_start_secs, job.clip_end_secs) {
                (Some(s), Some(e)) if e > s => (None, Some(e - s)),
                _ => (None, None),
            }
        };

        match job.mode {
            MediaMode::Audio => {
                let af = job.audio_format.unwrap_or(AudioFormat::Mp3_320);
                let attach_thumb = settings.embed_metadata_and_thumb
                    && af.is_mp3()
                    && thumb_path.map(Path::is_file).unwrap_or(false);

                let res = self
                    .spawn_ffmpeg_with_progress(
                        app,
                        &job.id,
                        &bins.ffmpeg,
                        build_audio_ffmpeg_args(
                            input_media,
                            thumb_path.filter(|_| attach_thumb),
                            &final_path,
                            af,
                            &threads_str,
                            use_gpu && hw.has_hw_decode && probe.has_video,
                            settings.embed_metadata_and_thumb,
                            clip_bounds,
                            job,
                        ),
                        duration_us,
                        unified_single_bar,
                        cancel_token,
                    )
                    .await;

                if let Err(PipelineStop::Error(_)) = &res {
                    if attach_thumb || (use_gpu && probe.has_video) {
                        let _ = tokio::fs::remove_file(&final_path).await;
                        self.spawn_ffmpeg_with_progress(
                            app,
                            &job.id,
                            &bins.ffmpeg,
                            build_audio_ffmpeg_args(
                                input_media,
                                None,
                                &final_path,
                                af,
                                &threads_str,
                                false,
                                settings.embed_metadata_and_thumb,
                                clip_bounds,
                                job,
                            ),
                            duration_us,
                            unified_single_bar,
                            cancel_token,
                        )
                        .await?;
                        return Ok(final_path);
                    }
                }
                res?;
            }
            MediaMode::Video => {
                let container = job.video_container.unwrap_or(VideoContainer::Mp4);
                let needs_video_transcode = force_video_transcode_for_local
                    || (container == VideoContainer::Mp4
                        && settings.prefer_universal_h264_mp4
                        && probe.video_codec.as_deref() != Some("h264"));

                let gpu_encoder = if needs_video_transcode
                    && use_gpu
                    && hw.has_gpu_encoder
                    && container != VideoContainer::Webm
                {
                    Some(hw.preferred_h264_encoder.as_str())
                } else {
                    None
                };

                let primary_args = build_video_ffmpeg_args(
                    input_media,
                    &final_path,
                    container,
                    needs_video_transcode,
                    gpu_encoder,
                    hw.has_cuda,
                    hw.has_hw_decode,
                    &threads_str,
                    probe.audio_codec.as_deref(),
                    clip_bounds,
                );

                let res = self
                    .spawn_ffmpeg_with_progress(
                        app,
                        &job.id,
                        &bins.ffmpeg,
                        primary_args,
                        duration_us,
                        unified_single_bar,
                        cancel_token,
                    )
                    .await;

                if let Err(PipelineStop::Error(_)) = &res {
                    if gpu_encoder.is_some() {
                        let _ = tokio::fs::remove_file(&final_path).await;
                        let fallback_args = build_video_ffmpeg_args(
                            input_media,
                            &final_path,
                            container,
                            true,
                            None,
                            false,
                            false,
                            &threads_str,
                            probe.audio_codec.as_deref(),
                            clip_bounds,
                        );
                        self.spawn_ffmpeg_with_progress(
                            app,
                            &job.id,
                            &bins.ffmpeg,
                            fallback_args,
                            duration_us,
                            unified_single_bar,
                            cancel_token,
                        )
                        .await?;
                        return Ok(final_path);
                    }
                }
                res?;
            }
        }

        Ok(final_path)
    }

    async fn spawn_ffmpeg_with_progress(
        &self,
        app: &AppHandle,
        job_id: &str,
        ffmpeg_bin: &Path,
        args: Vec<String>,
        duration_us: Option<u64>,
        unified_single_bar: bool,
        cancel_token: &CancellationToken,
    ) -> Result<(), PipelineStop> {
        let mut cmd = silent_command(ffmpeg_bin);
        cmd.args(["-hide_banner", "-y", "-nostats", "-progress", "pipe:1"]);
        cmd.args(&args);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut child = cmd.spawn().map_err(|e| {
            PipelineStop::Error(format!(
                "Não foi possível executar o FFmpeg ({}): {e}",
                ffmpeg_bin.display()
            ))
        })?;

        let stdout = child.stdout.take().ok_or_else(|| {
            PipelineStop::Error("Falha ao abrir pipe de progresso do FFmpeg".into())
        })?;
        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| PipelineStop::Error("Falha ao abrir stderr do FFmpeg".into()))?;

        let stderr_handle = tokio::spawn(async move {
            let mut reader = BufReader::new(stderr).lines();
            let mut tail = String::new();
            while let Ok(Some(line)) = reader.next_line().await {
                let t = line.trim();
                if !t.is_empty() {
                    tail = t.to_string();
                }
            }
            tail
        });

        let mut lines = BufReader::new(stdout).lines();
        let mut current_pct = 2.0_f64;
        let mut current_speed = String::new();
        let mut last_emit = Instant::now() - Duration::from_millis(200);

        loop {
            tokio::select! {
                _ = cancel_token.cancelled() => {
                    let _ = child.kill().await;
                    return Err(PipelineStop::Cancelled);
                }
                line_res = lines.next_line() => {
                    match line_res {
                        Ok(Some(line)) => {
                            if let Some((k, v)) = line.trim().split_once('=') {
                                match k.trim() {
                                    "out_time_us" | "out_time_ms" => {
                                        if let (Some(dur), Ok(out_us)) = (duration_us, v.trim().parse::<i64>()) {
                                            if out_us > 0 && dur > 0 {
                                                let pct = ((out_us as f64 / dur as f64) * 100.0).clamp(1.0, 99.5);
                                                if pct > current_pct {
                                                    current_pct = pct;
                                                }
                                            }
                                        }
                                    }
                                    "speed" => {
                                        let s = v.trim();
                                        if !s.is_empty() && !s.eq_ignore_ascii_case("N/A") {
                                            current_speed = s.to_string();
                                        }
                                    }
                                    "progress" => {
                                        let is_end = v.trim() == "end";
                                        if is_end || last_emit.elapsed() >= Duration::from_millis(75) {
                                            last_emit = Instant::now();
                                            let shown_pct = if is_end { 99.8 } else { current_pct };
                                            {
                                                let mut jobs = self.0.jobs.write().await;
                                                if let Some(j) = jobs.iter_mut().find(|j| j.id == job_id) {
                                                    if unified_single_bar {
                                                        j.stage = JobStage::Downloading;
                                                        let mapped = 90.0 + shown_pct * 0.10;
                                                        if mapped > j.download_percent {
                                                            j.download_percent = mapped;
                                                        }
                                                        if !current_speed.is_empty() {
                                                            j.speed_text = format!("MP3 {}", current_speed);
                                                        }
                                                    } else {
                                                        j.stage = JobStage::Converting;
                                                        j.convert_percent = shown_pct;
                                                        if !current_speed.is_empty() {
                                                            j.speed_text = current_speed.clone();
                                                        }
                                                    }
                                                }
                                            }
                                            self.emit_job_update(app, job_id, false).await;
                                        }
                                    }
                                    _ => {}
                                }
                            }
                        }
                        Ok(None) => break,
                        Err(e) => {
                            let _ = child.kill().await;
                            return Err(PipelineStop::Error(format!("Erro no pipe do FFmpeg: {e}")));
                        }
                    }
                }
            }
        }

        let status = tokio::select! {
            _ = cancel_token.cancelled() => {
                let _ = child.kill().await;
                return Err(PipelineStop::Cancelled);
            }
            st = child.wait() => st.map_err(|e| PipelineStop::Error(format!("Erro ao finalizar FFmpeg: {e}")))?,
        };

        let last_err = stderr_handle.await.unwrap_or_default();
        if !status.success() {
            let msg = if last_err.is_empty() {
                format!("FFmpeg retornou código {:?}", status.code())
            } else {
                format!("Falha na conversão FFmpeg: {last_err}")
            };
            return Err(PipelineStop::Error(msg));
        }

        Ok(())
    }

    /// Move ou copia de forma sequencial (1 transferência pesada por vez entre discos distintos)
    /// atualizando a barra final (98.0% -> 100.0%) sem saturar o cache de SSDs SATA.
    async fn move_downloaded_media_with_progress(
        &self,
        app: &AppHandle,
        downloaded_media: &Path,
        target_dir: &Path,
        job: &DownloadJob,
        settings: &AppSettings,
        cancel_token: &CancellationToken,
    ) -> Result<PathBuf, PipelineStop> {
        let default_ext = match job.mode {
            MediaMode::Video => job.video_container.unwrap_or(VideoContainer::Mp4).ext(),
            MediaMode::Audio => job
                .audio_format
                .unwrap_or(AudioFormat::OriginalDirect)
                .ext(),
        };
        let actual_ext = downloaded_media
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or(default_ext);
        let stem = build_output_stem(job);
        let final_path = resolve_unique_output_path(target_dir, &stem, actual_ext);

        if tokio::fs::rename(downloaded_media, &final_path)
            .await
            .is_ok()
        {
            return Ok(final_path);
        }

        let _disk_guard = self.0.disk_io_sem.acquire().await.map_err(|_| {
            PipelineStop::Error("Falha ao adquirir trava de escrita em disco.".into())
        })?;

        if cancel_token.is_cancelled() {
            return Err(PipelineStop::Cancelled);
        }

        let total_size = tokio::fs::metadata(downloaded_media)
            .await
            .map(|m| m.len())
            .unwrap_or(0);

        let mut src = tokio::fs::File::open(downloaded_media).await.map_err(|e| {
            PipelineStop::Error(format!("Falha ao abrir mídia temporária: {e}"))
        })?;
        let mut dst = tokio::fs::File::create(&final_path).await.map_err(|e| {
            PipelineStop::Error(format!("Falha ao criar arquivo na pasta final: {e}"))
        })?;

        let mut buf = vec![0u8; 4 * 1024 * 1024];
        let mut copied: u64 = 0;
        let started = Instant::now();
        let mut last_emit = Instant::now() - Duration::from_millis(200);
        let saving_label = if settings.language.is_en() {
            "Saving to disk"
        } else {
            "Salvando no disco"
        };

        loop {
            if cancel_token.is_cancelled() {
                drop(dst);
                let _ = tokio::fs::remove_file(&final_path).await;
                return Err(PipelineStop::Cancelled);
            }
            let n = src.read(&mut buf).await.map_err(|e| {
                PipelineStop::Error(format!("Erro ao ler staging temporário: {e}"))
            })?;
            if n == 0 {
                break;
            }
            dst.write_all(&buf[..n]).await.map_err(|e| {
                PipelineStop::Error(format!("Erro ao gravar na pasta final: {e}"))
            })?;
            copied += n as u64;

            if last_emit.elapsed() >= Duration::from_millis(120) {
                last_emit = Instant::now();
                let frac = if total_size > 0 {
                    (copied as f64 / total_size as f64).clamp(0.0, 1.0)
                } else {
                    0.5
                };
                let mapped_pct = 98.0 + frac * 1.9;
                let elapsed = started.elapsed().as_secs_f64().max(0.05);
                let bps = copied as f64 / elapsed;
                {
                    let mut jobs = self.0.jobs.write().await;
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                        if mapped_pct > j.download_percent {
                            j.download_percent = mapped_pct;
                        }
                        if total_size > 0 {
                            j.total_bytes = Some(total_size);
                            j.downloaded_bytes = copied;
                        }
                        j.speed_text = format!("{saving_label} · {}", format_speed(bps));
                        j.eta_text.clear();
                    }
                }
                self.emit_job_update(app, &job.id, false).await;
            }
        }

        let _ = dst.flush().await;
        drop(src);
        let _ = tokio::fs::remove_file(downloaded_media).await;
        Ok(final_path)
    }
}

enum PipelineStop {
    Cancelled,
    Error(String),
}

#[derive(Default)]
struct ProbedMediaInfo {
    duration_secs: Option<f64>,
    video_codec: Option<String>,
    audio_codec: Option<String>,
    has_video: bool,
}

async fn probe_media_info(ffprobe: &Path, input: &Path) -> ProbedMediaInfo {
    let output = silent_command(ffprobe)
        .args([
            "-v",
            "quiet",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(input)
        .output()
        .await;

    let Ok(out) = output else {
        return ProbedMediaInfo::default();
    };
    if !out.status.success() {
        return ProbedMediaInfo::default();
    }

    let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout) else {
        return ProbedMediaInfo::default();
    };

    let duration_secs = val
        .get("format")
        .and_then(|f| f.get("duration"))
        .and_then(|d| d.as_str())
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|d| d.is_finite() && *d > 0.0);

    let mut video_codec = None;
    let mut audio_codec = None;
    let mut has_video = false;

    if let Some(streams) = val.get("streams").and_then(|s| s.as_array()) {
        for st in streams {
            let codec_type = st.get("codec_type").and_then(|c| c.as_str()).unwrap_or("");
            let codec_name = st
                .get("codec_name")
                .and_then(|c| c.as_str())
                .map(str::to_string);
            if codec_type == "video" && video_codec.is_none() {
                has_video = true;
                video_codec = codec_name;
            } else if codec_type == "audio" && audio_codec.is_none() {
                audio_codec = codec_name;
            }
        }
    }

    ProbedMediaInfo {
        duration_secs,
        video_codec,
        audio_codec,
        has_video,
    }
}

fn push_clip_input_args(args: &mut Vec<String>, clip: (Option<f64>, Option<f64>)) {
    if let Some(s) = clip.0 {
        if s > 0.0 {
            args.extend(["-ss".into(), format!("{s:.3}")]);
        }
    }
    if let Some(e) = clip.1 {
        if e > 0.0 {
            args.extend(["-to".into(), format!("{e:.3}")]);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn build_audio_ffmpeg_args(
    input_media: &Path,
    thumb_path: Option<&Path>,
    output_path: &Path,
    format: AudioFormat,
    threads: &str,
    use_hwaccel_decode: bool,
    embed_meta: bool,
    clip_bounds: (Option<f64>, Option<f64>),
    job: &DownloadJob,
) -> Vec<String> {
    let mut args = Vec::with_capacity(32);
    if use_hwaccel_decode {
        args.extend(["-hwaccel".into(), "auto".into()]);
    }
    args.extend(["-threads".into(), threads.into()]);
    push_clip_input_args(&mut args, clip_bounds);
    args.extend(["-i".into(), input_media.to_string_lossy().into_owned()]);

    if let Some(tp) = thumb_path {
        args.extend([
            "-i".into(),
            tp.to_string_lossy().into_owned(),
            "-map".into(),
            "0:a:0".into(),
            "-map".into(),
            "1:v:0".into(),
            "-c:v".into(),
            "mjpeg".into(),
            "-disposition:v:0".into(),
            "attached_pic".into(),
        ]);
    } else {
        args.push("-vn".into());
    }

    args.extend(["-threads".into(), threads.into()]);

    match format {
        AudioFormat::Mp3_320 => args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-b:a".into(),
            "320k".into(),
            "-id3v2_version".into(),
            "3".into(),
        ]),
        AudioFormat::Mp3_256 => args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-b:a".into(),
            "256k".into(),
            "-id3v2_version".into(),
            "3".into(),
        ]),
        AudioFormat::Mp3_192 => args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-b:a".into(),
            "192k".into(),
            "-id3v2_version".into(),
            "3".into(),
        ]),
        AudioFormat::Mp3_128 => args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-b:a".into(),
            "128k".into(),
            "-id3v2_version".into(),
            "3".into(),
        ]),
        AudioFormat::Mp3_96 => args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-b:a".into(),
            "96k".into(),
            "-id3v2_version".into(),
            "3".into(),
        ]),
        AudioFormat::Mp3V0 => args.extend([
            "-c:a".into(),
            "libmp3lame".into(),
            "-q:a".into(),
            "0".into(),
            "-id3v2_version".into(),
            "3".into(),
        ]),
        AudioFormat::Flac => args.extend([
            "-c:a".into(),
            "flac".into(),
            "-compression_level".into(),
            "5".into(),
        ]),
        AudioFormat::M4a256 | AudioFormat::OriginalDirect => args.extend([
            "-c:a".into(),
            "aac".into(),
            "-b:a".into(),
            "256k".into(),
            "-movflags".into(),
            "+faststart".into(),
        ]),
    }

    if embed_meta {
        args.extend(["-metadata".into(), format!("title={}", job.title)]);
        if let Some(artist) = &job.uploader {
            args.extend(["-metadata".into(), format!("artist={artist}")]);
        }
        if let Some(album) = &job.playlist_title {
            args.extend(["-metadata".into(), format!("album={album}")]);
        }
    }

    args.push(output_path.to_string_lossy().into_owned());
    args
}

#[allow(clippy::too_many_arguments)]
fn build_video_ffmpeg_args(
    input_media: &Path,
    output_path: &Path,
    container: VideoContainer,
    transcode_video: bool,
    gpu_encoder: Option<&str>,
    has_cuda: bool,
    has_hw_decode: bool,
    threads: &str,
    audio_codec: Option<&str>,
    clip_bounds: (Option<f64>, Option<f64>),
) -> Vec<String> {
    let mut args = Vec::with_capacity(30);

    if transcode_video && gpu_encoder.is_some() {
        if gpu_encoder == Some("h264_nvenc") && has_cuda {
            args.extend(["-hwaccel".into(), "cuda".into()]);
        } else if has_hw_decode {
            args.extend(["-hwaccel".into(), "d3d11va".into()]);
        }
    }

    args.extend(["-threads".into(), threads.into()]);
    push_clip_input_args(&mut args, clip_bounds);
    args.extend(["-i".into(), input_media.to_string_lossy().into_owned()]);

    let push_h264_encoder_args = |dst: &mut Vec<String>, enc: Option<&str>| match enc {
        Some("h264_nvenc") => dst.extend([
            "-c:v".into(),
            "h264_nvenc".into(),
            "-preset".into(),
            "p4".into(),
            "-cq".into(),
            "20".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]),
        Some("h264_amf") => dst.extend([
            "-c:v".into(),
            "h264_amf".into(),
            "-quality".into(),
            "balanced".into(),
            "-rc".into(),
            "cqp".into(),
            "-qp_i".into(),
            "20".into(),
            "-qp_p".into(),
            "20".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]),
        Some("h264_qsv") => dst.extend([
            "-c:v".into(),
            "h264_qsv".into(),
            "-preset".into(),
            "veryfast".into(),
            "-global_quality".into(),
            "21".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
        ]),
        _ => dst.extend([
            "-c:v".into(),
            "libx264".into(),
            "-preset".into(),
            "veryfast".into(),
            "-crf".into(),
            "20".into(),
            "-pix_fmt".into(),
            "yuv420p".into(),
            "-threads".into(),
            threads.into(),
        ]),
    };

    match container {
        VideoContainer::Mp4 => {
            if transcode_video {
                push_h264_encoder_args(&mut args, gpu_encoder);
            } else {
                args.extend(["-c:v".into(), "copy".into()]);
            }

            if matches!(audio_codec, Some("aac" | "mp3")) && !transcode_video {
                args.extend(["-c:a".into(), "copy".into()]);
            } else {
                args.extend([
                    "-c:a".into(),
                    "aac".into(),
                    "-b:a".into(),
                    "192k".into(),
                    "-threads".into(),
                    threads.into(),
                ]);
            }

            args.extend(["-movflags".into(), "+faststart".into()]);
        }
        VideoContainer::Mkv => {
            if transcode_video {
                push_h264_encoder_args(&mut args, gpu_encoder);
                args.extend(["-c:a".into(), "aac".into(), "-b:a".into(), "192k".into()]);
            } else {
                args.extend(["-c".into(), "copy".into()]);
            }
        }
        VideoContainer::Webm => {
            if matches!(audio_codec, Some("opus" | "vorbis")) && !transcode_video {
                args.extend(["-c".into(), "copy".into()]);
            } else {
                args.extend([
                    "-c:v".into(),
                    "libvpx-vp9".into(),
                    "-crf".into(),
                    "30".into(),
                    "-b:v".into(),
                    "0".into(),
                    "-row-mt".into(),
                    "1".into(),
                    "-threads".into(),
                    threads.into(),
                    "-c:a".into(),
                    "libopus".into(),
                    "-b:a".into(),
                    "160k".into(),
                ]);
            }
        }
    }

    args.push(output_path.to_string_lossy().into_owned());
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_ytdlp_progress_line_extracts_exact_percentage_speed_and_eta() {
        let line = "OXIDE_DL|  45.2%|10485760|20971520|NA|5242880.0|2";
        let parsed = parse_ytdlp_progress_line(line).expect("should parse");
        assert_eq!(parsed.downloaded_bytes, 10_485_760);
        assert_eq!(parsed.total_bytes, Some(20_971_520));
        assert!((parsed.percent.expect("pct") - 50.0).abs() < 0.01);
        assert_eq!(parsed.speed_text, "5.0 MB/s");
        assert_eq!(parsed.eta_text, "00:02");
    }

    #[test]
    fn parse_ytdlp_progress_line_uses_fragment_percent_when_total_is_estimated() {
        let line = "OXIDE_DL|  24.5%|150000000|NA|180000000|10485760.0|12";
        let parsed = parse_ytdlp_progress_line(line).expect("should parse segmented estimate");
        assert!((parsed.percent.expect("pct") - 24.5).abs() < 0.01);
        assert_eq!(parsed.total_bytes, Some(180_000_000));
    }

    #[test]
    fn parse_ffmpeg_section_stderr_tracks_clip_percentage() {
        let line = "frame=  298 fps= 53 q=-1.0 size=     512KiB time=00:00:05.00 bitrate= 833.3kbits/s speed=1.25x elapsed=0:00:04.00";
        let parsed = parse_ffmpeg_section_stderr(line, 10.0).expect("should parse section stderr");
        assert!((parsed.percent.expect("pct") - 50.0).abs() < 0.1);
        assert_eq!(parsed.downloaded_bytes, 512 * 1024);
        assert_eq!(parsed.speed_text, "1.25x");
    }
}
