import React from "react";
import {
  ArchiveRestore,
  CheckCircle2,
  Cpu,
  Download,
  FileAudio,
  FileVideo,
  FolderOpen,
  Play,
  Radar,
  RotateCcw,
  Scissors,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import { t } from "../i18n";
import { AppLanguage, DownloadJob, formatBytes, formatDuration } from "../types";

interface JobCardProps {
  job: DownloadJob;
  lang: AppLanguage;
  onCancel: (id: string) => void;
  onRetry: (id: string) => void;
  onRemove: (id: string) => void;
  onOpenFile: (path: string) => void;
  onRevealFolder: (path: string) => void;
}

export const JobCard: React.FC<JobCardProps> = ({
  job,
  lang,
  onCancel,
  onRetry,
  onRemove,
  onOpenFile,
  onRevealFolder,
}) => {
  const s = t(lang);
  const isLocal = job.sourceKind === "local";
  const showSecondConvertBar = isLocal;

  const isDownloading = job.stage === "downloading";
  const isRecovering = job.stage === "recovering";
  const isConverting = job.stage === "converting";
  const isCompleted = job.stage === "completed";
  const isFailed = job.stage === "failed";
  const isCancelled = job.stage === "cancelled";
  const isActive =
    job.stage === "queued" || isDownloading || isRecovering || isConverting;

  const dlPct = isRecovering
    ? 35
    : Math.max(0, Math.min(100, job.downloadPercent));
  const cvPct = Math.max(0, Math.min(100, job.convertPercent));

  const downloadScale = dlPct / 100;
  const convertScale = cvPct / 100;

  const hasClip =
    (job.clipStartSecs !== null && job.clipStartSecs !== undefined) ||
    (job.clipEndSecs !== null && job.clipEndSecs !== undefined);

  return (
    <article className={`job-card stage-${job.stage}`}>
      <div className="job-head">
        <div className="job-thumb">
          {job.thumbnail ? (
            <img src={job.thumbnail} alt="" loading="lazy" />
          ) : job.mode === "audio" ? (
            <FileAudio size={22} strokeWidth={1.5} />
          ) : (
            <FileVideo size={22} strokeWidth={1.5} />
          )}

          {(isDownloading || isRecovering || isConverting) && (
            <div className="live-eq-badge">
              <span className="mini-eq-bar" />
              <span className="mini-eq-bar" />
              <span className="mini-eq-bar" />
              <span className="mini-eq-bar" />
            </div>
          )}
        </div>

        <div className="job-info">
          <div className="job-title-row">
            {isDownloading && (
              <span className="live-pill">{s.badgeDownloading}</span>
            )}
            {isRecovering && (
              <span className="live-pill recovering">{s.badgeWayback}</span>
            )}
            <span className="job-title" title={job.title}>
              {job.playlistIndex && job.playlistTitle
                ? `#${String(job.playlistIndex).padStart(3, "0")} · ${job.title}`
                : job.title}
            </span>
          </div>

          <div className="job-tags-row">
            <span className="meta-chip">{job.qualityLabel}</span>

            {job.recoverySource && (
              <span className="meta-chip recovered">
                <ArchiveRestore size={12} strokeWidth={1.5} />
                {job.recoverySource}
              </span>
            )}

            {hasClip && (
              <span className="meta-chip clip">
                <Scissors size={11} strokeWidth={1.5} />
                {s.clipBadge(
                  formatDuration(job.clipStartSecs ?? 0),
                  job.clipEndSecs ? formatDuration(job.clipEndSecs) : s.clipEndWord
                )}
              </span>
            )}

            <span className="meta-chip engine">
              <Cpu size={12} strokeWidth={1.5} />
              {job.engineBadge}
            </span>

            {job.playlistTitle && (
              <span className="meta-chip" title={job.playlistTitle}>
                Playlist: {job.playlistTitle}
              </span>
            )}

            {job.uploader && !job.playlistTitle && (
              <span className="meta-chip">{job.uploader}</span>
            )}
          </div>
        </div>

        <div className="job-actions">
          {isCompleted && job.outputPath && (
            <>
              <button
                type="button"
                className="icon-btn"
                title={s.playFileTooltip}
                onClick={() => onOpenFile(job.outputPath!)}
              >
                <Play size={15} strokeWidth={1.5} />
              </button>
              <button
                type="button"
                className="icon-btn"
                title={s.revealFolderTooltip}
                onClick={() => onRevealFolder(job.outputPath!)}
              >
                <FolderOpen size={15} strokeWidth={1.5} />
              </button>
            </>
          )}

          {(isFailed || isCancelled) && (
            <button
              type="button"
              className="icon-btn"
              title={s.retryTooltip}
              onClick={() => onRetry(job.id)}
            >
              <RotateCcw size={15} strokeWidth={1.5} />
            </button>
          )}

          {isActive ? (
            <button
              type="button"
              className="icon-btn danger"
              title={s.cancelTooltip}
              onClick={() => onCancel(job.id)}
            >
              <X size={15} strokeWidth={1.5} />
            </button>
          ) : (
            <button
              type="button"
              className="icon-btn danger"
              title={s.removeTooltip}
              onClick={() => onRemove(job.id)}
            >
              <Trash2 size={15} strokeWidth={1.5} />
            </button>
          )}
        </div>
      </div>

      <div className={`meters-grid ${showSecondConvertBar ? "" : "single"}`}>
        <div className="meter-box">
          <div className="meter-header">
            <span className="meter-label">
              {isRecovering ? (
                <Radar size={13} strokeWidth={1.5} className="spin" />
              ) : isCompleted || isConverting || isLocal ? (
                <CheckCircle2 size={13} strokeWidth={1.5} />
              ) : (
                <Download size={13} strokeWidth={1.5} />
              )}
              {isRecovering
                ? s.meterRecoveringTitle
                : isLocal
                  ? s.meterLocalOrigin
                  : job.mode === "audio"
                    ? s.meterDirectAudio(job.qualityLabel)
                    : hasClip
                      ? s.meterDirectVideoClip
                      : s.meterDirectVideo}
            </span>
            <span className="meter-readout">
              {isRecovering ? s.meterSearchReadout : `${dlPct.toFixed(1)}%`}
            </span>
          </div>

          <div className="meter-track">
            <div
              className={`meter-fill ${
                isRecovering
                  ? "recovering live"
                  : isCompleted || isConverting || isLocal
                    ? "done"
                    : "download"
              } ${isDownloading ? "live" : ""}`}
              style={{ transform: `scaleX(${downloadScale})` }}
            />
          </div>

          <div className="meter-subrow">
            <span>
              {isRecovering
                ? s.meterVerifySub
                : job.downloadedBytes > 0
                  ? job.totalBytes && job.totalBytes >= job.downloadedBytes
                    ? `${formatBytes(job.downloadedBytes)} / ${formatBytes(job.totalBytes)}`
                    : formatBytes(job.downloadedBytes)
                  : job.stage === "queued"
                    ? s.meterWaitingSlot
                    : isCancelled
                      ? s.meterCancelled
                      : s.meterStartingHttps}
            </span>
            <span>
              {isDownloading || isRecovering
                ? [job.speedText, job.etaText ? `ETA ${job.etaText}` : ""]
                    .filter(Boolean)
                    .join(" · ")
                : isLocal
                  ? s.meterDiskRead
                  : isCompleted
                    ? s.meterSaved
                    : ""}
            </span>
          </div>
        </div>

        {showSecondConvertBar && (
          <div className="meter-box">
            <div className="meter-header">
              <span className="meter-label">
                {isCompleted ? (
                  <CheckCircle2 size={13} strokeWidth={1.5} />
                ) : (
                  <Zap size={13} strokeWidth={1.5} />
                )}
                {s.meterLocalConvert(job.qualityLabel.split("·")[0].trim())}
              </span>
              <span className="meter-readout">{cvPct.toFixed(1)}%</span>
            </div>

            <div className="meter-track">
              <div
                className={`meter-fill ${isCompleted ? "done" : "convert"} ${
                  isConverting ? "live" : ""
                }`}
                style={{ transform: `scaleX(${convertScale})` }}
              />
            </div>

            <div className="meter-subrow">
              <span>
                {isCompleted
                  ? s.meterFileReady
                  : isConverting
                    ? s.meterProcessingHw
                    : s.meterWaiting}
              </span>
              <span>
                {isConverting && job.speedText
                  ? s.meterSpeed(job.speedText)
                  : isCompleted
                    ? s.meterFinished100
                    : ""}
              </span>
            </div>
          </div>
        )}
      </div>

      {isFailed && job.errorMessage && (
        <div className="job-error-banner">
          <span>{job.errorMessage}</span>
          <button
            type="button"
            className="btn-inline"
            onClick={() => onRetry(job.id)}
          >
            <RotateCcw size={12} strokeWidth={1.5} />
            {s.retryBtnShort}
          </button>
        </div>
      )}
    </article>
  );
};
