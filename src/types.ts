export type MediaMode = "video" | "audio";

export type VideoQuality =
  | "best"
  | "q2160p"
  | "q1440p"
  | "q1080p"
  | "q720p"
  | "q480p"
  | "q360p";

export type VideoContainer = "mp4" | "mkv" | "webm";

export type AudioFormat =
  | "mp3_320"
  | "mp3_256"
  | "mp3V0"
  | "mp3_192"
  | "mp3_128"
  | "mp3_96"
  | "originalDirect"
  | "flac"
  | "m4a256";

export type HardwareAccelMode = "hybridAuto" | "gpuPriority" | "cpuMultiCore";

export type YouTubeAuthMode = "none" | "appLogin" | "browserCookies" | "cookieFile";

export type WallpaperTheme = "oxideAurora" | "cyberPrism" | "midnightPulse";

export type AppLanguage = "ptBr" | "en";

export interface AppSettings {
  downloadDir: string;
  maxConcurrentDownloads: number;
  concurrentFragments: number;
  hardwareAccel: HardwareAccelMode;
  cpuThreads: number;
  createPlaylistSubfolders: boolean;
  embedMetadataAndThumb: boolean;
  preferUniversalH264Mp4: boolean;
  speedLimitKbps: number | null;
  customYtdlpPath: string | null;
  customFfmpegPath: string | null;
  youtubeAuthMode: YouTubeAuthMode;
  browserCookiesSource: string;
  customCookiesFile: string | null;
  youtubeAccountConnected: boolean;
  autoRecoverDeleted: boolean;
  wallpaperTheme: WallpaperTheme;
  animateWallpaper: boolean;
  language: AppLanguage;
}

export interface DetectedBrowser {
  id: string;
  name: string;
  isDefault: boolean;
  installed: boolean;
  supportsDirectSync?: boolean;
}

export interface BrowserSyncResult {
  connected: boolean;
  browserId: string;
  browserName: string;
  lockedByRunningBrowser: boolean;
  dpapiAppBound?: boolean;
  message: string;
  settings: AppSettings;
}

export interface HardwareInfo {
  cpuCores: number;
  cpuName?: string | null;
  gpuName: string | null;
  gpuVendor?: string | null;
  preferredH264Encoder?: string;
  hasGpuEncoder?: boolean;
  hasHwDecode?: boolean;
  hasNvidiaNvenc: boolean;
  hasCuda: boolean;
  ytdlpVersion: string | null;
  ffmpegAvailable: boolean;
  ytdlpPath: string;
  ffmpegPath: string;
  ffprobePath: string;
  nodePath: string | null;
}

export interface PlaylistEntry {
  index: number;
  id: string;
  title: string;
  url: string;
  durationSecs: number | null;
  uploader: string | null;
  thumbnail: string | null;
  isUnavailable?: boolean;
}

export interface InspectedMedia {
  isPlaylist: boolean;
  hasVideoAndPlaylist: boolean;
  singleVideoUrl: string | null;
  playlistUrl: string | null;
  urlTimestampSecs?: number | null;
  id: string;
  title: string;
  uploader: string | null;
  thumbnail: string | null;
  durationSecs: number | null;
  itemCount: number;
  unavailableCount?: number;
  availableHeights: number[];
  items: PlaylistEntry[];
}

export type JobStage =
  | "queued"
  | "downloading"
  | "recovering"
  | "converting"
  | "completed"
  | "failed"
  | "cancelled";

export interface DownloadJob {
  id: string;
  sourceKind: string;
  url: string;
  title: string;
  uploader: string | null;
  thumbnail: string | null;
  playlistTitle: string | null;
  playlistIndex: number | null;
  durationSecs: number | null;
  clipStartSecs?: number | null;
  clipEndSecs?: number | null;
  mode: MediaMode;
  qualityLabel: string;
  videoQuality: VideoQuality | null;
  videoContainer: VideoContainer | null;
  audioFormat: AudioFormat | null;
  stage: JobStage;
  downloadPercent: number;
  convertPercent: number;
  speedText: string;
  etaText: string;
  downloadedBytes: number;
  totalBytes: number | null;
  engineBadge: string;
  recoverySource?: string | null;
  outputPath: string | null;
  errorMessage: string | null;
  createdAtMs: number;
}

export interface InitialAppState {
  settings: AppSettings;
  hardware: HardwareInfo;
  jobs: DownloadJob[];
}

export interface VideoQualityOption {
  value: VideoQuality;
  title: string;
  tag: string;
  height: number | null;
}

export interface AudioFormatOption {
  value: AudioFormat;
  title: string;
  detail: string;
  span2?: boolean;
}

export function getVideoQualityOptions(lang: AppLanguage): VideoQualityOption[] {
  const en = lang === "en";
  return [
    {
      value: "best",
      title: en ? "Highest Available" : "Máxima disponível",
      tag: "8K / 4K HDR",
      height: null,
    },
    { value: "q2160p", title: "4K Ultra HD", tag: "2160p", height: 2160 },
    { value: "q1440p", title: "2K Quad HD", tag: "1440p", height: 1440 },
    { value: "q1080p", title: "Full HD", tag: "1080p", height: 1080 },
    {
      value: "q720p",
      title: en ? "High Definition" : "Alta definição",
      tag: "720p",
      height: 720,
    },
    {
      value: "q480p",
      title: en ? "Standard SD" : "Padrão SD",
      tag: "480p",
      height: 480,
    },
    {
      value: "q360p",
      title: en ? "Compact" : "Compacto",
      tag: "360p",
      height: 360,
    },
  ];
}

export function getAudioFormatOptions(lang: AppLanguage): AudioFormatOption[] {
  const en = lang === "en";
  return [
    {
      value: "mp3_320",
      title: "MP3 320 kbps",
      detail: en ? "Direct pipeline · Max quality" : "Pipeline direto · Máxima qualidade",
    },
    {
      value: "originalDirect",
      title: en ? "Direct Native M4A" : "M4A Nativo Direto",
      detail: en ? "Zero conversion · Raw YouTube" : "Zero conversão · Bruto do YouTube",
    },
    {
      value: "mp3_256",
      title: "MP3 256 kbps",
      detail: en ? "High fidelity" : "Alta fidelidade",
    },
    {
      value: "mp3V0",
      title: "MP3 V0 VBR",
      detail: en ? "~245 kbps dynamic" : "~245 kbps dinâmico",
    },
    {
      value: "mp3_192",
      title: "MP3 192 kbps",
      detail: en ? "Balanced" : "Equilibrado",
    },
    {
      value: "mp3_128",
      title: "MP3 128 kbps",
      detail: en ? "Compact universal" : "Leve universal",
    },
    {
      value: "flac",
      title: "FLAC Lossless",
      detail: en ? "Lossless studio audio" : "Áudio sem perdas",
    },
    {
      value: "m4a256",
      title: "M4A 256 kbps",
      detail: en ? "Mastered AAC" : "AAC masterizado",
    },
  ];
}

export function formatBytes(bytes: number | null | undefined): string {
  if (!bytes || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB"];
  let val = bytes;
  let idx = 0;
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024;
    idx += 1;
  }
  return `${val.toFixed(idx >= 2 ? 1 : 0)} ${units[idx]}`;
}

export function formatDuration(secs: number | null | undefined): string {
  if (secs === null || secs === undefined || !Number.isFinite(secs) || secs < 0) {
    return "--:--";
  }
  const total = Math.round(secs);
  const hrs = Math.floor(total / 3600);
  const mins = Math.floor((total % 3600) / 60);
  const rem = total % 60;
  if (hrs > 0) {
    return `${hrs}:${String(mins).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
  }
  return `${String(mins).padStart(2, "0")}:${String(rem).padStart(2, "0")}`;
}

export function parseTimestampToSecs(input: string): number | null {
  const clean = input.trim();
  if (!clean) return null;
  const parts = clean.split(":").map((p) => p.trim());
  if (parts.some((p) => p === "" || Number.isNaN(Number(p)))) return null;

  if (parts.length === 1) {
    const s = Number(parts[0]);
    return s >= 0 ? s : null;
  }
  if (parts.length === 2) {
    const m = Number(parts[0]);
    const s = Number(parts[1]);
    if (m < 0 || s < 0 || s >= 60) return null;
    return m * 60 + s;
  }
  if (parts.length === 3) {
    const h = Number(parts[0]);
    const m = Number(parts[1]);
    const s = Number(parts[2]);
    if (h < 0 || m < 0 || m >= 60 || s < 0 || s >= 60) return null;
    return h * 3600 + m * 60 + s;
  }
  return null;
}
