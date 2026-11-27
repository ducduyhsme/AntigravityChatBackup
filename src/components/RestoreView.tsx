import { useEffect, useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  AlertTriangle,
  ArrowRight,
  CheckSquare,
  Cloud,
  Download,
  Eye,
  FileArchive,
  HardDrive,
  Lock,
  Plus,
  RefreshCw,
  RotateCcw,
  Square,
  Trash2,
} from "lucide-react";
import { api } from "../api";
import type {
  ArchiveInspectResult,
  CloudArchiveEntry,
  CloudStatus,
  ConflictPolicy,
  ConversationSummary,
  LocalArchiveEntry,
  OperationProgress,
  PathMapping,
  RestoreDryRunPlan,
  RestoreMode,
  RestoreResult,
  RunningStatus,
} from "../types";
import { formatBytes, formatDateTime, shortId } from "../utils";
import { ProgressPanel } from "./ProgressPanel";

interface RestoreViewProps {
  localArchives: LocalArchiveEntry[];
  cloudStatus: CloudStatus | null;
  cloudArchives: CloudArchiveEntry[];
  cloudLoading: boolean;
  onRefreshCloud: () => void;
  initialArchivePath: string | null;
  running: RunningStatus | null;
  customDataDir?: string;
  customBackupDir?: string;
  activeProgress: OperationProgress | null;
  onResetProgress: () => void;
  onPreviewArchiveConv: (
    archivePath: string,
    password: string | null,
    conv: ConversationSummary,
  ) => void;
  onRestoreDone: (res: RestoreResult) => void;
  onNotify: (kind: "success" | "error", msg: string) => void;
}

export function RestoreView({
  localArchives,
  cloudStatus,
  cloudArchives,
  cloudLoading,
  onRefreshCloud,
  initialArchivePath,
  running,
  customDataDir,
  customBackupDir,
  activeProgress,
  onResetProgress,
  onPreviewArchiveConv,
  onRestoreDone,
  onNotify,
}: RestoreViewProps) {
  const [sourceKind, setSourceKind] = useState<"local" | "cloud">("local");
  const [archivePath, setArchivePath] = useState(initialArchivePath || "");
  const [selectedCloudId, setSelectedCloudId] = useState("");
  const [downloadingCloud, setDownloadingCloud] = useState(false);

  const [password, setPassword] = useState("");
  const [needsPassword, setNeedsPassword] = useState(false);
  const [inspected, setInspected] = useState<ArchiveInspectResult | null>(null);
  const [inspecting, setInspecting] = useState(false);

  const [mode, setMode] = useState<RestoreMode>("merge");
  const [conflictPolicy, setConflictPolicy] = useState<ConflictPolicy>("keepNewer");
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [pathMappings, setPathMappings] = useState<PathMapping[]>([]);
  const [restoreUiLayout, setRestoreUiLayout] = useState(false);
  const [createSafetySnapshot, setCreateSafetySnapshot] = useState(true);
  const [dryPlan, setDryPlan] = useState<RestoreDryRunPlan | null>(null);
  const [busy, setBusy] = useState(false);
  const [executing, setExecuting] = useState(false);

  const loadArchive = async (pathToLoad: string, pw?: string) => {
    if (!pathToLoad) return;
    setInspecting(true);
    setDryPlan(null);
    try {
      const res = await api.inspectArchive(pathToLoad, pw || null);
      setInspected(res);
      setNeedsPassword(false);
      setSelectedIds(new Set(res.catalog.conversations.map((c) => c.conversationId)));

      const plan = await api.planRestore(
        {
          archivePath: pathToLoad,
          password: pw || null,
          mode,
          selectedIds: null,
          conflictPolicy,
          pathMappings: [],
          restoreUiLayout: false,
          createSafetySnapshot: true,
          forceWhileRunning: false,
        },
        customDataDir,
        customBackupDir,
      );
      setDryPlan(plan);
      if (plan.suggestedMappings.length > 0) {
        setPathMappings(plan.suggestedMappings);
      }
    } catch (err) {
      const msg = String(err);
      if (msg.toLowerCase().includes("password") || msg.toLowerCase().includes("encrypted")) {
        setNeedsPassword(true);
        setInspected(null);
      } else {
        onNotify("error", `Không đọc được file backup: ${msg}`);
      }
    } finally {
      setInspecting(false);
    }
  };

  useEffect(() => {
    if (initialArchivePath) {
      setSourceKind("local");
      setArchivePath(initialArchivePath);
      setPassword("");
      void loadArchive(initialArchivePath, "");
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialArchivePath]);

  const pickFile = async () => {
    const picked = await open({
      multiple: false,
      filters: [{ name: "Antigravity Backup", extensions: ["agybak"] }],
    });
    if (typeof picked === "string") {
      setArchivePath(picked);
      setPassword("");
      await loadArchive(picked, "");
    }
  };

  const handleDownloadCloudAndInspect = async () => {
    const entry = cloudArchives.find((c) => c.fileId === selectedCloudId);
    if (!entry) return;
    onResetProgress();
    setDownloadingCloud(true);
    try {
      const localPath = await api.cloudDownloadArchive(
        entry.fileId,
        entry.name,
        customBackupDir,
      );
      setArchivePath(localPath);
      setPassword("");
      onNotify("success", `Đã tải ${entry.name} về máy.`);
      await loadArchive(localPath, "");
    } catch (err) {
      onNotify("error", `Lỗi tải từ Google Drive: ${String(err)}`);
    } finally {
      setDownloadingCloud(false);
      onResetProgress();
    }
  };

  const buildOptions = () => ({
    archivePath,
    password: password || null,
    mode,
    selectedIds: mode === "merge" ? Array.from(selectedIds) : null,
    conflictPolicy,
    pathMappings: pathMappings.filter((m) => m.fromPrefix.trim() && m.toPrefix.trim()),
    restoreUiLayout,
    createSafetySnapshot,
    forceWhileRunning: false,
  });

  const handleDryRun = async () => {
    if (!inspected) return;
    setBusy(true);
    try {
      const plan = await api.planRestore(buildOptions(), customDataDir, customBackupDir);
      setDryPlan(plan);
    } catch (err) {
      onNotify("error", String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleExecute = async () => {
    if (!inspected) return;
    onResetProgress();
    setExecuting(true);
    try {
      const res = await api.executeRestore(buildOptions(), customDataDir, customBackupDir);
      onRestoreDone(res);
    } catch (err) {
      onNotify("error", String(err));
    } finally {
      setExecuting(false);
      onResetProgress();
    }
  };

  const toggleConv = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  return (
    <div className="space-y-5">
      {/* Archive picker (Local or Google Drive) */}
      <div className="card-surface space-y-4 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="text-[16px] font-semibold text-slate-100">
              Khôi phục & Gộp lịch sử từ <code>.agybak</code>
            </h2>
            <p className="mt-0.5 text-[12.5px] text-slate-400">
              Hỗ trợ lấy bản sao lưu từ máy (Local) hoặc tải trực tiếp từ Google Drive Cloud.
            </p>
          </div>

          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => setSourceKind("local")}
              className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12.5px] font-medium ${
                sourceKind === "local"
                  ? "bg-indigo-500/20 text-indigo-200 ring-1 ring-inset ring-indigo-400/30"
                  : "bg-white/[0.03] text-slate-400 hover:text-slate-200"
              }`}
            >
              <HardDrive size={14} />
              <span>Từ máy</span>
            </button>
            <button
              type="button"
              onClick={() => setSourceKind("cloud")}
              className={`flex items-center gap-1.5 rounded-lg px-3 py-1.5 text-[12.5px] font-medium ${
                sourceKind === "cloud"
                  ? "bg-sky-500/20 text-sky-200 ring-1 ring-inset ring-sky-400/30"
                  : "bg-white/[0.03] text-slate-400 hover:text-slate-200"
              }`}
            >
              <Cloud size={14} />
              <span>Từ Google Drive</span>
            </button>
          </div>
        </div>

        {sourceKind === "local" ? (
          <div className="flex flex-wrap gap-2.5">
            <select
              value={archivePath}
              onChange={(e) => {
                setArchivePath(e.target.value);
                setPassword("");
                void loadArchive(e.target.value, "");
              }}
              className="min-w-[260px] flex-1 rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-100 focus:border-indigo-400/60 focus:outline-none"
            >
              <option value="">-- Chọn bản backup có sẵn --</option>
              {localArchives.map((a) => (
                <option key={a.path} value={a.path}>
                  {a.fileName} ({formatBytes(a.sizeBytes)})
                </option>
              ))}
              {archivePath && !localArchives.some((a) => a.path === archivePath) && (
                <option value={archivePath}>{archivePath}</option>
              )}
            </select>

            <button
              type="button"
              onClick={pickFile}
              className="flex items-center gap-2 rounded-xl border border-white/[0.1] bg-white/[0.04] px-3.5 py-2 text-[13px] font-medium text-slate-200 hover:bg-white/[0.08]"
            >
              <FileArchive size={16} />
              <span>Mở file .agybak khác</span>
            </button>
          </div>
        ) : !cloudStatus?.connected ? (
          <div className="rounded-xl border border-white/[0.08] bg-[#0B0E16] px-4 py-3 text-[13px] text-slate-400">
            Bạn chưa đăng nhập Google Drive. Vui lòng kết nối tài khoản ở tab <strong>Cài đặt</strong> hoặc nút <strong>Backup & Upload</strong>.
          </div>
        ) : (
          <div className="flex flex-wrap items-center gap-2.5">
            <select
              value={selectedCloudId}
              onChange={(e) => setSelectedCloudId(e.target.value)}
              className="min-w-[260px] flex-1 rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-100 focus:border-sky-400/60 focus:outline-none"
            >
              <option value="">-- Chọn file trên Google Drive ({cloudArchives.length}) --</option>
              {cloudArchives.map((c) => (
                <option key={c.fileId} value={c.fileId}>
                  {c.name} ({formatBytes(c.sizeBytes)})
                </option>
              ))}
            </select>
            <button
              type="button"
              disabled={cloudLoading}
              onClick={onRefreshCloud}
              className="flex items-center gap-1.5 rounded-xl border border-white/[0.09] bg-white/[0.04] px-3 py-2 text-[12.5px] text-slate-200 hover:bg-white/[0.08]"
            >
              <RefreshCw size={14} className={cloudLoading ? "animate-spin" : ""} />
              <span>Làm mới</span>
            </button>
            <button
              type="button"
              disabled={!selectedCloudId || downloadingCloud}
              onClick={() => void handleDownloadCloudAndInspect()}
              className="flex items-center gap-1.5 rounded-xl bg-sky-500 px-3.5 py-2 text-[13px] font-semibold text-slate-950 hover:bg-sky-400 disabled:opacity-45"
            >
              <Download size={15} />
              <span>{downloadingCloud ? "Đang tải về..." : "Tải về & Mở kiểm tra"}</span>
            </button>
          </div>
        )}

        {downloadingCloud && (
          <ProgressPanel
            progress={activeProgress}
            fallbackLabel="Đang tải file backup từ Google Drive..."
            accent="sky"
          />
        )}

        {needsPassword && (
          <div className="flex max-w-md gap-2">
            <input
              type="password"
              value={password}
              onChange={(e) => setPassword(e.target.value)}
              placeholder="File đã mã hóa — nhập mật khẩu giải mã..."
              className="min-w-0 flex-1 rounded-xl border border-amber-500/40 bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-100 focus:outline-none"
            />
            <button
              type="button"
              onClick={() => void loadArchive(archivePath, password)}
              className="flex items-center gap-1 rounded-xl bg-amber-500 px-3.5 py-2 text-[12.5px] font-semibold text-slate-950 hover:bg-amber-400"
            >
              <Lock size={14} />
              <span>Mở</span>
            </button>
          </div>
        )}
      </div>

      {running?.isRunning && (
        <div className="flex items-center gap-3 rounded-xl border border-amber-500/35 bg-amber-500/10 px-4 py-3 text-[13px] text-amber-200">
          <AlertTriangle size={18} className="shrink-0 text-amber-400" />
          <span>
            <strong>Antigravity App đang chạy</strong> (PID: {running.activePids.join(", ")}). Vui lòng đóng Antigravity trước khi bấm Thực thi Khôi phục để tránh app ghi đè cache RAM lên dữ liệu mới.
          </span>
        </div>
      )}

      {inspecting && (
        <div className="card-surface py-12 text-center text-[13px] text-slate-400">
          Đang đọc danh mục và kiểm tra cấu trúc archive...
        </div>
      )}

      {inspected && (
        <div className="grid grid-cols-1 gap-5 lg:grid-cols-12">
          {/* Left: Restore Config */}
          <div className="space-y-4 lg:col-span-5">
            <div className="card-surface space-y-4 p-5">
              <div className="flex flex-wrap items-center gap-2 text-[12px]">
                <span className="rounded-md bg-indigo-500/15 px-2 py-0.5 font-medium text-indigo-300">
                  Nguồn: {inspected.manifest.sourceOs}
                </span>
                <span className="rounded-md bg-white/[0.06] px-2 py-0.5 text-slate-300">
                  {inspected.manifest.conversationCount} hội thoại
                </span>
                <span className="rounded-md bg-white/[0.06] px-2 py-0.5 text-slate-300">
                  {formatBytes(inspected.archiveSizeBytes)}
                </span>
              </div>

              <div>
                <label className="mb-1.5 block text-[12.5px] font-medium text-slate-300">
                  Chế độ khôi phục
                </label>
                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() => setMode("merge")}
                    className={`rounded-xl border p-3 text-left ${
                      mode === "merge"
                        ? "border-indigo-400/60 bg-indigo-500/15 text-slate-100"
                        : "border-white/[0.08] bg-[#0E121B] text-slate-400"
                    }`}
                  >
                    <div className="text-[13px] font-semibold">Gộp chọn lọc</div>
                    <div className="mt-0.5 text-[11px] text-slate-400">
                      Giữ nguyên chat mới hiện tại
                    </div>
                  </button>
                  <button
                    type="button"
                    onClick={() => setMode("full")}
                    className={`rounded-xl border p-3 text-left ${
                      mode === "full"
                        ? "border-rose-400/60 bg-rose-500/15 text-slate-100"
                        : "border-white/[0.08] bg-[#0E121B] text-slate-400"
                    }`}
                  >
                    <div className="text-[13px] font-semibold">Khôi phục toàn bộ</div>
                    <div className="mt-0.5 text-[11px] text-slate-400">
                      Thay thế nguyên trạng
                    </div>
                  </button>
                </div>
              </div>

              {mode === "merge" && (
                <div>
                  <label className="mb-1 block text-[12.5px] font-medium text-slate-300">
                    Khi trùng ID cuộc trò chuyện
                  </label>
                  <select
                    value={conflictPolicy}
                    onChange={(e) => setConflictPolicy(e.target.value as ConflictPolicy)}
                    className="w-full rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-200 focus:outline-none"
                  >
                    <option value="keepNewer">Giữ bản mới hơn (Khuyên dùng)</option>
                    <option value="skip">Bỏ qua nếu máy đang có</option>
                    <option value="overwrite">Ghi đè bằng bản trong Backup</option>
                  </select>
                </div>
              )}

              {/* Cross-OS Path Mapping */}
              <div className="space-y-2 rounded-xl border border-white/[0.07] bg-[#0E121B] p-3.5">
                <div className="flex items-center justify-between">
                  <span className="text-[12.5px] font-medium text-slate-200">
                    Ánh xạ đường dẫn (Windows ↔ Linux)
                  </span>
                  <button
                    type="button"
                    onClick={() =>
                      setPathMappings((prev) => [...prev, { fromPrefix: "", toPrefix: "" }])
                    }
                    className="flex items-center gap-1 text-[11.5px] font-medium text-indigo-300 hover:text-indigo-200"
                  >
                    <Plus size={13} /> Thêm rule
                  </button>
                </div>
                {pathMappings.length === 0 ? (
                  <p className="text-[11.5px] text-slate-500">
                    Không có rule mapping. Dùng khi chuyển sang OS hoặc user khác để khớp workspace URI.
                  </p>
                ) : (
                  <div className="space-y-2">
                    {pathMappings.map((m, idx) => (
                      <div key={idx} className="flex items-center gap-1.5">
                        <input
                          type="text"
                          value={m.fromPrefix}
                          onChange={(e) =>
                            setPathMappings((prev) =>
                              prev.map((item, i) =>
                                i === idx ? { ...item, fromPrefix: e.target.value } : item,
                              ),
                            )
                          }
                          placeholder="C:\Users\Old"
                          className="min-w-0 flex-1 rounded-lg border border-white/[0.08] bg-[#080B10] px-2 py-1 font-mono text-[11.5px] text-slate-200"
                        />
                        <ArrowRight size={13} className="shrink-0 text-slate-500" />
                        <input
                          type="text"
                          value={m.toPrefix}
                          onChange={(e) =>
                            setPathMappings((prev) =>
                              prev.map((item, i) =>
                                i === idx ? { ...item, toPrefix: e.target.value } : item,
                              ),
                            )
                          }
                          placeholder="/home/new"
                          className="min-w-0 flex-1 rounded-lg border border-white/[0.08] bg-[#080B10] px-2 py-1 font-mono text-[11.5px] text-slate-200"
                        />
                        <button
                          type="button"
                          onClick={() =>
                            setPathMappings((prev) => prev.filter((_, i) => i !== idx))
                          }
                          className="p-1 text-slate-500 hover:text-rose-300"
                        >
                          <Trash2 size={13} />
                        </button>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              <div className="space-y-2">
                {inspected.manifest.includesUiLayout && (
                  <label className="flex cursor-pointer items-center gap-2 text-[12.5px] text-slate-300">
                    <input
                      type="checkbox"
                      checked={restoreUiLayout}
                      onChange={(e) => setRestoreUiLayout(e.target.checked)}
                      className="h-4 w-4 rounded accent-indigo-500"
                    />
                    <span>Khôi phục cả bố cục UI (giữ nguyên token đăng nhập)</span>
                  </label>
                )}
                <label className="flex cursor-pointer items-center gap-2 text-[12.5px] text-slate-300">
                  <input
                    type="checkbox"
                    checked={createSafetySnapshot}
                    onChange={(e) => setCreateSafetySnapshot(e.target.checked)}
                    className="h-4 w-4 rounded accent-indigo-500"
                  />
                  <span>Tự tạo bản backup an toàn trước khi khôi phục</span>
                </label>
              </div>

              {dryPlan && (
                <div className="rounded-xl border border-white/[0.08] bg-[#0B0E16] p-3 text-[12px] text-slate-300">
                  <div className="font-semibold text-slate-100">
                    Dự kiến thay đổi ({dryPlan.sourceOs} → {dryPlan.targetOs}):
                  </div>
                  <div className="mt-1 flex flex-wrap gap-3 tabular-nums">
                    <span className="text-emerald-300">+{dryPlan.willAdd.length} thêm mới</span>
                    <span className="text-amber-300">~{dryPlan.willOverwrite.length} ghi đè</span>
                    <span className="text-slate-400">={dryPlan.willSkip.length} bỏ qua</span>
                  </div>
                </div>
              )}

              {executing && (
                <ProgressPanel
                  progress={activeProgress}
                  fallbackLabel="Đang khôi phục dữ liệu Antigravity App..."
                  accent="indigo"
                />
              )}

              <div className="flex gap-2 pt-1">
                <button
                  type="button"
                  disabled={busy || executing}
                  onClick={handleDryRun}
                  className="flex-1 rounded-xl border border-white/[0.1] bg-white/[0.04] px-3 py-2.5 text-[12.5px] font-medium text-slate-200 hover:bg-white/[0.08] disabled:opacity-50"
                >
                  Kiểm tra trước
                </button>
                <button
                  type="button"
                  disabled={
                    busy ||
                    executing ||
                    !!running?.isRunning ||
                    (mode === "merge" && selectedIds.size === 0)
                  }
                  onClick={handleExecute}
                  className="flex flex-1 items-center justify-center gap-1.5 rounded-xl bg-indigo-500 px-3 py-2.5 text-[12.5px] font-semibold text-white hover:bg-indigo-400 disabled:cursor-not-allowed disabled:opacity-45"
                >
                  <RotateCcw size={14} />
                  <span className="tabular-nums">
                    {executing
                      ? `Đang khôi phục (${Math.round(activeProgress?.percent ?? 0)}%)`
                      : "Thực thi Khôi phục"}
                  </span>
                </button>
              </div>
            </div>
          </div>

          {/* Right: Archive Conversations List */}
          <div className="card-surface flex max-h-[620px] flex-col overflow-hidden lg:col-span-7">
            <div className="flex items-center justify-between border-b border-white/[0.07] px-4 py-3.5">
              <span className="text-[13.5px] font-semibold text-slate-100">
                Cuộc trò chuyện trong bản Backup ({inspected.catalog.conversations.length})
              </span>
              {mode === "merge" && (
                <button
                  type="button"
                  onClick={() => {
                    const all = inspected.catalog.conversations.map((c) => c.conversationId);
                    setSelectedIds((prev) =>
                      prev.size === all.length ? new Set() : new Set(all),
                    );
                  }}
                  className="text-[12px] font-medium text-indigo-300 hover:text-indigo-200"
                >
                  {selectedIds.size === inspected.catalog.conversations.length
                    ? "Bỏ chọn tất cả"
                    : "Chọn tất cả"}
                </button>
              )}
            </div>

            <div className="flex-1 divide-y divide-white/[0.06] overflow-y-auto">
              {inspected.catalog.conversations.map((c) => {
                const checked = mode === "full" || selectedIds.has(c.conversationId);
                return (
                  <div
                    key={c.conversationId}
                    className="flex items-center gap-3 px-4 py-3 hover:bg-white/[0.025]"
                  >
                    <button
                      type="button"
                      disabled={mode === "full"}
                      onClick={() => toggleConv(c.conversationId)}
                      className="shrink-0 disabled:opacity-60"
                    >
                      {checked ? (
                        <CheckSquare size={17} className="text-indigo-400" />
                      ) : (
                        <Square size={17} className="text-slate-500" />
                      )}
                    </button>
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-[13px] font-medium text-slate-100">
                          {c.title || "(Chưa đặt tiêu đề)"}
                        </span>
                        <span className="font-mono text-[10.5px] text-slate-500">
                          {shortId(c.conversationId)}
                        </span>
                      </div>
                      <div className="mt-0.5 text-[11.5px] text-slate-400">
                        {formatDateTime(c.lastModifiedTime)} · {c.stepCount} steps
                      </div>
                    </div>
                    <button
                      type="button"
                      onClick={() =>
                        onPreviewArchiveConv(archivePath, password || null, c)
                      }
                      className="flex items-center gap-1 rounded-lg border border-white/[0.08] bg-white/[0.03] px-2.5 py-1 text-[11.5px] text-slate-200 hover:bg-white/[0.08]"
                    >
                      <Eye size={13} />
                      <span>Xem</span>
                    </button>
                  </div>
                );
              })}
            </div>
          </div>
        </div>
      )}
    </div>
  );
}
