import { useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Lock, ShieldCheck, X } from "lucide-react";
import { api } from "../api";
import type { BackupProfile, BackupResult } from "../types";
import { defaultArchiveFilename, joinArchivePath } from "../utils";

interface BackupModalProps {
  defaultBackupDir: string;
  defaultProfile: BackupProfile;
  defaultRetentionKeep: number;
  selectedIds: string[] | null;
  totalCount: number;
  customDataDir?: string;
  customBackupDir?: string;
  onClose: () => void;
  onSuccess: (res: BackupResult) => void;
  onError: (msg: string) => void;
}

export function BackupModal({
  defaultBackupDir,
  defaultProfile,
  defaultRetentionKeep,
  selectedIds,
  totalCount,
  customDataDir,
  customBackupDir,
  onClose,
  onSuccess,
  onError,
}: BackupModalProps) {
  const [outputPath, setOutputPath] = useState(() =>
    joinArchivePath(defaultBackupDir, defaultArchiveFilename()),
  );
  const [profile, setProfile] = useState<BackupProfile>(defaultProfile);
  const [includeUiLayout, setIncludeUiLayout] = useState(true);
  const [useEncryption, setUseEncryption] = useState(false);
  const [password, setPassword] = useState("");
  const [retentionKeep, setRetentionKeep] = useState<number>(defaultRetentionKeep);
  const [note, setNote] = useState("");
  const [running, setRunning] = useState(false);

  const chooseSavePath = async () => {
    const picked = await save({
      defaultPath: outputPath,
      filters: [{ name: "Antigravity Backup", extensions: ["agybak"] }],
    });
    if (picked) setOutputPath(picked);
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (useEncryption && password.trim().length < 4) {
      onError("Mật khẩu mã hóa cần tối thiểu 4 ký tự.");
      return;
    }
    setRunning(true);
    try {
      const res = await api.createBackup(
        {
          outputPath,
          profile,
          selectedIds,
          includeUiLayout,
          password: useEncryption ? password : null,
          retentionKeep: retentionKeep > 0 ? retentionKeep : null,
          note: note.trim() || null,
        },
        customDataDir,
        customBackupDir,
      );
      onSuccess(res);
    } catch (err) {
      onError(String(err));
    } finally {
      setRunning(false);
    }
  };

  const scopeLabel =
    selectedIds && selectedIds.length > 0
      ? `${selectedIds.length} cuộc trò chuyện đã chọn`
      : `Toàn bộ ${totalCount} cuộc trò chuyện (Antigravity App)`;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4">
      <div className="card-elevated w-full max-w-xl overflow-hidden shadow-2xl">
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
          {/* Output path */}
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

          {/* Profile */}
          <div>
            <label className="mb-1.5 block text-[12.5px] font-medium text-slate-300">
              Mức độ sao lưu
            </label>
            <div className="grid grid-cols-3 gap-2.5">
              {(
                [
                  {
                    id: "lite",
                    title: "Lite",
                    desc: "DB + Transcript + Markdown",
                  },
                  {
                    id: "standard",
                    title: "Standard",
                    desc: "Đủ DB + Toàn bộ Brain",
                  },
                  {
                    id: "full",
                    title: "Full",
                    desc: "+ Scratch & Sidecar",
                  },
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
                Giữ tối đa (0 = tất cả)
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
                disabled={running}
                className="rounded-xl bg-indigo-500 px-4 py-2 text-[13px] font-semibold text-white hover:bg-indigo-400 disabled:opacity-50"
              >
                {running ? "Đang sao lưu..." : "Bắt đầu Backup"}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
}
