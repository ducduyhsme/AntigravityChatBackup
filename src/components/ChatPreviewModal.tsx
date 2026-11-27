import { useEffect, useState } from "react";
import { save } from "@tauri-apps/plugin-dialog";
import {
  Bot,
  ChevronDown,
  ChevronRight,
  Download,
  FileText,
  User,
  Wrench,
  X,
} from "lucide-react";
import { api } from "../api";
import type { ConversationPreview, ConversationSummary, ExportFormat } from "../types";
import { formatBytes, formatDateTime } from "../utils";

interface ChatPreviewModalProps {
  conversation: ConversationSummary;
  archivePath?: string | null;
  archivePassword?: string | null;
  customDataDir?: string;
  onClose: () => void;
  onNotify: (kind: "success" | "error", message: string) => void;
}

export function ChatPreviewModal({
  conversation,
  archivePath,
  archivePassword,
  customDataDir,
  onClose,
  onNotify,
}: ChatPreviewModalProps) {
  const [preview, setPreview] = useState<ConversationPreview | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [openThinking, setOpenThinking] = useState<Record<number, boolean>>({});

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    setError(null);
    const req = archivePath
      ? api.previewArchiveConversation(
          archivePath,
          conversation.conversationId,
          archivePassword,
        )
      : api.previewLiveConversation(conversation.conversationId, customDataDir);

    req
      .then((res) => {
        if (!cancelled) setPreview(res);
      })
      .catch((err) => {
        if (!cancelled) setError(String(err));
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [conversation.conversationId, archivePath, archivePassword, customDataDir]);

  const handleExport = async (format: ExportFormat) => {
    try {
      const ext = format === "markdown" ? "md" : "json";
      const safeName = (conversation.title || conversation.conversationId)
        .replace(/[<>:"/\\|?*]+/g, "_")
        .slice(0, 48);
      const outPath = await save({
        defaultPath: `${safeName}.${ext}`,
        filters: [{ name: format.toUpperCase(), extensions: [ext] }],
      });
      if (!outPath) return;
      await api.exportConversation({
        customDataDir,
        archivePath,
        password: archivePassword,
        conversationId: conversation.conversationId,
        format,
        outputFile: outPath,
      });
      onNotify("success", `Đã xuất hội thoại ra ${outPath}`);
    } catch (err) {
      onNotify("error", `Lỗi xuất file: ${String(err)}`);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 p-4 sm:p-6">
      <div className="card-elevated flex h-[86vh] w-full max-w-4xl flex-col overflow-hidden shadow-2xl">
        {/* Header */}
        <div className="flex items-start justify-between gap-4 border-b border-white/[0.08] px-6 py-4">
          <div className="min-w-0">
            <h3 className="truncate text-[16px] font-semibold text-slate-100">
              {conversation.title || "(Chưa đặt tiêu đề)"}
            </h3>
            <div className="mt-1 flex flex-wrap items-center gap-x-3 gap-y-1 text-[12px] text-slate-400">
              <code className="font-mono text-slate-300">{conversation.conversationId}</code>
              <span>•</span>
              <span>{formatDateTime(conversation.lastModifiedTime)}</span>
              {preview && (
                <>
                  <span>•</span>
                  <span className="rounded bg-white/[0.06] px-1.5 py-0.5 text-[11px] text-slate-300">
                    Nguồn: {preview.sourceKind}
                  </span>
                </>
              )}
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-2">
            <button
              type="button"
              onClick={() => handleExport("markdown")}
              className="flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.04] px-2.5 py-1.5 text-[12px] font-medium text-slate-200 hover:bg-white/[0.09]"
            >
              <Download size={13} />
              <span>Markdown</span>
            </button>
            <button
              type="button"
              onClick={() => handleExport("json")}
              className="flex items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.04] px-2.5 py-1.5 text-[12px] font-medium text-slate-200 hover:bg-white/[0.09]"
            >
              <Download size={13} />
              <span>JSON</span>
            </button>
            <button
              type="button"
              onClick={onClose}
              className="rounded-lg p-1.5 text-slate-400 hover:bg-white/[0.08] hover:text-white"
            >
              <X size={18} />
            </button>
          </div>
        </div>

        {/* Body */}
        <div className="flex-1 space-y-4 overflow-y-auto px-6 py-5">
          {loading ? (
            <div className="py-16 text-center text-[13px] text-slate-400">
              Đang tải nội dung hội thoại...
            </div>
          ) : error ? (
            <div className="rounded-xl border border-rose-500/30 bg-rose-500/10 p-4 text-[13px] text-rose-200">
              {error}
            </div>
          ) : preview && preview.messages.length === 0 ? (
            <div className="py-16 text-center text-[13px] text-slate-400">
              Không có tin nhắn văn bản nào để hiển thị (hội thoại rỗng hoặc chỉ chứa metadata hệ thống).
            </div>
          ) : (
            <>
              {preview?.artifacts && preview.artifacts.length > 0 && (
                <div className="rounded-xl border border-white/[0.08] bg-[#10141E] p-3.5">
                  <div className="mb-2 flex items-center gap-1.5 text-[12px] font-semibold text-slate-300">
                    <FileText size={14} className="text-sky-400" />
                    <span>Brain Artifacts ({preview.artifacts.length})</span>
                  </div>
                  <div className="flex flex-wrap gap-2">
                    {preview.artifacts.slice(0, 18).map((a) => (
                      <span
                        key={a.relativePath}
                        className="rounded-lg border border-white/[0.07] bg-white/[0.03] px-2.5 py-1 text-[11.5px] text-slate-300"
                      >
                        {a.relativePath}{" "}
                        <span className="text-slate-500">({formatBytes(a.sizeBytes)})</span>
                      </span>
                    ))}
                  </div>
                </div>
              )}

              {preview?.messages.map((m, idx) => {
                const isUser = m.role === "user";
                const showThinking = !!openThinking[idx];
                return (
                  <div
                    key={`${m.stepIndex}-${idx}`}
                    className={`rounded-2xl border px-4 py-3.5 ${
                      isUser
                        ? "border-indigo-400/25 bg-indigo-500/[0.08]"
                        : "border-white/[0.07] bg-[#111520]"
                    }`}
                  >
                    <div className="mb-2 flex items-center justify-between text-[12px]">
                      <span className="flex items-center gap-2 font-semibold">
                        {isUser ? (
                          <>
                            <User size={14} className="text-indigo-300" />
                            <span className="text-indigo-200">Bạn</span>
                          </>
                        ) : (
                          <>
                            <Bot size={14} className="text-sky-300" />
                            <span className="text-sky-200">Antigravity</span>
                          </>
                        )}
                      </span>
                      <span className="text-[11px] text-slate-500">
                        Step #{m.stepIndex}
                        {m.timestamp ? ` · ${formatDateTime(m.timestamp)}` : ""}
                      </span>
                    </div>

                    {m.thinking && (
                      <div className="mb-2.5">
                        <button
                          type="button"
                          onClick={() =>
                            setOpenThinking((prev) => ({ ...prev, [idx]: !prev[idx] }))
                          }
                          className="flex items-center gap-1 text-[11.5px] font-medium text-slate-400 hover:text-slate-200"
                        >
                          {showThinking ? <ChevronDown size={13} /> : <ChevronRight size={13} />}
                          <span>Suy luận (Thinking)</span>
                        </button>
                        {showThinking && (
                          <pre className="mt-1.5 max-h-48 overflow-y-auto whitespace-pre-wrap rounded-xl border border-white/[0.06] bg-black/30 p-3 text-[12px] leading-relaxed text-slate-400">
                            {m.thinking}
                          </pre>
                        )}
                      </div>
                    )}

                    {m.text && (
                      <div className="whitespace-pre-wrap text-[13px] leading-relaxed text-slate-200">
                        {m.text}
                      </div>
                    )}

                    {m.toolCalls.length > 0 && (
                      <div className="mt-2.5 flex flex-wrap items-center gap-1.5">
                        <Wrench size={12} className="text-slate-500" />
                        {m.toolCalls.map((tc, tIdx) => (
                          <span
                            key={`${tc}-${tIdx}`}
                            className="rounded-md bg-white/[0.06] px-2 py-0.5 font-mono text-[11px] text-slate-300"
                          >
                            {tc}
                          </span>
                        ))}
                      </div>
                    )}
                  </div>
                );
              })}
            </>
          )}
        </div>
      </div>
    </div>
  );
}
