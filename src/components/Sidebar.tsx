import {
  ArchiveRestore,
  FolderCog,
  LayoutDashboard,
  MessageSquareText,
  RefreshCw,
  ShieldAlert,
  ShieldCheck,
} from "lucide-react";
import type { RunningStatus } from "../types";

export type NavTab = "dashboard" | "conversations" | "restore" | "settings";

interface SidebarProps {
  activeTab: NavTab;
  onTabChange: (tab: NavTab) => void;
  running: RunningStatus | null;
  conversationCount: number;
  archiveCount: number;
  onRefresh: () => void;
  refreshing: boolean;
}

export function Sidebar({
  activeTab,
  onTabChange,
  running,
  conversationCount,
  archiveCount,
  onRefresh,
  refreshing,
}: SidebarProps) {
  const navItems: Array<{
    id: NavTab;
    label: string;
    icon: typeof LayoutDashboard;
    badge?: number;
  }> = [
    { id: "dashboard", label: "Tổng quan", icon: LayoutDashboard },
    {
      id: "conversations",
      label: "Lịch sử chat",
      icon: MessageSquareText,
      badge: conversationCount,
    },
    {
      id: "restore",
      label: "Khôi phục",
      icon: ArchiveRestore,
      badge: archiveCount,
    },
    { id: "settings", label: "Cài đặt", icon: FolderCog },
  ];

  return (
    <aside className="flex w-[248px] shrink-0 flex-col border-r border-white/[0.08] bg-[#0F131C] select-none">
      {/* Brand header */}
      <div className="flex items-center gap-3 px-5 pt-5 pb-4">
        <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-gradient-to-br from-indigo-500 to-sky-500 shadow-sm">
          <svg
            viewBox="0 0 24 24"
            className="h-5 w-5 text-white"
            fill="none"
            stroke="currentColor"
            strokeWidth="2"
            strokeLinecap="round"
            strokeLinejoin="round"
          >
            <path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10" />
            <path d="M8.5 11.5h7" />
            <path d="M8.5 14.5h4.5" />
          </svg>
        </div>
        <div className="min-w-0">
          <div className="truncate text-[14px] font-semibold tracking-tight text-slate-100">
            Antigravity Backup
          </div>
          <div className="text-[11px] font-medium text-slate-400">
            Scope: Antigravity App
          </div>
        </div>
      </div>

      {/* Navigation */}
      <nav className="flex-1 space-y-1 px-3 py-2">
        {navItems.map((item) => {
          const Icon = item.icon;
          const active = activeTab === item.id;
          return (
            <button
              key={item.id}
              type="button"
              onClick={() => onTabChange(item.id)}
              className={`group flex w-full items-center justify-between rounded-xl px-3.5 py-2.5 text-[13.5px] font-medium transition-colors ${
                active
                  ? "bg-indigo-500/15 text-indigo-300 ring-1 ring-inset ring-indigo-400/25"
                  : "text-slate-400 hover:bg-white/[0.04] hover:text-slate-100"
              }`}
            >
              <span className="flex items-center gap-3">
                <Icon
                  size={17}
                  strokeWidth={1.8}
                  className={
                    active
                      ? "text-indigo-400"
                      : "text-slate-500 group-hover:text-slate-300"
                  }
                />
                <span>{item.label}</span>
              </span>
              {typeof item.badge === "number" && (
                <span
                  className={`rounded-md px-1.5 py-0.5 text-[11px] font-semibold tabular-nums ${
                    active
                      ? "bg-indigo-500/20 text-indigo-200"
                      : "bg-white/[0.05] text-slate-400"
                  }`}
                >
                  {item.badge}
                </span>
              )}
            </button>
          );
        })}
      </nav>

      {/* Bottom status panel */}
      <div className="space-y-3 border-t border-white/[0.08] p-4">
        <div
          className={`rounded-xl border px-3 py-2.5 ${
            running?.isRunning
              ? "border-amber-500/25 bg-amber-500/10"
              : "border-emerald-500/20 bg-emerald-500/10"
          }`}
        >
          <div className="flex items-center gap-2">
            {running?.isRunning ? (
              <ShieldAlert size={15} className="shrink-0 text-amber-400" strokeWidth={1.8} />
            ) : (
              <ShieldCheck size={15} className="shrink-0 text-emerald-400" strokeWidth={1.8} />
            )}
            <span
              className={`text-[12px] font-semibold ${
                running?.isRunning ? "text-amber-300" : "text-emerald-300"
              }`}
            >
              {running?.isRunning ? "Antigravity đang chạy" : "An toàn để khôi phục"}
            </span>
          </div>
          <p className="mt-1 text-[11px] leading-relaxed text-slate-400">
            {running?.isRunning
              ? `Phát hiện ${running.activePids.length} tiến trình. Backup vẫn an toàn (WAL), nhưng cần đóng app trước khi Restore.`
              : "Không có tiến trình Antigravity App nào đang giữ database."}
          </p>
        </div>

        <button
          type="button"
          onClick={onRefresh}
          disabled={refreshing}
          className="flex w-full items-center justify-center gap-2 rounded-xl border border-white/[0.08] bg-white/[0.03] px-3 py-2 text-[12.5px] font-medium text-slate-300 transition-colors hover:bg-white/[0.07] hover:text-white disabled:opacity-50"
        >
          <RefreshCw
            size={14}
            strokeWidth={1.8}
            className={refreshing ? "animate-spin" : ""}
          />
          <span>{refreshing ? "Đang quét lại..." : "Làm mới dữ liệu"}</span>
        </button>
      </div>
    </aside>
  );
}
