import { useState } from "react";
import { open, save } from "@tauri-apps/plugin-dialog";
import {
  CheckCircle2,
  Cloud,
  FileJson,
  FolderOpen,
  HardDrive,
  Lock,
  LogIn,
  ShieldCheck,
  UploadCloud,
  X,
} from "lucide-react";
import { api } from "../api";
import type {
  BackupAndUploadResult,
  BackupDestination,
  BackupProfile,
  BackupResult,
  CloudStatus,
  OperationProgress,
} from "../types";
import { ProgressPanel } from "./ProgressPanel";
import { defaultArchiveFilename, joinArchivePath } from "../utils";

interface BackupModalProps {
  defaultBackupDir: string;
  defaultProfile: BackupProfile;
  defaultRetentionKeep: number;
  selectedIds: string[] | null;
  totalCount: number;
  initialDestination?: BackupDestination;
  cloudStatus: CloudStatus | null;
  customDataDir?: string;
  customBackupDir?: string;
  activeProgress: OperationProgress | null;
  onResetProgress: () => void;
  onCloudStatusChange: (next: CloudStatus) => void;
  onClose: () => void;
  onSuccessLocal: (res: BackupResult) => void;
  onSuccessCloud: (res: BackupAndUploadResult) => void;
  onError: (msg: string) => void;
}

export function BackupModal({
  defaultBackupDir,
  defaultProfile,
  defaultRetentionKeep,
  selectedIds,
  totalCount,
  initialDestination = "local",
  cloudStatus,
  customDataDir,
  customBackupDir,
  activeProgress,
  onResetProgress,
  onCloudStatusChange,
  onClose,
  onSuccessLocal,
  onSuccessCloud,
  onError,
}: BackupModalProps) {
  const [destination, setDestination] = useState<BackupDestination>(initialDestination);
  const [outputPath, setOutputPath] = useState(() =>
    joinArchivePath(defaultBackupDir, defaultArchiveFilename()),
  );
  const [profile, setProfile] = useState<BackupProfile>(defaultProfile);
  const [includeUiLayout, setIncludeUiLayout] = useState(true);
  const [useEncryption, setUseEncryption] = useState(false);
  const [password, setPassword] = useState("");
  const [retentionKeep, setRetentionKeep] = useState<number>(defaultRetentionKeep);
  const [keepLocalCopy, setKeepLocalCopy] = useState(true);
  const [note, setNote] = useState("");
  const [running, setRunning] = useState(false);

  const [showManualClient, setShowManualClient] = useState(false);
  const [manualClientId, setManualClientId] = useState("");
  const [manualClientSecret, setManualClientSecret] = useState("");
  const [authBusy, setAuthBusy] = useState(false);

  const chooseSavePath = async () => {
    const picked = await save({
      defaultPath: outputPath,
      filters: [{ name: "Antigravity Backup", extensions: ["agybak"] }],
    });
    if (picked) setOutputPath(picked);
  };

  const handleImportClientJson = async () => {
    const picked = await open({
      multiple: false,
      filters: [{ name: "Google OAuth JSON", extensions: ["json"] }],
    });
    if (typeof picked !== "string") return;
    setAuthBusy(true);
    try {
      const next = await api.cloudImportClientJson(picked);
      onCloudStatusChange(next);
    } catch (err) {
      onError(String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const handleSaveManualClient = async () => {
    setAuthBusy(true);
    try {
      const next = await api.cloudSaveOAuthClient(manualClientId, manualClientSecret);
      onCloudStatusChange(next);
      setShowManualClient(false);
    } catch (err) {
      onError(String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const handleGoogleLogin = async () => {
    setAuthBusy(true);
    try {
      const next = await api.cloudLogin(
        manualClientId.trim() || null,
        manualClientSecret.trim() || null,
      );
      onCloudStatusChange(next);
    } catch (err) {
      onError(String(err));
    } finally {
      setAuthBusy(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (useEncryption && password.trim().length < 4) {
      onError("Mật khẩu mã hóa cần tối thiểu 4 ký tự.");
      return;
    }
    if (destination === "cloud" && !cloudStatus?.connected) {
      onError("Vui lòng đăng nhập và cấp quyền Google Drive trước khi Backup & Upload.");
      return;
    }

    onResetProgress();
    setRunning(true);
    try {
      const opts = {
        outputPath,
        profile,
        selectedIds,
        includeUiLayout,
        password: useEncryption ? password : null,
        retentionKeep: retentionKeep > 0 ? retentionKeep : null,
        note: note.trim() || null,
      };
      if (destination === "local") {
        const res = await api.createBackup(opts, customDataDir, customBackupDir);
        onSuccessLocal(res);
      } else {
        const res = await api.cloudBackupAndUpload(
          opts,
          keepLocalCopy,
          customDataDir,
          customBackupDir,
        );
        onSuccessCloud(res);
      }
    } catch (err) {
      onError(String(err));
    } finally {
      setRunning(false);
      onResetProgress();
    }
  };

  const scopeLabel =
    selectedIds && selectedIds.length > 0
      ? `${selectedIds.length} cuộc trò chuyện đã chọn`
      : `Toàn bộ ${totalCount} cuộc trò chuyện (Antigravity App)`;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
      <div className="card-elevated max-h-[92vh] w-full max-w-xl overflow-y-auto shadow-2xl">
        <div className="flex items-center justify-between border-b border-white/[0.08] px-6 py-4">
          <div>
            <h3 className="text-[16px] font-semibold text-slate-100">
              Tạo bản Backup Antigravity App
            </h3>
            <p className="mt-0.5 text-[12px] text-slate-400">Phạm vi: {scopeLabel}</p>
          </div>
          <button
            type="button"
            onClick={onClose}
            disabled={running}
            className="rounded-lg p-1.5 text-slate-400 hover:bg-white/[0.08] hover:text-white"
          >
            <X size={18} />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="space-y-4 px-6 py-5">
          {/* Destination Mode: Local vs Cloud */}
          <div>
            <label className="mb-1.5 block text-[12.5px] font-medium text-slate-300">
              Kiểu sao lưu
            </label>
            <div className="grid grid-cols-2 gap-2.5">
              <button
                type="button"
                onClick={() => setDestination("local")}
                className={`flex items-center gap-3 rounded-xl border p-3 text-left transition-colors ${
                  destination === "local"
                    ? "border-indigo-400/60 bg-indigo-500/15 text-slate-100"
                    : "border-white/[0.08] bg-[#0F131D] text-slate-400 hover:border-white/[0.15]"
                }`}
              >
                <HardDrive
                  size={18}
                  className={destination === "local" ? "text-indigo-300" : "text-slate-500"}
                />
                <div>
                  <div className="text-[13px] font-semibold">Local</div>
                  <div className="text-[11px] text-slate-400">Lưu file .agybak trên máy</div>
                </div>
              </button>

              <button
                type="button"
                onClick={() => setDestination("cloud")}
                className={`flex items-center gap-3 rounded-xl border p-3 text-left transition-colors ${
                  destination === "cloud"
                    ? "border-sky-400/60 bg-sky-500/15 text-slate-100"
                    : "border-white/[0.08] bg-[#0F131D] text-slate-400 hover:border-white/[0.15]"
                }`}
              >
                <Cloud
                  size={18}
                  className={destination === "cloud" ? "text-sky-300" : "text-slate-500"}
                />
                <div>
                  <div className="text-[13px] font-semibold">Cloud (Google Drive)</div>
                  <div className="text-[11px] text-slate-400">Tự động Backup & Upload</div>
                </div>
              </button>
            </div>
          </div>

          {/* Local path OR Cloud auth card */}
          {destination === "local" ? (
            <div>
              <label className="mb-1.5 block text-[12.5px] font-medium text-slate-300">
                Đường dẫn lưu file <code>.agybak</code>
              </label>
              <div className="flex gap-2">
                <input
                  type="text"
                  value={outputPath}
                  onChange={(e) => setOutputPath(e.target.value)}
                  required
                  className="min-w-0 flex-1 rounded-xl border border-white/[0.09] bg-[#0B0E16] px-3 py-2 font-mono text-[12px] text-slate-200 focus:border-indigo-400/60 focus:outline-none"
                />
                <button
                  type="button"
                  onClick={chooseSavePath}
                  className="flex shrink-0 items-center gap-1.5 rounded-xl border border-white/[0.09] bg-white/[0.04] px-3 py-2 text-[12.5px] font-medium text-slate-200 hover:bg-white/[0.08]"
                >
                  <FolderOpen size={15} />
                  <span>Chọn</span>
                </button>
              </div>
            </div>
          ) : (
            <div className="space-y-3 rounded-xl border border-sky-500/25 bg-sky-500/[0.06] p-4">
              {cloudStatus?.connected ? (
                <div className="space-y-2.5">
                  <div className="flex items-center justify-between gap-2">
                    <div className="flex items-center gap-2 text-[13px] font-medium text-emerald-200">
                      <CheckCircle2 size={16} className="shrink-0 text-emerald-400" />
                      <span>
                        Đã kết nối Google Drive:{" "}
                        <strong>{cloudStatus.userEmail || "Đã cấp quyền"}</strong>
                      </span>
                    </div>
                    <button
                      type="button"
                      disabled={authBusy}
                      onClick={() => void handleGoogleLogin()}
                      className="text-[11.5px] font-medium text-sky-300 hover:text-sky-200"
                    >
                      Đổi tài khoản
                    </button>
                  </div>
                  <p className="text-[11.5px] text-slate-400">
                    Token đã được lưu cục bộ — các lần sau không cần đăng nhập lại. File sẽ tự động tải lên thư mục <strong>Antigravity Backups</strong> trên Google Drive.
                  </p>
                  <label className="flex cursor-pointer items-center gap-2 text-[12.5px] text-slate-200">
                    <input
                      type="checkbox"
                      checked={keepLocalCopy}
                      onChange={(e) => setKeepLocalCopy(e.target.checked)}
                      className="h-4 w-4 rounded accent-sky-500"
                    />
                    <span>Giữ thêm 1 bản sao trên máy (Local) sau khi upload</span>
                  </label>
                </div>
              ) : (
                <div className="space-y-3">
                  <div>
                    <div className="text-[13px] font-semibold text-slate-100">
                      Kết nối tài khoản Google Drive (chỉ cần 1 lần đầu)
                    </div>
                    <p className="mt-0.5 text-[11.5px] leading-relaxed text-slate-400">
                      Cấp quyền vào Google Drive (<code>drive.file</code>). App sẽ tự lưu refresh token để lần sau ấn <strong>Backup & Upload</strong> chạy tự động hoàn toàn.
                    </p>
                  </div>

                  {!cloudStatus?.hasOauthClient && (
                    <div className="space-y-2 rounded-lg border border-amber-500/30 bg-amber-500/10 p-3">
                      <div className="text-[12px] font-medium text-amber-200">
                        Chưa có Google OAuth Client ID
                      </div>
                      <div className="flex flex-wrap gap-2">
                        <button
                          type="button"
                          disabled={authBusy}
                          onClick={() => void handleImportClientJson()}
                          className="flex items-center gap-1.5 rounded-lg border border-white/[0.12] bg-white/[0.06] px-2.5 py-1.5 text-[12px] font-medium text-slate-100 hover:bg-white/[0.1]"
                        >
                          <FileJson size={14} />
                          <span>Import client_secret.json</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => setShowManualClient((v) => !v)}
                          className="rounded-lg border border-white/[0.1] px-2.5 py-1.5 text-[12px] text-slate-300 hover:bg-white/[0.05]"
                        >
                          {showManualClient ? "Ẩn nhập tay" : "Nhập Client ID tay"}
                        </button>
                      </div>
                      {showManualClient && (
                        <div className="space-y-2 pt-1">
                          <input
                            type="text"
                            value={manualClientId}
                            onChange={(e) => setManualClientId(e.target.value)}
                            placeholder="Google OAuth Client ID..."
                            className="w-full rounded-lg border border-white/[0.1] bg-[#0B0E16] px-2.5 py-1.5 font-mono text-[11.5px] text-slate-100"
                          />
                          <div className="flex gap-2">
                            <input
                              type="password"
                              value={manualClientSecret}
                              onChange={(e) => setManualClientSecret(e.target.value)}
                              placeholder="Client Secret (nếu có)..."
                              className="min-w-0 flex-1 rounded-lg border border-white/[0.1] bg-[#0B0E16] px-2.5 py-1.5 font-mono text-[11.5px] text-slate-100"
                            />
                            <button
                              type="button"
                              disabled={authBusy || !manualClientId.trim()}
                              onClick={() => void handleSaveManualClient()}
                              className="rounded-lg bg-white/10 px-3 py-1.5 text-[12px] font-medium text-white hover:bg-white/20 disabled:opacity-50"
                            >
                              Lưu
                            </button>
                          </div>
                        </div>
                      )}
                    </div>
                  )}

                  <button
                    type="button"
                    disabled={authBusy || !cloudStatus?.hasOauthClient}
                    onClick={() => void handleGoogleLogin()}
                    className="flex w-full items-center justify-center gap-2 rounded-xl bg-sky-500 px-4 py-2.5 text-[13px] font-semibold text-slate-950 transition-colors hover:bg-sky-400 disabled:cursor-not-allowed disabled:opacity-45"
                  >
                    <LogIn size={16} strokeWidth={2} />
                    <span>
                      {authBusy
                        ? "Đang chờ xác nhận trên trình duyệt..."
                        : "Đăng nhập Google & Cấp quyền Drive"}
                    </span>
                  </button>
                </div>
              )}
            </div>
          )}

          {/* Profile */}
          <div>
            <label className="mb-1.5 block text-[12.5px] font-medium text-slate-300">
              Mức độ sao lưu
            </label>
            <div className="grid grid-cols-3 gap-2.5">
              {(
                [
                  { id: "lite", title: "Lite", desc: "DB + Transcript + Markdown" },
                  { id: "standard", title: "Standard", desc: "Đủ DB + Toàn bộ Brain" },
                  { id: "full", title: "Full", desc: "+ Scratch & Sidecar" },
                ] as const
              ).map((opt) => {
                const active = profile === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => setProfile(opt.id)}
                    className={`rounded-xl border p-3 text-left transition-colors ${
                      active
                        ? "border-indigo-400/60 bg-indigo-500/15 text-slate-100"
                        : "border-white/[0.08] bg-[#0F131D] text-slate-400 hover:border-white/[0.15]"
                    }`}
                  >
                    <div className="text-[13px] font-semibold">{opt.title}</div>
                    <div className="mt-0.5 text-[11px] leading-snug text-slate-400">
                      {opt.desc}
                    </div>
                  </button>
                );
              })}
            </div>
          </div>

          {/* Options */}
          <div className="space-y-2.5 rounded-xl border border-white/[0.07] bg-[#0F131D] p-3.5">
            <label className="flex cursor-pointer items-start gap-2.5">
              <input
                type="checkbox"
                checked={includeUiLayout}
                onChange={(e) => setIncludeUiLayout(e.target.checked)}
                className="mt-0.5 h-4 w-4 rounded accent-indigo-500"
              />
              <div>
                <div className="text-[13px] font-medium text-slate-200">
                  Kèm bố cục UI Antigravity (<code>app_storage.json</code>)
                </div>
                <div className="text-[11.5px] text-slate-400">
                  Tự động loại bỏ token đăng nhập và secret trước khi đóng gói.
                </div>
              </div>
            </label>

            <label className="flex cursor-pointer items-start gap-2.5">
              <input
                type="checkbox"
                checked={useEncryption}
                onChange={(e) => setUseEncryption(e.target.checked)}
                className="mt-0.5 h-4 w-4 rounded accent-indigo-500"
              />
              <div className="flex-1">
                <div className="flex items-center gap-1.5 text-[13px] font-medium text-slate-200">
                  <Lock size={13} className="text-amber-400" />
                  <span>Mã hóa mật khẩu (AES-256-GCM + Argon2id)</span>
                </div>
                {useEncryption && (
                  <input
                    type="password"
                    value={password}
                    onChange={(e) => setPassword(e.target.value)}
                    placeholder="Nhập mật khẩu bảo vệ file backup..."
                    className="mt-2 w-full rounded-lg border border-white/[0.1] bg-[#090C12] px-3 py-1.5 text-[12.5px] text-slate-100 focus:border-indigo-400/60 focus:outline-none"
                  />
                )}
              </div>
            </label>
          </div>

          {/* Retention & Note */}
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-3">
            <div>
              <label className="mb-1 block text-[12px] font-medium text-slate-400">
                Giữ bản Local cũ (0 = tất cả)
              </label>
              <input
                type="number"
                min={0}
                max={100}
                value={retentionKeep}
                onChange={(e) => setRetentionKeep(Number(e.target.value) || 0)}
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-100 focus:border-indigo-400/60 focus:outline-none"
              />
            </div>
            <div className="sm:col-span-2">
              <label className="mb-1 block text-[12px] font-medium text-slate-400">
                Ghi chú (tùy chọn)
              </label>
              <input
                type="text"
                value={note}
                onChange={(e) => setNote(e.target.value)}
                placeholder="VD: Trước khi nâng cấp hoặc chuyển sang Linux"
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-100 placeholder:text-slate-500 focus:border-indigo-400/60 focus:outline-none"
              />
            </div>
          </div>

          {running && (
            <ProgressPanel
              progress={activeProgress}
              fallbackLabel={
                destination === "cloud"
                  ? "Đang chuẩn bị tạo backup & tải lên Google Drive..."
                  : "Đang chuẩn bị tạo bản backup..."
              }
              accent={destination === "cloud" ? "sky" : "indigo"}
            />
          )}

          <div className="flex items-center justify-between border-t border-white/[0.08] pt-4">
            <span className="flex items-center gap-1.5 text-[12px] text-emerald-300">
              <ShieldCheck size={14} />
              SQLite WAL Online Backup
            </span>
            <div className="flex items-center gap-2">
              <button
                type="button"
                onClick={onClose}
                disabled={running}
                className="rounded-xl border border-white/[0.08] px-4 py-2 text-[13px] font-medium text-slate-300 hover:bg-white/[0.05]"
              >
                Hủy
              </button>
              <button
                type="submit"
                disabled={running || (destination === "cloud" && !cloudStatus?.connected)}
                className={`flex items-center gap-2 rounded-xl px-4 py-2 text-[13px] font-semibold transition-colors disabled:cursor-not-allowed disabled:opacity-45 ${
                  destination === "cloud"
                    ? "bg-sky-500 text-slate-950 hover:bg-sky-400"
                    : "bg-indigo-500 text-white hover:bg-indigo-400"
                }`}
              >
                {destination === "cloud" && <UploadCloud size={15} strokeWidth={2.1} />}
                <span className="tabular-nums">
                  {running
                    ? destination === "cloud"
                      ? `Đang Backup & Upload (${Math.round(activeProgress?.percent ?? 0)}%)`
                      : `Đang sao lưu (${Math.round(activeProgress?.percent ?? 0)}%)`
                    : destination === "cloud"
                      ? "Backup & Upload"
                      : "Bắt đầu Backup"}
                </span>
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
