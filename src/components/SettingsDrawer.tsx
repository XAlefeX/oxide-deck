import React, { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArchiveRestore,
  CheckCircle2,
  Cpu,
  FolderOpen,
  Gauge,
  Globe,
  HardDrive,
  Languages,
  LogOut,
  Minus,
  Music2,
  Palette,
  Plus,
  RefreshCw,
  Sliders,
  UserCheck,
  X,
} from "lucide-react";
import { t } from "../i18n";
import {
  AppLanguage,
  AppSettings,
  HardwareAccelMode,
  HardwareInfo,
  WallpaperTheme,
  YouTubeAuthMode,
} from "../types";

interface SettingsDrawerProps {
  settings: AppSettings;
  hardware: HardwareInfo;
  onClose: () => void;
  onSave: (updated: AppSettings) => Promise<void>;
  onRefreshHardware: () => Promise<void>;
  onOpenBrowserAuthModal: () => void;
  onLogoutYoutube: () => Promise<void>;
}

export const SettingsDrawer: React.FC<SettingsDrawerProps> = ({
  settings,
  hardware,
  onClose,
  onSave,
  onRefreshHardware,
  onOpenBrowserAuthModal,
  onLogoutYoutube,
}) => {
  const [draft, setDraft] = useState<AppSettings>({
    ...settings,
    language: settings.language ?? "ptBr",
  });
  const [saving, setSaving] = useState(false);
  const [probing, setProbing] = useState(false);

  const s = t(draft.language);

  useEffect(() => {
    setDraft((prev) => ({
      ...prev,
      youtubeAccountConnected: settings.youtubeAccountConnected,
      youtubeAuthMode: settings.youtubeAuthMode,
      browserCookiesSource: settings.browserCookiesSource,
      language: settings.language ?? prev.language,
    }));
  }, [
    settings.youtubeAccountConnected,
    settings.youtubeAuthMode,
    settings.browserCookiesSource,
    settings.language,
  ]);

  useEffect(() => {
    const handleEsc = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handleEsc);
    return () => window.removeEventListener("keydown", handleEsc);
  }, [onClose]);

  const pickDirectory = async () => {
    const selected = await open({
      directory: true,
      multiple: false,
      defaultPath: draft.downloadDir,
      title: s.storageFolderLabel,
    });
    if (typeof selected === "string" && selected.trim()) {
      setDraft((prev) => ({ ...prev, downloadDir: selected }));
    }
  };

  const pickCookieFile = async () => {
    const selected = await open({
      directory: false,
      multiple: false,
      title: "cookies.txt",
      filters: [{ name: "Netscape Cookies", extensions: ["txt"] }],
    });
    if (typeof selected === "string" && selected.trim()) {
      setDraft((prev) => ({
        ...prev,
        youtubeAuthMode: "cookieFile",
        customCookiesFile: selected,
      }));
    }
  };

  const handleSave = async () => {
    setSaving(true);
    try {
      await onSave(draft);
      onClose();
    } finally {
      setSaving(false);
    }
  };

  const handleProbe = async () => {
    setProbing(true);
    try {
      await onRefreshHardware();
    } finally {
      setProbing(false);
    }
  };

  const setAccel = (mode: HardwareAccelMode) => {
    setDraft((prev) => ({ ...prev, hardwareAccel: mode }));
  };

  const setTheme = (wallpaperTheme: WallpaperTheme) => {
    setDraft((prev) => ({ ...prev, wallpaperTheme }));
  };

  const setLanguage = (language: AppLanguage) => {
    setDraft((prev) => ({ ...prev, language }));
  };

  const encoderLabel = (() => {
    const enc = hardware.preferredH264Encoder;
    if (enc === "h264_nvenc") return "NVIDIA NVENC";
    if (enc === "h264_amf") return "AMD AMF";
    if (enc === "h264_qsv") return "Intel QuickSync";
    return "Multi-Core SIMD";
  })();

  return (
    <div className="drawer-backdrop" onClick={onClose}>
      <aside
        className="settings-drawer"
        onClick={(e) => e.stopPropagation()}
        aria-label={s.settingsTitle}
      >
        <div className="drawer-header">
          <div>
            <h2 className="panel-title">{s.settingsTitle}</h2>
            <p className="panel-subtitle">{s.settingsSubtitle}</p>
          </div>
          <button type="button" className="icon-btn" onClick={onClose}>
            <X size={16} strokeWidth={1.5} />
          </button>
        </div>

        <div className="drawer-body">
          {/* Grupo 0: Idioma / Language */}
          <section className="settings-group">
            <h3 className="settings-group-title">
              <Languages size={15} strokeWidth={1.5} />
              {s.langGroupTitle}
            </h3>

            <div className="setting-row">
              <div className="setting-copy">
                <span className="setting-name">{s.langName}</span>
                <span className="setting-desc">{s.langDesc}</span>
              </div>

              <div className="container-row" style={{ minWidth: 210 }}>
                <button
                  type="button"
                  className={`container-chip ${draft.language === "ptBr" ? "selected" : ""}`}
                  onClick={() => setLanguage("ptBr")}
                >
                  Português (BR)
                </button>
                <button
                  type="button"
                  className={`container-chip ${draft.language === "en" ? "selected" : ""}`}
                  onClick={() => setLanguage("en")}
                >
                  English
                </button>
              </div>
            </div>
          </section>

          {/* Grupo 1: Conta YouTube & Navegadores */}
          <section className="settings-group">
            <h3 className="settings-group-title">
              <UserCheck size={15} strokeWidth={1.5} />
              {s.ytGroupTitle}
            </h3>

            <div className="hybrid-switch-bar">
              <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <CheckCircle2
                  size={16}
                  strokeWidth={1.5}
                  color={
                    draft.youtubeAccountConnected
                      ? "var(--signal-done)"
                      : "var(--text-muted)"
                  }
                />
                <div>
                  <div style={{ color: "var(--text-primary)", fontWeight: 600 }}>
                    {draft.youtubeAccountConnected
                      ? s.ytConnectedTitle
                      : s.ytDisconnectedTitle}
                  </div>
                  <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                    {draft.youtubeAccountConnected
                      ? s.ytConnectedDesc
                      : s.ytDisconnectedDesc}
                  </div>
                </div>
              </div>

              <div style={{ display: "flex", gap: 6, flexShrink: 0 }}>
                <button
                  type="button"
                  className="btn-inline rescue"
                  onClick={() => {
                    onClose();
                    onOpenBrowserAuthModal();
                  }}
                >
                  <Globe size={13} strokeWidth={1.5} />
                  {s.ytOpenBrowserModalBtn}
                </button>
                {draft.youtubeAccountConnected && (
                  <button
                    type="button"
                    className="btn-inline"
                    onClick={onLogoutYoutube}
                  >
                    <LogOut size={13} strokeWidth={1.5} />
                    {s.ytSignOutBtn}
                  </button>
                )}
              </div>
            </div>

            <div className="setting-row">
              <div className="setting-copy">
                <span className="setting-name">{s.ytMethodName}</span>
                <span className="setting-desc">{s.ytMethodDesc}</span>
              </div>
              <select
                className="select-input"
                value={draft.youtubeAuthMode}
                onChange={(e) =>
                  setDraft((p) => ({
                    ...p,
                    youtubeAuthMode: e.target.value as YouTubeAuthMode,
                  }))
                }
              >
                <option value="none">{s.ytOptNone}</option>
                <option value="appLogin">{s.ytOptSynced}</option>
                <option value="browserCookies">{s.ytOptLiveBrowser}</option>
                <option value="cookieFile">{s.ytOptFile}</option>
              </select>
            </div>

            {draft.youtubeAuthMode === "browserCookies" && (
              <div className="setting-row">
                <span className="setting-name">{s.ytBrowserSourceName}</span>
                <select
                  className="select-input"
                  value={draft.browserCookiesSource}
                  onChange={(e) =>
                    setDraft((p) => ({ ...p, browserCookiesSource: e.target.value }))
                  }
                >
                  <option value="default">{s.ytBrowserDefaultOpt}</option>
                  <option value="brave">Brave</option>
                  <option value="chrome">Google Chrome</option>
                  <option value="firefox">Mozilla Firefox</option>
                  <option value="edge">Microsoft Edge</option>
                  <option value="opera">Opera</option>
                  <option value="vivaldi">Vivaldi</option>
                </select>
              </div>
            )}

            {draft.youtubeAuthMode === "cookieFile" && (
              <div className="path-picker-row">
                <div className="path-box">
                  {draft.customCookiesFile || s.ytSelectTxtPlaceholder}
                </div>
                <button type="button" className="btn-ghost" onClick={pickCookieFile}>
                  {s.ytPickTxtBtn}
                </button>
              </div>
            )}
          </section>

          {/* Grupo 2: Wayback Machine & Reuploads */}
          <section className="settings-group">
            <h3 className="settings-group-title">
              <ArchiveRestore size={15} strokeWidth={1.5} />
              {s.waybackGroupTitle}
            </h3>

            <div className="setting-row">
              <div className="setting-copy">
                <span className="setting-name">{s.waybackToggleName}</span>
                <span className="setting-desc">{s.waybackToggleDesc}</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draft.autoRecoverDeleted}
                className={`toggle-switch ${draft.autoRecoverDeleted ? "on" : ""}`}
                onClick={() =>
                  setDraft((p) => ({
                    ...p,
                    autoRecoverDeleted: !p.autoRecoverDeleted,
                  }))
                }
              >
                <span className="toggle-knob" />
              </button>
            </div>
          </section>

          {/* Grupo 3: Wallpaper Animado */}
          <section className="settings-group">
            <h3 className="settings-group-title">
              <Palette size={15} strokeWidth={1.5} />
              {s.wallpaperGroupTitle}
            </h3>

            <div className="setting-row">
              <div className="setting-copy">
                <span className="setting-name">{s.wallpaperToggleName}</span>
                <span className="setting-desc">{s.wallpaperToggleDesc}</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draft.animateWallpaper}
                className={`toggle-switch ${draft.animateWallpaper ? "on" : ""}`}
                onClick={() =>
                  setDraft((p) => ({
                    ...p,
                    animateWallpaper: !p.animateWallpaper,
                  }))
                }
              >
                <span className="toggle-knob" />
              </button>
            </div>

            <div className="container-row">
              <button
                type="button"
                className={`container-chip ${
                  draft.wallpaperTheme === "oxideAurora" ? "selected" : ""
                }`}
                onClick={() => setTheme("oxideAurora")}
              >
                Oxide Aurora
              </button>
              <button
                type="button"
                className={`container-chip ${
                  draft.wallpaperTheme === "cyberPrism" ? "selected" : ""
                }`}
                onClick={() => setTheme("cyberPrism")}
              >
                Cyber Prism
              </button>
              <button
                type="button"
                className={`container-chip ${
                  draft.wallpaperTheme === "midnightPulse" ? "selected" : ""
                }`}
                onClick={() => setTheme("midnightPulse")}
              >
                Midnight Pulse
              </button>
            </div>
          </section>

          {/* Grupo 4: Armazenamento */}
          <section className="settings-group">
            <h3 className="settings-group-title">
              <HardDrive size={15} strokeWidth={1.5} />
              {s.storageGroupTitle}
            </h3>

            <div className="field-block">
              <span className="field-label">{s.storageFolderLabel}</span>
              <div className="path-picker-row">
                <div className="path-box" title={draft.downloadDir}>
                  {draft.downloadDir}
                </div>
                <button type="button" className="btn-ghost" onClick={pickDirectory}>
                  <FolderOpen size={14} strokeWidth={1.5} />
                  {s.changeFolderBtn}
                </button>
              </div>
            </div>

            <div className="setting-row">
              <div className="setting-copy">
                <span className="setting-name">{s.subfoldersName}</span>
                <span className="setting-desc">{s.subfoldersDesc}</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draft.createPlaylistSubfolders}
                className={`toggle-switch ${draft.createPlaylistSubfolders ? "on" : ""}`}
                onClick={() =>
                  setDraft((p) => ({
                    ...p,
                    createPlaylistSubfolders: !p.createPlaylistSubfolders,
                  }))
                }
              >
                <span className="toggle-knob" />
              </button>
            </div>
          </section>

          {/* Grupo 5: Fila Paralela */}
          <section className="settings-group">
            <h3 className="settings-group-title">
              <Gauge size={15} strokeWidth={1.5} />
              {s.concurrencyGroupTitle}
            </h3>

            <div className="setting-row">
              <div className="setting-copy">
                <span className="setting-name">{s.maxConcName}</span>
                <span className="setting-desc">{s.maxConcDesc}</span>
              </div>
              <div className="stepper-control">
                <button
                  type="button"
                  className="stepper-btn"
                  disabled={draft.maxConcurrentDownloads <= 1}
                  onClick={() =>
                    setDraft((p) => ({
                      ...p,
                      maxConcurrentDownloads: Math.max(1, p.maxConcurrentDownloads - 1),
                    }))
                  }
                >
                  <Minus size={14} strokeWidth={1.5} />
                </button>
                <span className="stepper-val">{draft.maxConcurrentDownloads}</span>
                <button
                  type="button"
                  className="stepper-btn"
                  disabled={draft.maxConcurrentDownloads >= 10}
                  onClick={() =>
                    setDraft((p) => ({
                      ...p,
                      maxConcurrentDownloads: Math.min(10, p.maxConcurrentDownloads + 1),
                    }))
                  }
                >
                  <Plus size={14} strokeWidth={1.5} />
                </button>
              </div>
            </div>

            <div className="setting-row">
              <div className="setting-copy">
                <span className="setting-name">{s.fragmentsName}</span>
                <span className="setting-desc">{s.fragmentsDesc}</span>
              </div>
              <div className="stepper-control">
                <button
                  type="button"
                  className="stepper-btn"
                  disabled={draft.concurrentFragments <= 1}
                  onClick={() =>
                    setDraft((p) => ({
                      ...p,
                      concurrentFragments: Math.max(1, p.concurrentFragments - 1),
                    }))
                  }
                >
                  <Minus size={14} strokeWidth={1.5} />
                </button>
                <span className="stepper-val">{draft.concurrentFragments}</span>
                <button
                  type="button"
                  className="stepper-btn"
                  disabled={draft.concurrentFragments >= 16}
                  onClick={() =>
                    setDraft((p) => ({
                      ...p,
                      concurrentFragments: Math.min(16, p.concurrentFragments + 1),
                    }))
                  }
                >
                  <Plus size={14} strokeWidth={1.5} />
                </button>
              </div>
            </div>
          </section>

          {/* Grupo 6: Adaptação Universal CPU + GPU */}
          <section className="settings-group">
            <div className="setting-row">
              <h3 className="settings-group-title">
                <Cpu size={15} strokeWidth={1.5} />
                {s.hwGroupTitle}
              </h3>
              <button
                type="button"
                className="btn-inline"
                onClick={handleProbe}
                disabled={probing}
              >
                <RefreshCw size={12} strokeWidth={1.5} className={probing ? "spin" : ""} />
                {s.hwDetectBtn}
              </button>
            </div>

            <div className="hybrid-switch-bar">
              <div>
                <div style={{ color: "var(--text-primary)", fontWeight: 600 }}>
                  {hardware.gpuName || s.hwNoGpu} · {hardware.cpuCores} {s.hwThreadsWord}
                </div>
                <div style={{ fontSize: 11, color: "var(--text-secondary)" }}>
                  {s.hwEncoderActive}: {encoderLabel}
                  {hardware.cpuName ? ` · ${hardware.cpuName}` : ""} · yt-dlp{" "}
                  {hardware.ytdlpVersion || "OK"}
                </div>
              </div>
            </div>

            <div className="accel-cards">
              <button
                type="button"
                className={`accel-option ${
                  draft.hardwareAccel === "hybridAuto" ? "selected" : ""
                }`}
                onClick={() => setAccel("hybridAuto")}
              >
                <span className="setting-name">{s.hwHybridTitle}</span>
                <span className="setting-desc">{s.hwHybridDesc}</span>
              </button>

              <button
                type="button"
                className={`accel-option ${
                  draft.hardwareAccel === "cpuMultiCore" ? "selected" : ""
                }`}
                onClick={() => setAccel("cpuMultiCore")}
              >
                <span className="setting-name">{s.hwCpuOnlyTitle}</span>
                <span className="setting-desc">{s.hwCpuOnlyDesc}</span>
              </button>
            </div>

            <div className="setting-row">
              <div className="setting-copy">
                <span className="setting-name">
                  <Music2 size={13} strokeWidth={1.5} style={{ marginRight: 6 }} />
                  {s.embedId3Name}
                </span>
                <span className="setting-desc">{s.embedId3Desc}</span>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={draft.embedMetadataAndThumb}
                className={`toggle-switch ${draft.embedMetadataAndThumb ? "on" : ""}`}
                onClick={() =>
                  setDraft((p) => ({
                    ...p,
                    embedMetadataAndThumb: !p.embedMetadataAndThumb,
                  }))
                }
              >
                <span className="toggle-knob" />
              </button>
            </div>
          </section>
        </div>

        <div className="drawer-footer">
          <button type="button" className="btn-ghost" onClick={onClose}>
            {s.cancelBtn}
          </button>
          <button
            type="button"
            className="btn-primary"
            onClick={handleSave}
            disabled={saving}
          >
            <Sliders size={15} strokeWidth={1.5} />
            {saving ? s.savingBtn : s.saveSettingsBtn}
          </button>
        </div>
      </aside>
    </div>
  );
};
