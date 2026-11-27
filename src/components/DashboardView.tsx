import {
  Archive,
  Database,
  FolderOpen,
  HardDrive,
  Lock,
  MessageSquare,
  Plus,
  RotateCcw,
  Trash2,
} from "lucide-react";
import type { LocalArchiveEntry, SystemOverview } from "../types";
import { formatBytes, formatDateTime } from "../utils";

interface DashboardViewProps {
  overview: SystemOverview;
  onOpenBackupModal: (selectedIds: string[] | null) => void;
  onOpenArchiveForRestore: (archive: LocalArchiveEntry) => void;
  onDeleteArchive: (archive: LocalArchiveEntry) => void;
  onOpenFolder: (path: string) => void;
  onGoToConversations: () => void;
}

export function DashboardView({
  overview,
  onOpenBackupModal,
  onOpenArchiveForRestore,
  onDeleteArchive,
  onOpenFolder,
  onGoToConversations,
}: DashboardViewProps) {
  const totalSize = overview.totalDbBytes + overview.totalBrainBytes;
  const latestArchive = overview.localArchives[0] ?? null;

  return (
    <div className="space-y-6">
      {/* Hero action banner */}
      <div className="card-surface flex flex-wrap items-center justify-between gap-4 px-6 py-5">
        <div className="space-y-1">
          <h1 className="text-[20px] font-semibold tracking-tight text-slate-100">
            Sao lưu & Khôi phục Antigravity App
          </h1>
          <p className="text-[13px] text-slate-400">
            Snapshot SQLite WAL an toàn, giữ nguyên tìm kiếm FTS5, artifacts{" "}
            <code className="rounded bg-white/[0.06] px-1.5 py-0.5 text-[12px] text-slate-200">
              brain/
            </code>{" "}
            và chuyển đổi chéo Windows ↔ Linux.
          </p>
        </div>

        <div className="flex items-center gap-2.5">
          <button
            type="button"
            onClick={() => onOpenFolder(overview.paths.defaultBackupDir)}
            className="flex items-center gap-2 rounded-xl border border-white/[0.09] bg-white/[0.03] px-3.5 py-2.5 text-[13px] font-medium text-slate-200 transition-colors hover:bg-white/[0.07]"
          >
            <FolderOpen size={16} strokeWidth={1.8} />
            <span>Mở thư mục Backup</span>
          </button>

          <button
            type="button"
            onClick={() => onOpenBackupModal(null)}
            disabled={!overview.dataDirExists}
            className="flex items-center gap-2 rounded-xl bg-indigo-500 px-4 py-2.5 text-[13px] font-semibold text-white shadow-sm transition-colors hover:bg-indigo-400 disabled:cursor-not-allowed disabled:opacity-50"
          >
            <Plus size={16} strokeWidth={2.2} />
            <span>Tạo bản Backup mới</span>
          </button>
        </div>
      </div>

      {/* Data directory missing warning */}
      {!overview.dataDirExists && (
        <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 px-4 py-3 text-[13px] text-rose-200">
          Không tìm thấy thư mục dữ liệu Antigravity App tại{" "}
          <code className="font-mono text-rose-100">{overview.paths.dataDir}</code>. Bạn có thể
          điều chỉnh lại đường dẫn trong tab <strong>Cài đặt</strong> hoặc khôi phục từ file{" "}
          <code>.agybak</code> có sẵn.
        </div>
      )}

      {/* Metrics row */}
      <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
        <button
          type="button"
          onClick={onGoToConversations}
          className="card-surface group p-5 text-left transition-colors hover:border-indigo-400/30 hover:bg-[#151A26]"
        >
          <div className="flex items-center justify-between">
            <span className="text-[12.5px] font-medium text-slate-400">
              Cuộc trò chuyện hiện có
            </span>
            <MessageSquare
              size={17}
              strokeWidth={1.8}
              className="text-indigo-400 transition-transform group-hover:scale-105"
            />
          </div>
          <div className="mt-2.5 text-[26px] font-semibold tracking-tight text-slate-100 tabular-nums">
            {overview.conversations.length}
          </div>
          <div className="mt-1 text-[12px] text-slate-400">
            DB: {formatBytes(overview.totalDbBytes)} · Brain: {formatBytes(overview.totalBrainBytes)}
          </div>
        </button>

        <div className="card-surface p-5">
          <div className="flex items-center justify-between">
            <span className="text-[12.5px] font-medium text-slate-400">
              Tổng dung lượng dữ liệu
            </span>
            <HardDrive size={17} strokeWidth={1.8} className="text-sky-400" />
          </div>
          <div className="mt-2.5 text-[26px] font-semibold tracking-tight text-slate-100 tabular-nums">
            {formatBytes(totalSize)}
          </div>
          <div className="mt-1 truncate text-[12px] text-slate-400" title={overview.paths.dataDir}>
            {overview.paths.dataDir}
          </div>
        </div>

        <div className="card-surface p-5">
          <div className="flex items-center justify-between">
            <span className="text-[12.5px] font-medium text-slate-400">
              Bản sao lưu gần nhất
            </span>
            <Archive size={17} strokeWidth={1.8} className="text-emerald-400" />
          </div>
          <div className="mt-2.5 text-[18px] font-semibold tracking-tight text-slate-100">
            {latestArchive ? formatDateTime(latestArchive.modifiedAt) : "Chưa có"}
          </div>
          <div className="mt-1 truncate text-[12px] text-slate-400">
            {latestArchive
              ? `${latestArchive.fileName} (${formatBytes(latestArchive.sizeBytes)})`
              : "Nhấn 'Tạo bản Backup mới' để sao lưu ngay"}
          </div>
        </div>
      </div>

      {/* Local archives list */}
      <div className="card-surface overflow-hidden">
        <div className="flex items-center justify-between border-b border-white/[0.07] px-5 py-4">
          <div className="flex items-center gap-2.5">
            <Database size={16} strokeWidth={1.8} className="text-indigo-400" />
            <h2 className="text-[14.5px] font-semibold text-slate-100">
              Danh sách bản Backup cục bộ ({overview.localArchives.length})
            </h2>
          </div>
          <span className="truncate text-[12px] text-slate-400">
            {overview.paths.defaultBackupDir}
          </span>
        </div>

        {overview.localArchives.length === 0 ? (
          <div className="px-6 py-12 text-center">
            <p className="text-[13.5px] font-medium text-slate-300">
              Chưa có file backup <code>.agybak</code> nào trong thư mục mặc định.
            </p>
            <p className="mt-1 text-[12.5px] text-slate-500">
              Mỗi bản backup được nén bằng Zstd và kiểm tra toàn vẹn bằng SHA-256.
            </p>
          </div>
        ) : (
          <div className="divide-y divide-white/[0.06]">
            {overview.localArchives.map((arch) => (
              <div
                key={arch.path}
                className="flex flex-wrap items-center justify-between gap-4 px-5 py-3.5 transition-colors hover:bg-white/[0.025]"
              >
                <div className="min-w-0 flex-1">
                  <div className="flex items-center gap-2">
                    <span className="truncate text-[13.5px] font-medium text-slate-100">
                      {arch.fileName}
                    </span>
                    {arch.encrypted && (
                      <span className="inline-flex items-center gap-1 rounded-md bg-amber-500/15 px-2 py-0.5 text-[11px] font-medium text-amber-300">
                        <Lock size={11} /> Mã hóa
                      </span>
                    )}
                    {arch.profile && (
                      <span className="rounded-md bg-white/[0.06] px-2 py-0.5 text-[11px] font-medium capitalize text-slate-300">
                        {arch.profile}
                      </span>
                    )}
                    {arch.sourceOs && (
                      <span className="rounded-md bg-indigo-500/15 px-2 py-0.5 text-[11px] font-medium text-indigo-300">
                        {arch.sourceOs}
                      </span>
                    )}
                  </div>
                  <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[12px] text-slate-400">
                    <span>{formatDateTime(arch.modifiedAt)}</span>
                    <span>•</span>
                    <span className="tabular-nums">{formatBytes(arch.sizeBytes)}</span>
                    {arch.conversationCount !== null && (
                      <>
                        <span>•</span>
                        <span>{arch.conversationCount} cuộc trò chuyện</span>
                      </>
                    )}
                    {arch.note && (
                      <>
                        <span>•</span>
                        <span className="truncate text-slate-300">{arch.note}</span>
                      </>
                    )}
                  </div>
                </div>

                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    onClick={() => onOpenArchiveForRestore(arch)}
                    className="flex items-center gap-1.5 rounded-lg border border-indigo-400/30 bg-indigo-500/15 px-3 py-1.5 text-[12.5px] font-medium text-indigo-200 transition-colors hover:bg-indigo-500/25"
                  >
                    <RotateCcw size={14} strokeWidth={1.8} />
                    <span>Mở & Khôi phục</span>
                  </button>
                  <button
                    type="button"
                    onClick={() => onDeleteArchive(arch)}
                    title="Xóa bản backup này"
                    className="rounded-lg border border-white/[0.08] p-1.5 text-slate-400 transition-colors hover:border-rose-500/30 hover:bg-rose-500/10 hover:text-rose-300"
                  >
                    <Trash2 size={15} strokeWidth={1.8} />
                  </button>
                </div>
              </div>
            ))}
          </div>
        )}
      </div>
    </div>
  );
}
