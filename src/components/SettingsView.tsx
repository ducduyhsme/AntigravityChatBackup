import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, RotateCcw, Save } from "lucide-react";
import type { AntigravityPaths, AppSettings, BackupProfile } from "../types";

interface SettingsViewProps {
  detectedPaths: AntigravityPaths;
  settings: AppSettings;
  onSave: (next: AppSettings) => void;
}

export function SettingsView({ detectedPaths, settings, onSave }: SettingsViewProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);

  const pickDir = async (field: "customDataDir" | "customBackupDir") => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") {
      setDraft((prev) => ({ ...prev, [field]: picked }));
    }
  };

  return (
    <div className="mx-auto max-w-3xl space-y-5">
      <div className="card-surface space-y-5 p-6">
        <div>
          <h2 className="text-[16px] font-semibold text-slate-100">
            Cài đặt đường dẫn & Mặc định
          </h2>
          <p className="mt-0.5 text-[12.5px] text-slate-400">
            Ứng dụng chỉ thao tác trên dữ liệu Antigravity App, hoàn toàn tách biệt khỏi Antigravity IDE và CLI.
          </p>
        </div>

        <div className="space-y-4">
          <div>
            <label className="mb-1 block text-[12.5px] font-medium text-slate-300">
              Thư mục dữ liệu Antigravity App (để trống = tự nhận diện)
            </label>
            <div className="flex gap-2">
              <input
                type="text"
                value={draft.customDataDir}
                onChange={(e) => setDraft({ ...draft, customDataDir: e.target.value })}
                placeholder={detectedPaths.dataDir}
                className="min-w-0 flex-1 rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 font-mono text-[12px] text-slate-200 placeholder:text-slate-500 focus:border-indigo-400/60 focus:outline-none"
              />
              <button
                type="button"
                onClick={() => void pickDir("customDataDir")}
                className="flex items-center gap-1.5 rounded-xl border border-white/[0.09] bg-white/[0.04] px-3 py-2 text-[12.5px] text-slate-200 hover:bg-white/[0.08]"
              >
                <FolderOpen size={15} />
                <span>Chọn</span>
              </button>
            </div>
          </div>

          <div>
            <label className="mb-1 block text-[12.5px] font-medium text-slate-300">
              Thư mục lưu file Backup mặc định (để trống = tự nhận diện)
            </label>
            <div className="flex gap-2">
              <input
                type="text"
                value={draft.customBackupDir}
                onChange={(e) => setDraft({ ...draft, customBackupDir: e.target.value })}
                placeholder={detectedPaths.defaultBackupDir}
                className="min-w-0 flex-1 rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 font-mono text-[12px] text-slate-200 placeholder:text-slate-500 focus:border-indigo-400/60 focus:outline-none"
              />
              <button
                type="button"
                onClick={() => void pickDir("customBackupDir")}
                className="flex items-center gap-1.5 rounded-xl border border-white/[0.09] bg-white/[0.04] px-3 py-2 text-[12.5px] text-slate-200 hover:bg-white/[0.08]"
              >
                <FolderOpen size={15} />
                <span>Chọn</span>
              </button>
            </div>
          </div>

          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <div>
              <label className="mb-1 block text-[12.5px] font-medium text-slate-300">
                Profile sao lưu mặc định
              </label>
              <select
                value={draft.defaultProfile}
                onChange={(e) =>
                  setDraft({ ...draft, defaultProfile: e.target.value as BackupProfile })
                }
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-200 focus:outline-none"
              >
                <option value="lite">Lite (DB + Transcript + Markdown)</option>
                <option value="standard">Standard (Khuyên dùng - Đủ Brain)</option>
                <option value="full">Full (+ Scratch & Sidecar)</option>
              </select>
            </div>

            <div>
              <label className="mb-1 block text-[12.5px] font-medium text-slate-300">
                Số bản backup giữ lại mặc định (0 = không xóa)
              </label>
              <input
                type="number"
                min={0}
                max={100}
                value={draft.defaultRetentionKeep}
                onChange={(e) =>
                  setDraft({ ...draft, defaultRetentionKeep: Number(e.target.value) || 0 })
                }
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-200 focus:outline-none"
              />
            </div>
          </div>
        </div>

        <div className="flex items-center justify-between border-t border-white/[0.08] pt-4">
          <button
            type="button"
            onClick={() =>
              setDraft({
                customDataDir: "",
                customBackupDir: "",
                defaultProfile: "standard",
                defaultRetentionKeep: 10,
              })
            }
            className="flex items-center gap-1.5 rounded-xl border border-white/[0.08] px-3.5 py-2 text-[12.5px] text-slate-300 hover:bg-white/[0.05]"
          >
            <RotateCcw size={14} />
            <span>Khôi phục mặc định</span>
          </button>

          <button
            type="button"
            onClick={() => onSave(draft)}
            className="flex items-center gap-1.5 rounded-xl bg-indigo-500 px-4 py-2 text-[13px] font-semibold text-white hover:bg-indigo-400"
          >
            <Save size={15} />
            <span>Lưu cài đặt</span>
          </button>
        </div>
      </div>
    </div>
  );
}
