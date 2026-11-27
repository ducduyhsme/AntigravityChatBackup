import { useCallback, useEffect, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { CheckCircle2, X, XCircle } from "lucide-react";
import { api } from "./api";
import { BackupModal } from "./components/BackupModal";
import { ChatPreviewModal } from "./components/ChatPreviewModal";
import { ConversationsView } from "./components/ConversationsView";
import { DashboardView } from "./components/DashboardView";
import { ProgressPanel } from "./components/ProgressPanel";
import { RestoreView } from "./components/RestoreView";
import { SettingsView } from "./components/SettingsView";
import { type NavTab, Sidebar } from "./components/Sidebar";
import type {
  AppSettings,
  BackupAndUploadResult,
  BackupDestination,
  BackupResult,
  CloudArchiveEntry,
  CloudStatus,
  ConversationSummary,
  LocalArchiveEntry,
  OperationProgress,
  RestoreResult,
  SystemOverview,
} from "./types";
import { formatBytes } from "./utils";

const SETTINGS_KEY = "agybak.settings.v1";

function loadSettings(): AppSettings {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY);
    if (raw) return JSON.parse(raw) as AppSettings;
  } catch {
    // ignore
  }
  return {
    customDataDir: "",
    customBackupDir: "",
    defaultProfile: "standard",
    defaultRetentionKeep: 10,
  };
}

interface Toast {
  id: number;
  kind: "success" | "error";
  message: string;
}

export function App() {
  const [settings, setSettings] = useState<AppSettings>(loadSettings);
  const [activeTab, setActiveTab] = useState<NavTab>("dashboard");
  const [overview, setOverview] = useState<SystemOverview | null>(null);
  const [cloudStatus, setCloudStatus] = useState<CloudStatus | null>(null);
  const [cloudArchives, setCloudArchives] = useState<CloudArchiveEntry[]>([]);
  const [cloudLoading, setCloudLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  const [backupModalState, setBackupModalState] = useState<{
    ids: string[] | null;
    destination: BackupDestination;
  } | null>(null);
  const [previewTarget, setPreviewTarget] = useState<{
    conv: ConversationSummary;
    archivePath?: string | null;
    archivePassword?: string | null;
  } | null>(null);
  const [restoreInitialArchive, setRestoreInitialArchive] = useState<string | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);
  const [activeProgress, setActiveProgress] = useState<OperationProgress | null>(null);
  const [floatingBusy, setFloatingBusy] = useState<"upload" | "download" | null>(null);

  const notify = useCallback((kind: "success" | "error", message: string) => {
    const id = Date.now() + Math.random();
    setToasts((prev) => [...prev, { id, kind, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 5500);
  }, []);

  const refreshCloudArchives = useCallback(async () => {
    setCloudLoading(true);
    try {
      const files = await api.cloudListArchives();
      setCloudArchives(files);
    } catch (err) {
      notify("error", `Không lấy được danh sách Google Drive: ${String(err)}`);
    } finally {
      setCloudLoading(false);
    }
  }, [notify]);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    try {
      const [sys, cloud] = await Promise.all([
        api.scanSystem(settings.customDataDir, settings.customBackupDir),
        api.cloudStatus(),
      ]);
      setOverview(sys);
      setCloudStatus(cloud);
      if (cloud.connected) {
        void refreshCloudArchives();
      } else {
        setCloudArchives([]);
      }
    } catch (err) {
      notify("error", `Không thể quét dữ liệu Antigravity: ${String(err)}`);
    } finally {
      setRefreshing(false);
    }
  }, [settings.customDataDir, settings.customBackupDir, notify, refreshCloudArchives]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  useEffect(() => {
    let cancelled = false;
    let unlistenFn: (() => void) | undefined;
    void listen<OperationProgress>("agybak://progress", (event) => {
      if (!cancelled) {
        setActiveProgress(event.payload);
      }
    }).then((unlisten) => {
      if (cancelled) {
        unlisten();
      } else {
        unlistenFn = unlisten;
      }
    });
    return () => {
      cancelled = true;
      unlistenFn?.();
    };
  }, []);

  const handleCloudStatusChange = (next: CloudStatus) => {
    setCloudStatus(next);
    if (next.connected) {
      void refreshCloudArchives();
    } else {
      setCloudArchives([]);
    }
  };

  const handleBackupLocalSuccess = (res: BackupResult) => {
    setBackupModalState(null);
    notify(
      "success",
      `Đã tạo bản backup (${res.conversationCount} cuộc trò chuyện, ${formatBytes(res.archiveSizeBytes)}).`,
    );
    void refresh();
  };

  const handleBackupCloudSuccess = (res: BackupAndUploadResult) => {
    setBackupModalState(null);
    notify(
      "success",
      `Đã Backup & Upload "${res.cloudFile.name}" (${formatBytes(res.cloudFile.sizeBytes)}) lên Google Drive.`,
    );
    void refresh();
  };

  const handleUploadLocalArchive = async (arch: LocalArchiveEntry) => {
    if (floatingBusy) return;
    setActiveProgress(null);
    setFloatingBusy("upload");
    try {
      const uploaded = await api.cloudUploadExisting(arch.path, null);
      notify("success", `Đã upload xong ${uploaded.name} lên Google Drive.`);
      void refreshCloudArchives();
    } catch (err) {
      notify("error", `Lỗi upload: ${String(err)}`);
    } finally {
      setFloatingBusy(null);
      setActiveProgress(null);
    }
  };

  const handleDownloadAndRestoreCloud = async (entry: CloudArchiveEntry) => {
    if (floatingBusy) return;
    setActiveProgress(null);
    setFloatingBusy("download");
    try {
      const savedPath = await api.cloudDownloadArchive(
        entry.fileId,
        entry.name,
        settings.customBackupDir,
      );
      setRestoreInitialArchive(savedPath);
      setActiveTab("restore");
      void refresh();
    } catch (err) {
      notify("error", `Lỗi tải từ Drive: ${String(err)}`);
    } finally {
      setFloatingBusy(null);
      setActiveProgress(null);
    }
  };

  const handleDeleteArchive = async (arch: LocalArchiveEntry) => {
    try {
      await api.deleteArchive(arch.path);
      notify("success", `Đã xóa ${arch.fileName}`);
      void refresh();
    } catch (err) {
      notify("error", `Không xóa được file: ${String(err)}`);
    }
  };

  const handleDeleteCloudArchive = async (entry: CloudArchiveEntry) => {
    try {
      await api.cloudDeleteArchive(entry.fileId);
      notify("success", `Đã xóa ${entry.name} trên Google Drive`);
      void refreshCloudArchives();
    } catch (err) {
      notify("error", `Không xóa được file trên Drive: ${String(err)}`);
    }
  };

  const handleRestoreDone = (res: RestoreResult) => {
    notify(
      "success",
      `Khôi phục xong: +${res.addedCount} mới, ~${res.overwrittenCount} ghi đè, =${res.skippedCount} bỏ qua.`,
    );
    void refresh();
  };

  const handleSaveSettings = (next: AppSettings) => {
    setSettings(next);
    localStorage.setItem(SETTINGS_KEY, JSON.stringify(next));
    notify("success", "Đã lưu cài đặt.");
  };

  return (
    <div className="flex h-screen w-screen overflow-hidden bg-[#0B0D12] text-slate-100">
      <Sidebar
        activeTab={activeTab}
        onTabChange={setActiveTab}
        running={overview?.running ?? null}
        conversationCount={overview?.conversations.length ?? 0}
        archiveCount={overview?.localArchives.length ?? 0}
        onRefresh={() => void refresh()}
        refreshing={refreshing}
      />

      <main className="flex-1 overflow-y-auto px-7 py-6">
        {!overview ? (
          <div className="flex h-full items-center justify-center text-[13.5px] text-slate-400">
            Đang đọc dữ liệu Antigravity App...
          </div>
        ) : activeTab === "dashboard" ? (
          <DashboardView
            overview={overview}
            cloudStatus={cloudStatus}
            cloudArchives={cloudArchives}
            cloudLoading={cloudLoading}
            onRefreshCloud={() => void refreshCloudArchives()}
            onOpenBackupModal={(ids, destination = "local") =>
              setBackupModalState({ ids, destination })
            }
            onOpenArchiveForRestore={(arch) => {
              setRestoreInitialArchive(arch.path);
              setActiveTab("restore");
            }}
            onDownloadAndRestoreCloud={(entry) => void handleDownloadAndRestoreCloud(entry)}
            onUploadLocalArchive={(arch) => void handleUploadLocalArchive(arch)}
            onDeleteArchive={(arch) => void handleDeleteArchive(arch)}
            onDeleteCloudArchive={(entry) => void handleDeleteCloudArchive(entry)}
            onOpenFolder={(p) => void api.openFolder(p)}
            onGoToConversations={() => setActiveTab("conversations")}
            onGoToSettings={() => setActiveTab("settings")}
          />
        ) : activeTab === "conversations" ? (
          <ConversationsView
            conversations={overview.conversations}
            onPreview={(conv) => setPreviewTarget({ conv })}
            onBackupSelected={(ids) =>
              setBackupModalState({ ids, destination: "local" })
            }
          />
        ) : activeTab === "restore" ? (
          <RestoreView
            localArchives={overview.localArchives}
            cloudStatus={cloudStatus}
            cloudArchives={cloudArchives}
            cloudLoading={cloudLoading}
            onRefreshCloud={() => void refreshCloudArchives()}
            initialArchivePath={restoreInitialArchive}
            running={overview.running}
            customDataDir={settings.customDataDir}
            customBackupDir={settings.customBackupDir}
            activeProgress={activeProgress}
            onResetProgress={() => setActiveProgress(null)}
            onPreviewArchiveConv={(archivePath, archivePassword, conv) =>
              setPreviewTarget({ conv, archivePath, archivePassword })
            }
            onRestoreDone={handleRestoreDone}
            onNotify={notify}
          />
        ) : (
          <SettingsView
            detectedPaths={overview.paths}
            settings={settings}
            cloudStatus={cloudStatus}
            onCloudStatusChange={handleCloudStatusChange}
            onSave={handleSaveSettings}
            onNotify={notify}
          />
        )}
      </main>

      {backupModalState && overview && (
        <BackupModal
          defaultBackupDir={overview.paths.defaultBackupDir}
          defaultProfile={settings.defaultProfile}
          defaultRetentionKeep={settings.defaultRetentionKeep}
          selectedIds={backupModalState.ids}
          totalCount={overview.conversations.length}
          initialDestination={backupModalState.destination}
          cloudStatus={cloudStatus}
          customDataDir={settings.customDataDir}
          customBackupDir={settings.customBackupDir}
          activeProgress={activeProgress}
          onResetProgress={() => setActiveProgress(null)}
          onCloudStatusChange={handleCloudStatusChange}
          onClose={() => setBackupModalState(null)}
          onSuccessLocal={handleBackupLocalSuccess}
          onSuccessCloud={handleBackupCloudSuccess}
          onError={(m) => notify("error", m)}
        />
      )}

      {previewTarget && (
        <ChatPreviewModal
          conversation={previewTarget.conv}
          archivePath={previewTarget.archivePath}
          archivePassword={previewTarget.archivePassword}
          customDataDir={settings.customDataDir}
          onClose={() => setPreviewTarget(null)}
          onNotify={notify}
        />
      )}

      {/* Toast stack & floating Cloud transfer progress */}
      <div className="pointer-events-none fixed right-5 bottom-5 z-50 flex w-full max-w-sm flex-col gap-2">
        {floatingBusy && !backupModalState && (
          <div className="pointer-events-auto shadow-2xl">
            <ProgressPanel
              progress={activeProgress}
              fallbackLabel={
                floatingBusy === "upload"
                  ? "Đang tải bản backup lên Google Drive..."
                  : "Đang tải bản backup từ Google Drive..."
              }
              accent="sky"
            />
          </div>
        )}
        {toasts.map((t) => (
          <div
            key={t.id}
            className={`pointer-events-auto flex items-start gap-2.5 rounded-xl border px-4 py-3 text-[12.5px] shadow-xl ${
              t.kind === "success"
                ? "border-emerald-500/30 bg-[#101B19] text-emerald-100"
                : "border-rose-500/35 bg-[#1D1115] text-rose-100"
            }`}
          >
            {t.kind === "success" ? (
              <CheckCircle2 size={16} className="mt-0.5 shrink-0 text-emerald-400" />
            ) : (
              <XCircle size={16} className="mt-0.5 shrink-0 text-rose-400" />
            )}
            <span className="flex-1 leading-snug">{t.message}</span>
            <button
              type="button"
              onClick={() => setToasts((prev) => prev.filter((item) => item.id !== t.id))}
              className="text-slate-400 hover:text-white"
            >
              <X size={14} />
            </button>
          </div>
        ))}
      </div>
    </div>
  );
}

export default App;
