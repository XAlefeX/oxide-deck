import React, { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArchiveRestore,
  CheckSquare,
  ClipboardPaste,
  Download,
  FileVideo,
  FolderOpen,
  Globe,
  ListVideo,
  Loader2,
  Music,
  Radar,
  Scissors,
  Search,
  Settings,
  Square,
  Trash2,
  UserCheck,
  Video,
  Wand2,
} from "lucide-react";
import { AmbientCanvas } from "./components/AmbientCanvas";
import { BrowserAuthModal } from "./components/BrowserAuthModal";
import { JobCard } from "./components/JobCard";
import { SettingsDrawer } from "./components/SettingsDrawer";
import { t } from "./i18n";
import {
  AppLanguage,
  AppSettings,
  AudioFormat,
  DownloadJob,
  HardwareInfo,
  InitialAppState,
  InspectedMedia,
  JobStage,
  MediaMode,
  VideoContainer,
  VideoQuality,
  formatDuration,
  getAudioFormatOptions,
  getVideoQualityOptions,
  parseTimestampToSecs,
} from "./types";

type QueueFilter = "all" | "active" | "completed" | "failed";

function stagePriority(stage: JobStage): number {
  switch (stage) {
    case "downloading":
    case "recovering":
    case "converting":
      return 0; // SEMPRE NO TOPO (1º lugar)!
    case "queued":
      return 1;
    case "failed":
      return 2;
    case "completed":
    case "cancelled":
    default:
      return 3;
  }
}

export default function App() {
  const [settings, setSettings] = useState<AppSettings | null>(null);
  const [hardware, setHardware] = useState<HardwareInfo | null>(null);
  const [jobs, setJobs] = useState<DownloadJob[]>([]);
  const [drawerOpen, setDrawerOpen] = useState(false);
  const [browserAuthOpen, setBrowserAuthOpen] = useState(false);

  const [urlInput, setUrlInput] = useState("");
  const [inspecting, setInspecting] = useState(false);
  const [inspectError, setInspectError] = useState<string | null>(null);
  const [inspected, setInspected] = useState<InspectedMedia | null>(null);

  const [selectedIds, setSelectedIds] = useState<Set<number>>(new Set());
  const [playlistSearch, setPlaylistSearch] = useState("");

  const [trimEnabled, setTrimEnabled] = useState(false);
  const [trimStartInput, setTrimStartInput] = useState("00:00");
  const [trimEndInput, setTrimEndInput] = useState("01:00");
  const trimEnabledRef = useRef(false);
  const userEditedTrimRef = useRef(false);

  const [mode, setMode] = useState<MediaMode>("audio");
  const [videoQuality, setVideoQuality] = useState<VideoQuality>("q1080p");
  const [videoContainer, setVideoContainer] = useState<VideoContainer>("mp4");
  const [audioFormat, setAudioFormat] = useState<AudioFormat>("mp3_320");

  const [queueFilter, setQueueFilter] = useState<QueueFilter>("all");
  const [queueSearch, setQueueSearch] = useState("");
  const [visibleLimit, setVisibleLimit] = useState(80);
  const [enqueueing, setEnqueueing] = useState(false);

  const inspectReqCounter = useRef(0);

  const lang: AppLanguage = settings?.language ?? "ptBr";
  const s = t(lang);
  const videoOptions = useMemo(() => getVideoQualityOptions(lang), [lang]);
  const audioOptions = useMemo(() => getAudioFormatOptions(lang), [lang]);

  useEffect(() => {
    invoke<InitialAppState>("get_initial_state")
      .then((init) => {
        setSettings(init.settings);
        setHardware(init.hardware);
        setJobs(init.jobs);
      })
      .catch((err) => {
        setInspectError(String(err));
      });

    const unlistenJobPromise = listen<DownloadJob>("oxide://job-updated", (ev) => {
      const updated = ev.payload;
      setJobs((prev) => {
        const idx = prev.findIndex((j) => j.id === updated.id);
        if (idx === -1) return [updated, ...prev];
        const next = [...prev];
        next[idx] = updated;
        return next;
      });
    });

    const unlistenSnapPromise = listen<DownloadJob[]>("oxide://queue-snapshot", (ev) => {
      setJobs(ev.payload);
    });

    const unlistenAuthPromise = listen<AppSettings>("oxide://auth-updated", (ev) => {
      setSettings(ev.payload);
    });

    const handleKeyDown = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        setDrawerOpen((o) => !o);
      }
    };
    window.addEventListener("keydown", handleKeyDown);

    return () => {
      unlistenJobPromise.then((u) => u());
      unlistenSnapPromise.then((u) => u());
      unlistenAuthPromise.then((u) => u());
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, []);

  const handleSaveSettings = async (updated: AppSettings) => {
    const res = await invoke<InitialAppState>("update_settings", {
      newSettings: updated,
    });
    setSettings(res.settings);
    setHardware(res.hardware);
  };

  const handleSwitchLanguage = async (nextLang: AppLanguage) => {
    if (!settings || settings.language === nextLang) return;
    const optimistic = { ...settings, language: nextLang };
    setSettings(optimistic);
    try {
      await handleSaveSettings(optimistic);
    } catch (err) {
      setInspectError(String(err));
    }
  };

  const syncTrimBoundsIfUntouched = (media: InspectedMedia) => {
    if (media.isPlaylist) return;
    if (trimEnabledRef.current || userEditedTrimRef.current) return;
    const dur =
      media.durationSecs && media.durationSecs > 0 ? Math.floor(media.durationSecs) : 180;
    const urlT =
      media.urlTimestampSecs && media.urlTimestampSecs > 0 && media.urlTimestampSecs < dur
        ? Math.floor(media.urlTimestampSecs)
        : 0;
    setTrimStartInput(formatDuration(urlT));
    setTrimEndInput(formatDuration(dur));
  };

  const handleToggleTrim = () => {
    setTrimEnabled((prev) => {
      const next = !prev;
      trimEnabledRef.current = next;
      if (!next) {
        userEditedTrimRef.current = false;
      }
      return next;
    });
  };

  const runInspect = async (targetUrl: string, preferPlaylist?: boolean) => {
    const trimmed = targetUrl.trim();
    if (!trimmed) return;

    const reqId = ++inspectReqCounter.current;
    setInspecting(true);
    setInspectError(null);

    try {
      const media = await invoke<InspectedMedia>("inspect_youtube_url", {
        url: trimmed,
        preferPlaylist: preferPlaylist ?? null,
      });
      if (reqId !== inspectReqCounter.current) return;
      setInspected(media);
      setPlaylistSearch("");
      setSelectedIds(new Set(media.items.map((i) => i.index)));
      syncTrimBoundsIfUntouched(media);
    } catch (err) {
      if (reqId !== inspectReqCounter.current) return;
      setInspectError(String(err));
      setInspected(null);
    } finally {
      if (reqId === inspectReqCounter.current) {
        setInspecting(false);
      }
    }
  };

  const handlePasteFromClipboard = async () => {
    try {
      const text = await navigator.clipboard.readText();
      if (text && text.trim()) {
        const clean = text.trim();
        setUrlInput(clean);
        if (clean.includes("youtube.com") || clean.includes("youtu.be")) {
          await runInspect(clean);
        }
      }
    } catch {
      setInspectError(s.clipboardError);
    }
  };

  const handleInputPaste = (e: React.ClipboardEvent<HTMLInputElement>) => {
    const pasted = e.clipboardData.getData("text")?.trim();
    if (pasted && (pasted.includes("youtube.com") || pasted.includes("youtu.be"))) {
      setTimeout(() => {
        runInspect(pasted);
      }, 60);
    }
  };

  const parsedTrim = useMemo(() => {
    if (!trimEnabled || inspected?.isPlaylist) {
      return {
        valid: true,
        start: null as number | null,
        end: null as number | null,
        duration: null as number | null,
      };
    }
    const st = parseTimestampToSecs(trimStartInput);
    const en = parseTimestampToSecs(trimEndInput);
    if (st === null || en === null || en <= st) {
      return { valid: false, start: st, end: en, duration: null };
    }
    const maxDur =
      inspected?.durationSecs && inspected.durationSecs > 0
        ? inspected.durationSecs
        : null;
    if (maxDur !== null && st >= maxDur) {
      return { valid: false, start: st, end: en, duration: null };
    }
    const clampedEnd = maxDur !== null && en > maxDur ? maxDur : en;
    if (clampedEnd <= st) {
      return { valid: false, start: st, end: clampedEnd, duration: null };
    }
    return { valid: true, start: st, end: clampedEnd, duration: clampedEnd - st };
  }, [trimEnabled, trimStartInput, trimEndInput, inspected]);

  const handleEnqueueYoutube = async () => {
    setInspectError(null);

    let mediaToUse = inspected;
    if (!mediaToUse) {
      if (!urlInput.trim()) return;
      setInspecting(true);
      try {
        mediaToUse = await invoke<InspectedMedia>("inspect_youtube_url", {
          url: urlInput.trim(),
          preferPlaylist: null,
        });
        setInspected(mediaToUse);
        setSelectedIds(new Set(mediaToUse.items.map((i) => i.index)));
        syncTrimBoundsIfUntouched(mediaToUse);
      } catch (err) {
        setInspectError(String(err));
        setInspecting(false);
        return;
      }
      setInspecting(false);
    }

    const chosenItems = mediaToUse.isPlaylist
      ? mediaToUse.items.filter((it) => selectedIds.has(it.index))
      : mediaToUse.items;

    if (chosenItems.length === 0) {
      setInspectError(s.selectAtLeastOne);
      return;
    }

    let clipStartSecs: number | null = null;
    let clipEndSecs: number | null = null;

    if (trimEnabled && !mediaToUse.isPlaylist) {
      const rawStart = parseTimestampToSecs(trimStartInput);
      const rawEnd = parseTimestampToSecs(trimEndInput);
      if (rawStart === null || rawEnd === null || rawEnd <= rawStart) {
        setInspectError(s.trimErrorCheck);
        return;
      }
      const maxDur =
        mediaToUse.durationSecs && mediaToUse.durationSecs > 0
          ? mediaToUse.durationSecs
          : null;
      if (maxDur !== null && rawStart >= maxDur) {
        setInspectError(s.trimErrorCheck);
        return;
      }
      clipStartSecs = rawStart;
      clipEndSecs = maxDur !== null ? Math.min(rawEnd, maxDur) : rawEnd;
      if (clipEndSecs <= clipStartSecs) {
        setInspectError(s.trimErrorCheck);
        return;
      }
    }

    setEnqueueing(true);
    try {
      await invoke("enqueue_youtube_jobs", {
        request: {
          items: chosenItems.map((it) => ({
            url: it.url,
            title: it.title,
            uploader: it.uploader,
            thumbnail: it.thumbnail,
            durationSecs: it.durationSecs,
            playlistIndex: mediaToUse!.isPlaylist ? it.index : null,
            clipStartSecs,
            clipEndSecs,
          })),
          playlistTitle: mediaToUse.isPlaylist ? mediaToUse.title : null,
          mode,
          videoQuality: mode === "video" ? videoQuality : null,
          videoContainer: mode === "video" ? videoContainer : null,
          audioFormat: mode === "audio" ? audioFormat : null,
        },
      });
    } catch (err) {
      setInspectError(String(err));
    } finally {
      setEnqueueing(false);
    }
  };

  const handleLocalConvertDialog = async () => {
    let localStart: number | null = null;
    let localEnd: number | null = null;

    if (trimEnabled) {
      const st = parseTimestampToSecs(trimStartInput);
      const en = parseTimestampToSecs(trimEndInput);
      if (st === null || en === null || en <= st) {
        setInspectError(s.trimErrorCheck);
        return;
      }
      localStart = st;
      localEnd = en;
    }

    const picked = await open({
      multiple: true,
      directory: false,
      title: s.selectLocalDialog,
      filters: [
        {
          name: "Media",
          extensions: ["mp4", "mkv", "webm", "mov", "avi", "m4v", "flv", "ts", "wav", "m4a"],
        },
      ],
    });

    if (!picked) return;
    const paths = Array.isArray(picked) ? picked : [picked];
    if (paths.length === 0) return;

    try {
      await invoke("enqueue_local_conversions", {
        request: {
          filePaths: paths,
          mode,
          videoContainer: mode === "video" ? videoContainer : null,
          audioFormat: mode === "audio" ? audioFormat : null,
          clipStartSecs: localStart,
          clipEndSecs: localEnd,
        },
      });
    } catch (err) {
      setInspectError(String(err));
    }
  };

  const handlePlayFile = async (filePath: string) => {
    try {
      await invoke("play_media_file", { filePath });
    } catch (err) {
      setInspectError(String(err));
    }
  };

  const handleRevealInExplorer = async (filePath: string) => {
    try {
      await invoke("reveal_in_explorer", { filePath });
    } catch (err) {
      setInspectError(String(err));
    }
  };

  const handleOpenBuiltinYoutubeLogin = async () => {
    try {
      await invoke("connect_youtube_account");
    } catch (err) {
      setInspectError(String(err));
    }
  };

  const handleLogoutYoutube = async () => {
    try {
      const updated = await invoke<AppSettings>("logout_youtube_account");
      setSettings(updated);
    } catch (err) {
      setInspectError(String(err));
    }
  };

  const handleRescueAllFailed = async () => {
    try {
      await invoke("retry_all_failed_jobs");
    } catch (err) {
      setInspectError(String(err));
    }
  };

  const filteredPlaylistItems = useMemo(() => {
    if (!inspected || !inspected.isPlaylist) return [];
    const q = playlistSearch.trim().toLowerCase();
    if (!q) return inspected.items;
    return inspected.items.filter(
      (it) =>
        it.title.toLowerCase().includes(q) ||
        String(it.index).includes(q) ||
        (it.uploader && it.uploader.toLowerCase().includes(q))
    );
  }, [inspected, playlistSearch]);

  const toggleTrack = (index: number) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(index)) next.delete(index);
      else next.add(index);
      return next;
    });
  };

  const selectAllFiltered = () => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      for (const it of filteredPlaylistItems) next.add(it.index);
      return next;
    });
  };

  const clearSelection = () => {
    setSelectedIds(new Set());
  };

  const counts = useMemo(() => {
    let active = 0;
    let queued = 0;
    let completed = 0;
    let failed = 0;
    let recovered = 0;
    for (const j of jobs) {
      if (
        j.stage === "downloading" ||
        j.stage === "recovering" ||
        j.stage === "converting"
      ) {
        active += 1;
      } else if (j.stage === "queued") {
        queued += 1;
      } else if (j.stage === "completed") {
        completed += 1;
      } else if (j.stage === "failed" || j.stage === "cancelled") {
        failed += 1;
      }
      if (j.recoverySource) recovered += 1;
    }
    return { active, queued, completed, failed, recovered };
  }, [jobs]);

  const sortedVisibleJobs = useMemo(() => {
    let base = jobs;
    switch (queueFilter) {
      case "active":
        base = jobs.filter(
          (j) =>
            j.stage === "queued" ||
            j.stage === "downloading" ||
            j.stage === "recovering" ||
            j.stage === "converting"
        );
        break;
      case "completed":
        base = jobs.filter((j) => j.stage === "completed");
        break;
      case "failed":
        base = jobs.filter((j) => j.stage === "failed" || j.stage === "cancelled");
        break;
    }

    const q = queueSearch.trim().toLowerCase();
    if (q) {
      base = base.filter(
        (j) =>
          j.title.toLowerCase().includes(q) ||
          (j.playlistTitle && j.playlistTitle.toLowerCase().includes(q)) ||
          (j.uploader && j.uploader.toLowerCase().includes(q)) ||
          (j.recoverySource && j.recoverySource.toLowerCase().includes(q))
      );
    }

    return [...base].sort((a, b) => {
      const pa = stagePriority(a.stage);
      const pb = stagePriority(b.stage);
      if (pa !== pb) return pa - pb;
      if (pa === 0) return b.downloadPercent - a.downloadPercent;
      if (pa === 1) {
        if (a.playlistIndex && b.playlistIndex) return a.playlistIndex - b.playlistIndex;
        return a.createdAtMs - b.createdAtMs;
      }
      return b.createdAtMs - a.createdAtMs;
    });
  }, [jobs, queueFilter, queueSearch]);

  const displayedJobs = useMemo(
    () => sortedVisibleJobs.slice(0, visibleLimit),
    [sortedVisibleJobs, visibleLimit]
  );

  const batchCompletionPct = useMemo(() => {
    if (jobs.length === 0) return 0;
    return Math.min(100, (counts.completed / jobs.length) * 100);
  }, [jobs.length, counts.completed]);

  const maxNativeHeight = useMemo(() => {
    if (!inspected || inspected.isPlaylist || inspected.availableHeights.length === 0) {
      return null;
    }
    return inspected.availableHeights[0];
  }, [inspected]);

  const primaryActionLabel = useMemo(() => {
    if (inspecting || enqueueing) return s.actionAnalyzing;
    const targetFormat =
      mode === "audio"
        ? audioOptions.find((a) => a.value === audioFormat)?.title ?? "MP3"
        : `${
            videoOptions.find((v) => v.value === videoQuality)?.tag ?? "1080p"
          } · ${videoContainer.toUpperCase()}`;

    if (inspected?.isPlaylist) {
      return s.actionPlaylistBtn(selectedIds.size, targetFormat);
    }
    if (trimEnabled && parsedTrim.valid && parsedTrim.duration !== null) {
      return s.actionTrimBtn(targetFormat, formatDuration(parsedTrim.duration));
    }
    return s.actionSingleBtn(targetFormat);
  }, [
    inspecting,
    enqueueing,
    s,
    mode,
    audioOptions,
    audioFormat,
    videoOptions,
    videoQuality,
    videoContainer,
    inspected,
    selectedIds,
    trimEnabled,
    parsedTrim,
  ]);

  const sliderTotalSecs =
    inspected && !inspected.isPlaylist && inspected.durationSecs && inspected.durationSecs > 1
      ? Math.floor(inspected.durationSecs)
      : null;

  const sliderStartVal = useMemo(() => {
    const st = parseTimestampToSecs(trimStartInput);
    if (st === null || !sliderTotalSecs) return 0;
    return Math.min(sliderTotalSecs - 1, Math.max(0, Math.floor(st)));
  }, [trimStartInput, sliderTotalSecs]);

  const sliderEndVal = useMemo(() => {
    const en = parseTimestampToSecs(trimEndInput);
    if (en === null || !sliderTotalSecs) return sliderTotalSecs ?? 60;
    return Math.min(sliderTotalSecs, Math.max(sliderStartVal + 1, Math.floor(en)));
  }, [trimEndInput, sliderTotalSecs, sliderStartVal]);

  return (
    <>
      <AmbientCanvas
        theme={settings?.wallpaperTheme ?? "oxideAurora"}
        animated={settings?.animateWallpaper ?? true}
        activeCount={counts.active}
      />

      <header className="studio-header">
        <div className="brand-cluster">
          <img src="/logo.png" alt="Oxide Deck" className="brand-logo" />
          <div className="brand-titles">
            <span className="brand-name">Oxide Deck</span>
            <span className="brand-sub">{s.brandSubtitle}</span>
          </div>
        </div>

        <div className="header-actions">
          {/* Seletor Instantâneo PT-BR | EN */}
          <div className="lang-switcher" title={s.langTooltip}>
            <button
              type="button"
              className={`lang-pill ${lang === "ptBr" ? "active" : ""}`}
              onClick={() => handleSwitchLanguage("ptBr")}
            >
              PT-BR
            </button>
            <button
              type="button"
              className={`lang-pill ${lang === "en" ? "active" : ""}`}
              onClick={() => handleSwitchLanguage("en")}
            >
              EN
            </button>
          </div>

          <button
            type="button"
            className={`btn-ghost ${settings?.youtubeAccountConnected ? "connected" : ""}`}
            onClick={() => setBrowserAuthOpen(true)}
            title={s.ytBtnTooltip}
          >
            {settings?.youtubeAccountConnected ? (
              <>
                <UserCheck size={15} strokeWidth={1.5} color="var(--signal-done)" />
                {s.ytConnectedBtn}
              </>
            ) : (
              <>
                <Globe size={15} strokeWidth={1.5} />
                {s.ytConnectBtn}
              </>
            )}
          </button>

          <button
            type="button"
            className="btn-ghost"
            onClick={handleLocalConvertDialog}
            title={s.localFileTooltip}
          >
            <Wand2 size={15} strokeWidth={1.5} />
            {s.localFileBtn}
          </button>

          <button
            type="button"
            className="btn-ghost"
            onClick={() =>
              invoke("open_output_folder", { customPath: null }).catch((err) =>
                setInspectError(String(err))
              )
            }
            title={s.openFolderTooltip}
          >
            <FolderOpen size={15} strokeWidth={1.5} />
            {s.openFolderBtn}
          </button>

          <button
            type="button"
            className={`btn-ghost btn-gear ${drawerOpen ? "active" : ""}`}
            onClick={() => setDrawerOpen(true)}
            title={s.settingsTooltip}
          >
            <Settings size={16} strokeWidth={1.5} className="gear-icon" />
            <span>{s.settingsBtn}</span>
            {settings && (
              <span className="gear-slot-badge">{settings.maxConcurrentDownloads}x</span>
            )}
          </button>
        </div>
      </header>

      <main className="studio-workbench">
        {/* Coluna Esquerda com Scroll Acompanhado */}
        <div className="sticky-column">
          <section className="deck-panel">
            <div className="panel-header">
              <div>
                <h1 className="panel-title">{s.captureTitle}</h1>
                <p className="panel-subtitle">{s.captureSubtitle}</p>
              </div>
            </div>

            <div className="url-well">
              <div className="url-input-group">
                <Search size={16} strokeWidth={1.5} color="var(--text-muted)" />
                <input
                  type="url"
                  className="url-input"
                  placeholder={s.urlPlaceholder}
                  value={urlInput}
                  onChange={(e) => setUrlInput(e.target.value)}
                  onPaste={handleInputPaste}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      runInspect(urlInput);
                    }
                  }}
                />
                <button
                  type="button"
                  className="btn-inline"
                  onClick={handlePasteFromClipboard}
                  title={s.pasteTooltip}
                >
                  <ClipboardPaste size={13} strokeWidth={1.5} />
                  {s.pasteBtn}
                </button>
                <button
                  type="button"
                  className="btn-inline"
                  disabled={inspecting || !urlInput.trim()}
                  onClick={() => runInspect(urlInput)}
                >
                  {inspecting ? (
                    <Loader2 size={13} strokeWidth={1.5} className="spin" />
                  ) : (
                    s.analyzeBtn
                  )}
                </button>
              </div>

              {inspectError && <div className="toast-banner">{inspectError}</div>}
            </div>

            {inspected && (
              <div className="inspected-card">
                <div className="inspected-top">
                  <div className="thumb-frame">
                    {inspected.thumbnail ? (
                      <img src={inspected.thumbnail} alt="" />
                    ) : (
                      <FileVideo size={24} strokeWidth={1.5} />
                    )}
                    {inspected.durationSecs && (
                      <span className="thumb-duration">
                        {formatDuration(inspected.durationSecs)}
                      </span>
                    )}
                  </div>

                  <div className="inspected-meta">
                    <span className="kind-badge">
                      {inspected.isPlaylist ? (
                        <>
                          <ListVideo size={12} strokeWidth={1.5} />
                          {s.playlistTracks(inspected.itemCount, inspected.unavailableCount)}
                        </>
                      ) : (
                        <>
                          <Video size={12} strokeWidth={1.5} />
                          {s.videoDetected(maxNativeHeight)}
                        </>
                      )}
                    </span>
                    <div className="inspected-title" title={inspected.title}>
                      {inspected.title}
                    </div>
                    {inspected.uploader && (
                      <div className="inspected-author">{inspected.uploader}</div>
                    )}
                  </div>
                </div>

                {inspected.hasVideoAndPlaylist && (
                  <div className="hybrid-switch-bar">
                    <span>
                      {inspected.isPlaylist ? s.hybridInPlaylist : s.hybridPartPlaylist}
                    </span>
                    <button
                      type="button"
                      className="btn-inline"
                      disabled={inspecting}
                      onClick={() => runInspect(urlInput, !inspected.isPlaylist)}
                    >
                      {inspected.isPlaylist ? s.useSingleVideo : s.loadFullPlaylist}
                    </button>
                  </div>
                )}

                {inspected.isPlaylist && (
                  <div className="playlist-box">
                    <input
                      type="text"
                      className="playlist-filter-input"
                      placeholder={s.filterPlaylistPlaceholder(inspected.itemCount)}
                      value={playlistSearch}
                      onChange={(e) => setPlaylistSearch(e.target.value)}
                    />

                    <div className="playlist-toolbar">
                      <span className="field-hint">
                        {s.selectedOfTotal(selectedIds.size, inspected.itemCount)}
                      </span>
                      <div style={{ display: "flex", gap: 6 }}>
                        <button
                          type="button"
                          className="btn-inline"
                          onClick={selectAllFiltered}
                        >
                          {s.selectAll}
                        </button>
                        <button
                          type="button"
                          className="btn-inline"
                          onClick={clearSelection}
                        >
                          {s.clearSelection}
                        </button>
                      </div>
                    </div>

                    <div className="playlist-scroll">
                      {filteredPlaylistItems.map((item) => {
                        const checked = selectedIds.has(item.index);
                        return (
                          <div
                            key={`${item.id}-${item.index}`}
                            className={`playlist-row ${checked ? "checked" : ""}`}
                            onClick={() => toggleTrack(item.index)}
                          >
                            {checked ? (
                              <CheckSquare
                                size={15}
                                strokeWidth={1.5}
                                color="var(--accent-oxide)"
                              />
                            ) : (
                              <Square
                                size={15}
                                strokeWidth={1.5}
                                color="var(--text-muted)"
                              />
                            )}
                            <span className="playlist-idx">
                              {String(item.index).padStart(3, "0")}
                            </span>
                            <span className="playlist-item-title" title={item.title}>
                              {item.isUnavailable
                                ? `${s.rescueTag} ${item.title}`
                                : item.title}
                            </span>
                            <span className="playlist-item-dur">
                              {formatDuration(item.durationSecs)}
                            </span>
                          </div>
                        );
                      })}
                    </div>
                  </div>
                )}
              </div>
            )}

            {!inspected?.isPlaylist && (
              <div className={`trim-card ${trimEnabled ? "active" : ""}`}>
                <div className="trim-head">
                  <div className="trim-title-group">
                    <Scissors
                      size={15}
                      strokeWidth={1.5}
                      style={{ flexShrink: 0 }}
                      color={trimEnabled ? "var(--accent-oxide)" : "var(--text-secondary)"}
                    />
                    <div className="setting-copy">
                      <span className="setting-name">{s.trimTitle}</span>
                      <span className="setting-desc">{s.trimSubtitle}</span>
                    </div>
                  </div>

                  <button
                    type="button"
                    role="switch"
                    aria-checked={trimEnabled}
                    className={`toggle-switch ${trimEnabled ? "on" : ""}`}
                    onClick={handleToggleTrim}
                  >
                    <span className="toggle-knob" />
                  </button>
                </div>

                {trimEnabled && (
                  <div className="trim-controls">
                    {sliderTotalSecs && (
                      <div className="trim-slider-wrap">
                        <div className="trim-slider-rail">
                          <div
                            className="trim-slider-highlight"
                            style={{
                              transform: `translateX(${
                                (sliderStartVal / sliderTotalSecs) * 100
                              }%) scaleX(${Math.max(
                                0.005,
                                (sliderEndVal - sliderStartVal) / sliderTotalSecs
                              )})`,
                            }}
                          />
                        </div>
                        <input
                          type="range"
                          className="trim-range-input"
                          min={0}
                          max={sliderTotalSecs}
                          step={1}
                          value={sliderStartVal}
                          onChange={(e) => {
                            userEditedTrimRef.current = true;
                            const v = Math.min(Number(e.target.value), sliderEndVal - 1);
                            setTrimStartInput(formatDuration(Math.max(0, v)));
                          }}
                        />
                        <input
                          type="range"
                          className="trim-range-input"
                          min={0}
                          max={sliderTotalSecs}
                          step={1}
                          value={sliderEndVal}
                          onChange={(e) => {
                            userEditedTrimRef.current = true;
                            const v = Math.max(Number(e.target.value), sliderStartVal + 1);
                            setTrimEndInput(formatDuration(Math.min(sliderTotalSecs, v)));
                          }}
                        />
                      </div>
                    )}

                    <div className="trim-inputs-grid">
                      <div className="trim-time-field">
                        <span className="field-label">{s.trimStartLabel}</span>
                        <input
                          type="text"
                          className="trim-time-input"
                          placeholder="00:00"
                          value={trimStartInput}
                          onChange={(e) => {
                            userEditedTrimRef.current = true;
                            setTrimStartInput(e.target.value);
                          }}
                        />
                      </div>

                      <div className="trim-time-field">
                        <span className="field-label">{s.trimEndLabel}</span>
                        <input
                          type="text"
                          className="trim-time-input"
                          placeholder="03:30"
                          value={trimEndInput}
                          onChange={(e) => {
                            userEditedTrimRef.current = true;
                            setTrimEndInput(e.target.value);
                          }}
                        />
                      </div>
                    </div>

                    <div className="trim-summary-row">
                      <div
                        style={{
                          display: "flex",
                          alignItems: "center",
                          gap: 6,
                          flexWrap: "wrap",
                        }}
                      >
                        <span>
                          {parsedTrim.valid && parsedTrim.duration !== null
                            ? s.trimRangeSummary(
                                formatDuration(parsedTrim.start),
                                formatDuration(parsedTrim.end)
                              )
                            : s.trimInvalidOrder}
                        </span>
                        {inspected?.urlTimestampSecs && inspected.urlTimestampSecs > 0 && (
                          <button
                            type="button"
                            className="btn-inline"
                            style={{ height: 24, padding: "0 8px", fontSize: 11 }}
                            onClick={() => {
                              userEditedTrimRef.current = true;
                              const start = Math.floor(inspected.urlTimestampSecs!);
                              const end = inspected.durationSecs
                                ? Math.floor(inspected.durationSecs)
                                : start + 180;
                              setTrimStartInput(formatDuration(start));
                              setTrimEndInput(formatDuration(end));
                            }}
                          >
                            {s.trimUseLinkTime(formatDuration(inspected.urlTimestampSecs))}
                          </button>
                        )}
                      </div>

                      {parsedTrim.valid && parsedTrim.duration !== null && (
                        <span className="trim-duration-badge">
                          {s.trimDurationBadge(formatDuration(parsedTrim.duration))}
                        </span>
                      )}
                    </div>
                  </div>
                )}
              </div>
            )}

            <div className="field-block">
              <span className="field-label">{s.outputFormatLabel}</span>
              <div className="mode-segmented">
                <button
                  type="button"
                  className={`mode-tab ${mode === "video" ? "active" : ""}`}
                  onClick={() => setMode("video")}
                >
                  <Video size={15} strokeWidth={1.5} />
                  {s.modeVideoTab}
                </button>
                <button
                  type="button"
                  className={`mode-tab ${mode === "audio" ? "active" : ""}`}
                  onClick={() => setMode("audio")}
                >
                  <Music size={15} strokeWidth={1.5} />
                  {s.modeAudioTab}
                </button>
              </div>
            </div>

            {mode === "video" ? (
              <>
                <div className="field-block">
                  <div className="field-label-row">
                    <span className="field-label">{s.videoQualityLabel}</span>
                    {maxNativeHeight && (
                      <span className="field-hint">{s.sourceUpTo(maxNativeHeight)}</span>
                    )}
                  </div>
                  <div className="quality-grid">
                    {videoOptions.map((opt, idx) => {
                      const exceedsSource =
                        maxNativeHeight !== null &&
                        opt.height !== null &&
                        opt.height > maxNativeHeight;
                      return (
                        <button
                          key={opt.value}
                          type="button"
                          className={`quality-tile ${idx === 0 ? "span-2" : ""} ${
                            videoQuality === opt.value ? "selected" : ""
                          }`}
                          onClick={() => setVideoQuality(opt.value)}
                        >
                          <span className="quality-tile-title">{opt.title}</span>
                          <span className="quality-tile-meta">
                            {opt.tag}
                            {exceedsSource ? s.downloadsAtHeight(maxNativeHeight!) : ""}
                          </span>
                        </button>
                      );
                    })}
                  </div>
                </div>

                <div className="field-block">
                  <span className="field-label">{s.videoContainerLabel}</span>
                  <div className="container-row">
                    {(["mp4", "mkv", "webm"] as VideoContainer[]).map((c) => (
                      <button
                        key={c}
                        type="button"
                        className={`container-chip ${videoContainer === c ? "selected" : ""}`}
                        onClick={() => setVideoContainer(c)}
                      >
                        {c.toUpperCase()}
                      </button>
                    ))}
                  </div>
                </div>
              </>
            ) : (
              <div className="field-block">
                <div className="field-label-row">
                  <span className="field-label">{s.audioQualityLabel}</span>
                  <span className="field-hint">{s.singleContinuousBar}</span>
                </div>
                <div className="quality-grid">
                  {audioOptions.map((opt) => (
                    <button
                      key={opt.value}
                      type="button"
                      className={`quality-tile ${
                        audioFormat === opt.value ? "selected" : ""
                      }`}
                      onClick={() => setAudioFormat(opt.value)}
                    >
                      <span className="quality-tile-title">{opt.title}</span>
                      <span className="quality-tile-meta">{opt.detail}</span>
                    </button>
                  ))}
                </div>
              </div>
            )}

            <button
              type="button"
              className="btn-primary"
              disabled={inspecting || enqueueing || !urlInput.trim()}
              onClick={handleEnqueueYoutube}
            >
              {inspecting || enqueueing ? (
                <Loader2 size={16} strokeWidth={1.5} className="spin" />
              ) : trimEnabled && !inspected?.isPlaylist ? (
                <Scissors size={16} strokeWidth={1.5} />
              ) : (
                <Download size={16} strokeWidth={1.5} />
              )}
              <span>{primaryActionLabel}</span>
            </button>
          </section>

          <section className="deck-panel live-radar-deck">
            <div className="radar-top-row">
              <div>
                <h2 className="panel-title" style={{ fontSize: 13 }}>
                  {s.radarTitle}
                </h2>
                <p className="panel-subtitle">
                  {counts.active > 0
                    ? s.radarSubtitleActive(counts.active)
                    : s.radarSubtitleIdle}
                </p>
              </div>

              <div className={`spectrum-bars ${counts.active > 0 ? "active" : ""}`}>
                {Array.from({ length: 12 }).map((_, i) => (
                  <span key={i} className="spec-bar" />
                ))}
              </div>
            </div>

            <div className="radar-pills-grid">
              <div className="radar-mini-card">
                <span className="radar-mini-title">
                  <Radar size={12} strokeWidth={1.5} color="var(--signal-cyan)" />
                  {s.radarDeletedLabel}
                </span>
                <span className="radar-mini-val">
                  {settings?.autoRecoverDeleted ? s.radarDeletedOn : s.radarDeletedOff}
                </span>
              </div>

              <div className="radar-mini-card">
                <span className="radar-mini-title">
                  <ArchiveRestore size={12} strokeWidth={1.5} color="var(--signal-done)" />
                  {s.radarRecoveredLabel}
                </span>
                <span className="radar-mini-val">
                  {s.radarRecoveredVal(counts.recovered)}
                </span>
              </div>
            </div>
          </section>
        </div>

        {/* Coluna Direita com Downloads Ativos SEMPRE em 1º Lugar no Topo */}
        <div className="sticky-column">
          <section className="deck-panel">
            <div className="telemetry-strip">
              <div
                className={`stat-block ${counts.active > 0 ? "highlight-active" : ""}`}
              >
                <span className="stat-label">{s.statActiveLabel}</span>
                <span className="stat-figure">
                  {counts.active} / {settings?.maxConcurrentDownloads ?? 4}
                </span>
                <span className="stat-note">{s.statActiveNote}</span>
              </div>

              <div className="stat-block">
                <span className="stat-label">{s.statQueuedLabel}</span>
                <span className="stat-figure">{counts.queued}</span>
                <span className="stat-note">{s.statQueuedNote}</span>
              </div>

              <div className="stat-block">
                <span className="stat-label">{s.statCompletedLabel}</span>
                <span className="stat-figure">{counts.completed}</span>
                <span className="stat-note">{s.statCompletedNote}</span>
              </div>

              <div className="stat-block">
                <span className="stat-label">{s.statRecoveredLabel}</span>
                <span className="stat-figure">
                  {counts.recovered} / {counts.failed}
                </span>
                <span className="stat-note">{s.statRecoveredNote}</span>
              </div>
            </div>

            {jobs.length > 1 && (
              <div className="batch-overview-bar">
                <div className="batch-overview-top">
                  <span>{s.batchProgress(counts.completed, jobs.length)}</span>
                  <span style={{ fontFamily: "var(--font-mono)", fontWeight: 600 }}>
                    {batchCompletionPct.toFixed(1)}%
                  </span>
                </div>
                <div className="meter-track" style={{ height: 7 }}>
                  <div
                    className={`meter-fill ${
                      batchCompletionPct >= 100 ? "done" : "download"
                    } ${counts.active > 0 ? "live" : ""}`}
                    style={{ transform: `scaleX(${batchCompletionPct / 100})` }}
                  />
                </div>
              </div>
            )}

            <div className="queue-filter-bar">
              <div className="filter-pills">
                <button
                  type="button"
                  className={`filter-pill ${queueFilter === "all" ? "active" : ""}`}
                  onClick={() => {
                    setQueueFilter("all");
                    setVisibleLimit(80);
                  }}
                >
                  {s.filterAll} <span className="filter-count">{jobs.length}</span>
                </button>
                <button
                  type="button"
                  className={`filter-pill ${queueFilter === "active" ? "active" : ""}`}
                  onClick={() => {
                    setQueueFilter("active");
                    setVisibleLimit(80);
                  }}
                >
                  {s.filterActiveFirst}{" "}
                  <span className="filter-count">{counts.active + counts.queued}</span>
                </button>
                <button
                  type="button"
                  className={`filter-pill ${queueFilter === "completed" ? "active" : ""}`}
                  onClick={() => {
                    setQueueFilter("completed");
                    setVisibleLimit(80);
                  }}
                >
                  {s.filterCompleted}{" "}
                  <span className="filter-count">{counts.completed}</span>
                </button>
                {counts.failed > 0 && (
                  <button
                    type="button"
                    className={`filter-pill ${queueFilter === "failed" ? "active" : ""}`}
                    onClick={() => {
                      setQueueFilter("failed");
                      setVisibleLimit(80);
                    }}
                  >
                    {s.filterAlerts} <span className="filter-count">{counts.failed}</span>
                  </button>
                )}
              </div>

              <div className="queue-search-row">
                <input
                  type="text"
                  className="queue-search-input"
                  placeholder={s.searchQueuePlaceholder}
                  value={queueSearch}
                  onChange={(e) => setQueueSearch(e.target.value)}
                />

                {counts.failed > 0 && (
                  <button
                    type="button"
                    className="btn-inline rescue"
                    onClick={handleRescueAllFailed}
                    title={s.rescueFailedTooltip}
                  >
                    <ArchiveRestore size={13} strokeWidth={1.5} />
                    {s.rescueFailedBtn(counts.failed)}
                  </button>
                )}

                {counts.completed > 0 && (
                  <button
                    type="button"
                    className="btn-inline"
                    onClick={() => invoke("clear_finished_jobs")}
                  >
                    <Trash2 size={13} strokeWidth={1.5} />
                    {s.clearFinishedBtn}
                  </button>
                )}
              </div>
            </div>

            {displayedJobs.length === 0 ? (
              <div className="empty-stage">
                <img src="/logo.png" alt="" className="empty-logo" />
                <h2 className="empty-title">{s.emptyTitle}</h2>
                <p className="empty-desc">{s.emptyDesc}</p>
              </div>
            ) : (
              <div className="jobs-list">
                {displayedJobs.map((job) => (
                  <JobCard
                    key={job.id}
                    job={job}
                    lang={lang}
                    onCancel={(id) => invoke("cancel_job", { jobId: id })}
                    onRetry={(id) => invoke("retry_job", { jobId: id })}
                    onRemove={(id) => invoke("remove_job", { jobId: id })}
                    onOpenFile={handlePlayFile}
                    onRevealFolder={handleRevealInExplorer}
                  />
                ))}

                {sortedVisibleJobs.length > displayedJobs.length && (
                  <button
                    type="button"
                    className="load-more-btn"
                    onClick={() => setVisibleLimit((prev) => prev + 120)}
                  >
                    {s.loadMoreBtn(sortedVisibleJobs.length - displayedJobs.length)}
                  </button>
                )}
              </div>
            )}
          </section>
        </div>
      </main>

      {browserAuthOpen && settings && (
        <BrowserAuthModal
          settings={settings}
          onClose={() => setBrowserAuthOpen(false)}
          onSettingsUpdated={(next) => setSettings(next)}
          onSaveSettings={handleSaveSettings}
          onOpenBuiltinLogin={handleOpenBuiltinYoutubeLogin}
          onLogout={handleLogoutYoutube}
        />
      )}

      {drawerOpen && settings && hardware && (
        <SettingsDrawer
          settings={settings}
          hardware={hardware}
          onClose={() => setDrawerOpen(false)}
          onSave={handleSaveSettings}
          onRefreshHardware={async () => {
            const hw = await invoke<HardwareInfo>("refresh_hardware_info");
            setHardware(hw);
          }}
          onOpenBrowserAuthModal={() => setBrowserAuthOpen(true)}
          onLogoutYoutube={handleLogoutYoutube}
        />
      )}
    </>
  );
}
