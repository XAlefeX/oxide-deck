use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum AppError {
    #[error("erro de E/S: {0}")]
    Io(#[from] std::io::Error),
    #[error("erro de serialização: {0}")]
    Json(#[from] serde_json::Error),
    #[error("ferramenta não encontrada: {0}")]
    MissingTool(String),
    #[error("link inválido ou não suportado: {0}")]
    InvalidUrl(String),
    #[error("falha ao inspecionar mídia: {0}")]
    InspectFailed(String),
    #[error("{0}")]
    Operation(String),
}

impl Serialize for AppError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::ser::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MediaMode {
    Video,
    Audio,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VideoQuality {
    Best,
    Q2160p,
    Q1440p,
    Q1080p,
    Q720p,
    Q480p,
    Q360p,
}

impl VideoQuality {
    pub const fn max_height(self) -> Option<u32> {
        match self {
            Self::Best => None,
            Self::Q2160p => Some(2160),
            Self::Q1440p => Some(1440),
            Self::Q1080p => Some(1080),
            Self::Q720p => Some(720),
            Self::Q480p => Some(480),
            Self::Q360p => Some(360),
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Best => "Máxima (Até 8K/4K)",
            Self::Q2160p => "4K Ultra HD (2160p)",
            Self::Q1440p => "2K QHD (1440p)",
            Self::Q1080p => "Full HD (1080p)",
            Self::Q720p => "HD (720p)",
            Self::Q480p => "SD (480p)",
            Self::Q360p => "Compacto (360p)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VideoContainer {
    Mp4,
    Mkv,
    Webm,
}

impl VideoContainer {
    pub const fn ext(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Mkv => "mkv",
            Self::Webm => "webm",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Mp4 => "MP4",
            Self::Mkv => "MKV",
            Self::Webm => "WebM",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AudioFormat {
    Mp3_320,
    Mp3_256,
    Mp3_192,
    Mp3_128,
    Mp3V0,
    Mp3_96,
    OriginalDirect,
    Flac,
    M4a256,
}

impl AudioFormat {
    pub const fn ext(self) -> &'static str {
        match self {
            Self::Mp3_320
            | Self::Mp3_256
            | Self::Mp3_192
            | Self::Mp3_128
            | Self::Mp3V0
            | Self::Mp3_96 => "mp3",
            Self::OriginalDirect => "m4a",
            Self::Flac => "flac",
            Self::M4a256 => "m4a",
        }
    }

    pub const fn is_mp3(self) -> bool {
        matches!(
            self,
            Self::Mp3_320
                | Self::Mp3_256
                | Self::Mp3_192
                | Self::Mp3_128
                | Self::Mp3V0
                | Self::Mp3_96
        )
    }

    pub const fn is_direct_without_conversion(self) -> bool {
        matches!(self, Self::OriginalDirect)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Mp3_320 => "MP3 · 320 kbps",
            Self::Mp3_256 => "MP3 · 256 kbps",
            Self::Mp3_192 => "MP3 · 192 kbps",
            Self::Mp3_128 => "MP3 · 128 kbps",
            Self::Mp3V0 => "MP3 · V0 VBR",
            Self::Mp3_96 => "MP3 · 96 kbps",
            Self::OriginalDirect => "M4A Direto · Zero Conversão",
            Self::Flac => "FLAC · Lossless",
            Self::M4a256 => "M4A · 256 kbps",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HardwareAccelMode {
    HybridAuto,
    GpuPriority,
    CpuMultiCore,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum YouTubeAuthMode {
    #[default]
    None,
    AppLogin,
    BrowserCookies,
    CookieFile,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum WallpaperTheme {
    #[default]
    OxideAurora,
    CyberPrism,
    MidnightPulse,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum AppLanguage {
    #[default]
    PtBr,
    En,
}

impl AppLanguage {
    pub const fn is_en(self) -> bool {
        matches!(self, Self::En)
    }
}

const fn default_true() -> bool {
    true
}

fn default_browser_name() -> String {
    "default".to_string()
}

fn default_h264_encoder() -> String {
    "libx264".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AppSettings {
    pub download_dir: String,
    pub max_concurrent_downloads: usize,
    pub concurrent_fragments: usize,
    pub hardware_accel: HardwareAccelMode,
    pub cpu_threads: usize,
    pub create_playlist_subfolders: bool,
    pub embed_metadata_and_thumb: bool,
    pub prefer_universal_h264_mp4: bool,
    pub speed_limit_kbps: Option<u32>,
    pub custom_ytdlp_path: Option<String>,
    pub custom_ffmpeg_path: Option<String>,
    #[serde(default)]
    pub youtube_auth_mode: YouTubeAuthMode,
    #[serde(default = "default_browser_name")]
    pub browser_cookies_source: String,
    #[serde(default)]
    pub custom_cookies_file: Option<String>,
    #[serde(default)]
    pub youtube_account_connected: bool,
    #[serde(default = "default_true")]
    pub auto_recover_deleted: bool,
    #[serde(default)]
    pub wallpaper_theme: WallpaperTheme,
    #[serde(default = "default_true")]
    pub animate_wallpaper: bool,
    #[serde(default)]
    pub language: AppLanguage,
}

impl Default for AppSettings {
    fn default() -> Self {
        let base_dir = dirs::download_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| std::path::PathBuf::from("C:\\Downloads"))
            .join("Oxide Deck");

        Self {
            download_dir: base_dir.to_string_lossy().into_owned(),
            max_concurrent_downloads: 4,
            concurrent_fragments: 8,
            hardware_accel: HardwareAccelMode::HybridAuto,
            cpu_threads: 0,
            create_playlist_subfolders: true,
            embed_metadata_and_thumb: true,
            prefer_universal_h264_mp4: false,
            speed_limit_kbps: None,
            custom_ytdlp_path: None,
            custom_ffmpeg_path: None,
            youtube_auth_mode: YouTubeAuthMode::None,
            browser_cookies_source: "default".to_string(),
            custom_cookies_file: None,
            youtube_account_connected: false,
            auto_recover_deleted: true,
            wallpaper_theme: WallpaperTheme::OxideAurora,
            animate_wallpaper: true,
            language: AppLanguage::PtBr,
        }
    }
}

impl AppSettings {
    pub fn normalized(mut self) -> Self {
        self.max_concurrent_downloads = self.max_concurrent_downloads.clamp(1, 10);
        self.concurrent_fragments = self.concurrent_fragments.clamp(1, 16);
        self.cpu_threads = self.cpu_threads.min(64);
        if let Some(0) = self.speed_limit_kbps {
            self.speed_limit_kbps = None;
        }
        if self
            .custom_ytdlp_path
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            self.custom_ytdlp_path = None;
        }
        if self
            .custom_ffmpeg_path
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            self.custom_ffmpeg_path = None;
        }
        if self
            .custom_cookies_file
            .as_deref()
            .map(str::trim)
            .unwrap_or("")
            .is_empty()
        {
            self.custom_cookies_file = None;
        }
        let valid_browsers = [
            "default", "edge", "chrome", "firefox", "brave", "opera", "vivaldi",
        ];
        let b = self.browser_cookies_source.trim().to_ascii_lowercase();
        self.browser_cookies_source = if valid_browsers.contains(&b.as_str()) {
            b
        } else {
            "default".to_string()
        };
        self
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedBrowser {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub installed: bool,
    #[serde(default)]
    pub supports_direct_sync: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowserSyncResult {
    pub connected: bool,
    pub browser_id: String,
    pub browser_name: String,
    pub locked_by_running_browser: bool,
    #[serde(default)]
    pub dpapi_app_bound: bool,
    pub message: String,
    pub settings: AppSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareInfo {
    pub cpu_cores: usize,
    #[serde(default)]
    pub cpu_name: Option<String>,
    pub gpu_name: Option<String>,
    #[serde(default)]
    pub gpu_vendor: Option<String>,
    #[serde(default = "default_h264_encoder")]
    pub preferred_h264_encoder: String,
    #[serde(default)]
    pub has_gpu_encoder: bool,
    #[serde(default)]
    pub has_hw_decode: bool,
    pub has_nvidia_nvenc: bool,
    pub has_cuda: bool,
    pub ytdlp_version: Option<String>,
    pub ffmpeg_available: bool,
    pub ytdlp_path: String,
    pub ffmpeg_path: String,
    pub ffprobe_path: String,
    pub node_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistEntry {
    pub index: usize,
    pub id: String,
    pub title: String,
    pub url: String,
    pub duration_secs: Option<f64>,
    pub uploader: Option<String>,
    pub thumbnail: Option<String>,
    #[serde(default)]
    pub is_unavailable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InspectedMedia {
    pub is_playlist: bool,
    pub has_video_and_playlist: bool,
    pub single_video_url: Option<String>,
    pub playlist_url: Option<String>,
    #[serde(default)]
    pub url_timestamp_secs: Option<f64>,
    pub id: String,
    pub title: String,
    pub uploader: Option<String>,
    pub thumbnail: Option<String>,
    pub duration_secs: Option<f64>,
    pub item_count: usize,
    #[serde(default)]
    pub unavailable_count: usize,
    pub available_heights: Vec<u32>,
    pub items: Vec<PlaylistEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JobStage {
    Queued,
    Downloading,
    Recovering,
    Converting,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadJob {
    pub id: String,
    pub source_kind: String, // "youtube" | "local"
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub thumbnail: Option<String>,
    pub playlist_title: Option<String>,
    pub playlist_index: Option<usize>,
    pub duration_secs: Option<f64>,
    #[serde(default)]
    pub clip_start_secs: Option<f64>,
    #[serde(default)]
    pub clip_end_secs: Option<f64>,
    pub mode: MediaMode,
    pub quality_label: String,
    pub video_quality: Option<VideoQuality>,
    pub video_container: Option<VideoContainer>,
    pub audio_format: Option<AudioFormat>,
    pub stage: JobStage,
    pub download_percent: f64,
    pub convert_percent: f64,
    pub speed_text: String,
    pub eta_text: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub engine_badge: String,
    #[serde(default)]
    pub recovery_source: Option<String>,
    pub output_path: Option<String>,
    pub error_message: Option<String>,
    pub created_at_ms: i64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueItemInput {
    pub url: String,
    pub title: String,
    pub uploader: Option<String>,
    pub thumbnail: Option<String>,
    pub duration_secs: Option<f64>,
    pub playlist_index: Option<usize>,
    #[serde(default)]
    pub clip_start_secs: Option<f64>,
    #[serde(default)]
    pub clip_end_secs: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueBatchRequest {
    pub items: Vec<EnqueueItemInput>,
    pub playlist_title: Option<String>,
    pub mode: MediaMode,
    pub video_quality: Option<VideoQuality>,
    pub video_container: Option<VideoContainer>,
    pub audio_format: Option<AudioFormat>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnqueueLocalRequest {
    pub file_paths: Vec<String>,
    pub mode: MediaMode,
    pub video_container: Option<VideoContainer>,
    pub audio_format: Option<AudioFormat>,
    #[serde(default)]
    pub clip_start_secs: Option<f64>,
    #[serde(default)]
    pub clip_end_secs: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InitialAppState {
    pub settings: AppSettings,
    pub hardware: HardwareInfo,
    pub jobs: Vec<DownloadJob>,
}

fn fmt_sec_compact(secs: f64) -> String {
    let total = secs.max(0.0).round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{h:02}h{m:02}m{s:02}s")
    } else {
        format!("{m:02}m{s:02}s")
    }
}

pub fn format_clip_filename_suffix(start: Option<f64>, end: Option<f64>) -> Option<String> {
    match (start, end) {
        (Some(s), Some(e)) if e > s && (s > 0.0 || e > 0.0) => {
            Some(format!("[{}-{}]", fmt_sec_compact(s), fmt_sec_compact(e)))
        }
        (Some(s), None) if s > 0.0 => Some(format!("[{}-fim]", fmt_sec_compact(s))),
        _ => None,
    }
}

pub fn sanitize_filename(raw: &str) -> String {
    let cleaned: String = raw
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => ' ',
            c if c.is_control() => ' ',
            other => other,
        })
        .collect();

    let collapsed = cleaned
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim_matches(|c: char| c == '.' || c == ' ')
        .to_string();

    let base = if collapsed.is_empty() {
        "Midia_Oxide".to_string()
    } else {
        collapsed.chars().take(120).collect::<String>()
    };

    let upper = base.to_ascii_uppercase();
    let reserved = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7",
        "COM8", "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if reserved.contains(&upper.as_str()) {
        format!("_{base}")
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_filename_strips_windows_illegal_chars_and_reserved_names() {
        assert_eq!(
            sanitize_filename("   Rick Astley: Never Gonna / Give | You? *Up*... "),
            "Rick Astley Never Gonna Give You Up"
        );
        assert_eq!(sanitize_filename("CON"), "_CON");
        assert_eq!(sanitize_filename("..."), "Midia_Oxide");
    }

    #[test]
    fn format_clip_suffix_generates_clean_tags() {
        assert_eq!(
            format_clip_filename_suffix(Some(1535.0), Some(1600.0)).as_deref(),
            Some("[25m35s-26m40s]")
        );
        assert_eq!(format_clip_filename_suffix(None, None), None);
    }

    #[test]
    fn settings_normalization_clamps_bounds() {
        let s = AppSettings {
            max_concurrent_downloads: 99,
            concurrent_fragments: 0,
            cpu_threads: 512,
            speed_limit_kbps: Some(0),
            browser_cookies_source: "UNKNOWN".into(),
            ..AppSettings::default()
        }
        .normalized();

        assert_eq!(s.max_concurrent_downloads, 10);
        assert_eq!(s.concurrent_fragments, 1);
        assert_eq!(s.cpu_threads, 64);
        assert_eq!(s.speed_limit_kbps, None);
        assert_eq!(s.browser_cookies_source, "default");
    }
}
