import { useMemo, useState } from "react";
import {
  Archive,
  CheckSquare,
  Eye,
  FolderGit2,
  Search,
  Square,
} from "lucide-react";
import type { ConversationSummary } from "../types";
import { formatBytes, formatDateTime, shortId, workspaceLabel } from "../utils";

interface ConversationsViewProps {
  conversations: ConversationSummary[];
  onPreview: (conv: ConversationSummary) => void;
  onBackupSelected: (ids: string[]) => void;
}

export function ConversationsView({
  conversations,
  onPreview,
  onBackupSelected,
}: ConversationsViewProps) {
  const [query, setQuery] = useState("");
  const [workspaceFilter, setWorkspaceFilter] = useState<string>("all");
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());

  const workspaces = useMemo(() => {
    const map = new Map<string, string>();
    for (const c of conversations) {
      const label = workspaceLabel(c.workspaceUris, c.workspaceDisplay);
      const key = c.workspaceDisplay[0] || "__none__";
      if (!map.has(key)) map.set(key, label);
    }
    return Array.from(map.entries());
  }, [conversations]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    return conversations.filter((c) => {
      if (workspaceFilter !== "all") {
        const key = c.workspaceDisplay[0] || "__none__";
        if (key !== workspaceFilter) return false;
      }
      if (!q) return true;
      return (
        c.title.toLowerCase().includes(q) ||
        c.preview.toLowerCase().includes(q) ||
        c.conversationId.toLowerCase().includes(q) ||
        c.workspaceDisplay.some((w) => w.toLowerCase().includes(q))
      );
    });
  }, [conversations, query, workspaceFilter]);

  const toggleSelect = (id: string) => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
  };

  const allFilteredSelected =
    filtered.length > 0 && filtered.every((c) => selectedIds.has(c.conversationId));

  const toggleSelectAllFiltered = () => {
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (allFilteredSelected) {
        for (const c of filtered) next.delete(c.conversationId);
      } else {
        for (const c of filtered) next.add(c.conversationId);
      }
      return next;
    });
  };

  return (
    <div className="flex h-full flex-col gap-4">
      {/* Toolbar */}
      <div className="card-surface flex flex-wrap items-center justify-between gap-3 px-4 py-3.5">
        <div className="flex flex-1 flex-wrap items-center gap-2.5">
          <div className="relative min-w-[240px] flex-1">
            <Search
              size={15}
              strokeWidth={1.8}
              className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-slate-500"
            />
            <input
              type="text"
              value={query}
              onChange={(e) => setQuery(e.target.value)}
              placeholder="Tìm theo tiêu đề, nội dung, workspace hoặc UUID..."
              className="w-full rounded-xl border border-white/[0.08] bg-[#0B0E16] py-2 pr-3 pl-9 text-[13px] text-slate-100 placeholder:text-slate-500 focus:border-indigo-400/60 focus:outline-none"
            />
          </div>

          <select
            value={workspaceFilter}
            onChange={(e) => setWorkspaceFilter(e.target.value)}
            className="max-w-[220px] rounded-xl border border-white/[0.08] bg-[#0B0E16] px-3 py-2 text-[13px] text-slate-200 focus:border-indigo-400/60 focus:outline-none"
          >
            <option value="all">Tất cả workspace ({conversations.length})</option>
            {workspaces.map(([key, label]) => (
              <option key={key} value={key}>
                {label}
              </option>
            ))}
          </select>
        </div>

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={toggleSelectAllFiltered}
            className="flex items-center gap-1.5 rounded-xl border border-white/[0.08] bg-white/[0.03] px-3 py-2 text-[12.5px] font-medium text-slate-300 transition-colors hover:bg-white/[0.07]"
          >
            {allFilteredSelected ? (
              <CheckSquare size={15} className="text-indigo-400" />
            ) : (
              <Square size={15} className="text-slate-400" />
            )}
            <span>{allFilteredSelected ? "Bỏ chọn" : "Chọn tất cả"}</span>
          </button>

          <button
            type="button"
            disabled={selectedIds.size === 0}
            onClick={() => onBackupSelected(Array.from(selectedIds))}
            className="flex items-center gap-1.5 rounded-xl bg-indigo-500 px-3.5 py-2 text-[12.5px] font-semibold text-white transition-colors hover:bg-indigo-400 disabled:cursor-not-allowed disabled:opacity-45"
          >
            <Archive size={15} strokeWidth={1.9} />
            <span>Backup đã chọn ({selectedIds.size})</span>
          </button>
        </div>
      </div>

      {/* List */}
      <div className="card-surface flex-1 overflow-y-auto">
        {filtered.length === 0 ? (
          <div className="px-6 py-16 text-center text-[13.5px] text-slate-400">
            Không tìm thấy cuộc trò chuyện nào khớp với bộ lọc hiện tại.
          </div>
        ) : (
          <div className="divide-y divide-white/[0.06]">
            {filtered.map((c) => {
              const checked = selectedIds.has(c.conversationId);
              const wsName = workspaceLabel(c.workspaceUris, c.workspaceDisplay);
              return (
                <div
                  key={c.conversationId}
                  className={`flex items-center gap-3.5 px-4 py-3.5 transition-colors hover:bg-white/[0.025] ${
                    checked ? "bg-indigo-500/[0.06]" : ""
                  }`}
                >
                  <button
                    type="button"
                    onClick={() => toggleSelect(c.conversationId)}
                    className="shrink-0 rounded-md p-1 text-slate-400 hover:text-indigo-300"
                    aria-label="Chọn cuộc trò chuyện"
                  >
                    {checked ? (
                      <CheckSquare size={18} className="text-indigo-400" strokeWidth={1.9} />
                    ) : (
                      <Square size={18} className="text-slate-500" strokeWidth={1.7} />
                    )}
                  </button>

                  <div
                    onClick={() => onPreview(c)}
                    className="min-w-0 flex-1 cursor-pointer"
                  >
                    <div className="flex items-center gap-2">
                      <span className="truncate text-[13.5px] font-semibold text-slate-100">
                        {c.title || "(Chưa đặt tiêu đề)"}
                      </span>
                      <span className="rounded bg-white/[0.06] px-1.5 py-0.5 font-mono text-[10.5px] text-slate-400">
                        {shortId(c.conversationId)}
                      </span>
                    </div>
                    {c.preview && (
                      <p className="mt-0.5 truncate text-[12.5px] text-slate-400">
                        {c.preview}
                      </p>
                    )}
                    <div className="mt-1.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-[11.5px] text-slate-500">
                      <span className="inline-flex items-center gap-1 text-slate-400">
                        <FolderGit2 size={12} />
                        {wsName}
                      </span>
                      <span>•</span>
                      <span>{formatDateTime(c.lastModifiedTime)}</span>
                      <span>•</span>
                      <span className="tabular-nums">{c.stepCount} steps</span>
                      <span>•</span>
                      <span className="tabular-nums">
                        {formatBytes(c.dbSizeBytes + c.brainSizeBytes)}
                      </span>
                    </div>
                  </div>

                  <button
                    type="button"
                    onClick={() => onPreview(c)}
                    className="flex shrink-0 items-center gap-1.5 rounded-lg border border-white/[0.08] bg-white/[0.03] px-3 py-1.5 text-[12px] font-medium text-slate-200 transition-colors hover:bg-white/[0.08]"
                  >
                    <Eye size={14} strokeWidth={1.8} />
                    <span>Xem</span>
                  </button>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}
