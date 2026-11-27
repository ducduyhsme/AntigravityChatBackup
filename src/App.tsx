import { useCallback, useEffect, useState } from "react";
import { CheckCircle2, X, XCircle } from "lucide-react";
import { api } from "./api";
import { BackupModal } from "./components/BackupModal";
import { ChatPreviewModal } from "./components/ChatPreviewModal";
import { ConversationsView } from "./components/ConversationsView";
import { DashboardView } from "./components/DashboardView";
import { RestoreView } from "./components/RestoreView";
import { SettingsView } from "./components/SettingsView";
import { type NavTab, Sidebar } from "./components/Sidebar";
import type {
  AppSettings,
  BackupResult,
  ConversationSummary,
  LocalArchiveEntry,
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
  const [refreshing, setRefreshing] = useState(false);

  const [backupModalIds, setBackupModalIds] = useState<string[] | null | undefined>(undefined);
  const [previewTarget, setPreviewTarget] = useState<{
    conv: ConversationSummary;
    archivePath?: string | null;
    archivePassword?: string | null;
  } | null>(null);
  const [restoreInitialArchive, setRestoreInitialArchive] = useState<string | null>(null);
  const [toasts, setToasts] = useState<Toast[]>([]);

  const notify = useCallback((kind: "success" | "error", message: string) => {
    const id = Date.now() + Math.random();
    setToasts((prev) => [...prev, { id, kind, message }]);
    setTimeout(() => {
      setToasts((prev) => prev.filter((t) => t.id !== id));
    }, 5500);
  }, []);

  const refresh = useCallback(async () => {
    setRefreshing(true);
    try {
      const res = await api.scanSystem(settings.customDataDir, settings.customBackupDir);
      setOverview(res);
    } catch (err) {
      notify("error", `Không thể quét dữ liệu Antigravity: ${String(err)}`);
    } finally {
      setRefreshing(false);
    }
  }, [settings.customDataDir, settings.customBackupDir, notify]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  const handleBackupSuccess = (res: BackupResult) => {
    setBackupModalIds(undefined);
    notify(
      "success",
      `Đã tạo bản backup (${res.conversationCount} cuộc trò chuyện, ${formatBytes(res.archiveSizeBytes)}).`,
    );
    void refresh();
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
            onOpenBackupModal={(ids) => setBackupModalIds(ids)}
            onOpenArchiveForRestore={(arch) => {
              setRestoreInitialArchive(arch.path);
              setActiveTab("restore");
            }}
            onDeleteArchive={(arch) => void handleDeleteArchive(arch)}
            onOpenFolder={(p) => void api.openFolder(p)}
            onGoToConversations={() => setActiveTab("conversations")}
          />
        ) : activeTab === "conversations" ? (
          <ConversationsView
            conversations={overview.conversations}
            onPreview={(conv) => setPreviewTarget({ conv })}
            onBackupSelected={(ids) => setBackupModalIds(ids)}
          />
        ) : activeTab === "restore" ? (
          <RestoreView
            localArchives={overview.localArchives}
            initialArchivePath={restoreInitialArchive}
            running={overview.running}
            customDataDir={settings.customDataDir}
            customBackupDir={settings.customBackupDir}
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
            onSave={handleSaveSettings}
          />
        )}
      </main>

      {backupModalIds !== undefined && overview && (
        <BackupModal
          defaultBackupDir={overview.paths.defaultBackupDir}
          defaultProfile={settings.defaultProfile}
          defaultRetentionKeep={settings.defaultRetentionKeep}
          selectedIds={backupModalIds}
          totalCount={overview.conversations.length}
          customDataDir={settings.customDataDir}
          customBackupDir={settings.customBackupDir}
          onClose={() => setBackupModalIds(undefined)}
          onSuccess={handleBackupSuccess}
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

      {/* Toast stack */}
      <div className="pointer-events-none fixed right-5 bottom-5 z-50 flex max-w-sm flex-col gap-2">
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
