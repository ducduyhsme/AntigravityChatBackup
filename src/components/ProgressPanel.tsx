import { Loader2 } from "lucide-react";
import type { OperationProgress } from "../types";

interface ProgressPanelProps {
  progress: OperationProgress | null;
  fallbackLabel: string;
  accent?: "indigo" | "sky";
}

function formatEta(secs: number | null): string | null {
  if (secs === null || !Number.isFinite(secs) || secs <= 0) return null;
  if (secs < 60) return `còn ~${Math.round(secs)}s`;
  const m = Math.floor(secs / 60);
  const s = Math.round(secs % 60);
  return `còn ~${m}m ${s}s`;
}

function stageBadge(stage: string): string {
  switch (stage) {
    case "prepare":
      return "Chuẩn bị";
    case "sqlite":
      return "SQLite WAL";
    case "files":
      return "Brain Artifacts";
    case "hash":
      return "SHA-256";
    case "pack":
      return "Nén .tar.zst";
    case "encrypt":
      return "Mã hóa AES-256";
    case "upload":
      return "Google Drive Upload";
    case "download":
      return "Google Drive Download";
    case "verify":
      return "Kiểm tra SHA-256";
    case "safety":
      return "Snapshot An Toàn";
    case "restore":
      return "Khôi phục file";
    case "merge":
      return "Hợp nhất FTS5";
    case "done":
      return "Hoàn tất";
    default:
      return stage;
  }
}

export function ProgressPanel({
  progress,
  fallbackLabel,
  accent = "indigo",
}: ProgressPanelProps) {
  const pct = Math.min(100, Math.max(0, progress?.percent ?? 0));
  const eta = formatEta(progress?.etaSeconds ?? null);

  const barGradient =
    accent === "sky"
      ? "bg-gradient-to-r from-sky-400 to-indigo-400"
      : "bg-gradient-to-r from-indigo-400 to-sky-400";

  return (
    <div className="space-y-2.5 rounded-xl border border-white/[0.1] bg-[#0B0E16] p-3.5">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <Loader2
            size={15}
            className={`shrink-0 animate-spin ${
              accent === "sky" ? "text-sky-400" : "text-indigo-400"
            }`}
          />
          <span className="truncate text-[12.5px] font-medium text-slate-100">
            {progress?.message || fallbackLabel}
          </span>
        </div>
        <span className="shrink-0 font-mono text-[12.5px] font-semibold text-slate-100 tabular-nums">
          {pct.toFixed(0)}%
        </span>
      </div>

      {/* Smooth anti-aliased progress track */}
      <div className="h-2 w-full overflow-hidden rounded-full bg-white/[0.07]">
        <div
          className={`h-full rounded-full transition-[width] duration-200 ease-out ${barGradient}`}
          style={{ width: `${Math.max(pct, 3)}%` }}
        />
      </div>

      <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] text-slate-400">
        <div className="flex min-w-0 items-center gap-2">
          {progress?.stage && (
            <span className="rounded bg-white/[0.06] px-1.5 py-0.5 font-medium text-slate-300">
              {stageBadge(progress.stage)}
            </span>
          )}
          {progress?.detail && (
            <span className="truncate font-mono text-slate-400">{progress.detail}</span>
          )}
        </div>
        {eta && <span className="shrink-0 text-sky-300 tabular-nums">{eta}</span>}
      </div>
    </div>
  );
}
