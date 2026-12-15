import React, { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CheckCircle2,
  ClipboardPaste,
  ExternalLink,
  FileText,
  FolderOpen,
  FolderSearch,
  Globe,
  Loader2,
  LogIn,
  LogOut,
  Puzzle,
  RefreshCw,
  ShieldAlert,
  X,
} from "lucide-react";
import { t } from "../i18n";
import {
  AppLanguage,
  AppSettings,
  BrowserSyncResult,
  DetectedBrowser,
} from "../types";

interface BrowserAuthModalProps {
  settings: AppSettings;
  onClose: () => void;
  onSettingsUpdated: (next: AppSettings) => void;
  onSaveSettings: (next: AppSettings) => Promise<void>;
  onOpenBuiltinLogin: () => Promise<void>;
  onLogout: () => Promise<void>;
}

function extensionsUrlForBrowser(browserId?: string): string {
  switch (browserId) {
    case "brave":
      return "brave://extensions";
    case "edge":
      return "edge://extensions";
    case "opera":
      return "opera://extensions";
    case "vivaldi":
      return "vivaldi://extensions";
    default:
      return "chrome://extensions";
  }
}

export const BrowserAuthModal: React.FC<BrowserAuthModalProps> = ({
  settings,
  onClose,
  onSettingsUpdated,
  onSaveSettings,
  onOpenBuiltinLogin,
  onLogout,
}) => {
  const lang: AppLanguage = settings.language ?? "ptBr";
  const s = t(lang);

  const [browsers, setBrowsers] = useState<DetectedBrowser[]>([]);
  const [loadingBrowsers, setLoadingBrowsers] = useState(true);
  const [syncingId, setSyncingId] = useState<string | null>(null);
  const [highlightBridge, setHighlightBridge] = useState(false);
  const [feedback, setFeedback] = useState<{
    ok: boolean;
    warning: boolean;
    text: string;
  } | null>(null);

  useEffect(() => {
    let active = true;
    invoke<DetectedBrowser[]>("list_system_browsers")
      .then((list) => {
        if (active) setBrowsers(list);
      })
      .catch(() => {
        if (active) {
          setBrowsers([
            {
              id: "brave",
              name: "Brave",
              isDefault: true,
              installed: true,
              supportsDirectSync: false,
            },
            {
              id: "chrome",
              name: "Google Chrome",
              isDefault: false,
              installed: true,
              supportsDirectSync: false,
            },
            {
              id: "edge",
              name: "Microsoft Edge",
              isDefault: false,
              installed: true,
              supportsDirectSync: false,
            },
            {
              id: "firefox",
              name: "Mozilla Firefox",
              isDefault: false,
              installed: false,
              supportsDirectSync: true,
            },
          ]);
        }
      })
      .finally(() => {
        if (active) setLoadingBrowsers(false);
      });

    const handleKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handleKey);
    return () => {
      active = false;
      window.removeEventListener("keydown", handleKey);
    };
  }, [onClose]);

  const defaultBrowser = browsers.find((b) => b.isDefault) ?? browsers[0];
  const extPageUrl = extensionsUrlForBrowser(defaultBrowser?.id);

  const handleOpenExtensionFolder = async () => {
    try {
      const folderPath = await invoke<string>("open_extension_setup_folder");
      try {
        await navigator.clipboard.writeText(extPageUrl);
      } catch {
        // fallback silencioso caso clipboard esteja bloqueado
      }
      setFeedback({
        ok: true,
        warning: false,
        text: s.authExtFolderOpened(extPageUrl, folderPath),
      });
    } catch (err) {
      setFeedback({ ok: false, warning: false, text: String(err) });
    }
  };

  const handleScanDownloads = async () => {
    setSyncingId("downloads");
    setFeedback(null);
    try {
      const res = await invoke<BrowserSyncResult>("scan_downloads_cookies");
      onSettingsUpdated(res.settings);
      setFeedback({
        ok: res.connected,
        warning: !res.connected,
        text: res.message,
      });
    } catch (err) {
      setFeedback({ ok: false, warning: false, text: String(err) });
    } finally {
      setSyncingId(null);
    }
  };

  const handleSyncBrowser = async (browserId: string) => {
    setSyncingId(browserId);
    setFeedback(null);
    try {
      const res = await invoke<BrowserSyncResult>("sync_browser_cookies", {
        browserId,
      });
      onSettingsUpdated(res.settings);
      if (!res.connected && (res.dpapiAppBound || res.lockedByRunningBrowser)) {
        setHighlightBridge(true);
      }
      setFeedback({
        ok: res.connected,
        warning: !res.connected && (Boolean(res.dpapiAppBound) || res.lockedByRunningBrowser),
        text: res.message,
      });
    } catch (err) {
      setFeedback({
        ok: false,
        warning: false,
        text: String(err),
      });
    } finally {
      setSyncingId(null);
    }
  };

  const handlePasteCookies = async () => {
    setSyncingId("clipboard");
    setFeedback(null);
    try {
      const clip = await navigator.clipboard.readText();
      const res = await invoke<BrowserSyncResult>("import_cookies_clipboard", {
        rawText: clip || "",
      });
      onSettingsUpdated(res.settings);
      setFeedback({
        ok: res.connected,
        warning: false,
        text: res.message,
      });
    } catch (err) {
      setFeedback({
        ok: false,
        warning: false,
        text: String(err),
      });
    } finally {
      setSyncingId(null);
    }
  };

  const handlePickCookieFile = async () => {
    const selected = await open({
      directory: false,
      multiple: false,
      title: "cookies.txt",
      filters: [{ name: "Netscape Cookies", extensions: ["txt"] }],
    });
    if (typeof selected === "string" && selected.trim()) {
      await onSaveSettings({
        ...settings,
        youtubeAuthMode: "cookieFile",
        customCookiesFile: selected,
        youtubeAccountConnected: true,
      });
      setFeedback({
        ok: true,
        warning: false,
        text:
          lang === "en"
            ? "Connected using selected cookies.txt file!"
            : "Conta conectada pelo arquivo cookies.txt selecionado!",
      });
    }
  };

  return (
    <div className="drawer-backdrop" onClick={onClose}>
      <div
        className="browser-auth-modal"
        onClick={(e) => e.stopPropagation()}
        role="dialog"
        aria-label={s.authModalTitle}
      >
        <div className="drawer-header">
          <div>
            <h2 className="panel-title">{s.authModalTitle}</h2>
            <p className="panel-subtitle">{s.authModalSubtitle}</p>
          </div>
          <button type="button" className="icon-btn" onClick={onClose}>
            <X size={16} strokeWidth={1.5} />
          </button>
        </div>

        <div className="auth-modal-body">
          {settings.youtubeAccountConnected && (
            <div className="auth-connected-card">
              <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
                <CheckCircle2 size={18} strokeWidth={1.6} color="var(--signal-done)" />
                <span>{s.authConnectedBanner}</span>
              </div>
              <button
                type="button"
                className="btn-inline"
                onClick={async () => {
                  await onLogout();
                  setFeedback(null);
                }}
              >
                <LogOut size={13} strokeWidth={1.5} />
                {s.authDisconnectBtn}
              </button>
            </div>
          )}

          {/* Card Principal que funciona com Brave/Chrome/Edge ABERTO e ignora erro DPAPI */}
          <div className={`bridge-sync-card ${highlightBridge ? "attention" : ""}`}>
            <div className="bridge-head">
              <Puzzle size={17} strokeWidth={1.6} color="var(--signal-cyan)" />
              <div className="bridge-title">{s.authBridgeTitle}</div>
            </div>
            <p className="bridge-desc">{s.authBridgeDesc}</p>
            <div className="bridge-steps">
              <span>{s.authBridgeStep1}</span>
              <span>{s.authBridgeStep2}</span>
            </div>
            <div className="bridge-actions-row">
              <button
                type="button"
                className="btn-bridge-primary"
                onClick={handleOpenExtensionFolder}
              >
                <FolderOpen size={14} strokeWidth={1.6} />
                {s.authOpenExtFolderBtn}
              </button>

              <button
                type="button"
                className="btn-inline"
                onClick={() => invoke("open_cookie_extension_store")}
              >
                <ExternalLink size={12} strokeWidth={1.5} />
                {s.authWebStoreBtn}
              </button>

              <button
                type="button"
                className="btn-inline rescue"
                disabled={syncingId !== null}
                onClick={handleScanDownloads}
              >
                <FolderSearch size={13} strokeWidth={1.5} />
                {s.authScanDownloadsBtn}
              </button>
            </div>
          </div>

          {feedback && (
            <div
              className={`auth-feedback-box ${
                feedback.ok ? "success" : feedback.warning ? "warning" : "error"
              }`}
            >
              <div style={{ display: "flex", gap: 9, alignItems: "flex-start" }}>
                {feedback.ok ? (
                  <CheckCircle2
                    size={16}
                    strokeWidth={1.6}
                    style={{ flexShrink: 0, marginTop: 1 }}
                  />
                ) : (
                  <ShieldAlert
                    size={16}
                    strokeWidth={1.6}
                    style={{ flexShrink: 0, marginTop: 1 }}
                  />
                )}
                <span>{feedback.text}</span>
              </div>
            </div>
          )}

          <div className="field-block">
            <div className="field-label-row">
              <span className="field-label">{s.authBrowsersSection}</span>
              <button
                type="button"
                className="btn-link-subtle"
                onClick={() => invoke("open_external_youtube")}
              >
                <ExternalLink size={12} strokeWidth={1.5} />
                {s.authOpenYoutubeBrowserBtn}
              </button>
            </div>

            {loadingBrowsers ? (
              <div className="browser-loading-row">
                <Loader2 size={16} className="spin" />
              </div>
            ) : (
              <div className="browser-grid">
                {browsers.map((b) => {
                  const busy = syncingId === b.id;
                  return (
                    <button
                      key={b.id}
                      type="button"
                      className={`browser-card ${b.isDefault ? "default-browser" : ""}`}
                      disabled={syncingId !== null}
                      onClick={() => handleSyncBrowser(b.id)}
                    >
                      <div className="browser-card-left">
                        <Globe
                          size={17}
                          strokeWidth={1.5}
                          color={
                            b.isDefault ? "var(--accent-oxide)" : "var(--text-secondary)"
                          }
                        />
                        <div className="browser-card-copy">
                          <div className="browser-card-name">
                            <span>{b.name}</span>
                            {b.isDefault && (
                              <span className="browser-pill-default">
                                {s.authDefaultBadge}
                              </span>
                            )}
                            {b.supportsDirectSync && (
                              <span className="browser-pill-direct">
                                {s.authDirectBadge}
                              </span>
                            )}
                            {!b.isDefault && b.installed && !b.supportsDirectSync && (
                              <span className="browser-pill-installed">
                                {s.authInstalledBadge}
                              </span>
                            )}
                          </div>
                        </div>
                      </div>

                      <span className="browser-sync-cta">
                        {busy ? (
                          <>
                            <Loader2 size={13} className="spin" />
                            {s.authSyncing}
                          </>
                        ) : (
                          <>
                            <RefreshCw size={13} strokeWidth={1.5} />
                            {s.authSyncNow}
                          </>
                        )}
                      </span>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          <div className="field-block">
            <span className="field-label">{s.authQuickAlternatives}</span>
            <div className="auth-alt-grid">
              <button
                type="button"
                className="auth-alt-card"
                onClick={async () => {
                  await onOpenBuiltinLogin();
                  onClose();
                }}
              >
                <LogIn size={16} strokeWidth={1.5} color="var(--accent-oxide)" />
                <div>
                  <div className="setting-name">{s.authBuiltinPopupBtn}</div>
                  <div className="setting-desc">{s.authBuiltinPopupDesc}</div>
                </div>
              </button>

              <button
                type="button"
                className="auth-alt-card"
                onClick={handlePasteCookies}
              >
                <ClipboardPaste size={16} strokeWidth={1.5} color="var(--signal-cyan)" />
                <div>
                  <div className="setting-name">{s.authPasteClipboardBtn}</div>
                  <div className="setting-desc">{s.authPasteClipboardDesc}</div>
                </div>
              </button>

              <button
                type="button"
                className="auth-alt-card"
                onClick={handlePickCookieFile}
              >
                <FileText size={16} strokeWidth={1.5} color="var(--text-secondary)" />
                <div>
                  <div className="setting-name">{s.authPickCookieFileBtn}</div>
                  <div className="setting-desc">{s.authPickCookieFileDesc}</div>
                </div>
              </button>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
};
