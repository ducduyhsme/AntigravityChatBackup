import { useState } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import {
  CheckCircle2,
  Cloud,
  FileJson,
  FolderOpen,
  LogIn,
  LogOut,
  RotateCcw,
  Save,
} from "lucide-react";
import { api } from "../api";
import type { AntigravityPaths, AppSettings, BackupProfile, CloudStatus } from "../types";

interface SettingsViewProps {
  detectedPaths: AntigravityPaths;
  settings: AppSettings;
  cloudStatus: CloudStatus | null;
  onCloudStatusChange: (next: CloudStatus) => void;
  onSave: (next: AppSettings) => void;
  onNotify: (kind: "success" | "error", msg: string) => void;
}

export function SettingsView({
  detectedPaths,
  settings,
  cloudStatus,
  onCloudStatusChange,
  onSave,
  onNotify,
}: SettingsViewProps) {
  const [draft, setDraft] = useState<AppSettings>(settings);
  const [clientId, setClientId] = useState("");
  const [clientSecret, setClientSecret] = useState("");
  const [cloudBusy, setCloudBusy] = useState(false);

  const pickDir = async (field: "customDataDir" | "customBackupDir") => {
    const picked = await open({ directory: true, multiple: false });
    if (typeof picked === "string") {
      setDraft((prev) => ({ ...prev, [field]: picked }));
    }
  };

  const handleImportJson = async () => {
    const picked = await open({
      multiple: false,
      filters: [{ name: "Google OAuth JSON", extensions: ["json"] }],
    });
    if (typeof picked !== "string") return;
    setCloudBusy(true);
    try {
      const next = await api.cloudImportClientJson(picked);
      onCloudStatusChange(next);
      onNotify("success", "Đã import Google OAuth Client thành công.");
    } catch (err) {
      onNotify("error", String(err));
    } finally {
      setCloudBusy(false);
    }
  };

  const handleSaveClient = async () => {
    setCloudBusy(true);
    try {
      const next = await api.cloudSaveOAuthClient(clientId, clientSecret);
      onCloudStatusChange(next);
      setClientId("");
      setClientSecret("");
      onNotify("success", "Đã lưu Google OAuth Client ID/Secret.");
    } catch (err) {
      onNotify("error", String(err));
    } finally {
      setCloudBusy(false);
    }
  };

  const handleLogin = async () => {
    setCloudBusy(true);
    try {
      const next = await api.cloudLogin(
        clientId.trim() || null,
        clientSecret.trim() || null,
      );
      onCloudStatusChange(next);
      onNotify(
        "success",
        `Đã kết nối Google Drive (${next.userEmail || "Thành công"}).`,
      );
    } catch (err) {
      onNotify("error", String(err));
    } finally {
      setCloudBusy(false);
    }
  };

  const handleLogout = async () => {
    setCloudBusy(true);
    try {
      const next = await api.cloudLogout();
      onCloudStatusChange(next);
      onNotify("success", "Đã đăng xuất khỏi Google Drive.");
    } catch (err) {
      onNotify("error", String(err));
    } finally {
      setCloudBusy(false);
    }
  };

  return (
    <div className="mx-auto max-w-3xl space-y-5">
      {/* Cloud / Google Drive section */}
      <div className="card-surface space-y-4 p-6">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div>
            <div className="flex items-center gap-2">
              <Cloud size={18} className="text-sky-400" />
              <h2 className="text-[16px] font-semibold text-slate-100">
                Google Drive Cloud (OAuth 2.0)
              </h2>
            </div>
            <p className="mt-1 text-[12.5px] text-slate-400">
              Đăng nhập & cấp quyền 1 lần duy nhất. Token được lưu an toàn tại{" "}
              <code className="font-mono text-slate-300">
                {cloudStatus?.authFilePath || "cloud_auth.json"}
              </code>
              .
            </p>
          </div>

          {cloudStatus?.connected ? (
            <span className="inline-flex items-center gap-1.5 rounded-lg border border-emerald-500/30 bg-emerald-500/15 px-3 py-1 text-[12px] font-semibold text-emerald-300">
              <CheckCircle2 size={14} />
              {cloudStatus.userEmail || "Đã kết nối"}
            </span>
          ) : (
            <span className="rounded-lg border border-white/[0.08] bg-white/[0.04] px-3 py-1 text-[12px] text-slate-400">
              Chưa đăng nhập
            </span>
          )}
        </div>

        <div className="rounded-xl border border-white/[0.07] bg-[#0E121B] p-4 space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[12.5px]">
            <span className="text-slate-300">
              OAuth Client:{" "}
              <code className="font-mono text-slate-100">
                {cloudStatus?.clientIdPreview || "Chưa cấu hình"}
              </code>
            </span>
            <button
              type="button"
              disabled={cloudBusy}
              onClick={() => void handleImportJson()}
              className="flex items-center gap-1.5 rounded-lg border border-white/[0.1] bg-white/[0.05] px-3 py-1.5 text-[12px] font-medium text-slate-200 hover:bg-white/[0.09]"
            >
              <FileJson size={14} />
              <span>Import client_secret.json</span>
            </button>
          </div>

          <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
            <input
              type="text"
              value={clientId}
              onChange={(e) => setClientId(e.target.value)}
              placeholder="Cập nhật Client ID (tùy chọn)..."
              className="rounded-xl border border-white/[0.08] bg-[#090C12] px-3 py-2 font-mono text-[12px] text-slate-200 placeholder:text-slate-500 focus:border-sky-400/60 focus:outline-none"
            />
            <div className="flex gap-2">
              <input
                type="password"
                value={clientSecret}
                onChange={(e) => setClientSecret(e.target.value)}
                placeholder="Client Secret (tùy chọn)..."
                className="min-w-0 flex-1 rounded-xl border border-white/[0.08] bg-[#090C12] px-3 py-2 font-mono text-[12px] text-slate-200 placeholder:text-slate-500 focus:border-sky-400/60 focus:outline-none"
              />
              <button
                type="button"
                disabled={cloudBusy || !clientId.trim()}
                onClick={() => void handleSaveClient()}
                className="rounded-xl border border-white/[0.1] bg-white/[0.06] px-3 py-2 text-[12px] font-medium text-slate-200 hover:bg-white/[0.1] disabled:opacity-45"
              >
                Lưu
              </button>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2 pt-1">
            <button
              type="button"
              disabled={cloudBusy || (!cloudStatus?.hasOauthClient && !clientId.trim())}
              onClick={() => void handleLogin()}
              className="flex items-center gap-2 rounded-xl bg-sky-500 px-4 py-2 text-[13px] font-semibold text-slate-950 hover:bg-sky-400 disabled:cursor-not-allowed disabled:opacity-45"
            >
              <LogIn size={15} />
              <span>
                {cloudBusy
                  ? "Đang chờ xác nhận..."
                  : cloudStatus?.connected
                    ? "Đăng nhập lại / Đổi tài khoản Google"
                    : "Đăng nhập Google & Cấp quyền Drive"}
              </span>
            </button>

            {cloudStatus?.connected && (
              <button
                type="button"
                disabled={cloudBusy}
                onClick={() => void handleLogout()}
                className="flex items-center gap-1.5 rounded-xl border border-rose-500/30 bg-rose-500/10 px-3.5 py-2 text-[12.5px] font-medium text-rose-200 hover:bg-rose-500/20"
              >
                <LogOut size={14} />
                <span>Đăng xuất</span>
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Local paths & defaults */}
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
                Giữ tối đa bản Local cũ (0 = giữ tất cả)
              </label>
              <input
                type="number"
                min={0}
                max={100}
                value={draft.defaultRetentionKeep}
                onChange={(e) =>
                  setDraft({ ...draft, defaultRetentionKeep: Number(e.target.value) || 0 })
                }
                className="w-full rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-100 focus:outline-none"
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
